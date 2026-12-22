//! The assistant beside the page (ui/chat.luau): conversations with a model the person brought (a key, a local server,
//! or the Claude Code or Codex on this computer), which can read and use the page, open files they shared, run a
//! command they approved. This holds the conversations and their settings; `drive.rs` talks to the models, `tools.rs`
//! does what they ask, each through `Ctx::ask` when it takes the person's word.
//!
//! Runs happen on threads of their own; the windows hear of it through `poll`, which the interface's thread calls.
use crate::{store, wins::{self, Win}, zgx_host::{setting, Actions as _}};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, mpsc, Arc, Mutex, MutexGuard, OnceLock},
    time::{Duration, Instant},
};

mod aware;
mod computer;
mod drive;
mod mcp;
mod tools;

#[derive(Default, Clone)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub at: u64,
    pub project: String,
    /// What the panel shows, oldest first: `{k: user|text|step|error|stopped, …}`.
    pub items: Vec<Value>,
    /// The same as one provider's API takes it, `{kind, messages}`: only ever added to.
    pub wire: Value,
    /// A command-line engine's own session, `{provider, id}`.
    pub session: Value,
    pub archived: bool,
    /// Answered since it was last looked at.
    pub unread: bool,
}

struct Run {
    n: u64,
    cancel: Arc<AtomicBool>,
    /// What the person said while it ran, for its next step.
    steer: Vec<String>,
    /// The window and tab it is using, once it does more than read.
    tab: Option<(u32, u32)>,
    /// The Windows app it is using.
    computer: String,
    asking: HashMap<String, mpsc::Sender<String>>,
}

#[derive(Default)]
struct State {
    loaded: bool,
    config: Value,
    chats: HashMap<String, Chat>,
    runs: HashMap<String, Run>,
    /// What each chat was allowed for as long as Perseus runs: `site:…`, `folder:…`, `server:…`, `app:…`.
    grants: HashMap<String, Vec<String>>,
    predicted: HashMap<String, String>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
/// Counted up as the settings or the list of chats change, as any chat does, as what is being used does.
static LISTS: AtomicU64 = AtomicU64::new(1);
static CHATS: AtomicU64 = AtomicU64::new(1);
static RUNS: AtomicU64 = AtomicU64::new(1);
fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.into() } else { s.chars().take(n - 1).chain(['…']).collect() }
}
/// Answered, for a word about it when no one was looking: chat, title.
static DONE: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);
type Job = Box<dyn FnOnce(&Rc<Win>) + Send>;
static JOBS: Mutex<Vec<(u32, Job)>> = Mutex::new(vec![]);

pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }
pub fn dir() -> PathBuf { store::profile().join("assistant") }
/// A chat's own folder: what it makes and what is attached to it.
pub fn chat_dir(chat: &str) -> PathBuf {
    let d = dir().join("files").join(chat);
    let _ = std::fs::create_dir_all(&d);
    d
}
fn write(path: PathBuf, body: &str) {
    if let Some(p) = path.parent() { let _ = std::fs::create_dir_all(p); }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, body).is_ok() { let _ = std::fs::rename(tmp, path); }
}
pub fn text(v: &Value, key: &str) -> String { v[key].as_str().unwrap_or_default().to_string() }
pub fn cut(s: &str, most: usize) -> String {
    match s.char_indices().nth(most) { Some((i, _)) => s[..i].to_string() + "\n[…]", None => s.to_string() }
}
fn bump(which: &[&AtomicU64]) { for v in which { v.fetch_add(1, Relaxed); } }

