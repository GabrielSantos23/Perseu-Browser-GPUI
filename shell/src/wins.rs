//! The browser's windows, all of this one process (Chromium lets one use a profile): each has its own tabs, pages and
//! interface (zgx_host.rs `build`), what's kept (history, passwords, spaces, settings) is everyone's. What runs for a
//! window, an action of its scripts or its turn of the loop, `enter`s it first, and `me` is that window.
use crate::{bridge::Model, passwords::Vault, store, web::{self, Web}};
use std::{cell::{Cell, RefCell}, rc::Rc, sync::Mutex};
use windows::Win32::{Foundation::*, UI::{Input::KeyboardAndMouse::{GetFocus, SetFocus}, Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}, WindowsAndMessaging::*}};
use zgx_desktop::{WindowFactory, WindowHandle};
use zgx_script::{ScriptHost, Value};

pub struct Win {
    /// 0 for the one the browser started with, then counting.
    pub id: u32,
    pub private: bool,
    /// Its window, once found (0 before).
    pub hwnd: Cell<isize>,
    pub window: WindowHandle,
    pub windows: WindowFactory,
    /// Let go as the window closes: the host's actions hold this `Win`.
    pub host: RefCell<Option<ScriptHost>>,
    /// Its actions' names, to let go what they hold as it closes.
    pub actions: RefCell<Vec<String>>,
    pub model: Rc<RefCell<Model>>,
    pub web: Rc<RefCell<Option<Web>>>,
    /// Setup is showing (ui/onboarding.luau): it has the whole window, no page shows.
    pub onboarding: Cell<bool>,
    /// The page's place in the window, as insets left, top, right (ui/app.luau `card`, by layout), and the hidden sidebar's card while it
    /// slides over the page (`sidebar_cover`), which the page's window keeps off.
    pub card: Cell<(f32, f32, f32)>,
    /// Whether the page is the card's top (round there too) or something heads it (a bar: only its foot is round).
    pub card_top: Cell<bool>,
    pub cover: Cell<Option<(f32, f32, f32)>>,
    /// The hidden top bar's height while it slides over the page (`top_cover`), which the page's window keeps off.
    pub top_cover: Cell<f32>,
    /// Split view (split.rs): the tabs sharing the card.
    pub split: Cell<Option<crate::split::Split>>,
    /// A tab dragged over the page's right half (ui/split.luau): the page in front shows in the left half, as it would
    /// split, the drop's place beside it.
    pub split_preview: Cell<bool>,
    /// A question for Gemini (ui/ask.luau), whose site takes none in its address: the tab, the question, when asked.
    /// Once its page has loaded, the question is typed into its field and sent (`GEMINI_TYPE`).
    pub gemini: RefCell<Option<(u32, String, std::time::Instant)>>,
    /// A page asked about (ui/ask.luau `page`): its tab, the assistant's address and the question, until its text comes.
    pub ask_page: RefCell<Option<(u32, String, String)>>,
    /// What to type into an assistant's message box once its page is in: the tab, the text, when asked.
    pub ask_type: RefCell<Option<(u32, String, std::time::Instant)>>,
    /// A highlight being made (ui/pagemenu.luau): its tab and note, until the page says what's selected.
    pub marking: RefCell<Option<(u32, String)>>,
    /// The tab an element is being picked in (zgx_host/looks.rs), and the last screenshot, with its site.
    pub boosting: Cell<Option<u32>>,
    pub shot: RefCell<Option<(String, image::RgbaImage)>>,
    /// The tab reader mode was last opened in: only it may be read aloud.
    pub reading: Cell<Option<u32>>,
    /// The tab switcher is up: Ctrl let go switches (ui/switcher.luau).
    pub switcher_watch: Cell<bool>,
    /// A screenshot's frozen picture is in the card: the page's window keeps out of the way.
    pub grab_shown: Cell<bool>,
    /// A dialog is open (ui/dialog.luau): the pages step aside for the window's blurred picture behind it.
    pub modal: Cell<bool>,
    /// A panel that wants the keyboard is open (ui/app.luau); one that only tells something (a toast) isn't.
    pub panel: Cell<bool>,
    /// The hidden sidebar's edge strip (ui/sidebar.luau `SB.edge`): 0 none, 1 at the left, 2 at the right. Cut out of the
    /// page, so the pointer reaches it in a window that isn't full screen too.
    pub edge: Cell<u8>,
    /// The conversation in its panel (assistant, ui/chat.luau); "" for a new one.
    pub chat: RefCell<String>,
    /// The tab whose page waits behind its picture in characters while it loads (ui/wake.luau); 0 for none.
    pub waking: Cell<u32>,
    /// The window fills the screen, its pages the window (F11): asked for here, done by the pages' loop (zgx_host.rs).
    pub filling: Cell<bool>,
}

