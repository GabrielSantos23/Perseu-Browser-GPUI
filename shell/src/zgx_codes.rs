//! Sign-in codes from email in the zgx shell: mailcodes.rs's search (its scripts, mailboxes and rules) without the
//! egui App. A code field's focus starts it; the hidden mailbox pages are read every few seconds; the offer goes to
//! ui/codes.luau as JSON; Fill puts the code in and tidies its mail as Settings › Passwords says.
use crate::mailcodes::{self as mc, Found, Mail, Status, MAILS};
use crate::web::Web;

#[derive(Default)]
pub struct Codes {
    /// The tab, the field (page points: x, y, w, h), when it started (s) and codes count from (ms), what was found.
    offer: Option<(u32, [f32; 4], f64, f64, Option<Found>)>,
    mail: Mail,
    clock: Option<std::time::Instant>,
}

impl Codes {
    fn now(&mut self) -> f64 { self.clock.get_or_insert_with(std::time::Instant::now).elapsed().as_secs_f64() }

    /// A code field took the focus. `kept` is Settings' `mail_signed_in` (y, n, ? per mailbox).
    pub fn start(&mut self, tab: u32, active: u32, field: [f32; 4], kept: &str) {
        let now = self.now();
        if tab != active || now < self.mail.quiet_until {
            return;
        }
        if !self.mail.remembered {
            self.mail.remembered = true;
            for (s, k) in kept.chars().take(4).enumerate() {
                if k == 'n' { self.mail.status[s] = Status::SignedOut }
            }
        }
        if let Some(o) = self.offer.as_mut().filter(|o| o.0 == tab) {
            o.1 = field;
            return;
        }
        self.offer = Some((tab, field, now, mc::epoch_ms() - mc::SINCE_MIN * 60_000.0, None));
        for s in self.mail.status.iter_mut().filter(|s| **s != Status::SignedOut) { *s = Status::Checking }
        self.mail.read_at = -mc::EVERY;
    }

    /// A mailbox's page answered. Returns `mail_signed_in` to keep when what's known of the mailboxes changed.
    pub fn answered(&mut self, id: u32, json: &str, kept: &str) -> Option<String> {
        let slot = MAILS.iter().position(|m| m.0 == id)?;
        let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
        if let Some(said) = v["tidy"].as_str() {
            if said != "wait" && self.mail.tidy.as_ref().is_some_and(|t| t.0 == slot) { self.mail.tidy = None }
            return None;
        }
        match v["state"].as_str() {
            Some("out") => self.mail.status[slot] = Status::SignedOut,
            Some("ready") => self.mail.status[slot] = Status::Connected,
            _ => return None,
        }
        if let Some(o) = &mut self.offer {
            for c in v["codes"].as_array().into_iter().flatten() {
                let found = Found {
                    code: c["code"].as_str().unwrap_or_default().to_string(),
                    sender: c["sender"].as_str().unwrap_or_default().chars().take(32).collect(),
                    when: c["when"].as_f64(),
                    slot,
                    id: c["id"].as_str().unwrap_or_default().to_string(),
                };
                let newer = o.4.as_ref().is_none_or(|f| found.when.unwrap_or(0.0) > f.when.unwrap_or(0.0));
                if newer && !found.code.is_empty() && !self.mail.used.contains(&found.code) { o.4 = Some(found) }
            }
        }
        let mut k: Vec<char> = kept.chars().chain(std::iter::repeat('?')).take(4).collect();
        for (c, s) in k.iter_mut().zip(self.mail.status) {
            match s { Status::Connected => *c = 'y', Status::SignedOut => *c = 'n', _ => {} }
        }
        let k: String = k.into_iter().collect();
        (k != kept).then_some(k)
    }

