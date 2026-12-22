//! Updates from the GitHub releases (the gpui build's `updates.rs`, as Ask does them). A minute after starting, and
//! every six hours after, the latest release is looked up; if it is newer, its zip is downloaded and unpacked in the
//! temp folder, and the sidebar says so: a pill above its foot, a dot on Spaces and menu. It installs when the
//! browser quits; Restart quits now and starts the new version.

use sha2::{Digest as _, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;


/// Where releases are published (`.github/workflows/release.yml`).
const REPO: &str = "GabrielSantos23/Perseu-Browser-GPUI";
/// The release asset to install: `Perseus-<version>-windows-x64.zip`.
const ASSET_SUFFIX: &str = "-windows-x64.zip";
/// What the zip must hold: the browser, which releases ship as perseus.exe (the name the gpui build had, so its
/// updater starts this one).
const EXE: &str = "perseus.exe";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// An update unpacked and waiting for the browser to quit: its version and folder.
static STAGED: Mutex<Option<(String, PathBuf)>> = Mutex::new(None);
/// Held while a check runs, so the background one and one asked for never download into the same folder at once.
static CHECKING: Mutex<()> = Mutex::new(());
/// Restart was asked: start the new version once it's installed.
static RELAUNCH: AtomicBool = AtomicBool::new(false);
/// What a check is doing now, for About's row: its step ("" when none), and a download's bytes so far and in all.
static STATUS: Mutex<(String, u64, u64)> = Mutex::new((String::new(), 0, 0));
/// The last check's error, said plainly, and when it last ended (Unix seconds).
static LAST: Mutex<(String, u64)> = Mutex::new((String::new(), 0));

fn step(what: &str, done: u64, total: u64) { *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = (what.to_string(), done, total); }

/// What a check is doing: its step, and a download's bytes so far and in all (0 when not known).
pub fn status() -> (String, u64, u64) { STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone() }

/// The last check's error ("" when it went well) and when it ended (Unix seconds, 0 for never).
pub fn last() -> (String, u64) { LAST.lock().unwrap_or_else(|e| e.into_inner()).clone() }

/// A check's error as a person reads it.
fn plain(e: &str) -> String {
    let l = e.to_lowercase();
    if l.contains("dns") || l.contains("resolve") || l.contains("connect") || l.contains("network") { "Perseus couldn't reach GitHub. Check your connection.".into() }
    else if l.contains("timed out") || l.contains("timeout") { "GitHub took too long to answer.".into() }
    else if l.contains("403") || l.contains("429") || l.contains("rate") { "GitHub is limiting checks right now. Try again in a while.".into() }
    else if l.contains("sha-256") { "The download didn't match the release, so it wasn't installed. Try again in a while.".into() }
    else if l.contains("no windows zip") { "The newest release has no Windows download yet.".into() }
    else { format!("Something went wrong: {e}.") }
}

/// What a check asked for from the menu found, for the window to say (`take_said`).
static SAID: Mutex<Option<String>> = Mutex::new(None);
/// `--demo update`: an update that looks staged, for screenshots; nothing installs.
static PRETEND: Mutex<Option<String>> = Mutex::new(None);

/// `1.2.3` (or `v1.2.3`) as numbers, to compare.
fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse().ok();
    Some((next()?, next()?, next()?))
}

fn newer(version: &str, than: &str) -> bool { matches!((parse(version), parse(than)), (Some(a), Some(b)) if a > b) }

pub enum Found {
    UpToDate,
    Staged(String),
}

/// The release's version, Windows zip and that zip's SHA-256 (GitHub's own, taken as it was uploaded), when it is newer
/// than this build. The zip must come from this repository's own releases.
/// shortcut: the hash comes from GitHub too, so it catches a damaged or swapped download, not a release published by
/// someone who took over the repository; sign the zip with a key kept off GitHub for that.
fn newer_zip(release: &serde_json::Value) -> Result<Option<(String, String, String)>, String> {
    let tag = release["tag_name"].as_str().unwrap_or_default();
    if !newer(tag, VERSION) {
        return Ok(None);
    }
    let ours = format!("https://github.com/{REPO}/releases/download/");
    let asset = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(ASSET_SUFFIX)))
        .ok_or("the release has no Windows zip")?;
    let url = asset["browser_download_url"].as_str().filter(|url| url.starts_with(&ours)).ok_or("the release has no Windows zip")?;
    let sha = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).ok_or("the release's zip has no SHA-256")?;
    Ok(Some((tag.trim_start_matches('v').to_string(), url.to_string(), sha.to_string())))
}

