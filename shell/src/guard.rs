//! What stands between a page and where it's going (web.rs `PageRequests`): http addresses go as https (Settings ›
//! Privacy › Always use secure connections), and sites on public lists of phishing and malware are stopped with a
//! warning (ui/broken.luau). The lists are fetched whole into the profile and looked up here: no address leaves the
//! computer. They're the malware-filter project's (gitlab.com/malware-filter, CC BY-SA 4.0), from OpenPhish, PhishTank,
//! IPThreat and abuse.ch's URLhaus.
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, RwLock};
use std::time::{Duration, SystemTime};

const LISTS: [(&str, &str); 2] = [
    ("phishing.txt", "https://malware-filter.gitlab.io/malware-filter/phishing-filter-domains.txt"),
    ("malware.txt", "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-domains-online.txt"),
];
/// The lists are made again twice a day.
const STALE: Duration = Duration::from_secs(12 * 3600);

static BAD: LazyLock<RwLock<HashSet<String>>> = LazyLock::new(Default::default);
/// Sites opened past a warning, until Perseus quits: which warning, and the host.
static ALLOWED: Mutex<Vec<(i32, String)>> = Mutex::new(vec![]);

fn dir() -> PathBuf { crate::store::profile().join("guard") }
fn on(key: &str) -> bool { crate::zgx_host::setting(key) != "0" }

fn hosts(text: &str) -> impl Iterator<Item = &str> { text.lines().map(str::trim).filter(|l| l.contains('.') && !l.starts_with('#') && !l.contains(['/', ' ', '<'])) }

fn load() {
    let texts: Vec<String> = LISTS.iter().filter_map(|(name, _)| std::fs::read_to_string(dir().join(name)).ok()).collect();
    *BAD.write().unwrap_or_else(|e| e.into_inner()) = texts.iter().flat_map(|t| hosts(t)).map(str::to_string).collect();
}

/// Reads the lists the last run left, then keeps them current while the browser is open.
pub fn start() {
    std::thread::spawn(|| {
        load();
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).build();
        loop {
            let mut got = false;
            for (name, url) in LISTS.iter().filter(|_| on("safe_sites")) {
                let path = dir().join(name);
                if std::fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() < STALE) { continue }
                // A page in its place (a captive portal's, an error's) has no list in it: the old copy stays.
                let Some(text) = agent.get(url).call().ok().and_then(|r| r.into_string().ok()).filter(|t| hosts(t).take(100).count() == 100) else { continue };
                let tmp = path.with_extension("tmp");
                got |= std::fs::create_dir_all(dir()).and_then(|()| std::fs::write(&tmp, text)).and_then(|()| std::fs::rename(&tmp, &path)).is_ok();
            }
            if got { load() }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

fn host_of(url: &str) -> Option<String> { crate::web::origin_of(url).map(|(_, h)| h.trim_end_matches('.').to_ascii_lowercase()) }
fn allowed(why: i32, host: &str) -> bool { ALLOWED.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(w, h)| *w == why && h == host) }

/// "Open anyway" on a warning (`why`, `PageState::broke`): that site opens until Perseus quits.
pub fn allow(why: i32, url: &str) {
    if let Some(h) = host_of(url) { ALLOWED.lock().unwrap_or_else(|e| e.into_inner()).push((why, h)) }
}

/// Whether `host`, or a site it's under, is in `bad`.
fn listed(bad: &HashSet<String>, host: &str) -> bool {
    let mut h = host;
    loop {
        if bad.contains(h) { return true }
        match h.split_once('.') { Some((_, up)) if up.contains('.') => h = up, _ => return false }
    }
}

/// Whether `url`'s site is on the lists, with the warning on and not already passed.
pub fn dangerous(url: &str) -> bool {
    host_of(url).is_some_and(|h| listed(&BAD.read().unwrap_or_else(|e| e.into_inner()), &h) && !allowed(crate::web::DANGEROUS, &h) && on("safe_sites"))
}

/// A name only this computer or its network answers to, or a bare IP address: seldom has a certificate to ask for.
fn local(host: &str) -> bool {
    host.starts_with('[') || host.parse::<std::net::Ipv4Addr>().is_ok() || !host.contains('.')
        || [".localhost", ".local", ".lan", ".internal", ".test", ".home.arpa"].iter().any(|t| host.ends_with(t))
}

/// `url` as https, when it's http and should go so.
pub fn upgrade(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let host = host_of(url)?;
    if local(&host) || allowed(crate::web::INSECURE, &host) || !on("https_only") { return None }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some(format!("https://{}{}", rest[..end].trim_end_matches(":80"), &rest[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_site_takes_what_is_under_it_and_nothing_beside_it() {
        let bad: HashSet<String> = hosts("# Title: x.com\nevil.com\nme.blogspot.com\n1.2.3.4\n<html>\n").map(str::to_string).collect();
        assert_eq!(bad.len(), 3);
        assert!(listed(&bad, "evil.com") && listed(&bad, "login.evil.com") && listed(&bad, "1.2.3.4"));
        assert!(!listed(&bad, "notevil.com") && !listed(&bad, "blogspot.com") && !listed(&bad, "you.blogspot.com") && !listed(&bad, "com"));
        assert_eq!(host_of("https://a@EVIL.com.:443/x").as_deref(), Some("evil.com"));
    }

    #[test]
    fn web_addresses_go_as_https_and_local_ones_stay() {
        assert_eq!(upgrade("http://a.com:80/x?u=http://b.com:80").as_deref(), Some("https://a.com/x?u=http://b.com:80"));
        assert_eq!(upgrade("http://a.com:8080").as_deref(), Some("https://a.com:8080"));
        for url in ["https://a.com/", "http://localhost:3000/", "http://192.168.0.1/", "http://[::1]/", "http://router/", "http://nas.local/", "file:///c:/a"] {
            assert_eq!(upgrade(url), None, "{url}");
        }
        allow(crate::web::INSECURE, "http://old-site.com/");
        assert_eq!(upgrade("http://old-site.com/page"), None);
    }
}
