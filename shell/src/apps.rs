//! Links meant for another app (`mailto:`, `claude:`, `zoommtg:`): which app Windows opens them with, and handing them
//! over. Any page can ask, and an app may act on what the link says, so the person is asked first (web.rs `app_link`).
use windows::core::{w, HSTRING, PCWSTR, PWSTR};

/// Schemes the browser shows itself, and those that are local files, code or ways into Windows, not an app.
const NEVER: &[&str] = &[
    "about", "afp", "blob", "data", "devtools", "disk", "disks", "edge", "file", "filesystem", "ftp", "hcp", "http", "https", "jar", "javascript", "mhtml", "mk",
    "ms-appinstaller", "ms-help", "ms-msdt", "ms-officecmd", "nntp", "perseus", "res", "search", "search-ms", "shell", "smb", "vbscript", "view-source", "ws", "wss",
];

/// The scheme of `url`, if it may be another app's.
fn scheme(url: &str) -> Option<String> {
    // Longer is no link anyone meant; Chrome stops there too.
    let (s, _) = url.split_once(':').filter(|_| url.len() <= 2048)?;
    let valid = s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    let s = s.to_ascii_lowercase();
    (valid && !s.starts_with("chrome") && !NEVER.contains(&s.as_str())).then_some(s)
}

/// The app Windows opens `url` with, by name (its scheme when it has none); None when that's the browser's or no one's.
pub fn opens(url: &str) -> Option<String> {
    use windows::Win32::UI::Shell::{AssocQueryStringW, ASSOCF_IS_PROTOCOL, ASSOCSTR, ASSOCSTR_FRIENDLYAPPNAME, ASSOCSTR_PROGID};
    let scheme = scheme(url)?;
    let of = |what: ASSOCSTR| {
        let (mut buf, mut n) = ([0u16; 512], 512u32);
        unsafe { AssocQueryStringW(ASSOCF_IS_PROTOCOL, what, &HSTRING::from(&scheme), PCWSTR::null(), Some(PWSTR(buf.as_mut_ptr())), &mut n) }.ok().ok()?;
        Some(String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1).min(512)])).filter(|s| !s.is_empty())
    };
    of(ASSOCSTR_FRIENDLYAPPNAME).or_else(|| of(ASSOCSTR_PROGID).map(|_| scheme.clone()))
}

/// `url` with what could end its place in the app's command line (quotes, spaces) percent-encoded, as Chrome does.
fn escaped(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for b in url.bytes() {
        if b.is_ascii_alphanumeric() || b"!#$%&'()*+,-./:;=?@[]_~".contains(&b) { out.push(b as char) } else { out += &format!("%{b:02X}") }
    }
    out
}

/// Hands `url` to its app, off this thread: Windows may take a while to start it.
pub fn open(url: String) {
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = ShellExecuteW(None, w!("open"), &HSTRING::from(escaped(&url)), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        if r.0 as isize <= 32 { eprintln!("could not hand a link to its app: {}", r.0 as isize) }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_apps_links_are_handed_over_and_whole() {
        assert_eq!(scheme("Claude://login/google-auth?code=1").as_deref(), Some("claude"));
        assert_eq!(scheme("mailto:a@b.c").as_deref(), Some("mailto"));
        for url in ["https://a.com", "JavaScript:alert(1)", "file:///c:/x", "search-ms:query=x", "chrome-extension://x", "no scheme: x", "nothing"] {
            assert_eq!(scheme(url), None, "{url}");
        }
        assert_eq!(opens("perseus-no-such-app:x"), None);
        assert_eq!(escaped("x:a\" --run \\b?c=%20&d"), "x:a%22%20--run%20%5Cb?c=%20&d");
    }
}
