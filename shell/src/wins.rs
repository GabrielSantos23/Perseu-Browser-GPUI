//! The browser's windows, all of this one process (Chromium lets one use a profile): each has its own tabs, pages and
//! interface (zgx_host.rs `build`), what's kept (history, passwords, spaces, settings) is everyone's. What runs for a
//! window, an action of its scripts or its turn of the loop, `enter`s it first, and `me` is that window.
use crate::{bridge::Model, passwords::Vault, store, web::{self, Web}};
use std::{cell::{Cell, RefCell}, rc::Rc, sync::Mutex};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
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
    /// Split view (egui's `App::split`): the two tabs, left then right, and the left one's share of the card.
    pub split: Cell<Option<(u32, u32, f32)>>,
    /// A tab dragged over the page's right half (ui/split.luau): the page in front shows in the left half, as it would
    /// split, the drop's place beside it.
    pub split_preview: Cell<bool>,
    /// A question for Gemini (ui/ask.luau), whose site takes none in its address: the tab, the question, when asked.
    /// Once its page has loaded, the question is typed into its field and sent (`GEMINI_TYPE`).
    pub gemini: RefCell<Option<(u32, String, std::time::Instant)>>,
    /// The tab switcher is up: Ctrl let go switches (ui/switcher.luau).
    pub switcher_watch: Cell<bool>,
    /// A screenshot's frozen picture is in the card: the page's window keeps out of the way.
    pub grab_shown: Cell<bool>,
    /// A dialog is open (ui/dialog.luau): the pages step aside for the window's blurred picture behind it.
    pub modal: Cell<bool>,
    /// The hidden sidebar's edge strip (ui/sidebar.luau `SB.edge`): 0 none, 1 at the left, 2 at the right. Cut out of the
    /// page, so the pointer reaches it in a window that isn't full screen too.
    pub edge: Cell<u8>,
    /// The tab whose page waits behind its picture in characters while it loads (ui/wake.luau); 0 for none.
    pub waking: Cell<u32>,
}

impl Win {
    pub fn new(id: u32, private: bool, host: ScriptHost, cx: &zgx_desktop::WindowContext, model: Model) -> Rc<Win> {
        Rc::new(Win {
            id, private, host: RefCell::new(Some(host)), window: cx.window.clone(), windows: cx.windows.clone(),
            model: Rc::new(RefCell::new(model)), card: Cell::new((crate::zgx_host::SIDEBAR + crate::zgx_host::GUTTER, crate::zgx_host::GUTTER, crate::zgx_host::GUTTER)),
            card_top: Cell::new(true), actions: Default::default(), hwnd: Default::default(), web: Default::default(), onboarding: Default::default(), cover: Default::default(),
            top_cover: Default::default(), split: Default::default(), split_preview: Default::default(), gemini: Default::default(),
            switcher_watch: Default::default(), grab_shown: Default::default(), modal: Default::default(), edge: Default::default(), waking: Default::default(),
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
    if !all().iter().any(|w| w.private) { web::end_private() }
    if !win.private && !QUITTING.get() {
        if let Some(heir) = others(false).first() { heir.model.borrow_mut().inherit(&mut win.model.borrow_mut()) }
    }
    HWNDS.lock().unwrap().retain(|h| *h != win.hwnd.get());
    let host = win.host.borrow_mut().take();
    if let Some(h) = host { win.actions.take().into_iter().for_each(|name| h.replace_action(name, |_| {})) }
    tell_count();
}

// ---------------------------------------------------------------- their windows

static HWNDS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

/// This process's zgx window titled `title`.
pub fn find(title: &str) -> Option<HWND> {
    // shortcut: zgx 0.2.1 has no HWND accessor; ask upstream for one with the zgx-desktop.patch changes.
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
