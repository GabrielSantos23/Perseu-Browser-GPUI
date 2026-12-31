//! What outlives a run, in the profile folder: settings, history and the open tabs. Plain tab-separated text, written
//! whole through a temporary file so a crash mid-write leaves the old copy.
use std::path::PathBuf;

/// `%LOCALAPPDATA%\Perseus Shell`: CEF's cache and our files. Where there is none yet but the gpui build's profile
/// is (`Perseus\User Data`, on the same CEF), that one: someone updated from it keeps their logins, cookies and
/// site data, and starts with the onboarding, as the gpui build's own files (`.json`) aren't ours (`.txt`).
pub fn profile() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
        match profile_name() {
            Some(name) => profiles_dir().join(name),
            None => pick_profile(&local.join("Perseus Shell"), &local.join("Perseus").join("User Data")),
        }
    })
    .clone()
}

/// `--profile=<name>`: one of the other profiles, each its own folder (and CEF cache) beside the default one, so
/// none nests in another's cache. None is the default profile.
pub fn profile_name() -> Option<String> {
    std::env::args().find_map(|a| a.strip_prefix("--profile=").map(str::to_string)).filter(|n| valid_profile(n))
}

/// `%LOCALAPPDATA%\Perseus Shell Profiles`: where the other profiles live.
pub fn profiles_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("Perseus Shell Profiles")
}

/// A name that is one folder: no separators, dots or reserved characters.
pub fn valid_profile(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 40 && name.trim() == name
        && !name.chars().any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '.') || c.is_control())
}

/// The other profiles, by name.
pub fn profiles() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(profiles_dir()).into_iter().flatten().flatten()
        .filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).filter(|n| valid_profile(n)).collect();
    v.sort();
    v
}

/// Makes the next "Profile N" and gives its name.
pub fn new_profile() -> Option<String> {
    let taken = profiles();
    let name = (2..).map(|n| format!("Profile {n}")).find(|n| !taken.contains(n))?;
    std::fs::create_dir_all(profiles_dir().join(&name)).ok()?;
    Some(name)
}

#[test]
fn profile_names_are_one_folder() {
    assert!(valid_profile("Profile 2") && valid_profile("Work"));
    assert!(!valid_profile("") && !valid_profile("..") && !valid_profile("a\\b") && !valid_profile("a/b") && !valid_profile(" x"));
}

fn pick_profile(ours: &std::path::Path, gpui: &std::path::Path) -> PathBuf {
    if !ours.is_dir() && gpui.join("Local State").is_file() { gpui.to_path_buf() } else { ours.to_path_buf() }
}

#[test]
fn a_gpui_profile_is_taken_only_while_there_is_none_of_ours() {
    let tmp = std::env::temp_dir().join(format!("perseus-profile-test-{}", std::process::id()));
    let (ours, gpui) = (tmp.join("Perseus Shell"), tmp.join("Perseus").join("User Data"));
    assert_eq!(pick_profile(&ours, &gpui), ours);
    std::fs::create_dir_all(&gpui).unwrap();
    std::fs::write(gpui.join("Local State"), "{}").unwrap();
    assert_eq!(pick_profile(&ours, &gpui), gpui);
    std::fs::create_dir_all(&ours).unwrap();
    assert_eq!(pick_profile(&ours, &gpui), ours);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// `--private`: private windows only. CEF keeps their data in memory and nothing of the run is written here.
pub fn all_private() -> bool {
    static PRIVATE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PRIVATE.get_or_init(|| std::env::args().any(|a| a == "--private"))
}

thread_local! { static HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) }; }

/// Whether what runs is for a private window (wins.rs `enter`), or everything is (`all_private`).
pub fn private() -> bool { HERE.get().unwrap_or_else(all_private) }

/// Until dropped, what runs on this thread is for a private window, or for a normal one.
pub struct BePrivate(Option<bool>);
pub fn be_private(private: bool) -> BePrivate { BePrivate(HERE.replace(Some(private || all_private()))) }
impl Drop for BePrivate {
    fn drop(&mut self) { HERE.set(self.0) }
}

fn read(name: &str) -> String { std::fs::read_to_string(profile().join(name)).unwrap_or_default() }

