//! The ad blocker, as Ask's (engine/request_block.rs): adblock-rust matching each page's requests against EasyList,
//! EasyPrivacy and uBlock Origin's lists, and hiding what's left in the page (cosmetic filters and uBO's scriptlets).
//! A page's own navigation is never stopped.
//!
//! EasyList and EasyPrivacy ship in assets/adblock (CC BY-SA 3.0, easylist.to). uBlock's lists and its scriptlet
//! resources (GPL-3.0) aren't shipped: they're downloaded into the profile, as Ask does, from the same addresses, and
//! each list is fetched again when it says it expires (`! Expires:`; uBO's quick fixes, where YouTube's answers land,
//! last 8 hours), else at four days. While the browser is open this is checked every hour.
//!
//! The browser process builds two engines from the lists: the network rules, which it keeps (engine.dat), and what
//! pages need (engine_cosmetic.dat), which each renderer reads to answer its frames' cosmetic rules. A renderer so
//! holds no copy of the network rules.
use adblock::lists::{FilterSet, ParseOptions, RuleTypes};
use adblock::request::Request;
use adblock::resources::Resource;
use adblock::Engine;
use std::collections::HashSet;
use std::io::Read as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, SystemTime};

static ENGINE: RwLock<Option<Arc<Engine>>> = RwLock::new(None);
static ON: AtomicBool = AtomicBool::new(true);

/// The lists, by file name, and where each is kept current (Ask's filter list updater).
const LISTS: [(&str, &str); 6] = [
    ("easylist.txt", "https://easylist.to/easylist/easylist.txt"),
    ("easyprivacy.txt", "https://easylist.to/easylist/easyprivacy.txt"),
    ("ublock-filters.txt", "https://ublockorigin.github.io/uAssets/filters/filters.txt"),
    ("ublock-privacy.txt", "https://ublockorigin.github.io/uAssets/filters/privacy.txt"),
    ("ublock-quick-fixes.txt", "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt"),
    ("ublock-unbreak.txt", "https://ublockorigin.github.io/uAssets/filters/unbreak.txt"),
];
/// uBO's scriptlets and redirect resources, at the commit Ask pins.
const RESOURCES: &str = "https://raw.githubusercontent.com/wintergraham/ask-adblock-resources/d1c47e4fba38ae1211c05b45d2b0c42a35982554/resources.json";
const STALE: Duration = Duration::from_secs(4 * 24 * 3600);
/// The copies shipped, until the profile has its own.
const SHIPPED: [(&str, &[u8]); 2] = [("easylist.txt", include_bytes!("../assets/adblock/easylist.txt.gz")), ("easyprivacy.txt", include_bytes!("../assets/adblock/easyprivacy.txt.gz"))];
/// The script that hides what's left of the ads in a page: a function of `names` and `page` (see cosmetic.js).
pub const COSMETIC: &str = include_str!("cosmetic.js");

fn dir() -> PathBuf { crate::store::profile().join("adblock") }

