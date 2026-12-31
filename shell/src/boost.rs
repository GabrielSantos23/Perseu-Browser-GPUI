//! Boost: a site's own CSS and JavaScript, run in its pages as each one loads. Kept in the profile's boosts.json as
//! `{host: {"css", "js", "on"}}`; a preference, so a private window keeps what it sets too.
use serde_json::{json, Map, Value};
use std::sync::Mutex;

static CACHE: Mutex<Option<Map<String, Value>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Map<String, Value>) -> R) -> R {
    let mut c = CACHE.lock().unwrap();
    let map = c.get_or_insert_with(|| match serde_json::from_str(&crate::store::read_pref("boosts.json")) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    });
    f(map)
}

/// Every site's boost, as the scripts read it.
pub fn all() -> String { with(|m| Value::Object(m.clone()).to_string()) }

/// Sets one site's boost; empty and off, it is forgotten.
pub fn set(host: &str, css: &str, js: &str, on: bool) {
    let body = with(|m| {
        if css.trim().is_empty() && js.trim().is_empty() {
            m.remove(host);
        } else {
            m.insert(host.into(), json!({"css": css, "js": js, "on": on}));
        }
        Value::Object(m.clone()).to_string()
    });
    crate::store::write_pref("boosts.json", &body);
}

/// One more rule at the end of a site's style, its boost on again (an element picked in the page, page_scripts/pick.js).
pub fn add(host: &str, rule: &str) {
    let (css, js) = with(|m| {
        let s = |k: &str| m.get(host).and_then(|b| b.get(k)).and_then(Value::as_str).unwrap_or("").trim_end().to_string();
        (s("css"), s("js"))
    });
    set(host, &if css.is_empty() { rule.to_string() } else { format!("{css}\n{rule}") }, &js, true);
}

/// What runs in a page of `url` once it has loaded, if its site has a boost that is on: the style, then the
/// script, each run on its own so a mistake in the script leaves the style. Not `eval`: a page's CSP would refuse it.
pub fn scripts(url: &str) -> Vec<String> {
    let host = crate::web::host(url);
    let Some((css, js)) = with(|m| {
        let b = m.get(&host)?;
        let s = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        (b.get("on").and_then(Value::as_bool) != Some(false)).then(|| (s("css"), s("js")))
    }) else {
        return Vec::new();
    };
    // The style as one element, replaced on a second run.
    let mut out = vec![format!(
        "(()=>{{let s=document.getElementById('perseus-boost');if(!s){{s=document.createElement('style');s.id='perseus-boost';(document.head||document.documentElement).appendChild(s)}}s.textContent={};}})();",
        serde_json::to_string(&css).unwrap_or_default()
    )];
    if !js.trim().is_empty() {
        out.push(format!("(()=>{{try{{\n{js}\n}}catch(e){{console.error('Boost:',e)}}}})();"));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn script_escapes_and_skips_off() {
        super::with(|m| {
            m.insert("a.test".into(), serde_json::json!({"css": "body{color:red}</style>", "js": "x='`\"'", "on": true}));
            m.insert("b.test".into(), serde_json::json!({"css": "p{}", "js": "", "on": false}));
        });
        let s = super::scripts("https://a.test/page");
        assert!(s.len() == 2 && s[0].contains(r#""body{color:red}</style>""#) && s[1].contains("x='`\"'"));
        assert!(super::scripts("https://b.test/").is_empty());
        assert!(super::scripts("https://c.test/").is_empty());
    }
}
