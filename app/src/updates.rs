//! Updates from the GitHub releases of this repository. A while after
//! starting, the latest release is looked up; if it is newer, its zip is
//! downloaded and unpacked beside the temp folder, and when the browser
//! quits a small PowerShell script waits for it to exit and copies the new
//! files over the install folder. The next start is the new version.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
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
enum Found {
    UpToDate,
    Staged(String),
}

/// Looks up the latest release and, if it is newer, downloads and unpacks
/// it. Blocking: run off the main thread.
fn check() -> Result<Found, String> {
    if let Some((version, _)) = STAGED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return Ok(Found::Staged(version.clone()));
    }
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let text = ureq::get(&url)
        .set("User-Agent", "Perseus-updater")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let release: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let tag = release["tag_name"].as_str().unwrap_or_default();
    if !is_newer(tag) {
        return Ok(Found::UpToDate);
    }
    let asset = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|asset| {
            asset["name"]
                .as_str()
                .is_some_and(|n| n.ends_with(ASSET_SUFFIX))
        })
        .and_then(|asset| asset["browser_download_url"].as_str())
        .ok_or("the release has no Windows zip")?;
    let version = tag.trim_start_matches('v').to_string();
    let dir = std::env::temp_dir().join("perseus-update").join(&version);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let zip = dir.join("update.zip");
    let mut body = ureq::get(asset)
        .set("User-Agent", "Perseus-updater")
        .call()
        .map_err(|e| e.to_string())?
        .into_reader();
    let mut file = std::fs::File::create(&zip).map_err(|e| e.to_string())?;
    std::io::copy(&mut body, &mut file).map_err(|e| e.to_string())?;
    drop(file);
    let unpacked = dir.join("files");
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    unzip(&zip, &unpacked)?;
    // The zip holds a `Perseus` folder; take what is in it.
    let root = unpacked.join("Perseus");
    let root = if root.is_dir() { root } else { unpacked };
    if !root.join("perseus.exe").is_file() {
        return Err("the update has no perseus.exe".into());
    }
    log::info!("update {version} is ready, installed when the browser quits");
    *STAGED.lock().unwrap_or_else(|e| e.into_inner()) = Some((version.clone(), root));
    Ok(Found::Staged(version))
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

/// Checks once, a minute after starting.
pub fn start() {
    let spawned = std::thread::Builder::new()
        .name("updates".into())
        .spawn(|| {
            std::thread::sleep(Duration::from_secs(60));
            if let Err(error) = check() {
                log::warn!("could not check for updates: {error}");
            }
        });
    if let Err(error) = spawned {
        log::warn!("could not start the update check: {error}");
    }
}

/// On quit: hands a staged update to a script that waits for this process,
/// the launcher that relaunched it (`devtools_pipe`) and CEF's helpers to
/// exit, and copies it over the install folder.
pub fn apply_on_quit() {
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
    let script = format!(
        "Wait-Process -Id {pid} -ErrorAction SilentlyContinue; \
         Get-Process perseus,perseus_helper -ErrorAction SilentlyContinue | \
         Where-Object {{ $_.Path -like '{target}\\*' }} | Wait-Process -Timeout 30; \
         Start-Sleep -Seconds 1; \
         Copy-Item -Path '{source}\\*' -Destination '{target}' -Recurse -Force",
        pid = std::process::id(),
        source = quote(&source),
        target = quote(&target),
    );
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW | DETACHED_PROCESS: no console, outlives us.
    let spawned = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .creation_flags(0x0800_0000 | 0x0000_0008)
        .spawn();
    match spawned {
        Ok(_) => log::info!("installing update {version} once the browser has quit"),
        Err(error) => log::warn!("could not install update {version}: {error}"),
    }
}

pub fn check_for_updates(_: &CheckForUpdates, cx: &mut App) {
    let task = cx.background_executor().spawn(async { check() });
    cx.spawn(async move |cx| {
        let (title, detail) = match task.await {
            Ok(Found::UpToDate) => (
                "You're up to date".to_string(),
                format!("Perseus {VERSION} is the latest version."),
            ),
            Ok(Found::Staged(version)) => (
                format!("Perseus {version} is ready"),
                "It is installed when you quit Perseus.".to_string(),
            ),
            Err(error) => ("Could not check for updates".to_string(), error),
        };
        cx.update(|cx| {
            let Some(window) = cx.active_window() else {
                return;
            };
            let _ = window.update(cx, |_, window, cx| {
                window.prompt(PromptLevel::Info, &title, Some(&detail), &["OK"], cx)
            });
        });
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
    fn the_changelog_opens_only_after_an_update() {
        let url = changelog_after(Some("0.0.1")).unwrap();
        assert!(url.ends_with(&format!("/changelog#{VERSION}")), "{url}");
        assert_eq!(changelog_after(None), None);
        assert_eq!(changelog_after(Some(VERSION)), None);
        assert_eq!(changelog_after(Some("999.0.0")), None);
        assert_eq!(changelog_after(Some("nonsense")), None);
    }
}
