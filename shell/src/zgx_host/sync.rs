//! Your account in the window's host: signing in, the card, and what's synced taken in (account.rs talks to the server).
use super::*;

#[derive(Default)]
struct Account {
    session: Option<crate::account::Session>,
    /// Where the code went, while signing in.
    email: String,
    /// "", "sending", "code" (sent: waiting for it), "verifying".
    stage: &'static str,
    error: String,
    card: serde_json::Value,
    busy: bool,
    at: u64,
    last_try: u64,
    sync_error: String,
    /// What's synced needs a recovery code this computer doesn't have (vault.rs). Else the code, and whether it was saved.
    locked: bool,
    code: Option<(String, bool)>,
    /// The other computers' extensions not added here: (id, name).
    offers: Vec<(String, String)>,
}

thread_local! {
    static ACCOUNT: RefCell<Account> = RefCell::new(Account {
        session: crate::account::load(),
        code: crate::account::load().and_then(|s| crate::vault::load(&s.user)),
        // The first sync a few seconds after the start.
        last_try: now_secs().saturating_sub(890),
        ..Default::default()
    });
}
static CARD_ASKED: AtomicBool = AtomicBool::new(false);

enum AccountDone {
    Sent(Result<(), String>),
    Signed(Result<crate::account::Session, String>),
    Card(crate::account::Session, Result<serde_json::Value, String>),
    Pulled(crate::account::Session, Result<Option<crate::account::Synced>, String>),
    Pushed(crate::account::Session, Result<(), String>, std::collections::HashMap<String, std::collections::HashSet<String>>),
}
static ACCOUNT_INBOX: std::sync::Mutex<Vec<AccountDone>> = std::sync::Mutex::new(Vec::new());

fn now_secs() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

fn account_job(f: impl FnOnce() -> AccountDone + Send + 'static) {
    std::thread::spawn(move || {
        let done = f();
        ACCOUNT_INBOX.lock().unwrap().push(done);
        web::wake_ui();
    });
}

fn account_json() -> String {
    ACCOUNT.with(|a| {
        let a = a.borrow();
        serde_json::json!({
            "configured": crate::account::configured() && !store::private(),
            "private": store::private(),
            "signed_in": a.session.is_some(),
            "email": a.session.as_ref().map(|s| s.email.clone()).unwrap_or_else(|| a.email.clone()),
            "stage": a.stage, "error": a.error, "card": a.card,
            "device": std::env::var("COMPUTERNAME").unwrap_or_default(),
            "sync": {"on": setting("sync") != "0", "passwords": setting("sync_passwords") == "1", "busy": a.busy, "at": a.at, "error": a.sync_error,
                "locked": a.locked, "code": a.code.as_ref().map(|(c, _)| crate::vault::shown(c)).unwrap_or_default(), "code_saved": a.code.as_ref().is_some_and(|c| c.1)},
            "offers": a.offers.iter().map(|(id, name)| serde_json::json!({"id": id, "name": name})).collect::<Vec<_>>(),
        }).to_string()
    })
}

/// Changes the account's state and shows it in every window.
fn account_set(f: impl FnOnce(&mut Account)) {
    ACCOUNT.with(|a| f(&mut a.borrow_mut()));
    let v = Value::from_json(&account_json()).unwrap_or_default();
    wins::all().iter().for_each(|w| w.tell("account", v.clone()));
}

fn card_fetch() {
    let Some(s) = ACCOUNT.with(|a| a.borrow().session.clone()) else { return };
    account_job(move || match crate::account::fresh(&s) {
        Ok(s) => { let r = crate::account::profile(&s); AccountDone::Card(s, r) }
        Err(e) => AccountDone::Card(s, Err(e)),
    });
}

fn sync_start() { sync_with(None, false) }

