//! The pages: each web tab is a CEF browser, a child window of the egui window kept on the page card's rect.
//! CEF runs its own UI thread (`multi_threaded_message_loop`), so its callbacks land there; they write a tab's
//! [`PageState`] or queue an [`Event`] and wake egui. Menus and popovers egui draws over the card are cut out of the
//! page's window region, since a child window always paints above its parent.
use cef::{rc::Rc as _, *};
use egui::Rect;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF, RGN_OR};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindow, SetParent, SetWindowPos, ShowWindow, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE,
};

mod asks;
mod devtools;
mod downloads;
mod fill;
pub mod jars;
pub mod notices;
mod scripts;
pub use {asks::*, downloads::*, scripts::*};

const EVENTFLAG_SHIFT_DOWN: u32 = 1 << 1;
const EVENTFLAG_CONTROL_DOWN: u32 = 1 << 2;
const EVENTFLAG_ALT_DOWN: u32 = 1 << 3;

/// CEF's objects are reference counted with atomics, and the browser methods used here may be called on any thread
/// of the browser process (cef_browser_capi.h); the cef crate just doesn't mark them `Send`.
#[derive(Clone)]
struct AnyThread<T>(T);
unsafe impl<T> Send for AnyThread<T> {}

/// A site icon, decoded: straight-alpha RGBA rows.
#[derive(Clone)]
pub struct Icon {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

/// What a page plays, as its media script reports it (`MEDIA_SCRIPT`).
#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub playing: bool,
    pub title: String,
    pub artist: String,
    /// Its cover's address, or "".
    pub cover: String,
    /// Seconds; 0 for a live stream.
    pub duration: f32,
    /// Seconds in, when the report came (`at`): while playing it moves on from there.
    pub position: f32,
    pub at: std::time::Instant,
    /// The page set its own previous and next track (for the media keys): the player offers them.
    pub prev: bool,
    pub next: bool,
}

/// Keeps what `frame` says it plays (`None`: nothing), and gives what the tab plays: a frame that's playing, or the
/// last to say something.
fn heard_in(frames: &mut Vec<(String, Media)>, frame: &str, media: Option<Media>) -> Option<Media> {
    frames.retain(|(f, _)| f != frame);
    if let Some(m) = media { frames.push((frame.to_string(), m)) }
    frames.iter().rev().find(|(_, m)| m.playing).or(frames.last()).map(|(_, m)| m.clone())
}

impl Media {
    pub fn now(&self) -> f32 {
        let moved = if self.playing { self.at.elapsed().as_secs_f32() } else { 0.0 };
        let pos = self.position + moved;
        if self.duration > 0.0 { pos.min(self.duration) } else { pos }
    }
}

/// A media report from the page's console and the frame it's of, or `None` when it isn't one. `(_, None)`: nothing plays.
fn parse_media(line: &str) -> Option<(&str, Option<Media>)> {
    let (frame, json) = line.strip_prefix(MEDIA_PREFIX)?.split_once(' ')?;
    let json: serde_json::Value = serde_json::from_str(json).ok()?;
    if json.is_null() {
        return Some((frame, None));
    }
    let text = |k: &str| json.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let num = |k: &str| json.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as f32;
    Some((frame, Some(Media {
        playing: json.get("playing").and_then(|v| v.as_bool()).unwrap_or(false),
        title: text("title"),
        artist: text("artist"),
        // The page writes it: only a web address, of a length one has.
        cover: Some(text("cover")).filter(|u| (u.starts_with("https://") || u.starts_with("http://")) && u.len() < 4096).unwrap_or_default(),
        duration: num("duration"),
        position: num("position"),
        at: std::time::Instant::now(),
        prev: json.get("prev").and_then(|v| v.as_bool()).unwrap_or(false),
        next: json.get("next").and_then(|v| v.as_bool()).unwrap_or(false),
    })))
}

/// What a page has told us, written on CEF's thread and read each frame.
#[derive(Default)]
pub struct PageState {
    pub url: String,
    pub title: String,
    pub loading: bool,
    /// Its connection is encrypted, with a certificate Chromium took (`connection`); `failed`: it didn't load.
    pub secure: bool,
    failed: bool,
    /// Why there is no page to show: Chromium's network error (net_error_list.h), `CRASHED`, `INSECURE` or `DANGEROUS`.
    /// 0 while there is one.
    pub broke: i32,
    /// Where it was going when `INSECURE` or `DANGEROUS` stopped it, and the http address that went as https (guard.rs).
    pub stopped: String,
    upgraded: Option<String>,
    /// The origins of the frames loaded in it, for their saved sign-ins.
    pub frames: Vec<String>,
    /// The processes its frames have been in, some gone by now or left for another page.
    pids: Vec<u32>,
    /// A form in it asks for a new password: which such form this is, counted (0: none).
    pub signup: u32,
    /// The form gone into last that takes an address or a card (autofill.rs).
    pub form: Option<Form>,
    /// What the looks at it found (page_scripts): its language's code, and whether it's an article to read. And how its
    /// translation goes: "", "working" or "done".
    pub lang: String,
    pub article: bool,
    pub translated: &'static str,
    pub back: bool,
    /// The address the tab showed in the other engine before it switched here (drm.rs): Back with no history of
    /// this engine's own goes there. `own_back` is the engine's own; `back` counts both.
    came_from: Option<String>,
    own_back: bool,
    /// The same for Forward: the page Back left in the other engine, and this engine's own.
    forward_to: Option<String>,
    own_forward: bool,
    /// Back is taking the tab to `came_from`: the page it opens goes forward to this one, not back.
    leaving_back: bool,
    pub forward: bool,
    /// The site's icon, and a count that moves each time it changes.
    pub icon: Option<Icon>,
    pub icon_gen: u64,
    /// The page closed itself (`window.close()`, as a sign-in popup does when it's done).
    pub closed: bool,
    /// Find in page: matches, and which one is selected (1-based).
    pub found: (i32, i32),
    /// Sized to its content (an extension's popup), and the size it asked for, in points.
    fit: bool,
    pub fitted: Option<(f32, f32)>,
    /// Its zoom level, as last looked at (`zoom_changed`).
    zoom: f64,
    /// What it plays, if anything.
    pub media: Option<Media>,
    /// What each of its frames plays, by the frame's identifier; `media` is one of them.
    media_frames: Vec<(String, Media)>,
    /// The find bar looks in it: Esc in the page closes the bar.
    finding: bool,
    /// Of a tab's DevTools (devtools.rs): where they stand.
    dock: devtools::Dock,
    /// The address of the link under the pointer ("": none).
    pub link: String,
    /// It showed a notification since its tab was last in front.
    pub notified: bool,
    /// The page asked for the whole screen (a video's fullscreen button).
    pub fullscreen: bool,
    /// Muted from the start, as its tab was.
    muted: bool,
    /// The last web address its main frame went for, redirects too: who a link to another app comes from. And whether
    /// it asked to open one since the last click: one ask each, or a script could bring the question back for good.
    going: String,
    asked_app: bool,
    /// The window it's in.
    pub parent: isize,
    /// A private window's: nothing of it is kept.
    private: bool,
    /// Whose sign-ins it has (jars.rs): its space's, or "" for the shared ones.
    jar: String,
    browser: Option<AnyThread<Browser>>,
    /// Keeps the page's DevTools observer (its snapshots' replies) for as long as the page lives.
    devtools: Option<AnyThread<Registration>>,
    /// Its DevTools target id, which an extension's grant for it names (pipe.rs `grant`).
    pub target: Option<String>,
}

impl PageState {
    /// Keeps what a script's note says of the page; true when that's all it was for.
    fn noted(&mut self, what: &str) -> bool {
        if let Some(lang) = what.strip_prefix("lang=") {
            // The page can write one of these too: only what a code is made of.
            self.lang = lang.chars().filter(|c| c.is_ascii_alphabetic() || *c == '-').take(8).collect();
            return true;
        }
        if let Some(article) = what.strip_prefix("article=") {
            self.article = article == "1";
            return true;
        }
        if what == "notified" {
            self.notified = true;
            return true;
        }
        match what {
            "translating" | "translate-download" => self.translated = "working",
            "translated" => self.translated = "done",
            w if w.starts_with("translate-") => self.translated = "",
            _ => {}
        }
        false
    }
}

/// `PageState::broke` for a page whose process ended.
const CRASHED: i32 = 1;
/// For a site with no https, and for one on the lists of dangerous ones (guard.rs).
pub const INSECURE: i32 = 2;
pub const DANGEROUS: i32 = 3;
/// Focus mode is on and its site waits (focus.rs).
pub const FOCUS: i32 = 4;

pub type Shared = Arc<Mutex<PageState>>;

/// What a page asks of the shell.
pub enum Event {
    /// A link meant for a new tab (from the context menu, or a window that couldn't be a popup).
    OpenTab(String),
    /// A link opened behind the current tab (a middle click or Ctrl+click on it).
    OpenTabBehind(String),
    /// A window the page opened with an opener (a sign-in, say): CEF made its browser; it wants a tab.
    Popup(Shared),
    /// A shell shortcut pressed while the page had the keyboard: virtual key, Ctrl, Shift.
    Key { vk: i32, ctrl: bool, shift: bool },
    /// Alt+Left or Alt+Right pressed in a page.
    History { state: Shared, back: bool },
    /// Ctrl and the wheel over a page's window, which Chromium zooms by itself: see [`Web::wheel_zoom`].
    WheelZoom(isize),
    /// A page's zoom changed, or was asked to: the percent it came to, and whether Ctrl+0 would change it.
    Zoomed { state: Shared, percent: u32, changed: bool },
    /// A site asks for a device or a power: answer with [`answer_permission`].
    Permission { ticket: u64, origin: String, what: String, devices: Vec<String> },
    /// A download started (for the toast and the downloads button).
    DownloadStarted(String),
    /// A page took the keyboard (a click in it): in split view, its side becomes the active tab.
    Focused(Shared),
    /// The Web Store's own "Add to Chrome" was pressed, for this extension id (`STORE_SCRIPT`).
    StoreInstall(String),
    /// The Web Store's "Remove from Chrome", for this extension id.
    StoreUninstall(String),
    /// The browser was started again while running (Chromium handed us the launch).
    Relaunched(Vec<String>),
    /// A right click in a page, for the shell's page menu.
    ContextMenu(Shared, PageMenu),
    /// A sign-in went off in a page (`LOGIN_SCRIPT`): its page, the account and the password.
    /// With the address of the frame it was in, as the browser process knows it.
    Login(Shared, String, String, String),
    /// The page called `window.print()`.
    Print(Shared),
    /// A saved sign-in to fill in a tab, after Windows Hello.
    Fill(u32, crate::passwords::Login),
    /// Something to say in a toast.
    /// A card to fill in a tab's form, after Windows Hello.
    FillForm(u32, Form, serde_json::Map<String, serde_json::Value>),
    /// Whether Windows Hello let saved passwords sync.
    SyncPasswords(bool),
    Said(String),
    /// A code field took the focus: its page, and where it is in the page (left, top, width, height).
    CodeField(Shared, [f32; 4]),
    /// A mailbox's page read its inbox (`mailcodes::SCRAPER`), as JSON.
    Mail(Shared, String),
    /// A password manager's bridge said something, on the page `EXT_HOST` keeps (the shell checks it's that page).
    ExtBridge(Shared, String),
    /// A page's main frame is going where the other engine should show it (drm.rs): its tab reopens `url` there.
    SwitchEngine(Shared, String),
    /// One of the shell's scripts in a page (page_scripts/) says how it went.
    Note(Shared, String),
    /// A part of a page read aloud, and how it went (speech.rs).
    Spoken(Shared, u64, i32),
    /// The mouse's back (`true`) or forward button in a page that crossed engines (`MOUSE_NAV_SCRIPT`).
    MouseNav(Shared, bool),
}

