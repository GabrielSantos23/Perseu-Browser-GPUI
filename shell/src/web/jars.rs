//! A space's own sign-ins: its pages keep cookies, storage and cache in a Chromium profile of its own, a folder beside
//! the default one's in the profile. A space without one ("") shares the profile's.
use super::*;

static JARS: Mutex<Vec<(String, AnyThread<RequestContext>)>> = Mutex::new(Vec::new());
/// The jars whose folder goes at the next start: Chromium holds it until this one ends.
const GONE: &str = "jars_gone.txt";

/// A name `new` makes: it's a folder's, read back from a file.
pub fn valid(jar: &str) -> bool { jar.len() > 1 && jar.starts_with('s') && jar[1..].bytes().all(|b| b.is_ascii_hexdigit()) }
pub fn new() -> String { format!("s{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)) }
fn folder(jar: &str) -> std::path::PathBuf { crate::store::profile().join(format!("Space {jar}")) }

wrap_request_context_handler! {
    struct JarReady;

    impl RequestContextHandler {
        /// Chromium's profile is there: what the default one was told about sites and devices goes for it too.
        fn on_request_context_initialized(&self, context: Option<&mut RequestContext>) {
            if let Some(c) = context { crate::permits::copy(c) }
            apply_devices();
        }
    }
}

/// Where a page keeps its data: `jar`'s, but a private window's never outlives it.
pub fn context_in(private: bool, jar: &str) -> Option<RequestContext> {
    if private || !valid(jar) || crate::store::all_private() { return context(private) }
    let mut jars = JARS.lock().unwrap();
    if let Some((_, c)) = jars.iter().find(|(j, _)| j == jar) { return Some(c.0.clone()) }
    let settings = RequestContextSettings { cache_path: folder(jar).to_string_lossy().as_ref().into(), ..Default::default() };
    // Never the shared one in its place: the page would be signed in as someone else.
    let made = request_context_create_context(Some(&settings), Some(&mut JarReady::new()))?;
    jars.push((jar.into(), AnyThread(made.clone())));
    Some(made)
}

/// Every place pages keep data in this run.
pub fn contexts() -> Vec<RequestContext> {
    let jars: Vec<_> = JARS.lock().unwrap().iter().map(|(_, c)| c.0.clone()).collect();
    [context(false), context(true)].into_iter().flatten().chain(jars).collect()
}

/// Forgets a space's sign-ins: its cookies now, its folder at the next start.
pub fn forget(jar: &str) {
    if !valid(jar) { return }
    if let Some(m) = context_in(false, jar).and_then(|c| c.cookie_manager(None)) { m.delete_cookies(None, None, None); }
    let path = crate::store::profile().join(GONE);
    let list = std::fs::read_to_string(&path).unwrap_or_default();
    let _ = std::fs::write(path, format!("{list}{jar}\n"));
}

/// Before CEF starts: the folders of the jars forgotten last run.
pub fn sweep() {
    let path = crate::store::profile().join(GONE);
    let Ok(list) = std::fs::read_to_string(&path) else { return };
    // One that can't go yet (a file in use) is tried again.
    let left: String = list.lines().filter(|j| valid(j) && folder(j).exists() && std::fs::remove_dir_all(folder(j)).is_err()).map(|j| format!("{j}\n")).collect();
    let _ = if left.is_empty() { std::fs::remove_file(path) } else { std::fs::write(path, left) };
}

#[test]
fn a_jar_is_only_ever_a_folder_of_ours() {
    assert!(valid(&new()));
    for bad in ["", "s", "Default", "s../x", "s12/..", "sxyz", "..", "s 1"] { assert!(!valid(bad), "{bad}") }
}
