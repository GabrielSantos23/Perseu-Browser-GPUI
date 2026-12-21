//! What Perseus sends about itself, only when asked to (Settings › Privacy › Help improve Perseus; setup asks, and
//! one dialog asks who set up before it existed), never from a private window or with `DO_NOT_TRACK=1`, and nothing
//! at all from a build made without the keys: the release workflow passes the PostHog project of xtask/telemetry.json
//! (`ORBIT_POSTHOG_KEY`, `ORBIT_POSTHOG_HOST`, as the gpui build's app/src/telemetry.rs has them) and the secret
//! `PERSEUS_CRASH_URL`. Keep website/src/i18n's privacy page true to this.
//!
//! - Crash reports (`telemetry_crashes`): Chromium's own (Crashpad, `crash_reporter.cfg` beside the exe, read as the
//!   next run starts) and this program's panics, as where in the code only: a panic's message can quote what it
//!   was working on (an address), so it never goes.
//! - Anonymous usage (`telemetry_usage`): a random ID made here, the version and Windows; once a day that it was
//!   used; how many times each command and setting was used (names, never what was typed or visited); how long the
//!   window took to show, how much memory the browser holds, what an update did, and the interface's script errors.
//! - Feedback and the one-question survey: only what the person writes and sends.
//!
//! Sent to PostHog's capture API every 15 minutes and as the browser quits, without person profiles or GeoIP.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

/// PostHog's project key. Not a secret: it can only send events.
const KEY: Option<&str> = option_env!("ORBIT_POSTHOG_KEY");
const HOST: Option<&str> = option_env!("ORBIT_POSTHOG_HOST");
const CRASH_URL: Option<&str> = option_env!("PERSEUS_CRASH_URL");
const VERSION: &str = env!("CARGO_PKG_VERSION");

static EVENTS: Mutex<Vec<Value>> = Mutex::new(Vec::new());
static COUNTS: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());

fn setting(key: &str) -> String { crate::zgx_host::setting(key) }

/// Whether this build can send anything (its keys were there when it was built).
pub fn ready() -> bool { KEY.is_some_and(|k| !k.trim().is_empty()) && !crate::store::private() && !do_not_track() }
fn do_not_track() -> bool { std::env::var("DO_NOT_TRACK").is_ok_and(|v| v == "1") }
pub fn usage_on() -> bool { ready() && setting("telemetry_usage") == "1" }
pub fn crashes_on() -> bool { !crate::store::private() && !do_not_track() && setting("telemetry_crashes") == "1" }

/// An event with what it says (`props`), when usage is shared.
pub fn event(name: &str, props: Value) {
    if usage_on() {
        let mut q = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
        // Never more than a day's worth waiting, if sending keeps failing.
        if q.len() < 500 {
            q.push(json!({ "event": name, "properties": props, "timestamp": now_iso() }));
        }
    }
}

/// One more use of something (a command, a setting): sent as counts, not one event each.
pub fn count(name: &str) {
    if usage_on() {
        *COUNTS.lock().unwrap_or_else(|e| e.into_inner()).entry(name.chars().take(60).collect()).or_default() += 1;
    }
}

/// A setting changed: its name, and its value when that is a short word (on/off, a theme), never a path or a list.
pub fn setting_changed(key: &str, value: &str) {
    let short = value.len() <= 16 && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    count(&if short { format!("setting:{key}={value}") } else { format!("setting:{key}") });
}

/// Something the person wrote and chose to send (Send feedback, the survey): sent whatever the usage setting.
pub fn feedback(kind: &str, text: &str, details: &str) {
    if !ready() {
        return;
    }
    let one = json!({ "event": "feedback", "properties": { "kind": kind, "text": text.chars().take(4000).collect::<String>(), "details": details }, "timestamp": now_iso() });
    std::thread::spawn(move || { let _ = send(vec![one]); });
}

/// An interface script's error (`host.on_error`): its first line, addresses taken out.
pub fn script_error(message: &str) {
    count(&format!("script_error:{}", scrub(message.lines().next().unwrap_or(""))));
}

/// Words that hold an address (`://`) or a file path become `<url>` / `<path>`.
fn scrub(s: &str) -> String {
    s.split(' ')
        .map(|w| if w.contains("://") { "<url>" } else if w.contains(":\\") || w.contains(":/") && w.len() > 3 && w.as_bytes()[1] == b':' { "<path>" } else { w })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect()
}

