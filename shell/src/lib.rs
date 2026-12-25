//! Perseus: the window and its interface drawn by zgx from the Luau in `ui/` (`zgx_host`), web pages drawn by CEF
//! (`web`). Values come from MECHANICS.md.
mod account;
mod anim;
mod assistant;
mod apps;
mod blocker;
mod boost;
mod cookies;
mod default_browser;
mod devices;
mod drm;
mod links;
mod feedback;
mod focus;
mod guard;
mod highlights;
mod full_page;
mod ocr;
mod speech;
mod history_text;
mod ext;
mod pipe;
mod swoop;
mod icons_data;
mod import;
mod l10n;
mod mailcodes;
mod passwords;
mod permits;
mod autofill;
mod print;
mod split;
mod page;
mod pages;
mod settings;
mod theme;
mod updates;
mod vault;
mod song_id;
mod telemetry;
mod search;
mod snooze;
mod store;
mod web;
mod bridge;
mod zgx_codes;
mod zgx_extwin;
mod wins;
mod zgx_host;
mod zgx_onboarding;
mod win;

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

/// The page id of an extension's popup, which is no tab.
pub const EXT_POPUP: u32 = u32::MAX;
/// A password manager's own window (`zgx_extwin`), and the hidden page its bridge speaks through.
pub const EXT_WINDOW: u32 = u32::MAX - 5;
pub const EXT_HOST: u32 = u32::MAX - 6;
/// Perseus' own extension's hidden page, where a page's tab id is asked for (ext.rs `core_page`).
pub const EXT_CORE: u32 = u32::MAX - 7;
/// The bundled uBO Lite's hidden page, where it is told which sites to leave alone (zgx_host.rs).
pub const EXT_UBOL: u32 = u32::MAX - 8;
/// Set by Restart: `main` starts the browser again once CEF has shut down.
static RESTART: AtomicBool = AtomicBool::new(false);

/// Where a page's snapshot is kept: by its address, in the profile.
fn snapshot_path(url: &str) -> std::path::PathBuf {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    store::profile().join("Snapshots").join(format!("{h:016x}.jpg"))
}

/// Snapshots of pages not seen in 30 days go, on a thread: the folder kept one per address ever opened.
fn prune_snapshots() {
    std::thread::spawn(|| {
        let Ok(dir) = std::fs::read_dir(store::profile().join("Snapshots")) else { return };
        let month = std::time::Duration::from_secs(30 * 24 * 3600);
        for e in dir.flatten() {
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > month);
            if old {
                let _ = std::fs::remove_file(e.path());
            }
        }
    });
}

/// What CEF's bootstrap calls, as perseus.exe is a copy of it (scripts/make-exe.ps1): it makes Chromium's sandbox, then
/// loads this library, perseus.dll. CEF's child processes come through here too.
#[no_mangle]
pub extern "C" fn RunWinMain(_instance: *mut c_void, _line: *const u16, _show: i32, sandbox: *mut c_void, _version: *const c_void) -> i32 {
    start(sandbox);
    0
}

/// `sandbox`: the bootstrap's; null (main.rs) runs without one.
pub fn start(sandbox: *mut c_void) {
    // A link from another app while Perseus is open: that copy takes it (links.rs), this one leaves before CEF,
    // which would refuse a second copy on the profile. CEF's own processes (`--type=…`) skip this.
    let args: Vec<String> = std::env::args().collect();
    let ours = args.iter().any(|a| a.starts_with("--type="));
    if !ours && updates::busy() { return }
    drm::prepare();
    // A private window keeps its links to itself.
    if !ours && !store::private() && links::forward(&default_browser::links(args.iter().skip(1).cloned())) {
        return;
    }
    // Before anything else: CEF's child processes are this executable again, and leave here.
    if web::boot(sandbox).is_none() {
        eprintln!("CEF could not start: is libcef.dll beside the executable, or is another copy running?");
        std::process::exit(1);
    }
    store::run_started();
    prune_snapshots();
    telemetry::start(updates::unnest_ui());
    let url = args.windows(2).find(|w| w[0] == "--open").map(|w| w[1].clone());
    let shot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).cloned();
    zgx_host::run(url, shot);
    store::run_ended();
    telemetry::quit();
    updates::apply_on_quit();
    web::shutdown();
    relaunch_if_asked();
}

/// Restart (extensions' "Restart to apply changes"): the browser again, in this profile and window kind, once this
/// process is gone (`--wait-pid`, web.rs).
fn relaunch_if_asked() {
    if !RESTART.load(Ordering::Relaxed) { return }
    if let Ok(exe) = std::env::current_exe() {
        let keep = std::env::args().skip(1).filter(|a| a.starts_with("--profile=") || a == "--private");
        let _ = std::process::Command::new(exe).arg(format!("--wait-pid={}", std::process::id())).args(keep).spawn();
    }
}

#[cfg(test)]
mod tests {
    /// ui/tests/*.test.luau, the interface mounted without a window (`zgx test ui`).
    #[test]
    fn the_interface_s_own_tests_pass() {
        let mut failed = vec![];
        let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
        zgx_script::test_runner::run(&ui, None, |t| if let Some(why) = &t.failure { failed.push(format!("{}: {why}", t.name)) }).unwrap();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }
}