/// `typed`: a recovery code to open what's synced with. `over`: what's in the cloud is deleted first, and its code.
fn sync_with(typed: Option<String>, over: bool) {
    if store::private() || setting("sync") == "0" { return }
    let Some(s) = ACCOUNT.with(|a| { let a = a.borrow(); if a.busy { None } else { a.session.clone() } }) else { return };
    account_set(|a| { a.busy = true; a.last_try = now_secs(); a.sync_error.clear(); a.locked |= typed.is_some(); });
    account_job(move || match crate::account::fresh(&s) {
        Ok(s) => {
            let wiped = if over { crate::account::wipe(&s).map(|()| crate::vault::forget()) } else { Ok(()) };
            let tried = typed.is_some();
            let r = wiped.and_then(|()| crate::account::pull(&s, typed));
            let r = if tried && matches!(r, Ok(None)) { Err("That code doesn't open what's synced. Check it and try again".into()) } else { r };
            AccountDone::Pulled(s, r)
        }
        Err(e) => AccountDone::Pulled(s, Err(e)),
    });
}

/// A renewed session is kept (only while still signed in as the same account).
fn keep_session(s: crate::account::Session) {
    ACCOUNT.with(|a| {
        let mut a = a.borrow_mut();
        if a.session.as_ref().is_some_and(|old| old.user == s.user && *old != s) { crate::account::save(&s); a.session = Some(s); }
    });
}

