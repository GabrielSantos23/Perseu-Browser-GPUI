//! Bringing history and bookmarks over from another browser on this PC: Chromium's family (Chrome, Edge, Brave, Arc,
//! Helium, Comet, Vivaldi, Opera…, one profile layout) and Firefox's (Firefox, Zen,
//! LibreWolf…). A smaller take on the gpui build's `browser_import`, which also reads Safari, open tabs, extensions
//! and every profile.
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
    // shortcut: only each browser's first profile ("Default"); others need a profile picker.
    let chromium = [
        ("chrome", "Chrome", local.join(r"Google\Chrome\User Data\Default")),
        ("edge", "Edge", local.join(r"Microsoft\Edge\User Data\Default")),
        ("brave", "Brave", local.join(r"BraveSoftware\Brave-Browser\User Data\Default")),
        ("arc", "Arc", arc),
        ("helium", "Helium", local.join(r"imput\Helium\User Data\Default")),
        ("comet", "Comet", local.join(r"Perplexity\Comet\User Data\Default")),
        ("vivaldi", "Vivaldi", local.join(r"Vivaldi\User Data\Default")),
        ("opera", "Opera", roaming.join(r"Opera Software\Opera Stable\Default")),
        ("opera_gx", "Opera GX", roaming.join(r"Opera Software\Opera GX Stable\Default")),
        ("chromium", "Chromium", local.join(r"Chromium\User Data\Default")),
        ("thorium", "Thorium", local.join(r"Thorium\User Data\Default")),
    ];
    let mut found: Vec<Source> = chromium.into_iter().filter(|(_, _, d)| d.join("History").is_file() || d.join("Bookmarks").is_file())
        .map(|(id, name, dir)| Source { id, name, dir, firefox: false }).collect();
    let firefoxes = [
        ("firefox", "Firefox", roaming.join(r"Mozilla\Firefox\Profiles")),
        ("zen", "Zen", roaming.join(r"zen\Profiles")),
        ("librewolf", "LibreWolf", roaming.join(r"librewolf\Profiles")),
        ("floorp", "Floorp", roaming.join(r"Floorp\Profiles")),
        ("waterfox", "Waterfox", roaming.join(r"Waterfox\Profiles")),
    ];
    for (id, name, profiles) in firefoxes {
        if let Some(dir) = firefox_profile(&profiles) {
            found.push(Source { id, name, dir, firefox: true });
        }
    }
    found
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
                    out.push(Bookmark { folder: String::new(), url: url.into(), title: node.get("name").and_then(|n| n.as_str()).unwrap_or("").into() });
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
        .and_then(|mut q| q.query_map([], |r| Ok(Bookmark { folder: String::new(), url: r.get(0)?, title: r.get::<_, Option<String>>(1)?.unwrap_or_default() }))?.collect::<Result<Vec<_>, _>>());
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
