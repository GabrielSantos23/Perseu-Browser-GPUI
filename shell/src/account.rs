//! Perseus accounts (supabase/schema.sql): signing in with a code sent by email, the account's card, and the
//! sync of history, bookmarks, their folders and extensions, sealed before it leaves (vault.rs). The project is Supabase's, spoken to over its REST
//! API; its address and public key are baked in at build time (`PERSEUS_SUPABASE_URL`, `PERSEUS_SUPABASE_KEY`)
//! or, in a dev run, read from the environment. The session is kept in the profile, sealed to the Windows account.
use serde_json::{json, Value};
use std::collections::HashSet;

const URL: Option<&str> = option_env!("PERSEUS_SUPABASE_URL");
const KEY: Option<&str> = option_env!("PERSEUS_SUPABASE_KEY");

fn config() -> Option<(String, String)> {
    let get = |baked: Option<&str>, name: &str| baked.map(str::to_string).or_else(|| std::env::var(name).ok()).filter(|s| !s.trim().is_empty());
    Some((get(URL, "PERSEUS_SUPABASE_URL")?.trim_end_matches('/').to_string(), get(KEY, "PERSEUS_SUPABASE_KEY")?))
}
pub fn configured() -> bool { config().is_some() }

fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub access: String,
    pub refresh: String,
    /// When `access` runs out, in seconds since the epoch.
    pub expires: u64,
    pub user: String,
    pub email: String,
}

impl Session {
    fn from_auth(v: &Value) -> Result<Session, String> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let user = v.get("user").cloned().unwrap_or(Value::Null);
        let session = Session {
            access: s("access_token"),
            refresh: s("refresh_token"),
            expires: now() + v.get("expires_in").and_then(Value::as_u64).unwrap_or(3600),
            user: user.get("id").and_then(Value::as_str).unwrap_or("").into(),
            email: user.get("email").and_then(Value::as_str).unwrap_or("").into(),
        };
        if session.access.is_empty() || session.user.is_empty() { return Err("The sign-in didn't come back whole. Try again".into()) }
        Ok(session)
    }
    fn text(&self) -> String { json!({"access": self.access, "refresh": self.refresh, "expires": self.expires, "user": self.user, "email": self.email}).to_string() }
    fn parse(text: &str) -> Option<Session> {
        let v: Value = serde_json::from_str(text).ok()?;
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        Some(Session { access: s("access"), refresh: s("refresh"), expires: v.get("expires")?.as_u64()?, user: s("user"), email: s("email") }).filter(|s| !s.refresh.is_empty())
    }
}

fn path() -> std::path::PathBuf { crate::store::profile().join("account.dat") }
pub fn load() -> Option<Session> {
    if crate::store::private() { return None }
    let sealed = std::fs::read(path()).ok()?;
    Session::parse(&String::from_utf8(crate::passwords::dpapi(&sealed, false)?).ok()?)
}
pub fn save(s: &Session) {
    if let Some(sealed) = crate::passwords::dpapi(s.text().as_bytes(), true) { let _ = std::fs::write(path(), sealed); }
}
pub fn forget() {
    let _ = std::fs::remove_file(path());
    let _ = std::fs::remove_file(base_path());
}

/// One call to the project: its answer's JSON, or what went wrong in words a person can read.
fn call(method: &str, route: &str, token: Option<&str>, body: Option<Value>, prefer: Option<&str>) -> Result<Value, String> {
    let (url, key) = config().ok_or("Accounts aren't set up in this build")?;
    let mut req = ureq::request(method, &format!("{url}{route}")).timeout(std::time::Duration::from_secs(20))
        .set("apikey", &key);
    // Only a user's token goes as Authorization: a new-style key (sb_publishable_…) isn't a JWT and is refused there.
    if let Some(t) = token { req = req.set("Authorization", &format!("Bearer {t}")) }
    if let Some(p) = prefer { req = req.set("Prefer", p) }
    let got = match body { Some(b) => req.set("Content-Type", "application/json").send_string(&b.to_string()), None => req.call() };
    match got {
        Ok(r) => { let text = r.into_string().map_err(|e| e.to_string())?; Ok(serde_json::from_str(&text).unwrap_or(Value::Null)) }
        Err(ureq::Error::Status(code, r)) => {
            let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
            let said = ["msg", "error_description", "message"].iter().find_map(|k| v.get(*k).and_then(Value::as_str)).unwrap_or("");
            Err(match (code, said) {
                // The project hasn't run supabase/sealed_sync.sql.
                (_, s) if s.contains("sync_sealed") => "Sync isn't ready on Perseus's servers yet. Nothing was sent".into(),
                (429, _) => "Too many tries. Wait a minute and try again".into(),
                // The project's mail server refused it (its SMTP settings): nothing the person can fix but waiting.
                (_, s) if s.contains("sending") && s.contains("email") => "The code couldn't be emailed. Try again in a few minutes".into(),
                (_, s) if s.contains("expired") || s.contains("invalid") => "That code is wrong or has expired".into(),
                (_, "") => format!("The server said no ({code})"),
                (_, s) => s.to_string(),
            })
        }
        Err(_) => Err("Couldn't reach Perseus's servers. Check your connection".into()),
    }
}