/// What WebView2's pages (ui/edge.luau) are told to do: tab id, a command (`open`, `load`, `back`, `forward`,
/// `reload`, `stop`, `zoom`, `close`) and its argument. The host hands them to the interface each frame.
type EdgeCommand = (u32, &'static str, String);

/// What wakes the shell's window for a new frame (egui's repaint, or the zgx host's): set once, by `Web::new`.
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
/// What pages ask, with the window each is in (0: no page of ours asked, the window in front takes it).
static EVENTS: Mutex<Vec<(isize, Event)>> = Mutex::new(Vec::new());
/// Hide My Location (Ask's private windows): no location, UTC and US English in every page of a private window.
static HIDE_LOCATION: AtomicBool = AtomicBool::new(false);

/// Whether private windows' pages hide where you are: the setting.
fn hiding_location() -> bool { HIDE_LOCATION.load(Ordering::Relaxed) }

/// What private windows opened beside normal ones share while any is open: cookies, cache and the rest in memory
/// alone, gone with the last of them (`end_private`).
static PRIVATE: Mutex<Option<AnyThread<RequestContext>>> = Mutex::new(None);

/// Where pages keep their data: the private windows' (with `private`), else the profile's. In a process started
/// `--private` the profile's is in memory already.
pub fn context(private: bool) -> Option<RequestContext> {
    if !private || crate::store::all_private() { return request_context_get_global_context() }
    PRIVATE.lock().unwrap().as_ref().map(|c| c.0.clone())
}

fn start_private() {
    let mut context = PRIVATE.lock().unwrap();
    if context.is_some() || crate::store::all_private() { return }
    let settings = RequestContextSettings {
        // Hide My Location's US English reaches the Accept-Language header from the start (the rest follows live).
        accept_language_list: if hiding_location() { "en-US".into() } else { Default::default() },
        ..Default::default()
    };
    *context = request_context_create_context(Some(&settings), None).map(AnyThread);
    // Chromium keeps extensions out of it, the ad blocker too, until it's loaded again with leave to be there.
    if let Some(ubol) = crate::ext::installed().into_iter().find(|i| i.enabled && crate::ext::is_bundled(i)) {
        std::thread::spawn(move || if let Err(e) = crate::pipe::load(&ubol.dir) { eprintln!("no ad blocker in private windows: {e}") });
    }
}

/// The last private window has closed: what its pages kept goes.
pub fn end_private() {
    if PRIVATE.lock().unwrap().take().is_none() { return }
    crate::devices::forget_private();
    DOWNLOADS.lock().unwrap().retain(|d| !d.private || d.state == DlState::Going);
    apply_devices();
}

/// What Hide My Location tells a page's DevTools session, on or off. The overrides last for the page's life,
/// across its navigations.
fn cloak_messages(on: bool) -> [String; 3] {
    let msg = |id: u32, method: &str, params: &str| format!(r#"{{"id":{id},"method":"{method}","params":{params}}}"#);
    if on {
        [
            msg(9001, "Emulation.setTimezoneOverride", r#"{"timezoneId":"UTC"}"#),
            msg(9002, "Emulation.setLocaleOverride", r#"{"locale":"en-US"}"#),
            // No coordinates: the page is told its position is unavailable.
            msg(9003, "Emulation.setGeolocationOverride", "{}"),
        ]
    } else {
        [
            msg(9001, "Emulation.setTimezoneOverride", r#"{"timezoneId":""}"#),
            msg(9002, "Emulation.setLocaleOverride", "{}"),
            msg(9003, "Emulation.clearGeolocationOverride", "{}"),
        ]
    }
}

/// Sends them; on CEF's UI thread, the only one that may.
fn cloak(host: &BrowserHost, on: bool) {
    for m in cloak_messages(on) {
        host.send_dev_tools_message(Some(m.as_bytes()));
    }
}

/// Asks for a frame, from any thread.
pub fn wake_ui() { wake() }

// ---------------------------------------------------------------- presses in a page

/// Where the last press in a page was: its window and the place in screen pixels, until that window takes it.
static PRESS: Mutex<Option<(isize, i32, i32)>> = Mutex::new(None);

/// The top window a page's is in.
fn root_of(hwnd: HWND) -> HWND { unsafe { windows::Win32::UI::WindowsAndMessaging::GetAncestor(hwnd, windows::Win32::UI::WindowsAndMessaging::GA_ROOT) } }

/// A press in any page, seen by a mouse hook on CEF's UI thread: the pages are windows of their own, so a click in one
/// never reaches egui, and the menus and popovers floating over the page wouldn't know to close.
unsafe extern "system" fn page_mouse(code: i32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, GetClientRect, MOUSEHOOKSTRUCT, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_NCLBUTTONDOWN};
    // Not the right button: it opens the page's own menu, which closes the others itself, and a press counted with it
    // could close that menu as it opens.
    if code >= 0 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN) {
        let info = unsafe { &*(l.0 as *const MOUSEHOOKSTRUCT) };
        *PRESS.lock().unwrap() = Some((root_of(info.hwnd).0 as isize, info.pt.x, info.pt.y));
        wake();
    }
    // The pointer coming to (or leaving) the window's sides over a page: the shell, which hears nothing while it is
    // over a page, draws a frame to see whether the hidden sidebar should come out.
    if code >= 0 && w.0 as u32 == WM_MOUSEMOVE {
        static NEAR: AtomicBool = AtomicBool::new(false);
        let info = unsafe { &*(l.0 as *const MOUSEHOOKSTRUCT) };
        let parent = root_of(info.hwnd);
        let mut pt = info.pt;
        let mut rc = windows::Win32::Foundation::RECT::default();
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(parent, &mut pt);
            let _ = GetClientRect(parent, &mut rc);
        }
        // The top too, for the hidden top bar.
        let near = pt.x < 48 || pt.x > rc.right - 48 || pt.y < 24;
        if near || NEAR.load(Ordering::Relaxed) {
            NEAR.store(near, Ordering::Relaxed);
            wake();
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Ctrl and the wheel over any page, as its window takes the message: Chromium zooms by itself and says nothing.
/// shortcut: a precision touchpad scrolls with no message, so Ctrl and two fingers show no notice; when one is asked for.
unsafe extern "system" fn page_message(code: i32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, MSG, PM_REMOVE, WM_MOUSEWHEEL};
    if code >= 0 && w.0 as u32 == PM_REMOVE.0 {
        let msg = unsafe { &*(l.0 as *const MSG) };
        // MK_CONTROL.
        if msg.message == WM_MOUSEWHEEL && msg.wParam.0 & 8 != 0 { push_to(root_of(msg.hwnd).0 as isize, Event::WheelZoom(msg.hwnd.0 as isize)) }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Once, on CEF's UI thread (where the pages' windows live).
fn hook_page_presses() {
    static HOOKED: AtomicBool = AtomicBool::new(false);
    if HOOKED.swap(true, Ordering::Relaxed) {
        return;
    }
    unsafe {
        let thread = windows::Win32::System::Threading::GetCurrentThreadId();
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowsHookExW(windows::Win32::UI::WindowsAndMessaging::WH_MOUSE, Some(page_mouse), None, thread);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowsHookExW(windows::Win32::UI::WindowsAndMessaging::WH_GETMESSAGE, Some(page_message), None, thread);
    }
}

/// A press in one of window `parent`'s pages since the last frame, in its client pixels.
pub fn take_page_press(parent: isize) -> Option<(i32, i32)> {
    let mut press = PRESS.lock().unwrap();
    if press.is_none_or(|p| p.0 != parent) { return None }
    let (_, x, y) = press.take()?;
    let mut pt = windows::Win32::Foundation::POINT { x, y };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(HWND(parent as _), &mut pt);
    }
    Some((pt.x, pt.y))
}

// ---------------------------------------------------------------- snapshots

/// Snapshots asked for and not yet answered: the DevTools call's id, and where the picture goes.
static SNAPS: Mutex<Vec<(i32, std::path::PathBuf)>> = Mutex::new(Vec::new());
static NEXT_SNAP: AtomicI32 = AtomicI32::new(20000);
/// The id of the DevTools call asking a page for its target id.
const TARGET_INFO: i32 = 9100;
/// And `clear_site`'s.
const CLEAR_SITE: i32 = 9101;
/// And `act`'s.
const ACT: i32 = 9102;

/// Where a screenshot of `site` is saved.
pub fn screenshot_path(site: &str) -> std::path::PathBuf {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let site = site.trim_start_matches("www.").replace(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-', "");
    download_dir().join(format!("Screenshot {site} {secs}.png"))
}

/// The picture a DevTools screenshot answer carries: `{"data": base64}`.
pub fn snapshot_bytes(result: &[u8]) -> Option<Vec<u8>> {
    use base64::Engine as _;
    let v: serde_json::Value = serde_json::from_slice(result).ok()?;
    base64::engine::general_purpose::STANDARD.decode(v.get("data")?.as_str()?).ok()
}

fn wake() {
    if let Some(wake) = WAKE.get() {
        wake();
    }
}

fn push(event: Event) { push_to(0, event) }
pub fn say(parent: isize, event: Event) { push_to(parent, event) }
/// For the window `state`'s page is in.
fn push_from(state: &Shared, event: Event) { push_to(state.lock().unwrap().parent, event) }
fn push_to(parent: isize, event: Event) {
    EVENTS.lock().unwrap().push((parent, event));
    wake();
}

/// Whether a display adapter is AMD's (PCI vendor 1002), from Windows' list of them.
fn amd_gpu() -> bool {
    use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
    (0..32)
        .map_while(|i| {
            let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            unsafe { EnumDisplayDevicesW(windows::core::PCWSTR::null(), i, &mut d, 0) }.as_bool().then_some(d)
        })
        .any(|d| String::from_utf16_lossy(&d.DeviceID).to_uppercase().contains("VEN_1002"))
}

fn string(value: Option<&CefString>) -> String { value.map(|v| v.to_string()).unwrap_or_default() }
fn userfree(value: &CefStringUserfree) -> String { CefStringUtf16::from(value).to_string() }

/// Pages whose browser is still there.
static LIVE: AtomicI32 = AtomicI32::new(0);

/// Chromium's end, as the browser quits. Its pages close on CEF's thread, and Windows has each tell our window, which
/// is this thread's: with this one already waiting for CEF the two waited for each other for good. So messages are
/// answered until the pages are gone; should anything else hang, the process ends all the same, or the next start
/// would find it holding the profile.
pub fn shutdown() {
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, PeekMessageW, MSG, PM_REMOVE};
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(12));
        eprintln!("CEF didn't end in time");
        crate::relaunch_if_asked();
        // Not `exit`: it runs the libraries' own ends, which may wait for what hangs.
        unsafe { let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0); }
    });
    let from = std::time::Instant::now();
    while LIVE.load(Ordering::Relaxed) > 0 && from.elapsed().as_secs() < 5 {
        let mut msg = MSG::default();
        unsafe { while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&msg); } }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    cef::shutdown();
}

/// Top of `main`: CEF's child processes are this executable again, and leave here. Then CEF starts.
/// `None` in the browser process when CEF could not start (no libcef beside the executable, or another copy
/// already running on the same profile).
pub fn boot(sandbox: *mut std::ffi::c_void) -> Option<()> {
    // The first launch only hands Chromium its DevTools pipe and waits, so it goes first: with libcef delay-loaded
    // (build.rs), that process never loads it. Not in CEF's helpers (this executable with a --type), nor in a private
    // window, which has no extensions to load.
    if !crate::store::private() && !std::env::args().any(|a| a.starts_with("--type=")) {
        crate::pipe::open();
    }
    let _ = cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
    let args = cef::args::Args::new();
    // A page's process reads these as frames start, and in the sandbox it can't open a file any more.
    if std::env::args().any(|a| a == "--type=renderer") {
        crate::store::hold(&["adblock/off", "adblock/off_sites", "adblock/engine_cosmetic.dat", "adblock/resources.json", STORE_IDS]);
    }
    let code = execute_process(Some(args.as_main_args()), Some(&mut HelperApp::new()), sandbox.cast());
    if code >= 0 {
        std::process::exit(code);
    }
    // There from the start, for a page's process to hold before the store is ever opened.
    let _ = std::fs::create_dir_all(crate::store::profile());
    let _ = std::fs::File::options().create(true).append(true).open(crate::store::profile().join(STORE_IDS));
    // A restart waits for the copy it replaces to be gone: while it runs, Chromium hands this launch to it.
    if let Some(pid) = std::env::args().find_map(|a| a.strip_prefix("--wait-pid=").and_then(|p| p.parse::<u32>().ok())) {
        use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                WaitForSingleObject(h, 15_000);
                let _ = windows::Win32::Foundation::CloseHandle(h);
            }
        }
    }
    // A private window keeps its data in memory (an empty cache path), in a folder of its own: two browsers can't
    // share one, and the main window may be running.
    let private = crate::store::private();
    if private {
        remove_when_gone(&private_dir());
    }
    if !private { jars::sweep() }
    STARTED.get_or_init(std::time::Instant::now);
    SANDBOXED.store(!sandbox.is_null(), Ordering::Relaxed);
    let root = if private { private_dir() } else { crate::store::profile() };
    let root = root.to_string_lossy();
    let settings = Settings {
        no_sandbox: sandbox.is_null() as i32,
        multi_threaded_message_loop: 1,
        root_cache_path: root.as_ref().into(),
        cache_path: if private { "".into() } else { root.as_ref().into() },
        // Hide My Location's US English reaches the Accept-Language header from the start (the rest follows live).
        accept_language_list: if private && hide_location_saved() { "en-US".into() } else { Default::default() },
        ..Default::default()
    };
    HIDE_LOCATION.store(hide_location_saved(), Ordering::Relaxed);
    // A private window loads them only when Settings › Extensions allows it.
    // A private window without its own extensions still blocks ads: the bundled uBO Lite comes along (ext.rs).
    BUNDLED_ONLY.store(private && !private_extensions_saved(), Ordering::Relaxed);
    let dirs = if bundled_only() {
        crate::ext::installed().into_iter().filter(|i| i.enabled && crate::ext::is_bundled(i)).map(|i| i.dir).collect()
    } else {
        crate::ext::enabled_dirs()
    };
    let extensions: Vec<String> = dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect();
    // The pages in WebView2 have them too (zgx-desktop's webview2.rs), by id and folder.
    let edge = crate::ext::installed().into_iter().filter(|i| dirs.contains(&i.dir)).map(|i| format!("{}={}", i.id, i.dir.display()));
    std::env::set_var("PERSEUS_EDGE_EXTENSIONS", edge.collect::<Vec<_>>().join("|"));
    let mut app = ShellApp::new(extensions);
    (initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), sandbox.cast()) == 1).then_some(())
}

static SANDBOXED: AtomicBool = AtomicBool::new(false);
static BUNDLED_ONLY: AtomicBool = AtomicBool::new(false);
/// A private window that Settings › Extensions keeps them out of: only the bundled uBO Lite loaded.
pub fn bundled_only() -> bool { BUNDLED_ONLY.load(Ordering::Relaxed) }

fn private_extensions_saved() -> bool { crate::store::load_settings().iter().any(|(k, v)| k == "private_extensions" && v == "1") }

fn hide_location_saved() -> bool { crate::store::load_settings().iter().any(|(k, v)| k == "hide_location" && v == "1") }

/// A private window's folder, removed once it closes.
pub fn private_dir() -> std::path::PathBuf { std::env::temp_dir().join(format!("Perseus Private {}", std::process::id())) }

/// Has a hidden PowerShell remove `dir` once this process has ended. Started before CEF: libcef keeps files there open
/// to the end, and a process started later would inherit those handles and hold the files itself.
fn remove_when_gone(dir: &std::path::Path) {
    use std::os::windows::process::CommandExt as _;
    let dir = dir.display().to_string().replace('\'', "''");
    let script = format!("Wait-Process -Id {}; for ($i = 0; $i -lt 30; $i++) {{ Remove-Item -LiteralPath '{dir}' -Recurse -Force -ErrorAction SilentlyContinue; if (-not (Test-Path -LiteralPath '{dir}')) {{ break }}; Start-Sleep 1 }}", std::process::id());
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn();
}

/// The installed extensions' ids, as JSON: written as a tab goes to the Web Store, for the store's page process.
const STORE_IDS: &str = "store_ids.json";

/// The renderer's popup browsers (`Web::open_fitted`).
static POPUPS: Mutex<std::collections::BTreeSet<i32>> = Mutex::new(std::collections::BTreeSet::new());
/// Chromium installs `chrome` after the context is made, so this waits for its `tabs` (a timer tick, before the
/// popup's own scripts run) and then says the popup is in no tab.
const EXT_SHIM: &str = include_str!("ext_bridge/shim.js");
const EXT_TABS: &str = include_str!("ext_bridge/tabs.js");
const POPUP_SCRIPT: &str = "(()=>{let n=0;const fix=()=>{const t=globalThis.chrome&&chrome.tabs;if(t){t.getCurrent=function(cb){if(cb){cb(undefined);return}return Promise.resolve(undefined)};return}if(++n<200)setTimeout(fix,0)};fix()})()";

wrap_render_process_handler! {
    struct StoreRenderer;

    impl RenderProcessHandler {
        fn on_browser_created(&self, browser: Option<&mut Browser>, extra_info: Option<&mut DictionaryValue>) {
            if let (Some(b), Some(d)) = (browser, extra_info) {
                if d.bool(Some(&"popup".into())) != 0 {
                    POPUPS.lock().unwrap().insert(b.identifier());
                }
            }
        }

        /// The Web Store's stand-in goes in as each of its pages' script context is made, before the store's own code
        /// keeps hold of Chromium's installer (put in at load end it came too late, and the store's button crashed).
        /// The ad blocker's part in a page goes in there too, before the page's scripts: uBO's scriptlets for the site,
        /// then the script that hides what's left of the ads.
        fn on_context_created(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            let (Some(frame), Some(context)) = (frame, context) else { return };
            let url = userfree(&frame.url());
            let top = _browser.as_ref().and_then(|b| b.main_frame()).map(|f| userfree(&f.url())).filter(|u| !u.is_empty()).unwrap_or_else(|| url.clone());
            // The process the frame is in, for its tab's memory (`Web::memory`).
            if let Some(mut m) = process_message_create(Some(&"pid".into())) {
                if let Some(l) = m.argument_list() { l.set_int(0, std::process::id() as i32); }
                frame.send_process_message(ProcessId::BROWSER, Some(&mut m));
            }
            if url.starts_with("chrome-extension://") && _browser.is_some_and(|b| POPUPS.lock().unwrap().contains(&b.identifier())) {
                // Chrome's popup isn't in a tab: extensions (Bitwarden) size themselves only when `tabs.getCurrent` says so.
                let (mut value, mut exception) = (None, None);
                context.eval(Some(&POPUP_SCRIPT.into()), Some(&"perseus:popup".into()), 1, Some(&mut value), Some(&mut exception));
            }
            if url.starts_with("devtools://") && frame.is_main() != 0 { tell(context, &["dock"], devtools::DOCK_SCRIPT) }
            if url.starts_with("chrome-extension://") && frame.is_main() != 0 {
                // An extension's page here is in no Chrome window: "the current window" failed, and Bitwarden's popup
                // stopped starting on it (a spinner for good). The bridge's script answers for one, before the page's own.
                let script = format!("(()=>{{let n=0;const go=()=>{{if(globalThis.chrome&&chrome.windows&&chrome.windows.create&&chrome.runtime&&chrome.runtime.getURL){{{EXT_TABS}\n{EXT_SHIM}}}else if(++n<200)setTimeout(go,0)}};go()}})()");
                let (mut value, mut exception) = (None, None);
                context.eval(Some(&script.as_str().into()), Some(&"perseus:bridge".into()), 1, Some(&mut value), Some(&mut exception));
            }
            if url.starts_with("http") {
                let (mut value, mut exception) = (None, None);
                context.eval(Some(&ACTIONS_HOOK.into()), Some(&"perseus:media".into()), 1, Some(&mut value), Some(&mut exception));
                let script = MEDIA_SCRIPT.replace("FRAME", &userfree(&frame.identifier()));
                let (mut value, mut exception) = (None, None);
                context.eval(Some(&script.as_str().into()), Some(&"perseus:media".into()), 1, Some(&mut value), Some(&mut exception));
                // In frames too: a maker's page may have its configurator in one. The answer goes back to the frame named.
                let script = DEVICE_SCRIPT.replace("FRAME", &userfree(&frame.identifier()));
                let (mut value, mut exception) = (None, None);
                context.eval(Some(&script.as_str().into()), Some(&"perseus:devices".into()), 1, Some(&mut value), Some(&mut exception));
                tell(context, &["login", "signup"], LOGIN_SCRIPT);
                tell(context, &["form"], &crate::autofill::detect());
                if frame.is_main() != 0 {
                    // shortcut: a frame's own print() still does nothing, as only whole pages are made a PDF.
                    tell(context, &["print"], PRINT_SCRIPT);
                    let script = crate::mailcodes::FIELD_SCRIPT.replace("PREFIX", &CODE_PREFIX.escape_unicode().to_string());
                    let (mut value, mut exception) = (None, None);
                    context.eval(Some(&script.as_str().into()), Some(&"perseus:codes".into()), 1, Some(&mut value), Some(&mut exception));
                }
            }
            if let Some((scriptlets, page, exceptions)) = crate::blocker::frame_rules(&url, &top) {
                let (mut value, mut exception) = (None, None);
                if !scriptlets.is_empty() {
                    context.eval(Some(&scriptlets.as_str().into()), Some(&"perseus:scriptlets".into()), 1, Some(&mut value), Some(&mut exception));
                }
                let (mut cosmetic, mut exception) = (None, None);
                context.eval(Some(&crate::blocker::COSMETIC.into()), Some(&"perseus:cosmetic".into()), 1, Some(&mut cosmetic), Some(&mut exception));
                if let Some(cosmetic) = cosmetic.filter(|f| f.is_function() != 0) {
                    let names = v8_value_create_function(Some(&"names".into()), Some(&mut GenericNames::new(exceptions)));
                    let page = v8_value_create_string(Some(&page.as_str().into()));
                    cosmetic.execute_function_with_context(Some(context), None, Some(&[names, page]));
                }
            }
            if !url.starts_with("https://chromewebstore.google.com/") {
                return;
            }
            let ids = crate::store::held(STORE_IDS).and_then(|b| String::from_utf8(b).ok()).filter(|s| !s.is_empty());
            let script = STORE_SCRIPT.replace("__INSTALLED__", &ids.unwrap_or_else(|| "[]".into()));
            let (mut value, mut exception) = (None, None);
            context.eval(Some(&script.as_str().into()), Some(&"perseus:store".into()), 1, Some(&mut value), Some(&mut exception));
        }
    }
}

