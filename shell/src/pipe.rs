//! A private line to Chromium's DevTools, inside this process (the gpui build's devtools_pipe.rs, cut down): with it
//! extensions install and come off while the browser runs, as Ask's do, instead of at the next start.
//!
//! Chromium takes commands on C-runtime file descriptor 3 and answers on 4 with `--remote-debugging-pipe`. libcef's
//! own C runtime only fills those from what the process was started with, so the first launch makes the pipes,
//! starts this program again with Chromium's ends there, and waits for it; only that second one gets past [`open`].
//! The pipe is held inside this process, so nothing else on the machine reaches it.
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead, BufReader, Write},
    os::windows::{ffi::OsStrExt as _, io::FromRawHandle as _},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Mutex, OnceLock,
    },
    time::Duration,
};

const HANDLES: &str = "PERSEUS_DEVTOOLS_PIPE";

struct Pipe {
    commands: Mutex<File>,
    waiting: Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>,
    next: AtomicU64,
}

static PIPE: OnceLock<Pipe> = OnceLock::new();

/// Puts the pipe in place, before Chromium starts. The first launch doesn't return from here.
pub fn open() {
    let Some(handed) = std::env::var_os(HANDLES) else {
        match relaunch() {
            Ok(code) => std::process::exit(code),
            // No pipe: extensions still load at start, as before.
            Err(e) => return eprintln!("{e}"),
        }
    };
    // Not for the helper processes, nor anything the browser starts.
    std::env::remove_var(HANDLES);
    let Some((c, a)) = handed.to_str().and_then(|h| h.split_once(',')).and_then(|(c, a)| Some((c.parse::<usize>().ok()?, a.parse::<usize>().ok()?))) else { return };
    // SAFETY: handles the first launch made for this process to inherit, held by nothing else here.
    let (commands, answers) = unsafe { (File::from_raw_handle(c as _), File::from_raw_handle(a as _)) };
    let _ = PIPE.set(Pipe { commands: Mutex::new(commands), waiting: Mutex::default(), next: AtomicU64::new(1) });
    std::thread::spawn(move || {
        // Messages end with a NUL.
        let mut answers = BufReader::new(answers);
        let mut line = Vec::new();
        loop {
            line.clear();
            if !matches!(answers.read_until(0, &mut line), Ok(n) if n > 0) {
                return;
            }
            line.pop_if(|b| *b == 0);
            let Ok(m) = serde_json::from_slice::<Value>(&line) else { continue };
            let Some(id) = m.get("id").and_then(Value::as_u64) else { continue }; // an event
            let Some(tx) = PIPE.get().and_then(|p| p.waiting.lock().unwrap().remove(&id)) else { continue };
            let _ = tx.send(match m.get("error") {
                Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or("DevTools refused").to_string()),
                None => Ok(m.get("result").cloned().unwrap_or(Value::Null)),
            });
        }
    });
}

/// Whether this run has the pipe (and so installs live).
pub fn ready() -> bool { PIPE.get().is_some() }

/// The switches that go with the pipe, for the browser process.
pub fn add_switches(line: &mut cef::CommandLine) {
    use cef::ImplCommandLine as _;
    if !ready() {
        return;
    }
    line.append_switch(Some(&"remote-debugging-pipe".into()));
    // DevTools offers `Extensions.loadUnpacked` and `uninstall` only with this.
    line.append_switch(Some(&"enable-unsafe-extension-debugging".into()));
    // The pipe would otherwise mark every page as automated (`navigator.webdriver`), and Google sign-in refuses those.
    line.append_switch_with_value(Some(&"disable-blink-features".into()), Some(&"AutomationControlled".into()));
}

fn relaunch() -> Result<i32, String> {
    use windows::{
        core::{PCWSTR, PWSTR},
        Win32::{
            Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
            Security::SECURITY_ATTRIBUTES,
            System::{
                Environment::GetCommandLineW,
                Pipes::CreatePipe,
                Threading::{CreateProcessW, GetExitCodeProcess, WaitForSingleObject, INFINITE, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW},
            },
        },
    };
    let inherit = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
    let pipe = || -> Result<(HANDLE, HANDLE), String> {
        let (mut r, mut w) = (HANDLE::default(), HANDLE::default());
        unsafe { CreatePipe(&mut r, &mut w, Some(&inherit), 0) }.map_err(|e| format!("no DevTools pipe: {e}"))?;
        Ok((r, w))
    };
    let (chromium_reads, commands) = pipe()?;
    let (answers, chromium_writes) = pipe()?;
    // The C runtime's hand-over to a child: a count, a flag byte for each descriptor, then a handle for each. 0 to 2
    // stay the standard handles; 3 and 4 are open pipes (FOPEN | FPIPE).
    let mut inherited = 5u32.to_le_bytes().to_vec();
    inherited.extend([0, 0, 0, 0x09, 0x09]);
    for h in [INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE, chromium_reads, chromium_writes] {
        inherited.extend((h.0 as usize).to_le_bytes());
    }
    std::env::set_var(HANDLES, format!("{},{}", commands.0 as usize, answers.0 as usize));
    let startup = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, cbReserved2: inherited.len() as u16, lpReserved2: inherited.as_mut_ptr(), ..Default::default() };
    let mut process = PROCESS_INFORMATION::default();
    let exe: Vec<u16> = std::env::current_exe().map_err(|e| e.to_string())?.as_os_str().encode_wide().chain([0]).collect();
    let started = unsafe {
        let mut line: Vec<u16> = GetCommandLineW().as_wide().iter().copied().chain([0]).collect();
        CreateProcessW(PCWSTR(exe.as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, true, PROCESS_CREATION_FLAGS(0), None, None, &startup, &mut process)
    };
    unsafe {
        for h in [chromium_reads, chromium_writes, commands, answers] {
            let _ = CloseHandle(h);
        }
    }
    std::env::remove_var(HANDLES);
    // The browser is the child: it gets this launch's right to come to the front, or its window opens behind and
    // inactive and the first presses on it only activate it.
    if started.is_ok() {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(process.dwProcessId);
        }
    }
    started.map_err(|e| format!("could not start with the DevTools pipe: {e}"))?;
    let mut code = 0u32;
    unsafe {
        WaitForSingleObject(process.hProcess, INFINITE);
        let _ = GetExitCodeProcess(process.hProcess, &mut code);
        let _ = CloseHandle(process.hProcess);
        let _ = CloseHandle(process.hThread);
    }
    Ok(code as i32)
}