/// Sends a sign-in code to `email` (a new address makes its account).
pub fn send_code(email: &str) -> Result<(), String> {
    call("POST", "/auth/v1/otp", None, Some(json!({"email": email, "create_user": true})), None).map(drop)
}
pub fn verify(email: &str, code: &str) -> Result<Session, String> {
    Session::from_auth(&call("POST", "/auth/v1/verify", None, Some(json!({"type": "email", "email": email, "token": code})), None)?)
}
/// A session good for a few more minutes: renewed with its refresh token when it's about to run out.
pub fn fresh(s: &Session) -> Result<Session, String> {
    if s.expires > now() + 120 { return Ok(s.clone()) }
    Session::from_auth(&call("POST", "/auth/v1/token?grant_type=refresh_token", None, Some(json!({"refresh_token": s.refresh})), None)?)
}
/// The account's card: number, name, joined_at, cohort, title.
pub fn profile(s: &Session) -> Result<Value, String> {
    let rows = call("GET", &format!("/rest/v1/profiles?select=number,name,joined_at,cohort,title&id=eq.{}", s.user), Some(&s.access), None, None)?;
    rows.get(0).cloned().ok_or("The account's card wasn't found".into())
}
pub fn rename(s: &Session, name: &str) -> Result<(), String> {
    call("PATCH", &format!("/rest/v1/profiles?id=eq.{}", s.user), Some(&s.access), Some(json!({"name": name})), None).map(drop)
}
pub fn sign_out(s: &Session) { let _ = call("POST", "/auth/v1/logout", Some(&s.access), None, None); }
/// What the other computers synced, opened.
pub struct Synced {
    pub docs: Vec<(String, Value)>,
    pub code: String,
    /// The code came with this pull (made now, or typed): not what this computer last synced with.
    pub new_code: bool,
}
fn rows(s: &Session, table: &str) -> Result<Vec<(String, Value)>, String> {
    let rows = call("GET", &format!("/rest/v1/{table}?select=kind,data"), Some(&s.access), None, None)?;
    Ok(rows.as_array().into_iter().flatten().filter_map(|r| Some((r.get("kind")?.as_str()?.to_string(), r.get("data")?.clone()))).collect())
}
/// Every document opened with `code`, or None when one doesn't: another code sealed it.
fn opened(rows: &[(String, Value)], code: &str, user: &str) -> Option<Vec<(String, Value)>> {
    rows.iter().map(|(k, d)| Some((k.clone(), crate::vault::open(code, user, k, d.as_str()?)?))).collect()
}
/// The synced documents; Ok(None) when they need a recovery code this computer doesn't have. `typed`: one to try. The
/// first computer to come makes the code, and brings over what versions up to 0.1.45 left unsealed.
pub fn pull(s: &Session, typed: Option<String>) -> Result<Option<Synced>, String> {
    let sealed = rows(s, "sync_sealed")?;
    let new_code = typed.is_some();
    let kept = if new_code { None } else { crate::vault::load(&s.user).map(|(c, _)| c) };
    let (docs, code, new_code) = if sealed.is_empty() {
        let fresh = kept.is_none();
        let code = kept.or(typed).or_else(crate::vault::new_code).ok_or("Couldn't make a recovery code")?;
        (rows(s, "sync_items")?, code, fresh)
    } else {
        let Some(code) = kept.or(typed) else { return Ok(None) };
        let Some(docs) = opened(&sealed, &code, &s.user) else { return Ok(None) };
        (docs, code, new_code)
    };
    // Before anything is sealed with it. One that was typed is written down somewhere already.
    if new_code && !crate::vault::save(&s.user, &code, !sealed.is_empty()) { return Err("Couldn't keep the recovery code on this computer".into()) }
    Ok(Some(Synced { docs, code, new_code }))
}
pub fn push(s: &Session, code: &str, docs: &[(String, Value)]) -> Result<(), String> {
    let sealed: Option<Vec<Value>> = docs.iter().map(|(k, d)| Some(json!({"kind": k, "data": crate::vault::seal(code, &s.user, k, d)?}))).collect();
    let sealed = sealed.ok_or("Couldn't encrypt what's synced. Nothing was sent")?;
    call("POST", "/rest/v1/sync_sealed?on_conflict=user_id,kind", Some(&s.access), Some(Value::Array(sealed)), Some("resolution=merge-duplicates,return=minimal"))?;
    // What versions up to 0.1.45 left readable, now that it's sealed; one still in use puts it back, so every time.
    call("DELETE", &format!("/rest/v1/sync_items?user_id=eq.{}", s.user), Some(&s.access), None, None).map(drop)
}
/// Start over, with the code lost: what's in the cloud goes, as nothing opens it. What's on the computers stays.
pub fn wipe(s: &Session) -> Result<(), String> {
    call("DELETE", &format!("/rest/v1/sync_sealed?user_id=eq.{}", s.user), Some(&s.access), None, None).map(drop)
}

