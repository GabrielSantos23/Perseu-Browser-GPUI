//! Searching: the engines, bangs and suggestions, ported from the gpui build (`app/src/url.rs`,
//! `app/src/command_bar.rs`). `!yt lofi` or `lofi !yt` searches YouTube; DuckDuckGo's bang list fills in the rest.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const QUERY_SLOT: &str = "%s";

/// id, name, search template, suggestions template (OpenSearch JSON), home page.
pub const ENGINES: &[(&str, &str, &str, &str, &str)] = &[
    ("google", "Google", "https://www.google.com/search?q=%s", "https://suggestqueries.google.com/complete/search?client=chrome&q=%s", "https://www.google.com/"),
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q=%s", "https://duckduckgo.com/ac/?type=list&q=%s", "https://duckduckgo.com/"),
    ("bing", "Bing", "https://www.bing.com/search?q=%s", "https://www.bing.com/osjson.aspx?query=%s", "https://www.bing.com/"),
    ("brave", "Brave", "https://search.brave.com/search?q=%s", "https://search.brave.com/api/suggest?q=%s", "https://search.brave.com/"),
    ("kagi", "Kagi", "https://kagi.com/search?q=%s", "https://kagisuggest.com/api/autosuggest?q=%s", "https://kagi.com/"),
    ("startpage", "Startpage", "https://www.startpage.com/sp/search?query=%s", "https://www.startpage.com/osuggestions?q=%s", "https://www.startpage.com/"),
    ("ecosia", "Ecosia", "https://www.ecosia.org/search?q=%s", "https://ac.ecosia.org/autocomplete?type=list&q=%s", "https://www.ecosia.org/"),
    ("perplexity", "Perplexity", "https://www.perplexity.ai/search?q=%s", "", "https://www.perplexity.ai/"),
];

pub type Engine = (&'static str, &'static str, &'static str, &'static str, &'static str);

/// The engine `id` names; "custom" is the one added in Settings (`custom_engine`: "name|https://…%s"), no suggestions.
pub fn engine(id: &str) -> Engine {
    if id == "custom" {
        if let Some(e) = custom() {
            return e;
        }
    }
    *ENGINES.iter().find(|e| e.0 == id).unwrap_or(&ENGINES[0])
}

/// The added engine, made `'static` once per change of its setting.
fn custom() -> Option<Engine> {
    static LAST: Mutex<Option<(String, Engine)>> = Mutex::new(None);
    let saved = crate::store::load_settings().into_iter().find(|(k, _)| k == "custom_engine").map(|(_, v)| v).unwrap_or_default();
    let (name, template) = saved.split_once('|')?;
    if !is_search_template(template) {
        return None;
    }
    let mut last = LAST.lock().unwrap();
    if let Some((was, e)) = last.as_ref() {
        if *was == saved {
            return Some(*e);
        }
    }
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let home = template.split_once("://").map(|(scheme, rest)| format!("{scheme}://{}/", rest.split('/').next().unwrap_or(""))).unwrap_or_default();
    let e: Engine = ("custom", leak(name.trim().to_string()), leak(template.trim().to_string()), "", leak(home));
    *last = Some((saved.clone(), e));
    Some(e)
}

#[derive(Debug, PartialEq)]
pub struct Bang {
    pub trigger: &'static str,
    pub name: &'static str,
    pub template: &'static str,
    /// Whose favicon stands for it.
    pub domain: &'static str,
}

const fn bang(trigger: &'static str, name: &'static str, template: &'static str, domain: &'static str) -> Bang {
    Bang { trigger, name, template, domain }
}

#[rustfmt::skip]
pub const BANGS: &[Bang] = &[
    bang("g", "Google", "https://www.google.com/search?q=%s", "google.com"),
    bang("yt", "YouTube", "https://www.youtube.com/results?search_query=%s", "youtube.com"),
    bang("gh", "GitHub", "https://github.com/search?q=%s", "github.com"),
    bang("w", "Wikipedia", "https://en.wikipedia.org/w/index.php?search=%s", "wikipedia.org"),
    bang("r", "Reddit", "https://www.reddit.com/search/?q=%s", "reddit.com"),
    bang("m", "Google Maps", "https://www.google.com/maps/search/%s", "maps.google.com"),
    bang("a", "Amazon", "https://www.amazon.com/s?k=%s", "amazon.com"),
    bang("mdn", "MDN", "https://developer.mozilla.org/search?q=%s", "developer.mozilla.org"),
    bang("crates", "crates.io", "https://crates.io/search?q=%s", "crates.io"),
    bang("docs", "docs.rs", "https://docs.rs/releases/search?query=%s", "docs.rs"),
    bang("npm", "npm", "https://www.npmjs.com/search?q=%s", "npmjs.com"),
    bang("so", "Stack Overflow", "https://stackoverflow.com/search?q=%s", "stackoverflow.com"),
];

/// The bang a word such as "!yt" names: one of ours, else one of DuckDuckGo's.
pub fn find_bang(word: &str) -> Option<&'static Bang> {
    let trigger = word.strip_prefix('!')?;
    BANGS.iter().find(|b| b.trigger.eq_ignore_ascii_case(trigger)).or_else(|| duckduckgo_bangs().get(&trigger.to_lowercase()))
}

