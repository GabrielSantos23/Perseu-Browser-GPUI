//! Phase 0 spike: is a CEF child window usable inside a zgx window, and do zgx menus show over it?
use std::{path::PathBuf, time::Duration};
use cef::*;
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
use windows::core::w;
use zgx_desktop::{Application, WindowOptions};
use zgx_script::ScriptHost;

const TITLE: &str = "zgx cef spike";
const BAR: i32 = 40;

fn boot_cef() {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = args::Args::new();
    let code = execute_process(Some(args.as_main_args()), None, std::ptr::null_mut());
    if code >= 0 {
        std::process::exit(code);
    }
    let root = std::env::temp_dir().join("zgx-cef-spike");
    let root = root.to_string_lossy();
    let settings = Settings { no_sandbox: 1, multi_threaded_message_loop: if std::env::var_os("SPIKE_CEF_SAME_THREAD").is_some() { 0 } else { 1 }, root_cache_path: root.as_ref().into(), cache_path: root.as_ref().into(), ..Default::default() };
    assert_eq!(initialize(Some(args.as_main_args()), Some(&settings), None, std::ptr::null_mut()), 1, "CEF did not start");
}

fn main() {
    let cef_on = std::env::var_os("SPIKE_NO_CEF").is_none();
    if cef_on { boot_cef(); }
    eprintln!("cef up ({cef_on}), opening window");
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui/app.luau");
    let result = Application::new()
        .window(WindowOptions { title: TITLE.into(), width: 1200., height: 800., ..Default::default() })
        .run(move |cx| {
            eprintln!("window up");
            let host = ScriptHost::new(&cx.ui.runtime, script.clone()).app_id("zgx-cef-spike").args(std::env::args().skip(1).collect::<Vec<_>>());
            host.on_error(|m| eprintln!("ui: {m}"));
            let _ = host.reload();
            cx.tasks.spawn(host.watch(Duration::from_millis(250)));
            cx.render(host.view());
            // CEF on this thread, pumped from zgx's loop: on a thread of its own its child window ties the two
            // threads' input queues, and zgx's loop stops waking for script changes (a menu waits for a focus change).
            if cef_on && std::env::var_os("SPIKE_CEF_SAME_THREAD").is_some() {
                cx.tasks.spawn(async {
                    loop {
                        do_message_loop_work();
                        zgx::timer::sleep(Duration::from_millis(8)).await;
                    }
                });
            }
            // A press in the page closes zgx's menus: the page is CEF's window, so zgx never hears the click.
            // The scripts close their menus as `page_press` counts up (ui/app.luau).
            let presses = host.shared("page_press", 0.0);
            cx.tasks.spawn(async move {
                let mut n = 0.0;
                loop {
                    zgx::timer::sleep(Duration::from_millis(16)).await;
                    if PAGE_PRESS.swap(false, std::sync::atomic::Ordering::Relaxed) {
                        n += 1.0;
                        presses.set(n.into());
                    }
                }
            });
            if cef_on { cx.tasks.spawn(async move {
                // shortcut: zgx 0.2.1 exposes no HWND, so it is found by title; a real host needs an accessor or subclass.
                let parent = loop {
                    let h = unsafe { FindWindowW(None, &windows::core::HSTRING::from(TITLE)) }.unwrap_or_default();
                    if !h.is_invalid() { break h; }
                    zgx::timer::sleep(Duration::from_millis(50)).await;
                };
                let mut rc = RECT::default();
                unsafe { let _ = GetClientRect(parent, &mut rc); }
                let info = WindowInfo { runtime_style: RuntimeStyle::ALLOY, ..Default::default() }
                    .set_as_child(sys::HWND(parent.0 as _), &Rect { x: 0, y: BAR, width: rc.right, height: rc.bottom - BAR });
                let url = std::env::args().skip(1).find(|a| a.starts_with("http")).unwrap_or_else(|| "https://example.com".into());
                browser_host_create_browser(Some(&info), None, Some(&url.as_str().into()), Some(&BrowserSettings::default()), None, None);
                // Phase 0 probe: where the menu's window (ZgxPopup) is, every 300 ms, while it should show.
                let main = parent.0 as isize;
                std::thread::spawn(move || probe(main));
                // CEF's child window, on CEF's thread, ties its input queue to ours and zgx's loop misses its own
                // wake-ups (a menu opened from a script waited for a focus change): a nudge every frame wakes it.
                if std::env::var_os("SPIKE_NO_NUDGE").is_none() {
                    std::thread::spawn(move || loop {
                        std::thread::sleep(Duration::from_millis(16));
                        unsafe { let _ = PostMessageW(Some(HWND(main as _)), WM_NULL, WPARAM(0), LPARAM(0)); }
                    });
                }
                // Keep the page filling the client area under the bar (Web::layout does this in the egui shell).
                loop {
                    zgx::timer::sleep(Duration::from_millis(100)).await;
                    unsafe {
                        let _ = GetClientRect(parent, &mut rc);
                        if let Ok(child) = FindWindowExW(Some(parent), None, w!("CefBrowserWindow"), None) {
                            hook_page_presses(GetWindowThreadProcessId(child, None));
                            let _ = SetWindowPos(child, None, 0, BAR, rc.right, (rc.bottom - BAR).max(0), SWP_NOZORDER | SWP_NOACTIVATE);
                        }
                    }
                }
            }); }
        });
    if let Err(e) = result {
        eprintln!("{e}");
    }
    if cef_on { shutdown(); }
}

/// Logs each ZgxPopup of this process: visible, cloaked, owner, and the windows just above it in the z-order.
fn probe(main: isize) {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    let pid = std::process::id();
    let class = |h: HWND| { let mut b = [0u16; 64]; let n = unsafe { GetClassNameW(h, &mut b) }; String::from_utf16_lossy(&b[..n as usize]) };
    let mut last = String::new();
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let mut line = String::new();
        let mut h = unsafe { GetTopWindow(None) }.unwrap_or_default();
        let mut i = 0;
        let mut order = Vec::new();
        while !h.is_invalid() {
            let mut p = 0u32;
            unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
            let visible = unsafe { IsWindowVisible(h) }.as_bool();
            if p == pid && visible { order.push(format!("#{i} {}{}", class(h), if h.0 as isize == main { "(MAIN)" } else { "" })); }
            if p == pid && class(h) == "ZgxPopup" && visible {
                let mut cloaked = 0u32;
                unsafe { let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4); }
                let owner = unsafe { GetWindow(h, GW_OWNER) }.map(|o| o.0 as isize).unwrap_or(0);
                let mut r = RECT::default();
                unsafe { let _ = GetWindowRect(h, &mut r); }
                line += &format!("popup #{i} cloaked={cloaked} owner_is_main={} rect={},{},{},{}; ", owner == main, r.left, r.top, r.right, r.bottom);
            }
            h = unsafe { GetWindow(h, GW_HWNDNEXT) }.unwrap_or_default();
            i += 1;
        }
        let fg = unsafe { GetForegroundWindow() };
        line += &format!("foreground={} visible order: {}", class(fg), order.join(" > "));
        if line != last { eprintln!("PROBE {line}"); last = line; }
    }
}

/// A press in the page since zgx last looked (egui shell: web.rs `page_mouse`).
static PAGE_PRESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "system" fn page_mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN) {
        PAGE_PRESS.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Once: a mouse hook on CEF's UI thread, where the page's windows live.
fn hook_page_presses(thread: u32) {
    static HOOKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if thread == 0 || HOOKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    unsafe { let _ = SetWindowsHookExW(WH_MOUSE, Some(page_mouse), None, thread); }
}
