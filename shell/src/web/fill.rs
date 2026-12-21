//! Filling pages' forms: sign-ins, new passwords, addresses and cards.
use super::*;

impl Web {
    /// Fills a saved sign-in into tab `id`'s page, in the frames of its own site: the account into the field before its password field (or the one
    /// named for an account, on a page that asks for it alone), as if typed.
    pub fn fill_login(&self, id: u32, login: &crate::passwords::Login) {
        let js = format!(r#"(() => {{
if (location.origin !== {}) return;
const u = {}, p = {}, shown = (i) => i.getClientRects().length > 0;
const set = (el, v) => {{ Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v); el.dispatchEvent(new Event('input', {{ bubbles: true }})); el.dispatchEvent(new Event('change', {{ bubbles: true }})); }};
const pw = [...document.querySelectorAll('input[type=password]')].find(shown);
const texts = [...document.querySelectorAll('input')].filter((i) => /^(text|email|tel)$/.test(i.type) && shown(i) && !i.readOnly);
const acct = pw ? texts.filter((i) => i.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING).pop() : texts.find((i) => i.type === 'email' || /user|mail|login|account|ident/i.test(i.name + ' ' + i.id + ' ' + i.autocomplete));
if (acct && u) set(acct, u);
if (pw) set(pw, p);
(pw || acct) && (pw || acct).focus();
}})()"#, serde_json::json!(login.origin), serde_json::json!(login.user), serde_json::json!(login.pass));
        self.with(id, |b| {
            let mut ids = CefStringList::default();
            b.frame_identifiers(Some(&mut ids));
            for f in strings(&ids).iter().filter_map(|i| b.frame_by_identifier(Some(&i.as_str().into()))) {
                if crate::passwords::origin(&userfree(&f.url())).as_ref() == Some(&login.origin) { f.execute_java_script(Some(&js.as_str().into()), None, 0) }
            }
        });
    }

    /// Fills a password just made into the empty new-password fields of tab `id`'s page, and says it back (LOGIN_SCRIPT).
    pub fn fill_new_password(&self, id: u32, pass: &str) {
        let js = format!(r#"(() => {{
const shown = (i) => i.getClientRects().length > 0, all = [...document.querySelectorAll('input[type=password]')].filter(shown);
const fresh = all.filter((i) => i.autocomplete === 'new-password'), into = fresh.length ? fresh : all.filter((i) => i.autocomplete !== 'current-password' && !i.value);
for (const el of into) {{ Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, {}); el.dispatchEvent(new Event('input', {{ bubbles: true }})); el.dispatchEvent(new Event('change', {{ bubbles: true }})); }}
if (into[0]) into[0].dispatchEvent(new CustomEvent('perseus-made', {{ bubbles: true }}));
}})()"#, serde_json::json!(pass));
        self.with(id, |b| if let Some(f) = b.focused_frame().or_else(|| b.main_frame()) { f.execute_java_script(Some(&js.as_str().into()), None, 0) });
    }

    /// The form in tab `id`'s page that takes an address or a card.
    pub fn form(&self, id: u32) -> Option<Form> { self.pages.get(&id).and_then(|p| p.state.lock().unwrap().form.clone()) }
    /// Fills `entry` into `form`, in the frame it was in, while that's still a page of the same site.
    pub fn fill_form(&self, id: u32, form: &Form, entry: &serde_json::Map<String, serde_json::Value>) {
        self.with(id, |b| if let Some(f) = b.frame_by_identifier(Some(&form.frame.as_str().into())) {
            if crate::passwords::origin(&userfree(&f.url())).as_ref() == Some(&form.origin) {
                f.execute_java_script(Some(&crate::autofill::fill(&form.origin, entry).as_str().into()), None, 0)
            }
        });
    }
}
