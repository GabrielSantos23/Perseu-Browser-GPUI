//! Updates from the GitHub releases of this repository. A while after
//! starting, and every few hours after, the latest release is looked up; if
//! it is newer, its zip is downloaded and unpacked beside the temp folder,
//! and the sidebar says so. Only Restart installs it: the browser quits, a
//! small PowerShell script waits for it to exit, copies the new files over
//! the install folder and starts the new version.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};

use gpui::{actions, App, PromptLevel};

actions!(orbit_browser, [CheckForUpdates]);

/// Where releases are published (`.github/workflows/release.yml`).
const REPO: &str = "GabrielSantos23/Perseu-Browser-GPUI";
/// The release asset to install: `Perseus-<version>-windows-x64.zip`.
const ASSET_SUFFIX: &str = "-windows-x64.zip";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// An update unpacked and waiting for the browser to quit: its folder.
static STAGED: Mutex<Option<(String, PathBuf)>> = Mutex::new(None);
/// Held while a check runs, so the background one and one asked for never
/// download into the same folder at once.
static CHECKING: Mutex<()> = Mutex::new(());
/// Restart was asked: install the staged update as the browser quits.
static RELAUNCH: AtomicBool = AtomicBool::new(false);
/// How often the background check runs while the browser stays open.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// `1.2.3` (or `v1.2.3`) as numbers, to compare.
fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse().ok();
    Some((next()?, next()?, next()?))
}

fn is_newer(tag: &str) -> bool {
    newer(tag, VERSION)
}

fn newer(version: &str, than: &str) -> bool {
    matches!((parse(version), parse(than)), (Some(a), Some(b)) if a > b)
}

/// The website's notes on this version, when the profile last ran an older
/// one. Not on a first run, which has its own welcome, nor after a downgrade.
fn changelog_after(last: Option<&str>) -> Option<String> {
    last.filter(|last| newer(VERSION, last))
        .map(|_| format!("{}/changelog#{VERSION}", crate::brand::WEBSITE_URL))
}

/// After an update installs: opens what changed in a tab, once.
pub fn show_changes(cx: &mut App) {
    let last = crate::prefs::last_version();
    if last.as_deref() == Some(VERSION) {
        return;
    }
    crate::prefs::set_last_version(VERSION);
    if let Some(url) = changelog_after(last.as_deref()) {
        log::info!(
            "updated from {}, showing what changed",
            last.unwrap_or_default()
        );
        crate::browser::open_urls(vec![url], cx);
    }
}

/// What a check found.
pub enum Found {
    UpToDate,
    Staged(String),
}

/// The release's version and Windows zip, when it is newer than this build.
/// The zip must come from this repository's own releases.
fn newer_zip(release: &serde_json::Value) -> Result<Option<(String, String)>, String> {
    let tag = release["tag_name"].as_str().unwrap_or_default();
    if !is_newer(tag) {
        return Ok(None);
    }
    let ours = format!("https://github.com/{REPO}/releases/download/");
    let url = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|asset| {
            asset["name"]
                .as_str()
                .is_some_and(|n| n.ends_with(ASSET_SUFFIX))
        })
        .and_then(|asset| asset["browser_download_url"].as_str())
        .filter(|url| url.starts_with(&ours))
        .ok_or("the release has no Windows zip")?;
    Ok(Some((
        tag.trim_start_matches('v').to_string(),
        url.to_string(),
    )))
}