    /// Each turn: lets the offer go with its tab, keeps a hidden page open for each mailbox the search needs, reads them.
    pub fn tick(&mut self, active: u32, alive: impl Fn(u32) -> bool, web: &mut Web) {
        let now = self.now();
        if self.offer.as_ref().is_some_and(|o| o.0 != active || !alive(o.0) || now - o.2 > mc::WAIT + if o.4.is_some() { 60.0 } else { 6.0 }) {
            self.offer = None;
        }
        if self.mail.tidy.as_ref().is_some_and(|t| now - t.3 > 25.0) { self.mail.tidy = None }
        let searching = self.offer.as_ref().is_some_and(|o| now - o.2 < mc::WAIT);
        if !searching && self.offer.is_some() {
            for s in self.mail.status.iter_mut().filter(|s| **s == Status::Checking) { *s = Status::NotFound }
        }
        let since = self.offer.as_ref().map(|o| o.3).unwrap_or_else(mc::epoch_ms);
        let read = now - self.mail.read_at >= if self.mail.tidy.is_some() { 1.2 } else { mc::EVERY };
        let mut any = false;
        for (slot, (id, url, _)) in MAILS.iter().enumerate() {
            let tidying = self.mail.tidy.as_ref().filter(|t| t.0 == slot).cloned();
            if !(tidying.is_some() || (searching && self.mail.status[slot] != Status::SignedOut)) {
                if web.has(*id) { web.close(*id) }
                continue;
            }
            any = true;
            if !web.has(*id) {
                web.open(*id, url);
                continue;
            }
            if !read { continue }
            let prefix = crate::web::MAIL_PREFIX.escape_unicode().to_string();
            let js = match tidying {
                Some((_, msg, op, _)) => mc::TIDY.replace("__PREFIX__", &prefix).replace("__ID__", &serde_json::to_string(&msg).unwrap_or_default()).replace("__OP__", &format!("'{op}'")),
                None => mc::SCRAPER.replace("__LIB__", mc::CODE_LIB).replace("__PREFIX__", &prefix).replace("__SINCE__", &format!("{since:.0}"))
                    .replace("__N__", &self.mail.reads.to_string()).replace("__PROBE__", "false"),
            };
            web.run_js(*id, &js);
        }
        if any && read {
            self.mail.read_at = now;
            self.mail.reads += 1;
        }
    }

    /// Fill: the code into the field, and its mail left as `op` says (read, archive, trash, or kept).
    pub fn fill(&mut self, web: &Web, active: u32, op: &str) {
        let now = self.now();
        let Some(f) = self.offer.take().and_then(|o| o.4) else { return };
        web.run_js(active, &mc::fill_script(&f.code));
        self.mail.used.push(f.code.clone());
        self.mail.quiet_until = now + 2.0;
        let op = match op { "read" => Some("read"), "archive" => Some("archive"), "trash" => Some("trash"), _ => None };
        if let Some(op) = op.filter(|_| !f.id.is_empty()) {
            self.mail.tidy = Some((f.slot, f.id, op, now));
            self.mail.read_at = -mc::EVERY;
        }
    }

    pub fn dismiss(&mut self) { self.offer = None }

    /// The offer as ui/codes.luau draws it: where (the field, in page points), and found / looking / sign in / none.
    pub fn json(&mut self) -> String {
        let now = self.now();
        let Some((tab, field, since, _, found)) = self.offer.clone() else { return r#"{"tab":0}"#.into() };
        let connected: Vec<usize> = (0..4).filter(|&s| self.mail.status[s] == Status::Connected).collect();
        let open = if connected.is_empty() { (0..4).filter(|&s| self.mail.status[s] != Status::SignedOut).collect() } else { connected };
        let waited = now - since >= mc::WAIT;
        let t = crate::l10n::t;
        let (state, title, detail, head, host) = match &found {
            Some(f) => {
                let mut head = crate::l10n::f("Code from {}", &[&MAILS[f.slot].2]);
                if f.when.is_some() { head = format!("{head} · {}", mc::ago(f.when)) }
                ("found", mc::grouped(&f.code), f.sender.clone(), head, crate::web::host(MAILS[f.slot].1))
            }
            None if open.is_empty() => ("signin", t("Sign in to your email").to_string(), t("Gmail, Outlook, Proton Mail or Yahoo Mail, in this browser").to_string(), String::new(), String::new()),
            None if waited => ("none", t("No code arrived").to_string(), crate::l10n::f("Nothing new in {}", &[&mc::names(&open)]), String::new(), String::new()),
            None => ("looking", t("Looking for a code…").to_string(), crate::l10n::f("Checking {}", &[&mc::names(&open)]), String::new(), String::new()),
        };
        serde_json::json!({"tab": tab, "x": field[0], "y": field[1], "w": field[2], "h": field[3], "state": state, "title": title,
            "detail": detail, "head": head, "host": host}).to_string()
    }
}
