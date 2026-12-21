//! Sign-ins, saved passwords, addresses and cards: what the interface asks of them.
use super::*;

pub(super) fn actions(host: &ScriptHost, win: &Rc<Win>, vault: &Rc<RefCell<crate::passwords::Vault>>, offer: &Rc<RefCell<Option<(u32, String, String, String, bool)>>>, login_offer: &zgx_script::Shared, check: &std::sync::Arc<std::sync::Mutex<crate::passwords::Check>>, copied: &std::sync::Arc<std::sync::Mutex<Option<String>>>, notes: &Rc<RefCell<Vec<String>>>) {
    let (model, web) = (&win.model, &win.web);
    {
        let (vault, offer, login_offer, notes) = (vault.clone(), offer.clone(), login_offer.clone(), notes.clone());
        host.counted("login_answer", move |v| {
            let Value::Str(s) = &v else { return };
            let Some((_, origin, _, pass, update)) = offer.borrow_mut().take() else { return };
            login_offer.set(Value::from_json(r#"{"n":0,"tab":0}"#).unwrap_or_default());
            let (answer, user) = s.split_once('\n').unwrap_or((s, ""));
            let mut vt = vault.borrow_mut();
            match answer {
                "save" => { vt.keep(&origin, user.trim(), &pass); notes.borrow_mut().push(if update { "Password updated" } else { "Password saved" }.into()); }
                "never" => { vt.never.push(origin); vt.save(); }
                _ => {}
            }
        });
    }
    {
        // A saved account filled into the page in front, only on its own site: the page's, or a frame's in it.
        let (vault, model, web) = (vault.clone(), model.clone(), web.clone());
        host.counted("login_fill", move |v| {
            let i = v.as_f64().unwrap_or(-1.0) as usize;
            let m = model.borrow();
            let vt = vault.borrow();
            let web = web.borrow();
            let (Some(l), Some(w)) = (vt.logins.get(i), web.as_ref()) else { return };
            if setting("confirm_fill") != "1" { return w.fill_login(m.active, l) }
            let (id, l, hwnd) = (m.active, l.clone(), me().hwnd.get());
            std::thread::spawn(move || if crate::passwords::verify(hwnd, "Perseus wants to fill a saved password") { web::say(hwnd, web::Event::Fill(id, l)) });
        });
    }
    {
        // Every window's list follows; a private one has none.
        let tell_kept = || { let v = Value::from_json(&crate::autofill::Kept::load().unwrap_or_default().shown().to_string()).unwrap_or_default(); for w in wins::all().iter().filter(|w| !w.private) { w.tell("autofill", v.clone()) } };
        let notes = notes.clone();
        host.counted("autofill_save", move |v| {
            let Value::Str(s) = &v else { return };
            match crate::autofill::Kept::put(&serde_json::from_str(s).unwrap_or_default()) { Ok(()) => tell_kept(), Err(e) => notes.borrow_mut().push(e.into()) }
        });
        host.counted("autofill_delete", move |v| if let Value::Str(s) = &v {
            let Some((kind, Ok(i))) = s.split_once(' ').map(|(k, i)| (k, i.parse())) else { return };
            crate::autofill::Kept::delete(kind, i);
            tell_kept();
        });
        // The one picked for the form in front, by its place in the list.
        let (model, web) = (model.clone(), web.clone());
        host.counted("autofill_fill", move |v| {
            let (id, web) = (model.borrow().active, web.borrow());
            let (Some(i), Some(w), Some(kept)) = (v.as_f64(), web.as_ref(), crate::autofill::Kept::load()) else { return };
            let Some(form) = w.form(id) else { return };
            let card = form.kind == "card";
            let Some(entry) = (if card { &kept.cards } else { &kept.addresses }).get(i as usize).cloned() else { return };
            if !card { return w.fill_form(id, &form, &entry) }
            let hwnd = me().hwnd.get();
            std::thread::spawn(move || if crate::passwords::verify(hwnd, "Perseus wants to fill a saved card") { web::say(hwnd, web::Event::FillForm(id, form, entry)) });
        });
    }
    {
        // A strong password made for the sign-up form in front, which then says it back as a sign-in to save.
        let (model, web, notes) = (model.clone(), web.clone(), notes.clone());
        host.counted("login_generate", move |_| {
            let id = model.borrow().active;
            match (crate::passwords::generate(), web.borrow().as_ref()) {
                (Some(made), Some(w)) => w.fill_new_password(id, &made),
                _ => notes.borrow_mut().push("Couldn't make a password".into()),
            }
        });
    }
    {
        let (vault, notes) = (vault.clone(), notes.clone());
        host.counted("pw_import", move |_| {
            let Some(file) = crate::ext::pick_file(Some(me().hwnd.get()), "CSV", "*.csv", None) else { return };
            let read = std::fs::read(&file).map_err(|_| "Couldn't open this file".to_string());
            let done = read.and_then(|b| vault.borrow_mut().import(&String::from_utf8_lossy(&b)));
            notes.borrow_mut().push(match done {
                Ok(d) if d.kept > 0 => crate::l10n::f("{} passwords added · {} kept as they were", &[&d.added, &d.kept]),
                Ok(d) => crate::l10n::f("{} passwords added", &[&d.added]),
                Err(e) => e,
            });
        });
    }
    {
        // Every password, unsealed, in a file: only after Windows Hello.
        let vault = vault.clone();
        host.counted("pw_export", move |_| {
            let (logins, hwnd) = (vault.borrow().logins.clone(), me().hwnd.get());
            std::thread::spawn(move || {
                if !crate::passwords::verify(hwnd, "Perseus wants to export your saved passwords") { return }
                // The dialog wants an apartment of its own, which this thread isn't since Windows Hello.
                let file = std::thread::spawn(move || crate::ext::pick_file(Some(hwnd), "CSV", "*.csv", Some("Perseus Passwords.csv"))).join().ok().flatten();
                let Some(file) = file else { return };
                let done = std::fs::write(file, crate::passwords::export(&logins)).is_ok();
                web::say(hwnd, web::Event::Said(if done { "Passwords exported" } else { "Couldn't save the file" }.into()));
            });
        });
    }
    {
        let vault = vault.clone();
        host.counted("pw_delete", move |v| {
            let i = v.as_f64().unwrap_or(-1.0) as usize;
            let mut vt = vault.borrow_mut();
            if i < vt.logins.len() { vt.logins.remove(i); vt.save(); }
        });
    }
    {
        let vault = vault.clone();
        host.counted("pw_never_remove", move |v| {
            let i = v.as_f64().unwrap_or(-1.0) as usize;
            let mut vt = vault.borrow_mut();
            if i < vt.never.len() { vt.never.remove(i); vt.save(); }
        });
    }
    {
        let (vault, copied) = (vault.clone(), copied.clone());
        host.counted("pw_copy", move |v| {
            let i = v.as_f64().unwrap_or(-1.0) as usize;
            let Some(pass) = vault.borrow().logins.get(i).map(|l| l.pass.clone()) else { return };
            let (copied, hwnd) = (copied.clone(), me().hwnd.get());
            // Windows Hello's dialog waits for the person: off the UI thread.
            std::thread::spawn(move || {
                if crate::passwords::verify(hwnd, "Perseus wants to copy a saved password") {
                    *copied.lock().unwrap() = Some(pass);
                }
                web::wake_ui();
            });
        });
    }
    {
        // Each saved password asked of Have I Been Pwned by its hash's first five characters (passwords.rs).
        let (vault, check) = (vault.clone(), check.clone());
        host.counted("pw_check", move |_| {
            if check.lock().unwrap().running { return }
            let passes: Vec<String> = vault.borrow().logins.iter().map(|l| l.pass.clone()).collect();
            check.lock().unwrap().running = true;
            let check = check.clone();
            std::thread::spawn(move || {
                let (mut breached, mut failed) = (vec![], false);
                for p in &passes {
                    match crate::passwords::pwned(p) {
                        Some(true) => breached.push(crate::passwords::sha1(p)),
                        Some(false) => {}
                        None => failed = true,
                    }
                }
                let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                *check.lock().unwrap() = crate::passwords::Check { at, running: false, failed, breached };
                web::wake_ui();
            });
        });
    }
}
