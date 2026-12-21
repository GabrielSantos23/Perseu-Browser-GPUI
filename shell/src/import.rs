//! Bringing history and bookmarks over from another browser on this PC: Chromium's family (Chrome, Edge, Brave, Arc,
//! Helium, Comet, Vivaldi, Opera…, one profile layout) and Firefox's (Firefox, Zen,
//! LibreWolf…). A smaller take on the gpui build's `browser_import`, which also reads Safari, open tabs and
//! extensions.
use crate::store::{Bookmark, Visit};
use std::path::{Path, PathBuf};

/// id, name, where its profile is, and whether it's Firefox's layout.
pub struct Source {
    pub id: &'static str,
    pub name: &'static str,
    dir: PathBuf,
    firefox: bool,
}

pub struct Found {
    pub visits: Vec<Visit>,
    pub bookmarks: Vec<Bookmark>,
}

/// Seconds between 1601 (Chromium's epoch) and 1970.
const CHROMIUM_EPOCH: i64 = 11_644_473_600;
const MOST_VISITS: i64 = 5000;

fn env_dir(var: &str) -> PathBuf { std::env::var_os(var).map(PathBuf::from).unwrap_or_default() }

/// The browsers with a profile here.
pub fn sources() -> Vec<Source> {
    let (local, roaming) = (env_dir("LOCALAPPDATA"), env_dir("APPDATA"));
    // Arc keeps its profile inside its Store package, whose folder name ends in a publisher hash.
    let arc = std::fs::read_dir(local.join("Packages")).ok()
        .and_then(|d| d.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("TheBrowserCompany.Arc_"))))
        .map(|p| p.join(r"LocalCache\Local\Arc\User Data\Default")).unwrap_or_default();
    let ud = |rel: &str| chromium_profile(&local.join(rel));
    // One profile a browser: setup asks no more than that; Settings has them all (`profiles`).
    let chromium = [
        ("chrome", "Chrome", ud(r"Google\Chrome\User Data")),
        ("chrome_beta", "Chrome Beta", ud(r"Google\Chrome Beta\User Data")),
        ("chrome_dev", "Chrome Dev", ud(r"Google\Chrome Dev\User Data")),
        ("chrome_canary", "Chrome Canary", ud(r"Google\Chrome SxS\User Data")),
        ("edge", "Edge", ud(r"Microsoft\Edge\User Data")),
        ("edge_beta", "Edge Beta", ud(r"Microsoft\Edge Beta\User Data")),
        ("edge_dev", "Edge Dev", ud(r"Microsoft\Edge Dev\User Data")),
        ("edge_canary", "Edge Canary", ud(r"Microsoft\Edge SxS\User Data")),
        ("brave", "Brave", ud(r"BraveSoftware\Brave-Browser\User Data")),
        ("brave_beta", "Brave Beta", ud(r"BraveSoftware\Brave-Browser-Beta\User Data")),
        ("brave_nightly", "Brave Nightly", ud(r"BraveSoftware\Brave-Browser-Nightly\User Data")),
        ("arc", "Arc", arc),
        ("helium", "Helium", ud(r"imput\Helium\User Data")),
        ("comet", "Comet", ud(r"Perplexity\Comet\User Data")),
        ("vivaldi", "Vivaldi", ud(r"Vivaldi\User Data")),
        ("opera", "Opera", roaming.join(r"Opera Software\Opera Stable\Default")),
        ("opera_gx", "Opera GX", roaming.join(r"Opera Software\Opera GX Stable\Default")),
        ("opera_air", "Opera Air", roaming.join(r"Opera Software\Opera Air Stable\Default")),
        ("yandex", "Yandex", ud(r"Yandex\YandexBrowser\User Data")),
        ("whale", "Naver Whale", ud(r"Naver\Naver Whale\User Data")),
        ("cent", "Cent Browser", ud(r"CentBrowser\User Data")),
        ("epic", "Epic", ud(r"Epic Privacy Browser\User Data")),
        ("sidekick", "Sidekick", ud(r"Sidekick\User Data")),
        ("wavebox", "Wavebox", ud(r"WaveboxApp\User Data")),
        ("chromium", "Chromium", ud(r"Chromium\User Data")),
        ("thorium", "Thorium", ud(r"Thorium\User Data")),
    ];
    let mut found: Vec<Source> = chromium.into_iter().filter(|(_, _, d)| has_data(d))
        .map(|(id, name, dir)| Source { id, name, dir, firefox: false }).collect();
    let firefoxes = [
        ("firefox", "Firefox", roaming.join(r"Mozilla\Firefox\Profiles")),
        ("zen", "Zen", roaming.join(r"zen\Profiles")),
        ("librewolf", "LibreWolf", roaming.join(r"librewolf\Profiles")),
        ("floorp", "Floorp", roaming.join(r"Floorp\Profiles")),
        ("waterfox", "Waterfox", roaming.join(r"Waterfox\Profiles")),
        ("palemoon", "Pale Moon", roaming.join(r"Moonchild Productions\Pale Moon\Profiles")),
        ("seamonkey", "SeaMonkey", roaming.join(r"Mozilla\SeaMonkey\Profiles")),
        ("mercury", "Mercury", roaming.join(r"mercury\Profiles")),
        ("ghostery", "Ghostery", roaming.join(r"Ghostery Browser\Profiles")),
    ];
    for (id, name, profiles) in firefoxes {
        if let Some(dir) = firefox_profile(&profiles) {
            found.push(Source { id, name, dir, firefox: true });
        }
    }
    found
}

