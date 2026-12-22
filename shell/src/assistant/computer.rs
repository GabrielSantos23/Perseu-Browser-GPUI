//! Computer use (Settings › Assistant): the Windows apps that are open, their picture, and the mouse and keyboard in
//! them. Each app takes the person's word (tools.rs), and Esc stops it.
use super::*;
use windows::{core::BOOL, Win32::{Foundation::*, System::Threading::*, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

pub struct AppWindow { pub hwnd: isize, pub app: String, pub title: String }

/// Never used, whatever is allowed: typing in these is running commands, which has its own question.
const CLOSED: &[&str] = &["cmd", "powershell", "pwsh", "windowsterminal", "conhost", "wt", "regedit", "taskmgr", "mmc", "consent", "credentialuibroker"];
pub fn closed(app: &str) -> bool { CLOSED.contains(&app.to_lowercase().as_str()) }

fn window(h: HWND) -> Option<AppWindow> {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, &mut buf) } as usize;
    let title = String::from_utf16_lossy(&buf[..n]);
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let app = unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut len = buf.len() as u32;
        let got = QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), windows::core::PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(p);
        got.ok()?;
        PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])).file_stem()?.to_string_lossy().into_owned()
    };
    Some(AppWindow { hwnd: h.0 as isize, app, title })
}
pub fn front() -> Option<AppWindow> { window(unsafe { GetForegroundWindow() }).filter(|w| !w.title.is_empty()) }

/// The open windows a person would see, Perseus' own left out.
pub fn windows() -> Vec<AppWindow> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<AppWindow>) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        let tool = unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOOLWINDOW.0 != 0;
        if pid != std::process::id() && !tool && unsafe { IsWindowVisible(h) }.as_bool() {
            if let Some(w) = window(h).filter(|w| !w.title.is_empty() && w.title != "Program Manager") { out.push(w) }
        }
        true.into()
    }
    let mut out: Vec<AppWindow> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)) };
    out
}
/// The window of `app` (its name or part of its title), the frontmost.
pub fn find(app: &str) -> Result<AppWindow, String> {
    let low = app.to_lowercase();
    let all = windows();
    let at = all.iter().position(|w| w.app.to_lowercase() == low).or_else(|| all.iter().position(|w| w.title.to_lowercase().contains(&low)));
    at.and_then(|i| all.into_iter().nth(i)).ok_or_else(|| format!("No open window for {app}. Ask the user to open it, or see list_apps."))
}