/// Looks up the latest release and, if it is newer, downloads and unpacks it. Blocking: off the UI thread.
pub fn check() -> Result<Found, String> {
    let _checking = CHECKING.lock().unwrap_or_else(|e| e.into_inner());
    step("Looking for a newer version…", 0, 0);
    let out = check_inner();
    step("", 0, 0);
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = (out.as_ref().err().map(|e| plain(e)).unwrap_or_default(), at);
    out
}

fn check_inner() -> Result<Found, String> {
    FAILED.store(false, Ordering::Relaxed);
    // The Microsoft Store build is updated by the Store; its install folder can't be written.
    if crate::win::package_aumid().is_some() {
        return Ok(Found::UpToDate);
    }
    if let Some(v) = ready() {
        return Ok(Found::Staged(v));
    }
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).build();
    // Settings › About › Update channel: Beta takes the newest release, previews included; Stable only the latest.
    let beta = crate::store::load_settings().iter().any(|(k, v)| k == "update_channel" && v == "beta");
    let url = if beta { format!("https://api.github.com/repos/{REPO}/releases?per_page=1") } else { format!("https://api.github.com/repos/{REPO}/releases/latest") };
    let text = agent
        .get(&url)
        .set("User-Agent", "Perseus-updater")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let mut release: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if let Some(first) = release.as_array().and_then(|a| a.first()).cloned() { release = first }
    let Some((version, asset, sha)) = newer_zip(&release)? else { return Ok(Found::UpToDate) };
    let dir = root().join(&version);
    let unpacked = dir.join("files");
    // Downloaded by an earlier run that quit before it installed.
    if dir.join("ready").is_file() {
        return Ok(stage(version, &unpacked));
    }
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    let zip = dir.join("update.zip");
    let res = agent.get(&asset).set("User-Agent", "Perseus-updater").call().map_err(|e| e.to_string())?;
    let total: u64 = res.header("Content-Length").and_then(|n| n.parse().ok()).unwrap_or(0);
    let mut body = res.into_reader();
    let mut file = std::fs::File::create(&zip).map_err(|e| e.to_string())?;
    let what = format!("Downloading Perseus {version}");
    let (mut buf, mut done) = (vec![0u8; 64 * 1024], 0u64);
    let mut hash = Sha256::new();
    step(&what, 0, total);
    loop {
        let n = std::io::Read::read(&mut body, &mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break }
        std::io::Write::write_all(&mut file, &buf[..n]).map_err(|e| e.to_string())?;
        hash.update(&buf[..n]);
        done += n as u64;
        step(&what, done, total);
    }
    drop(file);
    // Before anything is unpacked: tar never reads a zip that isn't the release's.
    if !is_sha(hash, &sha) {
        let _ = std::fs::remove_file(&zip);
        return Err("the update's SHA-256 is not the release's".into());
    }
    step(&format!("Unpacking Perseus {version}…"), 0, 0);
    unzip(&zip, &unpacked)?;
    if !root_of(&unpacked).join(EXE).is_file() {
        return Err(format!("the update has no {EXE}"));
    }
    // Written last, so a download cut off halfway is never reused.
    std::fs::write(dir.join("ready"), "").map_err(|e| e.to_string())?;
    Ok(stage(version, &unpacked))
}

/// Whether what was hashed has this SHA-256, in hex.
fn is_sha(hash: Sha256, hex: &str) -> bool { hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>().eq_ignore_ascii_case(hex) }

/// The zip holds a `Perseus` folder; what is in it is the install.
fn root_of(unpacked: &Path) -> PathBuf {
    let root = unpacked.join("Perseus");
    if root.is_dir() { root } else { unpacked.to_path_buf() }
}

fn stage(version: String, unpacked: &Path) -> Found {
    *STAGED.lock().unwrap_or_else(|e| e.into_inner()) = Some((version.clone(), root_of(unpacked)));
    Found::Staged(version)
}

