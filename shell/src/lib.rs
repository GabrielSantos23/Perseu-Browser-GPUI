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
    /// ui/tests/*.test.luau, the interface mounted without a window (`zgx test ui`). In a copy where asking the host
    /// (absent here) does nothing, so any script error left is the interface's own, and fails its test.
    #[test]
    fn the_interface_s_own_tests_pass() {
        // On the first line, so failures still name the test's own lines.
        const STRICT: &str = "local _test, _mount, _apps = test, mount, {} \
            local function mount(path) local app = _mount(path) table.insert(_apps, app) return app end \
            local function test(name, body) _test(name, function() _apps = {} body() \
            for _, app in _apps do expect(app:error()).to_be(nil) end end) end ";
        fn copy(from: &std::path::Path, to: &std::path::Path) {
            std::fs::create_dir_all(to).unwrap();
            for e in std::fs::read_dir(from).unwrap().flatten() {
                let (from, to) = (e.path(), to.join(e.file_name()));
                if from.is_dir() { copy(&from, &to) }
                else if from.to_string_lossy().ends_with(".test.luau") { std::fs::write(to, format!("{STRICT}{}", std::fs::read_to_string(from).unwrap())).unwrap() }
                else if from.extension().is_some_and(|e| e == "luau") { std::fs::write(to, std::fs::read_to_string(from).unwrap().replace("ui.invoke(", "tostring(")).unwrap() }
                else { std::fs::copy(from, to).unwrap(); }
            }
        }
        let dir = std::env::temp_dir().join(format!("perseus-ui-test-{}", std::process::id()));
        copy(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui"), &dir);
        let mut failed = vec![];
        let ran = zgx_script::test_runner::run(&dir, None, |t| if let Some(why) = &t.failure { failed.push(format!("{}: {why}", t.name)) });
        let _ = std::fs::remove_dir_all(&dir);
        ran.unwrap();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// What the interface asks of the host by name (`ui.invoke("tab_new")`) is named somewhere in the host.
    #[test]
    fn the_interface_asks_only_for_actions_there_are() {
        fn read(dir: &std::path::Path, ext: &str, out: &mut String) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() { read(&path, ext, out) }
                else if path.extension().is_some_and(|e| e == ext) { out.push_str(&std::fs::read_to_string(path).unwrap()) }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let (mut ui, mut host) = (String::new(), String::new());
        read(&root.join("ui"), "luau", &mut ui);
        read(&root.join("src"), "rs", &mut host);
        let missing: std::collections::BTreeSet<_> = ["ui.invoke(\"", "ui.invoke, \""].iter()
            .flat_map(|call| ui.split(call).skip(1)).filter_map(|rest| rest.split('"').next())
            .filter(|name| !host.contains(&format!("\"{name}\""))).collect();
        assert!(missing.is_empty(), "no host action named {missing:?}");
    }
}