impl Win {
    pub fn new(id: u32, private: bool, host: ScriptHost, cx: &zgx_desktop::WindowContext, model: Model) -> Rc<Win> {
        Rc::new(Win {
            id, private, host: RefCell::new(Some(host)), window: cx.window.clone(), windows: cx.windows.clone(),
            model: Rc::new(RefCell::new(model)), card: Cell::new((crate::zgx_host::SIDEBAR + crate::zgx_host::GUTTER, crate::zgx_host::GUTTER, crate::zgx_host::GUTTER)),
            card_top: Cell::new(true), actions: Default::default(), hwnd: Default::default(), web: Default::default(), onboarding: Default::default(), cover: Default::default(),
            top_cover: Default::default(), split: Default::default(), split_preview: Default::default(), gemini: Default::default(), ask_page: Default::default(), marking: Default::default(), boosting: Default::default(), shot: Default::default(), reading: Default::default(), ask_type: Default::default(),
            switcher_watch: Default::default(), grab_shown: Default::default(), modal: Default::default(), panel: Default::default(), edge: Default::default(), waking: Default::default(), chat: Default::default(), filling: Default::default(),
        })
    }

    /// Sets one of its scripts' `ui.shared` values.
    pub fn tell(&self, name: &str, value: Value) {
        // Cloned out: what it wakes may come back here.
        let host = self.host.borrow().clone();
        if let Some(h) = host { h.shared(name, Value::Nil).set(value); }
    }
}

thread_local! {
    static ME: RefCell<Option<Rc<Win>>> = const { RefCell::new(None) };
    /// The open ones, the one last in front first.
    static ALL: RefCell<Vec<Rc<Win>>> = const { RefCell::new(vec![]) };
    static COUNT: Cell<u32> = const { Cell::new(0) };
    static QUITTING: Cell<bool> = const { Cell::new(false) };
}

/// The window whose code runs.
pub fn me() -> Rc<Win> { ME.with_borrow(|m| m.clone()).expect("a window's code runs after `enter`") }

