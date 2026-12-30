//! A tab's DevTools, inside the browser as Chrome has them. The DevTools page fills the tab's card and leaves a hole for
//! the page it inspects; which side it takes, and whether it stands in a window of its own, is picked in its own menu
//! (⋮ › Dock side) and kept by it. CEF hides that menu and ignores what it says: `DOCK_SCRIPT` shows the one and hears the other.
use super::*;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

/// A tab's DevTools are a page of the same window, their id the tab's with this bit (`EXT_POPUP` and the like have the one above too).
const DEVTOOLS: u32 = 1 << 30;
pub(super) fn is_devtools(id: u32) -> bool { id >> 30 == 1 }
/// Whether `devtools` are tab `id`'s.
pub(super) fn is_of(devtools: u32, id: u32) -> bool { is_devtools(devtools) && devtools == id | DEVTOOLS && devtools != id }

/// What DevTools said of where they stand.
#[derive(Default)]
pub(super) struct Dock {
    /// Just opened: they haven't said where they stand.
    pub coming: bool,
    /// In the window, or in one of their own; `None` until they say.
    inside: Option<bool>,
    /// The hole for the page (left, top, width, height in points, from the card's corner).
    hole: Option<[f32; 4]>,
    /// The window they stand in when apart (`stand_apart`).
    pub frame: Option<isize>,
    /// Their × (or F12 in them) was pressed.
    close: bool,
}

/// Put in the DevTools page before its own scripts. `can_dock` in its address is what Chrome gives a window that docks;
/// changing the address itself ends the browser, so the page is told so as it reads it.
pub(super) const DOCK_SCRIPT: &str = r#"((dock) => {
const get = URLSearchParams.prototype.get;
URLSearchParams.prototype.get = function (name) { return name === 'can_dock' ? 'true' : Reflect.apply(get, this, arguments); };
// Where the page goes is first told once the dark theme is on, which gets them shown: they flashed white before it.
let hole, since, shown = false;
const show = () => {
  if (matchMedia('(prefers-color-scheme: dark)').matches && !document.documentElement.classList.contains('theme-with-dark-background')
    && performance.now() - since < 1000) return setTimeout(show, 16);
  shown = true; dock(hole);
};
const hook = () => {
  const host = window.DevToolsHost;
  if (!host) return false;
  const send = host.sendMessageToEmbedder;
  host.sendMessageToEmbedder = function (text) {
    // The name is at the front: what follows may be megabytes, so only ours are read whole.
    if (!/"method":"(setIsDocked|setInspectedPageBounds|closeWindow)"/.test(text.slice(0, 100))) return Reflect.apply(send, this, arguments);
    const { id, method, params } = JSON.parse(text);
    if (method === 'setIsDocked') dock(params[0] ? 'in' : 'out');
    else if (method === 'closeWindow') dock('close');
    else { const b = params[0]; hole = [b.x, b.y, b.width, b.height].join(','); if (shown) dock(hole); else if (!since) { since = performance.now(); show(); } }
    if (id) setTimeout(() => window.DevToolsAPI.embedderMessageAck(id, null));
  };
  return true;
};
if (!hook()) { const wait = setInterval(() => { if (hook()) clearInterval(wait); }, 0); }
})"#;

fn hwnd_of(browser: &Browser) -> Option<HWND> { browser.host().map(|h| HWND(h.window_handle().0 as _)).filter(|h| !h.0.is_null()) }

/// The window DevTools stand in when apart: theirs has no title bar (Chromium takes it off), so they fill one of ours.
/// It keeps their window and their page's state.
unsafe extern "system" fn frame_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let kept = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut (HWND, Shared);
        if let Some((inner, state)) = kept.as_ref() {
            match message {
                WM_SIZE => {
                    let (width, height) = (l.0 as u32 & 0xFFFF, l.0 as u32 >> 16);
                    // Minimised it's 0 × 0: they stay as they were.
                    if width > 0 && height > 0 { let _ = SetWindowPos(*inner, None, 0, 0, width as i32, height as i32, SWP_NOZORDER | SWP_NOACTIVATE); }
                    return LRESULT(0);
                }
                WM_SETFOCUS => { let _ = SetFocus(Some(*inner)); return LRESULT(0) }
                // The browser closes them, and this with them (`PageLife`).
                WM_CLOSE => { state.lock().unwrap().dock.close = true; wake(); return LRESULT(0) }
                WM_NCDESTROY => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); drop(Box::from_raw(kept)); }
                _ => {}
            }
        }
        DefWindowProcW(hwnd, message, w, l)
    }
}