// ---------------------------------------------------------------- merging

/// A three-way merge by key: what both have is joined (`both`), what one side has new is kept, and what was there at
/// the last sync (`base`) but one side no longer has was deleted there, so it goes from the other side too.
pub fn merge3<T: Clone>(base: &HashSet<String>, local: &[T], remote: &[T], key: impl Fn(&T) -> String, both: impl Fn(&T, &T) -> T) -> Vec<T> {
    let mut out = Vec::with_capacity(local.len().max(remote.len()));
    let mut seen = HashSet::new();
    for l in local {
        let k = key(l);
        if !seen.insert(k.clone()) { continue }
        match remote.iter().find(|r| key(r) == k) {
            Some(r) => out.push(both(l, r)),
            None if base.contains(&k) => {}
            None => out.push(l.clone()),
        }
    }
    for r in remote {
        let k = key(r);
        if seen.insert(k.clone()) && !base.contains(&k) { out.push(r.clone()) }
    }
    out
}

fn base_path() -> std::path::PathBuf { crate::store::profile().join("sync_base.json") }
/// The keys each kind had at the last sync.
pub fn load_base() -> std::collections::HashMap<String, HashSet<String>> {
    serde_json::from_str(&std::fs::read_to_string(base_path()).unwrap_or_default()).unwrap_or_default()
}
pub fn save_base(base: &std::collections::HashMap<String, HashSet<String>>) {
    let _ = std::fs::write(base_path(), serde_json::to_string(base).unwrap_or_default());
}

pub fn history_doc(v: &[crate::store::Visit]) -> Value {
    Value::Array(v.iter().map(|v| json!({"u": v.url, "t": v.title, "n": v.visits, "l": v.last})).collect())
}
pub fn history_of(doc: &Value) -> Vec<crate::store::Visit> {
    doc.as_array().into_iter().flatten().filter_map(|v| Some(crate::store::Visit {
        url: v.get("u")?.as_str()?.into(), title: v.get("t").and_then(Value::as_str).unwrap_or("").into(),
        visits: v.get("n").and_then(Value::as_u64).unwrap_or(1) as u32, last: v.get("l").and_then(Value::as_u64).unwrap_or(0),
    })).filter(|v| v.url.starts_with("http")).collect()
}
pub fn marks_doc(v: &[crate::store::Bookmark]) -> Value {
    Value::Array(v.iter().map(|b| json!({"u": b.url, "t": b.title, "f": b.folder, "i": b.icon_only})).collect())
}
pub fn marks_of(doc: &Value) -> Vec<crate::store::Bookmark> {
    doc.as_array().into_iter().flatten().filter_map(|b| Some(crate::store::Bookmark {
        url: b.get("u")?.as_str()?.into(), title: b.get("t").and_then(Value::as_str).unwrap_or("").into(),
        folder: b.get("f").and_then(Value::as_str).unwrap_or("").into(), icon_only: b.get("i").and_then(Value::as_bool).unwrap_or(false),
    })).collect()
}
pub fn strings_of(doc: &Value) -> Vec<String> { doc.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).collect() }
/// Extensions as `[{id, name}]`: only the Web Store's, which another computer can add by their id.
pub fn exts_of(doc: &Value) -> Vec<(String, String)> {
    doc.as_array().into_iter().flatten().filter_map(|e| Some((e.get("id")?.as_str()?.to_string(), e.get("name").and_then(Value::as_str).unwrap_or("").to_string())))
        .filter(|(id, _)| crate::ext::is_extension_id(id)).collect()
}
pub fn exts_doc(v: &[(String, String)]) -> Value { Value::Array(v.iter().map(|(id, n)| json!({"id": id, "name": n})).collect()) }
pub fn store_exts() -> Vec<(String, String)> {
    crate::ext::installed().into_iter()
        .filter(|e| !crate::ext::is_bundled(e) && e.dir.file_name().is_some_and(|n| n.to_string_lossy() == e.id))
        .map(|e| (e.id, e.name)).collect()
}

