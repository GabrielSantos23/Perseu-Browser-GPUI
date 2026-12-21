//! What each site may use: the camera, the microphone, where you are, notifications. Chromium's own content settings
//! hold it (a private window's go with it); `permission_sites` keeps which sites have any, as Chromium can't list them.
use cef::*;
use serde_json::{json, Map, Value};
use std::sync::Mutex;

/// Its name, Chromium's setting, and its bit in a media ask (cef_media_access_permission_types_t) and in a prompt
/// (cef_permission_request_types_t).
const KINDS: [(&str, ContentSettingTypes, u32, u32); 4] = [
    ("camera", ContentSettingTypes::MEDIASTREAM_CAMERA, 2, 4),
    ("microphone", ContentSettingTypes::MEDIASTREAM_MIC, 1, 4096),
    ("location", ContentSettingTypes::GEOLOCATION, 0, 256),
    ("notifications", ContentSettingTypes::NOTIFICATIONS, 0, 32768),
];

pub fn media_kinds(bits: u32) -> Vec<&'static str> { KINDS.iter().filter(|k| k.2 & bits != 0).map(|k| k.0).collect() }
pub fn prompt_kinds(bits: u32) -> Vec<&'static str> { KINDS.iter().filter(|k| k.3 & bits != 0).map(|k| k.0).collect() }

/// What was decided for `origin`, if anything, in `context`. On CEF's UI thread.
fn decided(context: &RequestContext, origin: &str, kind: &str) -> Option<bool> {
    let (_, setting, ..) = KINDS.iter().find(|k| k.0 == kind)?;
    let at = CefString::from(origin);
    let v = context.content_setting(Some(&at), Some(&at), *setting);
    if v == ContentSettingValues::ALLOW { Some(true) } else if v == ContentSettingValues::BLOCK { Some(false) } else { None }
}

/// A camera or microphone ask, from what was decided: yes when all of it is allowed, no when any is blocked, else
/// the person says.
pub fn settled(private: bool, jar: &str, origin: &str, kinds: &[&str]) -> Option<bool> {
    let context = crate::web::jars::context_in(private, jar)?;
    settle(kinds.iter().map(|k| decided(&context, origin, k)))
}

/// The sites' settings of the shared profile, in a space's own (jars.rs) as it opens: a site is allowed or blocked in all.
pub fn copy(to: &RequestContext) {
    let Some(from) = crate::web::context(false) else { return };
    for origin in crate::zgx_host::setting("permission_sites").split_whitespace() {
        let at = CefString::from(origin);
        for (_, setting, ..) in KINDS { to.set_content_setting(Some(&at), Some(&at), setting, from.content_setting(Some(&at), Some(&at), setting)); }
    }
}

fn settle(answers: impl Iterator<Item = Option<bool>>) -> Option<bool> {
    let all: Vec<_> = answers.collect();
    if all.contains(&Some(false)) { Some(false) } else if all.is_empty() || all.contains(&None) { None } else { Some(true) }
}

/// The sites looked at and what each has, as JSON (`{origin: {kind: bool}}`), until the shell takes it.
static LOOKED: Mutex<Option<String>> = Mutex::new(None);
pub fn take() -> Option<String> { LOOKED.lock().unwrap().take() }

// `set`: an origin, a kind and what to decide for it (none asks again).
wrap_task! {
    struct Permits {
        private: bool,
        set: Vec<(String, String, Option<bool>)>,
        look: Vec<String>,
    }

    impl Task {
        fn execute(&self) {
            let Some(context) = crate::web::context(self.private) else { return };
            for (origin, kind, to) in &self.set {
                let Some((_, setting, ..)) = KINDS.iter().find(|k| k.0 == kind.as_str()) else { continue };
                let at = CefString::from(origin.as_str());
                let to = match to { Some(true) => ContentSettingValues::ALLOW, Some(false) => ContentSettingValues::BLOCK, None => ContentSettingValues::DEFAULT };
                let all = if self.private { vec![context.clone()] } else { crate::web::jars::contexts() };
                for c in all { c.set_content_setting(Some(&at), Some(&at), *setting, to); }
            }
            if self.look.is_empty() { return }
            let sites: Map<String, Value> = self.look.iter().map(|o| {
                let has: Map<String, Value> = KINDS.iter().filter_map(|k| Some((k.0.to_string(), json!(decided(&context, o, k.0)?)))).collect();
                (o.clone(), Value::Object(has))
            }).collect();
            *LOOKED.lock().unwrap() = Some(Value::Object(sites).to_string());
            crate::web::wake_ui();
        }
    }
}

/// Decides `set`, then reads what the sites in `look` have (`take`), in the private windows or the others.
pub fn run(private: bool, set: Vec<(String, String, Option<bool>)>, look: Vec<String>) { post_task(ThreadId::UI, Some(&mut Permits::new(private, set, look))); }

/// `list` (space-separated) with `origin` in it; none when it already was.
pub fn with_site(list: &str, origin: &str) -> Option<String> {
    (!list.split(' ').any(|o| o == origin)).then(|| format!("{list} {origin}").trim().to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_site_is_asked_about_only_while_undecided() {
        use super::*;
        assert_eq!(media_kinds(3), ["camera", "microphone"]);
        assert_eq!(prompt_kinds(256 | 16), ["location"]);
        assert_eq!(settle([Some(true), Some(true)].into_iter()), Some(true));
        assert_eq!(settle([Some(true), None].into_iter()), None);
        assert_eq!(settle([None, Some(false)].into_iter()), Some(false));
        assert_eq!(settle([].into_iter()), None, "a shared screen is asked for every time");
        assert_eq!(with_site("https://a.com", "https://b.com").as_deref(), Some("https://a.com https://b.com"));
        assert_eq!(with_site("https://a.com", "https://a.com"), None);
    }
}