fn state() -> MutexGuard<'static, State> {
    let mut s = STATE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if !s.loaded {
        s.loaded = true;
        s.config = std::fs::read_to_string(dir().join("config.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(first_config);
        for f in std::fs::read_dir(dir().join("chats")).into_iter().flatten().flatten() {
            let Some(v) = std::fs::read_to_string(f.path()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
            let c = Chat { id: text(&v, "id"), title: text(&v, "title"), at: v["at"].as_u64().unwrap_or(0), project: text(&v, "project"),
                items: v["items"].as_array().cloned().unwrap_or_default(), wire: v["wire"].clone(), session: v["session"].clone(), archived: v["archived"] == true, unread: v["unread"] == true };
            if !c.id.is_empty() { s.chats.insert(c.id.clone(), c); }
        }
    }
    s
}

/// Everything that is a list: providers, loadouts, folders… Desktop, Documents and Downloads wait to be asked for.
fn first_config() -> Value {
    let home = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default());
    let folders: Vec<_> = ["Desktop", "Documents", "Downloads"].iter()
        .map(|n| (n, home.join(n))).filter(|(_, p)| p.is_dir())
        .map(|(n, p)| json!({"id": n, "path": p, "level": "ask"})).collect();
    let mut c = json!({});
    for l in LISTS_KEPT { c[*l] = json!([]) }
    c["folders"] = folders.into();
    c
}
const LISTS_KEPT: &[&str] = &["providers", "loadouts", "folders", "apps", "servers", "skills", "memory", "projects", "automations", "dismissed"];

pub fn config(key: &str) -> Vec<Value> { state().config[key].as_array().cloned().unwrap_or_default() }

/// A change to a list: `{list, id, item}` puts it (over the one of that id, its other fields kept), `{list, id}` takes
/// it out. A key or token is kept sealed for this Windows account.
fn edit(v: &Value) {
    let (list, id) = (text(v, "list"), text(v, "id"));
    if !LISTS_KEPT.contains(&list.as_str()) || id.is_empty() { return }
    {
        let mut s = state();
        change(&mut s.config, &list, &id, &v["item"]);
        write(dir().join("config.json"), &s.config.to_string());
    }
    bump(&[&LISTS]);
    if list == "servers" { mcp::forget(&id) }
}
fn change(c: &mut Value, list: &str, id: &str, item: &Value) {
    if !c[list].is_array() { c[list] = json!([]) }
    let Some(all) = c[list].as_array_mut() else { return };
    let at = all.iter().position(|x| x["id"] == id);
    let Some(item) = item.as_object() else { if let Some(i) = at { all.remove(i); } return };
    let mut kept = at.map(|i| all[i].clone()).unwrap_or_else(|| json!({}));
    for (k, x) in item {
        kept[k] = if k == "key" || k == "token" { x.as_str().and_then(seal).into() } else { x.clone() };
    }
    kept["id"] = id.into();
    match at { Some(i) => all[i] = kept, None => all.push(kept) }
}
fn seal(key: &str) -> Option<String> {
    use base64::Engine as _;
    if key.trim().is_empty() { return None }
    crate::passwords::dpapi(key.trim().as_bytes(), true).map(|b| base64::engine::general_purpose::STANDARD.encode(b))
}
pub fn unseal(sealed: &Value) -> Option<String> {
    use base64::Engine as _;
    let b = base64::engine::general_purpose::STANDARD.decode(sealed.as_str()?).ok()?;
    String::from_utf8(crate::passwords::dpapi(&b, false)?).ok()
}

/// The providers, the engines found on this computer first: those need no key.
pub fn providers() -> Vec<Value> {
    let mut all = drive::engines();
    all.extend(config("providers"));
    all
}

/// What Settings and the panel know of it all. Keys stay here: only that there is one is told.
fn lists_json() -> String {
    let mut c = { state().config.clone() };
    c["providers"] = providers().into();
    for list in ["providers", "servers"] {
        for x in c[list].as_array_mut().into_iter().flatten() {
            let has = x["key"].is_string() || x["token"].is_string();
            if let Some(o) = x.as_object_mut() { o.remove("key"); o.remove("token"); o.insert("has_key".into(), has.into()); }
        }
    }
    let s = state();
    let mut chats: Vec<&Chat> = s.chats.values().collect();
    chats.sort_by_key(|c| std::cmp::Reverse(c.at));
    c["chats"] = chats.iter().map(|c| json!({"id": c.id, "title": c.title, "at": c.at, "project": c.project, "running": s.runs.contains_key(&c.id), "archived": c.archived, "unread": c.unread})).collect();
    c["aware"] = aware::recent(12).into();
    c.to_string()
}
fn chat_json(id: &str) -> String {
    let s = state();
    let Some(c) = s.chats.get(id) else { return json!({"id": "", "for": id, "items": [], "running": false}).to_string() };
    let run = s.runs.get(id);
    json!({"id": c.id, "for": id, "title": c.title, "project": c.project, "items": c.items, "running": run.is_some(), "predicted": s.predicted.get(id),
        "waiting": run.is_some_and(|r| !r.asking.is_empty())}).to_string()
}
fn runs_json(win: u32) -> String {
    let s = state();
    json!(s.runs.iter().filter_map(|(id, r)| {
        let tab = r.tab.filter(|(w, _)| *w == win).map(|(_, t)| t);
        (tab.is_some() || !r.computer.is_empty()).then(|| json!({"chat": id, "tab": tab, "app": r.computer}))
    }).collect::<Vec<_>>()).to_string()
}

fn save_chat(s: &State, id: &str) {
    if setting("ai_chats") != "1" { return }
    if let Some(c) = s.chats.get(id) {
        write(dir().join("chats").join(format!("{id}.json")), &json!({"id": c.id, "title": c.title, "at": c.at, "project": c.project, "items": c.items, "wire": c.wire, "session": c.session, "archived": c.archived, "unread": c.unread}).to_string());
    }
}

// ---------------------------------------------------------------- a run

/// One answer being worked on. Everything it shows goes through here, and nothing does once it has been stopped.
#[derive(Clone)]
pub struct Ctx {
    pub chat: String,
    pub win: u32,
    n: u64,
    pub cancel: Arc<AtomicBool>,
    pub pages: Arc<Mutex<HashMap<u32, tools::Page>>>,
    /// The sites the person named in this chat: going there needs no other word.
    pub known: Arc<Vec<String>>,
    /// What this answer took in: the tokens a provider had cached, of all it read.
    pub used: Arc<Mutex<(u64, u64)>>,
}

const STOPPED: &str = "Stopped by the user";

impl Ctx {
    pub fn stopped(&self) -> bool { self.cancel.load(Relaxed) }
    /// The chat, while this run is still its run.
    fn with<T>(&self, f: impl FnOnce(&mut Chat, &mut Run) -> T) -> Option<T> {
        let mut s = state();
        let s = &mut *s;
        let run = s.runs.get_mut(&self.chat).filter(|r| r.n == self.n && !r.cancel.load(Relaxed))?;
        let out = f(s.chats.get_mut(&self.chat)?, run);
        bump(&[&CHATS]);
        Some(out)
    }
    /// More of the answer's words: onto the last text, or a new one after a step.
    pub fn say(&self, more: &str) {
        self.with(|c, _| match c.items.last_mut() {
            Some(l) if l["k"] == "text" => l["text"] = format!("{}{more}", l["text"].as_str().unwrap_or_default()).into(),
            _ => if !more.trim().is_empty() { c.items.push(json!({"k": "text", "text": more.trim_start()})) },
        });
    }
    pub fn fail(&self, what: &str, arg: &str, detail: &str) {
        self.with(|c, _| c.items.push(json!({"k": "error", "text": what, "arg": arg, "detail": cut(detail, 600)})));
    }
    /// A step begins: `verb` is a template of the interface's, `arg` fills it.
    pub fn step(&self, id: &str, verb: &str, arg: &str) {
        self.with(|c, _| c.items.push(json!({"k": "step", "id": id, "verb": verb, "arg": cut(arg, 200), "state": "run", "out": ""})));
    }
    pub fn step_set(&self, id: &str, f: impl FnOnce(&mut Value)) {
        self.with(|c, _| if let Some(i) = c.items.iter_mut().rev().find(|i| i["k"] == "step" && i["id"] == id) { f(i) });
    }
    /// More tokens read, `cached` of them from the provider's cache.
    pub fn took(&self, (cached, all): (u64, u64)) { let mut u = self.used.lock().unwrap(); *u = (u.0 + cached, u.1 + all) }
    /// Who answered, kept on the answer: `{model, effort, plan, cache}` (cache in percent, none when the provider doesn't say).
    pub fn sign(&self, mut by: Value) {
        let (cached, all) = *self.used.lock().unwrap();
        by["cache"] = (all > 0).then(|| cached * 100 / all).into();
        self.with(|c, _| if let Some(l) = c.items.iter_mut().rev().take_while(|i| i["k"] != "user").find(|i| i["k"] == "text") { l["by"] = by });
    }
    /// What it uses from here on: a tab, or a Windows app.
    pub fn using(&self, tab: Option<u32>, app: &str) {
        self.with(|_, r| { if let Some(t) = tab { r.tab = Some((self.win, t)) } r.computer = app.to_string(); });
        bump(&[&RUNS]);
    }
    /// What the person added since the last look.
    pub fn steer(&self) -> Vec<String> {
        self.with(|c, r| {
            for i in c.items.iter_mut().filter(|i| i["wait"] == true) { i["wait"] = false.into() }
            std::mem::take(&mut r.steer)
        }).unwrap_or_default()
    }
    /// Waits for the person's word on the step `id`. `key`: what "for this chat" covers, none when it can't be.
    pub fn ask(&self, id: &str, detail: &str, key: Option<&str>) -> Result<(), String> {
        if self.stopped() { return Err(STOPPED.into()) }
        if key.is_some_and(|k| state().grants.get(&self.chat).is_some_and(|g| g.iter().any(|x| x == k))) { return Ok(()) }
        let (tx, rx) = mpsc::channel();
        self.with(|c, r| {
            r.asking.insert(id.to_string(), tx);
            if let Some(i) = c.items.iter_mut().rev().find(|i| i["id"] == id) { i["state"] = "ask".into(); i["detail"] = cut(detail, 3000).into(); i["always"] = key.is_some().into() }
        }).ok_or(STOPPED)?;
        let from = Instant::now();
        let how = loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(how) => break how,
                Err(mpsc::RecvTimeoutError::Disconnected) => break "no".into(),
                Err(_) if self.stopped() || from.elapsed() > Duration::from_secs(540) => break "no".into(),
                Err(_) => {}
            }
        };
        self.with(|_, r| r.asking.remove(id));
        if let ("chat", Some(k)) = (how.as_str(), key) { state().grants.entry(self.chat.clone()).or_default().push(k.to_string()) }
        if how != "chat" && how != "once" { return Err("The user did not allow this. Don't try it another way: say what you couldn't do.".into()) }
        self.step_set(id, |i| i["state"] = "run".into());
        Ok(())
    }
    pub fn chat(&self) -> Option<Chat> { state().chats.get(&self.chat).cloned() }
    /// What only the models' side keeps (`wire`, `session`), stopped or not.
    pub fn keep(&self, f: impl FnOnce(&mut Chat)) { let mut s = state(); if let Some(c) = s.chats.get_mut(&self.chat) { f(c) } }
}