/// A form that takes an address or a card: a number of its own, which kind, its site and its frame.
#[derive(Clone, PartialEq, Debug)]
pub struct Form { pub n: u32, pub kind: String, pub origin: String, pub frame: String }

/// Runs `script`, a function, with one for each of `names` that sends it and what it's called with to the browser process. A page can't
/// reach it, and the browser process knows itself which frame a message is from.
fn tell(context: &mut V8Context, names: &[&str], script: &str) {
    let (mut run, mut exception) = (None, None);
    context.eval(Some(&script.into()), Some(&"perseus:tell".into()), 1, Some(&mut run), Some(&mut exception));
    let Some(run) = run.filter(|f| f.is_function() != 0) else { return };
    let told: Vec<_> = names.iter().map(|n| v8_value_create_function(Some(&(*n).into()), Some(&mut Tell::new()))).collect();
    run.execute_function_with_context(Some(context), None, Some(&told));
}
wrap_v8_handler! {
    struct Tell;

    impl V8Handler {
        fn execute(&self, name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, _retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> ::std::os::raw::c_int {
            let (Some(frame), Some(mut message)) = (v8_context_get_current_context().and_then(|c| c.frame()), process_message_create(name)) else { return 1 };
            if let Some(list) = message.argument_list() {
                for (i, v) in arguments.unwrap_or_default().iter().flatten().enumerate() {
                    if v.is_string() != 0 { list.set_string(i, Some(&userfree(&v.string_value()).as_str().into())); }
                }
            }
            frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
            1
        }
    }
}

// The cosmetic script's `names`: the generic rules' selectors for the class and id names a frame shows.
wrap_v8_handler! {
    struct GenericNames {
        exceptions: std::collections::HashSet<String>,
    }

    impl V8Handler {
        fn execute(&self, _name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> ::std::os::raw::c_int {
            let names = arguments.and_then(|a| a.first().cloned().flatten()).map(|v| userfree(&v.string_value())).unwrap_or_default();
            if let Some(r) = retval {
                *r = v8_value_create_string(Some(&crate::blocker::generic_selectors(&names, &self.exceptions).as_str().into()));
            }
            1
        }
    }
}

wrap_app! {
    struct HelperApp;

    impl App {
        fn render_process_handler(&self) -> Option<RenderProcessHandler> { Some(StoreRenderer::new()) }
    }
}

wrap_app! {
    struct ShellApp {
        extensions: Vec<String>,
    }

    impl App {
        /// Hands Chromium the installed extensions (it forgets them between runs), in the browser process only.
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let Some(line) = command_line else { return };
            if process_type.is_some_and(|k| !k.to_string().is_empty()) {
                return;
            }
            crate::pipe::add_switches(line);
            // For development: PERSEUS_DEBUG_PORT=9333 opens DevTools on that local port, to watch pages and extensions.
            if let Some(port) = std::env::var("PERSEUS_DEBUG_PORT").ok().filter(|p| p.parse::<u16>().is_ok()) {
                line.append_switch_with_value(Some(&"remote-debugging-port".into()), Some(&port.as_str().into()));
            }
            // Text a site puts on a layer of its own (YouTube, X) loses ClearType, in Chrome too, and no switch keeps it. At
            // Windows' gamma its grey edges came out thick and jagged on dark pages; at 1.4 they are softer.
            line.append_switch_with_value(Some(&"text-gamma".into()), Some(&"1.4".into()));
            // Outside the sandbox (main.rs) CEF 158's GPU process dies at start with DirectComposition on AMD, 6 times, and
            // Chromium then renders everything on the CPU; so it's off there only. In it, it doesn't.
            // PERSEUS_DCOMP=1 keeps it on anyway.
            if !SANDBOXED.load(Ordering::Relaxed) && amd_gpu() && std::env::var_os("PERSEUS_DCOMP").is_none_or(|v| v != "1") {
                line.append_switch(Some(&"disable-direct-composition".into()));
            }
            let name: CefString = "disable-features".into();
            let mut off = CefString::from(&line.switch_value(Some(&name))).to_string();
            // Google's one-tap sign-in (FedCM) crashed the browser on a click: Chrome's dialog for it hangs off a
            // Chrome window these tabs don't have (the gpui build found the same; so does CEF 158 in the sandbox, as the
            // dialog opens). Sites fall back to their own sign-in.
            off = with_feature(&off, "FedCm");
            // Chromium's own move to https: where a site has none it cancels the load (-20) to show a warning these tabs
            // can't. guard.rs does it, with a warning of ours.
            for feature in ["HttpsUpgrades", "HttpsFirstBalancedMode", "HttpsFirstBalancedModeAutoEnable"] { off = with_feature(&off, feature); }
            // Settings › Performance › Instant back and forward, off.
            if saved_setting("instant_back") == "0" {
                off = with_feature(&off, "BackForwardCache");
            }
            if !self.extensions.is_empty() {
                line.append_switch_with_value(Some(&"load-extension".into()), Some(&self.extensions.join(",").as_str().into()));
                // Chromium 137 on turns `--load-extension` off unless this feature is.
                off = with_feature(&off, "DisableLoadExtensionCommandLineSwitch");
            }
            line.append_switch_with_value(Some(&name), Some(&off.as_str().into()));
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> { Some(ShellProcess::new()) }
    }
}

wrap_browser_process_handler! {
    struct ShellProcess;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) { crate::devices::apply(); notices::watch() }

        /// The browser started again while running (another launch, or a restart that came too soon): Chromium hands
        /// us its command line and, left to its default, opens a Chrome window of its own. The window comes forward.
        fn on_already_running_app_relaunch(&self, command_line: Option<&mut CommandLine>, _current_directory: Option<&CefString>) -> ::std::os::raw::c_int {
            let mut list = CefStringList::default();
            if let Some(c) = command_line {
                c.arguments(Some(&mut list));
            }
            push(Event::Relaunched(crate::default_browser::links(strings(&list))));
            1
        }

        /// The client of a browser Chromium makes by itself, as an extension's `chrome.tabs.create` (a welcome page on
        /// install) or the store's install: without one it is a Chrome window. Its page becomes a tab instead.
        fn default_client(&self) -> Option<Client> { Some(StrayClient::new(StrayRequests::new())) }
    }
}

wrap_client! {
    struct StrayClient {
        requests: RequestHandler,
    }

    impl Client {
        fn request_handler(&self) -> Option<RequestHandler> { Some(self.requests.clone()) }
    }
}

wrap_request_handler! {
    struct StrayRequests {}

    impl RequestHandler {
        fn on_before_browse(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, _user_gesture: ::std::os::raw::c_int, _is_redirect: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            if !frame.is_some_and(|f| f.is_main() != 0) {
                return 0;
            }
            let url = request.map(|r| userfree(&r.url())).unwrap_or_default();
            // DevTools opens in a window of its own, as it should.
            if url.starts_with("devtools://") {
                return 0;
            }
            if stray_url_is_a_page(&url) && !startup_page_seen(&url) {
                push(Event::OpenTab(url));
            }
            if let Some(h) = browser.and_then(|b| b.host()) {
                h.close_browser(1);
            }
            1
        }
    }
}

/// Whether a page Chromium opened by itself is worth a tab: not its blank new tab.
static STARTED: OnceLock<std::time::Instant> = OnceLock::new();
/// Chromium forgets the extensions between runs (ext.rs), so each start tells them they were just installed, and
/// some (1Password) open their welcome page every time. A page an extension opens in the first seconds after start
/// opens the first time only: the next starts it's known (startup_pages.txt, its address without query or fragment).
fn startup_page_seen(url: &str) -> bool {
    if STARTED.get().is_none_or(|t| t.elapsed().as_secs() > 20) {
        return false;
    }
    let key = url.split(['?', '#']).next().unwrap_or(url);
    let known = crate::store::read_pref("startup_pages.txt");
    if known.lines().any(|l| l == key) {
        return true;
    }
    crate::store::write_pref("startup_pages.txt", &format!("{known}{key}\n"));
    false
}

fn stray_url_is_a_page(url: &str) -> bool { !(url.is_empty() || url.starts_with("chrome://newtab") || url.starts_with("chrome-search://") || url == "about:blank") }

/// A comma-separated feature list with one more on it, once: CEF puts features of its own in `disable-features`
/// (from 158, `AperitifHelpers`, without which no helper process starts), and they have to stay.
fn with_feature(already: &str, feature: &str) -> String {
    let mut features: Vec<&str> = already.split(',').map(str::trim).filter(|f| !f.is_empty()).collect();
    if !features.contains(&feature) {
        features.push(feature);
    }
    features.join(",")
}

/// Settings › Appearance › Zoom (a percent) as CEF's zoom level (1.2 to the level is the scale).
fn default_zoom() -> f64 {
    let pct: f64 = saved_setting("zoom").parse().unwrap_or(100.0);
    if (pct - 100.0).abs() < 0.5 { 0.0 } else { (pct / 100.0).ln() / 1.2f64.ln() }
}

fn saved_setting(key: &str) -> String { crate::store::load_settings().into_iter().find(|(k, _)| k == key).map(|(_, v)| v).unwrap_or_default() }

// ---------------------------------------------------------------- the pages

#[derive(PartialEq)]
struct Placed {
    rect: RECT,
    /// Cut-outs in the window's own pixels, each with its corner radius.
    cuts: Vec<(RECT, i32)>,
    radius: i32,
    round_top: bool,
}

pub struct Page {
    state: Shared,
    /// Shown by WebView2 (ui/edge.luau) rather than a CEF browser: `state` is what the interface reports of it.
    edge: bool,
    /// What the window was last given: shown rect, cut-outs and rounding, or hidden.
    placed: Option<Placed>,
    /// Whether Chromium was last told the page is seen (`place`).
    told: Option<bool>,
}

/// Has the page say its own words, `most` letters of them, `wait` ms from now, as the note `note`.
pub fn page_text(note: &str, most: u32, wait: u32) -> String {
    include_str!("page_scripts/ask_text.js").replace("__NOTE__", note).replace("__MOST__", &most.to_string()).replace("__WAIT__", &wait.to_string())
}

fn client(state: &Shared) -> Client {
    PageClient::new(
        state.clone(),
        PageDisplay::new(state.clone()),
        PageLoad::new(state.clone()),
        PageLife::new(state.clone()),
        PageKeys::new(state.clone()),
        PageMenuHandler::new(state.clone()),
        PageDownloads::new(state.clone()),
        PagePermissions::new(state.clone()),
        PageFind::new(state.clone()),
        PageFocus::new(state.clone()),
        PageRequests::new(BlockRequests::new(), state.clone()),
        PageFrames::new(state.clone()),
    )
}

wrap_request_handler! {
    struct PageRequests {
        block: ResourceRequestHandler,
        state: Shared,
    }

    impl RequestHandler {
        /// Another app's link (apps.rs) is asked about, and the page stays; a frame in it needs a click to be heard.
        /// A DRM site (drm.rs) goes to WebView2: CEF's page stays put, and its tab reopens the site there.
        fn on_before_browse(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, user_gesture: ::std::os::raw::c_int, is_redirect: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            let Some(frame) = frame else { return 0 };
            let main = frame.is_main() != 0;
            let url = request.map(|r| userfree(&r.url())).unwrap_or_default();
            // shortcut: in split view the page just stays, with no warning drawn; needs broken.luau in each half.
            let why = if crate::guard::dangerous(&url) { DANGEROUS } else if main && crate::focus::blocks(&url) { FOCUS } else { 0 };
            if why != 0 {
                if main {
                    let mut s = self.state.lock().unwrap();
                    // A tab opened on it has no page to go back to: it is this address.
                    if matches!(userfree(&frame.url()).as_str(), "" | "about:blank") { s.url = url.clone() }
                    (s.broke, s.stopped, s.loading) = (why, url, false);
                    drop(s);
                    wake();
                }
                return 1;
            }
            if main && is_redirect == 0 { self.state.lock().unwrap().upgraded = None }
            if main && url.starts_with("https://chromewebstore.google.com/") {
                let ids: Vec<String> = crate::ext::installed().into_iter().map(|i| i.id).collect();
                let _ = std::fs::write(crate::store::profile().join(STORE_IDS), serde_json::json!(ids).to_string());
            }
            if main || user_gesture != 0 {
                let shown = userfree(&frame.url());
                let by = if main && (is_redirect != 0 || origin_of(&shown).is_none()) { self.state.lock().unwrap().going.clone() } else { shown };
                if app_link(&self.state, &url, &by, user_gesture != 0) { return 1 }
            }
            if main && origin_of(&url).is_some() { self.state.lock().unwrap().going = url.clone() }
            if !main || self.state.lock().unwrap().fit {
                return 0;
            }
            if !crate::drm::wants_edge(&url) {
                return 0;
            }
            push_from(&self.state, Event::SwitchEngine(self.state.clone(), url));
            1
        }

        /// A middle click or Ctrl+click on a link: a new tab, behind this one or (with Shift) in front, as Chrome does.
        fn on_open_urlfrom_tab(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, target_url: Option<&CefString>, target_disposition: WindowOpenDisposition, user_gesture: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            let url = string(target_url);
            if url.is_empty() {
                return 0;
            }
            if user_gesture != 0 && app_link(&self.state, &url, &frame.map(|f| userfree(&f.url())).unwrap_or_default(), true) {
                return 1;
            }
            if target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB {
                push_from(&self.state, Event::OpenTabBehind(url));
            } else if target_disposition == WindowOpenDisposition::NEW_FOREGROUND_TAB || target_disposition == WindowOpenDisposition::NEW_WINDOW {
                push_from(&self.state, Event::OpenTab(url));
            } else {
                return 0;
            }
            1
        }

        /// The page's process died (a crash, no memory left): the shell says so over it (ui/broken.luau).
        fn on_render_process_terminated(&self, _browser: Option<&mut Browser>, _status: TerminationStatus, error_code: ::std::os::raw::c_int, _error_string: Option<&CefString>) {
            eprintln!("a page's process ended: {error_code}");
            let mut s = self.state.lock().unwrap();
            (s.broke, s.loading) = (CRASHED, false);
            drop(s);
            wake();
        }

        fn resource_request_handler(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _request: Option<&mut Request>, is_navigation: ::std::os::raw::c_int, is_download: ::std::os::raw::c_int, _request_initiator: Option<&CefString>, _disable_default_handling: Option<&mut ::std::os::raw::c_int>) -> Option<ResourceRequestHandler> {
            if is_navigation != 0 || is_download != 0 { return Some(SecureNavigation::new(self.state.clone())) }
            Some(self.block.clone())
        }
    }
}

