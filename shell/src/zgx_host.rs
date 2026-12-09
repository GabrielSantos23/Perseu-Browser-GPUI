//! The zgx shell (`perseus-shell --zgx`): the window and its interface drawn by zgx from the Luau in `ui/`, pages
//! drawn by CEF as in the egui shell (`web`). Phase 1 of docs/zgx-migration-plan.md: one tab, the bar, the page.
//! What phase 0 found (spikes/zgx-cef) is kept here: the page is a CEF child window of zgx's, which needs zgx's
//! redirection surface (`ZGX_REDIRECT`, zgx-desktop.patch), a nudge for zgx's loop, and a hook for presses in the page.
use crate::web::{self, Web};
use crate::store;
use eframe::egui::{pos2, Rect};
use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::atomic::{AtomicBool, AtomicIsize, Ordering}, time::Duration};
use windows::Win32::{Foundation::*, UI::HiDpi::GetDpiForWindow, UI::WindowsAndMessaging::*};
use zgx_desktop::{Application, Titlebar, WindowOptions};
use zgx_script::{ScriptHost, Value};

/// The bar over the page, in points (ui/app.luau `BAR`).
const BAR: f32 = 40.0;
/// The one tab of phase 1.
const TAB: u32 = 1;
/// The zgx window, once found (`find_window`).
static HWND_MAIN: AtomicIsize = AtomicIsize::new(0);
/// Whether the tab is still loading, for `--screenshot` to wait on.
static LOADING: AtomicBool = AtomicBool::new(true);

/// The scripts: `ui/` beside the program (a copied build), else the crate's own while it is developed.
fn ui_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("ui")));
    match beside {
        Some(dir) if dir.join("app.luau").is_file() => dir,
        _ => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui"),
    }
}

/// A setting as Settings saved it, else its default (settings.rs `DEFAULTS`).
fn setting(key: &str) -> String {
    let saved = store::load_settings().into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
    saved.or_else(|| crate::settings::DEFAULTS.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string())).unwrap_or_default()
}

