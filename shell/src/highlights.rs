//! Highlights: what the person marked in a page, with a note or none, painted again when the page comes back
//! (page_scripts/highlight.js) and listed at perseus://highlights. In the profile's highlights.json.
use serde_json::{json, Value};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: u64,
    pub url: String,
    pub title: String,
    /// As it's read, and without its spaces, which is how the page is searched for it.
    pub text: String,
    pub find: String,
    /// How many times the page says the same before it.
    pub n: u32,
    pub note: String,
}

static ALL: Mutex<Option<Vec<Mark>>> = Mutex::new(None);
impl Mark {
    fn json(&self) -> Value { json!({"id": self.id, "url": self.url, "title": self.title, "text": self.text, "find": self.find, "n": self.n, "note": self.note}) }
    fn of(v: &Value) -> Option<Mark> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        Some(Mark { id: v.get("id")?.as_u64()?, url: s("url"), title: s("title"), text: s("text"), find: s("find"), n: v.get("n").and_then(Value::as_u64).unwrap_or(0) as u32, note: s("note") }).filter(|m| !m.find.is_empty())
    }
}
fn list(all: &[Mark]) -> String { Value::Array(all.iter().map(Mark::json).collect()).to_string() }

/// The one to scroll to once its page is in (`perseus://highlights`, a click).
static SHOW: Mutex<Option<u64>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Vec<Mark>) -> R) -> R {
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    f(all.get_or_insert_with(|| {
        let text = crate::store::read_pref("highlights.json");
        let Ok(Value::Array(all)) = serde_json::from_str(&text) else {
            // One that can't be read is put aside, not written over.
            if !text.trim().is_empty() { crate::store::write_pref("highlights.broken.json", &text) }
            return vec![];
        };
        all.iter().filter_map(Mark::of).collect()
    }))
}
fn save(all: &[Mark]) { crate::store::write_pref("highlights.json", &list(all)) }

/// A page's place in the list: its address, whatever part of it is shown.
pub fn page(url: &str) -> &str { url.split('#').next().unwrap_or(url) }

/// What the page's script found selected (`{text, find, n}`), kept.
pub fn add(url: &str, title: &str, note: &str, found: &str) -> bool {
    let Ok(mut v) = serde_json::from_str::<Value>(found) else { return false };
    if !v.is_object() { return false }
    let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    (v["id"], v["url"], v["title"], v["note"]) = (id.into(), page(url).into(), title.into(), note.trim().into());
    let Some(mark) = Mark::of(&v) else { return false };
    with(|all| { all.push(mark); save(all) });
    true
}
/// `id`'s page, as it goes.
pub fn remove(id: u64) -> Option<String> {
    with(|all| { let at = all.iter().position(|m| m.id == id)?; let m = all.remove(at); save(all); Some(m.url) })
}
pub fn note(id: u64, note: &str) -> Option<String> {
    with(|all| { let m = all.iter_mut().find(|m| m.id == id)?; m.note = note.trim().into(); let url = m.url.clone(); save(all); Some(url) })
}
/// `id`'s page, which scrolls to it as it comes in.
pub fn show(id: u64) -> Option<String> {
    let url = with(|all| all.iter().find(|m| m.id == id).map(|m| m.url.clone()))?;
    *SHOW.lock().unwrap() = Some(id);
    Some(url)
}
pub fn json() -> String { with(|all| list(all)) }

/// What the page at `url` runs to show its marks; none when it has none (`always`: to take the last one away). The
/// notes stay out of it: the page could read them.
pub fn script(url: &str, always: bool) -> Option<String> {
    let mut show = SHOW.lock().unwrap();
    let marks: Vec<_> = with(|all| all.iter().filter(|m| m.url == page(url)).map(|m| json!({"id": m.id, "find": m.find, "n": m.n, "note": !m.note.is_empty()})).collect());
    if marks.is_empty() && !always { return None }
    let to = show.take_if(|id| marks.iter().any(|m| m["id"] == *id)).unwrap_or(0);
    Some(run(&json!({"marks": marks, "show": to})))
}
/// What it runs to say what's selected in it.
pub fn ask() -> String { run(&json!({"add": true})) }
fn run(what: &Value) -> String { include_str!("page_scripts/highlight.js").replace("__WHAT__", &what.to_string()) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_shows_its_own_marks_and_not_their_notes() {
        *ALL.lock().unwrap() = Some(vec![
            Mark { id: 1, url: "https://a.com/x".into(), title: "X".into(), text: "two words".into(), find: "twowords".into(), n: 1, note: "secret".into() },
            Mark { id: 2, url: "https://b.com/".into(), title: "B".into(), text: "b".into(), find: "b".into(), n: 0, note: String::new() },
        ]);
        let s = script("https://a.com/x#part", false).unwrap();
        assert!(s.contains("twowords") && s.contains("\"note\":true") && !s.contains("secret") && !s.contains("\"id\":2"));
        assert!(script("https://c.com/", false).is_none() && script("https://c.com/", true).is_some());
        assert_eq!(show(2).as_deref(), Some("https://b.com/"));
        assert!(script("https://a.com/x", false).unwrap().contains("\"show\":0"));
        assert!(script("https://b.com/", false).unwrap().contains("\"show\":2"));
        assert_eq!(with(|all| Mark::of(&all[0].json())), with(|all| Some(all[0].clone())));
        assert!(!add("https://a.com/", "", "", "{}") && !add("https://a.com/", "", "", "x"));
    }
}