fn write(name: &str, body: &str) {
    if private() {
        return;
    }
    write_any(name, body);
}

/// A preference file (boost.rs), read and written from a private window too.
pub fn read_pref(name: &str) -> String { read(name) }
pub fn write_pref(name: &str, body: &str) { write_any(name, body) }

/// Files of the profile a page's process opened before its sandbox closed, by name.
static HELD: std::sync::OnceLock<Vec<(&str, std::fs::File)>> = std::sync::OnceLock::new();
pub fn hold(names: &[&'static str]) {
    let _ = HELD.set(names.iter().filter_map(|n| Some((*n, std::fs::File::open(profile().join(n)).ok()?))).collect());
}
/// What a held file has now (it's written over, not replaced), or any file of the profile outside the sandbox.
pub fn held(name: &str) -> Option<Vec<u8>> {
    use std::io::{Read as _, Seek as _};
    let Some(held) = HELD.get() else { return std::fs::read(profile().join(name)).ok() };
    let mut file = &held.iter().find(|(n, _)| *n == name)?.1;
    let mut data = vec![];
    file.rewind().and_then(|()| file.read_to_end(&mut data)).ok()?;
    Some(data)
}

/// Writes even from a private window: for preferences, never what was browsed.
fn write_any(name: &str, body: &str) {
    let dir = profile();
    let _ = std::fs::create_dir_all(&dir);
    let tmp = dir.join(format!("{name}.tmp"));
    if std::fs::write(&tmp, body).is_ok() {
        let _ = std::fs::rename(&tmp, dir.join(name));
    }
}

/// A field kept on one line: tabs and line breaks would split it.
fn clean(s: &str) -> String { s.replace(['\t', '\n', '\r'], " ") }

/// settings.txt as last read or written: the zgx host looks settings up many times a frame. Only this process writes
/// the file (`save_settings`), which refreshes it.
static SETTINGS: std::sync::Mutex<Option<Vec<(String, String)>>> = std::sync::Mutex::new(None);

fn with_settings<R>(f: impl FnOnce(&[(String, String)]) -> R) -> R {
    let mut cache = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let set = cache.get_or_insert_with(|| read("settings.txt").lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect());
    f(set)
}

pub fn load_settings() -> Vec<(String, String)> { with_settings(|s| s.to_vec()) }

/// One saved setting, without copying the rest.
pub fn saved_setting(key: &str) -> Option<String> { with_settings(|s| s.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())) }

pub fn save_settings<'a>(set: impl Iterator<Item = (&'a &'static str, &'a String)>) {
    let mut set: Vec<(String, String)> = set.map(|(k, v)| (k.to_string(), clean(v))).collect();
    set.sort();
    write_any("settings.txt", &set.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("\n"));
    // Kept as written, not read back: a read refused just then (an antivirus on the new file) was every setting at its
    // default, the theme too, and the next one saved wrote them so.
    *SETTINGS.lock().unwrap_or_else(|e| e.into_inner()) = Some(set);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub visits: u32,
    /// Seconds since the epoch.
    pub last: u64,
}

pub struct History {
    pub visits: Vec<Visit>,
    dirty: bool,
    /// Counts changes, so `memo` knows when its answers are stale.
    gen: u64,
    memo: std::cell::RefCell<std::collections::HashMap<&'static str, (String, u64, Vec<Visit>)>>,
}

fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

impl History {
    /// A private window has none: it neither sees the profile's history (suggestions, the History page) nor adds to it.
    pub fn load() -> History {
        let visits = if private() { String::new() } else { read("history.txt") }.lines().filter_map(|l| {
            let mut f = l.split('\t');
            Some(Visit { url: f.next()?.into(), title: f.next()?.into(), visits: f.next()?.parse().ok()?, last: f.next()?.parse().ok()? })
        }).collect();
        History { visits, dirty: false, gen: 0, memo: Default::default() }
    }

    /// A page was opened (or its title came in): counted once per address change.
    pub fn record(&mut self, url: &str, title: &str, new_visit: bool) {
        if private() {
            return;
        }
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        match self.visits.iter_mut().find(|v| v.url == url) {
            Some(v) => {
                if new_visit {
                    v.visits += 1;
                    v.last = now();
                }
                if !title.is_empty() {
                    v.title = title.to_string();
                }
            }
            None => self.visits.push(Visit { url: url.into(), title: title.into(), visits: 1, last: now() }),
        }
        self.dirty = true;
        self.gen += 1;
    }