/// Looks up the latest release and, if it is newer, downloads and unpacks
/// it. Blocking: run off the main thread.
pub fn check() -> Result<Found, String> {
    let _checking = CHECKING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((version, _)) = STAGED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return Ok(Found::Staged(version.clone()));
    }
    // A stalled connection must not hang the check, or the one Settings waits on.
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build();
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let text = agent
        .get(&url)
        .set("User-Agent", "Perseus-updater")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let release: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let Some((version, asset)) = newer_zip(&release)? else {
        return Ok(Found::UpToDate);
    };
    let dir = std::env::temp_dir().join("perseus-update").join(&version);
    // Downloaded by an earlier run that quit without restarting.
    let unpacked = dir.join("files");
    if dir.join("ready").is_file() {
        return Ok(stage(version, unpacked));
    }
    log::info!("downloading update {version}");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let zip = dir.join("update.zip");
    let mut body = agent
        .get(&asset)
        .set("User-Agent", "Perseus-updater")
        .call()
        .map_err(|e| e.to_string())?
        .into_reader();
    let mut file = std::fs::File::create(&zip).map_err(|e| e.to_string())?;
    std::io::copy(&mut body, &mut file).map_err(|e| e.to_string())?;
    drop(file);
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    unzip(&zip, &unpacked)?;
    if !root_of(&unpacked).join("perseus.exe").is_file() {
        return Err("the update has no perseus.exe".into());
    }
    // Written last, so a download cut off halfway is never reused.
    std::fs::write(dir.join("ready"), "").map_err(|e| e.to_string())?;
    Ok(stage(version, unpacked))
}

/// The zip holds a `Perseus` folder; what is in it is the install.
fn root_of(unpacked: &Path) -> PathBuf {
    let root = unpacked.join("Perseus");
    if root.is_dir() {
        root
    } else {
        unpacked.to_path_buf()
    }
}

fn stage(version: String, unpacked: PathBuf) -> Found {
    log::info!("update {version} is ready, installed on restart");
    *STAGED.lock().unwrap_or_else(|e| e.into_inner()) = Some((version.clone(), root_of(&unpacked)));
    Found::Staged(version)
}

/// The version of the update waiting for Restart, if there is one.
pub fn ready() -> Option<String> {
    STAGED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|(version, _)| version.clone())
}

fn unzip(zip: &Path, into: &Path) -> Result<(), String> {
    let tar = std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32").join("tar.exe"))
        .unwrap_or_else(|| "tar.exe".into());
    let status = std::process::Command::new(tar)
        .arg("-xf")
        .arg(zip)
        .arg("-C")
        .arg(into)
        .status()
        .map_err(|e| e.to_string())?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| "could not unpack the update".into())
}

/// Checks a minute after starting, then every [`EVERY`] while the browser
/// stays open, until an update is staged; then the windows show it.
pub fn start(cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_secs(60))
            .await;
        loop {
            match cx.background_executor().spawn(async { check() }).await {
                Ok(Found::Staged(_)) => {
                    cx.update(|cx| cx.refresh_windows());
                    return;
                }
                Ok(Found::UpToDate) => log::info!("no update: {VERSION} is the newest"),
                Err(error) => log::warn!("could not check for updates: {error}"),
            }
            cx.background_executor().timer(EVERY).await;
        }
    })
    .detach();
}

/// On quit after [`restart`]: hands the staged update to a script that
/// waits for this process, the launcher that relaunched it (`devtools_pipe`)
/// and CEF's helpers to exit, copies it over the install folder and starts
/// the new version. A plain quit leaves it staged for a later Restart.
pub fn apply_on_quit() {
    if !RELAUNCH.load(Ordering::Relaxed) {
        return;
    }
    let Some((version, source)) = STAGED.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    let Some(target) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    else {
        return;
    };
    let quote = |path: &Path| path.display().to_string().replace('\'', "''");
    // What the script did, in a log of its own: it runs after the browser's has closed.
    let log = crate::brand::logs_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("update.log");
    let script = format!(
        "Start-Transcript -Path '{log}' -Force; \
         Wait-Process -Id {pid} -ErrorAction SilentlyContinue; \
         Get-Process perseus,perseus_helper -ErrorAction SilentlyContinue | \
         Where-Object {{ $_.Path -like '{target}\\*' }} | Wait-Process -Timeout 30; \
         Start-Sleep -Seconds 1; \
         Copy-Item -Path '{source}\\*' -Destination '{target}' -Recurse -Force; \
         Start-Process '{target}\\perseus.exe'",
        pid = std::process::id(),
        source = quote(&source),
        target = quote(&target),
        log = quote(&log),
    );
    use std::os::windows::process::CommandExt;
    let spawn = |flags: u32| {
        std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            .creation_flags(flags)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
    };
    // CREATE_NO_WINDOW: a console no one sees. Not DETACHED_PROCESS: without
    // any console powershell.exe exits at once, and no update ever installed.
    // CREATE_BREAKAWAY_FROM_JOB: out of the job a launcher may have put the
    // browser in, which could end the script with it; a job that allows no
    // breakaway refuses that flag.
    let hidden = 0x0800_0000;
    let spawned = spawn(hidden | 0x0100_0000).or_else(|_| spawn(hidden));
    match spawned {
        Ok(_) => log::info!("installing update {version} once the browser has quit"),
        Err(error) => log::warn!("could not install update {version}: {error}"),
    }
}

