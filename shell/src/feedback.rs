//! Send feedback (features/feedback): Ask mails it to its team from its server; Perseus has none, so it goes where open
//! source browsers take theirs, an issue on the project's GitHub, opened in a tab with the words, the kind and (for a
//! bug) this device's details already in it, for the person to send as they are.

/// Where issues go (`updates::REPO`'s).
const ISSUES: &str = "https://github.com/GabrielSantos23/Perseu-Browser-GPUI/issues/new";

pub const KINDS: &[(&str, &str, &str)] = &[("bug", "Bug", "bug"), ("idea", "Idea", "lightbulb"), ("other", "Other", "message-circle")];

pub fn placeholder(kind: &str) -> &'static str {
    match kind {
        "idea" => "What would make Perseus better?",
        "other" => "What's on your mind?",
        _ => "What happened, and what did you expect?",
    }
}

/// The new issue's address: its title from the message's first line, its label from the kind, and for a bug the
/// browser's and this device's details under the message.
pub fn issue_url(kind: &str, message: &str, details: &str) -> String {
    let first = message.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Feedback");
    let mut title: String = first.chars().take(72).collect();
    if title.len() < first.len() {
        title.push('…');
    }
    let label = match kind {
        "bug" => "bug",
        "idea" => "enhancement",
        _ => "feedback",
    };
    let mut body = message.trim().to_string();
    if kind == "bug" {
        body.push_str("\n\n---\n");
        body.push_str(details);
    }
    let enc = crate::search::urlencode;
    format!("{ISSUES}?title={}&labels={}&body={}", enc(&title), enc(label), enc(&body))
}

/// What a bug report carries: the browser's version and engine, Windows, the processor and the memory. No addresses,
/// nothing from the profile.
pub fn details() -> String {
    let mut lines = vec![
        format!("Perseus: {} ({})", crate::updates::VERSION, build()),
        format!("Chromium: {}", chromium()),
        format!("OS: {}", os()),
    ];
    if let Ok(cpu) = std::env::var("PROCESSOR_IDENTIFIER") {
        let cores = std::env::var("NUMBER_OF_PROCESSORS").unwrap_or_default();
        lines.push(format!("Processor: {cpu}, {cores} threads"));
    }
    if let Some(gb) = memory_gb() {
        lines.push(format!("Memory: {gb:.0} GB"));
    }
    lines.join("\n")
}

/// The engine pages run on.
pub fn chromium() -> String {
    use cef::sys::{CHROME_VERSION_BUILD, CHROME_VERSION_MAJOR, CHROME_VERSION_MINOR, CHROME_VERSION_PATCH};
    format!("{CHROME_VERSION_MAJOR}.{CHROME_VERSION_MINOR}.{CHROME_VERSION_BUILD}.{CHROME_VERSION_PATCH}")
}

/// Which build this is: a release's, or one from a checkout.
pub fn build() -> String {
    let kind = if cfg!(debug_assertions) { "Development build" } else { "Official build" };
    format!("{kind} · {}", std::env::consts::ARCH)
}

/// The commit this was built from (build.rs).
pub fn commit() -> &'static str { env!("PERSEUS_COMMIT") }

/// "Windows 11 24H2 (26100)", from the registry: without a manifest Windows reports itself as 8 to anything that asks.
pub fn os() -> String {
    #[cfg(windows)]
    {
        let read = |name: &str| -> Option<String> {
            use windows::core::HSTRING;
            use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
            let mut buf = [0u16; 128];
            let mut len = (buf.len() * 2) as u32;
            let key = HSTRING::from(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
            let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
            ok.is_ok().then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
        };
        let build = read("CurrentBuild").unwrap_or_default();
        // Windows 11 still names itself 10 in ProductName; its builds start at 22000.
        let name = if build.parse::<u32>().is_ok_and(|b| b >= 22000) { "Windows 11" } else { "Windows 10" };
        return match read("DisplayVersion") {
            Some(v) => format!("{name} {v} ({build})"),
            None => format!("{name} ({build})"),
        };
    }
    #[allow(unreachable_code)]
    std::env::consts::OS.to_string()
}

fn memory_gb() -> Option<f64> {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        return unsafe { GlobalMemoryStatusEx(&mut m) }.ok().map(|_| m.ullTotalPhys as f64 / (1u64 << 30) as f64);
    }
    #[allow(unreachable_code)]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_issue_carries_the_words_and_only_a_bug_the_details() {
        let bug = issue_url("bug", "\n  Tabs vanish\nafter a restart", "OS: Windows");
        assert!(bug.starts_with(ISSUES));
        assert!(bug.contains("title=Tabs+vanish&labels=bug&body="), "{bug}");
        assert!(bug.contains("OS%3A+Windows"), "{bug}");
        let idea = issue_url("idea", "Dark mode for PDFs", "OS: Windows");
        assert!(idea.contains("labels=enhancement") && !idea.contains("Windows"), "{idea}");
        let long = issue_url("other", &"a".repeat(100), "");
        assert!(long.contains(&format!("title={}%E2%80%A6", "a".repeat(72))), "{long}");
    }

    #[test]
    fn details_name_the_browser_and_the_system() {
        let d = details();
        assert!(d.contains(crate::updates::VERSION) && d.contains("Chromium: ") && d.contains("OS: Windows"), "{d}");
    }
}