/// The settings that sync, joined: what changed here since the last sync (`base`, "key=value") wins, else what the
/// others have. At a first sync, what isn't at its default here counts as changed. A key or value unknown is left out.
pub fn join_settings(base: &HashSet<String>, local: impl Fn(&str) -> String, remote: &Value) -> Vec<(&'static str, String)> {
    crate::settings::DEFAULTS.iter().filter(|(k, _)| crate::settings::SYNCED.contains(k)).map(|(k, default)| {
        let here = local(k);
        let known = base.iter().any(|b| b.split_once('=').is_some_and(|(n, _)| n == *k));
        let changed = if known { !base.contains(&format!("{k}={here}")) } else { here != *default };
        let there = remote.get(k).and_then(Value::as_str).filter(|v| !v.contains(['\n', '\r'])).map(str::to_string);
        (*k, if changed { here } else { there.unwrap_or(here) })
    }).collect()
}

/// A saved password as the last sync's list has it: the file isn't sealed, so not which site or account it is.
pub fn login_key(l: &crate::passwords::Login) -> String { crate::passwords::sha1(&format!("{}\n{}", l.origin, l.user)) }
/// The saved passwords, joined: of two for one account, the one changed last.
pub fn join_logins(base: &HashSet<String>, local: &[crate::passwords::Login], remote: &[crate::passwords::Login]) -> Vec<crate::passwords::Login> {
    merge3(base, local, remote, login_key, |a, b| if b.at > a.at { b.clone() } else { a.clone() })
}
pub fn logins_doc(v: &[crate::passwords::Login]) -> Value {
    Value::Array(v.iter().map(|l| json!({"o": l.origin, "u": l.user, "p": l.pass, "a": l.at})).collect())
}
pub fn logins_of(doc: &Value) -> Vec<crate::passwords::Login> {
    let s = |l: &Value, k: &str| l.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    doc.as_array().into_iter().flatten().filter_map(|l| Some(crate::passwords::Login {
        origin: crate::passwords::origin(&s(l, "o"))?, user: s(l, "u"), pass: Some(s(l, "p")).filter(|p| !p.is_empty())?, at: l.get("a").and_then(Value::as_u64).unwrap_or(0),
    })).collect()
}

use crate::store::Space;
/// What the others did to the spaces (name, icon, color), told apart by name: those here to rename (one gone and one
/// come with the same icon and color), to delete, and to add.
pub fn space_changes(base: &HashSet<String>, local: &[Space], remote: &[Space]) -> (Vec<(usize, String)>, Vec<usize>, Vec<Space>) {
    let has = |list: &[Space], name: &str| list.iter().any(|s| s.0 == name);
    let mut gone: Vec<usize> = (0..local.len()).filter(|&i| base.contains(&local[i].0) && !has(remote, &local[i].0)).collect();
    let mut new: Vec<Space> = remote.iter().filter(|s| !base.contains(&s.0) && !has(local, &s.0)).cloned().collect();
    let mut renamed = vec![];
    new.retain(|s| match gone.iter().position(|&i| (&local[i].1, local[i].2) == (&s.1, s.2)) {
        Some(at) => { renamed.push((gone.remove(at), s.0.clone())); false }
        None => true,
    });
    (renamed, gone, new)
}
pub fn spaces_doc(v: &[Space]) -> Value { Value::Array(v.iter().map(|(n, i, c, ..)| json!({"n": n, "i": i, "c": c})).collect()) }
pub fn spaces_of(doc: &Value) -> Vec<Space> {
    doc.as_array().into_iter().flatten().take(50).filter_map(|s| Some((
        s.get("n")?.as_str().map(str::trim).filter(|n| !n.is_empty())?.to_string(), s.get("i").and_then(Value::as_str).unwrap_or("sparkle").into(), s.get("c").and_then(Value::as_u64).unwrap_or(0) as usize, String::new(), String::new(),
    ))).collect()
}