fn account_take(done: AccountDone) {
    use crate::account as acc;
    match done {
        AccountDone::Sent(Ok(())) => account_set(|a| a.stage = "code"),
        AccountDone::Sent(Err(e)) => account_set(|a| { a.stage = ""; a.error = e; }),
        AccountDone::Signed(Ok(s)) => {
            acc::save(&s);
            account_set(|a| { a.session = Some(s); a.stage = ""; a.error.clear(); });
            card_fetch();
            sync_start();
        }
        AccountDone::Signed(Err(e)) => account_set(|a| { a.stage = "code"; a.error = e; }),
        AccountDone::Card(s, r) => {
            keep_session(s);
            match r { Ok(card) => account_set(|a| a.card = card), Err(e) => account_set(|a| a.sync_error = e) }
        }
        AccountDone::Pulled(s, Err(e)) => { keep_session(s); account_set(|a| { a.busy = false; a.sync_error = e; }) }
        AccountDone::Pulled(s, Ok(None)) => { keep_session(s); account_set(|a| { a.busy = false; a.locked = true; a.code = None; }) }
        AccountDone::Pulled(s, Ok(Some(acc::Synced { docs: remote, code, new_code }))) => {
            keep_session(s.clone());
            // Signed out while it was out.
            if ACCOUNT.with(|a| a.borrow().session.is_none()) { return account_set(|a| a.busy = false) }
            let doc = |k: &str| remote.iter().find(|(n, _)| n == k).map(|(_, d)| d.clone()).unwrap_or(serde_json::Value::Array(vec![]));
            account_set(|a| { a.locked = false; a.code = crate::vault::load(&s.user); });
            let mut base = acc::load_base();
            // With another code it isn't what this computer last synced with: joined, nothing here deleted for it.
            if new_code { base.retain(|k, _| k == "ext_dismissed") }
            // A kind the cloud has no copy of (never pushed, or wiped) merges as a first sync: nothing here is deleted for it.
            let last = base.clone();
            let b = |k: &str| if remote.iter().any(|(n, _)| n == k) { last.get(k).cloned().unwrap_or_default() } else { Default::default() };
            let history = wins::history();
            let visits = acc::merge3(&b("history"), &history.borrow().visits, &acc::history_of(&doc("history")), |v| v.url.clone(), acc::join_visit);
            history.borrow_mut().replace(visits);
            let visits = history.borrow().visits.clone();
            let marks = acc::merge3(&b("bookmarks"), &store::load_bookmarks(), &acc::marks_of(&doc("bookmarks")), |m| m.url.clone(), |l, _| l.clone());
            store::save_bookmarks(&marks);
            let folders = acc::merge3(&b("folders"), &store::load_folders(), &acc::strings_of(&doc("folders")), |f| f.clone(), |l, _| l.clone());
            store::save_folders(&folders);
            tell_bookmarks();
            // Extensions are offered, never added unasked: the cloud keeps every computer's until one is dismissed.
            // shortcut: removing an extension here leaves it in the cloud list, offered elsewhere until dismissed there.
            let dismissed = b("ext_dismissed");
            let local = acc::store_exts();
            let mut exts = local.clone();
            for e in acc::exts_of(&doc("extensions")) { if !exts.iter().any(|x| x.0 == e.0) && !dismissed.contains(&e.0) { exts.push(e) } }
            let offers: Vec<_> = exts.iter().filter(|e| !local.iter().any(|l| l.0 == e.0)).cloned().collect();
            account_set(|a| a.offers = offers);
            base.insert("history".into(), visits.iter().map(|v| v.url.clone()).collect());
            base.insert("bookmarks".into(), marks.iter().map(|m| m.url.clone()).collect());
            base.insert("folders".into(), folders.iter().cloned().collect());
            // The settings that follow the person, and the ones another computer changed taken by every window here.
            let set = acc::join_settings(&b("settings"), setting, &doc("settings"));
            let changed: Vec<_> = set.iter().filter(|(k, v)| setting(k) != *v).collect();
            for (k, v) in &changed { save_setting(k, v) }
            if !changed.is_empty() { let all = prefs_value(); for w in wins::all() { w.tell("prefs_now", all.clone()) } }
            base.insert("settings".into(), set.iter().map(|(k, v)| format!("{k}={v}")).collect());
            let me = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".into());
            let tabs = acc::tabs_doc(&doc("tabs"), &me, &store::load_session(), now_secs());
            let others = Value::from_json(&acc::other_tabs(&tabs, &me).to_string()).unwrap_or_default();
            for w in wins::all().iter().filter(|w| !w.private) { w.tell("other_tabs", others.clone()) }
            // The spaces, by name, in every window; a deleted one's tabs go to the one before it.
            let windows: Vec<_> = wins::all().into_iter().filter(|w| !w.private).collect();
            let here = windows.first().map_or_else(store::load_spaces, |w| w.model.borrow().spaces.clone());
            let (renamed, gone, new) = acc::space_changes(&b("spaces"), &here, &acc::spaces_of(&doc("spaces")));
            // One deleted on another computer takes its own sign-ins here with it, as deleting it here does.
            for &i in &gone { web::jars::forget(&here[i].3) }
            for w in &windows {
                let mut m = w.model.borrow_mut();
                for (i, name) in &renamed { m.edit_space(*i, Some(name), None, None) }
                for (name, icon, color, _) in &new {
                    m.add_space(name);
                    let last = m.spaces.len() - 1;
                    m.edit_space(last, None, Some(icon), Some(*color));
                }
                for i in gone.iter().rev() { m.delete_space(*i) }
            }
            let spaces = windows.first().map_or(here, |w| w.model.borrow().spaces.clone());
            base.insert("spaces".into(), spaces.iter().map(|s| s.0.clone()).collect());
            let mut docs = vec![
                ("spaces".to_string(), acc::spaces_doc(&spaces)),
                ("settings".to_string(), serde_json::Value::Object(set.into_iter().map(|(k, v)| (k.to_string(), v.into())).collect())),
                ("tabs".to_string(), tabs),
                ("history".to_string(), acc::history_doc(&visits)),
                ("bookmarks".to_string(), acc::marks_doc(&marks)),
                ("folders".to_string(), serde_json::json!(folders)),
                ("extensions".to_string(), acc::exts_doc(&exts)),
            ];
            if setting("sync_passwords") == "1" {
                let vault = wins::vault();
                let mut vault = vault.borrow_mut();
                // None here at all (a file Windows couldn't open, too) isn't every one deleted.
                let known = if vault.logins.is_empty() { Default::default() } else { b("passwords") };
                let logins = acc::join_logins(&known, &vault.logins, &acc::logins_of(&doc("passwords")));
                if logins != vault.logins { vault.logins = logins; vault.save() }
                base.insert("passwords".into(), vault.logins.iter().map(acc::login_key).collect());
                docs.push(("passwords".into(), acc::logins_doc(&vault.logins)));
            }
            account_job(move || { let r = acc::push(&s, &code, &docs); AccountDone::Pushed(s, r, base) });
        }
        AccountDone::Pushed(s, r, base) => {
            keep_session(s);
            match r {
                Ok(()) => { acc::save_base(&base); account_set(|a| { a.busy = false; a.at = now_secs(); }) }
                Err(e) => account_set(|a| { a.busy = false; a.sync_error = e; }),
            }
        }
    }
}