/// Has the window's own thread do `f`, and waits for what it says.
pub fn on_ui<T: Send + 'static>(win: u32, f: impl FnOnce(&Rc<Win>) -> T + Send + 'static) -> Result<T, String> {
    let (tx, rx) = mpsc::channel();
    JOBS.lock().unwrap().push((win, Box::new(move |w| { let _ = tx.send(f(w)); })));
    rx.recv_timeout(Duration::from_secs(10)).map_err(|_| "The browser window is gone".into())
}

/// The model picked in the panel, `{provider, model, effort}`: its provider, model and effort, or the first there is.
pub fn picked() -> Option<(Value, String, String)> {
    let p: Value = serde_json::from_str(&setting("ai_model")).unwrap_or_default();
    let all = providers();
    let provider = all.iter().find(|x| x["id"] == p["provider"]).or_else(|| all.first())?.clone();
    let model = if provider["id"] == p["provider"] { text(&p, "model") } else { String::new() };
    let model = if model.is_empty() { text(&provider["models"][0], "id") } else { model };
    let effort = text(&p, "effort");
    Some((provider, model, if effort.is_empty() { "medium".into() } else { effort }))
}

/// Its id names files.
fn is_id(s: &str) -> bool { !s.is_empty() && s.len() < 40 && s.bytes().all(|b| b.is_ascii_hexdigit()) }
/// Documents, wherever Windows keeps it (OneDrive moves it).
fn documents() -> Option<PathBuf> {
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KF_FLAG_DEFAULT}};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}
fn new_id() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    format!("{:x}{:04x}{:02x}", now(), std::process::id() & 0xffff, N.fetch_add(1, Relaxed) & 0xff)
}

