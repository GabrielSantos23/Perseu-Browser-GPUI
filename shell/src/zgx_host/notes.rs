//! What sites notify (web/notices.rs), shown as Settings › General › Notifications says: on Perseus' cards
//! (ui/notifications.luau), in a window of their own at the screen's corner so they're over other apps too, or as
//! Windows' own notifications.
use super::*;
use crate::web::notices::{self, Do, Notice};
use std::{collections::{HashMap, VecDeque}, sync::{Mutex, atomic::AtomicBool as Flag}, time::Instant};
use windows::{
    core::{h, w, Interface, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    Win32::{System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ}, UI::Shell::{DefSubclassProc, SetWindowSubclass}},
    UI::Notifications::*,
};
use zgx_desktop::{WindowHandle, WindowLevel};

#[derive(Default)]
struct State {
    seen: u64,
    now: Vec<Notice>,
    cards: Option<WindowHandle>,
    /// The cards' scripts, once their window is made.
    host: Option<ScriptHost>,
    windows: Option<Toasts>,
    /// One waits for its picture before Windows is given it.
    waiting: bool,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    /// The site a button was last pressed for, and when.
    static ANSWERED: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) };
}

/// A page took the keyboard: whether that's its site answering a button just pressed ("Accept" opens the call), so its
/// tab comes in front.
pub(super) fn answers(url: &str) -> bool {
    ANSWERED.with_borrow_mut(|a| {
        let yes = a.as_ref().is_some_and(|(site, at)| at.elapsed() < Duration::from_secs(3) && same(url, site));
        if yes { *a = None }
        yes
    })
}
fn same(url: &str, site: &str) -> bool { web::host(url).trim_start_matches("www.") == site.trim_start_matches("www.") }

/// Each turn of the window in front's loop.
pub(super) fn tick(win: &Rc<Win>) {
    for (id, site, what) in std::mem::take(&mut *PRESSED.lock().unwrap()) { act(id, &site, what) }
    let host = STATE.with_borrow_mut(|s| {
        let changed = notices::changed(&mut s.seen);
        if changed.is_none() && !s.waiting { return None }
        if let Some(now) = changed { s.now = now }
        s.waiting = false;
        let toasts = setting("notifications") == "windows";
        if toasts && s.windows.is_none() { s.windows = Toasts::new().ok() }
        if let Some(t) = &mut s.windows { s.waiting = t.show(if toasts { &s.now } else { &[] }) }
        // Where Windows gives no notifier, the cards stay.
        if s.now.is_empty() || (toasts && s.windows.is_some()) {
            s.host = None;
            if let Some(w) = s.cards.take() { w.close() }
            return None;
        }
        if s.cards.is_none() { s.cards = Some(open(win)) }
        s.host.clone().map(|h| (h, s.now.clone()))
    });
    if let Some((host, now)) = host { tell(&host, &now) }
}

/// The browser's last window is gone: nothing of a notification stays to be pressed in vain.
pub(crate) fn end() {
    STATE.with_borrow_mut(|s| {
        // One left open keeps Chromium from ending (web.rs `shutdown` waits its 12 s out).
        for n in &s.now { notices::act(n.id, Do::Close) }
        s.host = None;
        if let Some(w) = s.cards.take() { w.close() }
        if let Some(t) = s.windows.take() { t.clear() }
    });
}

fn act(id: Option<isize>, site: &str, what: Do) {
    if matches!(what, Do::Press(_)) { ANSWERED.set(Some((site.to_string(), Instant::now()))) }
    let opens = matches!(what, Do::Open);
    if let Some(id) = id { notices::act(id, what) }
    if opens { come(site) }
}

/// The site's tab in front, wherever it is: the one that notified first.
fn come(site: &str) {
    let mut found = None;
    for w in wins::all() {
        for t in w.model.borrow().tabs.iter().filter(|t| same(&t.url, site)) {
            if found.is_none() || t.news { found = Some((w.clone(), t.id)) }
            if t.news { break }
        }
    }
    let Some((w, id)) = found else { return };
    w.model.borrow_mut().select(id);
    crate::win::bring_forward(w.hwnd.get());
}

// ---------------------------------------------------------------- Perseus' cards