/// Such a window over the middle of `parent`, with `inner` in it. On CEF's UI thread, whose window `inner` is.
fn stand_apart(inner: HWND, parent: HWND, state: &Shared, title: &str) -> Option<HWND> {
    use windows::core::{w, HSTRING};
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    static CLASS: std::sync::Once = std::sync::Once::new();
    CLASS.call_once(|| unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(frame_proc), lpszClassName: w!("PerseusDevTools"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&class);
    });
    unsafe {
        // shortcut: over the browser's middle each time, not where it was last left.
        let mut r = RECT::default();
        let _ = GetWindowRect(parent, &mut r);
        let k = GetDpiForWindow(parent).max(96) as i32;
        let (width, height) = (1000 * k / 96, 700 * k / 96);
        let frame = CreateWindowExW(Default::default(), w!("PerseusDevTools"), &HSTRING::from(title), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            (r.left + r.right - width) / 2, ((r.top + r.bottom - height) / 2).max(r.top), width, height, None, None, None, None).ok()?;
        SetWindowLongPtrW(frame, GWLP_USERDATA, Box::into_raw(Box::new((inner, state.clone()))) as isize);
        let theme = saved_setting("theme");
        let dark = i32::from(theme != "light" && !(theme == "system" && crate::win::apps_light()));
        let _ = DwmSetWindowAttribute(frame, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        for kind in [ICON_SMALL, ICON_BIG] {
            // The browser's own icon; its thread may be busy, and then there is none.
            let mut icon = 0usize;
            SendMessageTimeoutW(parent, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG, 100, Some(&mut icon));
            if icon != 0 { SendMessageW(frame, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon as isize))); }
        }
        SetWindowRgn(inner, None, false);
        let _ = SetParent(inner, Some(frame));
        let mut c = RECT::default();
        let _ = GetClientRect(frame, &mut c);
        let _ = SetWindowPos(inner, None, 0, 0, c.right, c.bottom, SWP_NOZORDER | SWP_SHOWWINDOW);
        let _ = ShowWindow(frame, SW_SHOW);
        let _ = SetForegroundWindow(frame);
        Some(frame)
    }
}

wrap_client! {
    struct DevToolsClient {
        state: Shared,
        display: DisplayHandler,
        life_span: LifeSpanHandler,
        keyboard: KeyboardHandler,
    }

    impl Client {
        fn on_process_message_received(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _source: ProcessId, message: Option<&mut ProcessMessage>) -> ::std::os::raw::c_int {
            let (Some(browser), Some(frame), Some(message)) = (browser, frame, message) else { return 0 };
            if userfree(&message.name()) != "dock" || !userfree(&frame.url()).starts_with("devtools://") { return 0 }
            let said = message.argument_list().map(|l| userfree(&l.string(0))).unwrap_or_default();
            let mut s = self.state.lock().unwrap();
            match said.as_str() {
                "in" | "out" => {
                    let inside = said == "in";
                    // They say it again with each change of side.
                    if s.dock.inside != Some(inside) {
                        s.dock.inside = Some(inside);
                        s.dock.coming &= inside;
                        let (parent, title, frame) = (HWND(s.parent as _), s.title.clone(), s.dock.frame.take());
                        // Let go: what the windows say on the way takes it.
                        drop(s);
                        let Some(inner) = hwnd_of(browser) else { return 1 };
                        if !inside {
                            let frame = stand_apart(inner, parent, &self.state, &title);
                            self.state.lock().unwrap().dock.frame = frame.map(|f| f.0 as isize);
                        } else if let Some(frame) = frame {
                            // Out of sight until it's placed in the card.
                            unsafe {
                                let _ = ShowWindow(inner, SW_HIDE);
                                let _ = SetParent(inner, Some(parent));
                                let _ = DestroyWindow(HWND(frame as _));
                            }
                        }
                    }
                }
                "close" => s.dock.close = true,
                _ => {
                    s.dock.hole = hole(&said).or(s.dock.hole);
                    s.dock.coming &= s.dock.hole.is_none();
                }
            }
            wake();
            1
        }
        fn display_handler(&self) -> Option<DisplayHandler> { Some(self.display.clone()) }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(self.life_span.clone()) }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> { Some(self.keyboard.clone()) }
    }
}

fn hole(said: &str) -> Option<[f32; 4]> {
    let n: Vec<f32> = said.split(',').map_while(|n| n.parse().ok()).filter(|n: &f32| n.is_finite()).collect();
    n.try_into().ok()
}

wrap_display_handler! {
    struct DevToolsTitle {
        state: Shared,
    }

    impl DisplayHandler {
        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            let title = string(title);
            let mut s = self.state.lock().unwrap();
            s.title = title.clone();
            let frame = s.dock.frame;
            drop(s);
            if let Some(f) = frame { unsafe { let _ = SetWindowTextW(HWND(f as _), &windows::core::HSTRING::from(title)); } }
        }
    }
}

wrap_keyboard_handler! {
    struct DevToolsKeys {
        state: Shared,
    }

    impl KeyboardHandler {
        /// F12 and Ctrl+Shift+I close them from inside, as in Chrome; every other key is theirs (Ctrl+F looks in them).
        fn on_pre_key_event(&self, _browser: Option<&mut Browser>, event: Option<&KeyEvent>, _os_event: Option<&mut cef::sys::MSG>, _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>) -> ::std::os::raw::c_int {
            let Some(e) = event.filter(|e| e.type_ == KeyEventType::RAWKEYDOWN) else { return 0 };
            let both = EVENTFLAG_CONTROL_DOWN | EVENTFLAG_SHIFT_DOWN;
            if e.windows_key_code != 0x7B && !(e.windows_key_code == b'I' as i32 && e.modifiers & both == both) { return 0 }
            self.state.lock().unwrap().dock.close = true;
            wake();
            1
        }
    }
}