/// `{chat, text, tabs, files, shot, project}`: said to a chat ("": a new one, an id not known yet: a new one of that id) from window `win`; the chat's id.
/// While it answers, what's said goes to the answer under way.
pub fn send(win: u32, v: &Value) -> Option<String> {
    let said = text(v, "text");
    let (tabs, files) = (v["tabs"].as_array().cloned().unwrap_or_default(), v["files"].as_array().cloned().unwrap_or_default());
    if setting("ai_on") != "1" || (said.trim().is_empty() && files.is_empty()) { return None }
    let mut s = state();
    let s2 = &mut *s;
    let id = Some(text(v, "chat")).filter(|c| is_id(c)).unwrap_or_else(new_id);
    let chat = s2.chats.entry(id.clone()).or_insert_with(|| {
        let title = Some(text(v, "title")).filter(|t| !t.is_empty()).unwrap_or_else(|| short(said.trim().lines().next().unwrap_or_default(), 60));
        Chat { id: id.clone(), title, project: text(v, "project"), ..Default::default() }
    });
    (chat.at, chat.archived) = (now(), false);
    let mut item = json!({"k": "user", "text": said, "at": chat.at, "tabs": tabs, "files": files, "shot": v["shot"] == true});
    s2.predicted.remove(&id);
    if let Some(run) = s2.runs.get_mut(&id) {
        item["wait"] = true.into();
        chat.items.push(item);
        run.steer.push(said);
        bump(&[&CHATS]);
        return Some(id);
    }
    chat.items.push(item);
    drop(s);
    start(win, &id);
    Some(id)
}