/// Quits, saving the session as Quit does, installs the staged update and
/// starts the new version.
pub fn restart(cx: &mut App) {
    RELAUNCH.store(true, Ordering::Relaxed);
    cx.defer(|cx| {
        crate::browser::finish_session(cx);
        cx.quit();
    });
}

pub fn check_for_updates(_: &CheckForUpdates, cx: &mut App) {
    let task = cx.background_executor().spawn(async { check() });
    cx.spawn(async move |cx| {
        let found = task.await;
        if matches!(found, Ok(Found::Staged(_))) {
            cx.update(|cx| cx.refresh_windows());
        }
        let (title, detail, answers): (_, _, &[&str]) = match found {
            Ok(Found::UpToDate) => (
                "You're up to date".to_string(),
                format!("Perseus {VERSION} is the latest version."),
                &["OK"],
            ),
            Ok(Found::Staged(version)) => (
                format!("Perseus {version} is ready"),
                "It installs when you restart Perseus.".to_string(),
                &["Restart Now", "Later"],
            ),
            Err(error) => ("Could not check for updates".to_string(), error, &["OK"]),
        };
        let answer = cx.update(|cx| {
            let window = cx.active_window()?;
            window
                .update(cx, |_, window, cx| {
                    window.prompt(PromptLevel::Info, &title, Some(&detail), answers, cx)
                })
                .ok()
        });
        if let Some(answer) = answer {
            if answers.len() > 1 && answer.await == Ok(0) {
                cx.update(restart);
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(parse("v0.10.2"), Some((0, 10, 2)));
        assert!(parse("v1.2").is_none());
        assert!(!is_newer(&format!("v{VERSION}")));
        assert!(is_newer("v999.0.0"));
        assert!(!is_newer("v0.0.1"));
    }

    #[test]
    fn only_a_newer_zip_from_our_releases_is_downloaded() {
        let release = |tag: &str, name: &str, url: &str| {
            serde_json::json!({
                "tag_name": tag,
                "assets": [
                    { "name": "Perseus-9.0.0-windows-x64-setup.exe", "browser_download_url": "x" },
                    { "name": name, "browser_download_url": url },
                ],
            })
        };
        let zip = format!(
            "https://github.com/{REPO}/releases/download/v9.0.0/Perseus-9.0.0-windows-x64.zip"
        );
        assert_eq!(
            newer_zip(&release("v9.0.0", "Perseus-9.0.0-windows-x64.zip", &zip)),
            Ok(Some(("9.0.0".into(), zip.clone())))
        );
        let current = format!("v{VERSION}");
        assert_eq!(
            newer_zip(&release(&current, "Perseus-windows-x64.zip", &zip)),
            Ok(None)
        );
        assert!(newer_zip(&release("v9.0.0", "Perseus-9.0.0-linux.tar.gz", &zip)).is_err());
        let elsewhere = "https://example.com/Perseus-9.0.0-windows-x64.zip";
        assert!(newer_zip(&release(
            "v9.0.0",
            "Perseus-9.0.0-windows-x64.zip",
            elsewhere
        ))
        .is_err());
    }

    #[test]
    fn the_changelog_opens_only_after_an_update() {
        let url = changelog_after(Some("0.0.1")).unwrap();
        assert!(url.ends_with(&format!("/changelog#{VERSION}")), "{url}");
        assert_eq!(changelog_after(None), None);
        assert_eq!(changelog_after(Some(VERSION)), None);
        assert_eq!(changelog_after(Some("999.0.0")), None);
        assert_eq!(changelog_after(Some("nonsense")), None);
    }
}