/// Every computer's open tabs, `{name: {"at", "tabs": [{u, t}]}}`, with this one's as they are now. One not heard from
/// in 30 days goes.
pub fn tabs_doc(remote: &Value, me: &str, tabs: &[crate::store::SavedTab], now: u64) -> Value {
    let mut all = remote.as_object().cloned().unwrap_or_default();
    all.retain(|_, d| d.get("at").and_then(Value::as_u64).is_some_and(|at| at + 30 * 86_400 > now));
    let open: Vec<_> = tabs.iter().filter(|t| t.url.starts_with("http")).take(200).map(|t| json!({"u": t.url, "t": t.title})).collect();
    all.insert(me.into(), json!({"at": now, "tabs": open}));
    Value::Object(all)
}
/// The other computers' tabs for the History page: `[{name, at, tabs: [{url, title, host}]}]`, only web pages.
pub fn other_tabs(doc: &Value, me: &str) -> Value {
    Value::Array(doc.as_object().into_iter().flatten().filter(|(name, _)| *name != me).filter_map(|(name, d)| {
        let tabs: Vec<_> = d.get("tabs")?.as_array()?.iter().filter_map(|t| {
            let url = t.get("u")?.as_str().filter(|u| u.starts_with("http://") || u.starts_with("https://"))?;
            Some(json!({"url": url, "title": t.get("t").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or(url), "host": crate::web::host(url)}))
        }).collect();
        (!tabs.is_empty()).then(|| json!({"name": name, "tabs": tabs}))
    }).collect())
}