/// Works on the last thing said to `chat`.
fn start(win: u32, chat: &str) {
    static N: AtomicU64 = AtomicU64::new(1);
    let (n, cancel) = (N.fetch_add(1, Relaxed), Arc::new(AtomicBool::new(false)));
    let ctx = {
        let mut s = state();
        if s.runs.contains_key(chat) { return }
        let Some(c) = s.chats.get(chat) else { return };
        let known = c.items.iter().filter(|i| i["k"] == "user").flat_map(|i| tools::hosts_in(i["text"].as_str().unwrap_or_default())).collect();
        s.runs.insert(chat.to_string(), Run { n, cancel: cancel.clone(), steer: vec![], tab: None, computer: String::new(), asking: HashMap::new() });
        Ctx { chat: chat.to_string(), win, n, cancel, pages: Default::default(), known: Arc::new(known), used: Default::default() }
    };
    bump(&[&LISTS, &CHATS]);
    std::thread::spawn(move || {
        // A crash in here must not leave the chat working for ever.
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drive::run(&ctx))).is_err() { ctx.fail("Something went wrong in Perseus.", "", "") }
        tools::let_go(&ctx);
        ended(&ctx);
    });
}
fn ended(ctx: &Ctx) {
    let mut s = state();
    if ctx.stopped() || s.runs.get(&ctx.chat).is_none_or(|r| r.n != ctx.n) { save_chat(&s, &ctx.chat); return }
    // Said after its last step: another turn takes it.
    let left = s.runs.remove(&ctx.chat).is_some_and(|r| !r.steer.is_empty());
    let (mut title, mut failed) = (String::new(), false);
    if let Some(c) = s.chats.get_mut(&ctx.chat) {
        for i in c.items.iter_mut() { if let Some(o) = i.as_object_mut() { o.remove("wait"); } }
        close_steps(c);
        (c.at, c.unread) = (now(), true);
        (title, failed) = (c.title.clone(), c.items.last().is_some_and(|i| i["k"] == "error"));
    }
    save_chat(&s, &ctx.chat);
    drop(s);
    bump(&[&LISTS, &CHATS, &RUNS]);
    if left && !failed { return start(ctx.win, &ctx.chat) }
    DONE.lock().unwrap().push((ctx.chat.clone(), title));
    if !failed && setting("ai_predict") == "1" { predict(&ctx.chat) }
}
fn close_steps(c: &mut Chat) {
    for i in c.items.iter_mut() { if i["k"] == "step" && (i["state"] == "run" || i["state"] == "ask") { i["state"] = "stopped".into() } }
}

/// What the person may say next, offered greyed in the field.
fn predict(chat: &str) {
    let Some(c) = ({ state().chats.get(chat).cloned() }) else { return };
    let system = "You guess the next message a person will send in a chat. Reply with that message only: in their language, under 12 words, no quotes. If nothing is likely, reply with a single dash.";
    let Ok(t) = drive::once(system, &drive::transcript(&c.items, 6000)) else { return };
    let t = t.trim().trim_matches('"').to_string();
    let mut s = state();
    if t.len() < 3 || t.lines().count() > 1 || s.runs.contains_key(chat) { return }
    s.predicted.insert(chat.to_string(), t);
    bump(&[&CHATS]);
}