    /// The pages whose address or title holds every word of `q`, most visited and recent first.
    pub fn matches(&self, q: &str, n: usize) -> Vec<Visit> {
        let words: Vec<String> = q.to_lowercase().split_whitespace().map(str::to_string).collect();
        if words.is_empty() {
            return vec![];
        }
        let mut found: Vec<&Visit> = self.visits.iter().filter(|v| {
            let hay = format!("{} {}", v.url.to_lowercase(), v.title.to_lowercase());
            words.iter().all(|w| hay.contains(w.as_str()))
        }).collect();
        let t = now();
        let score = |v: &Visit| v.visits as f64 / (1.0 + (t.saturating_sub(v.last) as f64 / 86_400.0));
        found.sort_by(|a, b| score(b).total_cmp(&score(a)));
        found.into_iter().take(n).cloned().collect()
    }

    /// `find`'s answer for `q`, worked out again only when `q` or the history changes: the omnibox and the History page
    /// ask every frame, and a search goes over every visit. `key` names the asker.
    pub fn memo(&self, key: &'static str, q: &str, find: impl FnOnce(&History) -> Vec<Visit>) -> Vec<Visit> {
        if let Some((mq, g, v)) = self.memo.borrow().get(key) {
            if mq == q && *g == self.gen {
                return v.clone();
            }
        }
        let v = find(self);
        self.memo.borrow_mut().insert(key, (q.to_string(), self.gen, v.clone()));
        v
    }

    /// Forgets one page.
    pub fn forget(&mut self, url: &str) {
        self.visits.retain(|v| v.url != url);
        self.dirty = true;
        self.gen += 1;
        self.save();
    }

    /// Another browser's history, merged: counts add up, the latest visit wins. Returns how many pages were new.
    pub fn import(&mut self, visits: Vec<Visit>) -> usize {
        let mut new = 0;
        for v in visits {
            match self.visits.iter_mut().find(|x| x.url == v.url) {
                Some(x) => {
                    x.visits += v.visits;
                    x.last = x.last.max(v.last);
                    if x.title.is_empty() {
                        x.title = v.title;
                    }
                }
                None => {
                    self.visits.push(v);
                    new += 1;
                }
            }
        }
        self.dirty = true;
        self.gen += 1;
        new
    }

    /// Sync's merge (account.rs): the visits as they now are, saved.
    pub fn replace(&mut self, visits: Vec<Visit>) {
        self.visits = visits;
        self.dirty = true;
        self.gen += 1;
        self.save();
    }

    pub fn clear(&mut self) {
        self.visits.clear();
        self.dirty = true;
        self.gen += 1;
    }

    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        self.visits.sort_by(|a, b| b.last.cmp(&a.last));
        self.visits.truncate(5000);
        self.gen += 1;
        let body: Vec<String> = self.visits.iter().map(|v| format!("{}\t{}\t{}\t{}", clean(&v.url), clean(&v.title), v.visits, v.last)).collect();
        write("history.txt", &body.join("\n"));
        self.dirty = false;
    }
}

/// A tab as it is kept between runs.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub active: bool,
    pub space: usize,
    pub muted: bool,
}

pub fn load_session() -> Vec<SavedTab> { load_tabs("session.txt") }
/// The tabs closed last, oldest first (Recently closed).
pub fn load_closed() -> Vec<SavedTab> { load_tabs("closed.txt") }
fn load_tabs(name: &str) -> Vec<SavedTab> {
    read(name).lines().filter_map(|l| {
        let mut f = l.split('\t');
        Some(SavedTab { url: f.next()?.into(), title: f.next()?.into(), pinned: f.next()? == "1", active: f.next()? == "1", space: f.next().and_then(|s| s.parse().ok()).unwrap_or(0), muted: f.next() == Some("1") })
    }).filter(|t| !t.url.is_empty()).collect()
}

