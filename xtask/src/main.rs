//! Task runner that builds the browser and lays it out beside CEF.
//!
//! CEF on Windows needs libcef.dll and its resources beside the executable,
//! and the helper it starts its child processes from, so a bare executable
//! built by `cargo run` cannot start: `cargo run -p xtask` makes the folder.

mod bundle;
mod notices;

use std::path::{Path, PathBuf};

use anyhow::bail;

use bundle::Profile;

/// The executable.
pub const EXECUTABLE: &str = "perseus";
/// The package the executable is built from.
pub const PACKAGE: &str = "orbit-browser";
/// What CEF runs its child processes from.
pub const HELPER: &str = "perseus_helper";
/// `orbit`, which agents run to reach the browser (`crates/orbit-agent`).
pub const AGENT_CLI: &str = "orbit";
pub const APP_NAME: &str = "Perseus";
/// The workspace version, which the app shares.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
usage: cargo run -p xtask -- [task]

  bundle     build the dev profile into target/bundle/Perseus (the default)
  release    build the release profile into target/release-bundle/Perseus";

#[derive(Debug, PartialEq)]
enum Task {
    Bundle,
    Release,
}

fn parse(args: &[String]) -> anyhow::Result<Task> {
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] | ["bundle"] => Ok(Task::Bundle),
        ["release"] => Ok(Task::Release),
        _ => bail!("unknown task\n\n{USAGE}"),
    }
}

/// The repository, whichever directory the task was started from.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits inside the workspace")
        .to_path_buf()
}

fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace_root().join("target"))
}

#[cfg(test)]
fn test_dir(name: &str) -> PathBuf {
    let dir = target_dir().join("xtask-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let profile = match parse(&args)? {
        Task::Bundle => Profile::Dev,
        Task::Release => Profile::Release,
    };
    let exe = bundle::assemble(profile, &target_dir())?;
    println!("{}", exe.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn tasks_parse() {
        assert_eq!(parse(&args(&[])).unwrap(), Task::Bundle);
        assert_eq!(parse(&args(&["bundle"])).unwrap(), Task::Bundle);
        assert_eq!(parse(&args(&["release"])).unwrap(), Task::Release);
        assert!(parse(&args(&["sign"])).is_err());
        assert!(parse(&args(&["release", "--signed"])).is_err());
    }
}