/// The version of the update waiting to install, if there is one.
pub fn ready() -> Option<String> {
    let staged = STAGED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(v, _)| v.clone());
    staged.or_else(|| PRETEND.lock().unwrap_or_else(|e| e.into_inner()).clone())
}

/// `--update-demo`: a check's steps played out with nothing fetched, for looking at About's row.
pub fn demo() {
    std::thread::spawn(|| {
        let _checking = CHECKING.lock().unwrap_or_else(|e| e.into_inner());
        step("Looking for a newer version…", 0, 0);
        std::thread::sleep(Duration::from_secs(4));
        let total = 98_400_000u64;
        for i in 0..=200u64 {
            step("Downloading Perseus 0.2.0", total * i / 200, total);
            std::thread::sleep(Duration::from_millis(60));
        }
        step("Unpacking Perseus 0.2.0…", 0, 0);
        std::thread::sleep(Duration::from_secs(2));
        step("", 0, 0);
    });
}

pub fn pretend(version: &str) { *PRETEND.lock().unwrap_or_else(|e| e.into_inner()) = Some(version.to_string()); }

fn unzip(zip: &Path, into: &Path) -> Result<(), String> {
    let tar = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("tar.exe")).unwrap_or_else(|| "tar.exe".into());
    let status = std::process::Command::new(tar).arg("-xf").arg(zip).arg("-C").arg(into).status().map_err(|e| e.to_string())?;
    status.success().then_some(()).ok_or_else(|| "could not unpack the update".into())
}

/// Checks a minute after starting, then every [`EVERY`], until an update is staged; then the window shows it.
/// `wake` tells the window there is news (egui's repaint, the zgx host's wake).
pub fn start(wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            match check() {
                Ok(Found::Staged(_)) => return wake(),
                Ok(Found::UpToDate) => {}
                Err(e) => {
                    FAILED.store(true, Ordering::Relaxed);
                    eprintln!("could not check for updates: {e}");
                }
            }
            std::thread::sleep(EVERY);
        }
    });
}

/// Check for updates, from the menu: the answer comes as a toast.
pub fn check_now(wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let said = match check() {
            Ok(Found::UpToDate) => crate::l10n::f("You're up to date: Perseus {} is the latest", &[&VERSION]),
            Ok(Found::Staged(v)) => crate::l10n::f("Perseus {} is ready. It installs when you quit", &[&v]),
            Err(e) => {
                FAILED.store(true, Ordering::Relaxed);
                eprintln!("could not check for updates: {e}");
                format!("{} {}", crate::l10n::t("Couldn't check for updates."), plain(&e))
            }
        };
        *SAID.lock().unwrap_or_else(|e| e.into_inner()) = Some(said);
        wake();
    });
}

/// The website's notes on a version.
pub fn changelog_url(version: &str) -> String { format!("https://perseus-browser.vercel.app/changelog#{version}") }

/// The notes on this version, when the profile last ran an older one; not after a downgrade. Profiles from before
/// 0.1.19 kept no version, and were updated too.
fn changelog_after(last: Option<&str>) -> Option<String> { newer(VERSION, last.unwrap_or("0.1.18")).then(|| changelog_url(VERSION)) }

/// As the browser starts: what changed, to open in a tab, once after an update. A first run (`fresh`) just notes the
/// version: it has its own welcome.
pub fn show_changes(fresh: bool) -> Option<String> {
    let last = crate::store::last_version();
    if last.as_deref() == Some(VERSION) {
        return None;
    }
    crate::store::set_last_version(VERSION);
    if fresh { None } else { changelog_after(last.as_deref()) }
}

/// Whether a check is under way, for About's row.
pub fn checking() -> bool { CHECKING.try_lock().is_err() }

/// What the last check found went wrong, if it did, for About's row.
static FAILED: AtomicBool = AtomicBool::new(false);

pub fn failed() -> bool { FAILED.load(Ordering::Relaxed) }

pub fn take_said() -> Option<String> { SAID.lock().unwrap_or_else(|e| e.into_inner()).take() }

/// Restart to update: the window closes, the update installs and the new version starts.
pub fn relaunch() {
    RELAUNCH.store(true, Ordering::Relaxed);
    if STAGED.lock().unwrap_or_else(|e| e.into_inner()).is_some() { hold(); }
}