wrap_resource_request_handler! {
    struct SecureNavigation {
        state: Shared,
    }

    impl ResourceRequestHandler {
        /// A page's address goes as https (on CEF's IO thread): changing it here is a redirect to Chromium, a server's
        /// redirect back to http included. A form being sent keeps its address, as a redirect would lose what's in it.
        fn on_before_resource_load(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, _callback: Option<&mut Callback>) -> ReturnValue {
            let Some(request) = request.filter(|r| r.resource_type() == ResourceType::MAIN_FRAME && userfree(&r.method()) != "POST") else { return ReturnValue::CONTINUE };
            let url = userfree(&request.url());
            if let Some(https) = crate::guard::upgrade(&url) {
                self.state.lock().unwrap().upgraded = Some(url);
                request.set_url(Some(&https.as_str().into()));
            }
            ReturnValue::CONTINUE
        }
    }
}

wrap_resource_request_handler! {
    struct BlockRequests {}

    impl ResourceRequestHandler {
        /// The ad blocker's say on each of a page's requests (on CEF's IO thread).
        fn on_before_resource_load(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, _callback: Option<&mut Callback>) -> ReturnValue {
            let Some(request) = request else { return ReturnValue::CONTINUE };
            let kind = match request.resource_type() {
                ResourceType::MAIN_FRAME => return ReturnValue::CONTINUE,
                ResourceType::SUB_FRAME => "sub_frame",
                ResourceType::STYLESHEET => "stylesheet",
                ResourceType::SCRIPT => "script",
                ResourceType::IMAGE | ResourceType::FAVICON => "image",
                ResourceType::FONT_RESOURCE => "font",
                ResourceType::OBJECT | ResourceType::PLUGIN_RESOURCE => "object",
                ResourceType::MEDIA => "media",
                ResourceType::XHR => "xmlhttprequest",
                ResourceType::PING => "ping",
                ResourceType::CSP_REPORT => "csp_report",
                _ => "other",
            };
            if _browser.and_then(|b| b.main_frame()).is_some_and(|f| crate::blocker::off_for(&userfree(&f.url()))) {
                return ReturnValue::CONTINUE;
            }
            let source = frame.map(|f| userfree(&f.url())).filter(|u| !u.is_empty()).unwrap_or_else(|| userfree(&request.referrer_url()));
            if crate::blocker::should_block(&userfree(&request.url()), &source, kind) { ReturnValue::CANCEL } else { ReturnValue::CONTINUE }
        }
    }
}

/// Where the last page was shown (left, top, width, height in pixels): new pages start there, at that size.
static PAGE_BOUNDS: Mutex<(i32, i32, i32, i32)> = Mutex::new((0, 0, 0, 0));

/// A new page's window: hidden until `Web::layout` places it, at the size pages have, so it loads at its own size;
/// made at 0×0 and sized after, a site (X) laid itself out twice and the window seemed to resize as it opened.
fn child_of(parent: isize) -> WindowInfo {
    let (x, y, width, height) = *PAGE_BOUNDS.lock().unwrap();
    let mut info = WindowInfo { runtime_style: RuntimeStyle::ALLOY, ..Default::default() }
        .set_as_child(cef::sys::HWND(parent as _), &cef::Rect { x, y, width, height });
    info.style &= !0x1000_0000; // WS_VISIBLE
    info
}

pub struct Web {
    parent: HWND,
    pages: HashMap<u32, Page>,
    /// Whether egui had the keyboard last frame.
    shell_typing: bool,
    /// Tabs muted: their page starts muted each time it opens (a sleeping or restored tab's too).
    muted: std::collections::HashSet<u32>,
    private: bool,
    /// Each tab's jar (jars.rs), and the space in front's, for a tab just made and extensions' popups.
    jars: HashMap<u32, String>,
    jar: String,
    /// What its WebView2 pages are to do, until the host takes it.
    told: std::cell::RefCell<Vec<EdgeCommand>>,
}

impl Web {

    /// For a host other than egui (the zgx shell): `wake` asks its window for a frame.
    pub fn with_wake(wake: Box<dyn Fn() + Send + Sync>, parent: Option<isize>, private: bool) -> Web {
        let _ = WAKE.set(wake);
        if private { start_private() }
        Web { parent: HWND(parent.unwrap_or(0) as _), pages: HashMap::new(), shell_typing: false, muted: Default::default(), private, jars: Default::default(), jar: String::new(), told: Default::default() }
    }

    fn edge(&self, id: u32, command: &'static str, arg: impl Into<String>) {
        self.told.borrow_mut().push((id, command, arg.into()));
        wake();
    }
    /// WebView2's own mute for tab `id`: zgx-desktop's webview2.rs takes this script as `SetIsMuted`, not as script.
    fn edge_mute(&self, id: u32, muted: bool) { self.edge(id, "run", format!("/*zgx:mute*/{muted}")) }
    pub fn edge_commands(&self) -> Vec<EdgeCommand> { std::mem::take(&mut *self.told.borrow_mut()) }

    /// Lets tab `id`'s page go to another window's (`take_in`), as it is. None for one that can't: WebView2's, or one
    /// still being made; it's closed, and its tab opens it again there.
    pub fn give(&mut self, id: u32) -> Option<Page> {
        let made = self.pages.get(&id).is_some_and(|p| !p.edge && p.state.lock().unwrap().browser.is_some());
        if !made {
            self.close(id);
            return None;
        }
        self.close_devtools(id);
        self.pages.remove(&id)
    }

    pub fn take_in(&mut self, id: u32, page: Page) {
        let hwnd = page.state.lock().unwrap().browser.as_ref().and_then(|b| b.0.host()).map(|h| HWND(h.window_handle().0 as _));
        page.state.lock().unwrap().parent = self.parent.0 as isize;
        if let Some(h) = hwnd {
            unsafe {
                // Out of sight until it's placed here.
                let _ = ShowWindow(h, SW_HIDE);
                let _ = SetParent(h, Some(self.parent));
            }
        }
        self.pages.insert(id, Page { placed: None, told: None, ..page });
    }

    /// Shows `url` in tab `id`, making its browser if it has none.
    pub fn open(&mut self, id: u32, url: &str) { self.open_with(id, url, false) }

    /// `url` in a page that sizes itself to its content (an extension's popup), between 120×60 and 800×600.
    pub fn open_fitted(&mut self, id: u32, url: &str) { self.open_with(id, url, true) }

    fn open_with(&mut self, id: u32, url: &str, fit: bool) {
        // One focus mode stops is stopped in CEF, before it goes anywhere.
        let on_edge = !fit && crate::drm::wants_edge(url) && !crate::focus::blocks(url);
        // Going to the other engine's site: this one's page goes, the other's comes. Its history can't follow, so
        // the new page remembers the address it left: for Back (`came_from`), or for Forward when Back brought it.
        let (mut came_from, mut forward_to) = (None, None);
        if let Some(p) = self.pages.get(&id).filter(|p| p.edge != on_edge) {
            let s = p.state.lock().unwrap();
            let left = (!s.url.is_empty()).then(|| s.url.clone());
            if s.leaving_back { forward_to = left } else { came_from = left }
            drop(s);
            self.close(id);
        }
        let (back, forward) = (came_from.is_some(), forward_to.is_some());
        if on_edge {
            match self.pages.get(&id) {
                Some(_) => self.edge(id, "load", url),
                None => {
                    let state: Shared = Arc::new(Mutex::new(PageState { url: url.into(), parent: self.parent.0 as isize, private: self.private, loading: true, came_from, back, forward_to, forward, ..Default::default() }));
                    self.pages.insert(id, Page { state, placed: None, told: None, edge: true });
                    self.edge(id, "open", url);
                    if self.muted.contains(&id) { self.edge_mute(id, true) }
                }
            }
            return;
        }
        if let Some(page) = self.pages.get(&id) {
            if let Some(frame) = self.browser(page).and_then(|b| b.main_frame()) {
                frame.load_url(Some(&url.into()));
            }
            return;
        }
        // Perseus' own pages (its extension, the ad blocker's settings) work on the shared ones.
        let jar = if id == crate::EXT_CORE || id == crate::EXT_UBOL { String::new() } else { self.jars.get(&id).unwrap_or(&self.jar).clone() };
        let state: Shared = Arc::new(Mutex::new(PageState { url: url.into(), parent: self.parent.0 as isize, private: self.private, jar: jar.clone(), loading: true, fit, muted: self.muted.contains(&id), came_from, back, forward_to, forward, ..Default::default() }));
        let settings = BrowserSettings { background_color: 0xFF_FF_FF_FF, ..Default::default() };
        // A popup is told so in its renderer (`POPUPS`), where it is shown as Chrome shows one.
        let mut extra = fit.then(dictionary_value_create).flatten();
        if let Some(d) = &extra {
            d.set_bool(Some(&"popup".into()), 1);
        }
        let Some(mut context) = jars::context_in(self.private, &jar).map(Some) else { return eprintln!("no profile for this space") };
        browser_host_create_browser(Some(&child_of(self.parent.0 as isize)), Some(&mut client(&state)), Some(&url.into()), Some(&settings), extra.as_mut(), context.as_mut());
        self.pages.insert(id, Page { state, placed: None, told: None, edge: false });
    }

    /// The tabs' jars, and the space in front's. A page that has another's (its tab changed space) closes: it opens again
    /// with its new space's sign-ins.
    pub fn set_jars(&mut self, front: &str, tabs: impl Iterator<Item = (u32, String)>) {
        self.jar = front.into();
        self.jars = tabs.collect();
        let moved: Vec<u32> = self.pages.iter().filter(|(id, p)| !p.edge && self.jars.get(id).is_some_and(|j| *j != p.state.lock().unwrap().jar)).map(|(id, _)| *id).collect();
        for id in moved { self.close(id) }
    }

    /// Gives tab `id` the browser CEF made for a page's popup.
    pub fn adopt(&mut self, id: u32, state: Shared) { self.pages.insert(id, Page { state, placed: None, told: None, edge: false }); }

    fn browser(&self, page: &Page) -> Option<Browser> { page.state.lock().unwrap().browser.as_ref().map(|b| b.0.clone()) }

    fn with(&self, id: u32, f: impl FnOnce(&Browser)) {
        if let Some(b) = self.pages.get(&id).and_then(|p| self.browser(p)) {
            f(&b);
        }
    }

    fn host(&self, id: u32, f: impl FnOnce(&BrowserHost)) { self.with(id, |b| if let Some(h) = b.host() { f(&h) }) }

