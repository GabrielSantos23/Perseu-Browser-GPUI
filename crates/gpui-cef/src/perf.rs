//! Debug counters under the `perf` log target: how often each thing happened
//! in the last second, logged once a second as one line. Nothing is counted
//! unless `RUST_LOG` has `perf=debug`.

use std::{collections::BTreeMap, sync::Mutex, time::Instant};

static COUNTS: Mutex<Option<(Instant, BTreeMap<&'static str, u64>)>> = Mutex::new(None);

fn enabled() -> bool {
    log::log_enabled!(target: "perf", log::Level::Debug)
}

/// Adds `n` to the counter `what` for the current second.
pub fn count(what: &'static str, n: u64) {
    if !enabled() {
        return;
    }
    if let Ok(mut counts) = COUNTS.lock() {
        let (_, map) = counts.get_or_insert_with(|| (Instant::now(), BTreeMap::new()));
        *map.entry(what).or_default() += n;
    }
}

/// Logs the counts and starts over, once a second has gone by. Called from
/// the pump, which ticks whether or not anything happens.
pub(crate) fn flush() {
    if !enabled() {
        return;
    }
    let Ok(mut counts) = COUNTS.lock() else {
        return;
    };
    let (since, map) = counts.get_or_insert_with(|| (Instant::now(), BTreeMap::new()));
    let elapsed = since.elapsed().as_secs_f64();
    if elapsed < 1. {
        return;
    }
    let line: Vec<String> = map
        .iter()
        .map(|(what, n)| format!("{what}={:.1}", *n as f64 / elapsed))
        .collect();
    log::debug!(target: "perf", "per second: {}", line.join(" "));
    map.clear();
    *since = Instant::now();
}