/// What `hold` holds.
static HELD: AtomicUsize = AtomicUsize::new(0);

/// From now until this process ends, a copy that's started finds an update under way (`busy`); the script holds it on.
fn hold() {
    let Some(target) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    let _ = std::fs::create_dir_all(root());
    let _ = std::fs::remove_file(root().join("open"));
    // Never closed: Windows does as the process ends. The script is given it too, so there's no moment without it.
    let give = windows::Win32::Security::SECURITY_ATTRIBUTES { nLength: size_of::<windows::Win32::Security::SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
    if let Ok(held) = unsafe { windows::Win32::System::Threading::CreateMutexW(Some(&give), false, &windows::core::HSTRING::from(lock_name(&target))) } {
        HELD.store(held.0 as usize, Ordering::Relaxed);
    }
}

/// Updates up to 0.1.32 copied the new `ui` folder into the old one (PowerShell's Copy-Item puts a folder inside one
/// of the same name), so the interface stayed the old one and the new one sat in `ui\ui`: its files go up a level,
/// over the old, and the extra folder goes. Run at start, before the interface is read.
/// Whether there was one.
pub fn unnest_ui() -> bool {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("ui"))).is_some_and(|ui| unnest(&ui))
}
fn unnest(ui: &Path) -> bool {
    let inner = ui.join("ui");
    if !inner.join("app.luau").is_file() { return false }
    fn up(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            let dest = to.join(e.file_name());
            if e.file_type()?.is_dir() { up(&e.path(), &dest)? } else { std::fs::copy(e.path(), &dest)?; }
        }
        Ok(())
    }
    // Only once every file is up does the copy go: a failure leaves it to try again next start.
    if up(&inner, ui).is_ok() { let _ = std::fs::remove_dir_all(&inner); }
    true
}

/// Where updates are unpacked, and what the script that installs one writes.
fn root() -> PathBuf { std::env::temp_dir().join("perseus-shell-update") }

/// The name of what's held while an update is put in `target`.
fn lock_name(target: &Path) -> String { format!("Local\\PerseusUpdate-{}", target.display().to_string().to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-")) }

/// Whether this copy is being updated: it must leave at once, or its files couldn't be replaced. The updater opens
/// the browser when it's done.
/// shortcut: a link that was to open is lost; hand it over in the `open` file if that comes up.
pub fn busy() -> bool {
    use windows::Win32::{Foundation::CloseHandle, System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE}};
    let Some(target) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return false };
    let Ok(held) = (unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &windows::core::HSTRING::from(lock_name(&target))) }) else { return false };
    unsafe { let _ = CloseHandle(held); }
    let _ = std::fs::write(root().join("open"), "");
    true
}

/// For development: installs what's in `dir`, as if it had been downloaded.
#[cfg(debug_assertions)]
pub fn stage_from(dir: &str) { *STAGED.lock().unwrap() = Some(("9.9.9".into(), dir.into())) }

