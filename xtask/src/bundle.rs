//! Building the binaries and laying out the folder they run from.
//!
//! CEF on Windows wants `libcef.dll`, its `.pak` resources, `icudtl.dat`,
//! the V8 snapshot and `locales\` beside the executable, and starts its child
//! processes from the helper, which `Settings::browser_subprocess_path` names
//! beside it too.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{bail, Context};

use crate::{notices, AGENT_CLI, APP_NAME, EXECUTABLE, HELPER};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Profile {
    Dev,
    Release,
}

impl Profile {
    fn cargo_args(self) -> &'static [&'static str] {
        match self {
            Profile::Dev => &[],
            // A release builds exactly what Cargo.lock says.
            Profile::Release => &["--release", "--locked"],
        }
    }

    fn binaries(self, target: &Path) -> PathBuf {
        target.join(match self {
            Profile::Dev => "debug",
            Profile::Release => "release",
        })
    }

    /// The folder the browser runs from.
    pub fn app_dir(self, target: &Path) -> PathBuf {
        target
            .join(match self {
                Profile::Dev => "bundle",
                Profile::Release => "release-bundle",
            })
            .join(APP_NAME)
    }
}

/// Where CEF is unpacked when `CEF_PATH` does not say: where cef-dll-sys
/// downloads it to, if it is given this folder.
fn default_cef_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".local/share/cef"))
}

/// The folder with libcef.dll in it, under `cef_path`: the folder itself, or
/// the versioned one cef-dll-sys unpacks into.
fn cef_dir_in(cef_path: &Path) -> Option<PathBuf> {
    if cef_path.join("libcef.dll").is_file() {
        return Some(cef_path.to_path_buf());
    }
    fs::read_dir(cef_path)
        .ok()?
        .flatten()
        .map(|version| version.path().join("cef_windows_x86_64"))
        .find(|dir| dir.join("libcef.dll").is_file())
}

/// Whether a file of CEF's belongs beside the executable at run time: not
/// its import library, build files or tools.
fn is_runtime_file(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".dll", ".pak", ".dat", ".bin"]
        .iter()
        .any(|extension| name.ends_with(extension))
        || name == "vk_swiftshader_icd.json"
}

/// Builds and lays out the browser, and returns its executable.
pub fn assemble(profile: Profile, target: &Path) -> anyhow::Result<PathBuf> {
    let cef_path = std::env::var_os("CEF_PATH")
        .map(PathBuf::from)
        .or_else(default_cef_path)
        .context("set CEF_PATH to where CEF is, or is to be downloaded")?;
    build_binaries(profile, &cef_path)?;
    let cef_dir = cef_dir_in(&cef_path)
        .with_context(|| format!("no libcef.dll under {}", cef_path.display()))?;

    let binaries = profile.binaries(target);
    let out = profile.app_dir(target);
    fs::create_dir_all(&out)?;
    for name in [EXECUTABLE, HELPER, AGENT_CLI] {
        // Cargo names the debug info with underscores where the binary has dashes.
        for file in [
            format!("{name}.exe"),
            format!("{}.pdb", name.replace('-', "_")),
        ] {
            let from = binaries.join(&file);
            if from.is_file() {
                fs::copy(&from, out.join(&file)).with_context(|| {
                    format!("could not copy {}; is it running?", from.display())
                })?;
            } else if file.ends_with(".exe") {
                bail!("{} was not built", from.display());
            }
        }
    }
    copy_cef(&cef_dir, &out)?;
    notices::write(&out, &cef_dir)?;
    Ok(out.join(format!("{EXECUTABLE}.exe")))
}

fn build_binaries(profile: Profile, cef_path: &Path) -> anyhow::Result<()> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    for package in [
        &["-p", "orbit-browser", "--bins"][..],
        &["-p", "orbit-agent", "--bin", AGENT_CLI],
    ] {
        let status = Command::new(&cargo)
            .arg("build")
            .args(package)
            .args(profile.cargo_args())
            .env("CEF_PATH", cef_path)
            .current_dir(crate::workspace_root())
            .status()
            .context("could not run cargo")?;
        if !status.success() {
            bail!("cargo build {} failed", package.join(" "));
        }
    }
    Ok(())
}

fn copy_cef(cef_dir: &Path, out: &Path) -> anyhow::Result<()> {
    for entry in fs::read_dir(cef_dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_file() && is_runtime_file(&name) {
            fs::copy(entry.path(), out.join(&name))
                .with_context(|| format!("could not copy {name}; is the browser running?"))?;
        }
    }
    let locales = out.join("locales");
    fs::create_dir_all(&locales)?;
    for entry in fs::read_dir(cef_dir.join("locales"))?.flatten() {
        fs::copy(entry.path(), locales.join(entry.file_name()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_profile_has_its_own_place() {
        let target = Path::new("target");
        assert_ne!(
            Profile::Dev.app_dir(target),
            Profile::Release.app_dir(target)
        );
        assert!(Profile::Release.app_dir(target).ends_with(APP_NAME));
    }

    #[test]
    fn only_what_runs_is_copied() {
        for name in [
            "libcef.dll",
            "chrome_100_percent.pak",
            "icudtl.dat",
            "v8_context_snapshot.bin",
            "vk_swiftshader_icd.json",
        ] {
            assert!(is_runtime_file(name), "{name}");
        }
        for name in [
            "libcef.lib",
            "CMakeLists.txt",
            "archive.json",
            "bootstrap.exe",
            "CREDITS.html",
        ] {
            assert!(!is_runtime_file(name), "{name}");
        }
    }

    #[test]
    fn cef_is_found_in_its_versioned_folder() {
        let root = crate::test_dir("cef_dir");
        assert_eq!(cef_dir_in(&root), None);
        let versioned = root.join("158.0.6").join("cef_windows_x86_64");
        fs::create_dir_all(&versioned).unwrap();
        fs::write(versioned.join("libcef.dll"), "").unwrap();
        assert_eq!(cef_dir_in(&root), Some(versioned));
        fs::write(root.join("libcef.dll"), "").unwrap();
        assert_eq!(cef_dir_in(&root), Some(root.clone()));
    }
}