    /// Takes a picture of tab `id`'s page as it shows (DevTools' screenshot, a JPEG) and keeps it at `path`.
    pub fn snapshot(&self, id: u32, path: std::path::PathBuf) { self.shoot(id, path, r#"{"format":"jpeg","quality":70}"#) }

    /// The same at full quality, a PNG: the screenshot a person takes.
    pub fn capture(&self, id: u32, path: std::path::PathBuf) { self.shoot(id, path, r#"{"format":"png"}"#) }

    fn shoot(&self, id: u32, path: std::path::PathBuf, params: &str) {
        let Some(b) = self.pages.get(&id).and_then(|p| self.browser(p)) else { return };
        let mid = NEXT_SNAP.fetch_add(1, Ordering::Relaxed);
        SNAPS.lock().unwrap().push((mid, path));
        let json = format!(r#"{{"id":{mid},"method":"Page.captureScreenshot","params":{params}}}"#);
        post_task(ThreadId::UI, Some(&mut SendDevTools::new(AnyThread(b), json)));
    }

    /// Turns Hide My Location on or off for the pages to come, and in every open one of a private window.
    pub fn set_hide_location(&self, on: bool) {
        HIDE_LOCATION.store(on, Ordering::Relaxed);
        if !self.private { return }
        for p in self.pages.values() {
            if let Some(b) = self.browser(p) {
                post_task(ThreadId::UI, Some(&mut Cloak::new(AnyThread(b), on)));
            }
        }
    }

    pub fn back(&self, id: u32) {
        // No history of this engine's own: back to the other's page it came from (`came_from`).
        if let Some(p) = self.pages.get(&id) {
            let mut s = p.state.lock().unwrap();
            if let Some(url) = s.came_from.clone().filter(|_| !s.own_back) {
                s.leaving_back = true;
                drop(s);
                return push_from(&p.state, Event::SwitchEngine(p.state.clone(), url));
            }
        }
        if self.on_edge(id) { self.edge(id, "back", "") } else { self.with(id, |b| b.go_back()) }
    }
    pub fn forward(&self, id: u32) {
        // No history of this engine's own: forward to the other's page Back left (`forward_to`).
        if let Some(p) = self.pages.get(&id) {
            let s = p.state.lock().unwrap();
            if let Some(url) = s.forward_to.clone().filter(|_| !s.own_forward) {
                drop(s);
                return push_from(&p.state, Event::SwitchEngine(p.state.clone(), url));
            }
        }
        if self.on_edge(id) { self.edge(id, "forward", "") } else { self.with(id, |b| b.go_forward()) }
    }
    pub fn reload(&self, id: u32) { if self.on_edge(id) { self.edge(id, "reload", "") } else { self.with(id, |b| b.reload()) } }
    /// "Open anyway" on a warning (guard.rs): the site is let through and opened.
    pub fn proceed(&mut self, id: u32) {
        let Some((why, url)) = self.read(id, |s| (s.broke, s.stopped.clone())).filter(|(why, _)| [INSECURE, DANGEROUS, FOCUS].contains(why)) else { return };
        crate::guard::allow(why, &url);
        self.open(id, &url);
    }
    /// "Go back" on a warning that stopped the page from leaving: it's still there, and shows again.
    pub fn leave(&self, id: u32) {
        if let Some(p) = self.pages.get(&id) { p.state.lock().unwrap().broke = 0 }
        wake();
    }
    pub fn stop(&self, id: u32) { if self.on_edge(id) { self.edge(id, "stop", "") } else { self.with(id, |b| b.stop_load()) } }

    /// Whether tab `id` is shown by WebView2.
    pub fn on_edge(&self, id: u32) -> bool { self.pages.get(&id).is_some_and(|p| p.edge) }

    /// What ui/edge.luau saw of tab `id`'s WebView2 page (`url`, `title`, `loading`, `back`, `forward`). Its own
    /// navigations keep it in WebView2, off the DRM sites too: a sign-in's redirects (accounts.spotify.com,
    /// amazon.com/ap/signin) would land in CEF, signed in there and not here. Typing an address moves it (`open`).
    pub fn edge_report(&mut self, id: u32, report: &serde_json::Value) {
        let Some(page) = self.pages.get(&id).filter(|p| p.edge) else { return };
        let mut s = page.state.lock().unwrap();
        let text = |k: &str| report.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let flag = |k: &str| report.get(k).and_then(|v| v.as_bool());
        if let Some(t) = text("title") { s.title = t }
        if let Some(b) = flag("loading") {
            s.loading = b;
            if b { s.broke = 0 }
        }
        if let Some(link) = text("link") { s.link = link }
        if flag("crashed") == Some(true) { (s.broke, s.loading) = (CRASHED, false) }
        if let Some(icon) = text("icon").as_deref().and_then(icon_from_hex) {
            s.icon = Some(icon);
            s.icon_gen += 1;
        }
        if let Some(b) = flag("back") { s.own_back = b; s.back = b || s.came_from.is_some() }
        // What MEDIA_SCRIPT said there (its console line, which ui/edge.luau forwards): the player and the tab's sound.
        if let Some(media) = text("console").as_deref().and_then(parse_media).map(|(_, m)| m) { s.media = media }
        if let Some(b) = flag("forward") { s.own_forward = b; s.forward = b || s.forward_to.is_some() }
        if let Some(url) = text("url").filter(|u| u.starts_with("http")) { (s.secure, s.url) = (url.starts_with("https://"), url) }
    }
    pub fn print(&self, id: u32) {
        let Some((owner, title)) = self.pages.get(&id).map(|p| { let s = p.state.lock().unwrap(); (s.parent, s.title.clone()) }) else { return };
        self.host(id, |h| crate::print::page(h.clone(), owner, title))
    }
    pub fn download(&self, id: u32, url: &str) { self.host(id, |h| h.start_download(Some(&url.into()))) }
    /// Copies the picture at `src`: fetched by the page's browser (its cookies, its cache) and put on the clipboard
    /// here. Asked of the page itself, the clipboard refused: the page isn't focused while the shell's menu is.
    pub fn copy_image(&self, id: u32, src: &str) {
        self.host(id, |h| h.download_image(Some(&src.into()), 0, 0, 0, Some(&mut ImageCopy::new(None))));
    }
    /// Asks the site of a link hovered in tab `id` for its icon, once, with no cookies sent or taken (`is_favicon`).
    pub fn fetch_link_icon(&self, id: u32, link: &str) {
        let (site, scheme) = (host(link), link.split("://").next().unwrap_or_default());
        if !matches!(scheme, "http" | "https") || site.is_empty() || site.contains('@') { return }
        {
            let mut had = LINK_ICONS.lock().unwrap();
            if had.contains_key(&site) { return }
            if had.len() >= 300 { had.clear() }
            had.insert(site.clone(), None);
        }
        self.host(id, |h| h.download_image(Some(&format!("{scheme}://{site}/favicon.ico").as_str().into()), 1, 32, 0, Some(&mut LinkIcon::new(site))));
    }
    /// Asks tab `id` for the picture at `url`, small: it comes in `cover`.
    pub fn fetch_cover(&self, id: u32, url: &str) {
        self.host(id, |h| h.download_image(Some(&url.into()), 0, 256, 0, Some(&mut CoverDownload::new(url.to_string()))));
    }
    /// The same, for the text in it (ocr.rs).
    pub fn copy_image_text(&self, id: u32, src: &str) {
        let Some((parent, lang)) = self.pages.get(&id).map(|p| { let s = p.state.lock().unwrap(); (s.parent, s.lang.clone()) }) else { return };
        let ours = if crate::l10n::is_pt() { "pt" } else { "en" };
        self.host(id, |h| h.download_image(Some(&src.into()), 0, 0, 0, Some(&mut ImageCopy::new(Some((parent, vec![lang, ours.into()]))))));
    }
    /// A picture of tab `id`'s whole page, saved to Downloads (full_page.rs).
    pub fn capture_whole(&self, id: u32, url: &str) {
        let Some(p) = self.pages.get(&id) else { return };
        let Some(b) = self.browser(p) else { return };
        let json = crate::full_page::start(NEXT_SNAP.fetch_add(1, Ordering::Relaxed), p.state.lock().unwrap().parent, host(url));
        post_task(ThreadId::UI, Some(&mut SendDevTools::new(AnyThread(b), json)));
    }
    /// Runs `js` in tab `id`'s page.
    /// Runs `js` as if the person had just pressed something in the page: what Chromium keeps for that (the translator's
    /// download) works, and the page's content security policy doesn't apply.
    pub fn act(&self, id: u32, js: &str) {
        let Some(b) = self.pages.get(&id).and_then(|p| self.browser(p)) else { return };
        let json = serde_json::json!({"id": ACT, "method": "Runtime.evaluate", "params": {"expression": js, "userGesture": true}}).to_string();
        post_task(ThreadId::UI, Some(&mut SendDevTools::new(AnyThread(b), json)));
    }

    pub fn run_js(&self, id: u32, js: &str) { self.with(id, |b| if let Some(f) = b.main_frame() { f.execute_java_script(Some(&js.into()), None, 0) }) }

    /// The memory each open tab's processes hold, in bytes. A process several tabs share is split between them.
    /// shortcut: a process it left but that lives on for other tabs still counts for it; needs Chromium's own list.
    pub fn memory(&self) -> Vec<(u32, u64)> {
        let mut users: HashMap<u32, u64> = HashMap::new();
        let tabs: Vec<(u32, Vec<u32>)> = self.pages.iter().map(|(id, p)| {
            let mut s = p.state.lock().unwrap();
            s.pids.retain(|pid| crate::telemetry::process_memory(*pid) > 0);
            (*id, s.pids.clone())
        }).collect();
        for pid in tabs.iter().flat_map(|t| &t.1) { *users.entry(*pid).or_default() += 1 }
        tabs.into_iter().map(|(id, pids)| (id, pids.iter().map(|p| crate::telemetry::process_memory(*p) / users[p]).sum())).collect()
    }

    /// Which sign-up form tab `id`'s page has (`PageState::signup`).
    pub fn signup(&self, id: u32) -> u32 { self.pages.get(&id).map(|p| p.state.lock().unwrap().signup).unwrap_or(0) }

    /// The origins of the frames in tab `id`'s page.
    pub fn frames(&self, id: u32) -> Vec<String> { self.pages.get(&id).map(|p| p.state.lock().unwrap().frames.clone()).unwrap_or_default() }

    /// Mutes tab `id`'s sound, or lets it be heard again.
    pub fn set_muted(&mut self, id: u32, muted: bool) {
        if muted { self.muted.insert(id); } else { self.muted.remove(&id); }
        if let Some(p) = self.pages.get(&id) {
            p.state.lock().unwrap().muted = muted;
        }
        if self.on_edge(id) { self.edge_mute(id, muted) }
        self.host(id, |h| h.set_audio_muted(muted as i32))
    }

    /// Tells tab `id`'s media to `toggle`, go to `prev` or `next`, or `seek` to `at` seconds (`MEDIA_SCRIPT`).
    pub fn media(&self, id: u32, command: &str, at: f32) {
        let js = format!("window.__perseusMediaDo && window.__perseusMediaDo({}, {at})", serde_json::to_string(command).unwrap_or_default());
        if self.on_edge(id) { self.edge(id, "run", js) } else {
            // To the frame that plays it.
            let frame = self.read(id, |s| s.media_frames.iter().rev().find(|(_, m)| m.playing).or(s.media_frames.last()).map(|(f, _)| f.clone())).flatten();
            self.with(id, |b| if let Some(f) = frame.and_then(|f| b.frame_by_identifier(Some(&f.as_str().into()))).or_else(|| b.main_frame()) { f.execute_java_script(Some(&js.as_str().into()), None, 0) })
        }
        // Seen at once, before the page's answer comes.
        if let Some(p) = self.pages.get(&id) {
            if let Some(m) = p.state.lock().unwrap().media.as_mut() {
                match command {
                    "toggle" => {
                        m.position = m.now();
                        m.at = std::time::Instant::now();
                        m.playing = !m.playing;
                    }
                    "seek" => {
                        m.position = at;
                        m.at = std::time::Instant::now();
                    }
                    _ => {}
                }
            }
        }
    }

    /// Ctrl+Plus, Ctrl+Minus, Ctrl+0: +1, -1, 0. Returns nothing; CEF keeps the level per site.
    /// Settings › Tabs › Picture in picture: the video playing in tab `id` goes into its own window; `at`, the page
    /// menu's Picture in Picture: the video under that point. `toggle` (the menu, the shortcut): a video already in its
    /// window comes back. DevTools' evaluate counts as a gesture, which the page's own request would need.
    pub fn picture_in_picture(&self, id: u32, at: Option<(i32, i32)>, toggle: bool) {
        let Some(b) = self.pages.get(&id).and_then(|p| self.browser(p)) else { return };
        let pick = match at {
            Some((x, y)) => format!("document.elementsFromPoint({x},{y}).find(e=>e.tagName==='VIDEO')||[...document.querySelectorAll('video')].find(v=>!v.paused)"),
            None if toggle => "[...document.querySelectorAll('video')].find(v=>!v.paused&&!v.ended)||document.querySelector('video')".into(),
            None => "[...document.querySelectorAll('video')].find(v=>!v.paused&&!v.ended&&v.readyState>2)".into(),
        };
        let toggle = if toggle { "if(document.pictureInPictureElement){document.exitPictureInPicture().catch(()=>{});return}" } else { "" };
        let js = format!("(()=>{{const v={pick};{toggle}if(v&&!document.pictureInPictureElement&&!v.disablePictureInPicture)v.requestPictureInPicture().catch(()=>{{}})}})()");
        // Chromium makes the window but leaves it hidden unless the page itself was just pressed (DevTools' gesture lets
        // the request through, not the window): a new one shows here, without the keyboard.
        show_new_pip_window();
        let mid = NEXT_SNAP.fetch_add(1, Ordering::Relaxed);
        let json = serde_json::json!({"id": mid, "method": "Runtime.evaluate", "params": {"expression": js, "userGesture": true}}).to_string();
        post_task(ThreadId::UI, Some(&mut SendDevTools::new(AnyThread(b), json)));
    }

    /// Ctrl+0 (`step` 0) goes back to Settings › Appearance › Zoom's size.
    /// What it came to is an `Event::Zoomed`; a WebView2 page's, ui/edge.luau says.
    pub fn zoom(&self, id: u32, step: i32) {
        if self.on_edge(id) { return self.edge(id, "zoom", step.to_string()) }
        self.zoom_task(id, Some(step), 0);
    }

    /// Ctrl and the wheel turned over window `hwnd`: says what its page's zoom came to, if the page let it change.
    pub fn wheel_zoom(&self, hwnd: isize) {
        use windows::Win32::UI::WindowsAndMessaging::IsChild;
        for id in self.pages.keys() {
            let mut over = false;
            self.host(*id, |h| { let page = h.window_handle().0 as isize; over = page == hwnd || unsafe { IsChild(HWND(page as _), HWND(hwnd as _)) }.as_bool() });
            // The page answers for the wheel first, a busy one late.
            if over { for ms in [60, 400] { self.zoom_task(*id, None, ms) } }
        }
    }

    /// On CEF's UI thread: anywhere else the zoom level reads as 0.
    fn zoom_task(&self, id: u32, step: Option<i32>, ms: i64) {
        let Some(page) = self.pages.get(&id) else { return };
        self.with(id, |b| { post_delayed_task(ThreadId::UI, Some(&mut ZoomPage::new(AnyThread(b.clone()), page.state.clone(), step)), ms); });
    }

    /// Highlights `text` and moves to its next (or previous) match; an empty text stops.
    pub fn find(&self, id: u32, text: &str, forward: bool) {
        if let Some(p) = self.pages.get(&id) { p.state.lock().unwrap().finding = true }
        self.host(id, |h| if text.is_empty() { h.stop_finding(1) } else { h.find(Some(&text.into()), forward as _, 0, 1) });
    }
    /// Gives tab `id`'s page the keyboard.
    pub fn focus(&self, id: u32) { self.host(id, |h| h.set_focus(1)) }
    pub fn stop_finding(&self, id: u32) {
        self.host(id, |h| h.stop_finding(1));
        if let Some(p) = self.pages.get(&id) {
            let mut s = p.state.lock().unwrap();
            (s.found, s.finding) = ((0, 0), false);
        }
    }

    /// Closes tab `id`'s browser (a closed or sleeping tab).
    pub fn close(&mut self, id: u32) {
        self.close_devtools(id);
        if self.on_edge(id) { self.edge(id, "close", "") }
        self.host(id, |h| h.close_browser(1));
        self.pages.remove(&id);
    }

    pub fn has(&self, id: u32) -> bool { self.pages.contains_key(&id) }

    /// The tab whose page `state` is.
    pub fn id_of(&self, state: &Shared) -> Option<u32> { self.pages.iter().find(|(_, p)| Arc::ptr_eq(&p.state, state)).map(|(id, _)| *id) }

    /// Reads what tab `id`'s page has reported.
    pub fn read<T>(&self, id: u32, f: impl FnOnce(&PageState) -> T) -> Option<T> { self.pages.get(&id).map(|p| f(&p.state.lock().unwrap())) }

    /// Tab `id` is in front: what it notified of is seen.
    pub fn seen(&self, id: u32) { if let Some(p) = self.pages.get(&id) { p.state.lock().unwrap().notified = false } }

    /// What this window's pages asked, and with `front` what no window's did (or one's that has closed).
    pub fn events(&self, front: bool) -> Vec<Event> {
        let here = |p: isize| p == self.parent.0 as isize || front && (p == 0 || !unsafe { IsWindow(Some(HWND(p as _))) }.as_bool());
        EVENTS.lock().unwrap().extract_if(.., |(p, _)| here(*p)).map(|(_, e)| e).collect()
    }

    /// Clears cookies and the cache's site data (Clear browsing data).
    pub fn clear_cookies(&self) {
        let spaces = if self.private { vec![] } else { crate::store::load_spaces() };
        for jar in std::iter::once(String::new()).chain(spaces.into_iter().map(|s| s.3).filter(|j| !j.is_empty())) {
            if let Some(m) = jars::context_in(self.private, &jar).and_then(|c| c.cookie_manager(None)) { m.delete_cookies(None, None, None); }
        }
    }

    /// Deletes what the site on tab `id` keeps: its cookies, its subdomains' and those it shares with the sites above it
    /// (a sign-in's), then the rest by Chromium's own (storage, service workers, caches).
    pub fn clear_site(&self, id: u32) {
        let url = self.read(id, |s| s.url.clone()).unwrap_or_default();
        let Some((origin, host)) = origin_of(&url) else { return };
        let Some(b) = self.pages.get(&id).and_then(|p| self.browser(p)) else { return };
        let jar = self.read(id, |s| s.jar.clone()).unwrap_or_default();
        if let Some(m) = jars::context_in(self.private, &jar).and_then(|c| c.cookie_manager(None)) {
            m.visit_all_cookies(Some(&mut ForgetSite::new(host)));
        }
        let json = serde_json::json!({"id": CLEAR_SITE, "method": "Storage.clearDataForOrigin",
            "params": {"origin": origin, "storageTypes": "all"}}).to_string();
        post_task(ThreadId::UI, Some(&mut SendDevTools::new(AnyThread(b), json)));
    }

    /// Tells Chromium which pages are out of sight (`away`), so they rest as background tabs do. It doesn't hear their
    /// outer window hide: a tab behind took itself for visible and drew at the screen's full rate. Hiding its own window
    /// isn't heard either; minimizing it is. Not our extensions' pages, which work unseen.
    pub fn rest(&mut self, away: impl Fn(u32) -> bool) {
        use windows::Win32::UI::WindowsAndMessaging::{GetWindow, ShowWindowAsync, GW_CHILD, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE};
        for (id, page) in self.pages.iter_mut().filter(|(id, _)| **id != crate::EXT_CORE && **id != crate::EXT_UBOL) {
            if devtools::is_devtools(*id) && Web::coming(page) { continue }
            let away = away(*id) && !(devtools::is_devtools(*id) && Web::apart(page));
            if page.told == Some(!away) { continue }
            let Some(outer) = page.state.lock().unwrap().browser.as_ref().and_then(|b| b.0.host()).map(|h| HWND(h.window_handle().0 as _)) else { continue };
            // Not made yet: on the next frame.
            if let Ok(own) = unsafe { GetWindow(outer, GW_CHILD) } {
                let _ = unsafe { ShowWindowAsync(own, if away { SW_SHOWMINNOACTIVE } else { SW_SHOWNOACTIVATE }) };
                page.told = Some(!away);
            }
        }
    }

    /// `layout` for any host: `ppp` its pixels per point, `typing` whether the shell has the keyboard.
    pub fn place(&mut self, ppp: f32, typing: bool, shown: &[(u32, Rect, f32, bool)], over: &[(Rect, f32)]) {
        let px = |r: Rect| RECT {
            left: (r.left() * ppp).round() as i32,
            top: (r.top() * ppp).round() as i32,
            right: (r.right() * ppp).round() as i32,
            bottom: (r.bottom() * ppp).round() as i32,
        };
        self.tidy_devtools();
        self.rest(|id| !shown.iter().any(|s| s.0 == id));
        for (id, page) in self.pages.iter_mut() {
            // DevTools in a window of their own stand where the person puts them.
            if devtools::is_devtools(*id) && Web::apart(page) { page.placed = None; continue }
            let Some(hwnd) = page.state.lock().unwrap().browser.as_ref().and_then(|b| b.0.host()).map(|h| HWND(h.window_handle().0 as _)) else {
                continue; // not created yet: placed on the frame after it is
            };
            let want = shown.iter().find(|s| s.0 == *id).map(|&(_, r, radius, round_top)| {
                let r = px(r);
                // The cut-outs in the page window's own coordinates.
                // An extension's popup sits over the page under it: cut out of every other page, and nothing cut from it.
                // A page is cut out of its DevTools, around it.
                let floating = |i: u32| i == crate::EXT_POPUP || i == crate::EXT_WINDOW;
                let popup = shown.iter().filter(|s| floating(s.0) && !floating(*id) || devtools::is_of(*id, s.0)).map(|s| (s.1, s.2)).collect::<Vec<_>>();
                let over: Vec<(Rect, f32)> = if floating(*id) { vec![] } else { over.iter().copied().chain(popup).collect() };
                let cuts = over.iter().map(|&(o, rad)| (px(o), (rad * ppp).round() as i32)).filter(|(o, _)| o.left < r.right && o.right > r.left && o.top < r.bottom && o.bottom > r.top)
                    .map(|(o, rad)| (RECT { left: o.left - r.left, top: o.top - r.top, right: o.right - r.left, bottom: o.bottom - r.top }, rad)).collect::<Vec<_>>();
                Placed { rect: r, cuts, radius: (radius * ppp).round() as i32, round_top }
            });
            if want == page.placed {
                continue;
            }
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            unsafe {
                match &want {
                    Some(Placed { rect: r, cuts, radius, round_top }) => {
                        let (w, h, d) = (r.right - r.left, r.bottom - r.top, radius * 2);
                        let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d);
                        if !round_top {
                            // The bar heads the card: only its foot is round.
                            let top = CreateRectRgn(0, 0, w, h / 2);
                            CombineRgn(Some(rgn), Some(rgn), Some(top), RGN_OR);
                            let _ = DeleteObject(top.into());
                        }
                        for (c, rad) in cuts {
                            let cut = CreateRoundRectRgn(c.left, c.top, c.right + 1, c.bottom + 1, rad * 2, rad * 2);
                            CombineRgn(Some(rgn), Some(rgn), Some(cut), RGN_DIFF);
                            let _ = DeleteObject(cut.into());
                        }
                        // The window owns the region from here.
                        SetWindowRgn(hwnd, Some(rgn), true);
                        let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags | SWP_SHOWWINDOW);
                    }
                    None => {
                        // Hidden at its size: shrunk to nothing, a page laid itself out again on its return (X did).
                        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags | SWP_NOMOVE | SWP_NOSIZE | SWP_HIDEWINDOW);
                    }
                }
            }
            if let (Some(p), false) = (&want, *id == crate::EXT_POPUP || *id == crate::EXT_WINDOW || devtools::is_devtools(*id)) {
                *PAGE_BOUNDS.lock().unwrap() = (p.rect.left, p.rect.top, p.rect.right - p.rect.left, p.rect.bottom - p.rect.top);
            }
            page.placed = want;
        }
        // Typing in the shell (the omnibox, a dialog's field) takes the keyboard back from the page.
        if typing && !self.shell_typing {
            unsafe {
                let _ = SetFocus(Some(self.parent));
            }
        }
        self.shell_typing = typing;
    }
}

/// The app is dropped as its window closes, before `main` calls [`cef::shutdown`], which wants no browser left.
impl Drop for Web {
    fn drop(&mut self) {
        let ids: Vec<u32> = self.pages.keys().copied().collect();
        for id in ids {
            self.close(id);
        }
    }
}

// ---------------------------------------------------------------- handlers

wrap_display_handler! {
    struct PageDisplay {
        state: Shared,
    }

    impl DisplayHandler {
        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(title) = title {
                self.state.lock().unwrap().title = title.to_string();
                wake();
            }
        }

        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            // Every frame reports here; only the main frame's address is the page's.
            if frame.is_some_and(|f| f.is_main() != 0) {
                if let Some(url) = url {
                    let secure = encrypted(browser.as_deref());
                    let mut s = self.state.lock().unwrap();
                    s.url = url.to_string();
                    s.secure = secure && !s.failed;
                    drop(s);
                    wake();
                }
            }
        }

        /// The link under the pointer, as Chromium's own status line would say it.
        fn on_status_message(&self, _browser: Option<&mut Browser>, value: Option<&CefString>) {
            self.state.lock().unwrap().link = string(value);
            wake();
        }

        /// The media script's reports come as console lines, kept off the console.
        fn on_console_message(&self, browser: Option<&mut Browser>, _level: LogSeverity, message: Option<&CefString>, _source: Option<&CefString>, _line: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            let line = string(message);
            if let Some(id) = line.strip_prefix(INSTALL_PREFIX).filter(|id| crate::ext::is_extension_id(id)) {
                push_from(&self.state, Event::StoreInstall(id.to_string()));
                return 1;
            }
            if let Some(id) = line.strip_prefix("\u{1}perseus-uninstall:").filter(|id| crate::ext::is_extension_id(id)) {
                push_from(&self.state, Event::StoreUninstall(id.to_string()));
                return 1;
            }
            if let Some(what) = line.strip_prefix("\u{1}perseus-note:") {
                if self.state.lock().unwrap().noted(what) { wake() } else { push_from(&self.state, Event::Note(self.state.clone(), what.to_string())) }
                return 1;
            }
            if let Some(way) = line.strip_prefix("\u{1}perseus-nav:") {
                push_from(&self.state, Event::MouseNav(self.state.clone(), way == "back"));
                return 1;
            }
            if let Some(json) = line.strip_prefix("\u{1}perseus-device:") {
                let Some(browser) = browser else { return 1 };
                let url = browser.main_frame().map(|f| userfree(&f.url())).unwrap_or_default();
                let (Some(wanted), Some((scheme, _))) = (crate::devices::Ask::parse(json), url.split_once("://")) else { return 1 };
                let Some(frame) = browser.frame_by_identifier(Some(&wanted.frame.as_str().into())) else { return 1 };
                let origin = format!("{scheme}://{}", host(&url));
                let (frame, state) = (AnyThread(frame), self.state.clone());
                // Off CEF's thread: a device slow to answer would hold every page.
                std::thread::spawn(move || {
                    let frame = { frame }.0;
                    let found = wanted.devices();
                    ask(&state, Some(&origin.as_str().into()), "connect to a device".into(), Answer::Device(frame, origin.clone(), wanted, found));
                });
                return 1;
            }
            if let Some(json) = line.strip_prefix(MAIL_PREFIX) {
                push_from(&self.state, Event::Mail(self.state.clone(), json.to_string()));
                return 1;
            }
            if let Some(json) = line.strip_prefix("\u{1}perseus-ext:") {
                push_from(&self.state, Event::ExtBridge(self.state.clone(), json.to_string()));
                return 1;
            }
            if let Some(json) = line.strip_prefix(CODE_PREFIX) {
                let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
                let n = |k: &str| v[k].as_f64().unwrap_or(0.0) as f32;
                push_from(&self.state, Event::CodeField(self.state.clone(), [n("x"), n("y"), n("w"), n("h")]));
                return 1;
            }
            let Some((frame, media)) = parse_media(&line) else { return 0 };
            let mut s = self.state.lock().unwrap();
            s.media = heard_in(&mut s.media_frames, frame, media);
            drop(s);
            wake();
            1
        }

        /// A video (or any element) went fullscreen, or left it (Esc, its button): the shell gives it the screen.
        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: ::std::os::raw::c_int) {
            self.state.lock().unwrap().fullscreen = fullscreen != 0;
            wake();
        }

