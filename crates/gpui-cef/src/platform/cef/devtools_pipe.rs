//! A private line to Chromium's DevTools, inside this process.
//!
//! Chromium can install and remove extensions while running, but only for a
//! client on `--remote-debugging-pipe`: commands arrive on file descriptor 3
//! and answers leave on 4. A launcher normally owns the other ends. Here this
//! process does, so unlike `--remote-debugging-port` nothing else on the
//! machine can reach it.
//!
//! Two things come with the switch and have to be dealt with:
//! - Chromium takes a debugging pipe for automation and sets
//!   `navigator.webdriver`, which gets people locked out of Google sign-in
//!   and bot-checked elsewhere. See [`add_switches`].
//! - It shuts the browser down when the pipe closes. Our ends are kept for
//!   the life of the process.

use std::{
    fs::File,
    io::{BufRead, BufReader, Write},
    os::windows::{
        ffi::OsStrExt as _,
        io::{FromRawHandle as _, RawHandle},
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    time::Duration,
};

use cef::{CefString, CommandLine, ImplCommandLine as _};
use serde_json::{json, Value};

use crate::devtools_router::{Answer, Event, Router};

/// Which C runtime file descriptors Chromium reads commands from and writes
/// answers to.
const CHROMIUM_READS: usize = 3;
const CHROMIUM_WRITES: usize = 4;

/// Where the relaunched browser finds its own ends of the pipe, as two
/// handle values: the one commands go into, then the one answers come out of.
const PIPE_HANDLES: &str = "ORBIT_DEVTOOLS_PIPE";

/// How long to wait for an answer. Chromium does not always answer
/// `Extensions.uninstall`, though it does the uninstalling.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);

struct Pipe {
    commands: Mutex<File>,
    router: Arc<Router>,
    next_id: AtomicU64,
}

static PIPE: OnceLock<Pipe> = OnceLock::new();

/// Puts the pipe in place. Has to run before Chromium starts.
///
/// libcef.dll has a C runtime of its own, linked in, and Chromium finds file
/// descriptors 3 and 4 in that one's table, which is only filled in from
/// what the process was started with. So the first launch makes the pipes,
/// starts the browser again with Chromium's ends there, and waits for it:
/// this returns only in the second one, which takes its own ends from
/// [`PIPE_HANDLES`].
pub(crate) fn open() -> Result<(), String> {
    if PIPE.get().is_some() {
        return Ok(());
    }
    let Some(handed) = std::env::var_os(PIPE_HANDLES) else {
        let code = relaunch_with_pipe()?;
        std::process::exit(code);
    };
    // Not for the helper processes, nor anything the browser starts.
    std::env::remove_var(PIPE_HANDLES);
    let (commands, answers) = handed
        .to_str()
        .and_then(|handed| handed.split_once(','))
        .and_then(|(commands, answers)| {
            Some((
                commands.parse::<usize>().ok()?,
                answers.parse::<usize>().ok()?,
            ))
        })
        .ok_or("the DevTools pipe was handed over garbled")?;
    // SAFETY: handles the first launch made for this process to inherit, and
    // nothing else in it holds them.
    let (commands, answers) = unsafe {
        (
            File::from_raw_handle(commands as RawHandle),
            File::from_raw_handle(answers as RawHandle),
        )
    };

    let router = Arc::new(Router::default());
    let reader_router = router.clone();
    std::thread::Builder::new()
        .name("devtools-pipe".into())
        .spawn(move || read_messages(answers, &reader_router))
        .map_err(|error| error.to_string())?;
    PIPE.set(Pipe {
        commands: Mutex::new(commands),
        router,
        next_id: AtomicU64::new(1),
    })
    .map_err(|_| "the DevTools pipe was opened twice".to_string())
}

/// Starts this program again with the pipe in place, waits for it, and
/// returns its exit code.
fn relaunch_with_pipe() -> Result<i32, String> {
    use windows::{
        core::PWSTR,
        Win32::{
            Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
            Security::SECURITY_ATTRIBUTES,
            System::{
                Environment::GetCommandLineW,
                Pipes::CreatePipe,
                Threading::{
                    CreateProcessW, GetExitCodeProcess, WaitForSingleObject, INFINITE,
                    PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
                },
            },
        },
    };

    let inheritable = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        bInheritHandle: true.into(),
        ..Default::default()
    };
    let pipe = || -> Result<(HANDLE, HANDLE), String> {
        let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
        // SAFETY: out-pointers to locals.
        unsafe { CreatePipe(&mut read, &mut write, Some(&inheritable), 0) }
            .map_err(|error| format!("could not open the DevTools pipe: {error}"))?;
        Ok((read, write))
    };
    let (chromium_reads, commands) = pipe()?;
    let (answers, chromium_writes) = pipe()?;

    // The C runtime's way of handing descriptors to a child: a count, a flag
    // byte for each, then a handle for each. 0 to 2 are left to the standard
    // handles; 3 and 4 are open pipes.
    const FOPEN: u8 = 0x01;
    const FPIPE: u8 = 0x08;
    let count = CHROMIUM_WRITES + 1;
    let mut inherited = Vec::with_capacity(4 + count * (1 + std::mem::size_of::<usize>()));
    inherited.extend_from_slice(&(count as u32).to_le_bytes());
    for fd in 0..count {
        inherited.push(if fd >= CHROMIUM_READS {
            FOPEN | FPIPE
        } else {
            0
        });
    }
    for fd in 0..count {
        let handle = match fd {
            CHROMIUM_READS => chromium_reads,
            CHROMIUM_WRITES => chromium_writes,
            _ => INVALID_HANDLE_VALUE,
        };
        inherited.extend_from_slice(&(handle.0 as usize).to_le_bytes());
    }

    std::env::set_var(
        PIPE_HANDLES,
        format!("{},{}", commands.0 as usize, answers.0 as usize),
    );
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        cbReserved2: inherited.len() as u16,
        lpReserved2: inherited.as_mut_ptr(),
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    let exe: Vec<u16> = std::env::current_exe()
        .map_err(|error| error.to_string())?
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    // SAFETY: the command line is copied, as CreateProcessW may write to it;
    // every pointer outlives the call.
    let started = unsafe {
        let mut command_line: Vec<u16> = {
            let line = GetCommandLineW();
            line.as_wide().iter().copied().chain([0]).collect()
        };
        CreateProcessW(
            windows::core::PCWSTR(exe.as_ptr()),
            Some(PWSTR(command_line.as_mut_ptr())),
            None,
            None,
            true,
            PROCESS_CREATION_FLAGS(0),
            None,
            None,
            &startup,
            &mut process,
        )
    };
    // SAFETY: ours to close; the child has its own copies now, and the pipe
    // only reports its end once every copy is gone.
    unsafe {
        for handle in [chromium_reads, chromium_writes, commands, answers] {
            let _ = CloseHandle(handle);
        }
    }
    started.map_err(|error| format!("could not start the browser with its pipe: {error}"))?;
    let mut code = 0u32;
    // SAFETY: the handles CreateProcessW gave back.
    unsafe {
        WaitForSingleObject(process.hProcess, INFINITE);
        let _ = GetExitCodeProcess(process.hProcess, &mut code);
        let _ = CloseHandle(process.hProcess);
        let _ = CloseHandle(process.hThread);
    }
    Ok(code as i32)
}

