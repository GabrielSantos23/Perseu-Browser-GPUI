//! The zgx shell (the default; `--egui` runs the old shell): the window and its interface drawn by zgx from the Luau in `ui/`, pages
//! drawn by CEF as in the egui shell (`web`). Phase 1 of docs/zgx-migration-plan.md: one tab, the bar, the page.
//! What phase 0 found (spikes/zgx-cef) is kept here: the page is a CEF child window of zgx's, which needs zgx's
//! redirection surface (`ZGX_REDIRECT`, zgx-desktop.patch), a nudge for zgx's loop, and a hook for presses in the page.
use crate::web::{self, Web};
use crate::store;
use crate::bridge::{Model, Tab};
use crate::wins::{self, me, Win};
use crate::split::Split;
use egui::{pos2, Pos2, Rect};
use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::atomic::{AtomicBool, Ordering}, time::Duration};
use windows::Win32::{Foundation::*, UI::HiDpi::GetDpiForWindow, UI::WindowsAndMessaging::*};
use zgx_desktop::{Application, Titlebar, WindowContext, WindowOptions};
use zgx_script::{ScriptHost, Value};

/// The sidebar (ui/tokens.luau `size.sidebar` + 12) and the gap around the page's card, in points.
pub(crate) const SIDEBAR: f32 = 252.0;
pub(crate) const GUTTER: f32 = 4.0;
/// The card's corner radius (theme.rs `radius::MD`).
const CARD_RADIUS: f32 = 10.0;
/// Whether the tab is still loading, for `--screenshot` to wait on.
static LOADING: AtomicBool = AtomicBool::new(true);

/// Types `QUESTION` into Gemini's field once it's there, then presses Send once that's on (15 s at most each).
const GEMINI_TYPE: &str = r#"(()=>{const q=QUESTION;let n=0;const t=setInterval(()=>{const e=document.querySelector('rich-textarea .ql-editor[contenteditable="true"],div.ql-editor[contenteditable="true"]');if(!e){if(++n>60)clearInterval(t);return}clearInterval(t);e.focus();document.execCommand('insertText',false,q);let k=0;const s=setInterval(()=>{const b=document.querySelector('button.send-button:not([aria-disabled="true"]),button[aria-label*="Send"]:not([disabled]):not([aria-disabled="true"])');if(b){clearInterval(s);b.click()}else if(++k>60)clearInterval(s)},250)},250)})()"#;

/// The scripts: `ui/` beside the program (a copied build), else the crate's own while it is developed.
fn ui_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("ui")));
    match beside {
        Some(dir) if dir.join("app.luau").is_file() => dir,
        _ => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui"),
    }
}

/// A tab's `icon` while it shows the icon saved for its site (its page has given none yet).
const STORED_ICON: u64 = 1 << 40;

/// The popup of an extension that captures a tab (ext.rs `captures`), once the tab is granted it and named: its window's id and its address.
static CAPTURE_POPUP: std::sync::Mutex<Option<(u32, String)>> = std::sync::Mutex::new(None);

/// The extensions changed (added, on or off, pinned, removed), counted: each window's loop publishes them again.
static EXT_CHANGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// An extension added, turned on or off or removed waits for the next start: no DevTools pipe to apply it now.
static EXT_RESTART: AtomicBool = AtomicBool::new(false);

/// "on", "off", "pin", "unpin" or "remove" an extension (Settings, its page, the Web Store's Remove from Chrome),
/// applied in the running browser over the DevTools pipe as in the egui shell (`Act::ExtToggle`).
fn ext_change(op: &str, id: &str) {
    let Some(e) = crate::ext::installed().into_iter().find(|e| e.id == id) else { return };
    // The bundled ad blocker can't be removed: switched off instead, and that is Settings › Block trackers and ads.
    let op = if crate::ext::is_bundled(&e) && op == "remove" { "off" } else { op };
    if crate::ext::is_bundled(&e) && (op == "on" || op == "off") {
        save_setting("block_trackers", if op == "on" { "1" } else { "0" });
    }
    match op {
        "on" | "off" => crate::ext::set_enabled(&e, op == "on"),
        "pin" | "unpin" => crate::ext::set_pinned(id, op == "pin"),
        "remove" => crate::ext::remove(&e),
        _ => return,
    }
    if op != "pin" && op != "unpin" {
        if crate::pipe::ready() {
            // shortcut: unloads by the folder's id, which is Chromium's for Store installs (their key is in the
            // manifest) but not always for a folder added by hand; that one goes at the next start.
            let (dir, id, on) = (e.dir.clone(), e.id.clone(), op == "on");
            std::thread::spawn(move || drop(if on { crate::pipe::load(&dir).map(|_| ()) } else { crate::pipe::unload(&id) }));
        } else {
            EXT_RESTART.store(true, Ordering::Relaxed);
        }
    }
    EXT_CHANGES.fetch_add(1, Ordering::Relaxed);
    web::wake_ui();
}

/// The host's actions, each run as its window (wins.rs `me`); `counted` ones are counted by their name as the interface
/// asks for them (telemetry.rs, while usage is shared), never with what they carry.
trait Actions {
    fn does(&self, name: &str, action: impl Fn(Value) + 'static);
    fn counted(&self, name: &str, action: impl Fn(Value) + 'static);
}
impl Actions for ScriptHost {
    fn does(&self, name: &str, action: impl Fn(Value) + 'static) {
        let win = me();
        win.actions.borrow_mut().push(name.into());
        self.action(name, move |v| {
            let _in = wins::enter(&win);
            action(v)
        });
    }
    fn counted(&self, name: &str, action: impl Fn(Value) + 'static) {
        let key = format!("ui:{name}");
        self.does(name, move |v| {
            crate::telemetry::count(&key);
            action(v)
        });
    }
}

/// A setting as Settings saved it, else its default (settings.rs `DEFAULTS`).
pub(crate) fn setting(key: &str) -> String {
    let saved = store::saved_setting(key);
    saved.or_else(|| crate::settings::DEFAULTS.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string())).unwrap_or_default()
}

/// `shot`: `--screenshot <file.png>`, the window's picture (page included) after about two seconds, then it closes.
pub fn run(url: Option<String>, shot: Option<String>) {
    // zgx-desktop.patch: the window keeps the surface Windows gives it, or CEF's child windows show nothing.
    std::env::set_var("ZGX_REDIRECT", "1");
    // Inter (rsms/inter 4.1, OFL: assets/Inter-OFL.txt), the weights the scripts use.
    // Someone who has used the browser before has had their first run (main.rs), before a default `onboarded=0` is
    // written with the next setting (a look at setup, `--onboarding`, included).
    let saved = store::load_settings();
    if !store::private() && !saved.is_empty() && !saved.iter().any(|(k, _)| k == "onboarded") {
        save_setting("onboarded", "1");
    }
    let first_run = crate::zgx_onboarding::due();
    // Until zgx has kept a frame of its own (frame_autosave below), the size the egui shell left (window.txt).
    let left = store::load_window().rect.map(|r| (r[2], r[3])).unwrap_or((1440., 900.));
    let (win_w, win_h) = if first_run { crate::zgx_onboarding::WINDOW } else { left };
    // Where the window was left, its size and whether it was maximized (kept by zgx in the registry): named by the
    // profile's folder, so each profile, and a test's profile elsewhere, keeps its own; the private window's apart.
    let autosave = (!first_run && shot.is_none())
        .then(|| format!("{}{}", store::profile().display(), if store::private() { " (private)" } else { "" }));
    let inter = |bytes: &[u8]| zgx_gpu::text::FontData::new(bytes.to_vec()).expect("Inter");
    let result = Application::new()
        .font(inter(include_bytes!("../assets/Inter-Regular.ttf")))
        .font(inter(include_bytes!("../assets/Inter-Medium.ttf")))
        .font(inter(include_bytes!("../assets/Inter-SemiBold.ttf")))
        .window(WindowOptions { frame_autosave: autosave, ..window_options(0, win_w as f64, win_h as f64) })
        .run(move |cx| build(cx, Start { url, shot, first_run, private: store::private(), ..Default::default() }));
    if let Err(e) = result {
        eprintln!("{e}");
    }
}

/// What a window opens with.
#[derive(Default)]
struct Start {
    /// wins.rs `Win::id`.
    id: u32,
    private: bool,
    url: Option<String>,
    shot: Option<String>,
    first_run: bool,
    /// The space in front, as in the window it was opened from.
    space: usize,
    /// A tab from another window, and its page if it comes along.
    tab: Option<(Tab, Option<web::Page>)>,
}

/// The title window `id` is made with, to find it by; the plain one once it's found.
fn first_title(id: u32) -> String { format!("Perseus {} {id}", std::process::id()) }

fn window_options(id: u32, width: f64, height: f64) -> WindowOptions {
    WindowOptions {
        title: first_title(id),
        width,
        height,
        min_size: Some((720., 480.)),
        // Borderless, keeping Windows 11's shadow, corners and resize bands: the scripts draw the buttons (ask's).
        titlebar: Titlebar::Hidden,
        ..Default::default()
    }
}

/// Another window, as big as this one: a step on from it, or with `grab` (a point in it) under the pointer.
fn open_window(start: Start, grab: Option<(f64, f64)>) {
    let win = me();
    let hwnd = HWND(win.hwnd.get() as _);
    let mut place = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let scale = unsafe { GetDpiForWindow(hwnd) }.max(96) as f64 / 96.0;
    let (mut w, mut h) = (1440., 900.);
    let mut bounds = None;
    if unsafe { GetWindowPlacement(hwnd, &mut place) }.is_ok() {
        let r = place.rcNormalPosition;
        let (pw, ph) = ((r.right - r.left).max(0), (r.bottom - r.top).max(0));
        (w, h) = (pw as f64 / scale, ph as f64 / scale);
        let step = (28.0 * scale) as i32;
        if grab.is_none() { bounds = Some(zgx_desktop::WindowBounds { position: Some((r.left + step, r.top + step)), size: (pw as u32, ph as u32) }) }
    }
    let start = Start { id: wins::next_id(), ..start };
    win.windows.open(WindowOptions { bounds, under_pointer: grab, ..window_options(start.id, w, h) }, move |cx| build(cx, start));
}

/// Tab `id` and its page, out of `from`.
fn take_tab(from: &Win, id: u32) -> Option<(Tab, Option<web::Page>)> {
    let tab = from.model.borrow_mut().give(id)?;
    from.split.set(from.split.get().and_then(|s| s.only(|i| i != id)));
    let page = from.web.borrow_mut().as_mut().and_then(|w| w.give(id));
    Some((tab, page))
}

/// Tab `id` from the window it's in into this one, in front; a window left with none closes.
fn tab_in(id: u32) {
    let to = me();
    let Some(from) = wins::others(true).into_iter().find(|w| w.private == to.private && w.model.borrow().tab(id).is_some()) else { return };
    if to.web.borrow().is_none() { return }
    let Some((tab, page)) = take_tab(&from, id) else { return };
    if let Some(w) = to.web.borrow_mut().as_mut() {
        if let Some(page) = page { w.take_in(id, page) }
        if tab.muted { w.set_muted(id, true) }
    }
    to.model.borrow_mut().take_in(tab);
    crate::win::bring_forward(to.hwnd.get());
    if from.model.borrow().tabs.is_empty() { from.window.close() }
}

/// Tab `id` into a window of its own, unless it's all this one has.
fn tab_out(id: u32, grab: Option<(f64, f64)>) {
    let win = me();
    let (tabs, space) = (win.model.borrow().tabs.len(), win.model.borrow().space);
    if tabs < 2 { return }
    let tab = take_tab(&win, id);
    if tab.is_some() { open_window(Start { private: win.private, space, tab, ..Default::default() }, grab) }
}

/// A window's interface and its turn of the loop.
fn build(cx: &mut WindowContext, start: Start) {
    let Start { id, private, url, shot, first_run, space, tab: carried } = start;
    let script = ui_dir().join("app.luau");
    let host = ScriptHost::new(&cx.ui.runtime, script.clone()).app_id("perseus").args(if id == 0 { std::env::args().skip(1).collect::<Vec<String>>() } else { vec![] });
    // The first normal window opens the session; the others begin with a new tab, or the one they're given.
    let session = !private && !wins::all().iter().any(|w| !w.private);
    let mut opened = Model::load(id, session);
    if !session { opened.space = space.min(opened.spaces.len() - 1) }
    let win = Win::new(id, private, host.clone(), cx, opened);
    wins::add(&win);
    let _in = wins::enter(&win);
    let (model, web) = (win.model.clone(), win.web.clone());
    win.onboarding.set(first_run);
    {
        let win = win.clone();
        cx.on_closed(move || wins::closed(&win));
    }
    host.shared("windows", 1.0);
    wins::tell_count();
    host.on_error(|m| { eprintln!("ui: {m}"); crate::telemetry::script_error(&m) });
    // Help improve Perseus (telemetry.rs): what the scripts count, and what the person sends.
    host.shared("telemetry", Value::from_json(&serde_json::json!({ "ready": crate::telemetry::ready(), "survey": crate::telemetry::survey_due() }).to_string()).unwrap_or_default());
    host.does("track", |v| if let Value::Str(s) = &v { crate::telemetry::count(s) });
    let shown = std::cell::Cell::new(false);
    host.does("telemetry_shown", move |_| if id == 0 && !shown.replace(true) { crate::telemetry::shown() });
    host.counted("feedback_send", |v| {
        let Value::Str(s) = &v else { return };
        let (kind, text) = s.split_once('\n').unwrap_or(("other", s));
        let details = if kind == "bug" { crate::feedback::details() } else { String::new() };
        crate::telemetry::feedback(kind, text, &details);
    });
    let window = cx.window.clone();
    host.counted("window_minimize", move |_| window.set_minimized(true));
    let (window, maximized) = (cx.window.clone(), cx.maximized.clone());
    host.counted("window_toggle_maximize", move |_| window.set_maximized(!maximized.with_untracked(|m| *m)));
    let window = cx.window.clone();
    host.counted("window_close", move |_| window.close());
    host.counted("quit", |_| wins::quit());
    // Ctrl+N, or the page menu's Open link in new window, which stays private from a private one.
    host.counted("window_new", |v| {
        let url = if let Value::Str(u) = &v { Some(u.to_string()) } else { None };
        let (private, space) = (me().private && (url.is_some() || store::all_private()), me().model.borrow().space);
        open_window(Start { private, space, url, ..Default::default() }, None)
    });
    host.counted("tab_in", |v| if let Some(id) = v.as_f64() { tab_in(id as u32) });
    // "id", or "id,x,y" for one dragged out of the window, held at that point.
    host.counted("tab_out", |v| {
        let Value::Str(s) = &v else { return };
        let mut parts = s.split(',');
        let Some(id) = parts.next().and_then(|i| i.parse().ok()) else { return };
        tab_out(id, parts.next().and_then(|x| x.parse().ok()).zip(parts.next().and_then(|y| y.parse().ok())))
    });
    // A drag begun on the address (ui/bar.luau): Windows moves the window from here, as from its title bar.
    host.counted("window_move", |_| unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, HTCAPTION, WM_NCLBUTTONDOWN};
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
        SendMessageW(HWND(me().hwnd.get() as _), WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
    });
    host.counted("edge_cover", |v| me().edge.set(v.as_f64().unwrap_or(0.0) as u8));
    host.window_chrome(cx.window_info.titlebar_area.clone(), cx.window_info.controls.clone());
    host.window_state(&cx.ui);
    host.window_size(cx.viewport.clone());
    host.window_maximized(cx.maximized.clone());