/// DuckDuckGo's bangs by trigger, read the first time one is typed (`scripts/update_bangs.py`'s trim).
fn duckduckgo_bangs() -> &'static HashMap<String, Bang> {
    static BANGS: OnceLock<HashMap<String, Bang>> = OnceLock::new();
    BANGS.get_or_init(|| {
        let rows: Vec<[String; 4]> = serde_json::from_str(include_str!("bangs.json")).unwrap_or_default();
        rows.into_iter()
            .filter(|[_, _, _, t]| is_search_template(t))
            .map(|[trigger, name, domain, template]| {
                let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
                (trigger.to_lowercase(), bang(leak(trigger), leak(name), leak(template), leak(domain)))
            })
            .collect()
    })
}

impl Bang {
    pub fn search_url(&self, query: &str) -> String { fill_template(self.template, query) }
    pub fn home_url(&self) -> String { format!("https://{}/", self.domain) }
    /// The site's own suggestions, for the few that answer in OpenSearch JSON.
    pub fn suggestions_url(&self, query: &str) -> Option<String> {
        let t = match self.trigger {
            "g" => ENGINES[0].3,
            "yt" => "https://suggestqueries.google.com/complete/search?client=chrome&ds=yt&q=%s",
            "w" => "https://en.wikipedia.org/w/api.php?action=opensearch&format=json&search=%s",
            _ => return None,
        };
        Some(fill_template(t, query))
    }
}

/// Which bang `input` starts or ends with, and what it searches for.
pub fn bang_search(input: &str) -> Option<(&'static Bang, &str)> {
    let input = input.trim();
    let first = input.split_once(char::is_whitespace).and_then(|(w, rest)| Some((find_bang(w)?, rest.trim_start())));
    let last = || input.rsplit_once(char::is_whitespace).and_then(|(rest, w)| Some((find_bang(w)?, rest.trim_end())));
    first.or_else(last).filter(|(_, q)| !q.is_empty())
}

/// The bang a Space just turned into a pill: `after` is `before` plus one space right after a leading "!bang".
pub fn chip_on_space<'a>(before: &str, after: &'a str) -> Option<(&'static Bang, &'a str)> {
    let (word, rest) = after.split_once(' ')?;
    let b = find_bang(word)?;
    (before.strip_prefix(word) == Some(rest)).then(|| (b, rest.trim_start()))
}

/// Puts a query in a template. In a query string a space may be a plus, in a path it may not.
pub fn fill_template(template: &str, query: &str) -> String {
    let in_path = template.find(QUERY_SLOT).is_some_and(|slot| !template[..slot].contains('?'));
    let enc = urlencode(query);
    template.replace(QUERY_SLOT, &if in_path { enc.replace('+', "%20") } else { enc })
}

pub fn is_search_template(template: &str) -> bool {
    let t = template.trim();
    let rest = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://"));
    let has_host = rest.is_some_and(|r| !r.starts_with(QUERY_SLOT) && r.split(['/', '?', '#']).next() != Some(""));
    has_host && t.contains(QUERY_SLOT) && !t.contains(char::is_whitespace)
}

pub fn urlencode(input: &str) -> String {
    input.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        b' ' => "+".into(),
        _ => format!("%{b:02X}"),
    }).collect()
}