pub fn save_session(tabs: &[SavedTab]) { save_tabs("session.txt", tabs) }
pub fn save_closed(tabs: &[SavedTab]) { save_tabs("closed.txt", tabs) }
fn save_tabs(name: &str, tabs: &[SavedTab]) {
    let body: Vec<String> = tabs.iter().map(|t| format!("{}\t{}\t{}\t{}\t{}\t{}", clean(&t.url), clean(&t.title), t.pinned as u8, t.active as u8, t.space, t.muted as u8)).collect();
    write(name, &body.join("\n"));
}

/// A space: name, icon, colour (an index into `theme::SPACE_COLORS`), its own sign-ins' jar (web/jars.rs), or "", and
/// its own theme, "theme,tint,seed" (ui/model.luau `M.look`), or "" for the browser's.
pub type Space = (String, String, usize, String, String);
pub fn load_spaces() -> Vec<Space> {
    read("spaces.txt").lines().filter_map(|l| {
        let mut f = l.split('\t');
        Some((f.next()?.to_string(), f.next()?.to_string(), f.next()?.parse().ok()?, f.next().filter(|j| crate::web::jars::valid(j)).unwrap_or("").to_string(), f.next().unwrap_or("").to_string()))
    }).collect()
}

pub fn save_spaces(spaces: &[Space]) {
    let body: Vec<String> = spaces.iter().map(|(n, i, c, jar, look)| format!("{}\t{}\t{c}\t{jar}\t{}", clean(n), clean(i), clean(look))).collect();
    write("spaces.txt", &body.join("\n"));
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    /// The bookmarks bar's folder it's in; empty: on the bar itself.
    pub folder: String,
    /// Shown on the bar as its icon alone; its name is kept for when it's shown again.
    pub icon_only: bool,
}

fn load_marks(name: &str) -> Vec<Bookmark> {
    read(name).lines().filter_map(|l| {
        let (url, rest) = l.split_once('\t')?;
        let mut f = rest.split('\t');
        let (title, folder, icon_only) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next() == Some("icon"));
        Some(Bookmark { url: url.into(), title: title.into(), folder: folder.into(), icon_only })
    }).collect()
}

fn save_marks(name: &str, marks: &[Bookmark]) {
    let body: Vec<String> = marks
        .iter()
        .map(|b| match (b.folder.is_empty(), b.icon_only) {
            (true, false) => format!("{}\t{}", clean(&b.url), clean(&b.title)),
            (false, false) => format!("{}\t{}\t{}", clean(&b.url), clean(&b.title), clean(&b.folder)),
            (_, true) => format!("{}\t{}\t{}\ticon", clean(&b.url), clean(&b.title), clean(&b.folder)),
        })
        .collect();
    write(name, &body.join("\n"));
}

pub fn load_bookmarks() -> Vec<Bookmark> { load_marks("bookmarks.txt") }
pub fn save_bookmarks(marks: &[Bookmark]) { save_marks("bookmarks.txt", marks) }
/// The bookmarks bar's folders in their order, empty ones too.
pub fn load_folders() -> Vec<String> { read("bookmark_folders.txt").lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect() }
pub fn save_folders(names: &[String]) { write("bookmark_folders.txt", &names.iter().map(|n| clean(n)).collect::<Vec<_>>().join("\n")) }
/// Tabs put away by the sidebar's Archive, oldest first.
pub fn load_archived() -> Vec<Bookmark> { load_marks("archived.txt") }
pub fn save_archived(marks: &[Bookmark]) { save_marks("archived.txt", marks) }
/// The sidebar's Chats folder: conversations opened with an AI, oldest first.
pub fn load_chats() -> Vec<Bookmark> { load_marks("chats.txt").into_iter().filter(|b| is_chat(&b.url)).collect() }
pub fn save_chats(marks: &[Bookmark]) { save_marks("chats.txt", marks) }