/// Chromium separates messages with a NUL. Answers and events alike go to
/// the router, which knows who is waiting for them.
fn read_messages(messages: File, router: &Router) {
    let mut messages = BufReader::new(messages);
    let mut line = Vec::new();
    loop {
        line.clear();
        match messages.read_until(0, &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if line.last() == Some(&0) {
            line.pop();
        }
        let Ok(message) = serde_json::from_slice::<Value>(&line) else {
            log::warn!("unreadable message on the DevTools pipe");
            continue;
        };
        router.handle(&message);
    }
}

/// The switches that go with the pipe, for the browser process.
pub(crate) fn add_switches(command_line: &mut CommandLine, extensions: &[PathBuf]) {
    command_line.append_switch(Some(&"remote-debugging-pipe".into()));
    // Required, not a leftover: DevTools only offers `Extensions.loadUnpacked`
    // and `Extensions.uninstall`, which install and remove without a
    // relaunch, to a pipe client with this switch. The pipe is held inside
    // this process, so no other program reaches those commands. What the
    // switch means for `chrome.debugger` is not proven: Chromium's debugger
    // API refuses another extension's pages by a rule of its own, which should
    // keep a third-party extension off Orbit's, but no test has tried it yet.
    command_line.append_switch(Some(&"enable-unsafe-extension-debugging".into()));
    // The pipe would otherwise mark every page as automated.
    command_line.append_switch_with_value(
        Some(&"disable-blink-features".into()),
        Some(&"AutomationControlled".into()),
    );
    if extensions.is_empty() {
        return;
    }
    let paths: Vec<_> = extensions
        .iter()
        .map(|path| path.to_string_lossy())
        .collect();
    command_line.append_switch_with_value(
        Some(&"load-extension".into()),
        Some(&paths.join(",").as_str().into()),
    );
    disable_feature(command_line, "DisableLoadExtensionCommandLineSwitch");
}

/// Switches one of Chromium's features off, keeping every feature that is
/// off already. CEF puts its own list in `disable-features` before it hands
/// us the command line, and what is on it has to stay there: from Chromium
/// 158 it has `AperitifHelpers`, without which the browser starts its helper
/// processes from helper apps a CEF bundle does not have, and none of them
/// starts. Setting the switch to a value of our own took CEF's list away.
pub(crate) fn disable_feature(command_line: &mut CommandLine, feature: &str) {
    add_feature(command_line, "disable-features", feature);
}

/// Switches one of Chromium's features on, keeping every feature that is on
/// already, for the same reason as [`disable_feature`].
pub(crate) fn enable_feature(command_line: &mut CommandLine, feature: &str) {
    add_feature(command_line, "enable-features", feature);
}

fn add_feature(command_line: &mut CommandLine, switch: &str, feature: &str) {
    let name: CefString = switch.into();
    let already = CefString::from(&command_line.switch_value(Some(&name))).to_string();
    let features = with_feature(&already, feature);
    command_line.append_switch_with_value(Some(&name), Some(&features.as_str().into()));
}

/// A comma-separated list of features with one more on it, once.
fn with_feature(already: &str, feature: &str) -> String {
    let mut features: Vec<&str> = already
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    if !features.contains(&feature) {
        features.push(feature);
    }
    features.join(",")
}

/// Sends a command and waits for its answer. Blocks, so keep it off the main
/// thread: Chromium runs there, and would never get to answer.
fn call(method: &str, params: Value) -> Answer {
    send(None, method, params, ANSWER_TIMEOUT)
}

fn pipe() -> Result<&'static Pipe, String> {
    PIPE.get()
        .ok_or_else(|| "extensions are not enabled".to_string())
}