/// Every profile of every browser here for Settings' menu, as id, name ("Chrome · Work" where there are several) and
/// source. shortcut: Firefox's kind only by the profile in use; the others would need its profiles.ini read.
pub fn profiles() -> Vec<(String, String, Source)> {
    sources().into_iter().flat_map(|s| {
        let all = if s.firefox { vec![] } else { chromium_profiles(s.dir.parent().unwrap_or(&s.dir)) };
        if all.len() < 2 { return vec![(s.id.to_string(), s.name.to_string(), s)] }
        all.into_iter().map(|(folder, name, dir)| (format!("{}|{folder}", s.id), format!("{} · {name}", s.name), Source { id: s.id, name: s.name, dir, firefox: false })).collect()
    }).collect()
}

fn has_data(d: &Path) -> bool { d.join("History").is_file() || d.join("Bookmarks").is_file() }

/// A User Data folder's profiles with something to bring, as folder, name (its own, from Local State) and path.
fn chromium_profiles(user_data: &Path) -> Vec<(String, String, PathBuf)> {
    let state: serde_json::Value = std::fs::read_to_string(user_data.join("Local State")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut all: Vec<_> = std::fs::read_dir(user_data).into_iter().flatten().flatten().filter_map(|e| {
        let folder = e.file_name().to_string_lossy().into_owned();
        if (folder != "Default" && !folder.starts_with("Profile ")) || !has_data(&e.path()) { return None }
        let name = state["profile"]["info_cache"][&folder]["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(&folder).to_string();
        Some((folder, name, e.path()))
    }).collect();
    all.sort();
    all
}

/// A Chromium User Data folder's profile: "Default", else its first other one ("Profile 1"…) with history or
/// bookmarks.
fn chromium_profile(user_data: &Path) -> PathBuf {
    chromium_profiles(user_data).into_iter().next().map_or(user_data.join("Default"), |(_, _, dir)| dir)
}

/// Where a browser's program usually is, for the icon of one Ask has no picture of.
pub fn exe(id: &str) -> Option<PathBuf> {
    let (local, files) = (env_dir("LOCALAPPDATA"), env_dir("ProgramFiles"));
    let tries = match id {
        "opera" => vec![local.join(r"Programs\Opera\opera.exe")],
        "opera_gx" => vec![local.join(r"Programs\Opera GX\opera.exe")],
        "chromium" => vec![local.join(r"Chromium\Application\chrome.exe")],
        "thorium" => vec![local.join(r"Thorium\Application\thorium.exe")],
        "librewolf" => vec![files.join(r"LibreWolf\librewolf.exe")],
        "floorp" => vec![files.join(r"Ablaze Floorp\floorp.exe"), files.join(r"Floorp\floorp.exe")],
        "waterfox" => vec![files.join(r"Waterfox\waterfox.exe")],
        "opera_air" => vec![local.join(r"Programs\Opera Air\opera.exe")],
        "yandex" => vec![local.join(r"Yandex\YandexBrowser\Application\browser.exe")],
        "whale" => vec![files.join(r"Naver\Naver Whale\Application\whale.exe")],
        "cent" => vec![local.join(r"CentBrowser\Application\chrome.exe")],
        "epic" => vec![local.join(r"Epic Privacy Browser\Application\epic.exe")],
        "sidekick" => vec![local.join(r"Sidekick\Application\sidekick.exe")],
        "wavebox" => vec![local.join(r"WaveboxApp\Application\wavebox.exe")],
        "palemoon" => vec![files.join(r"Pale Moon\palemoon.exe")],
        "seamonkey" => vec![files.join(r"SeaMonkey\seamonkey.exe")],
        "mercury" => vec![files.join(r"Mercury\mercury.exe")],
        "ghostery" => vec![files.join(r"Ghostery Browser\Ghostery.exe")],
        _ => vec![],
    };
    tries.into_iter().find(|p| p.is_file())
}

/// Firefox's profile in use: the one whose places.sqlite changed last.
fn firefox_profile(profiles: &Path) -> Option<PathBuf> {
    std::fs::read_dir(profiles).ok()?.flatten().map(|e| e.path())
        .filter_map(|p| Some((std::fs::metadata(p.join("places.sqlite")).ok()?.modified().ok()?, p)))
        .max_by_key(|(t, _)| *t).map(|(_, p)| p)
}

pub fn read(source: &Source) -> Result<Found, String> {
    if source.firefox { read_firefox(&source.dir) } else { read_chromium(&source.dir) }
}

/// A copy of a database to read: the browser may have it open and locked. Its write-ahead log comes along, as it can
/// hold the newest visits.
fn open_copy(db: &Path) -> Result<(rusqlite::Connection, PathBuf), String> {
    let tmp = std::env::temp_dir().join(format!("perseus-import-{}-{}", std::process::id(), db.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::copy(db, &tmp).map_err(|e| format!("could not read {} ({e})", db.display()))?;
    let wal = |p: &Path| PathBuf::from(format!("{}-wal", p.display()));
    let _ = std::fs::copy(wal(db), wal(&tmp));
    let conn = rusqlite::Connection::open(&tmp).map_err(|e| e.to_string())?;
    Ok((conn, tmp))
}

fn drop_copy(tmp: PathBuf) {
    let _ = std::fs::remove_file(PathBuf::from(format!("{}-wal", tmp.display())));
    let _ = std::fs::remove_file(tmp);
}

fn web(url: &str) -> bool { url.starts_with("http://") || url.starts_with("https://") }

fn read_chromium(dir: &Path) -> Result<Found, String> {
    let mut visits = vec![];
    if dir.join("History").is_file() {
        let (conn, tmp) = open_copy(&dir.join("History"))?;
        let got = conn.prepare(&format!("SELECT url, title, visit_count, last_visit_time FROM urls WHERE hidden = 0 ORDER BY last_visit_time DESC LIMIT {MOST_VISITS}"))
            .and_then(|mut q| q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))?.collect::<Result<Vec<_>, _>>());
        drop(conn);
        drop_copy(tmp);
        for (url, title, count, last) in got.map_err(|e| e.to_string())? {
            if web(&url) {
                visits.push(Visit { url, title: title.unwrap_or_default(), visits: count.max(1) as u32, last: (last / 1_000_000 - CHROMIUM_EPOCH).max(0) as u64 });
            }
        }
    }
    let bookmarks = std::fs::read_to_string(dir.join("Bookmarks")).ok().map(|t| chromium_bookmarks(&t)).unwrap_or_default();
    Ok(Found { visits, bookmarks })
}

/// The pages in Chromium's Bookmarks file, folders flattened, bar first.
fn chromium_bookmarks(json: &str) -> Vec<Bookmark> {
    fn walk(node: &serde_json::Value, out: &mut Vec<Bookmark>) {
        match node.get("type").and_then(|t| t.as_str()) {
            Some("url") => {
                let url = node.get("url").and_then(|u| u.as_str()).unwrap_or("");
                if web(url) {
                    out.push(Bookmark { url: url.into(), title: node.get("name").and_then(|n| n.as_str()).unwrap_or("").into(), ..Default::default() });
                }
            }
            _ => node.get("children").and_then(|c| c.as_array()).into_iter().flatten().for_each(|c| walk(c, out)),
        }
    }
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let mut out = vec![];
    for root in ["bookmark_bar", "other", "synced"] {
        if let Some(r) = v.get("roots").and_then(|r| r.get(root)) {
            walk(r, &mut out);
        }
    }
    out
}

fn read_firefox(dir: &Path) -> Result<Found, String> {
    let (conn, tmp) = open_copy(&dir.join("places.sqlite"))?;
    let visits = conn.prepare(&format!("SELECT url, title, visit_count, last_visit_date FROM moz_places WHERE visit_count > 0 AND last_visit_date IS NOT NULL ORDER BY last_visit_date DESC LIMIT {MOST_VISITS}"))
        .and_then(|mut q| q.query_map([], |r| Ok(Visit { url: r.get(0)?, title: r.get::<_, Option<String>>(1)?.unwrap_or_default(), visits: r.get::<_, i64>(2)?.max(1) as u32, last: (r.get::<_, i64>(3)? / 1_000_000).max(0) as u64 }))?.collect::<Result<Vec<_>, _>>());
    let bookmarks = conn.prepare("SELECT p.url, b.title FROM moz_bookmarks b JOIN moz_places p ON b.fk = p.id WHERE b.type = 1 ORDER BY b.position")
        .and_then(|mut q| q.query_map([], |r| Ok(Bookmark { url: r.get(0)?, title: r.get::<_, Option<String>>(1)?.unwrap_or_default(), ..Default::default() }))?.collect::<Result<Vec<_>, _>>());
    drop(conn);
    drop_copy(tmp);
    Ok(Found {
        visits: visits.map_err(|e| e.to_string())?.into_iter().filter(|v| web(&v.url)).collect(),
        bookmarks: bookmarks.map_err(|e| e.to_string())?.into_iter().filter(|b| web(&b.url)).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo test lists_the_browsers_here -- --ignored --nocapture`: what this PC has to import.
    #[test]
    #[ignore]
    fn lists_the_browsers_here() {
        for s in sources() {
            println!("{} {}", s.id, s.dir.display());
        }
    }

    #[test]
    fn a_chromium_profile_other_than_default_is_found() {
        let ud = std::env::temp_dir().join(format!("perseus-import-ud-{}", std::process::id()));
        std::fs::create_dir_all(ud.join("Default")).unwrap();
        std::fs::create_dir_all(ud.join("Profile 2")).unwrap();
        std::fs::write(ud.join("Profile 2").join("History"), "").unwrap();
        assert_eq!(chromium_profile(&ud), ud.join("Profile 2"), "an empty Default gives way");
        std::fs::write(ud.join("Default").join("Bookmarks"), "").unwrap();
        assert_eq!(chromium_profile(&ud), ud.join("Default"));
        std::fs::write(ud.join("Local State"), r#"{"profile":{"info_cache":{"Profile 2":{"name":"Work"}}}}"#).unwrap();
        let names: Vec<_> = chromium_profiles(&ud).into_iter().map(|(folder, name, _)| (folder, name)).collect();
        assert_eq!(names, [("Default".to_string(), "Default".to_string()), ("Profile 2".into(), "Work".into())]);
        let _ = std::fs::remove_dir_all(&ud);
    }

    #[test]
    fn chromium_bookmarks_come_out_of_their_folders() {
        let json = r#"{"roots":{"bookmark_bar":{"type":"folder","children":[
            {"type":"url","name":"Docs","url":"https://docs.rs/"},
            {"type":"folder","name":"Work","children":[{"type":"url","name":"Mail","url":"https://mail.example.com/"}]},
            {"type":"url","name":"Settings","url":"chrome://settings"}]},
            "other":{"type":"folder","children":[{"type":"url","name":"Later","url":"http://later.example/"}]}}}"#;
        let titles: Vec<String> = chromium_bookmarks(json).into_iter().map(|b| b.title).collect();
        assert_eq!(titles, ["Docs", "Mail", "Later"]);
    }

    #[test]
    fn chromium_history_is_read_from_a_copy() {
        let dir = std::env::temp_dir().join(format!("shell-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = rusqlite::Connection::open(dir.join("History")).unwrap();
        db.execute_batch("CREATE TABLE urls (url TEXT, title TEXT, visit_count INTEGER, last_visit_time INTEGER, hidden INTEGER);
            INSERT INTO urls VALUES ('https://a.example/', 'A', 3, 13350000000000000, 0), ('file:///c', 'C', 1, 1, 0), ('https://h.example/', 'H', 1, 1, 1);").unwrap();
        drop(db);
        let found = read_chromium(&dir).unwrap();
        assert_eq!(found.visits.len(), 1);
        assert_eq!((found.visits[0].visits, found.visits[0].last), (3, 13_350_000_000 - CHROMIUM_EPOCH as u64));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