/// Sends a command and waits for its answer. Blocks: keep it off the UI thread.
fn call(method: &str, params: Value) -> Result<Value, String> { call_in(None, method, params) }

/// The same, to the target a session (`Target.attachToTarget`, flattened) is attached to.
pub fn call_in(session: Option<&str>, method: &str, params: Value) -> Result<Value, String> {
    let p = PIPE.get().ok_or("extensions install at the next start this run")?;
    let id = p.next.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    p.waiting.lock().unwrap().insert(id, tx);
    let mut m = json!({ "id": id, "method": method, "params": params });
    if let Some(session) = session {
        m["sessionId"] = session.into();
    }
    let mut m = m.to_string();
    m.push('\0');
    if let Err(e) = p.commands.lock().unwrap().write_all(m.as_bytes()) {
        p.waiting.lock().unwrap().remove(&id);
        return Err(e.to_string());
    }
    let answer = rx.recv_timeout(Duration::from_secs(10)).map_err(|_| format!("{method} timed out"));
    if answer.is_err() {
        p.waiting.lock().unwrap().remove(&id);
    }
    answer?
}

/// A session with the page at DevTools `target` (assistant/tools.rs), until `detach`.
pub fn attach(target: &str) -> Result<String, String> {
    call("Target.attachToTarget", json!({ "targetId": target, "flatten": true }))?["sessionId"].as_str().map(str::to_string).ok_or_else(|| "no session".into())
}
pub fn detach(session: &str) { let _ = call("Target.detachFromTarget", json!({ "sessionId": session })); }

/// Gives extension `id` what a click on its toolbar button would, for the page at DevTools `target`: activeTab, and
/// tabCapture of that tab. Chromium does it for Perseus' pages only with perseus-cef's
/// chromium-extension-action-grant.patch; a stock CEF refuses ("not attached to a browser window").
pub fn grant(id: &str, target: &str) -> Result<(), String> {
    call("Extensions.triggerAction", json!({ "id": id, "targetId": target })).map(|_| ())
}

/// Chromium's tab id for the page at DevTools `target`, which only an extension with `debugger` may learn: asked of
/// Perseus' own extension's page at `core` (ext.rs `core_page`), which must be open.
pub fn tab_of(target: &str, core: &str) -> Result<i64, String> {
    let targets = call("Target.getTargets", json!({}))?;
    let page = targets["targetInfos"].as_array().into_iter().flatten()
        .find(|t| t["url"].as_str().is_some_and(|u| u.starts_with(core)))
        .and_then(|t| t["targetId"].as_str())
        .ok_or("Perseus' own extension isn't open")?;
    let session = call("Target.attachToTarget", json!({ "targetId": page, "flatten": true }))?["sessionId"].as_str().ok_or("no session")?.to_string();
    let expression = format!("chrome.debugger.getTargets().then((all) => all.find((t) => t.id === {})?.tabId ?? 0)", json!(target));
    let answer = call_in(Some(&session), "Runtime.evaluate", json!({ "expression": expression, "awaitPromise": true, "returnByValue": true }));
    let _ = call("Target.detachFromTarget", json!({ "sessionId": session }));
    answer?["result"]["value"].as_i64().filter(|t| *t > 0).ok_or_else(|| "Chromium has no tab for that page".into())
}

/// Loads an unpacked extension into the running browser; its id. Only the bundled blocker reaches private windows.
/// shortcut: a space with its own sign-ins (web/jars.rs) gets it at the next start, as DevTools loads only into the
/// shared profile; upgrade when CEF can say which.
pub fn load(dir: &Path) -> Result<String, String> {
    let private = crate::ext::bundled_dir().is_some_and(|d| d == dir);
    call("Extensions.loadUnpacked", json!({ "path": dir, "enableInIncognito": private }))?.get("id").and_then(Value::as_str).map(str::to_string).ok_or_else(|| "no id".into())
}

/// Takes an extension out of the running browser (Chromium may not say it did).
pub fn unload(id: &str) -> Result<(), String> {
    match call("Extensions.uninstall", json!({ "id": id })) {
        Err(e) if e.ends_with("timed out") => Ok(()),
        other => other.map(|_| ()),
    }
}
