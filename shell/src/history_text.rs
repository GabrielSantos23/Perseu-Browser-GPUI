//! What the pages in the history said, for finding one by its words (Settings › Privacy & security, `history_text`; off
//! until it's asked for). Kept on this computer only, in `history_text.db`; never from a private window, never synced.
use rusqlite::{params, Connection};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;

static DB: Mutex<Option<Connection>> = Mutex::new(None);

fn path() -> PathBuf { crate::store::profile().join("history_text.db") }
pub fn on() -> bool { crate::zgx_host::setting("history_text") == "1" }

fn prepare(db: Connection) -> rusqlite::Result<Connection> {
    // What's forgotten is overwritten, not only let go.
    db.execute_batch("PRAGMA secure_delete=ON;
        CREATE VIRTUAL TABLE IF NOT EXISTS pages USING fts5(url UNINDEXED, text, tokenize='unicode61 remove_diacritics 2');
        INSERT INTO pages(pages, rank) VALUES('secure-delete', 1);")?;
    Ok(db)
}

fn with<R>(f: impl FnOnce(&Connection) -> rusqlite::Result<R>) -> Option<R> {
    let mut db = DB.lock().unwrap_or_else(|e| e.into_inner());
    if db.is_none() { *db = Connection::open(path()).and_then(prepare).map_err(|e| eprintln!("history text: {e}")).ok() }
    f(db.as_ref()?).map_err(|e| eprintln!("history text: {e}")).ok()
}

fn put(db: &Connection, url: &str, text: &str) -> rusqlite::Result<()> {
    db.execute("DELETE FROM pages WHERE url = ?1", [url])?;
    db.execute("INSERT INTO pages(url, text) VALUES(?1, ?2)", [url, text])?;
    Ok(())
}
fn search(db: &Connection, q: &str) -> rusqlite::Result<Vec<(String, String)>> {
    // Each word on its own, quoted, so nothing typed is the search's own syntax; the last may be half typed.
    let words: Vec<String> = q.split_whitespace().map(|w| format!("\"{}\"*", w.replace('"', "\"\""))).collect();
    if words.is_empty() { return Ok(vec![]) }
    let mut st = db.prepare("SELECT url, snippet(pages, 1, '', '', '…', 16) FROM pages WHERE pages MATCH ?1 ORDER BY rank LIMIT 200")?;
    let found = st.query_map([words.join(" ")], |r| Ok((r.get(0)?, r.get(1)?)))?.collect();
    found
}
fn keep_only(db: &Connection, urls: &HashSet<String>) -> rusqlite::Result<()> {
    let have: Vec<String> = db.prepare("SELECT url FROM pages")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for u in have.iter().filter(|u| !urls.contains(*u)) { db.execute("DELETE FROM pages WHERE url = ?1", params![u])?; }
    Ok(())
}

/// The page at `url` said `text`. Off the window's thread, as the disk may be slow.
pub fn keep(url: String, text: String) {
    std::thread::spawn(move || with(|db| if on() { put(db, &url, &text) } else { Ok(()) }));
}
/// The pages with every word of `q`, best first, each with the words around it.
pub fn find(q: &str) -> Vec<(String, String)> { if on() { with(|db| search(db, q)).unwrap_or_default() } else { vec![] } }
pub fn forget(url: &str) { if path().exists() { with(|db| db.execute("DELETE FROM pages WHERE url = ?1", [url])); } }
/// All of it, the file too.
pub fn clear() {
    let mut db = DB.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(db) = db.take() { let _ = db.execute("DELETE FROM pages", []); }
    let _ = std::fs::remove_file(path());
}
/// At the start: what the history no longer has goes.
pub fn sweep(urls: HashSet<String>) {
    if path().exists() { std::thread::spawn(move || if on() { with(|db| keep_only(db, &urls)); } else { clear() }); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_found_by_what_it_said_until_forgotten() {
        let db = prepare(Connection::open_in_memory().unwrap()).unwrap();
        put(&db, "https://a.com/", "The recipe needs açafrão and two eggs").unwrap();
        put(&db, "https://b.com/", "Trains to Porto").unwrap();
        put(&db, "https://b.com/", "Trains to Lisbon").unwrap();
        let urls = |q: &str| search(&db, q).unwrap().into_iter().map(|r| r.0).collect::<Vec<_>>();
        assert_eq!(urls("eggs ACAFR"), ["https://a.com/"]);
        assert_eq!(urls("trains"), ["https://b.com/"]);
        assert!(urls("porto").is_empty() && urls("eggs trains").is_empty() && urls("  ").is_empty());
        for q in ["\"", "a OR", "text:eggs", "NEAR(", "-eggs*"] { search(&db, q).unwrap(); }
        assert!(search(&db, "eggs").unwrap()[0].1.contains("two eggs"));
        keep_only(&db, &HashSet::from(["https://b.com/".to_string()])).unwrap();
        assert!(urls("eggs").is_empty() && urls("lisbon").len() == 1);
    }
}