/// At start, in the browser process (main.rs): the panic hook, Chromium's crash reporting for the next run, the
/// health of this start (an update that came, the interface it put in place), and the thread that sends.
pub fn start(ui_unnested: bool) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if crashes_on() && ready() {
            let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
            let one = json!({ "event": "crash", "properties": { "kind": "panic", "place": place, "thread": std::thread::current().name().unwrap_or("") }, "timestamp": now_iso() });
            let _ = send(vec![one]);
        }
        previous(info);
    }));
    crash_reporter();
    let last = crate::store::read_pref("telemetry_version.txt");
    if last.trim() != VERSION {
        if !last.trim().is_empty() {
            event("updated", json!({ "from": last.trim(), "to": VERSION, "ui_was_nested": ui_unnested }));
        }
        crate::store::write_pref("telemetry_version.txt", VERSION);
    }
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(60));
        flush();
        std::thread::sleep(Duration::from_secs(14 * 60));
    });
}

/// The window has shown: how long that took from the process's start.
pub fn shown() {
    if let Some(ms) = since_start_ms() {
        event("started", json!({ "ms": ms, "gpus": gpus() }));
    }
}

/// The GPUs, in DXGI's low-power order (zgx-gpu's), each with how many displays hang on it: the interface draws on the
/// first that has one (zgx-gpu `display_adapter_ids`), so a report of it drawing on the wrong GPU can be read here.
fn gpus() -> Vec<serde_json::Value> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, IDXGIAdapter1, IDXGIFactory6, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE_MINIMUM_POWER};
    let mut out = Vec::new();
    // SAFETY: plain DXGI queries on a factory made here.
    unsafe {
        let Ok(factory) = CreateDXGIFactory2::<IDXGIFactory6>(DXGI_CREATE_FACTORY_FLAGS(0)) else { return out };
        for index in 0..8 {
            let Ok(adapter) = factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(index, DXGI_GPU_PREFERENCE_MINIMUM_POWER) else { break };
            let Ok(d) = adapter.GetDesc1() else { continue };
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let displays = (0..).take_while(|&i| adapter.EnumOutputs(i).is_ok()).count();
            let name = String::from_utf16_lossy(&d.Description).trim_end_matches('\0').to_string();
            out.push(json!({ "name": name, "vendor": format!("{:04x}", d.VendorId), "vram_mb": d.DedicatedVideoMemory / 1_048_576, "displays": displays }));
        }
    }
    out
}

/// As the browser quits: what's waiting goes now.
pub fn quit() { flush(); }

/// The survey's turn: on the 14th day Perseus was used, once.
pub fn survey_due() -> bool { ready() && days_used() >= 14 && setting("survey_done") != "1" }

fn days_used() -> u32 { crate::store::read_pref("telemetry_days.txt").lines().nth(1).and_then(|n| n.trim().parse().ok()).unwrap_or(0) }

/// Once a day: that it was used. Its file holds the last day and how many days so far.
fn daily() {
    let today = (now_secs() / 86_400).to_string();
    let file = crate::store::read_pref("telemetry_days.txt");
    if file.lines().next() == Some(today.as_str()) {
        return;
    }
    crate::store::write_pref("telemetry_days.txt", &format!("{today}\n{}", days_used() + 1));
    event("active", json!({}));
}

fn flush() {
    if !usage_on() {
        // Turned off: what was waiting is dropped, not sent later.
        EVENTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        COUNTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        return;
    }
    daily();
    let (mb, processes) = memory();
    event("memory", json!({ "mb": mb, "processes": processes }));
    let counts = std::mem::take(&mut *COUNTS.lock().unwrap_or_else(|e| e.into_inner()));
    if !counts.is_empty() {
        event("usage", json!({ "counts": counts }));
    }
    let batch = std::mem::take(&mut *EVENTS.lock().unwrap_or_else(|e| e.into_inner()));
    if !batch.is_empty() && send(batch.clone()).is_err() {
        let mut q = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
        let room = 500usize.saturating_sub(q.len());
        q.extend(batch.into_iter().take(room));
    }
}