/// As the browser quits: hands the staged update to a script (update.ps1) that waits for this process and CEF's
/// helpers to exit, copies it over the install folder (robocopy, which merges folders) and, after Restart, starts the
/// new version. A window says so meanwhile.
pub fn apply_on_quit() {
    let Some((_, source)) = STAGED.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let Some(target) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    let start = RELAUNCH.load(Ordering::Relaxed);
    if !start { hold() }
    use crate::l10n::t;
    use std::os::windows::process::CommandExt;
    let spawn = |flags: u32| {
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", include_str!("update.ps1")])
            .env("PERSEUS_UPDATE_FROM", &source)
            .env("PERSEUS_UPDATE_TO", &target)
            .env("PERSEUS_UPDATE_ROOT", root())
            .env("PERSEUS_UPDATE_PID", std::process::id().to_string())
            .env("PERSEUS_UPDATE_LOCK", HELD.load(Ordering::Relaxed).to_string())
            .env("PERSEUS_UPDATE_START", if start { "1" } else { "0" })
            .env("PERSEUS_UPDATE_TITLE", t("Updating Perseus…"))
            .env("PERSEUS_UPDATE_TEXT", t(if start { "It opens again when it's done." } else { "You can open it again when it's done." }))
            .env("PERSEUS_UPDATE_OTHER", t("Close Perseus' other windows to finish."))
            .env("PERSEUS_UPDATE_FAILED", t("The update didn't finish. Perseus will try again later."))
            .creation_flags(flags)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
    };
    // CREATE_NO_WINDOW (not DETACHED_PROCESS: without a console powershell.exe exits at once), and out of any job a
    // launcher put the browser in (CREATE_BREAKAWAY_FROM_JOB), which a job that allows none refuses.
    let hidden = 0x0800_0000;
    if let Err(e) = spawn(hidden | 0x0100_0000).or_else(|_| spawn(hidden)) {
        eprintln!("could not install the update: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ui_folder_copied_into_itself_comes_up_a_level() {
        let ui = std::env::temp_dir().join(format!("perseus-unnest-{}", std::process::id())).join("ui");
        let _ = std::fs::remove_dir_all(&ui);
        std::fs::create_dir_all(ui.join("ui/tests")).unwrap();
        std::fs::write(ui.join("app.luau"), "old").unwrap();
        std::fs::write(ui.join("kept.luau"), "kept").unwrap();
        std::fs::write(ui.join("ui/app.luau"), "new").unwrap();
        std::fs::write(ui.join("ui/tests/t.luau"), "test").unwrap();
        unnest(&ui);
        assert_eq!(std::fs::read_to_string(ui.join("app.luau")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(ui.join("kept.luau")).unwrap(), "kept");
        assert_eq!(std::fs::read_to_string(ui.join("tests/t.luau")).unwrap(), "test");
        assert!(!ui.join("ui").exists());
        unnest(&ui); // nothing nested: nothing changes
        assert_eq!(std::fs::read_to_string(ui.join("app.luau")).unwrap(), "new");
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(parse("v0.10.2"), Some((0, 10, 2)));
        assert!(parse("v1.2").is_none());
        assert!(!newer(&format!("v{VERSION}"), VERSION));
        assert!(newer("v999.0.0", VERSION));
        assert!(!newer("v0.0.1", VERSION));
    }

    #[test]
    fn a_download_is_the_release_s_only_with_its_sha256() {
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(is_sha(Sha256::new_with_prefix("abc"), abc));
        assert!(!is_sha(Sha256::new_with_prefix("abd"), abc));
        assert!(plain("the update's SHA-256 is not the release's").contains("didn't match"));
    }

    #[test]
    fn the_changelog_opens_only_after_an_update() {
        assert!(changelog_after(Some("0.0.1")).unwrap().ends_with(&format!("/changelog#{VERSION}")));
        assert_eq!(changelog_after(Some(VERSION)), None);
        assert_eq!(changelog_after(Some("999.0.0")), None);
        assert_eq!(changelog_after(Some("nonsense")), None);
    }

    #[test]
    fn only_a_newer_zip_from_our_releases_is_downloaded() {
        let release = |tag: &str, name: &str, url: &str| {
            serde_json::json!({ "tag_name": tag, "assets": [
                { "name": "Perseus-9.0.0-windows-x64-setup.exe", "browser_download_url": "x" },
                { "name": name, "browser_download_url": url, "digest": "sha256:ab12" },
            ] })
        };
        let zip = format!("https://github.com/{REPO}/releases/download/v9.0.0/Perseus-9.0.0-windows-x64.zip");
        assert_eq!(newer_zip(&release("v9.0.0", "Perseus-9.0.0-windows-x64.zip", &zip)), Ok(Some(("9.0.0".into(), zip.clone(), "ab12".into()))));
        let mut unhashed = release("v9.0.0", "Perseus-9.0.0-windows-x64.zip", &zip);
        unhashed["assets"][1]["digest"] = serde_json::Value::Null;
        assert!(newer_zip(&unhashed).is_err());
        assert_eq!(newer_zip(&release(&format!("v{VERSION}"), "Perseus-windows-x64.zip", &zip)), Ok(None));
        assert!(newer_zip(&release("v9.0.0", "Perseus-9.0.0-linux.tar.gz", &zip)).is_err());
        assert!(newer_zip(&release("v9.0.0", "Perseus-9.0.0-windows-x64.zip", "https://example.com/Perseus-9.0.0-windows-x64.zip")).is_err());
    }
}