/// The window, in points: the card with room for its shadow, which is its gap from the screen's corner too.
const WIDTH: f64 = 360.0 + 2.0 * 16.0;

fn tell(host: &ScriptHost, notes: &[Notice]) {
    for n in notes {
        let picture = n.icon.clone().and_then(|(w, h, px)| zgx::image::ImageData::new(w, h, px).ok());
        host.image(&format!("note{}", n.id), picture.map(std::sync::Arc::new));
    }
    let list: Vec<_> = notes.iter().map(|n| serde_json::json!({"id": n.id.to_string(), "site": n.site, "title": n.title, "body": n.body, "actions": n.actions, "icon": n.icon.is_some()})).collect();
    host.shared("notes", Value::Nil).set(Value::from_json(&serde_json::Value::from(list).to_string()).unwrap_or_default());
}

fn open(win: &Win) -> WindowHandle {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let title = format!("Perseus notifications {} {}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let options = WindowOptions { title: title.clone(), width: WIDTH, height: 140.0, transparent: true, decorations: false, resizable: false, shadow: false, visible: false, level: WindowLevel::AlwaysOnTop, ..Default::default() };
    win.windows.open(options, move |cx| {
        let host = ScriptHost::new(&cx.ui.runtime, ui_dir().join("notifications.luau")).app_id("perseus");
        host.on_error(|m| { eprintln!("ui: {m}"); crate::telemetry::script_error(&m) });
        host.shared("prefs", prefs_value());
        host.shared("l10n", Value::from_json(&format!(r#"{{"system":"{}","pt":{}}}"#, crate::l10n::system(), include_str!("../l10n_pt.json"))).unwrap_or_default());
        host.shared("system_light", Value::Bool(crate::win::apps_light()));
        if let Ok(img) = image::load_from_memory(include_bytes!("../../assets/perseus.png")).map(|i| i.thumbnail(64, 64).to_rgba8()) {
            host.image("logo", zgx::image::ImageData::new(img.width(), img.height(), img.into_raw()).ok().map(std::sync::Arc::new));
        }
        tell(&host, &STATE.with_borrow(|s| s.now.clone()));
        // "id", "id,site" and "id,button,site".
        host.action("note_open", |v| if let Some((id, site)) = pair(&v) { act(Some(id), &site, Do::Open) });
        host.action("note_press", |v| if let Some((id, rest)) = pair(&v) {
            if let Some((i, site)) = rest.split_once(',') { if let Ok(i) = i.parse() { act(Some(id), site, Do::Press(i)) } }
        });
        host.action("note_close", |v| if let Some((id, _)) = pair(&v) { act(Some(id), "", Do::Close) });
        host.action("note_settings", |_| if let Some(w) = wins::front_normal() {
            static ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
            w.tell("site_settings", Value::Num(ASKED.fetch_add(1, Ordering::Relaxed) as f64));
            crate::win::bring_forward(w.hwnd.get());
        });
        host.action("note_hold", |v| notices::HELD.store(matches!(v, Value::Bool(true)), Ordering::Relaxed));
        let (window, shown) = (cx.window.clone(), std::cell::Cell::new(false));
        host.action("note_size", move |v| {
            let Some(height) = v.as_f64().filter(|h| *h > 0.0) else { return };
            place(&title, height);
            if !shown.replace(true) { window.set_visible(true) }
        });
        let _ = host.reload();
        cx.on_closed(|| notices::HELD.store(false, Ordering::Relaxed));
        cx.render(host.view());
        STATE.with_borrow_mut(|s| s.host = Some(host));
    })
}

fn pair(v: &Value) -> Option<(isize, String)> {
    let Value::Str(s) = v else { return None };
    let (id, rest) = s.split_once(',').unwrap_or((s, ""));
    Some((id.parse().ok()?, rest.to_string()))
}

/// The cards' window at the corner of the screen by the clock, `height` points of it, never taking the keyboard nor a
/// place in the taskbar.
fn place(title: &str, height: f64) {
    unsafe {
        let Ok(hwnd) = FindWindowW(w!("Window Class"), &HSTRING::from(title)) else { return };
        if SetWindowSubclass(hwnd, Some(aside), 1, 0).as_bool() { SetWindowLongW(hwnd, GWL_EXSTYLE, GetWindowLongW(hwnd, GWL_EXSTYLE)); }
        let mut work = RECT::default();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut work).cast()), Default::default()).is_err() { return }
        let k = GetDpiForWindow(hwnd).max(96) as f64 / 96.0;
        let (w, h) = ((WIDTH * k).round() as i32, ((height * k).ceil() as i32).min(work.bottom - work.top));
        let _ = SetWindowPos(hwnd, None, work.right - w, work.bottom - h, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// winit writes the window's styles again whenever it likes: each time, they keep it off the taskbar and the keyboard.
unsafe extern "system" fn aside(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_STYLECHANGING && w.0 as i32 == GWL_EXSTYLE.0 {
        let new = unsafe { &mut (*(l.0 as *mut STYLESTRUCT)).styleNew };
        *new = *new & !WS_EX_APPWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0;
    }
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

// ---------------------------------------------------------------- Windows' own

/// What was pressed on one of Windows', until the loop's next turn: they say it on a thread of their own.
static PRESSED: Mutex<Vec<(Option<isize>, String, Do)>> = Mutex::new(Vec::new());
/// Who Windows shows as the one notifying (installer/perseus.iss takes it away).
const APP: &str = "Perseus.Browser";
/// How many past ones can still be pressed, and pictures are kept for.
const PAST: usize = 20;
/// How long one waits for its picture: it comes a moment after the rest.
const PICTURE: Duration = Duration::from_millis(500);

struct Toasts {
    app: HSTRING,
    notifier: ToastNotifier,
    /// By their id: as shown, or since when it waits for its picture.
    now: HashMap<isize, Result<(Notice, ToastNotification, std::sync::Arc<Flag>), Instant>>,
    past: VecDeque<ToastNotification>,
    count: usize,
}

impl Toasts {
    fn new() -> windows::core::Result<Toasts> {
        let app = match crate::win::package_aumid() {
            Some(app) => HSTRING::from(app),
            None => {
                let icon = store::profile().join("perseus.png");
                let _ = std::fs::write(&icon, include_bytes!("../../assets/perseus.png"));
                let key = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{APP}"));
                for (name, value) in [(h!("DisplayName"), HSTRING::from("Perseus")), (h!("IconUri"), HSTRING::from(icon.as_path()))] {
                    let wide: Vec<u16> = value.iter().copied().chain([0]).collect();
                    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, name, REG_SZ.0, Some(wide.as_ptr().cast()), wide.len() as u32 * 2) }.ok()?;
                }
                HSTRING::from(APP)
            }
        };
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&app)?;
        Ok(Toasts { app, notifier, now: HashMap::new(), past: VecDeque::new(), count: 0 })
    }

    /// `notes` are those there are. True while one waits for its picture.
    fn show(&mut self, notes: &[Notice]) -> bool {
        let gone: Vec<isize> = self.now.keys().copied().filter(|id| !notes.iter().any(|n| n.id == *id)).collect();
        for id in gone { self.drop(id, true) }
        let mut waiting = false;
        for n in notes {
            match self.now.get(&n.id) {
                Some(Ok((was, ..))) if (&was.site, &was.title, &was.body, &was.actions) == (&n.site, &n.title, &n.body, &n.actions) => continue,
                Some(Ok(_)) => self.drop(n.id, false),
                Some(Err(since)) if n.icon.is_none() && since.elapsed() < PICTURE => { waiting = true; continue }
                None if n.icon.is_none() => { self.now.insert(n.id, Err(Instant::now())); waiting = true; continue }
                _ => {}
            }
            self.count += 1;
            match self.toast(n) {
                Ok((toast, live)) => { self.now.insert(n.id, Ok((n.clone(), toast, live))); }
                Err(e) => eprintln!("notification: {e}"),
            }
        }
        waiting
    }

    /// Its site took it back (`keep`: or its time is up, and it stays among Windows' to be read and pressed later,
    /// unless it has buttons: they'd do nothing).
    fn drop(&mut self, id: isize, keep: bool) {
        let Some(Ok((n, toast, live))) = self.now.remove(&id) else { return };
        live.store(false, Ordering::Relaxed);
        if !keep || !n.actions.is_empty() { let _ = self.notifier.Hide(&toast); return }
        self.past.push_back(toast);
        if self.past.len() > PAST { self.past.pop_front(); }
    }

    fn toast(&self, n: &Notice) -> windows::core::Result<(ToastNotification, std::sync::Arc<Flag>)> {
        let picture = n.icon.as_ref().and_then(|(w, h, px)| {
            let path = std::env::temp_dir().join(format!("perseus-note-{}-{}.png", std::process::id(), self.count % PAST));
            image::save_buffer(&path, px, *w, *h, image::ColorType::Rgba8).ok()?;
            Some(path.to_string_lossy().into_owned())
        });
        let xml = XmlDocument::new()?;
        xml.LoadXml(&HSTRING::from(toast_xml(n, picture.as_deref())))?;
        let toast = ToastNotification::CreateToastNotification(&xml)?;
        let live = std::sync::Arc::new(Flag::new(true));
        let press = {
            let (id, site, live) = (n.id, n.site.clone(), live.clone());
            // Gone from Chromium, its box's id may be another's: then only its tab comes.
            move |what| { PRESSED.lock().unwrap().push((live.load(Ordering::Relaxed).then_some(id), site.clone(), what)); web::wake_ui() }
        };
        let pressed = press.clone();
        toast.Activated(&TypedEventHandler::new(move |_, args: windows::core::Ref<windows::core::IInspectable>| {
            let button = args.ok()?.cast::<ToastActivatedEventArgs>()?.Arguments()?.to_string();
            pressed(button.parse().map_or(Do::Open, Do::Press));
            Ok(())
        }))?;
        toast.Dismissed(&TypedEventHandler::new(move |_, args: windows::core::Ref<ToastDismissedEventArgs>| {
            if args.ok()?.Reason()? == ToastDismissalReason::UserCanceled { press(Do::Close) }
            Ok(())
        }))?;
        self.notifier.Show(&toast)?;
        Ok((toast, live))
    }

    fn clear(&self) {
        let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&self.app));
        for i in 0..PAST { let _ = std::fs::remove_file(std::env::temp_dir().join(format!("perseus-note-{}-{i}.png", std::process::id()))); }
    }
}