fn send(session: Option<&str>, method: &str, params: Value, timeout: Duration) -> Answer {
    let pipe = pipe()?;
    let id = pipe.next_id.fetch_add(1, Ordering::Relaxed);
    let answer = pipe.router.expect(id, session);
    if let Err(error) = write(pipe, id, session, method, params) {
        pipe.router.forget(id);
        return Err(error);
    }
    let answer = answer
        .recv_timeout(timeout)
        .map_err(|_| format!("{method} timed out"));
    if answer.is_err() {
        pipe.router.forget(id);
    }
    answer?
}

/// Sends a command without waiting to hear how it went.
fn send_and_forget(session: Option<&str>, method: &str, params: Value) {
    let Ok(pipe) = pipe() else {
        return;
    };
    let id = pipe.next_id.fetch_add(1, Ordering::Relaxed);
    if let Err(error) = write(pipe, id, session, method, params) {
        log::warn!("could not send {method} on the DevTools pipe: {error}");
    }
}

fn write(
    pipe: &Pipe,
    id: u64,
    session: Option<&str>,
    method: &str,
    params: Value,
) -> Result<(), String> {
    let mut command = json!({ "id": id, "method": method, "params": params });
    if let Some(session) = session {
        command["sessionId"] = session.into();
    }
    let mut message = command.to_string();
    message.push('\0');
    pipe.commands
        .lock()
        .map_err(|error| error.to_string())?
        .write_all(message.as_bytes())
        .map_err(|error| error.to_string())
}

/// A page this process is attached to over the pipe, for as long as this
/// value lives. Its commands and events are the page's alone. Every call
/// blocks, so like everything here it belongs off the main thread.
///
/// Dropping it detaches from the page without waiting for Chromium to agree.
pub struct Session {
    id: String,
}