/// Takes the engine the last run left, or builds it off the UI thread from what's on disk (a second or so; until then
/// nothing is blocked), then fetches the lists that are missing or old and builds it again with them.
pub fn start() {
    if crate::ext::bundled_dir().is_some() {
        return;
    }
    std::thread::spawn(|| {
        let _ = std::fs::create_dir_all(dir());
        match saved() {
            Some(engine) => *ENGINE.write().unwrap() = Some(Arc::new(engine)),
            None => install(),
        }
        loop {
            if refresh() {
                install();
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

/// How long a list's copy lasts: its `! Expires: 8 hours` / `5 days` header (at least an hour), else four days.
fn lifetime(text: &str) -> Duration {
    text.lines().take(30).find_map(|l| {
        let mut w = l.strip_prefix("! Expires:")?.split_whitespace();
        let n: u64 = w.next()?.parse().ok()?;
        let unit = if w.next()?.starts_with("hour") { 3600 } else { 24 * 3600 };
        Some(Duration::from_secs((n * unit).max(3600)))
    }).unwrap_or(STALE)
}

/// engine.dat, when both engines are there and nothing they were built from (the lists, the resources, this build's
/// shipped lists) is newer.
fn saved() -> Option<Engine> {
    let at = |p: PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let made = at(dir().join("engine.dat"))?.min(at(dir().join("engine_cosmetic.dat"))?);
    let from = LISTS.iter().map(|(n, _)| dir().join(n)).chain([dir().join("resources.json")]).chain(std::env::current_exe().ok().into_iter().flat_map(|e| [e.with_extension("dll"), e]));
    if from.filter_map(at).any(|t| t > made) {
        return None;
    }
    let mut engine = Engine::default();
    // A newer adblock crate may not read the old format: then it's built again.
    engine.deserialize(&std::fs::read(dir().join("engine.dat")).ok()?).ok()?;
    engine.use_resources(resources());
    Some(engine)
}

fn install() {
    let _ = std::fs::write(dir().join("engine_cosmetic.dat"), build_lists(true, true).serialize());
    let engine = build();
    let _ = std::fs::write(dir().join("engine.dat"), engine.serialize());
    *ENGINE.write().unwrap() = Some(Arc::new(engine));
}

/// Fetches the lists whose copies are missing or four days old; whether any came.
fn refresh() -> bool {
    let fresh = |p: &PathBuf| {
        let head = std::fs::File::open(p).ok().map(|f| { let mut h = String::new(); let _ = f.take(4096).read_to_string(&mut h); h }).unwrap_or_default();
        std::fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() < lifetime(&head))
    };
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).build();
    let mut got = false;
    for (name, url) in LISTS.iter().copied().chain([("resources.json", RESOURCES)]) {
        let path = dir().join(name);
        if fresh(&path) {
            continue;
        }
        let body = agent.get(url).call().ok().and_then(|r| r.into_string().ok());
        // A list is text with rules in it; anything else (a captive portal's page) is left out.
        if let Some(text) = body.filter(|t| t.len() > 1000 && !t.trim_start().starts_with('<')) {
            got |= std::fs::write(&path, text).is_ok();
        }
    }
    got
}

/// The browser process's engine: the network rules.
fn build() -> Engine { build_lists(true, false) }

/// Whether a list's line is for pages: a cosmetic rule or scriptlet, an exception that turns them off ($generichide,
/// $elemhide…), or a `!#if` directive around them.
fn cosmetic_line(l: &str) -> bool {
    ["##", "#@#", "#?#", "#@?#", "#$#", "#@$#"].iter().any(|m| l.contains(m)) || (l.starts_with("@@") && l.contains("hide")) || l.starts_with("!#")
}

/// `trust`: whether uBO's lists may run trusted scriptlets. `cosmetic`: the renderers' engine, else the network one.
fn build_lists(trust: bool, cosmetic: bool) -> Engine {
    let mut set = FilterSet::new(false);
    for (name, _) in LISTS {
        let text = std::fs::read_to_string(dir().join(name)).ok().or_else(|| {
            let (_, gz) = SHIPPED.iter().find(|(n, _)| *n == name)?;
            let mut text = String::new();
            flate2::read::GzDecoder::new(*gz).read_to_string(&mut text).ok()?;
            Some(text)
        });
        if let Some(mut text) = text {
            if cosmetic {
                text = text.lines().filter(|l| cosmetic_line(l)).collect::<Vec<_>>().join("\n");
            }
            let rule_types = if cosmetic { RuleTypes::All } else { RuleTypes::NetworkOnly };
            // uBO's own lists may run its trusted scriptlets (YouTube's answer to its ad-blocker wall is among them),
            // as uBO and Brave let them; EasyList's may not.
            let trusted = trust && name.starts_with("ublock-");
            set.add_filter_list(text, ParseOptions { permissions: adblock::resources::PermissionMask::from_bits(trusted as u8), rule_types, ..Default::default() });
        }
    }
    let mut engine = Engine::new_with_filter_set(set);
    engine.use_resources(resources());
    engine
}

fn resources() -> Vec<Resource> { crate::store::held("adblock/resources.json").and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default() }

/// Settings › Block trackers and ads. Renderers learn it from a file beside the lists, read as each frame starts.
/// With uBO Lite beside the exe (ext.rs `bundled_dir`) it does the blocking, and this stays off.
pub fn set_on(on: bool) {
    let on = on && crate::ext::bundled_dir().is_none();
    ON.store(on, Ordering::Relaxed);
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(dir().join("off"), if on { "0" } else { "1" });
}

fn web(url: &str) -> bool { url.starts_with("http://") || url.starts_with("https://") }

/// Sites it leaves alone (Settings › Ad blocking off, the site's panel), without their www.
static OFF_SITES: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// Renderers read them from a file too, as they read `off`.
pub fn set_off_sites(list: &str) {
    *OFF_SITES.write().unwrap() = list.split_whitespace().map(str::to_string).collect();
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(dir().join("off_sites"), list);
}

/// Whether `page` (an address) is one of `sites` or under it.
pub fn listed<'a>(page: &str, mut sites: impl Iterator<Item = &'a str>) -> bool {
    let host = crate::web::host(page);
    let host = host.split(':').next().unwrap_or("");
    sites.any(|s| host.strip_suffix(s).is_some_and(|rest| rest.is_empty() || rest.ends_with('.')))
}

/// Whether the page at `top`, whatever its frames, is let show its ads.
pub fn off_for(top: &str) -> bool { listed(top, OFF_SITES.read().unwrap().iter().map(String::as_str)) }

/// Whether a request from `source` (the frame's page) for `url`, of a kind adblock-rust names ("script", "image"…),
/// is an ad or a tracker to stop.
pub fn should_block(url: &str, source: &str, kind: &str) -> bool {
    if !ON.load(Ordering::Relaxed) || !web(url) {
        return false;
    }
    let Some(engine) = ENGINE.read().unwrap().clone() else { return false };
    let Ok(req) = Request::new(url, source, kind, "GET") else { return false };
    engine.check_network_request(&req).should_block()
}

// ---------------------------------------------------------------- in a renderer

/// This renderer's engine, read once from the browser's copy of the page rules; none until the browser has written one.
fn renderer_engine() -> Option<&'static Engine> {
    static LOADED: OnceLock<Option<Engine>> = OnceLock::new();
    LOADED
        .get_or_init(|| {
            let data = crate::store::held("adblock/engine_cosmetic.dat")?;
            let mut engine = Engine::default();
            engine.deserialize(&data).ok()?;
            engine.use_resources(resources());
            Some(engine)
        })
        .as_ref()
}

/// What a frame at `url` runs as it starts: uBO's scriptlets for the site, and the site's rules for the cosmetic script
/// as JSON; with the exceptions the generic rules' answers leave out. None when the blocker is off, or off for the page
/// at `top` the frame is in.
pub fn frame_rules(url: &str, top: &str) -> Option<(String, String, HashSet<String>)> {
    let text = |name| crate::store::held(name).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
    if !web(url) || text("adblock/off") == "1" || listed(top, text("adblock/off_sites").split_whitespace()) {
        return None;
    }
    let r = renderer_engine()?.url_cosmetic_resources(url);
    let page = serde_json::json!({ "hide": r.hide_selectors, "procedural": r.procedural_actions, "generic": !r.generichide }).to_string();
    Some((r.injected_script, page, r.exceptions))
}

/// The generic rules' selectors for the class and id names a frame reported (`{"c": [...], "i": [...]}`), as JSON.
pub fn generic_selectors(names: &str, exceptions: &HashSet<String>) -> String {
    let v: serde_json::Value = serde_json::from_str(names).unwrap_or_default();
    let list = |k: &str| -> Vec<String> { v.get(k).and_then(|a| a.as_array()).into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect() };
    let found = renderer_engine().map(|e| e.hidden_class_id_selectors(list("c"), list("i"), exceptions)).unwrap_or_default();
    serde_json::to_string(&found).unwrap_or_else(|_| "[]".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_site_left_alone_takes_its_subdomains() {
        let off = |page: &str| super::listed(page, ["example.com", "b.org"].into_iter());
        assert!(off("https://example.com/a") && off("https://www.example.com:8080/") && off("http://b.org"));
        assert!(!off("https://notexample.com/") && !off("https://example.com.evil.net/") && !off(""));
    }

    #[test]
    fn ads_are_stopped_and_pages_are_not() {
        *super::ENGINE.write().unwrap() = Some(std::sync::Arc::new(super::build()));
        let ad = "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js";
        assert!(super::should_block(ad, "https://example.com/", "script"));
        assert!(super::should_block("https://www.google-analytics.com/analytics.js", "https://example.com/", "script"));
        assert!(!super::should_block("https://example.com/app.js", "https://example.com/", "script"));
        super::ON.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(!super::should_block(ad, "https://example.com/", "script"));
        super::ON.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    #[test]
    fn a_serialized_engine_answers_cosmetic_rules() {
        let mut set = adblock::lists::FilterSet::new(false);
        set.add_filter_list("##.ad-banner\nexample.com##.promo\nexample.com##.x:has-text(Sponsored)".into(), Default::default());
        let data = adblock::Engine::new_with_filter_set(set).serialize();
        let mut engine = adblock::Engine::default();
        engine.deserialize(&data).unwrap();
        let r = engine.url_cosmetic_resources("https://example.com/");
        assert!(r.hide_selectors.contains(".promo"));
        assert_eq!(r.procedural_actions.len(), 1);
        assert_eq!(engine.hidden_class_id_selectors(["ad-banner"], Vec::<String>::new(), &r.exceptions), [".ad-banner"]);
    }

    #[test]
    fn pages_get_their_rules_and_the_exceptions_to_them() {
        for l in ["##.ad", "example.com#@#.ad", "example.com##+js(nobab)", "@@||example.com^$generichide", "!#if env_chromium", "!#endif"] {
            assert!(super::cosmetic_line(l), "{l}");
        }
        for l in ["||ads.example.com^", "@@||cdn.example.com^$script", "! a comment"] {
            assert!(!super::cosmetic_line(l), "{l}");
        }
    }

    #[test]
    fn a_list_lasts_as_long_as_it_says() {
        assert_eq!(super::lifetime("! Title: x\n! Expires: 8 hours\n"), super::Duration::from_secs(8 * 3600));
        assert_eq!(super::lifetime("! Expires: 5 days (update frequency)\n"), super::Duration::from_secs(5 * 24 * 3600));
        assert_eq!(super::lifetime("! Expires: 0 hours\n"), super::Duration::from_secs(3600));
        assert_eq!(super::lifetime("||ads.example^\n"), super::STALE);
    }

    #[test]
    fn youtube_gets_ubos_trusted_scriptlets() {
        if super::resources().is_empty() {
            return; // no downloaded resources in this profile
        }
        let script = |trust| super::build_lists(trust, true).url_cosmetic_resources("https://www.youtube.com/watch?v=x").injected_script.len();
        assert!(script(true) > script(false), "no trusted scriptlet for YouTube");
    }
}