pub fn stop(chat: &str) {
    let mut s = state();
    let Some(r) = s.runs.remove(chat) else { return };
    // Those waiting for a word (`Run::asking`) go with it.
    r.cancel.store(true, Relaxed);
    if let Some(c) = s.chats.get_mut(chat) {
        close_steps(c);
        c.items.push(json!({"k": "stopped"}));
    }
    save_chat(&s, chat);
    bump(&[&LISTS, &CHATS, &RUNS]);
}
fn stop_where(f: impl Fn(&Run) -> bool) {
    let ids: Vec<String> = state().runs.iter().filter(|(_, r)| f(r)).map(|(c, _)| c.clone()).collect();
    ids.iter().for_each(|c| stop(c));
}

/// Answers the last thing said once more, in other words with `said`: what came after it goes, and the models are told the chat anew.
fn again(win: u32, chat: &str, said: Option<&str>) {
    {
        let mut s = state();
        if s.runs.contains_key(chat) { return }
        s.predicted.remove(chat);
        if !s.chats.get_mut(chat).is_some_and(|c| rewind(c, said)) { return }
    }
    start(win, chat)
}
fn rewind(c: &mut Chat, said: Option<&str>) -> bool {
    let Some(at) = c.items.iter().rposition(|i| i["k"] == "user") else { return false };
    c.items.truncate(at + 1);
    if let Some(t) = said.filter(|t| !t.trim().is_empty()) { c.items[at]["text"] = t.into() }
    (c.wire, c.session) = (Value::Null, Value::Null);
    true
}

fn forget(chat: &str) {
    if !is_id(chat) { return }
    stop(chat);
    {
        let mut s = state();
        s.chats.remove(chat);
        s.grants.remove(chat);
    }
    let _ = std::fs::remove_file(dir().join("chats").join(format!("{chat}.json")));
    let _ = std::fs::remove_dir_all(dir().join("files").join(chat));
    bump(&[&LISTS, &CHATS]);
}

// ---------------------------------------------------------------- the windows

fn shared(j: &str) -> zgx_script::Value { zgx_script::Value::from_json(j).unwrap_or_default() }