impl Session {
    /// Attaches to the page with DevTools target `target`
    /// (`Webview::target_id`).
    pub fn attach(target: &str) -> Result<Self, String> {
        let attached = call(
            "Target.attachToTarget",
            json!({ "targetId": target, "flatten": true }),
        )?;
        attached
            .get("sessionId")
            .and_then(Value::as_str)
            .map(|id| Self { id: id.to_string() })
            .ok_or_else(|| "Chromium gave no session".to_string())
    }

    /// The session's id, as DevTools knows it.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Runs `method` in the page and waits up to `timeout` for its result.
    /// Fails at once if the page goes away meanwhile.
    pub fn call(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        send(Some(&self.id), method, params, timeout)
    }

    /// Everything the page reports from now on, for the domains enabled in
    /// it (`Page.enable` and the like). The stream ends with the session.
    pub fn events(&self) -> Result<mpsc::Receiver<Event>, String> {
        Ok(pipe()?.router.subscribe(&self.id))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        send_and_forget(
            None,
            "Target.detachFromTarget",
            json!({ "sessionId": self.id }),
        );
        if let Ok(pipe) = pipe() {
            pipe.router.end_session(&self.id);
        }
    }
}

/// Loads an unpacked extension into the running browser and says its id.
/// `incognito` lets it into off-the-record contexts, which the private
/// windows' are; loading again over it changes that live.
pub fn load(path: &Path, incognito: bool) -> Result<String, String> {
    let answer = call(
        "Extensions.loadUnpacked",
        json!({ "path": path, "enableInIncognito": incognito }),
    )?;
    answer
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "Chromium gave the extension no id".to_string())
}

/// Takes an extension out of the running browser.
pub fn unload(id: &str) -> Result<(), String> {
    match call("Extensions.uninstall", json!({ "id": id })) {
        // It uninstalls but may not say so.
        Err(error) if error.ends_with("timed out") => Ok(()),
        other => other.map(|_| ()),
    }
}

/// Hands `extension` what a click on its toolbar button would, on the page
/// with DevTools target `target`: activeTab, and tabCapture for that tab,
/// until it navigates. Only a CEF with Orbit's
/// `chromium-extension-action-grant.patch` does this for Alloy pages; a stock
/// one refuses them.
pub fn grant_action(extension: &str, target: &str) -> Result<(), String> {
    call(
        "Extensions.triggerAction",
        json!({ "id": extension, "targetId": target }),
    )
    .map(|_| ())
}

/// A picture of a page as it is now, by its DevTools target, as base64.
/// `format` is `png` or `jpeg`, and `quality` applies to the latter.
pub fn capture_page(target: &str, format: &str, quality: Option<u8>) -> Result<String, String> {
    let session = Session::attach(target)?;
    let mut options = json!({ "format": format });
    if let Some(quality) = quality {
        options["quality"] = quality.into();
    }
    session
        .call("Page.captureScreenshot", options, ANSWER_TIMEOUT)?
        .get("data")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "Chromium gave no picture".to_string())
}

/// The ids of what is loaded, and where each was loaded from.
pub fn loaded() -> Result<Vec<(String, PathBuf)>, String> {
    let answer = call("Extensions.getExtensions", json!({}))?;
    let list = answer
        .get("extensions")
        .and_then(Value::as_array)
        .ok_or_else(|| "Chromium gave no list of extensions".to_string())?;
    Ok(list
        .iter()
        .filter_map(|extension| {
            let id = extension.get("id")?.as_str()?.to_string();
            let path = extension.get("path")?.as_str()?;
            Some((id, PathBuf::from(path)))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::with_feature;

    #[test]
    fn a_feature_is_added_to_the_ones_that_are_off_already() {
        assert_eq!(with_feature("", "Ours"), "Ours");
        assert_eq!(
            with_feature("AperitifHelpers,GlicActorUi", "Ours"),
            "AperitifHelpers,GlicActorUi,Ours"
        );
        assert_eq!(with_feature("A, ,B,", "Ours"), "A,B,Ours");
    }

    #[test]
    fn a_feature_that_is_off_already_is_not_named_twice() {
        assert_eq!(with_feature("A,Ours", "Ours"), "A,Ours");
    }
}
