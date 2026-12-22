//! Context awareness (Settings › Assistant): with it on, the title of what was in front, noted every 30 seconds on this
//! computer for a week, so the assistant can say what the person was doing. Titles only; never a private window's.
use super::*;
use std::sync::LazyLock;

const WEEK: u64 = 7 * 86_400;
/// `{app, title, from, to}`, oldest first.
static KEPT: LazyLock<Mutex<Vec<Value>>> = LazyLock::new(|| Mutex::new(std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()));
fn file() -> PathBuf { dir().join("activity.json") }

/// Notes what is in front; whether that was something new.
pub fn look() -> bool {
    let Some(w) = computer::front() else { return false };
    let mut title = w.title;
    if let Some(win) = wins::all().iter().find(|x| x.hwnd.get() == w.hwnd) {
        if win.private { return false }
        let m = win.model.borrow();
        let Some(t) = m.tab(m.active).filter(|t| t.url.starts_with("http")) else { return false };
        title = format!("{} ({})", t.title, crate::web::host(&t.url));
    }
    let mut all = KEPT.lock().unwrap();
    let new = add(&mut all, &w.app, &title, now());
    write(file(), &json!(*all).to_string());
    new
}
fn add(all: &mut Vec<Value>, app: &str, title: &str, at: u64) -> bool {
    let low = title.to_lowercase();
    if title.is_empty() || ["inprivate", "incognito", "anônima", "private browsing", "navegação privativa"].iter().any(|p| low.contains(p)) { return false }
    let same = all.last().is_some_and(|l| l["app"] == app && l["title"] == title && at.saturating_sub(l["to"].as_u64().unwrap_or(0)) < 120);
    if same { if let Some(l) = all.last_mut() { l["to"] = at.into() } } else { all.push(json!({"app": app, "title": cut(title, 160), "from": at, "to": at})) }
    all.retain(|e| at.saturating_sub(e["to"].as_u64().unwrap_or(0)) < WEEK);
    !same
}
/// The last `n`, newest first.
pub fn recent(n: usize) -> Vec<Value> { KEPT.lock().unwrap().iter().rev().take(n).cloned().collect() }
/// The last `hours`, for the assistant.
pub fn since(hours: u64) -> String {
    let (now, at) = (now(), |e: &Value, k: &str| e[k].as_u64().unwrap_or(0));
    let lines: Vec<String> = KEPT.lock().unwrap().iter().filter(|e| at(e, "to") > now.saturating_sub(hours.saturating_mul(3600)))
        .map(|e| format!("{} min ago, for {} min: {}: {}", now.saturating_sub(at(e, "from")) / 60, (at(e, "to") - at(e, "from")) / 60 + 1, text(e, "app"), text(e, "title"))).collect();
    if lines.is_empty() { "Nothing noted in that time.".into() } else { lines.join("\n") }
}
pub fn clear() { KEPT.lock().unwrap().clear(); let _ = std::fs::remove_file(file()); }

#[test]
fn the_same_title_is_one_line_and_private_ones_none() {
    let mut all = vec![];
    assert!(add(&mut all, "notepad", "a.txt", 1000));
    assert!(!add(&mut all, "notepad", "a.txt", 1030));
    assert!(!add(&mut all, "msedge", "News - InPrivate", 1060));
    assert_eq!((all.len(), all[0]["to"].as_u64()), (1, Some(1030)));
    assert!(add(&mut all, "notepad", "b.txt", 1000 + WEEK + 40));
    assert_eq!(all.len(), 1);
}