/// Posts events to PostHog with what every one carries.
fn send(events: Vec<Value>) -> Result<(), String> {
    let Some(key) = KEY.map(str::trim).filter(|k| !k.is_empty()) else { return Ok(()) };
    let id = install_id();
    let batch: Vec<Value> = events
        .into_iter()
        .map(|mut e| {
            if let Some(p) = e.get_mut("properties").and_then(|p| p.as_object_mut()) {
                p.insert("version".into(), json!(VERSION));
                p.insert("os".into(), json!(crate::feedback::os()));
                p.insert("$process_person_profile".into(), json!(false));
                p.insert("$geoip_disable".into(), json!(true));
                p.insert("$lib".into(), json!("perseus"));
            }
            e["distinct_id"] = json!(id);
            e
        })
        .collect();
    let url = format!("{}/batch/", HOST.unwrap_or("https://eu.i.posthog.com").trim_end_matches('/'));
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .build()
        .post(&url)
        .set("Content-Type", "application/json")
        .send_string(&json!({ "api_key": key, "batch": batch }).to_string())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// This install's random ID, made once and kept in the profile: nothing about the person or the computer.
fn install_id() -> String {
    let kept = crate::store::read_pref("telemetry_id.txt");
    if kept.trim().len() == 32 {
        return kept.trim().to_string();
    }
    let mut bytes = [0u8; 16];
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
        let _ = BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG);
    }
    let id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    crate::store::write_pref("telemetry_id.txt", &id);
    id
}

/// Chromium's crash reports: `crash_reporter.cfg` beside the exe sends them to `PERSEUS_CRASH_URL` (Sentry's
/// minidump endpoint). Chromium reads it as a run starts, so a change counts from the next one. A folder that can't
/// be written (the Store's) keeps none.
fn crash_reporter() {
    let Some(file) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("crash_reporter.cfg"))) else { return };
    match CRASH_URL.filter(|u| !u.is_empty() && crashes_on()) {
        Some(url) => {
            let body = format!(
                "[Config]\r\nProductName=Perseus\r\nProductVersion={VERSION}\r\nAppName=Perseus\r\nServerURL={url}\r\nRateLimitEnabled=true\r\nMaxUploadsPerDay=5\r\nMaxDatabaseSizeInMb=20\r\nMaxDatabaseAgeInDays=5\r\n"
            );
            if std::fs::read_to_string(&file).ok().as_deref() != Some(body.as_str()) {
                let _ = std::fs::write(&file, body);
            }
        }
        None => {
            if file.exists() {
                let _ = std::fs::remove_file(&file);
            }
        }
    }
}

/// The memory the browser and its own processes (pages, GPU, extensions) hold, in MB, and how many there are.
fn memory() -> (u64, u32) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
        let me = std::process::id();
        let mut pids = vec![me];
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap, &mut e).is_ok();
            while ok {
                if e.th32ParentProcessID == me {
                    pids.push(e.th32ProcessID);
                }
                ok = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        let mut bytes = 0u64;
        for pid in &pids { bytes += process_memory(*pid) }
        return (bytes / (1024 * 1024), pids.len() as u32);
    }
    #[allow(unreachable_code)]
    (0, 1)
}

/// What process `pid` holds in memory, in bytes; 0 when it's gone.
pub fn process_memory(pid: u32) -> u64 {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0 };
        let mut c = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
        let read = GetProcessMemoryInfo(h, &mut c, c.cb).is_ok();
        let _ = CloseHandle(h);
        if read { c.WorkingSetSize as u64 } else { 0 }
    }
}

fn since_start_ms() -> Option<u64> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let (mut created, mut a, mut b, mut c) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        GetProcessTimes(GetCurrentProcess(), &mut created, &mut a, &mut b, &mut c).ok()?;
        // FILETIME: 100 ns since 1601; the Unix epoch is 11 644 473 600 s later.
        let at = ((created.dwHighDateTime as u64) << 32 | created.dwLowDateTime as u64) / 10_000;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64 + 11_644_473_600_000;
        return now.checked_sub(at);
    }
    #[allow(unreachable_code)]
    None
}

fn now_secs() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

/// ISO 8601 in UTC, as PostHog reads it.
fn now_iso() -> String {
    let s = now_secs();
    let (days, rem) = (s / 86_400, s % 86_400);
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem / 60 % 60, rem % 60)
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses_and_paths_are_taken_out() {
        assert_eq!(super::scrub("failed at https://bank.example/x?id=1 now"), "failed at <url> now");
        assert_eq!(super::scrub(r"no C:\Users\ana\file.txt here"), "no <path> here");
        assert_eq!(super::scrub("index out of bounds: the len is 3"), "index out of bounds: the len is 3");
    }

    #[test]
    fn dates_are_iso() {
        let s = super::now_iso();
        assert_eq!(s.len(), 20);
        assert!(s.starts_with("20") && s.ends_with('Z') && &s[10..11] == "T", "{s}");
    }


    #[test]
    fn gpus_have_names() {
        let gpus = super::gpus();
        println!("{gpus:?}");
        assert!(gpus.iter().all(|g| g["name"].as_str().is_some_and(|n| !n.is_empty() && !n.contains('\0'))));
    }
}
