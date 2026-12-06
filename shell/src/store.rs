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
        pick_profile(&local.join("Perseus Shell"), &local.join("Perseus").join("User Data"))
    })
    .clone()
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

/// `--private`: a private window. CEF keeps its data in memory and nothing of the run is written here.
pub fn private() -> bool {
    static PRIVATE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PRIVATE.get_or_init(|| std::env::args().any(|a| a == "--private"))
}

fn read(name: &str) -> String { std::fs::read_to_string(profile().join(name)).unwrap_or_default() }

fn write(name: &str, body: &str) {
    if private() {
        return;
    }
    write_any(name, body);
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

pub fn load_settings() -> Vec<(String, String)> {
    read("settings.txt").lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

pub fn save_settings<'a>(set: impl Iterator<Item = (&'a &'static str, &'a String)>) {
    let mut lines: Vec<String> = set.map(|(k, v)| format!("{k}={}", clean(v))).collect();
    lines.sort();
    write_any("settings.txt", &lines.join("\n"));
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
}

fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

impl History {
    pub fn load() -> History {
        let visits = read("history.txt").lines().filter_map(|l| {
            let mut f = l.split('\t');
            Some(Visit { url: f.next()?.into(), title: f.next()?.into(), visits: f.next()?.parse().ok()?, last: f.next()?.parse().ok()? })
        }).collect();
        History { visits, dirty: false }
    }

    /// A page was opened (or its title came in): counted once per address change.
    pub fn record(&mut self, url: &str, title: &str, new_visit: bool) {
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
        new
    }

    pub fn clear(&mut self) {
        self.visits.clear();
        self.dirty = true;
    }

    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        self.visits.sort_by(|a, b| b.last.cmp(&a.last));
        self.visits.truncate(5000);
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
}

pub fn load_session() -> Vec<SavedTab> {
    read("session.txt").lines().filter_map(|l| {
        let mut f = l.split('\t');
        Some(SavedTab { url: f.next()?.into(), title: f.next()?.into(), pinned: f.next()? == "1", active: f.next()? == "1", space: f.next().and_then(|s| s.parse().ok()).unwrap_or(0) })
    }).filter(|t| !t.url.is_empty()).collect()
}

pub fn save_session(tabs: &[SavedTab]) {
    let body: Vec<String> = tabs.iter().map(|t| format!("{}\t{}\t{}\t{}\t{}", clean(&t.url), clean(&t.title), t.pinned as u8, t.active as u8, t.space)).collect();
    write("session.txt", &body.join("\n"));
}

/// The spaces: name, icon, colour (an index into `theme::SPACE_COLORS`).
pub fn load_spaces() -> Vec<(String, String, usize)> {
    read("spaces.txt").lines().filter_map(|l| {
        let mut f = l.split('\t');
        Some((f.next()?.to_string(), f.next()?.to_string(), f.next()?.parse().ok()?))
    }).collect()
}

pub fn save_spaces(spaces: &[(String, String, usize)]) {
    let body: Vec<String> = spaces.iter().map(|(n, i, c)| format!("{}\t{}\t{c}", clean(n), clean(i))).collect();
    write("spaces.txt", &body.join("\n"));
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    /// The bookmarks bar's folder it's in; empty: on the bar itself.
    pub folder: String,
}

fn load_marks(name: &str) -> Vec<Bookmark> {
    read(name).lines().filter_map(|l| {
        let (url, rest) = l.split_once('\t')?;
        let (title, folder) = rest.split_once('\t').unwrap_or((rest, ""));
        Some(Bookmark { url: url.into(), title: title.into(), folder: folder.into() })
    }).collect()
}

fn save_marks(name: &str, marks: &[Bookmark]) {
    let body: Vec<String> = marks.iter().map(|b| if b.folder.is_empty() { format!("{}\t{}", clean(&b.url), clean(&b.title)) } else { format!("{}\t{}\t{}", clean(&b.url), clean(&b.title), clean(&b.folder)) }).collect();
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
    let long = |s: Option<&&str>| s.is_some_and(|s| s.len() >= 8);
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
        assert!(!is_chat("https://claude.ai/login"));
        assert!(is_chat("https://claude.ai/chat/0f9e8d7c-aaaa-bbbb"));
        assert!(is_chat("https://gemini.google.com/app/3c4d5e6f7a8b"));
        assert!(!is_chat("https://chatgpt.com/"));
        assert!(!is_chat("https://claude.ai/new"));
        assert!(!is_chat("https://example.com/chat/123456789"));
    }

    #[test]
    fn history_finds_by_every_word() {
        let mut h = History { visits: vec![], dirty: false };
        h.record("https://docs.rs/egui", "egui - Rust", true);
        h.record("https://docs.rs/egui", "", true);
        h.record("https://example.com", "Example Domain", true);
        h.record("about:blank", "", true);
        assert_eq!(h.visits.len(), 2);
        assert_eq!(h.visits[0].visits, 2);
        assert_eq!(h.visits[0].title, "egui - Rust", "an empty title keeps the old one");
        assert_eq!(h.matches("rust egui", 5).len(), 1);
        assert!(h.matches("rust cats", 5).is_empty());
        let new = h.import(vec![Visit { url: "https://example.com".into(), title: "x".into(), visits: 4, last: 1 }, Visit { url: "https://new.example".into(), title: "N".into(), visits: 1, last: 1 }]);
        assert_eq!(new, 1);
        assert_eq!(h.visits.iter().find(|v| v.url == "https://example.com").map(|v| (v.visits, v.title.as_str())), Some((5, "Example Domain")));
    }
}
