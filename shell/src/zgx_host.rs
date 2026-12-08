//! The zgx shell (`perseus-shell --zgx`): the window and its interface drawn by zgx from the Luau in `ui/`, pages
//! drawn by CEF as in the egui shell (`web`). Phase 1 of docs/zgx-migration-plan.md: one tab, the bar, the page.
//! What phase 0 found (spikes/zgx-cef) is kept here: the page is a CEF child window of zgx's, which needs zgx's
//! redirection surface (`ZGX_REDIRECT`, zgx-desktop.patch), a nudge for zgx's loop, and a hook for presses in the page.
use crate::web::{self, Web};
use crate::store;
use eframe::egui::{pos2, Rect};
use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::atomic::{AtomicIsize, Ordering}, time::Duration};
use windows::Win32::{Foundation::*, UI::HiDpi::GetDpiForWindow, UI::WindowsAndMessaging::*};
use zgx_desktop::{Application, Titlebar, WindowOptions};
use zgx_script::{ScriptHost, Value};

/// The bar over the page, in points (ui/app.luau `BAR`).
const BAR: f32 = 40.0;
/// The one tab of phase 1.
const TAB: u32 = 1;
/// The zgx window, once found (`find_window`).
static HWND_MAIN: AtomicIsize = AtomicIsize::new(0);

/// The scripts: `ui/` beside the program (a copied build), else the crate's own while it is developed.
fn ui_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("ui")));
    match beside {
        Some(dir) if dir.join("app.luau").is_file() => dir,
        _ => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui"),
    }
}

pub fn run(url: String) {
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
            titlebar: Titlebar::Hidden,
            ..Default::default()
        })
        .run(move |cx| {
            let host = ScriptHost::new(&cx.ui.runtime, script.clone()).app_id("perseus");
            host.on_error(|m| eprintln!("ui: {m}"));
            let window = cx.window.clone();
            host.action("window_minimize", move |_| window.set_minimized(true));
            let (window, maximized) = (cx.window.clone(), cx.maximized.clone());
            host.action("window_toggle_maximize", move |_| window.set_maximized(!maximized.with_untracked(|m| *m)));
            let window = cx.window.clone();
            host.action("window_close", move |_| window.close());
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
                    let engine = store::load_settings().into_iter().find(|(k, _)| k == "search_engine").map(|(_, v)| v).unwrap_or_else(|| "google".into());
                    w.open(TAB, &crate::search::to_url(&typed, &engine));
                }
            });
            let _ = host.reload();
            cx.tasks.spawn(host.watch(Duration::from_millis(250)));
            cx.render(host.view());

            cx.tasks.spawn(async move {
                let parent = loop {
                    if let Some(h) = find_window() {
                        break h;
                    }
                    zgx::timer::sleep(Duration::from_millis(16)).await;
                };
                HWND_MAIN.store(parent.0 as isize, Ordering::Relaxed);
                nudge_loop(parent.0 as isize);
                *web.borrow_mut() = Some(Web::with_wake(Box::new(wake), Some(parent.0 as isize)));
                if let Some(w) = web.borrow_mut().as_mut() {
                    w.open(TAB, &url);
                }
                let (mut last, mut n) = (String::new(), 0.0);
                loop {
                    zgx::timer::sleep(Duration::from_millis(16)).await;
                    let mut guard = web.borrow_mut();
                    let Some(w) = guard.as_mut() else { continue };
                    let _ = w.events(); // shortcut: phase 1 has one tab and no dialogs; events matter from phase 2
                    // The page fills the client area under the bar.
                    let ppp = unsafe { GetDpiForWindow(parent) } as f32 / 96.0;
                    let mut rc = RECT::default();
                    unsafe { let _ = GetClientRect(parent, &mut rc); }
                    let card = Rect::from_min_max(pos2(0.0, BAR), pos2(rc.right as f32 / ppp, rc.bottom as f32 / ppp));
                    w.place(ppp, false, &[(TAB, card, 0.0, false)], &[]);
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