/// Whether `url` is one conversation with an AI assistant (not its home page): the Chats folder keeps those.
pub fn is_chat(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.trim_start_matches("www.");
    let seg: Vec<&str> = path.split(['?', '#']).next().unwrap_or("").split('/').filter(|s| !s.is_empty()).collect();
    // A new conversation's address is provisional at first (ChatGPT's /c/local-chatgpt:<id>), then replaced by its
    // own: the provisional one isn't kept, or the folder holds it twice.
    let long = |s: Option<&&str>| s.is_some_and(|s| s.len() >= 8 && !s.starts_with("local-") && !s.contains(':') && !s.to_ascii_lowercase().contains("%3a"));
    match host {
        // Signed out, a conversation is /uc/<id>.
        "chatgpt.com" | "chat.openai.com" => seg.iter().position(|s| *s == "c" || *s == "uc").is_some_and(|i| long(seg.get(i + 1))),
        "claude.ai" => seg.first() == Some(&"chat") && long(seg.get(1)),
        "gemini.google.com" => seg.first() == Some(&"app") && long(seg.get(1)),
        "perplexity.ai" => seg.first() == Some(&"search") && long(seg.get(1)),
        "grok.com" => seg.first() == Some(&"chat") && long(seg.get(1)),
        "copilot.microsoft.com" => seg.first() == Some(&"chats") && long(seg.get(1)),
        "chat.deepseek.com" => seg.contains(&"s") && long(seg.last()),
        "chat.mistral.ai" => seg.first() == Some(&"chat") && long(seg.get(1)),
        "poe.com" => seg.first() == Some(&"chat") && long(seg.get(1)),
        "t3.chat" => seg.first() == Some(&"chat") && long(seg.get(1)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_is_one_conversation_not_the_assistant_home() {
        assert!(is_chat("https://chatgpt.com/c/6750a1b2-1234-8000-9abc-0123456789ab"));
        assert!(is_chat("https://chatgpt.com/g/g-abc/c/6750a1b2-1234"));
        assert!(is_chat("https://chatgpt.com/uc/6b14a210-9ea0-83ea"));
        assert!(!is_chat("https://chatgpt.com/c/local-chatgpt%3Ae4a15461-3b88-498a-ab8a-7b9a98e480df"));
        assert!(!is_chat("https://claude.ai/login"));
        assert!(is_chat("https://claude.ai/chat/0f9e8d7c-aaaa-bbbb"));
        assert!(is_chat("https://gemini.google.com/app/3c4d5e6f7a8b"));
        assert!(!is_chat("https://chatgpt.com/"));
        assert!(!is_chat("https://claude.ai/new"));
        assert!(!is_chat("https://example.com/chat/123456789"));
    }

    #[test]
    fn history_finds_by_every_word() {
        let mut h = History { visits: vec![], dirty: false, gen: 0, memo: Default::default() };
        h.record("https://docs.rs/egui", "egui - Rust", true);
        h.record("https://docs.rs/egui", "", true);
        h.record("https://example.com", "Example Domain", true);
        h.record("about:blank", "", true);
        assert_eq!(h.visits.len(), 2);
        assert_eq!(h.visits[0].visits, 2);
        assert_eq!(h.visits[0].title, "egui - Rust", "an empty title keeps the old one");
        assert_eq!(h.matches("rust egui", 5).len(), 1);
        assert!(h.matches("rust cats", 5).is_empty());
        assert_eq!(h.memo("t", "example", |h| h.matches("example", 5)).len(), 1);
        h.record("https://example.org", "Example Org", true);
        assert_eq!(h.memo("t", "example", |h| h.matches("example", 5)).len(), 2, "a new visit refreshes the memo");
        let new = h.import(vec![Visit { url: "https://example.com".into(), title: "x".into(), visits: 4, last: 1 }, Visit { url: "https://new.example".into(), title: "N".into(), visits: 1, last: 1 }]);
        assert_eq!(new, 1);
        assert_eq!(h.visits.iter().find(|v| v.url == "https://example.com").map(|v| (v.visits, v.title.as_str())), Some((5, "Example Domain")));
    }
}

/// A site's icon, kept per host as a PNG (`icons\<host>.png`) so tabs that come back asleep show it before their page
/// sends it again.
fn icon_path(host: &str) -> Option<PathBuf> {
    let name: String = host.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    (!name.is_empty() && !private()).then(|| profile().join("icons").join(format!("{name}.png")))
}

pub fn save_icon(host: &str, size: [usize; 2], rgba: &[u8]) {
    let Some(path) = icon_path(host) else { return };
    let _ = std::fs::create_dir_all(profile().join("icons"));
    let _ = image::save_buffer(path, rgba, size[0] as u32, size[1] as u32, image::ColorType::Rgba8);
}

pub fn load_icon(host: &str) -> Option<([usize; 2], Vec<u8>)> {
    let img = image::open(icon_path(host)?).ok()?.to_rgba8();
    Some(([img.width() as usize, img.height() as usize], img.into_raw()))
}

/// The window as it was left: maximized, fullscreen, and where it was (left, top, width, height in points) when neither.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WindowState {
    pub maximized: bool,
    pub fullscreen: bool,
    pub rect: Option<[f32; 4]>,
}

pub fn load_window() -> WindowState { parse_window(&read("window.txt")) }

fn parse_window(s: &str) -> WindowState {
    let mut f = s.split('\t');
    let maximized = f.next() == Some("1");
    let fullscreen = f.next() == Some("1");
    let n: Vec<f32> = f.filter_map(|v| v.trim().parse().ok()).collect();
    let rect = (n.len() == 4 && n[2] >= 200.0 && n[3] >= 200.0).then(|| [n[0], n[1], n[2], n[3]]);
    WindowState { maximized, fullscreen, rect }
}

/// The version that last ran on this profile, to show what changed after an update.
pub fn last_version() -> Option<String> { Some(read("version.txt").trim().to_string()).filter(|v| !v.is_empty()) }

pub fn set_last_version(v: &str) { write_any("version.txt", v); }

/// There while the browser runs, and gone once it closes as it should: found at start, the last run stopped short. It
/// holds where this program last panicked, if it did.
const RUNNING: &str = "running.txt";
static STOPPED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

pub fn run_started() { if !all_private() { let _ = STOPPED.set(mark_run(&profile())); } }
pub fn run_ended() { if !all_private() { let _ = std::fs::remove_file(profile().join(RUNNING)); } }
pub fn run_panicked(place: &str) { if !all_private() && profile().join(RUNNING).exists() { write_any(RUNNING, place) } }
/// The last run stopped without closing: where it panicked, or nothing known.
pub fn last_run_stopped() -> Option<&'static str> { STOPPED.get()?.as_deref() }

fn mark_run(dir: &std::path::Path) -> Option<String> {
    let last = std::fs::read_to_string(dir.join(RUNNING)).ok();
    let _ = std::fs::write(dir.join(RUNNING), "");
    last
}

#[test]
fn a_run_that_never_closed_is_told_from_one_that_did() {
    let dir = std::env::temp_dir().join(format!("perseus-running-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(mark_run(&dir), None);
    assert_eq!(mark_run(&dir).as_deref(), Some(""));
    std::fs::write(dir.join(RUNNING), "src/web.rs:1").unwrap();
    assert_eq!(mark_run(&dir).as_deref(), Some("src/web.rs:1"));
    std::fs::remove_file(dir.join(RUNNING)).unwrap();
    assert_eq!(mark_run(&dir), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_window_file_is_the_default_state() {
    assert_eq!(parse_window(""), WindowState::default());
}

#[test]
fn a_bookmark_keeps_its_name_while_shown_as_its_icon() {
    let marks = vec![Bookmark { url: "https://a.com".into(), title: "A".into(), folder: String::new(), icon_only: true }, Bookmark { url: "https://b.com".into(), title: "B".into(), folder: "F".into(), icon_only: false }];
    let tmp = std::env::temp_dir().join(format!("perseus-marks-{}", std::process::id()));
    let body: Vec<String> = marks.iter().map(|b| match (b.folder.is_empty(), b.icon_only) {
        (true, false) => format!("{}\t{}", b.url, b.title),
        (false, false) => format!("{}\t{}\t{}", b.url, b.title, b.folder),
        (_, true) => format!("{}\t{}\t{}\ticon", b.url, b.title, b.folder),
    }).collect();
    std::fs::write(&tmp, body.join("\n")).unwrap();
    let back: Vec<Bookmark> = std::fs::read_to_string(&tmp).unwrap().lines().filter_map(|l| {
        let (url, rest) = l.split_once('\t')?;
        let mut f = rest.split('\t');
        let (title, folder, icon_only) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next() == Some("icon"));
        Some(Bookmark { url: url.into(), title: title.into(), folder: folder.into(), icon_only })
    }).collect();
    let _ = std::fs::remove_file(&tmp);
    assert_eq!(back, marks);
}