/// Whether Windows Hello let saved passwords sync (`sync_passwords`).
pub(super) fn passwords(yes: bool) {
    if yes { save_setting("sync_passwords", "1") }
    account_set(|_| {});
    if yes { sync_start() }
}

/// Your account (account.rs, ui/settings.luau's Account page): signing in with an emailed code, the account's
/// card, and sync. The state is the process's, shared as `account` with every window; answers come off the
/// network threads into ACCOUNT_INBOX and are taken in by whichever window's task looks first.
pub(super) fn actions(host: &ScriptHost, cx: &mut WindowContext, start_install: Rc<dyn Fn(String, String)>) {
    host.shared("account", Value::from_json(&account_json()).unwrap_or_default());
    host.counted("account_send", |v| {
        let Value::Str(e) = &v else { return };
        let email = e.trim().to_lowercase();
        if !email.contains('@') || email.len() < 5 {
            return account_set(|a| { a.stage = ""; a.error = "Type the email you use".into(); });
        }
        account_set(|a| { a.email = email.clone(); a.stage = "sending"; a.error.clear(); });
        account_job(move || AccountDone::Sent(crate::account::send_code(&email)));
    });
    host.counted("account_verify", |v| {
        let Value::Str(c) = &v else { return };
        let code: String = c.chars().filter(char::is_ascii_digit).collect();
        if code.len() < 6 { return account_set(|a| a.error = "Type the code from the email".into()) }
        let email = ACCOUNT.with(|a| a.borrow().email.clone());
        account_set(|a| { a.stage = "verifying"; a.error.clear(); });
        account_job(move || AccountDone::Signed(crate::account::verify(&email, &code)));
    });
    host.counted("account_back", |_| account_set(|a| { a.stage = ""; a.error.clear(); }));
    host.counted("account_rename", |v| {
        let Value::Str(n) = &v else { return };
        let name: String = n.trim().chars().take(40).collect();
        let Some(s) = ACCOUNT.with(|a| a.borrow().session.clone()) else { return };
        if name.is_empty() { return }
        account_job(move || match crate::account::fresh(&s) {
            Ok(s) => { let r = crate::account::rename(&s, &name).and_then(|()| crate::account::profile(&s)); AccountDone::Card(s, r) }
            Err(e) => AccountDone::Card(s, Err(e)),
        });
    });
    host.counted("account_sign_out", |_| {
        let Some(s) = ACCOUNT.with(|a| a.borrow_mut().session.take()) else { return };
        std::thread::spawn(move || crate::account::sign_out(&s));
        crate::account::forget();
        // What's on this computer stays; it just stops syncing.
        account_set(|a| *a = Account::default());
    });
    host.counted("sync_toggle", |v| {
        let on = matches!(v, Value::Bool(true));
        save_setting("sync", if on { "1" } else { "0" });
        account_set(|_| {});
        if on { sync_start() }
    });
    // On only by who can unlock Windows, as an export: signed in to another account, it would take them all away.
    host.counted("sync_passwords", |v| {
        if !matches!(v, Value::Bool(true)) { save_setting("sync_passwords", "0"); return account_set(|_| {}) }
        let hwnd = me().hwnd.get();
        std::thread::spawn(move || web::say(hwnd, web::Event::SyncPasswords(crate::passwords::verify(hwnd, "Perseus wants to sync your saved passwords"))));
    });
    host.counted("sync_now", |_| sync_start());
    // The recovery code: typed on a computer that doesn't have it, said to be saved, or given up on.
    host.counted("sync_code", |v| {
        let Value::Str(typed) = &v else { return };
        match crate::vault::read_code(typed) {
            Some(code) => sync_with(Some(code), false),
            None => account_set(|a| a.sync_error = "A recovery code has 26 letters and numbers. Check it and try again".into()),
        }
    });
    host.counted("sync_code_saved", |_| account_set(|a| {
        let (Some(s), Some(c)) = (&a.session, &mut a.code) else { return };
        if crate::vault::save(&s.user, &c.0, true) { c.1 = true }
    }));
    host.counted("sync_over", |_| sync_with(None, true));
    let start = start_install.clone();
    host.counted("sync_ext_add", move |v| {
        let Value::Str(id) = &v else { return };
        let name = ACCOUNT.with(|a| a.borrow().offers.iter().find(|o| o.0 == **id).map(|o| o.1.clone()));
        if let Some(name) = name { start(id.to_string(), name) }
    });
    host.counted("sync_ext_dismiss", |v| {
        let Value::Str(id) = &v else { return };
        let mut base = crate::account::load_base();
        base.entry("ext_dismissed".into()).or_default().insert(id.to_string());
        crate::account::save_base(&base);
        account_set(|a| a.offers.retain(|o| o.0 != **id));
        sync_start();
    });
    // The card's picture ("x,y,w,h" in the window, and "save"): copied, or saved to Downloads and shown.
    host.counted("account_card", |v| {
        let Value::Str(s) = &v else { return };
        let f: Vec<&str> = s.split(',').collect();
        let n: Vec<f32> = f.iter().take(4).filter_map(|x| x.trim().parse().ok()).collect();
        let [x, y, w, h] = n[..] else { return };
        let hwnd = HWND(me().hwnd.get() as _);
        let k = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
        let Ok((iw, ih, rgba)) = window_rgba(hwnd) else { return };
        let Some(img) = image::RgbaImage::from_raw(iw, ih, rgba) else { return };
        let (x0, y0) = (((x * k).round() as u32).min(iw), ((y * k).round() as u32).min(ih));
        let (cw, ch) = (((w * k).round() as u32).min(iw - x0), ((h * k).round() as u32).min(ih - y0));
        if cw == 0 || ch == 0 { return }
        let part = image::imageops::crop_imm(&img, x0, y0, cw, ch).to_image();
        if f.get(4) == Some(&"save") {
            let path = web::download_dir().join("Perseus card.png");
            if part.save(&path).is_ok() { let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn(); }
        } else {
            crate::win::copy_rgba(cw, ch, part.as_raw());
        }
    });
    if ACCOUNT.with(|a| a.borrow().session.is_some()) && !CARD_ASKED.swap(true, Ordering::Relaxed) { card_fetch() }
    cx.tasks.spawn(async move {
        loop {
            zgx::timer::sleep(Duration::from_millis(400)).await;
            let done: Vec<_> = std::mem::take(&mut *ACCOUNT_INBOX.lock().unwrap());
            done.into_iter().for_each(account_take);
            // Every 15 minutes while signed in, the first a few seconds after the start.
            let due = ACCOUNT.with(|a| { let a = a.borrow(); a.session.is_some() && !a.busy && now_secs().saturating_sub(a.last_try) >= 900 });
            if due && setting("sync") != "0" { sync_start() }
        }
    });
}
