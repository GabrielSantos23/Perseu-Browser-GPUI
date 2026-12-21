//! Focus mode: the sites in `focus_sites` don't open until the time chosen (`focus_until`, seconds since the epoch),
//! which outlives a restart. ui/broken.luau stands in their place.
use std::sync::atomic::{AtomicU64, Ordering};

static UNTIL: AtomicU64 = AtomicU64::new(0);

pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// As the last run left it.
pub fn start() { UNTIL.store(crate::zgx_host::setting("focus_until").parse().unwrap_or(0), Ordering::Relaxed) }

/// On for `minutes` from now, or off with none.
pub fn set(minutes: u64) {
    // A private window can turn it on too: it's the browser's.
    let _as = crate::store::be_private(false);
    let until = if minutes == 0 { 0 } else { now() + minutes * 60 };
    UNTIL.store(until, Ordering::Relaxed);
    crate::zgx_host::save_setting("focus_until", &until.to_string());
}

/// Whether its time just ran out: said once.
pub fn ended() -> bool {
    let until = UNTIL.load(Ordering::Relaxed);
    let over = until != 0 && now() >= until;
    if over { set(0) }
    over
}

/// Whether `url` waits for the end.
pub fn blocks(url: &str) -> bool {
    now() < UNTIL.load(Ordering::Relaxed) && url.starts_with("http") && crate::blocker::listed(url, crate::zgx_host::setting("focus_sites").split_whitespace())
}

/// For the scripts: the time it ends here ("15:40"), or none.
pub fn json() -> String {
    let until = UNTIL.load(Ordering::Relaxed);
    let at = if now() < until { crate::pages::clock(until) } else { String::new() };
    serde_json::json!({ "at": at }).to_string()
}