/// The widest a picture goes to the model; clicks come back in its pixels.
const WIDE: u32 = 1280;
fn size(hwnd: isize) -> (i32, i32) { let mut r = RECT::default(); let _ = unsafe { GetClientRect(HWND(hwnd as _), &mut r) }; (r.right.max(1), r.bottom.max(1)) }
pub fn picture(w: &AppWindow) -> Result<Vec<u8>, String> {
    let h = HWND(w.hwnd as _);
    if unsafe { IsIconic(h) }.as_bool() { let _ = unsafe { ShowWindow(h, SW_RESTORE) }; std::thread::sleep(Duration::from_millis(400)) }
    let (wide, high, rgba) = crate::zgx_host::window_rgba(h)?;
    let img = image::RgbaImage::from_raw(wide, high, rgba).ok_or("no picture")?;
    let img = if wide > WIDE { image::imageops::resize(&img, WIDE, high * WIDE / wide, image::imageops::FilterType::Triangle) } else { img };
    let mut out = std::io::Cursor::new(vec![]);
    image::DynamicImage::ImageRgba8(img).to_rgb8().write_to(&mut out, image::ImageFormat::Jpeg).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Brings the window forward; an error when Windows doesn't let it, as what's typed would go elsewhere.
fn forward(w: &AppWindow) -> Result<(), String> {
    let h = HWND(w.hwnd as _);
    unsafe {
        if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); }
        if GetForegroundWindow() != h {
            // Windows gives the front only to who had the last input: an Alt of our own counts.
            send(&[key(VK_MENU, false), key(VK_MENU, true)]);
            let _ = SetForegroundWindow(h);
            std::thread::sleep(Duration::from_millis(250));
        }
        if GetForegroundWindow() != h { return Err(format!("Windows didn't bring {} forward. Ask the user to click it.", w.app)) }
    }
    Ok(())
}
fn send(all: &[INPUT]) { unsafe { SendInput(all, std::mem::size_of::<INPUT>() as i32) }; }
fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } }
}
pub fn click(w: &AppWindow, x: f64, y: f64, twice: bool) -> Result<(), String> {
    let (wide, high) = size(w.hwnd);
    let k = if wide as u32 > WIDE { wide as f64 / WIDE as f64 } else { 1.0 };
    let mut p = POINT { x: (x * k) as i32, y: (y * k) as i32 };
    if p.x < 0 || p.y < 0 || p.x >= wide || p.y >= high { return Err("That point is outside the window's picture".into()) }
    forward(w)?;
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(HWND(w.hwnd as _), &mut p);
        // Something of another app's over that point would take the click.
        let top = GetAncestor(WindowFromPoint(p), GA_ROOT);
        if top.0 as isize != w.hwnd { return Err("Another window covers that point".into()) }
        SetCursorPos(p.x, p.y).map_err(|e| e.to_string())?;
    }
    let press = |f| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, ..Default::default() } } };
    for _ in 0..if twice { 2 } else { 1 } { send(&[press(MOUSEEVENTF_LEFTDOWN), press(MOUSEEVENTF_LEFTUP)]) }
    Ok(())
}
pub fn type_text(w: &AppWindow, text: &str, stopped: impl Fn() -> bool) -> Result<(), String> {
    forward(w)?;
    for u in text.encode_utf16() {
        if stopped() { return Err(STOPPED.into()) }
        // The person may have gone to another window: the rest doesn't follow them there.
        if unsafe { GetForegroundWindow() }.0 as isize != w.hwnd { return Err("The window lost the front while typing".into()) }
        if u == 10 { send(&[key(VK_RETURN, false), key(VK_RETURN, true)]); continue }
        let c = |up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: u, dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
        send(&[c(false), c(true)]);
        std::thread::sleep(Duration::from_millis(4));
    }
    Ok(())
}
/// "ctrl+s", "enter", "f5"… The Windows key isn't among them: it leaves the app.
pub fn press(w: &AppWindow, keys: &str) -> Result<(), String> {
    let all = keys.split('+').map(|k| vk(k.trim())).collect::<Option<Vec<_>>>().ok_or_else(|| format!("No such key: {keys}"))?;
    forward(w)?;
    send(&all.iter().map(|k| key(*k, false)).chain(all.iter().rev().map(|k| key(*k, true))).collect::<Vec<_>>());
    Ok(())
}
fn vk(name: &str) -> Option<VIRTUAL_KEY> {
    let n = name.to_lowercase();
    Some(match n.as_str() {
        "ctrl" | "control" => VK_CONTROL, "shift" => VK_SHIFT, "alt" => VK_MENU, "enter" | "return" => VK_RETURN, "tab" => VK_TAB,
        "esc" | "escape" => VK_ESCAPE, "space" => VK_SPACE, "backspace" => VK_BACK, "delete" => VK_DELETE, "up" => VK_UP, "down" => VK_DOWN,
        "left" => VK_LEFT, "right" => VK_RIGHT, "home" => VK_HOME, "end" => VK_END, "pageup" => VK_PRIOR, "pagedown" => VK_NEXT,
        _ => match n.as_bytes() {
            [b] if b.is_ascii_alphanumeric() => VIRTUAL_KEY(b.to_ascii_uppercase() as u16),
            [b'f', d @ ..] => VIRTUAL_KEY(VK_F1.0 + std::str::from_utf8(d).ok()?.parse::<u16>().ok().filter(|d| (1..=12).contains(d))? - 1),
            _ => return None,
        },
    })
}
/// Whether Esc is down, wherever the keyboard is.
pub fn esc() -> bool { (unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) }) as u16 & 0x8000 != 0 }

#[test]
fn keys_by_name() {
    assert_eq!(vk("Ctrl"), Some(VK_CONTROL));
    assert_eq!(vk("s"), Some(VIRTUAL_KEY(b'S' as u16)));
    assert_eq!(vk("F5"), Some(VK_F5));
    assert_eq!(vk("f13"), None);
    assert_eq!(vk("win"), None);
    assert!(closed("PowerShell"));
}
