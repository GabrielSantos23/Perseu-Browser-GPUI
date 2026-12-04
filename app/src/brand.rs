//! The product's name, spelled out here and nowhere else. Window titles,
//! menus, messages, the profile folder and the pages of the built-in extension
//! all take it from here, so a rename is one edit. xtask keeps a copy for the
//! bundle, and a test there checks the two agree.
//!
//! The name is a macro as well as a constant so that `concat!` can build
//! `&'static str` text from it.

use std::path::{Path, PathBuf};

/// The full name: the app, its menu, its folders.
macro_rules! name {
    () => {
        "Perseus"
    };
}

/// The name in a sentence: "Perseus crashed last time."
macro_rules! short_name {
    () => {
        "Perseus"
    };
}

/// [`OLD_NAME`], for `concat!`.
macro_rules! old_name {
    () => {
        "Bark Browser"
    };
}

pub(crate) use {name, old_name, short_name};

pub const NAME: &str = name!();
pub const SHORT_NAME: &str = short_name!();

/// The scheme of the browser's own pages: `perseus://settings`.
pub const SCHEME: &str = "perseus";

/// What the browser was called before. Only read, to move its folders and to
/// take the old scheme in addresses saved under it.
pub const OLD_NAME: &str = old_name!();
pub const OLD_SCHEME: &str = "orbit";

/// Where the source and the website are.
pub const SOURCE_URL: &str = "https://github.com/GabrielSantos23/Perseu-Browser-GPUI";
/// What GitHub says the newest release of [`SOURCE_URL`] is, for Settings'
/// update check.
pub const LATEST_RELEASE: &str =
    "https://api.github.com/repos/GabrielSantos23/Perseu-Browser-GPUI/releases/latest";
pub const WEBSITE_URL: &str = "https://perseus-browser.vercel.app";

/// The license the browser's own code is under.
pub const LICENSE: &str = "GPL-3.0";

/// The browser's own folder under the local app data: `%LOCALAPPDATA%`.
fn app_dir_in(local: &Path) -> PathBuf {
    local.join(NAME)
}

/// The profile folder: Chromium's user data and the browser's own files.
fn profile_dir_in(local: &Path) -> PathBuf {
    app_dir_in(local).join("User Data")
}

/// Where logs and crash reports go.
fn logs_dir_in(local: &Path) -> PathBuf {
    app_dir_in(local).join("Logs")
}

fn local_app_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

/// The user's own folder, `C:\Users\<name>`, which Windows does not call
/// `HOME`.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

/// `%LOCALAPPDATA%\<name>\User Data`. Everything the browser keeps
/// between launches is in here.
pub fn profile_dir() -> Option<PathBuf> {
    local_app_data().map(|local| profile_dir_in(&local))
}

/// `%LOCALAPPDATA%\<name>\Logs`.
pub fn logs_dir() -> Option<PathBuf> {
    local_app_data().map(|local| logs_dir_in(&local))
}

/// Whether a browser has the Chromium profile in `dir` open. On Windows
/// Chromium holds `lockfile` there open for writing, shared with nobody, and
/// has it deleted when it closes: one that is there and cannot be opened is
/// held.
pub fn profile_in_use(dir: &Path) -> bool {
    let lock = dir.join("lockfile");
    lock.exists() && std::fs::OpenOptions::new().write(true).open(&lock).is_err()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("brand-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_name_and_its_macro_are_the_same() {
        assert_eq!(NAME, concat!(name!()));
        assert!(NAME.starts_with(SHORT_NAME));
    }

    #[test]
    fn the_bundle_is_named_the_same() {
        let manifest = include_str!("../Cargo.toml");
        assert!(manifest.contains(&format!("display-name = \"{NAME}\"")));
    }

    #[test]
    fn the_folders_are_named_after_the_browser() {
        let local = Path::new(r"C:\Users\me\AppData\Local");
        assert_eq!(
            profile_dir_in(local),
            local.join("Perseus").join("User Data")
        );
        assert_eq!(logs_dir_in(local), local.join("Perseus").join("Logs"));
    }

    #[test]
    fn a_profile_is_in_use_only_while_its_lock_is_held() {
        let dir = scratch("lock");
        assert!(!profile_in_use(&dir));
        let lock = dir.join("lockfile");
        fs::write(&lock, "").unwrap();
        // Left behind by one that is gone: nobody holds it.
        assert!(!profile_in_use(&dir));
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            let _held = fs::OpenOptions::new()
                .write(true)
                .share_mode(0)
                .open(&lock)
                .unwrap();
            assert!(profile_in_use(&dir));
        }
        fs::remove_dir_all(&dir).ok();
    }
}