/// What the scripts of `win` ask of it. A private window has no assistant: nothing of it is said or kept.
pub fn actions(host: &zgx_script::ScriptHost, win: &Rc<Win>) {
    use zgx_script::Value as V;
    if win.private { host.shared("assistant", shared(r#"{"off":true}"#)); return }
    host.shared("assistant", shared(&lists_json()));
    host.shared("chat", shared(&chat_json("")));
    host.shared("assistant_runs", shared("[]"));
    host.shared("assistant_done", shared(r#"{"n":0,"chat":"","title":""}"#));
    host.shared("assistant_file", shared(r#"{"n":0,"path":"","name":""}"#));
    fn parse(v: &V) -> Value { if let V::Str(s) = v { serde_json::from_str(s).unwrap_or_default() } else { Value::Null } }
    fn show(w: &Win, id: &str) { *w.chat.borrow_mut() = id.to_string(); bump(&[&CHATS]) }
    let w = win.clone();
    host.counted("chat_show", move |v| if let V::Str(id) = &v { show(&w, id) });
    let w = win.clone();
    host.counted("chat_send", move |v| if let Some(id) = send(w.id, &parse(&v)) { show(&w, &id) });
    host.counted("chat_stop", |v| if let V::Str(id) = &v { stop(id) });
    host.counted("chat_delete", |v| if let V::Str(id) = &v { forget(id) });
    // Once more, after an answer that failed.
    let w = win.clone();
    host.counted("chat_retry", move |v| if let V::Str(id) = &v {
        if let Some(c) = state().chats.get_mut(&**id) { if c.items.last().is_some_and(|i| i["k"] == "error") { c.items.pop(); } }
        start(w.id, id);
    });
    // `{chat, text?}`: the last answer again, asked in other words with `text`.
    let w = win.clone();
    host.counted("chat_again", move |v| { let v = parse(&v); again(w.id, &text(&v, "chat"), v["text"].as_str()) });
    // `{chat, i, vote: up|down|""}`: what the person thought of the item `i`; the model hears it with the next thing said.
    host.counted("chat_vote", |v| {
        let v = parse(&v);
        let id = text(&v, "chat");
        let mut s = state();
        if let Some(i) = s.chats.get_mut(&id).and_then(|c| c.items.get_mut(v["i"].as_u64()? as usize)).filter(|i| i["k"] == "text") { i["vote"] = v["vote"].clone() }
        save_chat(&s, &id);
        bump(&[&CHATS]);
    });
    // `{chat, i}`: the answer `i` as a Markdown file in Documents, shown there.
    host.counted("chat_note", |v| {
        let v = parse(&v);
        let Some((title, body)) = state().chats.get(&text(&v, "chat")).and_then(|c| Some((c.title.clone(), text(c.items.get(v["i"].as_u64()? as usize)?, "text")))) else { return };
        let name: String = title.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).take(60).collect();
        let name = Some(name.trim().trim_end_matches('.')).filter(|n| !n.is_empty()).unwrap_or("Perseus");
        let Some(dir) = documents() else { return };
        // Never over a file that's there.
        let Some(path) = (1..1000).map(|n| dir.join(if n == 1 { format!("{name}.md") } else { format!("{name} {n}.md") })).find(|p| !p.exists()) else { return };
        write(path.clone(), &body);
        let _ = std::process::Command::new("explorer").arg("/select,").arg(path).spawn();
    });
    host.counted("chat_seen", |v| if let V::Str(id) = &v {
        let mut s = state();
        let Some(c) = s.chats.get_mut(&**id).filter(|c| c.unread) else { return };
        c.unread = false;
        save_chat(&s, id);
        bump(&[&LISTS]);
    });
    host.counted("chat_edit", |v| {
        let v = parse(&v);
        let id = text(&v, "id");
        let mut s = state();
        if let Some(c) = s.chats.get_mut(&id) {
            if let Some(t) = v["title"].as_str() { c.title = t.to_string() }
            if let Some(p) = v["project"].as_str() { c.project = p.to_string() }
            if let Some(a) = v["archived"].as_bool() { c.archived = a }
        }
        save_chat(&s, &id);
        bump(&[&LISTS, &CHATS]);
    });
    // `{chat, step, how: once|chat|no}`: the person's word on a step.
    host.counted("chat_answer", |v| {
        let v = parse(&v);
        let tx = state().runs.get_mut(&text(&v, "chat")).and_then(|r| r.asking.remove(&text(&v, "step")));
        if let Some(tx) = tx { let _ = tx.send(text(&v, "how")); }
    });
    // A file the assistant wrote in a chat (`{chat, path}`), shown in its folder: only one a step of it names.
    host.counted("chat_file", |v| {
        let v = parse(&v);
        let ours = state().chats.get(&text(&v, "chat")).is_some_and(|c| c.items.iter().any(|i| i["file"].is_string() && i["file"] == v["path"]));
        if ours { let _ = std::process::Command::new("explorer").arg("/select,").arg(text(&v, "path")).spawn(); }
    });
    host.counted("assistant_edit", |v| edit(&parse(&v)));
    host.counted("assistant_models", |v| if let V::Str(id) = &v { let id = id.to_string(); std::thread::spawn(move || drive::fetch_models(&id)); });
    host.counted("assistant_forget_activity", |_| { aware::clear(); bump(&[&LISTS]); });
    let w = win.clone();
    host.counted("assistant_folder", move |_| if let Some(p) = crate::ext::pick_folder(Some(w.hwnd.get())) {
        let p = p.to_string_lossy().into_owned();
        edit(&json!({"list": "folders", "id": p, "item": {"path": p, "level": "ask"}}));
    });
    let (w, n) = (win.clone(), std::cell::Cell::new(0));
    host.counted("chat_pick", move |_| if let Some(p) = crate::ext::pick_file(Some(w.hwnd.get()), "Files", "*.*", None) {
        n.set(n.get() + 1);
        w.tell("assistant_file", shared(&json!({"n": n.get(), "path": p, "name": p.file_name().map(|n| n.to_string_lossy())}).to_string()));
    });
}

/// What a window was last told, and when the slower things were last looked at.
#[derive(Default)]
pub struct Seen { lists: u64, chats: u64, runs: u64, done: u64, tick: Option<Instant> }

/// The window's turn, some twenty times a second: jobs its thread must do, and what changed since the last.
pub fn poll(win: &Rc<Win>, seen: &mut Seen) {
    if win.private { return }
    let mine: Vec<(u32, Job)> = JOBS.lock().unwrap().extract_if(.., |(w, _)| *w == win.id).collect();
    mine.into_iter().for_each(|(_, f)| f(win));
    if setting("ai_on") != "1" { stop_where(|_| true) }
    let l = LISTS.load(Relaxed);
    if l != seen.lists { seen.lists = l; win.tell("assistant", shared(&lists_json())) }
    let c = CHATS.load(Relaxed);
    if c != seen.chats { seen.chats = c; let id = win.chat.borrow().clone(); win.tell("chat", shared(&chat_json(&id))) }
    let r = RUNS.load(Relaxed);
    if r != seen.runs { seen.runs = r; win.tell("assistant_runs", shared(&runs_json(win.id))) }
    if !wins::leads(win) { return }
    let done = { std::mem::take(&mut *DONE.lock().unwrap()) };
    if let Some((chat, title)) = done.into_iter().next_back() { seen.done += 1; win.tell("assistant_done", shared(&json!({"n": seen.done, "chat": chat, "title": title}).to_string())) }
    // Esc anywhere stops what uses the computer.
    if computer::esc() { stop_where(|r| !r.computer.is_empty()) }
    if seen.tick.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
        seen.tick = Some(Instant::now());
        if setting("ai_on") != "1" { return }
        if setting("ai_aware") == "1" && aware::look() { bump(&[&LISTS]) }
        automations(win.id);
    }
}

/// Whether an automation is due: its day, its time gone by, not run today.
fn due(a: &Value, today: &str, weekday: u32, time: &str) -> bool {
    let days = match a["days"].as_str().unwrap_or("all") { "all" => true, "week" => (1..=5).contains(&weekday), d => d.parse() == Ok(weekday) };
    a["on"] != false && days && a["time"].as_str().is_some_and(|t| t <= time) && a["last"].as_str() != Some(today)
}
fn automations(win: u32) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let (today, time) = (format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay), format!("{:02}:{:02}", t.wHour, t.wMinute));
    for a in config("automations").iter().filter(|a| due(a, &today, t.wDayOfWeek as u32, &time)) {
        edit(&json!({"list": "automations", "id": a["id"], "item": {"last": today}}));
        send(win, &json!({"text": a["prompt"], "title": a["name"]}));
    }
}

pub fn remember(what: &str) { edit(&json!({"list": "memory", "id": new_id(), "item": {"text": cut(what, 400), "at": now()}})) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automations_run_once_on_their_days() {
        let a = json!({"time": "09:00", "days": "week", "last": "2026-12-21"});
        assert!(due(&a, "2026-12-22", 2, "09:30"));
        assert!(!due(&a, "2026-12-22", 2, "08:59"));
        assert!(!due(&a, "2026-12-26", 6, "09:30"));
        assert!(!due(&a, "2026-12-21", 1, "09:30"));
        assert!(!due(&json!({"time": "09:00", "on": false}), "2026-12-22", 2, "10:00"));
    }
    #[test]
    fn an_answer_again_starts_from_what_was_said() {
        let mut c = Chat { items: vec![json!({"k": "user", "text": "a"}), json!({"k": "text", "text": "b"}), json!({"k": "user", "text": "c", "tabs": [1]}), json!({"k": "step"}), json!({"k": "text", "text": "d"})],
            wire: json!({"kind": "x"}), session: json!({"id": "s"}), ..Default::default() };
        assert!(rewind(&mut c, Some("c2")));
        assert_eq!(c.items.len(), 3);
        assert_eq!(c.items[2], json!({"k": "user", "text": "c2", "tabs": [1]}));
        assert!(c.wire.is_null() && c.session.is_null());
        assert!(!rewind(&mut Chat::default(), None));
        assert!(is_id("6a1f") && !is_id("../x") && !is_id(""));
    }
    #[test]
    fn a_list_changes_by_id_and_a_key_is_sealed() {
        let mut c = json!({});
        change(&mut c, "providers", "a", &json!({"name": "A", "key": " sk-test "}));
        change(&mut c, "providers", "a", &json!({"name": "B"}));
        assert_eq!(c["providers"][0]["name"], "B");
        assert!(!c.to_string().contains("sk-test"));
        assert_eq!(unseal(&c["providers"][0]["key"]).as_deref(), Some("sk-test"));
        change(&mut c, "providers", "a", &json!({"key": ""}));
        assert!(c["providers"][0]["key"].is_null());
        change(&mut c, "providers", "a", &Value::Null);
        assert_eq!(c["providers"], json!([]));
    }
}