        /// A popup sized to its content asks for a size (device-independent pixels).
        fn on_auto_resize(&self, _browser: Option<&mut Browser>, new_size: Option<&Size>) -> ::std::os::raw::c_int {
            let Some(size) = new_size else { return 0 };
            self.state.lock().unwrap().fitted = Some((size.width as f32, size.height as f32));
            wake();
            1
        }

        /// The page's icons changed: download the first, sized for a tab (Chromium adds /favicon.ico if none).
        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let first = icon_urls.and_then(|l| strings(l).into_iter().next());
            let (Some(url), Some(host)) = (first, browser.and_then(|b| b.host())) else { return };
            host.download_image(Some(&url.as_str().into()), 1, 32, 0, Some(&mut IconDownload::new(self.state.clone())));
        }
    }
}

/// A string list's entries, read through the C API: cef-rs's clone of a borrowed list reads as empty.
fn strings(list: &CefStringList) -> Vec<String> {
    let raw: *const cef::sys::_cef_string_list_t = list.into();
    if raw.is_null() {
        return vec![];
    }
    let raw = raw.cast_mut();
    unsafe {
        (0..cef::sys::cef_string_list_size(raw)).filter_map(|i| {
            let mut value = std::mem::zeroed();
            if cef::sys::cef_string_list_value(raw, i, &mut value) == 0 {
                return None;
            }
            let text = CefStringUtf16::from(std::ptr::from_ref(&value)).to_string();
            cef::sys::cef_string_utf16_clear(&mut value);
            Some(text)
        }).collect()
    }
}

/// A WebView2 page's icon as ui/edge.luau sends it, `<w>x<h>:<RGBA in hex>`, made no larger than CEF's (64 px).
fn icon_from_hex(data: &str) -> Option<Icon> {
    let (size, hex) = data.split_once(':')?;
    let (w, h) = size.split_once('x').and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))?;
    if !(1..=256).contains(&w) || !(1..=256).contains(&h) || hex.len() != (w * h * 8) as usize { return None }
    let rgba = hex.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect::<Option<Vec<u8>>>()?;
    let mut img = image::RgbaImage::from_raw(w, h, rgba)?;
    if w.max(h) > 64 {
        let to = |v: u32| (v * 64 / w.max(h)).max(1);
        img = image::imageops::resize(&img, to(w), to(h), image::imageops::FilterType::Triangle);
    }
    Some(Icon { size: [img.width() as usize, img.height() as usize], rgba: img.into_raw() })
}

/// The colour an icon is mostly made of, "rrggbb": the average of its fullest twelfth of the wheel. None for one that is
/// black, white or grey.
pub fn icon_color(rgba: &[u8]) -> Option<String> {
    // (weight, r, g, b) of each twelfth, and of everything drawn.
    let mut hues = [(0.0f32, 0.0, 0.0, 0.0); 12];
    let mut drawn = 0.0;
    for p in rgba.chunks_exact(4) {
        let [r, g, b, a] = [p[0], p[1], p[2], p[3]].map(|v| v as f32 / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        drawn += a;
        let d = max - min;
        if d < 0.15 { continue }
        let sixth = if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        let at = &mut hues[(sixth * 2.0 + 0.5) as usize % 12];
        let weight = a * d;
        *at = (at.0 + weight, at.1 + r * weight, at.2 + g * weight, at.3 + b * weight);
    }
    let (weight, r, g, b) = hues.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    (weight > drawn * 0.04 && weight > 0.0).then(|| [r, g, b].map(|v| format!("{:02X}", (v / weight * 255.0).round() as u8)).concat())
}

fn icon_of(image: Option<&mut Image>) -> Option<Icon> {
    let (mut w, mut h) = (0, 0);
    let bitmap = image?.as_bitmap(2., ColorType::RGBA_8888, AlphaType::POSTMULTIPLIED, Some(&mut w), Some(&mut h))?;
    let mut rgba = vec![0u8; bitmap.size()];
    bitmap.data(Some(&mut rgba), 0);
    (w > 0 && h > 0 && rgba.len() == (w * h * 4) as usize).then_some(Icon { size: [w as usize, h as usize], rgba })
}

/// The icons of hovered links' sites that were never opened, by host, while Perseus runs: asked for once each (`None`:
/// on its way, or it has none).
static LINK_ICONS: std::sync::LazyLock<Mutex<HashMap<String, Option<Icon>>>> = std::sync::LazyLock::new(Default::default);
pub fn link_icon(host: &str) -> Option<Icon> { LINK_ICONS.lock().unwrap().get(host)?.clone() }

/// Covers come in from `Web::fetch_cover`, by address, until a window's loop takes them.
static COVERS: std::sync::LazyLock<Mutex<HashMap<String, Icon>>> = std::sync::LazyLock::new(Default::default);
pub fn cover(url: &str) -> Option<Icon> { COVERS.lock().unwrap().remove(url) }

wrap_download_image_callback! {
    struct CoverDownload {
        url: String,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _status: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let Some(icon) = icon_of(image) else { return };
            let mut all = COVERS.lock().unwrap();
            // Those of songs skipped before theirs came.
            if all.len() > 8 { all.clear() }
            all.insert(self.url.clone(), icon);
            drop(all);
            wake();
        }
    }
}

wrap_download_image_callback! {
    struct LinkIcon {
        host: String,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _status: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let Some(icon) = icon_of(image) else { return };
            LINK_ICONS.lock().unwrap().insert(self.host.clone(), Some(icon));
            wake();
        }
    }
}

wrap_download_image_callback! {
    struct IconDownload {
        state: Shared,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _status: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let Some(icon) = icon_of(image) else { return };
            let mut s = self.state.lock().unwrap();
            s.icon = Some(icon);
            s.icon_gen += 1;
            drop(s);
            wake();
        }
    }
}

wrap_download_image_callback! {
    struct ImageCopy {
        // The window to tell and the languages to try, when it's the picture's text that's wanted.
        text: Option<(isize, Vec<String>)>,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, image_url: Option<&CefString>, status: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let (mut w, mut h) = (0, 0);
            let bitmap = image.and_then(|i| i.as_bitmap(1., ColorType::RGBA_8888, AlphaType::POSTMULTIPLIED, Some(&mut w), Some(&mut h)));
            let rgba = bitmap.filter(|_| w > 0 && h > 0).map(|b| {
                let mut rgba = vec![0u8; b.size()];
                b.data(Some(&mut rgba), 0);
                rgba
            });
            let rgba = rgba.filter(|p| p.len() == (w * h * 4) as usize);
            if let Some((parent, langs)) = self.text.clone() {
                std::thread::spawn(move || {
                    let said = match rgba.map(|p| crate::ocr::read(w as u32, h as u32, p, &langs)) {
                        Some(Ok(t)) if t.trim().is_empty() => "No text found in this image",
                        Some(Ok(t)) if crate::win::copy_text(&t) => "Text copied",
                        _ => "Couldn't read this image",
                    };
                    say(parent, Event::Said(said.into()));
                });
                return;
            }
            match rgba {
                Some(p) if crate::win::copy_rgba(w as u32, h as u32, &p) => {}
                _ => eprintln!("image not copied ({status}): {}", string(image_url)),
            }
        }
    }
}

wrap_frame_handler! {
    struct PageFrames {
        state: Shared,
    }

    impl FrameHandler {
        /// A frame went away, or on to another page: what it played went with it.
        fn on_frame_detached(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>) {
            let Some(frame) = frame.map(|f| userfree(&f.identifier())) else { return };
            let mut s = self.state.lock().unwrap();
            if !s.media_frames.iter().any(|(f, _)| *f == frame) { return }
            s.media = heard_in(&mut s.media_frames, &frame, None);
            drop(s);
            wake();
        }
    }
}