/// `shot`: `--screenshot <file.png>`, the window's picture (page included) after about two seconds, then it closes.
pub fn run(url: String, shot: Option<String>) {
    // zgx-desktop.patch: the window keeps the surface Windows gives it, or CEF's child windows show nothing.
    std::env::set_var("ZGX_REDIRECT", "1");
    let script = ui_dir().join("app.luau");
    let font = zgx_gpu::text::FontData::new(include_bytes!("../assets/Geist-Regular.ttf").to_vec()).expect("Geist");
    let result = Application::new()
        .font(font)
        .window(WindowOptions {
            title: if crate::store::private() { "Perseus — Private".into() } else { "Perseus".into() },
            width: 1440.,
            height: 900.,
            min_size: Some((720., 480.)),
            // zgx draws Windows' caption buttons, with snap layouts; ui/app.luau leaves them room (`ui.window.controls`).
            titlebar: Titlebar::Inset,
            ..Default::default()
        })
        .run(move |cx| {
            let host = ScriptHost::new(&cx.ui.runtime, script.clone()).app_id("perseus");
            host.on_error(|m| eprintln!("ui: {m}"));
            host.window_chrome(cx.window_info.titlebar_area.clone(), cx.window_info.controls.clone());
            host.window_state(&cx.ui);
            host.window_size(cx.viewport.clone());
            host.window_maximized(cx.maximized.clone());

            // The page: CEF waits for the window, found once zgx has made it.
            let web: Rc<RefCell<Option<Web>>> = Rc::new(RefCell::new(None));
            let page = host.shared("page", Value::from_json(r#"{"url":"","title":"","loading":false,"back":false,"forward":false}"#).unwrap_or_default());
            let presses = host.shared("page_press", 0.0);
            for (name, go) in [("page_back", Web::back as fn(&Web, u32)), ("page_forward", Web::forward), ("page_reload", Web::reload), ("page_stop", Web::stop)] {
                let web = web.clone();
                host.action(name, move |_| if let Some(w) = web.borrow().as_ref() { go(w, TAB) });
            }
            let w = web.clone();
            host.action("page_open", move |v| {
                let typed = match &v { Value::Str(s) => s.to_string(), _ => return };
                if let Some(w) = w.borrow_mut().as_mut() {
                    w.open(TAB, &crate::search::to_url(&typed, &setting("search_engine")));
                }
            });
            let _ = host.reload();
            cx.tasks.spawn(host.watch(Duration::from_millis(250)));
            cx.render(host.view());

            let (window_for_shot, cx_tasks) = (cx.window.clone(), cx.tasks.clone());
            cx.tasks.spawn(async move {
                let parent = loop {
                    if let Some(h) = find_window() {
                        break h;
                    }
                    zgx::timer::sleep(Duration::from_millis(16)).await;
                };
                HWND_MAIN.store(parent.0 as isize, Ordering::Relaxed);
                nudge_loop(parent.0 as isize);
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
                *web.borrow_mut() = Some(Web::with_wake(Box::new(wake), Some(parent.0 as isize)));
                if let Some(w) = web.borrow_mut().as_mut() {
                    w.open(TAB, &url);
                }
                let (mut last, mut n) = (String::new(), 0.0);
                loop {
                    zgx::timer::sleep(Duration::from_millis(16)).await;
                    let mut guard = web.borrow_mut();
                    let Some(w) = guard.as_mut() else { continue };
                    // shortcut: one tab and no dialogs yet: new-tab links load here, permissions are refused, the rest
                    // waits for tabs and dialogs (phases 2-4).
                    for event in w.events() {
                        match event {
                            web::Event::OpenTab(u) | web::Event::OpenTabBehind(u) => w.open(TAB, &u),
                            web::Event::Permission { ticket, .. } => web::answer_permission(ticket, false),
                            _ => {}
                        }
                    }
                    // The page fills the client area under the bar.
                    let ppp = unsafe { GetDpiForWindow(parent) } as f32 / 96.0;
                    let mut rc = RECT::default();
                    unsafe { let _ = GetClientRect(parent, &mut rc); }
                    let card = Rect::from_min_max(pos2(0.0, BAR), pos2(rc.right as f32 / ppp, rc.bottom as f32 / ppp));
                    w.place(ppp, false, &[(TAB, card, 0.0, false)], &[]);
                    LOADING.store(w.read(TAB, |s| s.loading || s.url.is_empty()).unwrap_or(true), Ordering::Relaxed);
                    if let Some(json) = w.read(TAB, |s| serde_json::json!({"url": s.url, "title": s.title, "loading": s.loading, "back": s.back, "forward": s.forward}).to_string()) {
                        if json != last {
                            page.set(Value::from_json(&json).unwrap_or_default());
                            last = json;
                        }
                    }
                    // A press in the page (web.rs hooks CEF's thread: zgx never hears it) closes the shell's menus.
                    if web::take_page_press().is_some() {
                        n += 1.0;
                        presses.set(n.into());
                    }
                }
            });
        });
    if let Err(e) = result {
        eprintln!("{e}");
    }
}

/// This process's zgx window: its only visible top-level window of winit's class.
fn find_window() -> Option<HWND> {
    // shortcut: zgx 0.2.1 has no HWND accessor; ask upstream for one with the zgx-desktop.patch changes.
    let pid = std::process::id();
    let mut h = unsafe { FindWindowExW(None, None, windows::core::w!("Window Class"), None) }.ok()?;
    while !h.is_invalid() {
        let mut p = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
        if p == pid && unsafe { IsWindowVisible(h) }.as_bool() {
            return Some(h);
        }
        h = unsafe { FindWindowExW(None, Some(h), windows::core::w!("Window Class"), None) }.ok()?;
    }
    None
}

/// A frame for the zgx window, from any thread (CEF's callbacks).
fn wake() {
    let h = HWND_MAIN.load(Ordering::Relaxed);
    if h != 0 {
        unsafe { let _ = PostMessageW(Some(HWND(h as _)), WM_NULL, WPARAM(0), LPARAM(0)); }
    }
}

/// CEF's child window, on CEF's thread, ties its input queue to zgx's, and zgx's loop misses its own wake-ups (a
/// script's change waited for a window event): a message every frame wakes it.
/// shortcut: 60 wake-ups a second while idle; drop once zgx's loop wakes by itself with a CEF child (phase 0, item 3).
fn nudge_loop(main: isize) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(16));
        unsafe { let _ = PostMessageW(Some(HWND(main as _)), WM_NULL, WPARAM(0), LPARAM(0)); }
    });
}

/// The window's own pixels, CEF's child windows included (PrintWindow, full content), as a PNG at `path`.
fn save_shot(hwnd: HWND, path: &str) -> Result<(), String> {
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
    image::RgbaImage::from_raw(w as u32, h as u32, bgra).ok_or("bad size")?.save(path).map_err(|e| e.to_string())
}