/// Until dropped, `me` is this one, and `store::private` says whether it's private.
pub struct Entered(Option<Rc<Win>>, #[allow(dead_code)] store::BePrivate);
pub fn enter(win: &Rc<Win>) -> Entered {
    Entered(ME.replace(Some(win.clone())), store::be_private(win.private))
}
impl Drop for Entered {
    fn drop(&mut self) {
        ME.set(self.0.take());
    }
}

/// The next window's: the first is 0.
pub fn next_id() -> u32 { COUNT.set(COUNT.get() + 1); COUNT.get() }
pub fn all() -> Vec<Rc<Win>> { ALL.with_borrow(|a| a.clone()) }
pub fn add(win: &Rc<Win>) { ALL.with_borrow_mut(|a| a.insert(0, win.clone())) }
/// The others, private ones too when `private`.
pub fn others(private: bool) -> Vec<Rc<Win>> {
    let id = me().id;
    all().into_iter().filter(|w| w.id != id && (private || !w.private)).collect()
}
/// The same value for the other windows' scripts (a private one's are its own).
pub fn tell_others(name: &str, value: &Value) { others(false).iter().for_each(|w| w.tell(name, value.clone())) }

/// How many are open, for whether a close is the browser's (ui/model.luau `closeWindow`).
pub fn tell_count() { let n = all().len() as f64; all().iter().for_each(|w| w.tell("windows", n.into())) }

thread_local! {
    static HISTORY: Rc<RefCell<store::History>> = Rc::new(RefCell::new(store::History::load()));
    static VAULT: Rc<RefCell<Vault>> = Rc::new(RefCell::new(Vault::load()));
    static CHATS: Rc<RefCell<Vec<store::Bookmark>>> = Rc::new(RefCell::new(store::load_chats()));
}
/// The history, the passwords and the conversations with AIs: the normal windows' one copy, a private one sees none.
pub fn history() -> Rc<RefCell<store::History>> { if store::private() { Rc::new(RefCell::new(store::History::load())) } else { HISTORY.with(Rc::clone) } }
pub fn vault() -> Rc<RefCell<Vault>> { if store::private() { Rc::default() } else { VAULT.with(Rc::clone) } }
pub fn chats() -> Rc<RefCell<Vec<store::Bookmark>>> { if store::private() { Rc::default() } else { CHATS.with(Rc::clone) } }

/// Windows says `win` is in front.
pub fn came_forward(win: &Rc<Win>) {
    ALL.with_borrow_mut(|a| if let Some(i) = a.iter().position(|w| w.id == win.id) { let w = a.remove(i); a.insert(0, w) })
}
/// Whether `win` is the one last in front, so takes what no window asked for.
pub fn in_front(win: &Win) -> bool { ALL.with_borrow(|a| a.first().is_some_and(|w| w.id == win.id)) }
/// The normal window last in front, for what can't be a private one's.
pub fn front_normal() -> Option<Rc<Win>> { all().into_iter().find(|w| !w.private) }
/// The one normal window that does what the browser needs done once (a password manager's bridge): the oldest.
pub fn leads(win: &Win) -> bool { ALL.with_borrow(|a| a.iter().filter(|w| !w.private).map(|w| w.id).min() == Some(win.id)) }

/// Every normal window's tabs, as the one session the next start opens.
pub fn save_session() {
    let wins: Vec<_> = all().into_iter().filter(|w| !w.private).collect();
    // The last one gone, what it saved stays.
    if wins.is_empty() { return }
    let _as = store::be_private(false);
    let models: Vec<_> = wins.iter().map(|w| w.model.borrow()).collect();
    Model::save(&models.iter().map(|m| &**m).collect::<Vec<_>>());
}

/// Every window closes, and the browser with the last of them.
pub fn quit() {
    QUITTING.set(true);
    me().windows.quit();
}

/// `win` has closed: its pages go. While another stays, the pinned tabs and what can be reopened go to it; the last
/// one's tabs are the session, as saved.
pub fn closed(win: &Rc<Win>) {
    let _in = enter(win);
    ALL.with_borrow_mut(|a| a.retain(|w| w.id != win.id));
    drop(win.web.borrow_mut().take());
    history().borrow_mut().save();
    if !all().iter().any(|w| w.private) { web::end_private() }
    if !win.private && !QUITTING.get() {
        if let Some(heir) = others(false).first() { heir.model.borrow_mut().inherit(&mut win.model.borrow_mut()) }
    }
    if all().is_empty() { crate::zgx_host::notes::end() }
    HWNDS.lock().unwrap().retain(|h| *h != win.hwnd.get());
    let host = win.host.borrow_mut().take();
    if let Some(h) = host { win.actions.take().into_iter().for_each(|name| h.replace_action(name, |_| {})) }
    tell_count();
}

// ---------------------------------------------------------------- their windows

static HWNDS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

/// This process's zgx window titled `title`.
pub fn find(title: &str) -> Option<HWND> {
    // shortcut: zgx 0.4.1 has no HWND accessor; ask upstream for one with the zgx-desktop.patch changes.
    let title = windows::core::HSTRING::from(title);
    let mut h = HWND::default();
    loop {
        h = unsafe { FindWindowExW(None, Some(h), windows::core::w!("Window Class"), &title) }.ok().filter(|h| !h.is_invalid())?;
        let mut p = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
        if p == std::process::id() && unsafe { IsWindowVisible(h) }.as_bool() { return Some(h) }
    }
}

pub fn found(win: &Win, hwnd: HWND) {
    win.hwnd.set(hwnd.0 as isize);
    HWNDS.lock().unwrap().push(hwnd.0 as isize);
    nudge_loop(hwnd.0 as isize);
    unsafe { let _ = SetWindowSubclass(hwnd, Some(keep_keyboard), 1, 0); }
}

thread_local! {
    /// Each window's page that has the keyboard, while one does (`note_keyboard`).
    static PAGE_KEYS: RefCell<std::collections::HashMap<isize, isize>> = RefCell::default();
    /// Each window's page it was left with, and until when it's given back: each time the window takes the keyboard
    /// in that moment (restoring from minimised activates, then focuses, once or twice).
    static LEFT: RefCell<std::collections::HashMap<isize, (isize, Option<std::time::Instant>)>> = RefCell::default();
}

/// Each turn of window `hwnd`'s loop: which of its pages has the keyboard, if one does; the window's own (the shell
/// typing) forgets it, none (the window at the back) keeps what was.
pub fn note_keyboard(hwnd: HWND) {
    let focus = unsafe { GetFocus() };
    if focus == hwnd {
        PAGE_KEYS.with_borrow_mut(|k| k.remove(&(hwnd.0 as isize)));
    } else if unsafe { IsChild(hwnd, focus) }.as_bool() {
        PAGE_KEYS.with_borrow_mut(|k| k.insert(hwnd.0 as isize, focus.0 as isize));
    }
}

/// How long after coming back the window's keyboard goes on to the page it was left with.
const GIVE_BACK: std::time::Duration = std::time::Duration::from_millis(500);

/// When the page in front gets the keyboard back without a click in it: once the shell has let go of it (`Turn`).
#[derive(Default)]
pub struct HandBack {
    /// The shell has used the keyboard or the mouse since the page last had it.
    owed: bool,
    calm: u8,
}

/// What `HandBack` looks at each turn.
#[derive(Clone, Copy, Default)]
pub struct Turn {
    /// A field, a menu, a dialog or a mouse button is in use.
    pub busy: bool,
    /// The page (or anything else that shows in the window) has the keyboard already.
    pub elsewhere: bool,
    /// Tab is down, or the keyboard is on one of the shell's buttons: someone is getting about by keyboard.
    pub tab_key: bool,
    pub on_button: bool,
}

impl HandBack {
    /// Whether the page is given the keyboard now: after five calm turns, so a menu that opens a dialog keeps it.
    pub fn step(&mut self, t: Turn) -> bool {
        if t.busy || t.elsewhere || t.tab_key {
            *self = HandBack { owed: t.busy, calm: 0 };
            return false;
        }
        if t.on_button && !self.owed { return false }
        self.calm += 1;
        if self.calm < 5 { return false }
        *self = HandBack::default();
        true
    }
}

/// Whether window `hwnd` is in front with its keyboard on nothing that shows but itself: on the shell, on a page hidden
/// as another tab came to the front, or nowhere (a page closed). The bool: on the shell itself.
pub fn keyboard_idle(hwnd: HWND) -> Option<bool> {
    let focus = unsafe { GetFocus() };
    let page = focus != hwnd && unsafe { IsChild(hwnd, focus).as_bool() && IsWindowVisible(focus).as_bool() };
    (unsafe { GetForegroundWindow() } == hwnd && !page).then_some(focus == hwnd)
}

#[test]
fn the_page_gets_the_keyboard_once_the_shell_is_done() {
    let given = |h: &mut HandBack, t: Turn, turns: usize| (0..turns).filter(|_| h.step(t)).count();
    let (calm, busy) = (Turn::default(), Turn { busy: true, ..Default::default() });
    let button = Turn { on_button: true, ..calm };
    let mut h = HandBack::default();
    assert_eq!(given(&mut h, busy, 50), 0);
    // A menu closing as a dialog opens: not in between.
    assert_eq!(given(&mut h, calm, 4) + given(&mut h, busy, 1), 0);
    // Enter in the address leaves the focus on its button: given all the same.
    assert_eq!(given(&mut h, button, 5), 1);
    // Tab moved there: it stays.
    h.step(busy);
    h.step(Turn { tab_key: true, ..button });
    assert_eq!(given(&mut h, button, 50), 0);
    assert_eq!(given(&mut h, Turn { elsewhere: true, ..calm }, 50), 0);
}

/// The shell takes the keyboard on purpose (a field opens): no page gets it back.
pub fn forget_keyboard(hwnd: HWND) {
    PAGE_KEYS.with_borrow_mut(|k| k.remove(&(hwnd.0 as isize)));
    LEFT.with_borrow_mut(|l| l.remove(&(hwnd.0 as isize)));
}

/// Windows gives the keyboard to the window itself as it comes back to the front (Alt+Tab, restored from minimised),
/// not to the page that had it: a page's is kept as the window is left, and given back.
unsafe extern "system" fn keep_keyboard(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, id: usize, _: usize) -> LRESULT {
    // Alt or F10 alone, which a page passes on: Windows would open a menu bar no window here has, and hold the keyboard
    // for it. Alt+Space, the window's own menu, stays.
    if msg == WM_SYSCOMMAND && wparam.0 & 0xFFF0 == SC_KEYMENU as usize && lparam.0 != ' ' as isize { return LRESULT(0) }
    let key = hwnd.0 as isize;
    unsafe {
        if msg == WM_ACTIVATE && wparam.0 & 0xFFFF == WA_INACTIVE as usize {
            // Minimising takes the keyboard away before this: the page last seen with it, then (`note_keyboard`).
            let focus = GetFocus();
            let page = if IsChild(hwnd, focus).as_bool() { Some(focus.0 as isize) } else if focus.is_invalid() { PAGE_KEYS.with_borrow(|k| k.get(&(hwnd.0 as isize)).copied()) } else { None };
            if let Some(page) = page {
                LEFT.with_borrow_mut(|l| l.insert(key, (page, None)));
            }
        }
        match msg {
            // Windows shuts down or signs out, or an installer closes us: the process ends here, and as it should.
            WM_ENDSESSION if wparam.0 != 0 => store::run_ended(),
            // Clicked back to the front, or a click in the shell: the click says where the keyboard goes.
            WM_ACTIVATE if wparam.0 & 0xFFFF == WA_CLICKACTIVE as usize => { LEFT.with_borrow_mut(|l| l.remove(&key)); }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => { LEFT.with_borrow_mut(|l| l.remove(&key)); }
            WM_ACTIVATE if wparam.0 & 0xFFFF == WA_ACTIVE as usize => {
                LEFT.with_borrow_mut(|l| if let Some(e) = l.get_mut(&key) { e.1 = Some(std::time::Instant::now() + GIVE_BACK) });
            }
            WM_SIZE if wparam.0 as u32 != SIZE_MINIMIZED => {
                LEFT.with_borrow_mut(|l| if let Some(e) = l.get_mut(&key).filter(|e| e.1.is_some()) { e.1 = Some(std::time::Instant::now() + GIVE_BACK) });
            }
            _ => {}
        }
        let result = DefSubclassProc(hwnd, msg, wparam, lparam);
        match msg {
            WM_SETFOCUS => {
                let now = std::time::Instant::now();
                let left = LEFT.with_borrow_mut(|l| match l.get(&key).copied() {
                    Some((page, Some(until))) if now < until => Some(HWND(page as _)),
                    Some((_, Some(_))) => { l.remove(&key); None }
                    _ => None,
                });
                // Not a page closed, or no longer in front, meanwhile.
                if let Some(page) = left.filter(|p| IsChild(hwnd, *p).as_bool() && IsWindowVisible(*p).as_bool()) {
                    let _ = SetFocus(Some(page));
                }
            }
            WM_NCDESTROY => {
                LEFT.with_borrow_mut(|l| l.remove(&key));
                PAGE_KEYS.with_borrow_mut(|k| k.remove(&(hwnd.0 as isize)));
                let _ = RemoveWindowSubclass(hwnd, Some(keep_keyboard), id);
            }
            _ => {}
        }
        result
    }
}

/// A frame for the zgx windows, from any thread (CEF's callbacks).
pub fn wake() {
    for h in HWNDS.lock().unwrap().iter() {
        unsafe { let _ = PostMessageW(Some(HWND(*h as _)), WM_NULL, WPARAM(0), LPARAM(0)); }
    }
}

/// CEF's child window, on CEF's thread, ties its input queue to zgx's, and zgx's loop misses its own wake-ups (a
/// script's change waited for a window event): a message every frame wakes it.
/// shortcut: 60 wake-ups a second while idle; drop once zgx's loop wakes by itself with a CEF child (phase 0, item 3).
fn nudge_loop(hwnd: isize) {
    std::thread::spawn(move || while unsafe { IsWindow(Some(HWND(hwnd as _))) }.as_bool() {
        // Minimised, a nudge four times a second (the host's turn then runs as often).
        let iconic = unsafe { IsIconic(HWND(hwnd as _)) }.as_bool();
        std::thread::sleep(std::time::Duration::from_millis(if iconic { 250 } else { 16 }));
        unsafe { let _ = PostMessageW(Some(HWND(hwnd as _)), WM_NULL, WPARAM(0), LPARAM(0)); }
    });
}