fn toast_xml(n: &Notice, picture: Option<&str>) -> String {
    // XML has no way to say the control characters a site may send, tab and line ends aside.
    let x = |s: &str| s.chars().filter(|c| !c.is_control() || matches!(c, '\t' | '\n')).collect::<String>()
        .replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let picture = picture.map(|p| format!(r#"<image placement="appLogoOverride" src="{}"/>"#, x(p))).unwrap_or_default();
    let buttons: String = n.actions.iter().enumerate().map(|(i, a)| format!(r#"<action content="{}" arguments="{i}"/>"#, x(a))).collect();
    let (long, actions) = if buttons.is_empty() { ("", String::new()) } else { (r#" duration="long""#, format!("<actions>{buttons}</actions>")) };
    format!(r#"<toast{long}><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text><text placement="attribution">{}</text>{picture}</binding></visual>{actions}</toast>"#, x(&n.title), x(&n.body), x(&n.site))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sites_words_stay_words_in_windows_notification() {
        let n = Notice { id: 1, site: "a.com".into(), title: "<b> & \"c\"\u{1}".into(), body: "x\ny".into(), actions: vec!["<Yes>".into(), "No".into()], icon: None };
        let xml = XmlDocument::new().unwrap();
        xml.LoadXml(&HSTRING::from(toast_xml(&n, None))).unwrap();
        let all = |tag: &str| { let l = xml.GetElementsByTagName(&HSTRING::from(tag)).unwrap(); (0..l.Length().unwrap()).map(|i| l.Item(i).unwrap()).collect::<Vec<_>>() };
        assert_eq!(all("text").iter().map(|t| t.InnerText().unwrap().to_string()).collect::<Vec<_>>(), ["<b> & \"c\"", "x\ny", "a.com"]);
        assert_eq!(all("action").len(), 2);
    }
}