impl Web {
    /// DevTools for tab `id`, or closed when they are open.
    pub fn devtools(&mut self, id: u32) {
        if self.pages.contains_key(&(id | DEVTOOLS)) { self.dismiss_devtools(id) } else { self.open_devtools(id, None) }
    }

    /// DevTools, open on the element at `x, y` (page points).
    pub fn inspect(&mut self, id: u32, x: i32, y: i32) { self.open_devtools(id, Some(Point { x, y })) }

    fn open_devtools(&mut self, id: u32, at: Option<Point>) {
        let Some(host) = self.pages.get(&id).and_then(|p| self.browser(p)).and_then(|b| b.host()) else { return };
        if self.pages.contains_key(&(id | DEVTOOLS)) { return host.show_dev_tools(None, None, None, at.as_ref()) }
        let state: Shared = Arc::new(Mutex::new(PageState { parent: self.parent.0 as isize, private: false, dock: Dock { coming: true, ..Default::default() }, ..Default::default() }));
        let mut client = DevToolsClient::new(state.clone(), DevToolsTitle::new(state.clone()), PageLife::new(state.clone()), DevToolsKeys::new(state.clone()));
        // CEF ends the browser if asked for them in the style of its pages.
        let window = WindowInfo { runtime_style: RuntimeStyle::CHROME, ..child_of(self.parent.0 as isize) };
        host.show_dev_tools(Some(&window), Some(&mut client), Some(&BrowserSettings::default()), at.as_ref());
        self.pages.insert(id | DEVTOOLS, Page { state, placed: None, told: None, edge: false });
    }

    pub(super) fn close_devtools(&mut self, id: u32) {
        // `is_of`: the ids of the popup, the mailboxes and the like have this bit too: they'd be their own DevTools, closed without end.
        if is_of(id | DEVTOOLS, id) && self.pages.contains_key(&(id | DEVTOOLS)) { self.close(id | DEVTOOLS) }
    }

    /// Closed by hand: the page they looked at takes the keyboard.
    fn dismiss_devtools(&mut self, id: u32) {
        self.close_devtools(id);
        self.focus(id);
    }

    /// Those whose × was pressed close, and those that closed (their window did) are forgotten.
    pub(super) fn tidy_devtools(&mut self) {
        let done: Vec<(u32, bool)> = self.pages.iter().filter(|(id, _)| is_devtools(**id))
            .filter_map(|(id, p)| { let s = p.state.lock().unwrap(); (s.closed || s.dock.close).then_some((*id, s.closed)) }).collect();
        for (id, closed) in done { if closed { self.pages.remove(&id); } else { self.dismiss_devtools(id & !DEVTOOLS) } }
    }

    /// Whether DevTools are still on their way: at rest, they'd take seconds more.
    pub(super) fn coming(page: &Page) -> bool { page.state.lock().unwrap().dock.coming }

    /// Whether `id` is a tab's DevTools in a window of their own.
    pub(super) fn apart(page: &Page) -> bool { page.state.lock().unwrap().dock.inside == Some(false) }

    /// With tab `id`'s DevTools beside its page in `card`: their id, and the room they leave the page.
    pub fn docked(&self, id: u32, card: Rect) -> Option<(u32, Rect)> {
        let p = self.pages.get(&(id | DEVTOOLS))?;
        let s = p.state.lock().unwrap();
        let [x, y, w, h] = s.dock.hole.filter(|_| s.dock.inside == Some(true) && !s.closed)?;
        Some((id | DEVTOOLS, Rect::from_min_size(card.min + egui::vec2(x, y), egui::vec2(w.max(0.0), h.max(0.0))).intersect(card)))
    }
}

#[test]
fn devtools_say_where_the_page_goes() {
    assert_eq!(hole("0,0,800.5,600"), Some([0.0, 0.0, 800.5, 600.0]));
    for bad in ["", "1,2,3", "1,2,3,NaN", "1,2,3,4,5", "x,2,3,4"] { assert_eq!(hole(bad), None, "{bad}") }
    assert!(is_devtools(7 | DEVTOOLS) && !is_devtools(7) && !is_devtools(crate::EXT_POPUP) && !is_devtools(crate::EXT_WINDOW));
    // Only a tab has DevTools to close with it: not an extension's popup or window, a mailbox, nor DevTools themselves.
    assert!(is_of(7 | DEVTOOLS, 7));
    for id in [crate::EXT_POPUP, crate::EXT_WINDOW, crate::EXT_HOST, crate::mailcodes::MAILS[0].0, 7 | DEVTOOLS] { assert!(!is_of(id | DEVTOOLS, id), "{id}") }
}