/// Whether typed text is an address rather than words to search for.
pub fn is_address(q: &str) -> bool {
    let q = q.trim();
    let scheme = ["http://", "https://", "file://", "about:", "chrome://", "data:", "view-source:"].iter().any(|s| q.starts_with(s));
    scheme || (!q.contains(' ') && (q.starts_with("localhost") || q.contains('.') && !q.ends_with('.') && !q.starts_with('.')))
}

/// What the address field's text becomes: an address as typed, a bare host as https, a bang's search, or a search.
pub fn to_url(q: &str, engine_id: &str) -> String {
    let q = q.trim();
    if let Some((b, words)) = bang_search(q) {
        return b.search_url(words);
    }
    if let Some(b) = find_bang(q) {
        return b.home_url();
    }
    if is_address(q) {
        let scheme = ["http://", "https://", "file://", "about:", "chrome://", "data:", "view-source:"].iter().any(|s| q.starts_with(s));
        return if scheme { q.to_string() } else if q.starts_with("localhost") { format!("http://{q}") } else { format!("https://{q}") };
    }
    fill_template(engine(engine_id).2, q)
}

pub fn parse_suggestions(body: &str) -> Vec<String> {
    let json: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    json.get(1).and_then(|l| l.as_array()).map(|l| l.iter().filter_map(|i| i.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// The engine's suggestions for what is typed, fetched off the UI thread. Only the newest query's answer is kept.
#[derive(Clone, Default)]
pub struct Suggester {
    got: Arc<Mutex<(String, Vec<String>)>>,
    asked: Arc<Mutex<String>>,
}

impl Suggester {
    /// Asks `url` for `query`'s suggestions unless it already has; `wake` repaints when they come.
    pub fn ask(&self, query: &str, url: Option<String>, wake: impl Fn() + Send + 'static) {
        let mut asked = self.asked.lock().unwrap();
        if *asked == query {
            return;
        }
        *asked = query.to_string();
        let Some(url) = url else {
            *self.got.lock().unwrap() = (query.into(), vec![]);
            return;
        };
        let (got, asked, query) = (self.got.clone(), self.asked.clone(), query.to_string());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120)); // a pause in typing
            if *asked.lock().unwrap() != query {
                return;
            }
            let body = ureq::AgentBuilder::new().timeout(Duration::from_secs(2)).build().get(&url).call().ok().and_then(|r| r.into_string().ok());
            if let Some(body) = body {
                if *asked.lock().unwrap() == query {
                    *got.lock().unwrap() = (query, parse_suggestions(&body));
                    wake();
                }
            }
        });
    }

    /// The suggestions for `query`, if they have come.
    pub fn for_query(&self, query: &str) -> Vec<String> {
        let g = self.got.lock().unwrap();
        if g.0 == query { g.1.clone() } else { vec![] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bangs_search_their_site() {
        assert_eq!(to_url("lofi !yt", "google"), "https://www.youtube.com/results?search_query=lofi");
        assert_eq!(to_url("!gh egui", "google"), "https://github.com/search?q=egui");
        assert_eq!(to_url("!yt", "google"), "https://youtube.com/");
        assert!(find_bang("!imdb").is_some(), "DuckDuckGo's list loads");
        assert!(bang_search("!qqqzz lofi").is_none());
        assert_eq!(chip_on_space("!yt", "!yt ").map(|(b, r)| (b.name, r)), Some(("YouTube", "")));
        assert!(chip_on_space("x", "!yt lofi").is_none(), "pasted text makes no pill");
    }

    #[test]
    fn typed_text_becomes_an_address() {
        assert_eq!(to_url("example.com", "google"), "https://example.com");
        assert_eq!(to_url("http://a.b/c", "google"), "http://a.b/c");
        assert_eq!(to_url("localhost:3000", "google"), "http://localhost:3000");
        assert_eq!(to_url("rust egui & cef", "google"), "https://www.google.com/search?q=rust+egui+%26+cef");
        assert_eq!(to_url("cats", "duckduckgo"), "https://duckduckgo.com/?q=cats");
        assert_eq!(parse_suggestions(r#"["ca",["cats","cars"]]"#), vec!["cats", "cars"]);
    }
}
