//! Links from other apps while Perseus is open. Windows starts Perseus again with the link (`"perseus-shell.exe" "%1"`);
//! that copy hands it to the open one over WM_COPYDATA, to a hidden window of this profile's (its title: the profile's
//! folder), and leaves. The open one keeps what it's handed in `INBOX` for the shell to open as Settings › General
//! says (zgx_host.rs).
use std::sync::Mutex;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, FindWindowW, RegisterClassW, SendMessageTimeoutW, ASFW_ANY, HWND_MESSAGE,
    SMTO_ABORTIFHUNG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COPYDATA, WNDCLASSW,
};

const CLASS: PCWSTR = w!("PerseusLinks");
/// Marks our WM_COPYDATA from anyone else's.
const TAG: usize = 0x5045_4C4B;
static INBOX: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn title() -> HSTRING { HSTRING::from(crate::store::profile().to_string_lossy().as_ref()) }

/// Hands `links` to a Perseus already open on this profile; false when none is.
pub fn forward(links: &[String]) -> bool {
    if links.is_empty() {
        return false;
    }
    let Ok(hwnd) = (unsafe { FindWindowW(CLASS, &title()) }) else { return false };
    if hwnd.0.is_null() {
        return false;
    }
    let body = links.join("\n");
    let data = COPYDATASTRUCT { dwData: TAG, cbData: body.len() as u32, lpData: body.as_ptr() as *mut _ };
    // The open one may bring its window to the front.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let mut out = 0usize;
    let ok = unsafe { SendMessageTimeoutW(hwnd, WM_COPYDATA, WPARAM(0), LPARAM(&data as *const _ as isize), SMTO_ABORTIFHUNG, 5000, Some(&mut out)) };
    ok.0 != 0
}

/// Opens the hidden window links are handed to (on the thread that pumps the window's messages).
pub fn listen() {
    if crate::store::private() {
        return;
    }
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class);
        let _ = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &title(), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(module.into()), None);
    }
}

/// Links to open as if another app had handed them over (the ones Perseus was started with).
pub fn hand(links: Vec<String>) {
    if !links.is_empty() {
        INBOX.lock().unwrap().extend(links);
    }
}

/// What other apps handed over since last asked.
pub fn take() -> Vec<String> { std::mem::take(&mut *INBOX.lock().unwrap()) }

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA {
        let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
        if data.dwData == TAG && !data.lpData.is_null() {
            let bytes = unsafe { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
            let links = crate::default_browser::links(String::from_utf8_lossy(bytes).lines().map(str::to_string));
            INBOX.lock().unwrap().extend(links);
            crate::web::wake_ui();
            return LRESULT(1);
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Where a link goes: the first rule whose site it's on (`link_rules`: "site=target" lines; a site takes its
/// subdomains), else Settings › General › Open in. "tab", "peek" or "space:<n>".
pub fn target(url: &str, rules: &str, otherwise: &str) -> String {
    for line in rules.lines() {
        let Some((site, to)) = line.split_once('=') else { continue };
        if matches(url, site) {
            return to.trim().to_string();
        }
    }
    otherwise.to_string()
}

/// Whether `url` is on `site` or one of its subdomains.
pub fn matches(url: &str, site: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or("").split(['/', '?', '#', ':']).next().unwrap_or("").to_lowercase();
    let site = site.trim().trim_start_matches("www.").to_lowercase();
    !site.is_empty() && (host == site || host.ends_with(&format!(".{site}")))
}

#[cfg(test)]
mod tests {
    use super::target;

    #[test]
    fn the_first_matching_site_decides() {
        let rules = "github.com=peek\nexample.org=space:2";
        assert_eq!(target("https://gist.github.com/x", rules, "tab"), "peek");
        assert_eq!(target("https://example.org/", rules, "tab"), "space:2");
        assert_eq!(target("https://notgithub.com/", rules, "tab"), "tab");
    }
}
