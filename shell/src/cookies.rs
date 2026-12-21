//! Cookie notices refused for the person (Settings › Privacy & security, `cookie_decline`), but on the sites in
//! `cookie_off_sites` (the address bar's site menu).
use crate::zgx_host::setting;

/// What a frame of the page at `top` runs to refuse its notice; none where that's off.
pub fn script(top: &str) -> Option<&'static str> {
    (top.starts_with("http") && setting("cookie_decline") == "1" && !crate::blocker::listed(top, setting("cookie_off_sites").split_whitespace()))
        .then_some(include_str!("page_scripts/cookies.js"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_word_it_presses_accepts() {
        let script = include_str!("page_scripts/cookies.js");
        let words = script.split_once("new Set([").unwrap().1.split_once("]);").unwrap().0;
        let words: Vec<&str> = words.split('\'').skip(1).step_by(2).collect();
        assert!(words.len() > 60);
        let refuses = ["reject", "declin", "den", "refus", "without", "only", "recus", "rejeit", "sem ", "soment", "apenas", "só ", "rechaz", "sin ", "solo", "rejeter",
            "sans", "ablehn", "nur ", "ohne", "rifiut", "senza", "weiger", "afwij", "alleen", "essential cookies"];
        for w in words {
            assert!(refuses.iter().any(|r| w.contains(r)), "{w}");
            assert_eq!(w, w.to_lowercase());
        }
    }
}