wrap_load_handler! {
    struct PageLoad {
        state: Shared,
    }

    impl LoadHandler {
        /// A new document: whatever played went with the old one.
        fn on_load_start(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            // Chromium forgets it when it's said as the page is made: said again with each document.
            if frame.as_ref().is_some_and(|f| f.is_main() != 0) && self.state.lock().unwrap().muted {
                if let Some(h) = browser.as_ref().and_then(|b| b.host()) { h.set_audio_muted(1) }
            }
            if let (Some(f), Some(top)) = (frame.as_ref(), browser.and_then(|b| b.main_frame())) {
                if let Some(script) = crate::cookies::script(&userfree(&top.url())) {
                    f.execute_java_script(Some(&script.into()), None, 0);
                }
            }
            if frame.is_some_and(|f| f.is_main() != 0) {
                crate::speech::stop(&self.state);
                let mut s = self.state.lock().unwrap();
                // A page came in. Not as the loading starts: Chromium starts and drops loads of its own on its error page.
                (s.media, s.failed, s.broke) = (None, false, 0);
                s.media_frames.clear();
                s.link.clear();
                (s.lang, s.article, s.translated) = (String::new(), false, "");
                s.frames.clear();
                s.signup = 0;
                s.form = None;
                drop(s);
                wake();
            }
        }

        fn on_load_end(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _http_status_code: ::std::os::raw::c_int) {
            if let Some(origin) = frame.as_ref().filter(|f| f.is_main() == 0).and_then(|f| crate::passwords::origin(&userfree(&f.url()))) {
                let mut s = self.state.lock().unwrap();
                if !s.frames.contains(&origin) { s.frames.push(origin) }
            }
            if let Some(f) = frame.filter(|f| f.is_main() != 0) {
                // A site at 100% opens at Settings › Appearance › Zoom's size; one zoomed by hand keeps its own.
                if let Some(h) = browser.and_then(|b| b.host()) {
                    let z = default_zoom();
                    if z != 0.0 && h.zoom_level() == 0.0 { h.set_zoom_level(z); }
                    self.state.lock().unwrap().zoom = h.zoom_level();
                }
                f.execute_java_script(Some(&MEDIA_SCRIPT.replace("FRAME", &userfree(&f.identifier())).as_str().into()), None, 0);
                let url = userfree(&f.url());
                if url.starts_with("http") && !self.state.lock().unwrap().private {
                    if let Some(script) = crate::highlights::script(&url, false) { f.execute_java_script(Some(&script.as_str().into()), None, 0) }
                    // shortcut: a site that changes page in place is read once, as it first loads.
                    if crate::history_text::on() { f.execute_java_script(Some(&page_text("index-text", 100_000, 2500).as_str().into()), None, 0) }
                }
                // A tab that crossed from WebView2 (drm.rs): the mouse's back and forward go to the shell's, which can
                // cross back (`Web::back`); Chromium's own stop at this engine's first page.
                if { let s = self.state.lock().unwrap(); s.came_from.is_some() || s.forward_to.is_some() } {
                    f.execute_java_script(Some(&MOUSE_NAV_SCRIPT.into()), None, 0);
                }
                for boost in crate::boost::scripts(&userfree(&f.url())) {
                    f.execute_java_script(Some(&boost.as_str().into()), None, 0);
                }
                if userfree(&f.url()).starts_with("https://chromewebstore.google.com/") {
                    // Only for a page the renderer missed: the script fixes itself in place there first.
                    let ids: Vec<String> = crate::ext::installed().into_iter().map(|i| i.id).collect();
                    let script = STORE_SCRIPT.replace("__INSTALLED__", &serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into()));
                    f.execute_java_script(Some(&script.as_str().into()), None, 0);
                }
            }
        }

        /// A bad certificate, no network: Chromium's error page keeps the address, but nothing came from the site.
        fn on_load_error(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, error_code: Errorcode, _error_text: Option<&CefString>, _failed_url: Option<&CefString>) {
            // One stopped (a download, Esc) leaves the page that was there.
            if frame.is_some_and(|f| f.is_main() != 0) && error_code != Errorcode::ABORTED {
                let mut s = self.state.lock().unwrap();
                (s.failed, s.secure) = (true, false);
                // Not a bad certificate (-200 to -299): Chromium's own page has the way past it.
                let code = error_code.get_raw() as i32;
                // No https where http was asked for, a bad certificate included: the way past it is http. Not when the
                // site isn't found or this computer is offline.
                match s.upgraded.clone().filter(|_| ![-105, -137, -106].contains(&code)) {
                    Some(http) => (s.broke, s.stopped) = (INSECURE, http),
                    None if !(-299..=-200).contains(&code) => s.broke = code,
                    None => {}
                }
                drop(s);
                wake();
            }
        }

        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
            let secure = encrypted(browser.as_deref());
            let mut s = self.state.lock().unwrap();
            if is_loading == 0 { s.secure = secure && !s.failed }
            (s.loading, s.own_back, s.own_forward) = (is_loading != 0, can_go_back != 0, can_go_forward != 0);
            s.back = s.own_back || s.came_from.is_some();
            s.forward = s.own_forward || s.forward_to.is_some();
            drop(s);
            wake();
        }
    }
}

wrap_life_span_handler! {
    struct PageLife {
        state: Shared,
    }

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            LIVE.fetch_add(1, Ordering::Relaxed);
            if let Some(browser) = browser {
                let mut s = self.state.lock().unwrap();
                if let Some(h) = browser.host() {
                    if s.fit {
                        h.set_auto_resize_enabled(1, Some(&Size { width: 120, height: 60 }), Some(&Size { width: 800, height: 600 }));
                    }
                    if s.private && hiding_location() {
                        cloak(&h, true);
                    }
                    // CEF shows DevTools over the whole window as it makes them: nothing of them shows until they're placed.
                    if s.dock.coming { unsafe { SetWindowRgn(HWND(h.window_handle().0 as _), Some(CreateRectRgn(0, 0, 0, 0)), false); } }
                    if s.muted {
                        h.set_audio_muted(1);
                    }
                    s.devtools = h.add_dev_tools_message_observer(Some(&mut SnapReplies::new(self.state.clone()))).map(AnyThread);
                }
                hook_page_presses();
                s.browser = Some(AnyThread(browser.clone()));
                drop(s);
                // Once the state is let go: CEF may answer at once, and the answer takes the state (`SnapReplies`).
                if let Some(h) = browser.host() {
                    h.send_dev_tools_message(Some(format!(r#"{{"id":{TARGET_INFO},"method":"Target.getTargetInfo"}}"#).as_bytes()));
                }
                wake();
            }
        }

        /// A closing page takes only its own window with it. Left to the default (0), CEF closes a windowed browser
        /// by sending WM_CLOSE to its top-level window, which here is the whole browser: closing an extension's
        /// popup quit the app. 1 says the app finishes the close, which it does by destroying the page's window,
        /// a moment later on this thread (CEF's UI thread, which made it).
        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            let Some(host) = browser.and_then(|b| b.host()) else { return 0 };
            let hwnd = host.window_handle().0 as isize;
            if hwnd == 0 {
                return 0;
            }
            post_task(ThreadId::UI, Some(&mut DestroyPage::new(hwnd)));
            1
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            LIVE.fetch_sub(1, Ordering::Relaxed);
            crate::speech::stop(&self.state);
            let mut s = self.state.lock().unwrap();
            s.browser = None;
            s.closed = true;
            let frame = s.dock.frame.take();
            drop(s);
            // DevTools' own window goes with them.
            if let Some(f) = frame { post_task(ThreadId::UI, Some(&mut DestroyPage::new(f))); }
            wake();
        }

        /// A window the page opens is a real popup — CEF's own browser, so `window.opener` works, as sign-in windows
        /// need — made a child of our window with a client of ours, and given a tab once it exists. A window nobody
        /// clicked for is refused, as Chrome does.
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client_out: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let url = string(target_url);
            let web = url.starts_with("http://") || url.starts_with("https://") || url.starts_with("chrome-extension://") || url == "about:blank" || url.is_empty();
            if user_gesture == 0 || !web {
                if user_gesture != 0 { app_link(&self.state, &url, &frame.map(|f| userfree(&f.url())).unwrap_or_default(), true); }
                return 1;
            }
            let (parent, private, jar) = { let s = self.state.lock().unwrap(); (s.parent, s.private, s.jar.clone()) };
            let (Some(info), Some(client_out)) = (window_info, client_out) else {
                push_from(&self.state, Event::OpenTab(url));
                return 1;
            };
            let state: Shared = Arc::new(Mutex::new(PageState { url, parent, private, jar, loading: true, ..Default::default() }));
            *info = child_of(parent);
            *client_out = Some(client(&state));
            push_from(&self.state, Event::Popup(state));
            0
        }
    }
}

/// The shell's shortcuts (`App::keys`), caught before the page sees them.
/// The keys Settings › Keyboard shortcuts gave commands, as `key_name` names them: a page lets them through too.
pub static SHELL_KEYS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A key the shell answers, as ui/app.luau names it ("ctrl+shift+t", "f5"); None for one it has no name for.
pub fn key_name(vk: i32, ctrl: bool, shift: bool) -> Option<String> {
    let key = match vk as u8 {
        k @ (b'A'..=b'Z' | b'0'..=b'9') => (k as char).to_ascii_lowercase().to_string(),
        k @ 0x60..=0x69 => ((k - 0x60 + b'0') as char).to_string(),
        0x09 => "tab".into(),
        0x1B => "escape".into(),
        k @ 0x70..=0x7B => format!("f{}", k - 0x6F),
        0xBB | 0x6B => "=".into(),
        0xBD | 0x6D => "-".into(),
        0xBC => ",".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        _ => return None,
    };
    Some(format!("{}{}{key}", if ctrl { "ctrl+" } else { "" }, if shift { "shift+" } else { "" }))
}

#[test]
fn page_keys_are_named_as_the_commands() {
    assert_eq!(key_name(b'T' as i32, true, true).as_deref(), Some("ctrl+shift+t"));
    assert_eq!(key_name(0x63, true, false).as_deref(), Some("ctrl+3"));
    assert_eq!(key_name(0x74, false, false).as_deref(), Some("f5"));
    assert_eq!(key_name(0x20, true, false), None);
}


fn is_shell_shortcut(vk: i32, ctrl: bool, shift: bool) -> bool {
    if key_name(vk, ctrl, shift).is_some_and(|k| SHELL_KEYS.lock().unwrap().contains(&k)) {
        return true;
    }
    let vk = vk as u8;
    match (ctrl, shift) {
        // T, W, L, K, R, S, F, J, Tab, comma, = + - 0 (main row and keypad), 1…9 for the tabs
        (true, _) => matches!(vk, b'T' | b'W' | b'L' | b'K' | b'R' | b'S' | b'F' | b'U' | b'J' | b'D' | b'H' | b'Y' | 0x09 | 0xBC | 0xBB | 0xBD | b'0' | 0x6B | 0x6D | 0x60) || shift && matches!(vk, b'I' | b'N' | b'C') || !shift && matches!(vk, b'1'..=b'9' | 0x61..=0x69),
        // F5, F12, Escape (find bar), Alt is the page's
        (false, _) => matches!(vk, 0x74 | 0x7B),
    }
}

wrap_keyboard_handler! {
    struct PageKeys {
        state: Shared,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut cef::sys::MSG>,
            _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(e) = event else { return 0 };
            // Esc and F11 leave a page's fullscreen, as in Chrome (Alloy leaves that to its embedder).
            if e.type_ == KeyEventType::RAWKEYDOWN && matches!(e.windows_key_code, 0x1B | 0x7A) && self.state.lock().unwrap().fullscreen {
                if let Some(h) = browser.and_then(|b| b.host()) {
                    h.exit_fullscreen(1);
                    return 1;
                }
            }
            let (ctrl, shift) = (e.modifiers & EVENTFLAG_CONTROL_DOWN != 0, e.modifiers & EVENTFLAG_SHIFT_DOWN != 0);
            // Then the find bar, wherever the keyboard is.
            if e.type_ == KeyEventType::RAWKEYDOWN && e.windows_key_code == 0x1B && self.state.lock().unwrap().finding {
                push_from(&self.state, Event::Key { vk: 0x1B, ctrl: false, shift: false });
                return 1;
            }
            // Alt+Left and Alt+Right, which Alloy leaves to its embedder too.
            if e.type_ == KeyEventType::RAWKEYDOWN && e.modifiers & EVENTFLAG_ALT_DOWN != 0 && !ctrl && !shift && matches!(e.windows_key_code, 0x25 | 0x27) {
                push_from(&self.state, Event::History { state: self.state.clone(), back: e.windows_key_code == 0x25 });
                return 1;
            }
            if e.type_ != KeyEventType::RAWKEYDOWN || !is_shell_shortcut(e.windows_key_code, ctrl, shift) {
                return 0;
            }
            push_from(&self.state, Event::Key { vk: e.windows_key_code, ctrl, shift });
            1
        }
    }
}

wrap_context_menu_handler! {
    struct PageMenuHandler {
        state: Shared,
    }

    impl ContextMenuHandler {
        /// Ask's page menu (features/menus.luau), drawn by the shell: Chromium's own isn't shown, save in a text field
        /// (cut, copy, paste and spelling stay its). Editing Chromium's model instead crashed CEF 158.
        fn run_context_menu(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, params: Option<&mut ContextMenuParams>, _model: Option<&mut MenuModel>, callback: Option<&mut RunContextMenuCallback>) -> ::std::os::raw::c_int {
            let (Some(params), Some(callback)) = (params, callback) else { return 0 };
            if params.is_editable() == 1 {
                return 0;
            }
            let image = params.has_image_contents() == 1;
            push_from(&self.state, Event::ContextMenu(self.state.clone(), PageMenu {
                video: params.media_type() == ContextMenuMediaType::VIDEO,
                link: userfree(&params.link_url()),
                src: if image { userfree(&params.source_url()) } else { String::new() },
                selection: userfree(&params.selection_text()),
                title: userfree(&params.title_text()),
                x: params.xcoord(),
                y: params.ycoord(),
            }));
            wake();
            callback.cancel();
            1
        }
    }
}

/// Our windows of Chromium's class now (`show_new_pip_window` tells a new one from them).
fn chromium_windows() -> Vec<isize> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowThreadProcessId};
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let out = &mut *(l.0 as *mut Vec<isize>);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let mut name = [0u16; 32];
        let n = GetClassNameW(h, &mut name) as usize;
        if pid == std::process::id() && String::from_utf16_lossy(&name[..n]) == "Chrome_WidgetWin_1" { out.push(h.0 as isize) }
        true.into()
    }
    let mut out = Vec::new();
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out
}

/// Each picture-in-picture request: a newer one ends the last one's watch (`show_new_pip_window`).
static PIP_ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A picture-in-picture window Chromium makes (always on top, not there before) kept shown for 5 s: it shows it and
/// hides it again unless the page itself was just pressed. A window that was there (a video brought back) isn't new,
/// so it isn't shown again, and the next request ends this watch.
fn show_new_pip_window() {
    let before = chromium_windows();
    let asked = PIP_ASKED.fetch_add(1, Ordering::Relaxed) + 1;
    std::thread::spawn(move || {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongW, IsWindow, IsWindowVisible, ShowWindowAsync, GWL_EXSTYLE, SW_SHOWNOACTIVATE, WS_EX_TOPMOST};
        let mut pip: Option<isize> = None;
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if PIP_ASKED.load(Ordering::Relaxed) != asked { return }
            if pip.is_none() {
                pip = chromium_windows().into_iter().filter(|h| !before.contains(h))
                    .find(|&h| unsafe { GetWindowLongW(HWND(h as _), GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0);
            }
            let Some(h) = pip else { continue };
            let hwnd = HWND(h as _);
            unsafe {
                if !IsWindow(Some(hwnd)).as_bool() { return } // closed
                if !IsWindowVisible(hwnd).as_bool() { let _ = ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE); }
            }
        }
    });
}

/// Where a page was right-clicked and on what (the shell's page menu).
#[derive(Clone, Debug, Default)]
pub struct PageMenu {
    /// On a video: the menu offers Picture in Picture (Chromium's own menu, which had it, isn't shown).
    pub video: bool,
    pub link: String,
    pub src: String,
    pub selection: String,
    pub title: String,
    /// In the page's own points.
    pub x: i32,
    pub y: i32,
}

/// A link without its trackers (utm_*, fbclid, gclid and the like): Copy Clean Link.
pub fn clean_link(url: &str) -> String {
    let (base, frag) = url.split_once('#').map(|(b, f)| (b, Some(f))).unwrap_or((url, None));
    let Some((path, query)) = base.split_once('?') else { return url.to_string() };
    const TRACKERS: [&str; 12] = ["fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "mc_eid", "mc_cid", "igshid", "yclid", "_hsenc", "_hsmi"];
    let kept: Vec<&str> = query.split('&').filter(|kv| {
        let k = kv.split('=').next().unwrap_or("").to_ascii_lowercase();
        !k.is_empty() && !k.starts_with("utm_") && !TRACKERS.contains(&k.as_str()) && k != "ref_src" && k != "si"
    }).collect();
    let mut out = path.to_string();
    if !kept.is_empty() {
        out = format!("{out}?{}", kept.join("&"));
    }
    if let Some(f) = frag {
        out = format!("{out}#{f}");
    }
    out
}

wrap_find_handler! {
    struct PageFind {
        state: Shared,
    }

    impl FindHandler {
        fn on_find_result(&self, browser: Option<&mut Browser>, _identifier: ::std::os::raw::c_int, count: ::std::os::raw::c_int, selection_rect: Option<&cef::Rect>, active: ::std::os::raw::c_int, final_update: ::std::os::raw::c_int) {
            // Alloy marks the match but leaves it where it is, often below the fold: the page is scrolled to it.
            // `rect` is in the view's DIPs; a CSS pixel is devicePixelRatio / scale of them.
            // shortcut: scrolls the window only; a match inside a scrolling box of the page stays hidden in it.
            if let (true, Some(r), Some(b)) = (final_update != 0 && active > 0, selection_rect, browser) {
                let scale = b.host().map_or(96, |h| unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(HWND(h.window_handle().0 as _)) }).max(96) as f32 / 96.0;
                let js = format!("(()=>{{const k={scale}/devicePixelRatio,t={}*k,b={}*k;if(t<0||b>innerHeight)scrollBy(0,t-innerHeight/3)}})()", r.y, r.y + r.height);
                if let Some(f) = b.main_frame() { f.execute_java_script(Some(&js.as_str().into()), None, 0) }
            }
            self.state.lock().unwrap().found = (count.max(0), active.max(0));
            wake();
        }
    }
}

