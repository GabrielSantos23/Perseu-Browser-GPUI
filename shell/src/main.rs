#![windows_subsystem = "windows"]
//! Perseus without Chromium's sandbox, for development (`cargo run`): only CEF's bootstrap can make one, and releases
//! start through it (lib.rs `RunWinMain`, scripts/make-exe.ps1).
fn main() { perseus::start(std::ptr::null_mut()) }