    // The model (tabs, spaces) and the pages: CEF waits for the window, found once zgx has made it.
    // Once after an update: what changed, in a tab (updates.rs `show_changes`).
    if session && shot.is_none() {
        if let Some(url) = crate::updates::show_changes(false) { model.borrow_mut().open(&url, true); }
    }
    if let Some(u) = &url {
        model.borrow_mut().open(u, true);
    }
    let page_in = carried.and_then(|(tab, page)| {
        let id = tab.id;
        model.borrow_mut().take_in(tab);
        page.map(|p| (id, p))
    });
    if id > 0 && model.borrow().tabs.is_empty() { model.borrow_mut().open("", true); }
    let page = host.shared("page", Value::from_json(r#"{"url":"","title":"","loading":false,"back":false,"forward":false}"#).unwrap_or_default());
    host.shared("theme", Value::from_json(&theme_json()).unwrap_or_default());
    // A private window (`--private`): its own violet palette whatever the appearance, its own new tab.
    host.shared("private", Value::Bool(store::private()));
    // Settings › Protected video (drm.rs): whether the build has WebView2, and the sites it already sends there.
    // WebView2's profile for this window's DRM pages (ui/edge.luau): the shell profile's own, so logins stay apart;
    // in memory for a private window.
    host.shared("webview_profile", Value::from_json(&serde_json::Value::from(if store::private() { "ephemeral".to_string() } else { format!("perseus-{}", store::profile_name().unwrap_or_else(|| "default".into())) }).to_string()).unwrap_or_default());
    // The player's script, for WebView2's pages too (ui/edge.luau).
    host.shared("media_script", Value::from_json(&serde_json::Value::from(web::MEDIA_SCRIPT).to_string()).unwrap_or_default());
    host.shared("drm", Value::from_json(&serde_json::json!({"available": crate::drm::available(), "sites": crate::drm::SITES}).to_string()).unwrap_or_default());
    host.shared("icons", Value::from_json(&icons_json()).unwrap_or_default());
    // The interface's Portuguese (ui/l10n.luau): the egui shell's catalog, and Windows' language until one's picked.
    host.shared("l10n", Value::from_json(&format!(r#"{{"system":"{}","pt":{}}}"#, crate::l10n::system(), include_str!("l10n_pt.json"))).unwrap_or_default());
    let icon_host = host.clone();
    {
        // A theme change's picture of the window (ui/swipe.luau): zgx takes none on Windows (its
        // `on_snapshot` is macOS's), so the host does, as `host:swipe_shot`.
        let shot_host = host.clone();
        // Named by its caller (Settings keeps its own, under a dialog's), else `swipe_shot`.
        host.counted("window_shot", move |v| {
            let name = if let Value::Str(n) = &v { n.to_string() } else { "swipe_shot".into() };
            let hwnd = HWND(me().hwnd.get() as _);
            let img = if hwnd.0.is_null() { None } else { window_rgba(hwnd).ok() };
            shot_host.image(&name, img.and_then(|(w, h, rgba)| zgx::image::ImageData::new(w, h, rgba).ok()).map(std::sync::Arc::new));
        });
    }
    let shared_model = host.shared("model", Value::from_json(&model.borrow().json()).unwrap_or_default());
    let presses = host.shared("page_press", 0.0);
    // What the command menu and the new tab's field are asked (ui/suggest.luau `ask`): the pages visited that
    // match, most visited and recent first (store.rs History, the egui shell's history.txt), and the search
    // engine's suggestions, fetched off this thread (search.rs Suggester).
    let history = wins::history();
    let suggester = crate::search::Suggester::default();
    let asked = Rc::new(RefCell::new(String::new()));
    let suggestions = host.shared("suggestions", Value::from_json(r#"{"q":"","history":[],"searches":[]}"#).unwrap_or_default());
    {
        let (asked, suggester) = (asked.clone(), suggester.clone());
        host.counted("suggest", move |v| {
            let Value::Str(q) = &v else { return };
            let q = q.trim().to_string();
            let asks = setting("suggestions") != "0" && !q.is_empty() && !crate::search::is_address(&q)
                && crate::search::bang_search(&q).is_none() && crate::search::find_bang(&q).is_none();
            // An engine without suggestions (Perplexity, one added) asks nothing.
            let url = asks.then(|| crate::search::fill_template(crate::search::engine(&setting("search_engine")).3, &q)).filter(|u| !u.is_empty());
            suggester.ask(&q, url, || {});
            *asked.borrow_mut() = q;
        });
    }
    // A Space after a leading "!bang" in a field (ui/suggest.luau `pill`): which site it is, if it's one.
    {
        let hit = host.shared("bang_hit", Value::from_json(r#"{"word":"","name":"","n":0}"#).unwrap_or_default());
        let n = std::cell::Cell::new(0u64);
        host.counted("bang_check", move |v| {
            let Value::Str(w) = &v else { return };
            n.set(n.get() + 1);
            let name = crate::search::find_bang(w).map(|b| b.name).unwrap_or("");
            hit.set(Value::from_json(&serde_json::json!({"word": w.to_string(), "name": name, "n": n.get()}).to_string()).unwrap_or_default());
        });
    }
    // The new tab whose mark is drawn: ui/newtab.luau shows the pictures once they are there.
    let nt_ready = host.shared("nt_ready", 0.0);
    // The new tab's wallpaper (ui/tray.luau): the person's picture copied into the profile, then on a thread the
    // picture and its dots (as a waking page's), shown as `host:nt_wall` and `host:nt_wall_dots`; `nt_wall` counts
    // each one made (0: none).
    {
        let wall = host.shared("nt_wall", 0.0);
        let (wall_host, tasks) = (host.clone(), cx.tasks.clone());
        let made = std::rc::Rc::new(std::cell::Cell::new(0.0));
        let load = std::rc::Rc::new(move |path: Option<PathBuf>| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || { let _ = tx.send(path.and_then(|p| wallpaper(&p))); });
            let (h, wall, made) = (wall_host.clone(), wall.clone(), made.clone());
            tasks.spawn(async move {
                let pics = loop {
                    match rx.try_recv() {
                        Ok(pics) => break pics,
                        Err(std::sync::mpsc::TryRecvError::Empty) => zgx::timer::sleep(Duration::from_millis(40)).await,
                        Err(_) => break None,
                    }
                };
                let data = |img: image::RgbaImage| zgx::image::ImageData::new(img.width(), img.height(), img.into_raw()).ok().map(std::sync::Arc::new);
                match pics {
                    Some((plain, dots)) => {
                        h.image("nt_wall", data(plain));
                        h.image("nt_wall_dots", data(dots));
                        made.set(made.get() + 1.0);
                        wall.set(made.get().into());
                    }
                    None => { wall.set(0.0.into()); }
                }
            });
        });
        let saved = setting("nt_wallpaper");
        if !saved.is_empty() && std::path::Path::new(&saved).is_file() { load(Some(PathBuf::from(saved))) }
        host.counted("nt_wallpaper", move |v| {
            let Value::Str(from) = &v else { return };
            // "?": the person picks it here (a dialog from the script's side closes the tray and its answer with it).
            let from = if from.as_ref() == "?" {
                let Some(p) = crate::ext::pick_image(Some(me().hwnd.get())) else { return };
                p.to_string_lossy().into_owned()
            } else { from.to_string() };
            if store::private() { return }
            let old = setting("nt_wallpaper");
            // Only a wallpaper of ours is let go, whatever the settings file says.
            let ours = |p: &str| std::path::Path::new(p).parent() == Some(store::profile().as_path()) && std::path::Path::new(p).file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("wallpaper-"));
            if from.is_empty() {
                save_setting("nt_wallpaper", "");
                if ours(&old) { let _ = std::fs::remove_file(&old); }
                load(None);
                return;
            }
            // A file of its own, named anew each time so the old one can go while the new one shows.
            let ext = std::path::Path::new(&from).extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase();
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            let to = store::profile().join(format!("wallpaper-{stamp}.{ext}"));
            if std::fs::copy(&from, &to).is_err() { return }
            save_setting("nt_wallpaper", &to.to_string_lossy());
            if ours(&old) && std::path::Path::new(&old) != to { let _ = std::fs::remove_file(&old); }
            load(Some(to));
        });
    }
    // Settings › Appearance › Theme › System: Windows' app mode, looked at every 2 s (ui/model.luau `followSystem`).
    {
        let sys = host.shared("system_light", Value::Bool(crate::win::apps_light()));
        cx.tasks.spawn(async move {
            let mut last = crate::win::apps_light();
            loop {
                zgx::timer::sleep(Duration::from_secs(2)).await;
                let now = crate::win::apps_light();
                if now != last { last = now; sys.set(Value::Bool(now)); }
            }
        });
    }
    // Whether Windows sends links here (default_browser.rs), looked at every 2 s: the new tab offers it until then.
    {
        let default = host.shared("is_default", Value::Bool(crate::default_browser::is_default()));
        cx.tasks.spawn(async move {
            let mut last = crate::default_browser::is_default();
            loop {
                zgx::timer::sleep(Duration::from_secs(2)).await;
                let now = crate::default_browser::is_default();
                if now != last { last = now; default.set(Value::Bool(now)); }
            }
        });
    }
    for (name, go) in [("page_back", Web::back as fn(&Web, u32)), ("page_forward", Web::forward), ("page_reload", Web::reload), ("site_data_clear", Web::clear_site), ("page_stop", Web::stop),
        ("page_print", Web::print)] {
        let (web, model) = (web.clone(), model.clone());
        // A tab's id, or none for the one in front.
        host.does(name, move |v| if let Some(w) = web.borrow().as_ref() { go(w, v.as_f64().map_or(model.borrow().active, |id| id as u32)) });
    }
    // The page menu's (ui/pagemenu.luau): what was right-clicked, as the egui shell's shell.rs `page_menu` does.
    for (name, go) in [("page_download", Web::download as fn(&Web, u32, &str)), ("page_copy_image", Web::copy_image)] {
        let (web, model) = (web.clone(), model.clone());
        host.does(name, move |v| if let (Value::Str(url), Some(w)) = (&v, web.borrow().as_ref()) { go(w, model.borrow().active, url) });
    }
    let (w, m) = (web.clone(), model.clone());
    // The page menu's Picture in Picture: the video under "x,y" in the tab in front, in its own window or back;
    // "" (its shortcut): the one playing, or the first.
    {
        let (w, m) = (web.clone(), model.clone());
        host.counted("page_pip", move |v| {
            let Value::Str(at) = &v else { return };
            let mut xy = at.split(',').map(|n| n.trim().parse::<i32>().ok());
            let at = match (xy.next().flatten(), xy.next().flatten()) { (Some(x), Some(y)) => Some((x, y)), _ => None };
            if let Some(w) = w.borrow().as_ref() { w.picture_in_picture(m.borrow().active, at, true) }
        });
    }
    host.counted("page_inspect", move |v| {
        let Value::Str(at) = &v else { return };
        let mut xy = at.split(',').map(|n| n.trim().parse::<i32>().unwrap_or(0));
        if let Some(w) = w.borrow().as_ref() { w.inspect(m.borrow().active, xy.next().unwrap_or(0), xy.next().unwrap_or(0)) }
    });
    // Ask › Gemini: "here\n<question>" in the tab in front, "tab\n<question>" in a new one.
    let (w, m) = (web.clone(), model.clone());
    host.counted("ask_gemini", move |v| {
        let Value::Str(s) = &v else { return };
        let (place, q) = s.split_once('\n').unwrap_or(("tab", s));
        let url = "https://gemini.google.com/app".to_string();
        let mut m = m.borrow_mut();
        let id = if place == "here" && m.active != 0 {
            let id = m.active;
            if let Some(t) = m.tab_mut(id) { t.url = url.clone(); }
            if let Some(w) = w.borrow_mut().as_mut() { w.open(id, &url); }
            id
        } else {
            m.open(&url, true)
        };
        *me().gemini.borrow_mut() = Some((id, q.to_string(), std::time::Instant::now()));
    });
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_open", move |v| {
        let Value::Str(typed) = &v else { return };
        let url = crate::search::to_url(typed, &setting("search_engine"));
        let mut m = m.borrow_mut();
        let id = if m.active == 0 { m.open(&url, true) } else { m.active };
        if let Some(t) = m.tab_mut(id) {
            t.url = url.clone();
        }
        if let Some(w) = w.borrow_mut().as_mut() {
            w.open(id, &url);
        }
    });
    let m = model.clone();
    host.counted("tab_new", move |_| { m.borrow_mut().open("", true); });
    let m = model.clone();
    // What's typed or an address: a search becomes its engine's address.
    host.counted("tab_open", move |v| if let Value::Str(url) = &v { m.borrow_mut().open(&crate::search::to_url(url, &setting("search_engine")), true); });
    // The extensions (the toolbar menu, egui's `extensions_menu`; Settings › Extensions): every one added, pinned
    // first, published again whenever one is added, turned on or off, pinned or removed (EXT_CHANGES).
    let ext_shared = host.shared("extensions", Value::from_json("[]").unwrap_or_default());
    EXT_CHANGES.fetch_add(1, Ordering::Relaxed);
    // Whether a change waits for a restart (EXT_RESTART), told at once so the scripts can say so after ext_set.
    let ext_restart = host.shared("ext_restart", Value::Bool(false));
    host.counted("ext_set", move |v| {
        // "on:id", "off:id", "pin:id", "unpin:id" or "remove:id".
        let Value::Str(s) = &v else { return };
        let Some((op, id)) = s.split_once(':') else { return };
        ext_change(op, id);
        if EXT_RESTART.load(Ordering::Relaxed) { ext_restart.set(Value::Bool(true)); }
    });
    // Restart to apply changes: every window closes and main.rs starts the browser again once it has gone.
    host.counted("restart", |_| { crate::RESTART.store(true, Ordering::Relaxed); wins::quit() });
    let m = model.clone();
    // The Extensions page's Options: the extension's own settings page, in a tab.
    host.counted("ext_options", move |v| {
        let Value::Str(id) = &v else { return };
        let Some(e) = crate::ext::installed().into_iter().find(|e| e.id.as_str() == &**id) else { return };
        if let Some(o) = e.options.as_ref() { m.borrow_mut().open(&e.page(o), true); }
    });
    let m = model.clone();
    host.counted("tab_select", move |v| if let Some(id) = v.as_f64() { m.borrow_mut().select(id as u32) });
    // The shell's own pages beside Settings (`perseus://history`): its tab in front, or a new one.
    let m = model.clone();
    host.counted("own_open", move |v| {
        let Value::Str(name) = &v else { return };
        let url = format!("perseus://{}", &**name);
        let mut m = m.borrow_mut();
        match m.tabs.iter().find(|t| t.url == url).map(|t| t.id) {
            Some(id) => m.select(id),
            None => { m.open(&url, true); }
        }
    });
    let (w, m) = (web.clone(), model.clone());
    host.counted("tab_close", move |v| {
        let Some(id) = v.as_f64().map(|id| id as u32) else { return };
        m.borrow_mut().close(id);
        if let Some(w) = w.borrow_mut().as_mut() {
            w.close(id);
        }
    });
    // The sidebar's Archive: the tab put away in the profile's archived tabs (the egui shell's file), then closed.
    let archived_json = || {
        let list: Vec<_> = store::load_archived().into_iter().rev().map(|b| serde_json::json!({"url": b.url, "title": b.title})).collect();
        Value::from_json(&serde_json::Value::Array(list).to_string()).unwrap_or_default()
    };
    let archived = host.shared("archived", archived_json());
    let archived_idle = archived.clone();
    let (w, m) = (web.clone(), model.clone());
    host.counted("tab_archive", move |v| {
        let Some(id) = v.as_f64().map(|id| id as u32) else { return };
        archive_tabs(&mut m.borrow_mut(), w.borrow_mut().as_mut(), &[id]);
        archived.set(archived_json());
        wins::tell_others("archived", &archived_json());
    });
    let m = model.clone();
    // Settings › Keyboard shortcuts: the keys the shell answers in a page too (ui/app.luau sends them).
    host.counted("shell_keys", |v| if let Value::Str(s) = &v { *web::SHELL_KEYS.lock().unwrap() = s.split_whitespace().map(str::to_string).collect() });
    host.counted("space_new", move |v| {
        let name = if let Value::Str(n) = &v { n } else { "" };
        m.borrow_mut().new_space(name);
        // The spaces are every window's.
        for w in wins::others(false) { w.model.borrow_mut().add_space(name) }
    });
    // Settings › Spaces: "i|name", "i|icon:<name>", or the index to delete.
    host.counted("space_edit", move |v| {
        let Value::Str(s) = &v else { return };
        let Some((i, what)) = s.split_once('|') else { return };
        let Ok(i) = i.parse::<usize>() else { return };
        for w in wins::others(false).into_iter().chain([me()]) {
            let mut m = w.model.borrow_mut();
            if let Some(icon) = what.strip_prefix("icon:") {
                m.edit_space(i, None, Some(icon), None)
            } else if let Some(c) = what.strip_prefix("color:") {
                m.edit_space(i, None, None, c.parse().ok())
            } else {
                m.edit_space(i, Some(what), None, None)
            }
        }
    });
    host.counted("space_delete", |v| if let Some(i) = v.as_f64() {
        for w in wins::others(false).into_iter().chain([me()]) { w.model.borrow_mut().delete_space(i as usize) }
    });
    // The downloads panel (main.rs's `Act::DlOp`): "op:id", op one of pause, resume, cancel, open, show, remove,
    // delete (to the Recycle Bin) or clear.
    let dl_shared = host.shared("downloads", Value::from_json("[]").unwrap_or_default());
    host.counted("dl", |v| {
        let Value::Str(s) = &v else { return };
        let (op, id) = s.split_once(':').unwrap_or((s, "0"));
        let id: u32 = id.parse().unwrap_or(0);
        let d = web::downloads().into_iter().find(|d| d.id == id);
        match (op, d) {
            ("clear", _) => web::clear_downloads(),
            ("pause" | "resume" | "cancel", Some(_)) => web::download_op(id, op),
            ("open", Some(d)) => { let _ = std::process::Command::new("explorer").arg(&d.path).spawn(); }
            ("show", Some(d)) => { let _ = std::process::Command::new("explorer").arg(format!("/select,{}", d.path)).spawn(); }
            ("remove", Some(_)) => web::remove_download(id),
            ("delete", Some(d)) => if crate::win::recycle(&d.path) { web::remove_download(id) },
            _ => {}
        }
        web::wake_ui();
    });
    // Settings › General › Downloads: where they go (`download_dir`, shown), Change… (Windows' folder picker)
    // and back to Downloads.
    {
        let shown = host.shared("download_dir", dl_dir_value());
        let sh = shown.clone();
        host.counted("download_dir_pick", move |_| {
            let Some(dir) = crate::ext::pick_folder(Some(me().hwnd.get())) else { return };
            save_setting("download_dir", &dir.to_string_lossy());
            sh.set(dl_dir_value());
        });
        host.counted("download_dir_reset", move |_| {
            save_setting("download_dir", "");
            shown.set(dl_dir_value());
        });
    }
    host.counted("downloads_open", |_| { let _ = std::process::Command::new("explorer").arg(web::download_dir()).spawn(); });
    let m = model.clone();
    host.counted("space_select", move |v| if let Some(i) = v.as_f64() { m.borrow_mut().select_space(i as usize) });

    // The tab menu's and the keys' (phase 4).
    let id_of = |v: &Value| v.as_f64().map(|id| id as u32);
    let m = model.clone();
    host.counted("tab_reopen", move |v| { m.borrow_mut().reopen(id_of(&v)); });
    let m = model.clone();
    host.counted("tab_duplicate", move |v| if let Some(id) = id_of(&v) { m.borrow_mut().duplicate(id); });
    let m = model.clone();
    // "id,1" pins, "id,0" unpins: said, not toggled, so a second ask before the model comes back changes nothing.
    host.counted("tab_pin", move |v| {
        let Value::Str(s) = &v else { return };
        if let Some((id, on)) = s.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b == "1"))) { m.borrow_mut().set_pinned(id, on) }
    });
    let m = model.clone();
    host.counted("tab_cycle", move |v| m.borrow_mut().cycle(matches!(v, Value::Bool(true))));
    // The tab switcher (ui/switcher.luau): while it is up, Ctrl let go is watched for here, the page may have
    // the keyboard; it comes as `ctrl_up`.
    {
        let ctrl_up = host.shared("ctrl_up", Value::from_json(r#"{"n":0}"#).unwrap_or_default());
        host.counted("switcher_watch", |v| me().switcher_watch.set(matches!(v, Value::Bool(true))));
        let win = win.clone();
        cx.tasks.spawn(async move {
            let mut n = 0.0;
            loop {
                zgx::timer::sleep(Duration::from_millis(30)).await;
                if !win.switcher_watch.get() { continue }
                #[cfg(windows)]
                let held = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x11) } as u16 & 0x8000 != 0;
                #[cfg(not(windows))]
                let held = false;
                if !held {
                    win.switcher_watch.set(false);
                    n += 1.0;
                    ctrl_up.set(Value::from_json(&format!(r#"{{"n":{n}}}"#)).unwrap_or_default());
                }
            }
        });
    }
    let m = model.clone();
    host.counted("tab_nth", move |v| if let Some(n) = v.as_f64() { m.borrow_mut().nth(n as usize) });
    let (w, m) = (web.clone(), model.clone());
    host.counted("tab_mute", move |v| {
        let Some(id) = id_of(&v) else { return };
        let mut m = m.borrow_mut();
        let Some(t) = m.tab_mut(id) else { return };
        t.muted = !t.muted;
        if let Some(w) = w.borrow_mut().as_mut() {
            w.set_muted(id, t.muted);
        }
    });
    let (w, m) = (web.clone(), model.clone());
    host.counted("tab_close_others", move |v| {
        let Some(id) = id_of(&v) else { return };
        let gone = m.borrow_mut().close_others(id);
        if let Some(w) = w.borrow_mut().as_mut() {
            gone.iter().for_each(|g| w.close(*g));
        }
    });
    host.shared("show_sidebar", Value::Bool(setting("show_sidebar") != "0"));
    host.counted("sidebar_set", |v| save_setting("show_sidebar", if matches!(v, Value::Bool(true)) { "1" } else { "0" }));
    // The layout (ui/model.luau's placement, sidebar_bar, sidebar_side), kept in the profile's settings.
    let layout = ["placement", "sidebar_bar", "sidebar_side"].map(setting).join(",");
    host.shared("layout", Value::Str(layout.into()));
    // Every setting the egui shell keeps (settings.rs DEFAULTS), as saved: ui/settings.luau shows and sets them.
    host.shared("prefs", prefs_value());
    // Settings › Privacy & security as main.rs's `Act::Set` applies them: the blocker, Hide My Location in a
    // private window's pages, and its being left out of screenshots.
    crate::blocker::set_on(setting("block_trackers") == "1");
    crate::blocker::set_off_sites(&setting("block_off_sites"));
    if id == 0 {
        crate::blocker::start();
        crate::guard::start();
    }
    // A warning's buttons (guard.rs, ui/broken.luau): open the site anyway, or back to the page before it.
    {
        let (w, m) = (web.clone(), model.clone());
        host.counted("page_proceed", move |_| {
            let id = m.borrow().active;
            if let Some(w) = w.borrow_mut().as_mut() { w.proceed(id) }
        });
        let (w, m) = (web.clone(), model.clone());
        host.counted("page_leave", move |_| if let Some(w) = w.borrow().as_ref() { w.leave(m.borrow().active) });
    }
    // What the bundled uBO Lite has to hear: a site, and whether it blocks there. Every start says the list again:
    // a private window's copy starts empty.
    let ubol_jobs: Rc<RefCell<Vec<(String, bool)>>> = Rc::new(RefCell::new(if id == 0 { setting("block_off_sites").split_whitespace().map(|s| (s.to_string(), false)).collect() } else { vec![] }));
    let ubol_set = ubol_jobs.clone();
    let (w_set, m_set) = (web.clone(), model.clone());
    host.counted("setting_set", move |v| {
        if let Value::Str(s) = &v {
            if let Some((k, val)) = s.split_once('=') {
                // The blocker is every window's, so its switch is kept from a private one too.
                let _as = (k == "block_trackers").then(|| store::be_private(false));
                let before = setting(k);
                save_setting(k, val);
                crate::telemetry::setting_changed(k, val);
                let on = val == "1" || val == "true";
                match k {
                    "block_trackers" => {
                        crate::blocker::set_on(on);
                        // uBO Lite, when it came with Perseus, loaded or unloaded with the switch.
                        if let Some(e) = crate::ext::installed().into_iter().find(crate::ext::is_bundled) {
                            ext_change(if on { "on" } else { "off" }, &e.id);
                        }
                    }
                    "block_off_sites" if !store::private() || store::all_private() => {
                        crate::blocker::set_off_sites(val);
                        let has = |list: &str, site: &str| list.split_whitespace().any(|s| s == site);
                        let mut jobs = ubol_set.borrow_mut();
                        jobs.extend(val.split_whitespace().filter(|s| !has(&before, s)).map(|s| (s.to_string(), false)));
                        jobs.extend(before.split_whitespace().filter(|s| !has(val, s)).map(|s| (s.to_string(), true)));
                        // uBO Lite has to hear it first: the loop reloads the page then.
                        if crate::ext::bundled_dir().is_none() {
                            if let Some(w) = w_set.borrow().as_ref() { w.reload(m_set.borrow().active) }
                        }
                    }
                    "device_sites" => web::apply_devices(),
                    "hide_location" => for w in wins::all() { if let Some(w) = w.web.borrow().as_ref() { w.set_hide_location(on) } },
                    "allow_screenshots" => for w in wins::all().iter().filter(|w| w.private) { crate::win::exclude_from_capture(Some(w.hwnd.get()), !on) },
                    "after_close" => m_set.borrow_mut().close_to = val.to_string(),
                    _ => {}
                }
                // Every window takes it (ui/model.luau `prefs_now`), but for what's each one's own.
                if !store::private() && k != "show_sidebar" {
                    let all = prefs_value();
                    for w in wins::all() {
                        if k == "after_close" && w.id != me().id { w.model.borrow_mut().close_to = val.to_string() }
                        w.tell("prefs_now", all.clone())
                    }
                }
            }
        }
    });
    // The bookmarks bar's bookmarks and folders (store.rs, the egui shell's files) and how it shows; ui/bookmarks.luau
    // edits them and sends them back whole.
    host.shared("bookmarks", Value::from_json(&bookmarks_json(&host)).unwrap_or_default());
    host.counted("bookmarks_set", move |v| {
        let Ok(j) = serde_json::from_str::<serde_json::Value>(&v.to_json()) else { return };
        let s = |o: &serde_json::Value, k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        if let Some(list) = j.get("marks").and_then(|m| m.as_array()) {
            let list: Vec<store::Bookmark> = list.iter().filter(|b| !s(b, "url").is_empty()).map(|b| store::Bookmark {
                url: s(b, "url"), title: s(b, "title"), folder: s(b, "folder"), icon_only: b.get("icon_only").and_then(|x| x.as_bool()).unwrap_or(false),
            }).collect();
            store::save_bookmarks(&list);
        }
        if let Some(f) = j.get("folders").and_then(|m| m.as_array()) {
            store::save_folders(&f.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>());
        }
        tell_bookmarks();
    });
    host.counted("card", |v| {
        if let Value::Str(s) = &v {
            let n: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
            if n.len() >= 3 { me().card.set((n[0], n[1], n[2])) }
            me().card_top.set(n.get(3).is_none_or(|r| *r != 0.0));
        }
    });
    host.counted("top_cover", |v| me().top_cover.set(v.as_f64().unwrap_or(0.0) as f32));
    // Split view (split.rs): the tab in front beside tab `v`, both web pages, or `v` with those already beside it;
    // `split_share` drags a handle; `split_out` takes one tab out; `unsplit` goes back to one page.
    let m = model.clone();
    host.counted("split", move |v| {
        let m = m.borrow();
        let web = |id: u32| m.tab(id).is_some_and(|t| t.url.starts_with("http") || t.url.starts_with("file:"));
        // ui/menus.luau says so when it isn't two web pages.
        if let Some(id) = v.as_f64().map(|id| id as u32).filter(|&id| id != m.active && web(id) && web(m.active)) {
            me().split.set(Some(me().split.get().filter(|s| s.has(m.active)).unwrap_or(Split::new(m.active, id)).with(id)));
        }
    });
    // "x 0.4": the left column's share; "y 0.4": the top row's.
    host.counted("split_share", |v| {
        let (Value::Str(s), Some(mut split)) = (&v, me().split.get()) else { return };
        let Some((axis, Ok(share))) = s.split_once(' ').map(|(a, n)| (a, n.parse::<f32>())) else { return };
        *if axis == "y" { &mut split.y } else { &mut split.x } = share.clamp(0.2, 0.8);
        me().split.set(Some(split));
    });
    host.counted("split_out", |v| if let Some(id) = v.as_f64() { me().split.set(me().split.get().and_then(|s| s.only(|i| i != id as u32))) });
    host.counted("unsplit", |_| me().split.set(None));
    host.counted("split_preview", |v| me().split_preview.set(matches!(v, Value::Bool(true))));
    // The page menu's "Open Link in Split View": the link in a tab beside the page it's on.
    let m = model.clone();
    host.counted("split_link", move |v| {
        let Value::Str(url) = &v else { return };
        let mut m = m.borrow_mut();
        let front = m.active;
        let id = m.open(url, false);
        me().split.set(Some(me().split.get().filter(|s| s.has(front)).unwrap_or(Split::new(front, id)).with(id)));
    });
    host.counted("modal_cover", |v| me().modal.set(matches!(v, Value::Bool(true))));
    // ui/wake.luau has faded the picture: the page shows.
    host.counted("wake_done", |_| me().waking.set(0));
    host.counted("sidebar_cover", |v| {
        let cover = match &v {
            Value::Str(s) => {
                let n: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
                (n.len() == 3).then(|| (n[0], n[1], n[2]))
            }
            _ => None,
        };
        me().cover.set(cover);
    });
    // Close tabs above / below: the ids come from the model, the pages go with them.
    for (name, above) in [("tab_close_above", true), ("tab_close_below", false)] {
        let (w, m) = (web.clone(), model.clone());
        host.does(name, move |v| {
            let Some(id) = id_of(&v) else { return };
            let mut m = m.borrow_mut();
            for g in m.around(id, above) {
                m.close(g);
                if let Some(w) = w.borrow_mut().as_mut() {
                    w.close(g);
                }
            }
        });
    }
    // A tab asleep keeps its place and lets its page go; it loads again in front.
    let (w, m) = (web.clone(), model.clone());
    {
        // Settings › Performance's memory by tab, as it asks while it's open: the tabs that hold most first.
        let (m, w, sh) = (model.clone(), web.clone(), host.shared("tab_memory", Value::from_json("[]").unwrap_or_default()));
        host.counted("tab_memory", move |_| {
            let (m, w) = (m.borrow(), w.borrow());
            let mut all = w.as_ref().map(|w| w.memory()).unwrap_or_default();
            all.sort_by_key(|t| std::cmp::Reverse(t.1));
            let rows: Vec<_> = all.into_iter().filter_map(|(id, bytes)| m.tab(id).map(|t| serde_json::json!({
                "id": id, "title": if t.title.is_empty() { &t.url } else { &t.title }, "mb": bytes / (1024 * 1024)}))).take(10).collect();
            sh.set(Value::from_json(&serde_json::Value::Array(rows).to_string()).unwrap_or_default());
        });
    }
    host.counted("tab_sleep", move |v| {
        let Some(id) = id_of(&v) else { return };
        // The tab in front goes behind the next one first (a middle click on the pin in front unloads it).
        let mut m = m.borrow_mut();
        if id == m.active { m.cycle(false) }
        if id != m.active {
            if let Some(w) = w.borrow_mut().as_mut() { w.close(id) }
        }
    });
    let (w, m) = (web.clone(), model.clone());
    host.counted("tab_sleep_others", move |v| {
        let Some(id) = id_of(&v) else { return };
        let m = m.borrow();
        if let Some(w) = w.borrow_mut().as_mut() {
            let asleep: Vec<u32> = m.tabs.iter().filter(|t| t.id != id && t.id != m.active && w.has(t.id)).map(|t| t.id).collect();
            asleep.into_iter().for_each(|t| w.close(t));
        }
    });
    // "id,space": Move to space.
    let m = model.clone();
    let m2 = model.clone();
    host.counted("tab_place", move |v| {
        let Value::Str(s) = &v else { return };
        if let Some((id, target)) = s.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))) {
            m2.borrow_mut().place(id, target);
        }
    });
    host.counted("tab_move", move |v| {
        let Value::Str(s) = &v else { return };
        if let Some((id, space)) = s.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))) {
            m.borrow_mut().move_to(id, space);
        }
    });
    // ui/edge.luau: "id\n{json}", what a WebView2 page did.
    let w = web.clone();
    host.counted("edge_report", move |v| {
        let Value::Str(s) = &v else { return };
        let Some((id, report)) = s.split_once('\n').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, serde_json::from_str::<serde_json::Value>(b).ok()?))) else { return };
        if let Some(w) = w.borrow_mut().as_mut() { w.edge_report(id, &report) }
    });
    let (w, m) = (web.clone(), model.clone());
    // What it came to, for ui/model.luau's notice.
    let (zoomed, zoom_n) = (host.shared("zoomed", Value::from_json(r#"{"n":0}"#).unwrap_or_default()), std::cell::Cell::new(0));
    host.counted("page_zoom", move |v| if let (Some(step), Some(w)) = (v.as_f64(), w.borrow().as_ref()) {
        if let Some((percent, changed)) = w.zoom(m.borrow().active, step as i32) {
            zoom_n.set(zoom_n.get() + 1);
            zoomed.set(Value::from_json(&serde_json::json!({"n": zoom_n.get(), "percent": percent, "changed": changed}).to_string()).unwrap_or_default());
        }
    });
    // Find in page (ui/find.luau, overlay.rs `draw_find`): "f" or "b" and the text, the next match either way (a
    // new text starts over); empty, or `page_find_stop`, clears the marks. The count is the page's `found`.
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_find", move |v| {
        let Value::Str(s) = &v else { return };
        let (dir, text) = s.split_once('\n').unwrap_or(("f", s));
        if let Some(w) = w.borrow().as_ref() { w.find(m.borrow().active, text, dir != "b") }
    });
    let (w, m) = (web.clone(), model.clone());
    // Closed (Esc, ×), the page it looked in takes the keyboard back.
    host.counted("page_find_stop", move |_| if let Some(w) = w.borrow().as_ref() {
        let id = m.borrow().active;
        w.stop_finding(id);
        w.focus(id);
    });
    // The keyboard back to the page in front (Settings closed).
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_focus", move |_| if let Some(w) = w.borrow().as_ref() { w.focus(m.borrow().active) });
    // The page's source in a new tab (Ctrl+U), as egui's Act::ViewSource.
    let m = model.clone();
    host.counted("page_source", move |_| {
        let mut m = m.borrow_mut();
        let url = m.tab(m.active).map(|t| t.url.clone()).filter(|u| u.starts_with("http") || u.starts_with("file:"));
        if let Some(url) = url { m.open(&format!("view-source:{url}"), true); }
    });
    // Reader mode (page_scripts/reader.js), in the shell's colours it's given as JSON; run again, it closes.
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_reader", move |v| if let (Value::Str(look), Some(w)) = (&v, w.borrow().as_ref()) {
        w.act(m.borrow().active, &include_str!("page_scripts/reader.js").replace("__LOOK__", look));
    });
    // The page from one language to another (page_scripts/translate.js), "fr>pt" (">pt": from its own, whichever
    // it is), or back in its own words, "".
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_translate", move |v| if let (Value::Str(pair), Some(w)) = (&v, w.borrow().as_ref()) {
        let (from, to) = pair.split_once('>').unwrap_or_default();
        w.act(m.borrow().active, &translate_script(from.into(), to.into()));
    });
    // Has the page in front say its language ("lang") and whether it's an article ("article"), for the buttons
    // beside the address: its `page` has them then.
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_look", move |v| if let (Value::Str(what), Some(w)) = (&v, w.borrow().as_ref()) {
        let id = m.borrow().active;
        if what.contains("lang") { w.run_js(id, &translate_script("".into(), serde_json::Value::Null)) }
        if what.contains("article") { w.run_js(id, &include_str!("page_scripts/reader.js").replace("__LOOK__", "null")) }
    });
    let page_note = host.shared("page_note", Value::from_json(r#"{"n":0,"what":""}"#).unwrap_or_default());
    let (w, m) = (web.clone(), model.clone());
    host.counted("page_devtools", move |_| if let Some(w) = w.borrow().as_ref() { w.devtools(m.borrow().active) });
    // The keyboard comes back to our window (from a page's), for the address field.
    host.counted("window_focus", |_| {
        let hwnd = HWND(me().hwnd.get() as _);
        wins::forget_keyboard(hwnd);
        unsafe { let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(hwnd)); }
    });
    // Sites' asks, one at a time: the first is `permission` (ticket 0 for none) until it is answered.
    let asks: Rc<RefCell<std::collections::VecDeque<(u64, String, String, Vec<String>)>>> = Rc::default();
    let permission = host.shared("permission", Value::from_json(NO_ASK).unwrap_or_default());
    // The sites with something decided (permits.rs), for Settings to list, and what those looked at have.
    let permission_sites = host.shared("permission_sites", Value::Str("".into()));
    let site_permissions = host.shared("site_permissions", Value::from_json("{}").unwrap_or_default());
    let keep_site: Rc<dyn Fn(&str)> = Rc::new(move |origin| {
        if store::private() { return }
        if let Some(list) = crate::permits::with_site(&setting("permission_sites"), origin) {
            save_setting("permission_sites", &list);
            let list = Value::Str(list.into());
            wins::tell_others("permission_sites", &list);
            permission_sites.set(list);
        }
    });
    // Space-separated origins to look at; "origin\nkind\nallow", "block" or "ask" to decide one, then look.
    host.counted("permissions_look", |v| if let Value::Str(s) = &v { crate::permits::run(store::private(), vec![], s.split_whitespace().map(str::to_string).collect()) });
    {
        let keep_site = keep_site.clone();
        host.counted("permission_set", move |v| {
            let Value::Str(s) = &v else { return };
            let mut parts = s.split('\n');
            let (Some(origin), Some(kind), Some(to)) = (parts.next(), parts.next(), parts.next()) else { return };
            let to = match to { "allow" => Some(true), "block" => Some(false), _ => None };
            if to.is_some() { keep_site(origin) }
            crate::permits::run(store::private(), vec![(origin.into(), kind.into(), to)], vec![origin.into()]);
        });
    }
    for (name, allow) in [("permission_allow", true), ("permission_block", false)] {
        let (asks, permission, keep_site) = (asks.clone(), permission.clone(), keep_site.clone());
        host.does(name, move |_| {
            let mut q = asks.borrow_mut();
            if let Some((ticket, ..)) = q.pop_front() {
                if let Some(origin) = web::answer_permission(ticket, allow) { keep_site(&origin) }
            }
            permission.set(ask_value(q.front()));
        });
    }
    // The device picked in the ask (from 0): the list of what sites may reach, for Settings to follow.
    {
        let (asks, permission, sites) = (asks.clone(), permission.clone(), host.shared("device_sites", Value::Str("".into())));
        host.does("permission_device", move |v| {
            let mut q = asks.borrow_mut();
            if let (Some((ticket, ..)), Some(at)) = (q.pop_front(), v.as_f64()) {
                if let Some(list) = web::pick_device(ticket, at as usize) {
                    let list = Value::Str(list.into());
                    wins::tell_others("device_sites", &list);
                    sites.set(list);
                }
            }
            permission.set(ask_value(q.front()));
        });
    }
    let toast = host.shared("toast", Value::from_json(r#"{"n":0,"text":""}"#).unwrap_or_default());
    // What Settings' buttons say back (main.rs's toasts), shown by the loop.
    let notes: Rc<RefCell<Vec<String>>> = Rc::default();
    let ext_pop: Rc<std::cell::Cell<Option<Rect>>> = Rc::default();
    let ext_anchor: Rc<std::cell::Cell<Option<Pos2>>> = Rc::default();
    // An extension's popup (main.rs Act::ExtOpen): its page fitted to what it shows, over the page's top right;
    // a press anywhere else, or it closing itself, closes it. Without a popup, its options in a tab.
    let (m, wb, pop, nt, anchor) = (model.clone(), web.clone(), ext_pop.clone(), notes.clone(), ext_anchor.clone());
    host.counted("ext_open", move |v| {
        let Value::Str(v) = &v else { return };
        // "id" or "id\nright\nbottom": the button it hangs under, in window points.
        let mut parts = v.split('\n');
        let id = parts.next().unwrap_or("");
        let nums: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
        let Some(e) = crate::ext::installed().into_iter().find(|e| e.id.as_str() == id) else { return };
        match (&e.popup, &e.options) {
            (Some(p), _) => if let Some(w) = wb.borrow_mut().as_mut() {
                w.close(crate::EXT_POPUP);
                let target = crate::ext::captures(&e).then(|| w.read(m.borrow().active, |s| s.target.clone()).flatten()).flatten();
                match (target, crate::ext::core_page()) {
                    // Shazam captures the tab as its popup loads: the tab is granted it, as a click on Chrome's
                    // toolbar would, and named in the popup's address (capture.js) before it opens.
                    (Some(target), Some(core)) => {
                        if !w.has(crate::EXT_CORE) { w.open(crate::EXT_CORE, &core) }
                        let (id, url, win) = (e.id.clone(), e.page(p), me().id);
                        std::thread::spawn(move || {
                            if let Err(err) = crate::pipe::grant(&id, &target) { eprintln!("{id} not granted the tab: {err}") }
                            // The page may still be loading: a few tries.
                            let tab = (0..20).find_map(|_| crate::pipe::tab_of(&target, &core).inspect_err(|_| std::thread::sleep(Duration::from_millis(150))).ok());
                            let sep = if url.contains('?') { '&' } else { '?' };
                            *CAPTURE_POPUP.lock().unwrap() = Some((win, match tab { Some(t) => format!("{url}{sep}perseusTab={t}"), None => url }));
                            crate::web::wake_ui();
                        });
                    }
                    _ => w.open_fitted(crate::EXT_POPUP, &e.page(p)),
                }
                anchor.set(if let [r, b] = nums[..] { Some(pos2(r, b)) } else { None });
                pop.set(Some(Rect::NOTHING));
            },
            (None, Some(o)) => { m.borrow_mut().open(&e.page(o), true); }
            (None, None) => nt.borrow_mut().push(format!("{} works on its own: it has no popup", e.name)),
        }
    });
    // Boost (boost.rs): every site's own CSS and JavaScript as `boosts`; `boost_set` saves one site's.
    let boosts = host.shared("boosts", Value::from_json(&crate::boost::all()).unwrap_or_default());
    host.counted("boost_set", move |v| {
        let Value::Str(v) = &v else { return };
        let Ok(b) = serde_json::from_str::<serde_json::Value>(v) else { return };
        let s = |k: &str| b.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        if s("host").is_empty() {
            return;
        }
        crate::boost::set(&s("host"), &s("css"), &s("js"), b.get("on").and_then(|x| x.as_bool()).unwrap_or(true));
        let all = Value::from_json(&crate::boost::all()).unwrap_or_default();
        boosts.set(all.clone());
        for w in wins::others(true) { w.tell("boosts", all.clone()) }
    });
    // Share (the site menu): Windows' share sheet for "url\ntitle".
    let nt = notes.clone();
    host.counted("share", move |v| {
        let Value::Str(v) = &v else { return };
        let (url, title) = v.split_once('\n').unwrap_or((v, ""));
        if let Err(e) = crate::win::share(me().hwnd.get(), title, url) {
            eprintln!("share: {e}");
            nt.borrow_mut().push("Sharing isn't available on this computer".into());
        }
    });
    let (wb, pop) = (web.clone(), ext_pop.clone());
    host.counted("ext_popup_close", move |_| if pop.take().is_some() { if let Some(w) = wb.borrow_mut().as_mut() { w.close(crate::EXT_POPUP) } });
    // Updates (updates.rs): looked up a minute in and every six hours; Settings › About checks now and says
    // what it found; an update waiting installs on quit, or now with Restart. Shared as `update`.
    {
        let update = host.shared("update", Value::from_json(&serde_json::json!({"version": crate::updates::VERSION, "ready": "", "checking": false}).to_string()).unwrap_or_default());
        if std::env::args().any(|a| a == "--update-demo") { crate::updates::demo() }
        // `--update-ready`: an update that looks staged, for looking at its toast (egui's `--demo update`).
        if std::env::args().any(|a| a == "--update-ready") { crate::updates::pretend("0.1.16") }
        else if id == 0 && !store::private() { crate::updates::start(web::wake_ui) }
        host.counted("update_check", |_| crate::updates::check_now(web::wake_ui));
        // Settings › About: what this copy is, for its version block (and Copy).
        host.shared("about", Value::from_json(&serde_json::json!({"version": crate::updates::VERSION, "chromium": crate::feedback::chromium(),
            "os": crate::feedback::os(), "build": crate::feedback::build(), "commit": crate::feedback::commit(),
            "changelog": crate::updates::changelog_url(crate::updates::VERSION)}).to_string()).unwrap_or_default());
        if let Ok(img) = image::load_from_memory(include_bytes!("../assets/perseus.png")).map(|i| i.to_rgba8()) {
            host.image("logo", zgx::image::ImageData::new(img.width(), img.height(), img.into_raw()).ok().map(std::sync::Arc::new));
        }
        host.counted("profile_folder", |_| { let _ = std::process::Command::new("explorer").arg(store::profile()).spawn(); });
        // Restart: the update is put in place as the windows close (main.rs `apply_on_quit`), then Perseus starts.
        host.counted("update_restart", |_| { crate::updates::relaunch(); wins::quit() });
        let (notes, win) = (notes.clone(), win.clone());
        cx.tasks.spawn(async move {
            let mut last = String::new();
            loop {
                zgx::timer::sleep(Duration::from_millis(150)).await;
                if let Some(said) = wins::in_front(&win).then(crate::updates::take_said).flatten() { notes.borrow_mut().push(said) }
                let ((step, done, total), (error, at)) = (crate::updates::status(), crate::updates::last());
                let json = serde_json::json!({"version": crate::updates::VERSION, "ready": crate::updates::ready().unwrap_or_default(),
                    "checking": crate::updates::checking(), "failed": crate::updates::failed(), "step": step, "done": done,
                    "total": total, "error": error, "at": at,
                    "store": crate::win::package_aumid().is_some()}).to_string();
                if json != last {
                    update.set(Value::from_json(&json).unwrap_or_default());
                    last = json;
                }
            }
        });
    }
    // Send feedback (feedback.rs): "kind\nwords" opens the project's new issue with them (a bug's with this
    // device's details) in a tab, for the person to send.
    let m = model.clone();
    host.counted("feedback_open", move |v| {
        let Value::Str(s) = &v else { return };
        let (kind, words) = s.split_once('\n').unwrap_or(("other", s));
        let details = if kind == "bug" { crate::feedback::details() } else { String::new() };
        m.borrow_mut().open(&crate::feedback::issue_url(kind, words, &details), true);
    });
    // Settings' buttons (settings.rs's Acts, main.rs's handlers).
    host.counted("default_make", |_| { std::thread::spawn(crate::default_browser::make_default); });
    // Profiles (store.rs): the default and the others, as `profiles`; each opens in its own window, a new
    // one starts at its setup.
    let profiles_json = || serde_json::json!({"current": crate::store::profile_name().unwrap_or_else(|| "Default".into()),
        "list": std::iter::once("Default".to_string()).chain(crate::store::profiles()).collect::<Vec<_>>()}).to_string();
    let profiles = host.shared("profiles", Value::from_json(&profiles_json()).unwrap_or_default());
    let open_profile = |name: &str| if let Ok(exe) = std::env::current_exe() {
        let mut c = std::process::Command::new(exe);
        c.arg("--zgx");
        if name != "Default" {
            c.arg(format!("--profile={name}"));
        }
        let _ = c.spawn();
    };
    host.counted("profile_open", move |v| if let Value::Str(n) = &v {
        if n == "Default" || crate::store::valid_profile(n) { open_profile(n) }
    });
    host.counted("profile_new", move |_| if let Some(n) = crate::store::new_profile() {
        profiles.set(Value::from_json(&profiles_json()).unwrap_or_default());
        open_profile(&n);
    });
    host.counted("private_window", |_| {
        // With the person's extensions it's a process of its own: Chromium runs an extension in the profile that has it.
        // Without the pipe, so is the ad blocker's only way into a private window (web.rs `start_private`).
        if !store::all_private() && (setting("private_extensions") == "1" || !crate::pipe::ready()) {
            if let Ok(exe) = std::env::current_exe() { let _ = std::process::Command::new(exe).args(["--zgx", "--private"]).spawn(); }
        } else {
            open_window(Start { private: true, ..Default::default() }, None)
        }
    });
    // Setup (ui/onboarding.luau): the browsers here with their marks, the sky's frames as they're painted, the
    // import's rows.
    let onb_sources = crate::import::sources();
    let mut onb_marked: Vec<&'static str> = vec![];
    for s in &onb_sources {
        if let Some((w, h, px)) = first_run.then(|| crate::zgx_onboarding::mark(s.id)).flatten() {
            host.image(&format!("brw_{}", s.id), zgx::image::ImageData::new(w, h, px).ok().map(std::sync::Arc::new));
            onb_marked.push(s.id);
        }
    }
    let onb_page = crate::zgx_onboarding::start_page();
    // `--onboarding=importing`: rows as an import shows them, nothing read.
    let onb_jobs: Rc<RefCell<Vec<crate::zgx_onboarding::Job>>> = Rc::new(RefCell::new(if onb_page == "importing" { crate::zgx_onboarding::demo_jobs(&onb_sources) } else { vec![] }));
    let mut last_onb = crate::zgx_onboarding::json(first_run, &onb_page, &onb_sources, &onb_marked, &[]);
    let onb_shared = host.shared("onboarding", Value::from_json(&last_onb).unwrap_or_default());
    // Setup's light from above and the mark, its two faces.
    if first_run {
        for (name, (w, h, px)) in crate::zgx_onboarding::pictures() {
            host.image(name, zgx::image::ImageData::new(w, h, px).ok().map(std::sync::Arc::new));
        }
    }
    let (import_tx, import_rx) = std::sync::mpsc::channel::<crate::zgx_onboarding::Heard>();
    let sources: Vec<_> = crate::import::profiles().iter().map(|(id, name, _)| serde_json::json!({"id": id, "name": name})).collect();
    host.shared("import_sources", Value::from_json(&serde_json::Value::Array(sources).to_string()).unwrap_or_default());
    {
        // Read off the UI thread (a big history takes a while); taken in the loop (`take_found`).
        let tx = import_tx.clone();
        host.counted("import_from", move |v| {
            let Value::Str(id) = &v else { return };
            let picked: Vec<_> = crate::import::profiles().into_iter().filter(|(i, ..)| *i == **id).map(|(_, _, s)| s).collect();
            crate::zgx_onboarding::read(picked, false, tx.clone());
        });
        // Setup's import: the browsers ticked, "chrome,edge", a row each.
        let (tx, jobs) = (import_tx.clone(), onb_jobs.clone());
        host.counted("onb_import", move |v| {
            let Value::Str(ids) = &v else { return };
            let picked: Vec<_> = crate::import::sources().into_iter().filter(|s| ids.split(',').any(|i| i == s.id)).collect();
            *jobs.borrow_mut() = picked.iter().map(|s| crate::zgx_onboarding::Job { id: s.id, name: s.name, state: "queued", pages: 0, marks: 0, error: String::new() }).collect();
            crate::zgx_onboarding::read(picked, true, tx.clone());
        });
        // Open Perseus: setup is done for this profile, and the window grows to a browser's round its centre.
        host.counted("onb_finish", move |_| {
            me().onboarding.set(false);
            if !std::env::args().any(|a| a.starts_with("--onboarding")) { save_setting("onboarded", "1"); }
            let hwnd = HWND(me().hwnd.get() as _);
            if hwnd.0.is_null() { return }
            unsafe {
                let k = GetDpiForWindow(hwnd) as f32 / 96.0;
                let (w, h) = ((crate::zgx_onboarding::BROWSER.0 * k) as i32, (crate::zgx_onboarding::BROWSER.1 * k) as i32);
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                let mut work = RECT::default();
                let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut work as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
                let x = (cx - w / 2).clamp(work.left, (work.right - w).max(work.left));
                let y = (cy - h / 2).clamp(work.top, (work.bottom - h).max(work.top));
                let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        });
    }
    {
        // The History page (pages.rs `history`): the newest 400 visits matching what's searched, by day, each
        // site's stored icon as `host:site<host>`; shared as `history_page` whenever asked or changed.
        let page = host.shared("history_page", Value::from_json(r#"{"q":"","days":[]}"#).unwrap_or_default());
        let (h, ih) = (history.clone(), host.clone());
        let iconed: Rc<RefCell<std::collections::HashSet<String>>> = Rc::default();
        let query = Rc::new(move |q: &str| {
            let words: Vec<String> = q.to_lowercase().split_whitespace().map(str::to_string).collect();
            let mut found: Vec<store::Visit> = h.borrow().visits.iter()
                .filter(|v| { let hay = format!("{} {}", v.url.to_lowercase(), v.title.to_lowercase()); words.iter().all(|w| hay.contains(w.as_str())) })
                .cloned().collect();
            found.sort_by(|a, b| b.last.cmp(&a.last));
            found.truncate(400);
            let shift = crate::pages::utc_offset();
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            let today = (now + shift).div_euclid(86_400);
            let mut days: Vec<serde_json::Value> = vec![];
            let mut cur: Option<i64> = None;
            for v in &found {
                let day = (v.last as i64 + shift).div_euclid(86_400);
                if cur != Some(day) {
                    cur = Some(day);
                    days.push(serde_json::json!({"label": crate::pages::day_label(day, today), "rows": []}));
                }
                let site = web::host(&v.url);
                let mut has = iconed.borrow().contains(&site);
                if !has {
                    if let Some((size, rgba)) = store::load_icon(&site) {
                        ih.image(&format!("site{site}"), zgx::image::ImageData::new(size[0] as u32, size[1] as u32, rgba).ok().map(std::sync::Arc::new));
                        iconed.borrow_mut().insert(site.clone());
                        has = true;
                    }
                }
                let t = (v.last as i64 + shift).rem_euclid(86_400);
                if let Some(serde_json::Value::Array(rows)) = days.last_mut().and_then(|d| d.get_mut("rows")) {
                    rows.push(serde_json::json!({"url": v.url, "title": if v.title.is_empty() { &v.url } else { &v.title },
                        "host": site, "icon": has, "time": format!("{:02}:{:02}", t / 3600, t / 60 % 60)}));
                }
            }
            page.set(Value::from_json(&serde_json::json!({"q": q, "days": days}).to_string()).unwrap_or_default());
        });
        let asked: Rc<RefCell<String>> = Rc::default();
        {
            let (query, asked) = (query.clone(), asked.clone());
            host.counted("history_query", move |v| {
                let Value::Str(q) = &v else { return };
                *asked.borrow_mut() = q.to_string();
                query(q);
            });
        }
        let (h, query) = (history.clone(), query.clone());
        host.counted("history_forget", move |v| {
            let Value::Str(url) = &v else { return };
            h.borrow_mut().forget(url);
            h.borrow_mut().save();
            query(&asked.borrow());
        });
    }
    {
        let (history, notes, w, m) = (history.clone(), notes.clone(), web.clone(), model.clone());
        host.counted("data_clear", move |_| {
            let mut h = history.borrow_mut();
            h.clear();
            h.save();
            if let Some(w) = w.borrow().as_ref() { w.clear_cookies() }
            m.borrow_mut().forget_closed();
            notes.borrow_mut().push("History and cookies cleared".into());
        });
    }
    {
        // Off this thread: the load waits on Chromium (main.rs Act::ExtFolder).
        let jobs: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let done = jobs.clone();
        host.counted("ext_folder", move |_| {
            let Some(dir) = crate::ext::pick_folder(Some(me().hwnd.get())) else { return };
            let jobs = jobs.clone();
            std::thread::spawn(move || {
                let r = crate::ext::install_folder(&dir).and_then(|i| if crate::pipe::ready() { crate::pipe::load(&i.dir).map(|_| i.name) } else { EXT_RESTART.store(true, Ordering::Relaxed); Ok(i.name) });
                jobs.lock().unwrap().push(match r { Ok(name) => format!("Added {name}"), Err(e) => format!("Couldn't add it: {e}") });
                EXT_CHANGES.fetch_add(1, Ordering::Relaxed);
                web::wake_ui();
            });
        });
        let notes = notes.clone();
        cx.tasks.spawn(async move {
            loop {
                zgx::timer::sleep(Duration::from_millis(500)).await;
                notes.borrow_mut().extend(done.lock().unwrap().drain(..));
            }
        });
    }
    // The sidebar's Chats folder (main.rs `chats`): each conversation opened with an AI, oldest first, its
    // title kept current; ui/sidebar.luau lists it from `chats`.
    let chats = wins::chats();
    let chats_json = |c: &[store::Bookmark]| serde_json::json!(c.iter().map(|b| serde_json::json!({"url": b.url, "title": b.title})).collect::<Vec<_>>()).to_string();
    let chats_shared = host.shared("chats", Value::from_json(&chats_json(&chats.borrow())).unwrap_or_default());
    {
        // Remove from Chats: its open tab goes too.
        let (chats, m, sh) = (chats.clone(), model.clone(), chats_shared.clone());
        host.counted("chat_forget", move |v| {
            let Value::Str(url) = &v else { return };
            let url = url.to_string();
            let ids: Vec<u32> = m.borrow().tabs.iter().filter(|t| t.url == url).map(|t| t.id).collect();
            for id in ids { m.borrow_mut().close(id) }
            chats.borrow_mut().retain(|b| b.url != url);
            store::save_chats(&chats.borrow());
            let list = Value::from_json(&chats_json(&chats.borrow())).unwrap_or_default();
            wins::tell_others("chats", &list);
            sh.set(list);
        });
    }
    let download_started = host.shared("download_started", Value::from_json(r#"{"n":0}"#).unwrap_or_default());
    let page_menu = host.shared("page_menu", Value::from_json(r#"{"n":0}"#).unwrap_or_default());
    // The sidebar's player (shell.rs `media_player`): the tab it's for, kept while it plays, then for LINGER
    // seconds (for good once paused from the player), shared as `player`; Identify Song (song_id) as `song`.
    let player: Rc<std::cell::Cell<Option<(u32, Option<std::time::Instant>)>>> = Rc::default();
    let player_shared = host.shared("player", Value::from_json(r#"{"tab":0}"#).unwrap_or_default());
    // Split view for ui/split.luau: its tabs, and the left column's and top row's shares.
    let split_shared = host.shared("split", Value::from_json(r#"{"ids":[],"x":0.5,"y":0.5}"#).unwrap_or_default());
    let song: std::sync::Arc<std::sync::Mutex<Option<(u32, String, String, String, Option<std::time::Instant>)>>> = Default::default();
    let song_shared = host.shared("song", Value::from_json(r#"{"tab":0}"#).unwrap_or_default());
    {
        let (web, model, p) = (web.clone(), model.clone(), player.clone());
        host.counted("player_do", move |v| {
            let Value::Str(s) = &v else { return };
            let Some((what, id)) = s.split_once(':') else { return };
            let Ok(id) = id.parse::<u32>() else { return };
            let playing = model.borrow().tab(id).is_some_and(|t| t.audio);
            if let Some(w) = web.borrow().as_ref() { w.media(id, what, 0.0) }
            // Paused from here, it stays until another tab plays.
            if what == "toggle" && playing { p.set(Some((id, None))) }
        });
        let sc = song.clone();
        let song = song.clone();
        host.counted("song_identify", move |v| {
            let Some(id) = v.as_f64().map(|n| n as u32) else { return };
            {
                let mut s = song.lock().unwrap();
                if s.as_ref().is_some_and(|s| s.1 == "listening") { return }
                *s = Some((id, "listening".into(), String::new(), String::new(), None));
            }
            let song = song.clone();
            std::thread::spawn(move || {
                use crate::song_id::Outcome;
                let outcome = crate::song_id::identify();
                let mut s = song.lock().unwrap();
                // Cleared, or asked for another tab, while it listened.
                if !s.as_ref().is_some_and(|s| s.0 == id) { return }
                let said = |t: &str| Some((id, "said".to_string(), t.to_string(), String::new(), Some(std::time::Instant::now())));
                *s = match outcome {
                    Ok(Outcome::Found(f)) => Some((id, "found".into(), f.title, f.artist, None)),
                    Ok(Outcome::NoMatch) => said("No match. Try a part with singing"),
                    Ok(Outcome::Silence) => said("Nothing to hear. Is it muted?"),
                    Err(e) => { eprintln!("song recognition: {e}"); said("Couldn't reach Shazam. Try again") }
                };
                web::wake_ui();
            });
        });
        host.counted("song_clear", move |_| *sc.lock().unwrap() = None);
    }
    // An extension's own window (zgx_extwin.rs), its frame drawn by ui/extwin.luau from `ext_window`.
    let extwin: Rc<RefCell<crate::zgx_extwin::ExtWin>> = Rc::default();
    let ext_window = host.shared("ext_window", Value::from_json(r#"{"open":false}"#).unwrap_or_default());
    {
        let (x, wb) = (extwin.clone(), web.clone());
        host.counted("ext_window_close", move |_| if let Some(w) = wb.borrow_mut().as_mut() { x.borrow_mut().close(w, true) });
        // As a tab the page goes on talking to the extension: its window isn't said to be closed.
        let (x, web, model) = (extwin.clone(), web.clone(), model.clone());
        host.counted("ext_window_tab", move |_| {
            let url = x.borrow().win.as_ref().map(|w| w.1.clone());
            if let Some(w) = web.borrow_mut().as_mut() { x.borrow_mut().close(w, false) }
            if let Some(url) = url { model.borrow_mut().open(&url, true); }
        });
    }
    // Sign-in codes from email (zgx_codes.rs): the offer under a code field, shared as `code_offer`.
    let codes: Rc<RefCell<crate::zgx_codes::Codes>> = Rc::default();
    let code_offer = host.shared("code_offer", Value::from_json(r#"{"tab":0}"#).unwrap_or_default());
    {
        let (c, web, model) = (codes.clone(), web.clone(), model.clone());
        host.counted("code_fill", move |_| {
            let active = model.borrow().active;
            if let Some(w) = web.borrow().as_ref() { c.borrow_mut().fill(w, active, &setting("code_mail_action")) }
        });
        let codes = codes.clone();
        host.counted("code_dismiss", move |_| codes.borrow_mut().dismiss());
    }
    // Adding from the Chrome Web Store (main.rs Act::InstallExt and its answers): the job, and whether it is
    // to be pinned; ui/install.luau shows it from `install`.
    type Job = std::sync::Arc<std::sync::Mutex<crate::ext::Progress>>;
    let install: Rc<RefCell<Option<Job>>> = Rc::default();
    let install_shared = host.shared("install", Value::from_json(r#"{"stage":""}"#).unwrap_or_default());
    let start_install: Rc<dyn Fn(String, String)> = {
        let (install, notes) = (install.clone(), notes.clone());
        Rc::new(move |id: String, name: String| {
            if store::private() { return notes.borrow_mut().push("Extensions are added in a normal window".into()) }
            // Installing over a running extension swaps its files out from under Chromium (a crash).
            if let Some(e) = crate::ext::installed().into_iter().find(|e| e.id == id) {
                return notes.borrow_mut().push(format!("{} is already added", e.name));
            }
            // One at a time; one that ended (added or failed) and was never closed doesn't stand in the way.
            let busy = install.borrow().as_ref().map(|j| j.lock().unwrap().stage.clone());
            match busy {
                Some(crate::ext::Stage::Installed | crate::ext::Stage::Failed) => { install.borrow_mut().take(); }
                Some(_) => return notes.borrow_mut().push("Another extension is being added. Try again once it's done".into()),
                None => {}
            }
            let job: Job = std::sync::Arc::new(std::sync::Mutex::new(crate::ext::Progress::new(&id, &name)));
            *install.borrow_mut() = Some(job.clone());
            std::thread::spawn(move || {
                if let Err(e) = crate::ext::fetch_from_store(&id, &job) {
                    let mut p = job.lock().unwrap();
                    (p.stage, p.error) = (crate::ext::Stage::Failed, format!("{}{}.", e[..1].to_uppercase(), &e[1..]));
                }
                web::wake_ui();
            });
        })
    };
    // Your account (account.rs, ui/settings.luau's Account page): signing in with an emailed code, the account's
    // card, and sync. The state is the process's, shared as `account` with every window; answers come off the
    // network threads into ACCOUNT_INBOX and are taken in by whichever window's task looks first.
    {
        host.shared("account", Value::from_json(&account_json()).unwrap_or_default());
        host.counted("account_send", |v| {
            let Value::Str(e) = &v else { return };
            let email = e.trim().to_lowercase();
            if !email.contains('@') || email.len() < 5 {
                return account_set(|a| { a.stage = ""; a.error = "Type the email you use".into(); });
            }
            account_set(|a| { a.email = email.clone(); a.stage = "sending"; a.error.clear(); });
            account_job(move || AccountDone::Sent(crate::account::send_code(&email)));
        });
        host.counted("account_verify", |v| {
            let Value::Str(c) = &v else { return };
            let code: String = c.chars().filter(char::is_ascii_digit).collect();
            if code.len() < 6 { return account_set(|a| a.error = "Type the code from the email".into()) }
            let email = ACCOUNT.with(|a| a.borrow().email.clone());
            account_set(|a| { a.stage = "verifying"; a.error.clear(); });
            account_job(move || AccountDone::Signed(crate::account::verify(&email, &code)));
        });
        host.counted("account_back", |_| account_set(|a| { a.stage = ""; a.error.clear(); }));
        host.counted("account_rename", |v| {
            let Value::Str(n) = &v else { return };
            let name: String = n.trim().chars().take(40).collect();
            let Some(s) = ACCOUNT.with(|a| a.borrow().session.clone()) else { return };
            if name.is_empty() { return }
            account_job(move || match crate::account::fresh(&s) {
                Ok(s) => { let r = crate::account::rename(&s, &name).and_then(|()| crate::account::profile(&s)); AccountDone::Card(s, r) }
                Err(e) => AccountDone::Card(s, Err(e)),
            });
        });
        host.counted("account_sign_out", |_| {
            let Some(s) = ACCOUNT.with(|a| a.borrow_mut().session.take()) else { return };
            std::thread::spawn(move || crate::account::sign_out(&s));
            crate::account::forget();
            // What's on this computer stays; it just stops syncing.
            account_set(|a| *a = Account::default());
        });
        host.counted("sync_toggle", |v| {
            let on = matches!(v, Value::Bool(true));
            save_setting("sync", if on { "1" } else { "0" });
            account_set(|_| {});
            if on { sync_start() }
        });
        // On only by who can unlock Windows, as an export: signed in to another account, it would take them all away.
        host.counted("sync_passwords", |v| {
            if !matches!(v, Value::Bool(true)) { save_setting("sync_passwords", "0"); return account_set(|_| {}) }
            let hwnd = me().hwnd.get();
            std::thread::spawn(move || web::say(hwnd, web::Event::SyncPasswords(crate::passwords::verify(hwnd, "Perseus wants to sync your saved passwords"))));
        });
        host.counted("sync_now", |_| sync_start());
        // The recovery code: typed on a computer that doesn't have it, said to be saved, or given up on.
        host.counted("sync_code", |v| {
            let Value::Str(typed) = &v else { return };
            match crate::vault::read_code(typed) {
                Some(code) => sync_with(Some(code), false),
                None => account_set(|a| a.sync_error = "A recovery code has 26 letters and numbers. Check it and try again".into()),
            }
        });
        host.counted("sync_code_saved", |_| account_set(|a| {
            let (Some(s), Some(c)) = (&a.session, &mut a.code) else { return };
            if crate::vault::save(&s.user, &c.0, true) { c.1 = true }
        }));
        host.counted("sync_over", |_| sync_with(None, true));
        let start = start_install.clone();
        host.counted("sync_ext_add", move |v| {
            let Value::Str(id) = &v else { return };
            let name = ACCOUNT.with(|a| a.borrow().offers.iter().find(|o| o.0 == **id).map(|o| o.1.clone()));
            if let Some(name) = name { start(id.to_string(), name) }
        });
        host.counted("sync_ext_dismiss", |v| {
            let Value::Str(id) = &v else { return };
            let mut base = crate::account::load_base();
            base.entry("ext_dismissed".into()).or_default().insert(id.to_string());
            crate::account::save_base(&base);
            account_set(|a| a.offers.retain(|o| o.0 != **id));
            sync_start();
        });
        // The card's picture ("x,y,w,h" in the window, and "save"): copied, or saved to Downloads and shown.
        host.counted("account_card", |v| {
            let Value::Str(s) = &v else { return };
            let f: Vec<&str> = s.split(',').collect();
            let n: Vec<f32> = f.iter().take(4).filter_map(|x| x.trim().parse().ok()).collect();
            let [x, y, w, h] = n[..] else { return };
            let hwnd = HWND(me().hwnd.get() as _);
            let k = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
            let Ok((iw, ih, rgba)) = window_rgba(hwnd) else { return };
            let Some(img) = image::RgbaImage::from_raw(iw, ih, rgba) else { return };
            let (x0, y0) = (((x * k).round() as u32).min(iw), ((y * k).round() as u32).min(ih));
            let (cw, ch) = (((w * k).round() as u32).min(iw - x0), ((h * k).round() as u32).min(ih - y0));
            if cw == 0 || ch == 0 { return }
            let part = image::imageops::crop_imm(&img, x0, y0, cw, ch).to_image();
            if f.get(4) == Some(&"save") {
                let path = web::download_dir().join("Perseus card.png");
                if part.save(&path).is_ok() { let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn(); }
            } else {
                crate::win::copy_rgba(cw, ch, part.as_raw());
            }
        });
        if ACCOUNT.with(|a| a.borrow().session.is_some()) && !CARD_ASKED.swap(true, Ordering::Relaxed) { card_fetch() }
        cx.tasks.spawn(async move {
            loop {
                zgx::timer::sleep(Duration::from_millis(400)).await;
                let done: Vec<_> = std::mem::take(&mut *ACCOUNT_INBOX.lock().unwrap());
                done.into_iter().for_each(account_take);
                // Every 15 minutes while signed in, the first a few seconds after the start.
                let due = ACCOUNT.with(|a| { let a = a.borrow(); a.session.is_some() && !a.busy && now_secs().saturating_sub(a.last_try) >= 900 });
                if due && setting("sync") != "0" { sync_start() }
            }
        });
    }
    // Settings › Passwords (settings.rs's): the vault's logins as the scripts see them (never a password), the
    // never-offer sites and the password check, shared as `passwords`; a copy, after Windows Hello, comes back
    // once as `pw_copied`.
    let vault = wins::vault();
    let check: std::sync::Arc<std::sync::Mutex<crate::passwords::Check>> = Default::default();
    let copied: std::sync::Arc<std::sync::Mutex<Option<String>>> = Default::default();
    let pw_shared = host.shared("passwords", Value::from_json(r#"{"logins":[],"never":[],"check":{}}"#).unwrap_or_default());
    let pw_copied = host.shared("pw_copied", Value::from_json(r#"{"n":0}"#).unwrap_or_default());
    // A sign-in on a page (web::LOGIN_SCRIPT, main.rs's `login_offer`): Save password? (Update?) over the tab that
    // signed in, shared as `login_offer`; its answer comes as `login_answer` ("save\nuser", "later", "never").
    // The site in front's saved accounts, for its key and filling, are `site_logins`.
    let offer: Rc<RefCell<Option<(u32, String, String, String, bool)>>> = Rc::default();
    let login_offer = host.shared("login_offer", Value::from_json(r#"{"n":0,"tab":0}"#).unwrap_or_default());
    let site_logins = host.shared("site_logins", Value::from_json(r#"{"site":"","logins":[]}"#).unwrap_or_default());
    {
        let (vault, offer, login_offer, notes) = (vault.clone(), offer.clone(), login_offer.clone(), notes.clone());
        host.counted("login_answer", move |v| {
            let Value::Str(s) = &v else { return };
            let Some((_, origin, _, pass, update)) = offer.borrow_mut().take() else { return };
            login_offer.set(Value::from_json(r#"{"n":0,"tab":0}"#).unwrap_or_default());
            let (answer, user) = s.split_once('\n').unwrap_or((s, ""));
            let mut vt = vault.borrow_mut();
            match answer {
                "save" => { vt.keep(&origin, user.trim(), &pass); notes.borrow_mut().push(if update { "Password updated" } else { "Password saved" }.into()); }
                "never" => { vt.never.push(origin); vt.save(); }
                _ => {}
            }
        });
    }
    {
        // A saved account filled into the page in front, only on its own site: the page's, or a frame's in it.
        let (vault, model, web) = (vault.clone(), model.clone(), web.clone());
        host.counted("login_fill", move |v| {
            let i = v.as_f64().unwrap_or(-1.0) as usize;
            let m = model.borrow();
            let vt = vault.borrow();
            let web = web.borrow();
            let (Some(l), Some(w)) = (vt.logins.get(i), web.as_ref()) else { return };
            if setting("confirm_fill") != "1" { return w.fill_login(m.active, l) }
            let (id, l, hwnd) = (m.active, l.clone(), me().hwnd.get());
            std::thread::spawn(move || if crate::passwords::verify(hwnd, "Perseus wants to fill a saved password") { web::say(hwnd, web::Event::Fill(id, l)) });
        });
    }
    // Addresses and cards (autofill.rs): what's kept, for Settings; the form in front that takes one, for its offer.
    host.shared("autofill", Value::from_json(&crate::autofill::Kept::load().unwrap_or_default().shown().to_string()).unwrap_or_default());
    let site_form = host.shared("site_form", Value::from_json(r#"{"n":0,"kind":"","site":""}"#).unwrap_or_default());
    let mut last_form = String::new();
    {
        // Every window's list follows; a private one has none.
        let tell_kept = || { let v = Value::from_json(&crate::autofill::Kept::load().unwrap_or_default().shown().to_string()).unwrap_or_default(); for w in wins::all().iter().filter(|w| !w.private) { w.tell("autofill", v.clone()) } };
        let notes = notes.clone();
        host.counted("autofill_save", move |v| {
            let Value::Str(s) = &v else { return };
            match crate::autofill::Kept::put(&serde_json::from_str(s).unwrap_or_default()) { Ok(()) => tell_kept(), Err(e) => notes.borrow_mut().push(e.into()) }
        });
        host.counted("autofill_delete", move |v| if let Value::Str(s) = &v {
            let Some((kind, Ok(i))) = s.split_once(' ').map(|(k, i)| (k, i.parse())) else { return };
            crate::autofill::Kept::delete(kind, i);
            tell_kept();
        });
        // The one picked for the form in front, by its place in the list.
        let (model, web) = (model.clone(), web.clone());
        host.counted("autofill_fill", move |v| {
            let (id, web) = (model.borrow().active, web.borrow());
            let (Some(i), Some(w), Some(kept)) = (v.as_f64(), web.as_ref(), crate::autofill::Kept::load()) else { return };
            let Some(form) = w.form(id) else { return };
            let card = form.kind == "card";
            let Some(entry) = (if card { &kept.cards } else { &kept.addresses }).get(i as usize).cloned() else { return };
            if !card { return w.fill_form(id, &form, &entry) }
            let hwnd = me().hwnd.get();
            std::thread::spawn(move || if crate::passwords::verify(hwnd, "Perseus wants to fill a saved card") { web::say(hwnd, web::Event::FillForm(id, form, entry)) });
        });
    }
    {
        // A strong password made for the sign-up form in front, which then says it back as a sign-in to save.
        let (model, web, notes) = (model.clone(), web.clone(), notes.clone());
        host.counted("login_generate", move |_| {
            let id = model.borrow().active;
            match (crate::passwords::generate(), web.borrow().as_ref()) {
                (Some(made), Some(w)) => w.fill_new_password(id, &made),
                _ => notes.borrow_mut().push("Couldn't make a password".into()),
            }
        });
    }
    {
        let (vault, notes) = (vault.clone(), notes.clone());
        host.counted("pw_import", move |_| {
            let Some(file) = crate::ext::pick_file(Some(me().hwnd.get()), "CSV", "*.csv", None) else { return };
            let read = std::fs::read(&file).map_err(|_| "Couldn't open this file".to_string());
            let done = read.and_then(|b| vault.borrow_mut().import(&String::from_utf8_lossy(&b)));
            notes.borrow_mut().push(match done {
                Ok(d) if d.kept > 0 => crate::l10n::f("{} passwords added · {} kept as they were", &[&d.added, &d.kept]),
                Ok(d) => crate::l10n::f("{} passwords added", &[&d.added]),
                Err(e) => e,
            });
        });
    }
    {
        // Every password, unsealed, in a file: only after Windows Hello.
        let vault = vault.clone();
        host.counted("pw_export", move |_| {
            let (logins, hwnd) = (vault.borrow().logins.clone(), me().hwnd.get());
            std::thread::spawn(move || {
                if !crate::passwords::verify(hwnd, "Perseus wants to export your saved passwords") { return }
                // The dialog wants an apartment of its own, which this thread isn't since Windows Hello.
                let file = std::thread::spawn(move || crate::ext::pick_file(Some(hwnd), "CSV", "*.csv", Some("Perseus Passwords.csv"))).join().ok().flatten();
                let Some(file) = file else { return };
                let done = std::fs::write(file, crate::passwords::export(&logins)).is_ok();
                web::say(hwnd, web::Event::Said(if done { "Passwords exported" } else { "Couldn't save the file" }.into()));
            });
        });
    }
    {
        let vault = vault.clone();
        host.counted("pw_delete", move |v| {
            let i = v.as_f64().unwrap_or(-1.0) as usize;
            let mut vt = vault.borrow_mut();
            if i < vt.logins.len() { vt.logins.remove(i); vt.save(); }
        });
    }
    {
        let vault = vault.clone();
        host.counted("pw_never_remove", move |v| {
            let i = v.as_f64().unwrap_or(-1.0) as usize;
            let mut vt = vault.borrow_mut();
            if i < vt.never.len() { vt.never.remove(i); vt.save(); }
        });
    }
    {
        let (vault, copied) = (vault.clone(), copied.clone());
        host.counted("pw_copy", move |v| {
            let i = v.as_f64().unwrap_or(-1.0) as usize;
            let Some(pass) = vault.borrow().logins.get(i).map(|l| l.pass.clone()) else { return };
            let (copied, hwnd) = (copied.clone(), me().hwnd.get());
            // Windows Hello's dialog waits for the person: off the UI thread.
            std::thread::spawn(move || {
                if crate::passwords::verify(hwnd, "Perseus wants to copy a saved password") {
                    *copied.lock().unwrap() = Some(pass);
                }
                web::wake_ui();
            });
        });
    }
    {
        // Each saved password asked of Have I Been Pwned by its hash's first five characters (passwords.rs).
        let (vault, check) = (vault.clone(), check.clone());
        host.counted("pw_check", move |_| {
            if check.lock().unwrap().running { return }
            let passes: Vec<String> = vault.borrow().logins.iter().map(|l| l.pass.clone()).collect();
            check.lock().unwrap().running = true;
            let check = check.clone();
            std::thread::spawn(move || {
                let (mut breached, mut failed) = (vec![], false);
                for p in &passes {
                    match crate::passwords::pwned(p) {
                        Some(true) => breached.push(crate::passwords::sha1(p)),
                        Some(false) => {}
                        None => failed = true,
                    }
                }
                let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                *check.lock().unwrap() = crate::passwords::Check { at, running: false, failed, breached };
                web::wake_ui();
            });
        });
    }
    {
        // Settings › Passwords › Password manager: picking one whose extension isn't added adds it from the
        // Web Store (main.rs's `Act::Set("password_manager")`).
        let start = start_install.clone();
        host.counted("manager_pick", move |v| {
            let Value::Str(id) = &v else { return };
            let id: &str = id;
            save_setting("password_manager", id);
            let exts = crate::ext::installed();
            if crate::passwords::detected(&exts).contains(&id) { return }
            if let Some(store_id) = crate::passwords::store_id(id) {
                let name = crate::passwords::MANAGERS.iter().find(|m| m.0 == id).map(|m| m.1).unwrap_or("the extension");
                start(store_id.to_string(), name.to_string());
            }
        });
    }
    {
        // The toolbar's +, on a Store page: its extension.
        let (start, m) = (start_install.clone(), model.clone());
        host.counted("ext_install", move |_| {
            let found = m.borrow().tab(m.borrow().active).and_then(|t| crate::ext::store_id(&t.url).map(|id| (id, t.title.trim_end_matches(" - Chrome Web Store").trim().to_string())));
            if let Some((id, name)) = found { start(id, if name.is_empty() { "the extension".into() } else { name }) }
        });
    }
    {
        let install = install.clone();
        host.counted("install_answer", move |v| {
            let Some(job) = install.borrow().clone() else { return };
            // Answered once: a second press (or a close while it goes in) must not put it in twice or throw
            // away the folder being moved, so the job leaves Asking at once (shown as "Adding").
            let id = {
                let mut p = job.lock().unwrap();
                if p.stage != crate::ext::Stage::Asking { return }
                if matches!(v, Value::Bool(true)) { p.stage = crate::ext::Stage::Downloading }
                p.id.clone()
            };
            if !matches!(v, Value::Bool(true)) {
                crate::ext::discard_store_install(&id);
                *install.borrow_mut() = None;
                return;
            }
            // In place, then into the running browser over the DevTools pipe; without it, at the next start.
            std::thread::spawn(move || {
                let done = crate::ext::finish_store_install(&id).and_then(|info| if crate::pipe::ready() { crate::pipe::load(&info.dir).map(|_| ()) } else { EXT_RESTART.store(true, Ordering::Relaxed); Ok(()) });
                let mut p = job.lock().unwrap();
                match done {
                    Ok(_) => p.stage = crate::ext::Stage::Installed,
                    Err(e) => (p.stage, p.error) = (crate::ext::Stage::Failed, e),
                }
                web::wake_ui();
            });
        });
    }
    {
        // Done (pinned if asked), Close, or a question left: it ends.
        let install = install.clone();
        host.counted("install_close", move |v| {
            let Some(job) = install.borrow_mut().take() else { return };
            let p = job.lock().unwrap().clone();
            match p.stage {
                crate::ext::Stage::Asking => crate::ext::discard_store_install(&p.id),
                crate::ext::Stage::Installed if matches!(v, Value::Bool(true)) => crate::ext::set_pinned(&p.id, true),
                crate::ext::Stage::Downloading => { *install.borrow_mut() = Some(job.clone()) }
                _ => {}
            }
            EXT_CHANGES.fetch_add(1, Ordering::Relaxed);
        });
    }
    // The region screenshot (overlay.rs `draw_grab`): the page's picture is taken, then stands frozen in the card
    // (ui/grab.luau, from `host:grab` and `grab`) while an area is dragged out; `grab_take` copies that area
    // and saves it to Downloads.
    type Grab = (std::time::Instant, String, Option<image::RgbaImage>);
    let grab: Rc<RefCell<Option<Grab>>> = Rc::default();
    let grab_shared = host.shared("grab", Value::from_json(r#"{"n":0}"#).unwrap_or_default());
    {
        let (web, model, grab, notes) = (web.clone(), model.clone(), grab.clone(), notes.clone());
        host.counted("grab_start", move |_| {
            let m = model.borrow();
            let Some(t) = m.tabs.iter().find(|t| t.id == m.active) else { return };
            let web = web.borrow();
            let Some(w) = web.as_ref().filter(|w| t.url.starts_with("http") && w.has(t.id)) else {
                return notes.borrow_mut().push("Screenshots are of a web page".into());
            };
            let path = store::profile().join("grab.png");
            let _ = std::fs::remove_file(&path);
            w.capture(t.id, path);
            *grab.borrow_mut() = Some((std::time::Instant::now(), web::host(&t.url), None));
        });
    }
    {
        let (grab, notes) = (grab.clone(), notes.clone());
        // "x,y,w,h" as fractions of the picture, or nothing to put it away.
        host.counted("grab_take", move |v| {
            me().grab_shown.set(false);
            let Some((_, site, Some(img))) = grab.borrow_mut().take() else { return };
            let Value::Str(s) = &v else { return };
            let f: Vec<f32> = s.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            let [x, y, fw, fh] = f[..] else { return };
            let (iw, ih) = (img.width() as f32, img.height() as f32);
            let (x0, y0) = ((x * iw).round().clamp(0.0, iw) as u32, (y * ih).round().clamp(0.0, ih) as u32);
            let (w, h) = (((fw * iw).round() as u32).min(img.width() - x0), ((fh * ih).round() as u32).min(img.height() - y0));
            if w == 0 || h == 0 { return }
            let part = image::imageops::crop_imm(&img, x0, y0, w, h).to_image();
            let copied = crate::win::copy_rgba(w, h, part.as_raw());
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let site = site.trim_start_matches("www.").replace(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-', "");
            let path = web::download_dir().join(format!("Screenshot {site} {secs}.png"));
            std::thread::spawn(move || { let _ = part.save(&path); });
            notes.borrow_mut().push(if copied { "Screenshot copied · saved to Downloads" } else { "Screenshot saved to Downloads" }.into());
        });
    }
    let page_key = host.shared("page_key", Value::from_json(r#"{"n":0,"keys":""}"#).unwrap_or_default());
    // WebView2's pages (ui/edge.luau): what web.rs told them to do this turn, numbered so each list is new.
    let edge_cmd = host.shared("edge_cmd", Value::from_json(r#"{"n":0,"list":[]}"#).unwrap_or_default());
    let _ = host.reload();
    cx.tasks.spawn(host.watch(Duration::from_millis(250)));
    // The scripts' commands are the window's keys (ui/app.luau `KEYS`), as ask-browser's.
    std::mem::forget(zgx_run::serve_commands(&host, cx));
    cx.render(host.view());

    let (window_for_shot, cx_tasks, window_full) = (cx.window.clone(), cx.tasks.clone(), cx.window.clone());
    cx.tasks.spawn(async move {
        let parent = loop {
            if let Some(h) = wins::find(&first_title(id)) {
                break h;
            }
            zgx::timer::sleep(Duration::from_millis(16)).await;
        };
        let setting_up = wins::enter(&win);
        wins::found(&win, parent);
        unsafe { let _ = SetWindowTextW(parent, if private { windows::core::w!("Perseus — Private") } else { windows::core::w!("Perseus") }); }
        // A dropped tab's, a second start's: it comes over the others.
        if id > 0 { crate::win::bring_forward(parent.0 as isize) }
        // Links other apps hand over while this is open (links.rs), and those it was started with.
        if id == 0 {
            crate::links::listen();
            crate::links::hand(crate::default_browser::links(std::env::args().skip(1)));
        }
        // A private window is left out of screenshots and screen sharing unless Settings allows it (as egui's).
        if store::private() {
            crate::win::exclude_from_capture(Some(parent.0 as isize), setting("allow_screenshots") != "1");
        }
        if let Some(path) = shot.clone() {
            let window = window_for_shot.clone();
            cx_tasks.spawn(async move {
                // The page loaded (or 15 s gone), then a moment for it to paint.
                for _ in 0..150 {
                    zgx::timer::sleep(Duration::from_millis(100)).await;
                    if !LOADING.load(Ordering::Relaxed) {
                        break;
                    }
                }
                zgx::timer::sleep(Duration::from_millis(800)).await;
                if let Err(e) = save_shot(parent, &path) {
                    eprintln!("--screenshot: {e}");
                }
                window.close();
            });
        }
        *web.borrow_mut() = Some(Web::with_wake(Box::new(wins::wake), Some(parent.0 as isize), private));
        // Tabs muted when the browser last closed stay muted: their pages start that way as they load.
        if let Some(w) = web.borrow_mut().as_mut() {
            for t in model.borrow().tabs.iter().filter(|t| t.muted) {
                w.set_muted(t.id, true);
            }
            if let Some((id, page)) = page_in { w.take_in(id, page) }
        }
        let (mut last, mut last_model, mut n, mut keys_n, mut toast_n, mut edge_n) = (String::new(), String::new(), 0.0, 0.0, 0.0, 0.0);
        // The new tab in front (its id, when it came, when its mark was last drawn) and the light's clock.
        let mut newtab: Option<(u32, std::time::Instant, std::time::Instant)> = None;
        let clock = std::time::Instant::now();
        let mut ready_tab = 0;
        // New tabs that have had their entrance: coming back to one, it is already there (page.rs keeps it per tab).
        let mut entered: std::collections::HashSet<u32> = Default::default();
        // Tabs whose saved site icon (store.rs, as the egui shell keeps them) was looked for: a tab shows its
        // icon before its page loads, asleep or not.
        let mut stored_icon: std::collections::HashMap<u32, String> = Default::default();
        let (mut last_suggested, mut history_saved) = (String::new(), std::time::Instant::now());
        let (mut last_install, mut last_pw, mut last_dl, mut last_sl, mut last_code, mut last_ew) = (String::new(), String::new(), String::new(), String::new(), String::new(), String::new());
        let (mut last_player, mut last_song, mut last_split) = (String::new(), String::new(), String::new());
        let mut grab_n = 0.0;
        // Each page's pictures (main.rs's snapshots): when its load ended, when it was last taken, whether it
        // was loading last turn and the snapshot file's time as last shown; and when the files were last looked at.
        let mut snaps: std::collections::HashMap<u32, (Option<std::time::Instant>, Option<std::time::Instant>, bool, Option<std::time::SystemTime>)> = Default::default();
        let mut snaps_seen = std::time::Instant::now();
        // Settings › Tabs and Performance: when each tab was last in front, the tab that was, and the last
        // look for tabs to put to sleep or archive.
        let mut used: std::collections::HashMap<u32, std::time::Instant> = Default::default();
        let (mut was_active, mut idle_seen) = (0u32, std::time::Instant::now());
        // A page coming back (a sleeping tab opened, last run's at the start): the tabs that had a page last
        // turn, the one waking and since when, its picture in characters coming from a thread.
        let wake = host.shared("wake", Value::from_json(r#"{"tab":0}"#).unwrap_or_default());
        // The mouse resting on the window's edge strip while the sidebar hides (ui/sidebar.luau peeks it): seen
        // from where the pointer is, so the page needn't be cut there (a cut showed as a grey bar on dark pages).
        let edge_hover = host.shared("edge_hover", Value::Bool(false));
        let mut edge_was = false;
        let top_hover = host.shared("top_hover", Value::Bool(false));
        let mut top_was = false;
        let mut had: std::collections::HashSet<u32> = Default::default();
        let mut waking: Option<(u32, std::time::Instant, bool)> = None;
        let mut wake_last = serde_json::Value::Null;
        // The loaded page's picture being taken, to fade the dots into: since when, the file and its time before.
        let mut wake_shot: Option<(std::time::Instant, std::path::PathBuf, Option<std::time::SystemTime>)> = None;
        // When uBO Lite was told (its page stays a moment for it to finish), and whether the page in front reloads after.
        let (mut ubol_done, mut ubol_reload) = (None::<std::time::Instant>, false);
        let (wake_tx, wake_rx) = std::sync::mpsc::channel::<(u32, Option<image::RgbaImage>)>();
        let mut wake_n = 0u32;
        // The page in front holds the screen (a video's fullscreen button), as in the egui shell.
        let mut page_full = false;
        // What costs to build (the passwords page's view, the downloads with their files looked for) is built
        // four times a second, not every turn.
        let mut slow_at = std::time::Instant::now();
        let mut ext_seen = 0;
        drop(setting_up);
        loop {
            zgx::timer::sleep(Duration::from_millis(16)).await;
            // Minimised, nothing shows: a turn four times a second keeps links, downloads and sleep going.
            if unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(parent) }.as_bool() {
                zgx::timer::sleep(Duration::from_millis(234)).await;
            }
            let _in = wins::enter(&win);
            if unsafe { GetForegroundWindow() } == parent { wins::came_forward(&win) }
            wins::note_keyboard(parent);
            let in_front = wins::in_front(&win);
            let mut guard = web.borrow_mut();
            let Some(w) = guard.as_mut() else { continue };
            let mut m = model.borrow_mut();
            // What the scripts are told runs their effects at once, and those call actions that borrow the model
            // and the pages: told once both are let go, at the end of the turn.
            let mut later: Vec<Box<dyn FnOnce()>> = vec![];
            let told = w.edge_commands();
            if !told.is_empty() {
                edge_n += 1.0;
                let list: Vec<_> = told.into_iter().map(|(id, cmd, arg)| serde_json::json!({"id": id, "cmd": cmd, "arg": arg})).collect();
                let (edge_cmd, v) = (edge_cmd.clone(), Value::from_json(&serde_json::json!({"n": edge_n, "list": list}).to_string()).unwrap_or_default());
                later.push(Box::new(move || { edge_cmd.set(v); }));
            }
            for event in w.events(in_front) {
                match event {
                    // A DRM site from a CEF page, or the way back (drm.rs): the tab reopens it in the other engine.
                    web::Event::MouseNav(state, back) => {
                        if let Some(id) = w.id_of(&state) { if back { w.back(id) } else { w.forward(id) } }
                    }
                    // Only the tab in front: another's dialog would come from nowhere.
                    web::Event::Print(state) => if let Some(id) = w.id_of(&state).filter(|id| *id == m.active) { w.print(id) },
                    web::Event::Fill(id, login) => w.fill_login(id, &login),
                    web::Event::FillForm(id, form, entry) => w.fill_form(id, &form, &entry),
                    web::Event::Said(text) => notes.borrow_mut().push(text),
                    web::Event::SyncPasswords(yes) => {
                        if yes { save_setting("sync_passwords", "1") }
                        account_set(|_| {});
                        if yes { sync_start() }
                    }
                    web::Event::Note(state, what) => if w.id_of(&state) == Some(m.active) {
                        keys_n += 1.0;
                        let (page_note, v) = (page_note.clone(), Value::from_json(&serde_json::json!({"n": keys_n, "what": what}).to_string()).unwrap_or_default());
                        later.push(Box::new(move || { page_note.set(v); }));
                    }
                    web::Event::SwitchEngine(state, url) => {
                        if let Some(id) = w.id_of(&state) {
                            if let Some(t) = m.tab_mut(id) { t.url = url.clone(); }
                            w.open(id, &url);
                        }
                    }
                    // A click in the other half of a split makes it the tab in front.
                    web::Event::Focused(state) => {
                        if let (Some(id), Some(split)) = (w.id_of(&state), me().split.get()) {
                            if split.has(id) && m.active != id { m.select(id) }
                        }
                    }
                    web::Event::OpenTab(u) => { if setting("links_beside") == "1" { m.open_beside(&u, true) } else { m.open(&u, true) }; }
                    // A middle click (or Ctrl+click) on a link: a tab behind this one, said so, as nothing shows.
                    web::Event::OpenTabBehind(u) => {
                        // Its page starts loading now, as a browser's does, not when the tab first comes to the front.
                        let id = if setting("links_beside") == "1" { m.open_beside(&u, false) } else { m.open(&u, false) };
                        w.open(id, &u);
                        // In English: the interface translates it, and knows it by these words (ui/app.luau).
                        notes.borrow_mut().push("Link opened in a new tab".into());
                    }
                    web::Event::Popup(state) => {
                        let id = m.open("", true);
                        w.adopt(id, state);
                    }
                    web::Event::Permission { ticket, origin, what, devices } => {
                        let mut q = asks.borrow_mut();
                        q.push_back((ticket, origin, what, devices));
                        if q.len() == 1 {
                            let (permission, v) = (permission.clone(), ask_value(q.front()));
                            later.push(Box::new(move || { permission.set(v); }));
                        }
                    }
                    web::Event::History { state, back } => if let Some(id) = w.id_of(&state) { if back { w.back(id) } else { w.forward(id) } },
                    // A shell key pressed in a page: ui/app.luau runs it as its own (`page_key`).
                    web::Event::Key { vk, ctrl, shift } => {
                        if let Some(keys) = web::key_name(vk, ctrl, shift) {
                            keys_n += 1.0;
                            let (page_key, v) = (page_key.clone(), Value::from_json(&serde_json::json!({"n": keys_n, "keys": keys}).to_string()).unwrap_or_default());
                            later.push(Box::new(move || { page_key.set(v); }));
                        }
                    }
                    // A right-click in the page in front: ui/pagemenu.luau opens its menu there.
                    web::Event::ContextMenu(state, pm) if w.id_of(&state) == Some(m.active) => {
                        keys_n += 1.0;
                        let v = serde_json::json!({"n": keys_n, "link": pm.link, "src": pm.src, "selection": pm.selection, "title": pm.title,
                            "clean": web::clean_link(&pm.link), "x": pm.x, "y": pm.y, "video": pm.video});
                        let (page_menu, v) = (page_menu.clone(), Value::from_json(&v.to_string()).unwrap_or_default());
                        later.push(Box::new(move || { page_menu.set(v); }));
                    }
                    web::Event::StoreInstall(id) => {
                        let name = m.tabs.iter().find(|t| crate::ext::store_id(&t.url).as_deref() == Some(id.as_str()))
                            .map(|t| t.title.trim_end_matches(" - Chrome Web Store").trim().to_string()).filter(|n| !n.is_empty())
                            .unwrap_or_else(|| "the extension".into());
                        let start = start_install.clone();
                        later.push(Box::new(move || start(id, name)));
                    }
                    // The Web Store's Remove from Chrome, as Settings' Remove.
                    web::Event::StoreUninstall(id) => ext_change("remove", &id),
                    web::Event::DownloadStarted(name) => {
                        // ui/flight.luau flies it to the downloads button, or says so where none shows.
                        toast_n += 1.0;
                        // It starts just after the click on its link, so it lifts off where the pointer is, in points.
                        let main = me().hwnd.get();
                        let scale = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(HWND(main as _)) }.max(96) as f32 / 96.0;
                        let mut json = serde_json::json!({"n": toast_n, "name": name});
                        if let Some((x, y)) = crate::win::cursor(Some(main)) {
                            (json["x"], json["y"]) = ((x / scale).into(), (y / scale).into());
                        }
                        let (sh, v) = (download_started.clone(), Value::from_json(&json.to_string()).unwrap_or_default());
                        later.push(Box::new(move || { sh.set(v); }));
                    }
                    web::Event::Login(state, url, user, pass) => {
                        let Some(id) = w.id_of(&state) else { continue };
                        let builtin = matches!(setting("password_manager").as_str(), "" | "builtin");
                        let origin = crate::passwords::origin(&url).filter(|_| !store::private() && setting("save_passwords") != "0" && builtin);
                        let Some(origin) = origin else { continue };
                        let Some(update) = vault.borrow().offer(&origin, &user, &pass) else { continue };
                        toast_n += 1.0;
                        let v = serde_json::json!({"n": toast_n, "tab": id, "site": crate::passwords::site(&origin), "user": user, "pass": pass, "update": update});
                        *offer.borrow_mut() = Some((id, origin, user, pass, update));
                        let (sh, v) = (login_offer.clone(), Value::from_json(&v.to_string()).unwrap_or_default());
                        later.push(Box::new(move || { sh.set(v); }));
                    }
                    web::Event::CodeField(state, field) => {
                        if let Some(id) = w.id_of(&state).filter(|_| !store::private() && setting("email_codes") != "0") {
                            codes.borrow_mut().start(id, m.active, field, &setting("mail_signed_in"));
                        }
                    }
                    web::Event::ExtBridge(state, json) if w.id_of(&state) == Some(crate::EXT_HOST) => {
                        extwin.borrow_mut().heard(w, &json);
                    }
                    web::Event::Mail(state, json) => {
                        if let Some(id) = w.id_of(&state) {
                            if let Some(kept) = codes.borrow_mut().answered(id, &json, &setting("mail_signed_in")) { save_setting("mail_signed_in", &kept) }
                        }
                    }
                    // Perseus started again while it's open: a window for it, or the links it came with.
                    web::Event::Relaunched(links) => if links.is_empty() {
                        later.push(Box::new(|| open_window(Start::default(), None)))
                    } else { crate::links::hand(links) },
                    // shortcut: the page's own menu and the store wait for their screens (phase 5).
                    _ => {}
                }
            }
            if let Some(json) = in_front.then(crate::permits::take).flatten() {
                let (sh, v) = (site_permissions.clone(), Value::from_json(&json).unwrap_or_default());
                later.push(Box::new(move || { sh.set(v); }));
            }
            // uBO Lite told which sites to leave alone, from a page of its own opened for it, then shut.
            if let Some(at) = ubol_done {
                if at.elapsed() > Duration::from_millis(1500) {
                    ubol_done = None;
                    w.close(crate::EXT_UBOL);
                    if ubol_reload { w.reload(m.active) }
                    ubol_reload = true;
                }
            } else if !ubol_jobs.borrow().is_empty() {
                match crate::ext::installed().into_iter().find(|e| crate::ext::is_bundled(e) && e.enabled) {
                    None => ubol_jobs.borrow_mut().clear(),
                    Some(e) if !w.has(crate::EXT_UBOL) => w.open(crate::EXT_UBOL, &e.page("dashboard.html")),
                    Some(_) => if w.read(crate::EXT_UBOL, |s| !s.loading && s.url.starts_with("chrome-extension:")) == Some(true) {
                        let jobs = serde_json::json!(std::mem::take(&mut *ubol_jobs.borrow_mut()));
                        w.run_js(crate::EXT_UBOL, &format!("(async()=>{{const say=(m)=>chrome.runtime.sendMessage(m),on=await say({{what:'getDefaultFilteringMode'}});for(const [hostname,blocks] of {jobs})await say({{what:'setFilteringMode',hostname,level:blocks?on:0}})}})()"));
                        ubol_done = Some(std::time::Instant::now());
                    },
                }
            }
            // The tab in front has its page (a tab from last run sleeps until then); a new tab has none. A split
            // lets go of a tab that closed or left the web; while one of its tabs is in front, all show.
            let tab = m.active;
            let web_tab = |id: u32| m.tab(id).is_some_and(|t| t.url.starts_with("http") || t.url.starts_with("file:"));
            me().split.set(me().split.get().and_then(|s| s.only(web_tab)));
            let split = me().split.get().filter(|s| s.has(tab));
            let sj = me().split.get().map(|s| serde_json::json!({"ids": s.ids().collect::<Vec<_>>(), "x": s.x, "y": s.y})).unwrap_or_else(|| serde_json::json!({"ids": [], "x": 0.5, "y": 0.5})).to_string();
            if sj != last_split {
                let (sh, v) = (split_shared.clone(), Value::from_json(&sj).unwrap_or_default());
                later.push(Box::new(move || { sh.set(v); }));
                last_split = sj;
            }
            for id in split.map_or(vec![tab], |s| s.ids().collect()) {
                if let Some(url) = m.tab(id).map(|t| t.url.clone()).filter(|u| !u.is_empty() && !u.starts_with("perseus:")) {
                    if !w.has(id) {
                        w.open(id, &url);
                    }
                }
            }
            let now = std::time::Instant::now();
            let look = now.duration_since(snaps_seen) >= Duration::from_secs(1);
            if look {
                snaps_seen = now;
            }
            let active = m.active;
            for t in m.tabs.iter_mut() {
                // Its snapshot: 1.2 s after a load ends and every 60 s while it shows (main.rs), and a new
                // picture on disk goes to the scripts as `host:snap<id>` (ui/sidebar.luau's preview).
                let sn = snaps.entry(t.id).or_default();
                if sn.2 && !t.loading {
                    sn.0 = Some(now);
                }
                sn.2 = t.loading;
                if t.id == active && !t.loading && !store::private() && t.url.starts_with("http") && w.read(t.id, |s| s.broke) == Some(0) {
                    let after_load = sn.0.is_some_and(|d| now.duration_since(d) > Duration::from_millis(1200) && sn.1.is_none_or(|s| s < d));
                    if after_load || sn.1.is_some_and(|s| now.duration_since(s) > Duration::from_secs(60)) {
                        sn.1 = Some(now);
                        w.snapshot(t.id, crate::snapshot_path(&t.url));
                    }
                }
                if look && t.url.starts_with("http") {
                    let path = crate::snapshot_path(&t.url);
                    let time = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                    if time.is_some() && time != sn.3 {
                        sn.3 = time;
                        if let Ok(img) = image::open(&path) {
                            let img = img.thumbnail(560, 320).into_rgba8();
                            let data = zgx::image::ImageData::new(img.width(), img.height(), img.into_raw()).ok();
                            icon_host.image(&format!("snap{}", t.id), data.map(std::sync::Arc::new));
                            t.snap += 1;
                        }
                    }
                }
                // The shell's own pages (a new tab, Settings) have no page to let go: never asleep.
                t.asleep = !w.has(t.id) && t.url.starts_with("http");
                // Looked for once per address, compared without building anything: this runs for every tab every turn.
                if t.icon == 0 && t.url.starts_with("http") && stored_icon.get(&t.id) != Some(&t.url) {
                    stored_icon.insert(t.id, t.url.clone());
                    if let Some((size, rgba)) = store::load_icon(&web::host(&t.url)) {
                        let img = zgx::image::ImageData::new(size[0] as u32, size[1] as u32, rgba).ok();
                        icon_host.image(&format!("fav{}", t.id), img.map(std::sync::Arc::new));
                        // Past any page's count: the page's own icon, once it has one, takes its place.
                        t.icon = STORED_ICON;
                    }
                }
                if !t.asleep {
                    w.read(t.id, |s| {
                        // A page opened (or its title came) goes to the history, as main.rs records it.
                        if !s.url.is_empty() && (s.url != t.url || s.title != t.title) {
                            history.borrow_mut().record(&s.url, &s.title, s.url != t.url);
                            // The Chats folder keeps each conversation with an AI, its title kept current.
                            if store::is_chat(&s.url) && !store::private() && setting("show_chats") != "0" {
                                let title = if s.title.is_empty() { t.title.clone() } else { s.title.clone() };
                                let mut c = chats.borrow_mut();
                                if c.iter().position(|b| b.url == s.url).is_none_or(|i| c[i].title != title) {
                                    c.retain(|b| b.url != s.url);
                                    c.push(store::Bookmark { url: s.url.clone(), title, ..Default::default() });
                                    store::save_chats(&c);
                                    let (sh, v) = (chats_shared.clone(), Value::from_json(&chats_json(&c)).unwrap_or_default());
                                    later.push(Box::new(move || { wins::tell_others("chats", &v); sh.set(v); }));
                                }
                            }
                        }
                        if t.url != s.url { t.url = s.url.clone() }
                        if t.title != s.title { t.title = s.title.clone() }
                        t.loading = s.loading;
                        t.audio = s.media.as_ref().is_some_and(|m| m.playing);
                        // A new icon goes to the scripts as `host:fav<id>` (ui/bar.luau `B.favicon`).
                        if s.icon_gen != t.icon && (s.icon.is_some() || t.icon != STORED_ICON) {
                            if let Some(i) = &s.icon {
                                // Kept in the profile as the egui shell keeps it, for the bookmarks bar.
                                store::save_icon(&web::host(&s.url), i.size, &i.rgba);
                                let img = zgx::image::ImageData::new(i.size[0] as u32, i.size[1] as u32, i.rgba.clone()).ok();
                                icon_host.image(&format!("fav{}", t.id), img.map(std::sync::Arc::new));
                            }
                            t.icon = s.icon_gen;
                        }
                    });
                }
            }
            // A link from another app: where a rule or Settings › General › Open in says, the window to the front.
            if private && wins::front_normal().is_none() && !store::all_private() {
                // Only private windows are open: a link from outside gets a normal one.
                for url in crate::links::take() { later.push(Box::new(move || open_window(Start { url: Some(url), ..Default::default() }, None))) }
            }
            for link in if wins::front_normal().is_some_and(|w| w.id == id) { crate::links::take() } else { vec![] } {
                let to = crate::links::target(&link, &setting("link_rules"), &setting("links_open"));
                if to == "peek" {
                    extwin.borrow_mut().peek(w, &link);
                } else {
                    if let Some(n) = to.strip_prefix("space:").and_then(|n| n.parse::<usize>().ok()).filter(|&n| n < m.spaces.len()) {
                        m.space = n;
                    }
                    m.open(&link, true);
                }
                crate::win::bring_forward(me().hwnd.get());
            }
            {
                let a = m.active;
                let url = m.tab(a).map(|t| t.url.clone()).unwrap_or_default();
                let path = crate::snapshot_path(&url);
                if w.has(a) && !had.contains(&a) && waking.is_none() && url.starts_with("http") && !store::private() && setting("wake_picture") != "0" && path.exists() {
                    me().waking.set(a);
                    waking = Some((a, std::time::Instant::now(), false));
                    wake_shot = None;
                    let tx = wake_tx.clone();
                    std::thread::spawn(move || { let _ = tx.send((a, dot_picture(&path))); });
                }
                had = m.tabs.iter().map(|t| t.id).filter(|&id| w.has(id)).collect();
            }
            for (id, grid) in wake_rx.try_iter() {
                match grid {
                    Some(img) if waking.is_some_and(|(t, ..)| t == id) => {
                        wake_n += 1;
                        icon_host.image("wake", zgx::image::ImageData::new(img.width(), img.height(), img.into_raw()).ok().map(std::sync::Arc::new));
                        wake_last = serde_json::json!({"tab": id, "done": false, "n": wake_n});
                        let v = Value::from_json(&wake_last.to_string()).unwrap_or_default();
                        let wake = wake.clone();
                        later.push(Box::new(move || { wake.set(v); }));
                    }
                    _ => if waking.is_some_and(|(t, ..)| t == id) { waking = None; me().waking.set(0) },
                }
            }
            // Done once its page has loaded, or after 2.5 s: a heavy site stays "loading" long after it shows
            // something, and the picture hid it all that time. The scripts fade the picture, then say so.
            if let Some((id, since, done)) = waking {
                // Never more than 6 s under the picture, whatever the scripts said or didn't.
                let gone = id != m.active || !w.has(id) || since.elapsed() > Duration::from_secs(6);
                let loaded = !w.read(id, |s| s.loading).unwrap_or(false) && since.elapsed() > Duration::from_millis(500);
                if gone || me().waking.get() != id {
                    waking = None;
                    me().waking.set(0);
                    let wake = wake.clone();
                    later.push(Box::new(move || { wake.set(Value::from_json(r#"{"tab":0}"#).unwrap_or_default()); }));
                } else if !done && wake_shot.is_none() && (loaded || since.elapsed() > Duration::from_millis(2500)) {
                    // Its page as it is now, under the dots as they fade: the page then shows with no gap.
                    let path = crate::snapshot_path(&m.tab(id).map(|t| t.url.clone()).unwrap_or_default());
                    let before = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                    w.snapshot(id, path.clone());
                    wake_shot = Some((std::time::Instant::now(), path, before));
                } else if let Some((at, path, before)) = wake_shot.as_ref().filter(|_| !done) {
                    let now_t = std::fs::metadata(path).and_then(|m| m.modified()).ok();
                    let taken = now_t.is_some() && now_t != *before;
                    if taken || at.elapsed() > Duration::from_millis(1500) {
                        let img = if taken { image::open(path).ok().map(|i| i.into_rgba8()) } else { None };
                        if let Some(img) = img {
                            icon_host.image("wake_live", zgx::image::ImageData::new(img.width(), img.height(), img.into_raw()).ok().map(std::sync::Arc::new));
                            wake_n += 1;
                            wake_last["live"] = wake_n.into();
                        }
                        waking = Some((id, since, true));
                        wake_shot = None;
                        wake_last["done"] = true.into();
                        let (wake, v) = (wake.clone(), Value::from_json(&wake_last.to_string()).unwrap_or_default());
                        later.push(Box::new(move || { wake.set(v); }));
                    }
                }
            }
            if m.active != was_active {
                let now = std::time::Instant::now();
                used.insert(was_active, now);
                used.insert(m.active, now);
                let active = m.active;
                m.recent.retain(|&t| t != active);
                m.recent.push(active);
                if m.recent.len() > 64 { m.recent.remove(0); }
                // Settings › Tabs › Picture in picture: a video playing in the tab left keeps playing over the others.
                if setting("auto_pip") == "1" && m.tab(was_active).is_some_and(|t| t.audio) && me().split.get().is_none() {
                    w.picture_in_picture(was_active, None, false);
                }
                was_active = m.active;
            }
            if idle_seen.elapsed() > Duration::from_secs(30) {
                idle_seen = std::time::Instant::now();
                let gone = idle_tabs(&m, w, &mut used);
                if !gone.is_empty() {
                    archive_tabs(&mut m, Some(w), &gone);
                    archived_idle.set(archived_json_now());
                    later.push(Box::new(|| wins::tell_others("archived", &archived_json_now())));
                }
            }
            let json = m.json();
            if json != last_model {
                shared_model.set(Value::from_json(&json).unwrap_or_default());
                // With the other windows' tabs, once this model is let go.
                later.push(Box::new(wins::save_session));
                last_model = json;
            }
            // The player's tab and what it plays.
            {
                let audible = |id: u32| m.tab(id).is_some_and(|t| t.audio);
                let cur = player.get().filter(|&(id, _)| m.tab(id).is_some());
                let linger = Some(std::time::Instant::now() + Duration::from_secs(5));
                player.set(match cur {
                    Some((id, _)) if audible(id) => Some((id, linger)),
                    _ => match m.tabs.iter().find(|t| t.audio) {
                        Some(t) => Some((t.id, linger)),
                        None => cur.filter(|&(_, until)| until.is_none_or(|u| std::time::Instant::now() < u)),
                    },
                });
                let pj = match player.get().and_then(|(id, _)| m.tab(id)) {
                    Some(t) => {
                        let md = w.read(t.id, |s| s.media.clone()).flatten();
                        let (title, artist, dur, pos, prev, next) = md.as_ref().map_or((String::new(), String::new(), 0.0, 0.0, false, false),
                            |x| (x.title.clone(), x.artist.clone(), x.duration, x.now(), x.prev, x.next));
                        serde_json::json!({"tab": t.id, "title": if title.is_empty() { t.title.clone() } else { title }, "artist": artist,
                            "host": web::host(&t.url).trim_start_matches("www.").to_string(), "duration": dur.round(), "pos": pos.floor(),
                            "playing": t.audio, "prev": prev, "next": next, "muted": t.muted}).to_string()
                    }
                    None => r#"{"tab":0}"#.to_string(),
                };
                if pj != last_player {
                    let (sh, v) = (player_shared.clone(), Value::from_json(&pj).unwrap_or_default());
                    later.push(Box::new(move || { sh.set(v); }));
                    last_player = pj;
                }
                // What Shazam said fades after 6 s.
                let sj = {
                    let mut s = song.lock().unwrap();
                    if s.as_ref().and_then(|s| s.4).is_some_and(|at| at.elapsed().as_secs_f32() > 6.0) { *s = None }
                    match s.as_ref() {
                        Some((id, state, a, b, _)) => serde_json::json!({"tab": id, "state": state, "title": a, "artist": b, "said": a}).to_string(),
                        None => r#"{"tab":0}"#.to_string(),
                    }
                };
                if sj != last_song {
                    let (sh, v) = (song_shared.clone(), Value::from_json(&sj).unwrap_or_default());
                    later.push(Box::new(move || { sh.set(v); }));
                    last_song = sj;
                }
            }
            let fresh = m.tab(tab).is_some_and(|t| t.url.is_empty());
            drop(m);
            // The page fills the client area under the bar.
            let ppp = unsafe { GetDpiForWindow(parent) } as f32 / 96.0;
            let mut rc = RECT::default();
            unsafe { let _ = GetClientRect(parent, &mut rc); }
            // The card beside the sidebar's room (ui/app.luau), the gutter around it.
            let (left, top, right) = me().card.get();
            let card = Rect::from_min_max(pos2(left, top), pos2(rc.right as f32 / ppp - right, rc.bottom as f32 / ppp - GUTTER));
            // A screenshot frozen in the card stands where the page was.
            let sides = match split {
                Some(s) => s.places(card),
                None if me().split_preview.get() => vec![(tab, Split::new(tab, u32::MAX).places(card)[0].1)],
                None => vec![(tab, card)],
            };
            let mut shown: Vec<_> = sides.into_iter().filter(|&(id, _)| w.has(id) && (split.is_some() || w.read(id, |s| s.broke) == Some(0)) && !me().grab_shown.get() && !me().modal.get() && !me().onboarding.get())
                .map(|(id, r)| (id, r, CARD_RADIUS, me().card_top.get())).collect();
            let mut over: Vec<_> = me().cover.get().map(|(x, y, w)| (Rect::from_min_max(pos2(x, y), pos2(x + w, rc.bottom as f32 / ppp - y)), 14.0)).into_iter().collect();
            // An extension's popup at the card's top right, as big as its page asks.
            // Esc closes it, focus in the shell or in its page: the key's state, as the page eats the press.
            #[cfg(windows)]
            let esc = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x1B) } as u16 & 0x8000 != 0
                && unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } == parent;
            #[cfg(not(windows))]
            let esc = false;
            let popup = CAPTURE_POPUP.lock().unwrap().take_if(|p| p.0 == win.id);
            if let Some((_, url)) = popup.filter(|_| ext_pop.get().is_some()) {
                w.open_fitted(crate::EXT_POPUP, &url);
            }
            if ext_pop.get().is_some() {
                if esc || w.read(crate::EXT_POPUP, |s| s.closed) == Some(true) {
                    ext_pop.set(None);
                    w.close(crate::EXT_POPUP);
                } else {
                    let (pw, ph) = w.read(crate::EXT_POPUP, |s| s.fitted).flatten().unwrap_or((320.0, 120.0));
                    // Under its button, right edges lined up (main.rs), kept in the window; else the card's corner.
                    let (right, top) = match ext_anchor.get() { Some(a) => (a.x, a.y + 6.0), None => (card.right() - 8.0, card.top() + 8.0) };
                    let x = (right - pw).min(card.right() - pw - 4.0).max(card.left() + 4.0);
                    let r = Rect::from_min_size(pos2(x, top), egui::vec2(pw, ph));
                    ext_pop.set(Some(r));
                    shown.push((crate::EXT_POPUP, r, 10.0, true));
                }
            }
            // An extension's window over the page: its page in the frame, the frame and its buttons cut from the tab's.
            let screen = Rect::from_min_max(pos2(0.0, 0.0), pos2(rc.right as f32 / ppp, rc.bottom as f32 / ppp));
            let ew_json = match extwin.borrow().frame(screen, card) {
                Some((outer, page)) => {
                    use crate::zgx_extwin::BUTTON;
                    shown.push((crate::EXT_WINDOW, page, 9.0, true));
                    over.push((outer, 12.0));
                    let col = Rect::from_min_size(pos2(outer.right() + 10.0, outer.top()), egui::vec2(BUTTON, 2.0 * BUTTON + 6.0));
                    over.push((col, BUTTON / 2.0));
                    let url = extwin.borrow().win.as_ref().map(|w| w.1.clone()).unwrap_or_default();
                    serde_json::json!({"open": true, "url": url, "x": outer.left(), "y": outer.top(), "w": outer.width(), "h": outer.height()}).to_string()
                }
                None => r#"{"open":false}"#.to_string(),
            };
            if ew_json != last_ew {
                let (sh, v) = (ext_window.clone(), Value::from_json(&ew_json).unwrap_or_default());
                later.push(Box::new(move || { sh.set(v); }));
                last_ew = ew_json;
            }
            // A waking page stays shown, all of it cut away under its picture: it keeps drawing, so it's
            // ready (not white) when the cut goes.
            let waking_id = me().waking.get();
            if let Some(&(_, r, ..)) = shown.iter().find(|s| s.0 == waking_id && waking_id != 0) { over.push((r.expand(2.0), 0.0)) }
            // Where the pointer is in the window, when it's over the window (its page or its resize band).
            let local = unsafe {
                use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetCursorPos, WindowFromPoint, GA_ROOT};
                use windows::Win32::Graphics::Gdi::ScreenToClient;
                let mut at = windows::Win32::Foundation::POINT::default();
                let mut local = at;
                (GetCursorPos(&mut at).is_ok() && { local = at; ScreenToClient(parent, &mut local).as_bool() }
                    && GetAncestor(WindowFromPoint(at), GA_ROOT) == parent)
                    .then_some((local.x as f32, local.y as f32))
            };
            // A window not filling the screen doesn't stop a quick pointer at its edge, and Windows' resize
            // band takes its outer 5 points: the strips that peek the sidebar and the top bar reach further in (32 and 24).
            let zoomed = unsafe { windows::Win32::UI::WindowsAndMessaging::IsZoomed(parent) }.as_bool();
            let reach = if zoomed { 8.0 } else { 32.0 } * ppp;
            // The top's strip is over the page's own top: less of it.
            let top_reach = if zoomed { 6.0 } else { 24.0 } * ppp;
            let edge_now = match (me().edge.get(), local) {
                (side @ (1 | 2), Some((x, y))) => y >= 40.0 * ppp && y < rc.bottom as f32
                    && if side == 1 { x >= 0.0 && x < reach } else { x < rc.right as f32 && x >= rc.right as f32 - reach },
                _ => false,
            };
            if edge_now != edge_was {
                edge_was = edge_now;
                let sh = edge_hover.clone();
                later.push(Box::new(move || { sh.set(Value::Bool(edge_now)); }));
            }
            // The same at the window's top, for the hidden top bar (ui/app.luau): the page is under most of it.
            let top_now = local.is_some_and(|(x, y)| y >= 0.0 && y < top_reach && x >= 0.0 && x < rc.right as f32);
            if top_now != top_was {
                top_was = top_now;
                let sh = top_hover.clone();
                later.push(Box::new(move || { sh.set(Value::Bool(top_now)); }));
            }
            let top = me().top_cover.get();
            if top > 0.5 { over.push((Rect::from_min_max(pos2(0.0, 0.0), pos2(rc.right as f32 / ppp, top)), 0.0)) }
            // A page in fullscreen takes the window, over the shell, and the window takes the screen; Esc or
            // the video's button gives them back (web.rs).
            let full = w.read(tab, |s| s.fullscreen).unwrap_or(false);
            if full != page_full {
                page_full = full;
                window_full.set_fullscreen(full);
            }
            if full {
                shown = vec![(tab, screen, 0.0, false)];
                over.clear();
            }
            // Minimised, the client area is 0 × 0: the pages stay where they were, so they come back drawn.
            if !unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(parent) }.as_bool() {
                w.place(ppp, false, &shown, &over);
            }
            {
                let mut g = win.gemini.borrow_mut();
                let done = g.as_ref().is_some_and(|(id, q, at)| {
                    let ready = w.read(*id, |s| !s.loading && s.url.contains("gemini.google.com")) == Some(true);
                    let typed = ready && at.elapsed() > Duration::from_millis(800);
                    if typed { w.run_js(*id, &GEMINI_TYPE.replace("QUESTION", &serde_json::to_string(q).unwrap_or_default())) }
                    typed || at.elapsed() > Duration::from_secs(30)
                });
                if done { *g = None }
            }
            // A new tab in front: its mark and, arriving, the swoop, as pictures for ui/newtab.luau (page.rs
            // `new_tab`): every frame while it arrives, then the light's turn 10 times a second.
            if !fresh {
                newtab = None;
            } else {
                let now = std::time::Instant::now();
                if newtab.is_some_and(|(id, ..)| id != tab) {
                    newtab = None;
                }
                let arrived = if entered.insert(tab) { now } else { now - Duration::from_secs(10) };
                let (_, since, last) = newtab.get_or_insert((tab, arrived, now - Duration::from_secs(1)));
                let age = now.duration_since(*since).as_secs_f32();
                let arriving = age < crate::swoop::SECONDS;
                if arriving || now.duration_since(*last) >= Duration::from_millis(100) {
                    *last = now;
                    let pal = palette();
                    let (ink, page) = (pal.0[crate::theme::C::text as usize], pal.0[crate::theme::C::page as usize]);
                    let ot = (age - 0.12).clamp(0.0, 0.9);
                    let orb_k = crate::anim::out(ot / 0.9);
                    let t = clock.elapsed().as_secs_f32();
                    let (mw, mh, mark) = crate::page::mark_rgba(t, orb_k, ink, ppp, light_mode());
                    icon_host.image("nt_mark", zgx::image::ImageData::new(mw, mh, mark).ok().map(std::sync::Arc::new));
                    let swoop = arriving.then(|| {
                        let (lo, hi) = (crate::theme::lerp_color(page, ink, 0.04), crate::theme::lerp_color(page, ink, 0.1));
                        let (sw, sh, px) = crate::swoop::grid_rgba(card.size(), age / crate::swoop::SECONDS, lo, hi);
                        zgx::image::ImageData::new(sw, sh, px).ok().map(std::sync::Arc::new)
                    }).flatten();
                    icon_host.image("nt_swoop", swoop);
                    if ready_tab != tab {
                        ready_tab = tab;
                        nt_ready.set((tab as f64).into());
                    }
                }
            }
            if id == 0 { LOADING.store(w.read(tab, |s| s.loading || s.url.is_empty()).unwrap_or(false), Ordering::Relaxed) }
            let json = w.read(tab, |s| serde_json::json!({"url": s.url, "title": s.title, "loading": s.loading, "secure": s.secure, "broke": s.broke, "stopped": s.stopped, "lang": s.lang, "article": s.article, "translated": s.translated, "back": s.back, "forward": s.forward, "found": [s.found.0, s.found.1]}).to_string());
            if let Some(json) = json.or_else(|| Some(r#"{"url":"","title":"","loading":false,"back":false,"forward":false}"#.into())) {
                if json != last {
                    page.set(Value::from_json(&json).unwrap_or_default());
                    last = json;
                }
            }
            let slow = slow_at.elapsed() >= Duration::from_millis(250);
            if slow { slow_at = std::time::Instant::now() }
            // The passwords page's view, as it changes; a verified copy, once.
            let pw_json = if !slow { last_pw.clone() } else {
                let vt = vault.borrow();
                let c = check.lock().unwrap().clone();
                let reused = crate::passwords::reused(&vt.logins);
                let logins: Vec<_> = vt.logins.iter().enumerate().map(|(i, l)| serde_json::json!({
                    "i": i, "site": crate::passwords::site(&l.origin), "origin": l.origin, "user": l.user, "at": l.at,
                    "weak": crate::passwords::weak(&l.pass), "reused": reused.contains(&i),
                    "breached": c.breached.contains(&crate::passwords::sha1(&l.pass))})).collect();
                serde_json::json!({"logins": logins, "never": vt.never, "check": {"at": c.at, "running": c.running, "failed": c.failed}}).to_string()
            };
            // The site in front's accounts (never a password), and a waiting offer whose tab closed goes.
            let (here, offer_gone) = {
                let m = model.borrow();
                (m.tab(m.active).and_then(|t| crate::passwords::origin(&t.url)).unwrap_or_default(),
                    offer.borrow().as_ref().is_some_and(|o| m.tab(o.0).is_none()))
            };
            let sl_json = {
                let vt = vault.borrow();
                // Then those of the frames in it, each saying its site.
                let frames = w.frames(model.borrow().active);
                let logins: Vec<_> = vt.for_origin(&here).into_iter().map(|(i, l)| serde_json::json!({"i": i, "user": l.user}))
                    .chain(frames.iter().filter(|f| **f != here).flat_map(|f| vt.for_origin(f)).map(|(i, l)| serde_json::json!({"i": i, "user": l.user, "site": crate::passwords::site(&l.origin)}))).collect();
                let builtin = matches!(setting("password_manager").as_str(), "" | "builtin");
                let signup = if builtin && !store::private() && setting("save_passwords") != "0" { w.signup(model.borrow().active) } else { 0 };
                serde_json::json!({"site": crate::passwords::site(&here), "logins": logins, "signup": signup}).to_string()
            };
            {
                let m = model.borrow();
                let mut c = codes.borrow_mut();
                c.tick(m.active, |id| m.tab(id).is_some(), w);
                let picked = setting("password_manager");
                let manager = crate::passwords::MANAGERS.iter().find(|x| x.0 == picked).map(|x| x.0).unwrap_or("builtin");
                extwin.borrow_mut().tick(w, manager, wins::leads(&win));
                let json = c.json();
                if json != last_code {
                    let (sh, v) = (code_offer.clone(), Value::from_json(&json).unwrap_or_default());
                    later.push(Box::new(move || { sh.set(v); }));
                    last_code = json;
                }
            }
            let form_json = match w.form(model.borrow().active).filter(|_| setting("autofill") != "0") {
                Some(f) => serde_json::json!({"n": f.n, "kind": f.kind, "site": crate::passwords::site(&f.origin)}).to_string(),
                None => r#"{"n":0,"kind":"","site":""}"#.to_string(),
            };
            if form_json != last_form {
                let (sh, v) = (site_form.clone(), Value::from_json(&form_json).unwrap_or_default());
                later.push(Box::new(move || { sh.set(v); }));
                last_form = form_json;
            }
            if sl_json != last_sl {
                let (sh, v) = (site_logins.clone(), Value::from_json(&sl_json).unwrap_or_default());
                later.push(Box::new(move || { sh.set(v); }));
                last_sl = sl_json;
            }
            if offer_gone {
                *offer.borrow_mut() = None;
                let sh = login_offer.clone();
                later.push(Box::new(move || { sh.set(Value::from_json(r#"{"n":0,"tab":0}"#).unwrap_or_default()); }));
            }
            if pw_json != last_pw {
                let (sh, v) = (pw_shared.clone(), Value::from_json(&pw_json).unwrap_or_default());
                later.push(Box::new(move || { sh.set(v); }));
                last_pw = pw_json;
            }
            if let Some(pass) = copied.lock().unwrap().take() {
                toast_n += 1.0;
                let (sh, v) = (pw_copied.clone(), Value::from_json(&serde_json::json!({"n": toast_n, "text": pass}).to_string()).unwrap_or_default());
                later.push(Box::new(move || { sh.set(v); }));
            }
            // The downloads, as they go.
            let dl_json = if !slow { last_dl.clone() } else { serde_json::json!(web::downloads().iter().map(|d| serde_json::json!({
                "id": d.id, "name": d.name, "received": d.received, "total": d.total, "speed": d.speed, "paused": d.paused,
                "state": match d.state { web::DlState::Going => "going", web::DlState::Done => "done", web::DlState::Failed => "failed", web::DlState::Cancelled => "cancelled" },
                "missing": d.state == web::DlState::Done && !std::path::Path::new(&d.path).exists()})).collect::<Vec<_>>()).to_string() };
            if dl_json != last_dl {
                let (sh, v) = (dl_shared.clone(), Value::from_json(&dl_json).unwrap_or_default());
                later.push(Box::new(move || { sh.set(v); }));
                last_dl = dl_json;
            }
            // The extensions, once one changed; each one's icon goes to the scripts as `host:ext<id>`.
            let changes = EXT_CHANGES.load(Ordering::Relaxed);
            if std::mem::replace(&mut ext_seen, changes) != changes {
                let pins = crate::ext::pinned();
                let mut exts = crate::ext::installed();
                // Those a private window didn't load would open as blocked pages.
                if private || web::bundled_only() { exts.retain(crate::ext::is_bundled) }
                exts.sort_by_key(|e| !pins.contains(&e.id));
                let list: Vec<_> = exts.iter().map(|e| {
                    let img = e.icon.as_ref().and_then(|p| image::open(p).ok()).map(|i| i.into_rgba8())
                        .and_then(|i| zgx::image::ImageData::new(i.width(), i.height(), i.into_raw()).ok());
                    let has = img.is_some();
                    icon_host.image(&format!("ext{}", e.id), img.map(std::sync::Arc::new));
                    serde_json::json!({"id": e.id, "name": e.name, "version": e.version, "description": e.description,
                        "enabled": e.enabled, "image": has, "pinned": pins.contains(&e.id), "options": e.options.is_some()})
                }).collect();
                let (sh, v) = (ext_shared.clone(), Value::from_json(&serde_json::Value::Array(list).to_string()).unwrap_or_default());
                later.push(Box::new(move || { sh.set(v); }));
            }
            // A screenshot's picture, once written (on another thread): frozen in the card.
            let mut g = grab.borrow_mut();
            if let Some((asked, _, img @ None)) = g.as_mut() {
                match image::open(store::profile().join("grab.png")) {
                    Ok(i) => {
                        let i = i.into_rgba8();
                        icon_host.image("grab", zgx::image::ImageData::new(i.width(), i.height(), i.as_raw().clone()).ok().map(std::sync::Arc::new));
                        grab_n += 1.0;
                        let v = Value::from_json(&serde_json::json!({"n": grab_n, "w": i.width(), "h": i.height()}).to_string()).unwrap_or_default();
                        *img = Some(i);
                        me().grab_shown.set(true);
                        let sh = grab_shared.clone();
                        later.push(Box::new(move || { sh.set(v); }));
                    }
                    Err(_) if asked.elapsed() > Duration::from_secs(10) => {
                        *g = None;
                        notes.borrow_mut().push("Couldn't take the screenshot".into());
                    }
                    Err(_) => {}
                }
            }
            drop(g);
            // The install's state, as it changes.
            let inst = install.borrow().as_ref().map(|j| j.lock().unwrap().clone());
            let json = match inst {
                None => r#"{"stage":""}"#.to_string(),
                Some(p) => serde_json::json!({"id": p.id, "name": p.name, "received": p.received, "total": p.total,
                    "abilities": p.abilities, "sites": p.sites, "error": p.error, "ready": crate::pipe::ready(),
                    "stage": match p.stage { crate::ext::Stage::Downloading => "downloading", crate::ext::Stage::Asking => "asking",
                        crate::ext::Stage::Installed => "installed", crate::ext::Stage::Failed => "failed" }}).to_string(),
            };
            if json != last_install {
                let (sh, v) = (install_shared.clone(), Value::from_json(&json).unwrap_or_default());
                later.push(Box::new(move || { sh.set(v); }));
                last_install = json;
            }
            // Setup: the imports as they go.
            while let Ok(heard) = import_rx.try_recv() {
                let state = match heard.got {
                    None => ("active", 0, 0, String::new()),
                    Some(Ok(found)) => {
                        let pages = history.borrow_mut().import(found.visits);
                        history.borrow_mut().save();
                        let mut saved = store::load_bookmarks();
                        let had = saved.len();
                        for b in found.bookmarks { if !saved.iter().any(|x| x.url == b.url) { saved.push(b) } }
                        store::save_bookmarks(&saved);
                        later.push(Box::new(tell_bookmarks));
                        let added = saved.len() - had;
                        if heard.job.is_none() { notes.borrow_mut().push(format!("From {}: {pages} new pages in history, {added} bookmarks", heard.name)); }
                        ("done", pages, added, String::new())
                    }
                    Some(Err(e)) => {
                        if heard.job.is_none() { notes.borrow_mut().push(format!("Couldn't import from {}: {e}", heard.name)); }
                        ("failed", 0, 0, e)
                    }
                };
                if let Some(j) = heard.job.and_then(|i| onb_jobs.borrow_mut().get_mut(i).map(|_| i)) {
                    let mut jobs = onb_jobs.borrow_mut();
                    (jobs[j].state, jobs[j].pages, jobs[j].marks, jobs[j].error) = state;
                }
            }
            if me().onboarding.get() || last_onb.contains("\"on\":true") {
                let json = crate::zgx_onboarding::json(me().onboarding.get(), &onb_page, &onb_sources, &onb_marked, &onb_jobs.borrow());
                if json != last_onb {
                    let (sh, v) = (onb_shared.clone(), Value::from_json(&json).unwrap_or_default());
                    later.push(Box::new(move || { sh.set(v); }));
                    last_onb = json;
                }
            }
            for text in notes.borrow_mut().drain(..) {
                toast_n += 1.0;
                let (toast, v) = (toast.clone(), Value::from_json(&serde_json::json!({"n": toast_n, "text": text}).to_string()).unwrap_or_default());
                later.push(Box::new(move || { toast.set(v); }));
            }
            // The suggestions for what was last asked, as they come.
            let q = asked.borrow().clone();
            if !q.is_empty() {
                let h = history.borrow();
                let pages: Vec<_> = h.memo("zgx", &q, |h| h.matches(&q, 4)).into_iter().map(|v| serde_json::json!({"url": v.url, "title": v.title})).collect();
                let json = serde_json::json!({"q": q, "history": pages, "searches": suggester.for_query(&q)}).to_string();
                if json != last_suggested {
                    suggestions.set(Value::from_json(&json).unwrap_or_default());
                    last_suggested = json;
                }
            }
            if history_saved.elapsed() > Duration::from_secs(30) {
                history.borrow_mut().save();
                history_saved = std::time::Instant::now();
            }
            // A press in the page (web.rs hooks CEF's thread: zgx never hears it) closes the shell's menus.
            if let Some((x, y)) = web::take_page_press(parent.0 as isize) {
                n += 1.0;
                presses.set(n.into());
                // In the extension's popup itself, only the rest closes.
                let ppp = unsafe { GetDpiForWindow(parent) } as f32 / 96.0;
                if ext_pop.get().is_some_and(|r| !r.contains(pos2(x as f32 / ppp, y as f32 / ppp))) {
                    ext_pop.set(None);
                    w.close(crate::EXT_POPUP);
                }
            }
            drop(guard);
            later.into_iter().for_each(|tell| tell());
        }
    });
}

/// One setting changed in the profile's settings.txt, the rest kept (egui's `App::set` writes the same file).
pub(crate) fn save_setting(key: &str, value: &str) {
    if store::private() {
        return;
    }
    let mut set: Vec<(&'static str, String)> = crate::settings::DEFAULTS.iter().map(|(k, _)| (*k, setting(k))).collect();
    if let Some(slot) = set.iter_mut().find(|(k, _)| *k == key) {
        slot.1 = value.to_string();
    }
    store::save_settings(set.iter().map(|(k, v)| (k, v)));
}

fn translate_script(from: serde_json::Value, to: serde_json::Value) -> String {
    include_str!("page_scripts/translate.js").replace("__FROM__", &from.to_string()).replace("__TO__", &to.to_string())
}

const NO_ASK: &str = r#"{"ticket":0,"origin":"","what":"","devices":[]}"#;

fn ask_value(ask: Option<&(u64, String, String, Vec<String>)>) -> Value {
    let json = ask.map_or(NO_ASK.to_string(), |(t, o, w, d)| serde_json::json!({"ticket": t, "origin": o, "what": w, "devices": d}).to_string());
    Value::from_json(&json).unwrap_or_default()
}

/// A page's shell key as ui/app.luau's commands name it ("ctrl+shift+t", "f5"), from egui's `key_act` keys.
/// The egui shell's palette for the saved appearance, as `#rrggbbaa` by slot name (theme.rs).
fn prefs_value() -> Value {
    let prefs: serde_json::Map<_, _> = crate::settings::DEFAULTS.iter().map(|(k, _)| (k.to_string(), serde_json::Value::from(setting(k)))).collect();
    Value::from_json(&serde_json::Value::Object(prefs).to_string()).unwrap_or_default()
}

/// `bookmarks_json` for every window.
fn tell_bookmarks() {
    for w in wins::all() {
        let host = w.host.borrow().clone();
        if let Some(h) = host { w.tell("bookmarks", Value::from_json(&bookmarks_json(&h)).unwrap_or_default()) }
    }
}

/// The bookmarks and the bar's folders, and when the bar shows (Settings › Appearance › Bookmarks bar).
/// Each one's site icon as the egui shell kept it goes to the scripts as `host:site_<n>` (`icon`: n, or 0 for none).
fn bookmarks_json(host: &ScriptHost) -> String {
    let marks: Vec<_> = store::load_bookmarks().into_iter().enumerate().map(|(i, b)| {
        let icon = store::load_icon(&web::host(&b.url)).and_then(|(size, rgba)| zgx::image::ImageData::new(size[0] as u32, size[1] as u32, rgba).ok());
        let n = if icon.is_some() { i + 1 } else { 0 };
        if let Some(img) = icon {
            host.image(&format!("site_{n}"), Some(std::sync::Arc::new(img)));
        }
        serde_json::json!({"url": b.url, "title": b.title, "folder": b.folder, "icon_only": b.icon_only, "icon": n})
    }).collect();
    serde_json::json!({"marks": marks, "folders": store::load_folders(), "bar": setting("bookmarks_bar")}).to_string()
}

/// Light mode, as the palette and the new tab's mark both read it (System follows Windows' apps).
fn light_mode() -> bool { (setting("theme") == "light" || (setting("theme") == "system" && crate::win::apps_light())) && !store::private() }

fn palette() -> crate::theme::Palette {
    use crate::theme::Palette;
    let light = light_mode();
    let seed = Some(setting("seed")).filter(|s| s.len() == 6).map(|s| crate::theme::hex(&s));
    if store::private() { Palette::private() } else { Palette::build(light, &setting("tint"), seed) }
}

fn theme_json() -> String {
    use crate::theme::NAMES;
    let pal = palette();
    let map: serde_json::Map<_, _> = NAMES.iter().zip(&pal.0).map(|(n, c)| {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        (n.to_string(), serde_json::Value::from(format!("#{r:02x}{g:02x}{b:02x}{a:02x}")))
    }).collect();
    serde_json::Value::Object(map).to_string()
}

/// Every Lucide glyph as SVG, white for `tint` to colour (icons_data.rs `svg`).
fn icons_json() -> String {
    let map: serde_json::Map<_, _> = crate::icons_data::ICONS.iter().filter_map(|(n, _)| Some((n.to_string(), serde_json::Value::from(crate::icons_data::svg(n)?)))).collect();
    serde_json::Value::Object(map).to_string()
}

/// The window's own pixels, CEF's child windows included (PrintWindow, full content), as a PNG at `path`.
fn save_shot(hwnd: HWND, path: &str) -> Result<(), String> {
    let (w, h, rgba) = window_rgba(hwnd)?;
    image::RgbaImage::from_raw(w, h, rgba).ok_or("bad size")?.save(path).map_err(|e| e.to_string())
}

/// The window's client area as opaque RGBA (PrintWindow, full content): `save_shot`'s, and a theme change's picture.
fn window_rgba(hwnd: HWND) -> Result<(u32, u32, Vec<u8>), String> {
    use windows::Win32::{Graphics::Gdi::*, Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS}};
    let mut rc = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rc) }.map_err(|e| e.to_string())?;
    let (w, h) = (rc.right, rc.bottom);
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let screen = GetDC(Some(hwnd));
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp.into());
        let printed = PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(3)).as_bool(); // PW_CLIENTONLY | PW_RENDERFULLCONTENT
        let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        GetDIBits(dc, bmp, 0, h as u32, Some(bgra.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(Some(hwnd), screen);
        if !printed {
            return Err("PrintWindow failed".into());
        }
    }
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }
    Ok((w as u32, h as u32, bgra))
}

/// Where downloads go, for Settings (`download_dir`).
fn dl_dir_value() -> Value { Value::from_json(&serde_json::to_string(&web::download_dir().to_string_lossy()).unwrap_or_default()).unwrap_or_default() }

/// Tabs put in the Archive (the sidebar's, `tab_archive`): kept with the day they went, for Settings › Tabs › Keep
/// archived tabs (`folder` holds it: archived tabs have no folder).
fn archive_tabs(model: &mut crate::bridge::Model, web: Option<&mut web::Web>, ids: &[u32]) {
    let mut list = store::load_archived();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    for &id in ids {
        let Some(t) = model.tab(id) else { continue };
        if !t.url.is_empty() {
            list.retain(|b| b.url != t.url);
            list.push(store::Bookmark { url: t.url.clone(), title: t.title.clone(), folder: now.to_string(), ..Default::default() });
        }
        model.close(id);
    }
    if let Some(w) = web {
        ids.iter().for_each(|&id| w.close(id));
    }
    let keep: u64 = setting("archive_keep").parse().unwrap_or(0);
    if keep > 0 {
        list.retain(|b| b.folder.parse::<u64>().map_or(true, |at| now.saturating_sub(at) < keep * 86_400));
    }
    store::save_archived(&list);
}

fn archived_json_now() -> Value {
    let list: Vec<_> = store::load_archived().into_iter().rev().map(|b| serde_json::json!({"url": b.url, "title": b.title})).collect();
    Value::from_json(&serde_json::Value::Array(list).to_string()).unwrap_or_default()
}

/// Every 30 s: tabs idle past Settings › Performance's time go to sleep (their page let go), and past Settings ›
/// Tabs › Archive's time go to the Archive (returned). The tab in front, and those in a split, stay.
fn idle_tabs(m: &crate::bridge::Model, w: &mut web::Web, used: &mut std::collections::HashMap<u32, std::time::Instant>) -> Vec<u32> {
    let now = std::time::Instant::now();
    let split = me().split.get().map(|s| s.ids().collect::<Vec<_>>()).unwrap_or_default();
    let idle = |id: u32, used: &mut std::collections::HashMap<u32, std::time::Instant>| now.duration_since(*used.entry(id).or_insert(now));
    let mins = |key: &str| setting(key).parse::<u64>().ok().map(|n| Duration::from_secs(n * 60));
    // Sleep: Memory saver on, a time chosen; pinned tabs kept awake when Settings › Performance says.
    if let (true, Some(after)) = (setting("memory_saver") == "1", mins("sleep_after")) {
        let keep_pins = setting("keep_pinned_awake") == "1";
        let never: Vec<String> = setting("never_sleep").split_whitespace().map(str::to_lowercase).collect();
        let soon: Vec<String> = setting("sleep_soon").split_whitespace().map(str::to_lowercase).collect();
        let sleepy: Vec<(u32, bool)> = m.tabs.iter()
            .filter(|t| t.id != m.active && !split.contains(&t.id) && w.has(t.id) && !t.audio && !(keep_pins && t.pinned))
            .filter(|t| !never.iter().any(|s| crate::links::matches(&t.url, s)))
            .map(|t| (t.id, soon.iter().any(|s| crate::links::matches(&t.url, s)))).collect();
        for (id, sooner) in sleepy {
            if idle(id, used) >= if sooner { after.min(Duration::from_secs(300)) } else { after } { w.close(id) }
        }
    }
    // Archive: on, past its time; tabs playing sound and pinned ones only when chosen, in every space or the one in front.
    let mut gone = vec![];
    if let (true, Some(after)) = (setting("archive_idle") == "1", mins("archive_after")) {
        let (audio, pinned, here) = (setting("archive_audio") == "1", setting("archive_pinned") == "1", setting("archive_scope") == "space");
        let list: Vec<u32> = m.tabs.iter()
            .filter(|t| t.id != m.active && !split.contains(&t.id) && (audio || !t.audio) && (pinned || !t.pinned) && (!here || t.space == m.space))
            .map(|t| t.id).collect();
        for id in list {
            if idle(id, used) >= after { gone.push(id) }
        }
    }
    gone
}

/// The new tab's wallpaper from its file: the picture no larger than a big screen, and its dots (`dots`, brighter than a
/// waking page's: a picture to look at, not a stand-in). `None` when it isn't a picture.
fn wallpaper(path: &std::path::Path) -> Option<(image::RgbaImage, image::RgbaImage)> {
    let img = image::open(path).ok()?;
    let img = if img.width() > 2560 || img.height() > 1600 { img.resize(2560, 1600, image::imageops::FilterType::Triangle) } else { img };
    // Dots from a picture about a screen wide, so they come out about the size a waking page's do.
    let dots = dots(&img.resize(1920, 1200, image::imageops::FilterType::Triangle), 0.9);
    Some((img.into_rgba8(), dots))
}

/// A page's last picture as dots (ui/wake.luau), the "Dots" look.
fn dot_picture(path: &std::path::Path) -> Option<image::RgbaImage> {
    // Dimmed well down: a quiet stand-in while the page loads, not a picture to look at.
    Some(dots(&image::open(path).ok()?, 0.42))
}

/// `img` in cells of `CELL` pixels, each its colour a little darker, a round dot in the middle of each, brighter and
/// bigger where the picture is light; all of it times `level`.
fn dots(img: &image::DynamicImage, level: f32) -> image::RgbaImage {
    const CELL: u32 = 5;
    let (w, h) = (img.width().min(2400), img.height().min(1600));
    let (cols, rows) = (w / CELL, h / CELL);
    let small = img.resize_exact(cols.max(1), rows.max(1), image::imageops::FilterType::Triangle).into_rgb8();
    let mut out = image::RgbaImage::new(cols * CELL, rows * CELL);
    let half = CELL as f32 / 2.0;
    for cy in 0..rows {
        for cx in 0..cols {
            let [r, g, b] = small.get_pixel(cx, cy).0;
            let lum = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
            let radius = 1.0 + 1.2 * lum;
            // The dot its colour, more saturated and a touch brighter; between dots near black, as in the "Dots" look.
            let lift = |c: u8| ((lum * 255.0 + (c as f32 - lum * 255.0) * 1.35) * 1.08).clamp(0.0, 255.0) as u8;
            let dim = |c: u8| (c as f32 * 0.16) as u8;
            for y in 0..CELL {
                for x in 0..CELL {
                    let d = ((x as f32 + 0.5 - half).powi(2) + (y as f32 + 0.5 - half).powi(2)).sqrt();
                    // The dot's edge softened over a pixel.
                    let k = (radius + 0.5 - d).clamp(0.0, 1.0);
                    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k) as u8;
                    let low = |v: u8| (v as f32 * level) as u8;
                    out.put_pixel(cx * CELL + x, cy * CELL + y, image::Rgba([low(mix(dim(r), lift(r))), low(mix(dim(g), lift(g))), low(mix(dim(b), lift(b))), 255]));
                }
            }
        }
    }
    out
}

#[test]
fn a_wallpaper_comes_with_its_dots() {
    let path = std::env::temp_dir().join("perseus_wallpaper_test.png");
    image::RgbImage::from_pixel(40, 20, image::Rgb([200, 100, 50])).save(&path).unwrap();
    let (plain, dots) = wallpaper(&path).unwrap();
    assert_eq!((plain.width(), plain.height()), (40, 20));
    assert!(dots.width() > 0 && dots.get_pixel(2, 2).0[0] > dots.get_pixel(0, 0).0[0], "the dots lit in their cells");
    assert!(wallpaper(&std::env::temp_dir().join("perseus_no_such_wallpaper.png")).is_none());
}

#[test]
fn a_picture_turns_into_dots() {
    let path = std::env::temp_dir().join("perseus_dots_test.png");
    image::RgbImage::from_pixel(20, 10, image::Rgb([200, 100, 50])).save(&path).unwrap();
    let d = dot_picture(&path).unwrap();
    assert_eq!((d.width(), d.height()), (20, 10));
    let (mid, corner) = (d.get_pixel(2, 2).0, d.get_pixel(0, 0).0);
    assert!(mid[0] > corner[0] * 3, "a bright dot in the cell, its colour darker round it: {mid:?} {corner:?}");
}

// ---------------------------------------------------------------- your account (account.rs)

#[derive(Default)]
struct Account {
    session: Option<crate::account::Session>,
    /// Where the code went, while signing in.
    email: String,
    /// "", "sending", "code" (sent: waiting for it), "verifying".
    stage: &'static str,
    error: String,
    card: serde_json::Value,
    busy: bool,
    at: u64,
    last_try: u64,
    sync_error: String,
    /// What's synced needs a recovery code this computer doesn't have (vault.rs). Else the code, and whether it was saved.
    locked: bool,
    code: Option<(String, bool)>,
    /// The other computers' extensions not added here: (id, name).
    offers: Vec<(String, String)>,
}

thread_local! {
    static ACCOUNT: RefCell<Account> = RefCell::new(Account {
        session: crate::account::load(),
        code: crate::account::load().and_then(|s| crate::vault::load(&s.user)),
        // The first sync a few seconds after the start.
        last_try: now_secs().saturating_sub(890),
        ..Default::default()
    });
}
static CARD_ASKED: AtomicBool = AtomicBool::new(false);

enum AccountDone {
    Sent(Result<(), String>),
    Signed(Result<crate::account::Session, String>),
    Card(crate::account::Session, Result<serde_json::Value, String>),
    Pulled(crate::account::Session, Result<Option<crate::account::Synced>, String>),
    Pushed(crate::account::Session, Result<(), String>, std::collections::HashMap<String, std::collections::HashSet<String>>),
}
static ACCOUNT_INBOX: std::sync::Mutex<Vec<AccountDone>> = std::sync::Mutex::new(Vec::new());

fn now_secs() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

fn account_job(f: impl FnOnce() -> AccountDone + Send + 'static) {
    std::thread::spawn(move || {
        let done = f();
        ACCOUNT_INBOX.lock().unwrap().push(done);
        web::wake_ui();
    });
}

fn account_json() -> String {
    ACCOUNT.with(|a| {
        let a = a.borrow();
        serde_json::json!({
            "configured": crate::account::configured() && !store::private(),
            "private": store::private(),
            "signed_in": a.session.is_some(),
            "email": a.session.as_ref().map(|s| s.email.clone()).unwrap_or_else(|| a.email.clone()),
            "stage": a.stage, "error": a.error, "card": a.card,
            "device": std::env::var("COMPUTERNAME").unwrap_or_default(),
            "sync": {"on": setting("sync") != "0", "passwords": setting("sync_passwords") == "1", "busy": a.busy, "at": a.at, "error": a.sync_error,
                "locked": a.locked, "code": a.code.as_ref().map(|(c, _)| crate::vault::shown(c)).unwrap_or_default(), "code_saved": a.code.as_ref().is_some_and(|c| c.1)},
            "offers": a.offers.iter().map(|(id, name)| serde_json::json!({"id": id, "name": name})).collect::<Vec<_>>(),
        }).to_string()
    })
}

/// Changes the account's state and shows it in every window.
fn account_set(f: impl FnOnce(&mut Account)) {
    ACCOUNT.with(|a| f(&mut a.borrow_mut()));
    let v = Value::from_json(&account_json()).unwrap_or_default();
    wins::all().iter().for_each(|w| w.tell("account", v.clone()));
}

fn card_fetch() {
    let Some(s) = ACCOUNT.with(|a| a.borrow().session.clone()) else { return };
    account_job(move || match crate::account::fresh(&s) {
        Ok(s) => { let r = crate::account::profile(&s); AccountDone::Card(s, r) }
        Err(e) => AccountDone::Card(s, Err(e)),
    });
}

fn sync_start() { sync_with(None, false) }

/// `typed`: a recovery code to open what's synced with. `over`: what's in the cloud is deleted first, and its code.
fn sync_with(typed: Option<String>, over: bool) {
    if store::private() || setting("sync") == "0" { return }
    let Some(s) = ACCOUNT.with(|a| { let a = a.borrow(); if a.busy { None } else { a.session.clone() } }) else { return };
    account_set(|a| { a.busy = true; a.last_try = now_secs(); a.sync_error.clear(); a.locked |= typed.is_some(); });
    account_job(move || match crate::account::fresh(&s) {
        Ok(s) => {
            let wiped = if over { crate::account::wipe(&s).map(|()| crate::vault::forget()) } else { Ok(()) };
            let tried = typed.is_some();
            let r = wiped.and_then(|()| crate::account::pull(&s, typed));
            let r = if tried && matches!(r, Ok(None)) { Err("That code doesn't open what's synced. Check it and try again".into()) } else { r };
            AccountDone::Pulled(s, r)
        }
        Err(e) => AccountDone::Pulled(s, Err(e)),
    });
}

/// A renewed session is kept (only while still signed in as the same account).
fn keep_session(s: crate::account::Session) {
    ACCOUNT.with(|a| {
        let mut a = a.borrow_mut();
        if a.session.as_ref().is_some_and(|old| old.user == s.user && *old != s) { crate::account::save(&s); a.session = Some(s); }
    });
}

fn account_take(done: AccountDone) {
    use crate::account as acc;
    match done {
        AccountDone::Sent(Ok(())) => account_set(|a| a.stage = "code"),
        AccountDone::Sent(Err(e)) => account_set(|a| { a.stage = ""; a.error = e; }),
        AccountDone::Signed(Ok(s)) => {
            acc::save(&s);
            account_set(|a| { a.session = Some(s); a.stage = ""; a.error.clear(); });
            card_fetch();
            sync_start();
        }
        AccountDone::Signed(Err(e)) => account_set(|a| { a.stage = "code"; a.error = e; }),
        AccountDone::Card(s, r) => {
            keep_session(s);
            match r { Ok(card) => account_set(|a| a.card = card), Err(e) => account_set(|a| a.sync_error = e) }
        }
        AccountDone::Pulled(s, Err(e)) => { keep_session(s); account_set(|a| { a.busy = false; a.sync_error = e; }) }
        AccountDone::Pulled(s, Ok(None)) => { keep_session(s); account_set(|a| { a.busy = false; a.locked = true; a.code = None; }) }
        AccountDone::Pulled(s, Ok(Some(acc::Synced { docs: remote, code, new_code }))) => {
            keep_session(s.clone());
            // Signed out while it was out.
            if ACCOUNT.with(|a| a.borrow().session.is_none()) { return account_set(|a| a.busy = false) }
            let doc = |k: &str| remote.iter().find(|(n, _)| n == k).map(|(_, d)| d.clone()).unwrap_or(serde_json::Value::Array(vec![]));
            account_set(|a| { a.locked = false; a.code = crate::vault::load(&s.user); });
            let mut base = acc::load_base();
            // With another code it isn't what this computer last synced with: joined, nothing here deleted for it.
            if new_code { base.retain(|k, _| k == "ext_dismissed") }
            // A kind the cloud has no copy of (never pushed, or wiped) merges as a first sync: nothing here is deleted for it.
            let last = base.clone();
            let b = |k: &str| if remote.iter().any(|(n, _)| n == k) { last.get(k).cloned().unwrap_or_default() } else { Default::default() };
            let history = wins::history();
            let visits = acc::merge3(&b("history"), &history.borrow().visits, &acc::history_of(&doc("history")), |v| v.url.clone(), acc::join_visit);
            history.borrow_mut().replace(visits);
            let visits = history.borrow().visits.clone();
            let marks = acc::merge3(&b("bookmarks"), &store::load_bookmarks(), &acc::marks_of(&doc("bookmarks")), |m| m.url.clone(), |l, _| l.clone());
            store::save_bookmarks(&marks);
            let folders = acc::merge3(&b("folders"), &store::load_folders(), &acc::strings_of(&doc("folders")), |f| f.clone(), |l, _| l.clone());
            store::save_folders(&folders);
            tell_bookmarks();
            // Extensions are offered, never added unasked: the cloud keeps every computer's until one is dismissed.
            // shortcut: removing an extension here leaves it in the cloud list, offered elsewhere until dismissed there.
            let dismissed = b("ext_dismissed");
            let local = acc::store_exts();
            let mut exts = local.clone();
            for e in acc::exts_of(&doc("extensions")) { if !exts.iter().any(|x| x.0 == e.0) && !dismissed.contains(&e.0) { exts.push(e) } }
            let offers: Vec<_> = exts.iter().filter(|e| !local.iter().any(|l| l.0 == e.0)).cloned().collect();
            account_set(|a| a.offers = offers);
            base.insert("history".into(), visits.iter().map(|v| v.url.clone()).collect());
            base.insert("bookmarks".into(), marks.iter().map(|m| m.url.clone()).collect());
            base.insert("folders".into(), folders.iter().cloned().collect());
            // The settings that follow the person, and the ones another computer changed taken by every window here.
            let set = acc::join_settings(&b("settings"), setting, &doc("settings"));
            let changed: Vec<_> = set.iter().filter(|(k, v)| setting(k) != *v).collect();
            for (k, v) in &changed { save_setting(k, v) }
            if !changed.is_empty() { let all = prefs_value(); for w in wins::all() { w.tell("prefs_now", all.clone()) } }
            base.insert("settings".into(), set.iter().map(|(k, v)| format!("{k}={v}")).collect());
            let me = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".into());
            let tabs = acc::tabs_doc(&doc("tabs"), &me, &store::load_session(), now_secs());
            let others = Value::from_json(&acc::other_tabs(&tabs, &me).to_string()).unwrap_or_default();
            for w in wins::all().iter().filter(|w| !w.private) { w.tell("other_tabs", others.clone()) }
            // The spaces, by name, in every window; a deleted one's tabs go to the one before it.
            let windows: Vec<_> = wins::all().into_iter().filter(|w| !w.private).collect();
            let here = windows.first().map_or_else(store::load_spaces, |w| w.model.borrow().spaces.clone());
            let (renamed, gone, new) = acc::space_changes(&b("spaces"), &here, &acc::spaces_of(&doc("spaces")));
            for w in &windows {
                let mut m = w.model.borrow_mut();
                for (i, name) in &renamed { m.edit_space(*i, Some(name), None, None) }
                for (name, icon, color) in &new {
                    m.add_space(name);
                    let last = m.spaces.len() - 1;
                    m.edit_space(last, None, Some(icon), Some(*color));
                }
                for i in gone.iter().rev() { m.delete_space(*i) }
            }
            let spaces = windows.first().map_or(here, |w| w.model.borrow().spaces.clone());
            base.insert("spaces".into(), spaces.iter().map(|s| s.0.clone()).collect());
            let mut docs = vec![
                ("spaces".to_string(), acc::spaces_doc(&spaces)),
                ("settings".to_string(), serde_json::Value::Object(set.into_iter().map(|(k, v)| (k.to_string(), v.into())).collect())),
                ("tabs".to_string(), tabs),
                ("history".to_string(), acc::history_doc(&visits)),
                ("bookmarks".to_string(), acc::marks_doc(&marks)),
                ("folders".to_string(), serde_json::json!(folders)),
                ("extensions".to_string(), acc::exts_doc(&exts)),
            ];
            if setting("sync_passwords") == "1" {
                let vault = wins::vault();
                let mut vault = vault.borrow_mut();
                // None here at all (a file Windows couldn't open, too) isn't every one deleted.
                let known = if vault.logins.is_empty() { Default::default() } else { b("passwords") };
                let logins = acc::join_logins(&known, &vault.logins, &acc::logins_of(&doc("passwords")));
                if logins != vault.logins { vault.logins = logins; vault.save() }
                base.insert("passwords".into(), vault.logins.iter().map(acc::login_key).collect());
                docs.push(("passwords".into(), acc::logins_doc(&vault.logins)));
            }
            account_job(move || { let r = acc::push(&s, &code, &docs); AccountDone::Pushed(s, r, base) });
        }
        AccountDone::Pushed(s, r, base) => {
            keep_session(s);
            match r {
                Ok(()) => { acc::save_base(&base); account_set(|a| { a.busy = false; a.at = now_secs(); }) }
                Err(e) => account_set(|a| { a.busy = false; a.sync_error = e; }),
            }
        }
    }
}