/// History joined: the larger count and the later visit, the title of whichever was visited last.
pub fn join_visit(a: &crate::store::Visit, b: &crate::store::Visit) -> crate::store::Visit {
    let newer = if b.last > a.last { b } else { a };
    crate::store::Visit { url: a.url.clone(), title: if newer.title.is_empty() { a.title.clone() } else { newer.title.clone() }, visits: a.visits.max(b.visits), last: a.last.max(b.last) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Visit;

    #[test]
    fn a_three_way_merge_keeps_new_things_and_deletions_from_both_sides() {
        let base: HashSet<String> = ["a", "b", "c"].map(String::from).into();
        let local = ["a", "c", "l"].map(String::from); // b deleted here, l new here
        let remote = ["a", "b", "r"].map(String::from); // c deleted there, r new there
        let out = merge3(&base, &local, &remote, |s| s.clone(), |l, _| l.clone());
        assert_eq!(out, ["a", "l", "r"].map(String::from));
        // A first sync (no base) is a union.
        assert_eq!(merge3(&HashSet::new(), &local, &remote, |s| s.clone(), |l, _| l.clone()), ["a", "c", "l", "b", "r"].map(String::from));
    }

    #[test]
    fn settings_changed_here_win_and_the_rest_follow() {
        let local = |k: &str| match k { "theme" => "light", "tint" => "rose", "text_size" => "2", _ => "" }.to_string();
        let remote = json!({"theme": "dark", "tint": "blue", "text_size": "3", "download_dir": "C:/x", "keymap": "a\nsync=0"});
        let base = HashSet::from(["theme=dark".to_string(), "tint=rose".into(), "keymap=".into()]);
        let out = join_settings(&base, local, &remote);
        let get = |k: &str| out.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("theme"), Some("light"), "changed here");
        assert_eq!(get("tint"), Some("blue"), "changed there");
        assert_eq!(get("text_size"), Some("3"), "new here, still at its default");
        assert_eq!(get("download_dir"), None, "this computer's own");
        assert_eq!(get("keymap"), Some(""), "no line breaks into the settings file");
    }

    #[test]
    fn passwords_join_by_account_and_the_newest_stays() {
        let l = |u: &str, p: &str, at: u64| crate::passwords::Login { origin: "https://a.com".into(), user: u.into(), pass: p.into(), at };
        let (here, there) = ([l("me", "old", 1), l("gone", "x", 1)], [l("me", "new", 2), l("deleted here", "y", 1), l("you", "z", 1)]);
        let base = HashSet::from([login_key(&here[0]), login_key(&here[1]), login_key(&there[1])]);
        assert_eq!(join_logins(&base, &here, &there), [l("me", "new", 2), l("you", "z", 1)]);
        assert_eq!(logins_of(&logins_doc(&here)), here);
        assert!(logins_of(&json!([{"o": "javascript:x", "u": "", "p": "1"}, {"o": "https://a.com", "u": "", "p": ""}])).is_empty());
    }

    #[test]
    fn spaces_are_added_renamed_and_deleted_from_afar() {
        let s = |n: &str, c: usize| (n.to_string(), "sparkle".to_string(), c, String::new(), String::new());
        let base = HashSet::from(["Home", "Work", "Old"].map(String::from));
        let local = [s("Home", 0), s("Work", 1), s("Old", 2), s("Mine", 3)];
        let remote = spaces_of(&spaces_doc(&[s("Home", 0), s("Job", 1), s("New", 4)]));
        assert_eq!(space_changes(&base, &local, &remote), (vec![(1, "Job".into())], vec![2], vec![s("New", 4)]));
        assert_eq!(space_changes(&HashSet::new(), &local, &[s("Home", 5)]), (vec![], vec![], vec![]), "a first sync deletes nothing");
    }

    #[test]
    fn each_computer_keeps_its_own_tabs() {
        let tab = |u: &str| crate::store::SavedTab { url: u.into(), title: "T".into(), pinned: false, active: false, space: 0, muted: false };
        let day = 86_400;
        let doc = tabs_doc(&json!({"A": {"at": 40 * day, "tabs": [{"u": "https://a.com"}, {"u": "file:///c:/x"}]}, "Old": {"at": day, "tabs": []}}), "B", &[tab("https://b.com"), tab("perseus:x")], 41 * day);
        assert_eq!(doc["B"]["tabs"].as_array().unwrap().len(), 1);
        assert!(doc.get("Old").is_none());
        let others = other_tabs(&doc, "B");
        assert_eq!((others[0]["name"].as_str(), others[0]["tabs"].as_array().unwrap().len(), others.as_array().unwrap().len()), (Some("A"), 1, 1));
    }

    #[test]
    fn visits_join_and_docs_round_trip() {
        let a = Visit { url: "https://a.com/".into(), title: "Old".into(), visits: 3, last: 10 };
        let b = Visit { url: "https://a.com/".into(), title: "New".into(), visits: 2, last: 20 };
        assert_eq!(join_visit(&a, &b), Visit { url: "https://a.com/".into(), title: "New".into(), visits: 3, last: 20 });
        assert_eq!(history_of(&history_doc(&[a.clone()])), vec![a]);
        assert!(history_of(&json!([{"u": "javascript:alert(1)"}])).is_empty(), "only web pages come in");
        let m = crate::store::Bookmark { url: "https://b.com".into(), title: "B".into(), folder: "Work".into(), icon_only: true };
        assert_eq!(marks_of(&marks_doc(&[m.clone()])), vec![m]);
        assert_eq!(exts_of(&json!([{"id": "nngceckbapebfimnlniiiahkandclblb", "name": "Bitwarden"}, {"id": "../x"}])).len(), 1);
    }

    #[test]
    fn synced_documents_open_all_together_or_ask_for_the_code() {
        let (a, b) = (crate::vault::new_code().unwrap(), crate::vault::new_code().unwrap());
        let row = |code: &str, k: &str| (k.to_string(), json!(crate::vault::seal(code, "me", k, &json!(["x"])).unwrap()));
        assert_eq!(opened(&[row(&a, "history"), row(&a, "folders")], &a, "me").unwrap()[1], ("folders".into(), json!(["x"])));
        assert!(opened(&[row(&a, "history"), row(&b, "folders")], &a, "me").is_none());
        assert!(opened(&[("history".into(), json!([]))], &a, "me").is_none(), "an unsealed one isn't taken");
    }

    #[test]
    fn a_session_survives_its_file_and_needs_a_whole_answer() {
        let s = Session { access: "a".into(), refresh: "r".into(), expires: 5, user: "u".into(), email: "e@x.com".into() };
        assert_eq!(Session::parse(&s.text()), Some(s));
        assert!(Session::from_auth(&json!({"access_token": "a"})).is_err());
        let ok = Session::from_auth(&json!({"access_token": "a", "refresh_token": "r", "expires_in": 60, "user": {"id": "u", "email": "e"}})).unwrap();
        assert_eq!((ok.user.as_str(), ok.email.as_str()), ("u", "e"));
    }
}
