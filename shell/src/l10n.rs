//! The interface's language: English, or Brazilian Portuguese (Ask's kit/l10n, cut down to the two). The English in
//! the code is the key: `l10n_pt.json` maps each English phrase to its Portuguese, and the text painters
//! (`draw::galley`, `draw::para`) look every phrase up, so a fixed label needs nothing at its call site. A phrase with
//! values in it goes through [`f`], whose template is the key: `{}` takes the next value, `{0}` a given one.
//! Settings › General › Language switches it at once: every frame is drawn again from the catalog.
use std::{
    collections::HashMap,
    fmt::Display,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};

static PT: AtomicBool = AtomicBool::new(false);

fn catalog() -> &'static HashMap<String, String> {
    static C: OnceLock<HashMap<String, String>> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(include_str!("l10n_pt.json")).expect("l10n_pt.json is a map of strings"))
}

/// "en" or "pt": as the profile has it when it starts, and as Settings changes it (zgx_host.rs).
pub fn set(lang: &str) { PT.store(lang == "pt", Ordering::Relaxed) }

pub fn is_pt() -> bool { PT.load(Ordering::Relaxed) }

/// The language Windows shows its own interface in, as the setting's first value: Portuguese for any Portuguese.
pub fn system() -> &'static str {
    let mut buf = [0u16; 85];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
    let name = String::from_utf16_lossy(&buf[..(n.max(1) as usize - 1)]);
    if name.to_ascii_lowercase().starts_with("pt") { "pt" } else { "en" }
}

/// A phrase in the interface's language; anything the catalog doesn't know (a page title, a name) as it is.
pub fn t(s: &str) -> &str {
    if !is_pt() {
        return s;
    }
    catalog().get(s).map(String::as_str).unwrap_or(s)
}

/// A phrase with values: the template in the interface's language, filled.
pub fn f(template: &str, args: &[&dyn Display]) -> String { fill(t(template), args) }

fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let (mut next, mut rest) = (0, template);
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after.find('}').filter(|&c| after[..c].bytes().all(|b| b.is_ascii_digit()));
        match close {
            Some(c) => {
                let i = if c == 0 { next += 1; next - 1 } else { after[..c].parse().unwrap_or(0) };
                if let Some(a) = args.get(i) {
                    out.push_str(&a.to_string());
                }
                rest = &after[c + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_order_and_by_index() {
        assert_eq!(fill("From {}: {} pages", &[&"Chrome", &3]), "From Chrome: 3 pages");
        assert_eq!(fill("{1} de {0}", &[&"a", &"b"]), "b de a");
        assert_eq!(fill("no {braces here", &[]), "no {braces here");
    }

    #[test]
    fn catalog_parses_and_keeps_placeholders() {
        for (en, pt) in catalog() {
            let count = |s: &str| s.matches('{').count();
            assert_eq!(count(en), count(pt), "{en} → {pt}");
            assert!(!pt.is_empty(), "{en}");
        }
    }
}