/// Whether the page shown came over an encrypted connection with a good certificate (a bad one's warning can be passed
/// by); on CEF's UI thread.
fn encrypted(browser: Option<&Browser>) -> bool {
    /// Chromium's net::CERT_STATUS_ALL_ERRORS; the other bits only describe the certificate.
    const ERRORS: u32 = 0xFF00_FFFF;
    let Some(status) = browser.and_then(|b| b.host()).and_then(|h| h.visible_navigation_entry()).and_then(|e| e.sslstatus()) else { return false };
    // Read as a number: several bits can be set, which the bindings' enum can't hold.
    let cert = unsafe {
        let raw = status.get_raw();
        let Some(read) = (*raw).get_cert_status else { return false };
        std::mem::transmute::<_, unsafe extern "C" fn(*mut cef::sys::_cef_sslstatus_t) -> u32>(read)(raw)
    };
    status.is_secure_connection() != 0 && cert & ERRORS == 0
}

/// A web page's origin ("https://example.com:8080") and its host alone.
pub fn origin_of(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://").filter(|(s, _)| matches!(*s, "http" | "https"))?;
    let at = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    let host = at.rsplit_once(':').filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit())).map_or(at, |(h, _)| h);
    (!host.is_empty()).then(|| (format!("{scheme}://{at}"), host.to_string()))
}

/// Whether the cookies of `domain` (".example.com") are `host`'s: its own, a subdomain's, or a parent's it gets too.
fn cookie_of(domain: &str, host: &str) -> bool {
    let (d, h) = (domain.trim_start_matches('.'), host.strip_prefix("www.").unwrap_or(host));
    let under = |a: &str, b: &str| a.strip_suffix(b).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'));
    !d.is_empty() && (under(d, h) || domain.starts_with('.') && under(h, d))
}

wrap_cookie_visitor! {
    struct ForgetSite {
        host: String,
    }

    impl CookieVisitor {
        fn visit(&self, cookie: Option<&Cookie>, _count: ::std::os::raw::c_int, _total: ::std::os::raw::c_int, delete_cookie: Option<&mut ::std::os::raw::c_int>) -> ::std::os::raw::c_int {
            if let (Some(c), Some(delete)) = (cookie, delete_cookie) {
                *delete = cookie_of(&c.domain.to_string(), &self.host) as _;
            }
            1
        }
    }
}

wrap_task! {
    struct SendDevTools {
        browser: AnyThread<Browser>,
        json: String,
    }

    impl Task {
        fn execute(&self) {
            if let Some(h) = self.browser.0.host() {
                h.send_dev_tools_message(Some(self.json.as_bytes()));
            }
        }
    }
}

wrap_dev_tools_message_observer! {
    struct SnapReplies {
        state: Shared,
    }

    impl DevToolsMessageObserver {
        /// A snapshot's answer: the picture is written off this thread. Or the page's target id.
        fn on_dev_tools_method_result(&self, browser: Option<&mut Browser>, message_id: ::std::os::raw::c_int, success: ::std::os::raw::c_int, result: Option<&[u8]>) {
            if message_id == TARGET_INFO {
                let v: serde_json::Value = result.filter(|_| success != 0).and_then(|r| serde_json::from_slice(r).ok()).unwrap_or_default();
                self.state.lock().unwrap().target = v["targetInfo"]["targetId"].as_str().map(str::to_string);
                return;
            }
            let (whole, then) = crate::full_page::answer(message_id, NEXT_SNAP.fetch_add(1, Ordering::Relaxed), result.filter(|_| success != 0));
            if whole {
                if let (Some(json), Some(h)) = (then, browser.and_then(|b| b.host())) { h.send_dev_tools_message(Some(json.as_bytes())); }
                return;
            }
            let path = {
                let mut snaps = SNAPS.lock().unwrap();
                let Some(at) = snaps.iter().position(|(id, _)| *id == message_id) else { return };
                snaps.remove(at).1
            };
            let Some(bytes) = result.filter(|_| success != 0).and_then(snapshot_bytes) else { return };
            std::thread::spawn(move || {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let tmp = path.with_extension("tmp");
                if std::fs::write(&tmp, bytes).is_ok() {
                    let _ = std::fs::rename(&tmp, &path);
                }
            });
        }
    }
}

// Zooms a page a `step` of Chromium's own (0: back to the default) and says what it came to; with none, only looks, and
// says it if it changed.
wrap_task! {
    struct ZoomPage {
        browser: AnyThread<Browser>,
        state: Shared,
        step: Option<i32>,
    }

    impl Task {
        fn execute(&self) {
            let Some(h) = self.browser.0.host() else { return };
            match self.step {
                Some(0) => h.set_zoom_level(default_zoom()),
                Some(step) => h.zoom(if step > 0 { ZoomCommand::IN } else { ZoomCommand::OUT }),
                None => {}
            }
            let level = h.zoom_level();
            let was = std::mem::replace(&mut self.state.lock().unwrap().zoom, level);
            if self.step.is_some() || (level - was).abs() > 0.01 {
                push_from(&self.state, Event::Zoomed { state: self.state.clone(), percent: (1.2f64.powf(level) * 100.0).round() as u32, changed: (level - default_zoom()).abs() > 0.01 });
            }
        }
    }
}

wrap_task! {
    struct Cloak {
        browser: AnyThread<Browser>,
        on: bool,
    }

    impl Task {
        fn execute(&self) {
            if let Some(h) = self.browser.0.host() {
                cloak(&h, self.on);
            }
        }
    }
}

wrap_task! {
    struct DestroyPage {
        hwnd: isize,
    }

    impl Task {
        fn execute(&self) {
            // Destroying one already gone fails harmlessly.
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(HWND(self.hwnd as _));
            }
        }
    }
}

wrap_focus_handler! {
    struct PageFocus {
        state: Shared,
    }

    impl FocusHandler {
        fn on_got_focus(&self, _browser: Option<&mut Browser>) { push_from(&self.state, Event::Focused(self.state.clone())) }
    }
}

wrap_client! {
    struct PageClient {
        state: Shared,
        display: DisplayHandler,
        load: LoadHandler,
        life_span: LifeSpanHandler,
        keyboard: KeyboardHandler,
        menu: ContextMenuHandler,
        download: DownloadHandler,
        permission: PermissionHandler,
        find: FindHandler,
        focus: FocusHandler,
        requests: RequestHandler,
        frames: FrameHandler,
    }

    impl Client {
        /// A page's scripts told something (`tell`): `frame` is the one it came from, whatever the page says.
        fn on_process_message_received(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _source: ProcessId, message: Option<&mut ProcessMessage>) -> ::std::os::raw::c_int {
            let (Some(frame), Some(message)) = (frame, message) else { return 0 };
            match userfree(&message.name()).as_str() {
                "login" => {
                    let Some(list) = message.argument_list() else { return 1 };
                    push_from(&self.state, Event::Login(self.state.clone(), userfree(&frame.url()), userfree(&list.string(0)), userfree(&list.string(1))));
                    wake();
                }
                "pid" => if let Some(list) = message.argument_list() {
                    let mut s = self.state.lock().unwrap();
                    let pid = list.int(0) as u32;
                    if !s.pids.contains(&pid) { s.pids.push(pid) }
                },
                "signup" => {
                    static ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    self.state.lock().unwrap().signup = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
                    wake();
                }
                "form" => {
                    let kind = message.argument_list().map(|l| userfree(&l.string(0))).unwrap_or_default();
                    let Some(origin) = crate::passwords::origin(&userfree(&frame.url())) else { return 1 };
                    // A card goes only over https, or to this computer.
                    let safe = origin.starts_with("https://") || matches!(host(&origin).split(':').next(), Some("localhost" | "127.0.0.1"));
                    if kind != "address" && (kind != "card" || !safe) { return 1 }
                    static ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    let mut s = self.state.lock().unwrap();
                    let form = Form { n: 0, kind, origin, frame: userfree(&frame.identifier()) };
                    // The same form again keeps its number: it's offered once.
                    if s.form.as_ref().is_some_and(|f| Form { n: 0, ..f.clone() } == form) { return 1 }
                    s.form = Some(Form { n: ASKED.fetch_add(1, Ordering::Relaxed) + 1, ..form });
                    drop(s);
                    wake();
                }
                "print" if frame.is_main() != 0 => push_from(&self.state, Event::Print(self.state.clone())),
                _ => return 0,
            }
            1
        }
        fn request_handler(&self) -> Option<RequestHandler> { Some(self.requests.clone()) }
        fn display_handler(&self) -> Option<DisplayHandler> { Some(self.display.clone()) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(self.load.clone()) }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(self.life_span.clone()) }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> { Some(self.keyboard.clone()) }
        fn context_menu_handler(&self) -> Option<ContextMenuHandler> { Some(self.menu.clone()) }
        fn download_handler(&self) -> Option<DownloadHandler> { Some(self.download.clone()) }
        fn permission_handler(&self) -> Option<PermissionHandler> { Some(self.permission.clone()) }
        fn find_handler(&self) -> Option<FindHandler> { Some(self.find.clone()) }
        fn focus_handler(&self) -> Option<FocusHandler> { Some(self.focus.clone()) }
        fn frame_handler(&self) -> Option<FrameHandler> { Some(self.frames.clone()) }
    }
}

/// The host part of a URL, for the tab's subtitle.
pub fn host(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_webview2_icon_is_read_and_made_small() {
        let icon = icon_from_hex("2x1:ff0000ff00ff0080").unwrap();
        assert_eq!((icon.size, icon.rgba), ([2, 1], vec![255, 0, 0, 255, 0, 255, 0, 128]));
        assert_eq!(icon_from_hex(&format!("128x64:{}", "ab".repeat(128 * 64 * 4))).unwrap().size, [64, 32]);
        for bad in ["", "2x1:ff", "0x0:", "1x1:zzzzzzzz", "9999x9999:00", "1x1:é0000000"] { assert!(icon_from_hex(bad).is_none(), "{bad}") }
    }

    #[test]
    fn host_is_the_authority() {
        assert_eq!(host("https://docs.rs/egui/latest?x=1"), "docs.rs");
    }

    #[test]
    fn downloads_never_overwrite() {
        let dir = std::env::temp_dir().join(format!("shell-dl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.pdf"), b"").unwrap();
        assert_eq!(unique_path(&dir, "a.pdf"), dir.join("a (2).pdf"));
        assert_eq!(unique_path(&dir, "b.pdf"), dir.join("b.pdf"));
        assert_eq!(unique_path(&dir, ""), dir.join("download"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_sites_cookies_are_its_own() {
        assert_eq!(origin_of("http://u:p@localhost:8080/a?b:1"), Some(("http://localhost:8080".into(), "localhost".into())));
        assert_eq!(origin_of("https://example.com"), Some(("https://example.com".into(), "example.com".into())));
        assert_eq!(origin_of("file:///C:/a.html"), None);
        for d in ["mail.example.com", ".example.com", "www.example.com", "a.mail.example.com"] {
            assert!(cookie_of(d, "mail.example.com") == (d != "www.example.com"), "{d}");
        }
        assert!(cookie_of("www.example.com", "www.example.com") && cookie_of("example.com", "www.example.com"));
        assert!(!cookie_of("example.com", "mail.example.com"), "the parent's own isn't sent to a subdomain");
        assert!(!cookie_of("notexample.com", "example.com") && !cookie_of("example.com", "notexample.com") && !cookie_of("", "example.com"));
    }

    #[test]
    fn shell_keys_are_caught() {
        assert!(is_shell_shortcut(b'T' as i32, true, false));
        assert!(is_shell_shortcut(b'I' as i32, true, true));
        assert!(!is_shell_shortcut(b'I' as i32, true, false));
        assert!(is_shell_shortcut(0x7B, false, false)); // F12
        assert!(!is_shell_shortcut(b'A' as i32, false, false));
        assert!(is_shell_shortcut(b'N' as i32, true, true));
    }

    #[test]
    fn a_screenshot_answer_gives_its_picture() {
        assert_eq!(snapshot_bytes(br#"{"data":"aGVsbG8="}"#), Some(b"hello".to_vec()));
        assert_eq!(snapshot_bytes(b"{}"), None);
        assert!(!stray_url_is_a_page("chrome://newtab/"));
        assert!(stray_url_is_a_page("https://sponsor.ajay.app/welcome"));
    }

    #[test]
    fn a_clean_link_keeps_what_the_page_needs() {
        assert_eq!(super::clean_link("https://a.com/p?id=4&utm_source=x&fbclid=y#top"), "https://a.com/p?id=4#top");
        assert_eq!(super::clean_link("https://a.com/p?utm_medium=m"), "https://a.com/p");
        assert_eq!(super::clean_link("https://a.com/p"), "https://a.com/p");
    }

    #[test]
    fn hide_location_overrides_are_valid_devtools_calls() {
        for on in [true, false] {
            for m in cloak_messages(on) {
                let v: serde_json::Value = serde_json::from_str(&m).unwrap();
                assert!(v["id"].is_u64() && v["method"].as_str().unwrap().starts_with("Emulation.") && v["params"].is_object());
            }
        }
        assert!(cloak_messages(true)[0].contains("UTC"));
    }

    #[test]
    fn media_reports_are_read_from_the_console() {
        let (frame, m) = parse_media(&format!("{MEDIA_PREFIX}7-A {{\"playing\":true,\"title\":\" Song \",\"artist\":\"Band\",\"duration\":200.5,\"position\":12}}")).map(|(f, m)| (f.to_string(), m.unwrap())).unwrap();
        assert_eq!(frame, "7-A");
        assert_eq!((m.playing, m.title.as_str(), m.artist.as_str(), m.duration, m.position), (true, "Song", "Band", 200.5, 12.0));
        let cover = |u: &str| parse_media(&format!("{MEDIA_PREFIX}7-A {{\"cover\":\"{u}\"}}")).unwrap().1.unwrap().cover;
        assert_eq!((cover("https://a.com/x.jpg").as_str(), cover("file:///c:/x").as_str()), ("https://a.com/x.jpg", ""));
        assert_eq!(parse_media(&format!("{MEDIA_PREFIX}7-A null")), Some(("7-A", None)));
        assert_eq!(parse_media("hello"), None);

        // A frame that plays is the tab's sound over a page that's paused, until it goes.
        let (mut frames, paused) = (vec![], Media { playing: false, title: "Page".into(), ..m.clone() });
        assert_eq!(heard_in(&mut frames, "2-B", Some(m.clone())), Some(m.clone()));
        assert_eq!(heard_in(&mut frames, "1-A", Some(paused.clone())), Some(m));
        assert_eq!(heard_in(&mut frames, "2-B", None), Some(paused));
        assert_eq!(heard_in(&mut frames, "1-A", None), None);
    }

    #[test]
    fn an_icon_gives_its_sites_colour() {
        let of = |p: &[[u8; 4]]| icon_color(&p.concat());
        // YouTube's: red with a white triangle, on nothing.
        assert_eq!(of(&[[255, 0, 0, 255], [250, 0, 0, 255], [255, 255, 255, 255], [0, 0, 0, 0]]).as_deref(), Some("FD0000"));
        assert_eq!(of(&[[20, 20, 20, 255], [255, 255, 255, 255], [0, 255, 0, 0]]), None);
        // Red goes on past the wheel's end.
        assert_eq!(of(&[[255, 0, 4, 255], [255, 4, 0, 255]]).as_deref(), Some("FF0202"));
        assert_eq!(of(&[]), None);
    }

    #[test]
    fn cefs_disabled_features_stay() {
        assert_eq!(with_feature("AperitifHelpers", "X"), "AperitifHelpers,X");
        assert_eq!(with_feature("X, ,", "X"), "X");
    }
}
