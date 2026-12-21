//! Snoozed tabs: closed now, open again at a time chosen (`snoozed.txt`, a line each: when, space, address, title).
//! One whose time comes while the browser is closed opens at the next start.
use crate::store::{read_pref, write_pref};

const DAY: i64 = 86_400;

#[derive(Clone, Debug, PartialEq)]
pub struct Snoozed { pub due: u64, pub space: usize, pub url: String, pub title: String }

/// When `choice` is, from `now`, both in seconds on the clock here.
fn when(now: i64, choice: &str) -> Option<i64> {
    let (day, hour) = (now.div_euclid(DAY), |day: i64, h: i64| day * DAY + h * 3600);
    Some(match choice {
        "hour" => now + 3600,
        "evening" => if now < hour(day, 18) { hour(day, 18) } else { hour(day + 1, 18) },
        "tomorrow" => hour(day + 1, 9),
        // 1970-01-01 was a Thursday.
        "monday" => hour(day + 7 - (day + 3).rem_euclid(7), 9),
        _ => return None,
    })
}

pub fn due(choice: &str) -> Option<u64> {
    let shift = crate::pages::utc_offset();
    Some((when(crate::focus::now() as i64 + shift, choice)? - shift) as u64)
}

fn parse(text: &str) -> Vec<Snoozed> {
    text.lines().filter_map(|l| {
        let mut f = l.splitn(4, '\t');
        Some(Snoozed { due: f.next()?.parse().ok()?, space: f.next()?.parse().ok()?, url: f.next()?.into(), title: f.next()?.into() })
    }).collect()
}
fn text(list: &[Snoozed]) -> String {
    list.iter().map(|s| format!("{}\t{}\t{}\t{}\n", s.due, s.space, s.url.replace(['\t', '\n', '\r'], ""), s.title.replace(['\t', '\n', '\r'], " "))).collect()
}

pub fn all() -> Vec<Snoozed> { parse(&read_pref("snoozed.txt")) }
pub fn add(s: Snoozed) {
    let mut list = all();
    list.push(s);
    list.sort_by_key(|s| s.due);
    write_pref("snoozed.txt", &text(&list));
}
/// Those `pick` picks, taken off the list.
pub fn take(pick: impl Fn(&Snoozed) -> bool) -> Vec<Snoozed> {
    let (out, rest): (Vec<_>, Vec<_>) = all().into_iter().partition(pick);
    if !out.is_empty() { write_pref("snoozed.txt", &text(&rest)) }
    out
}

/// "Tomorrow 09:00".
pub fn label(due: u64) -> String {
    let shift = crate::pages::utc_offset();
    let day = |t: u64| (t as i64 + shift).div_euclid(DAY);
    format!("{} {}", crate::pages::day_label(day(due), day(crate::focus::now())), crate::pages::clock(due))
}
pub fn json() -> String {
    serde_json::json!(all().iter().map(|s| serde_json::json!({"url": s.url, "title": s.title, "at": label(s.due)})).collect::<Vec<_>>()).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_times_offered() {
        // Monday 2026-12-21, day 20808.
        let at = |day: i64, h: i64| (20_808 + day) * DAY + h * 3600;
        assert_eq!(when(at(0, 10), "hour"), Some(at(0, 11)));
        assert_eq!((when(at(0, 10), "evening"), when(at(0, 19), "evening")), (Some(at(0, 18)), Some(at(1, 18))));
        assert_eq!(when(at(0, 23), "tomorrow"), Some(at(1, 9)));
        assert_eq!((when(at(0, 8), "monday"), when(at(6, 8), "monday")), (Some(at(7, 9)), Some(at(7, 9))));
        assert_eq!(when(0, "never"), None);
    }

    #[test]
    fn a_list_survives_its_file() {
        let list = [Snoozed { due: 5, space: 1, url: "https://a.com/".into(), title: "A\tb".into() }];
        assert_eq!(parse(&text(&list)), [Snoozed { title: "A b".into(), ..list[0].clone() }]);
        assert!(parse("x\t0\ta\tb\nbroken\n").is_empty());
    }
}
