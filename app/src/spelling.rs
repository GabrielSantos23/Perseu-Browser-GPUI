//! Which language pages are spell checked in.
//!
//! On macOS Chromium hands spell checking to the system's own checker, so
//! Orbit needs no dictionary files of its own, and the checker takes one
//! language at a time. That is the first one in System Settings.

/// What to tell Chromium, which wants `sv-SE` where macOS may say
/// `zh-Hans-CN`. `None` when there is no telling.
fn spellcheck_language(preferred: &str) -> Option<String> {
    let mut parts = preferred.split(['-', '_']);
    let language = parts.next().filter(|language| !language.is_empty())?;
    let region = parts.find(|part| part.len() == 2);
    Some(match region {
        Some(region) => format!("{language}-{}", region.to_ascii_uppercase()),
        None => language.to_string(),
    })
}

fn system_language() -> Option<String> {
    None
}

/// For `RuntimeOptions::spellcheck_languages`.
pub fn languages() -> Vec<String> {
    system_language()
        .and_then(|language| spellcheck_language(&language))
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_and_region_stay_as_they_are() {
        assert_eq!(spellcheck_language("sv-SE").as_deref(), Some("sv-SE"));
        assert_eq!(spellcheck_language("en_gb").as_deref(), Some("en-GB"));
    }

    #[test]
    fn a_script_is_left_out() {
        assert_eq!(spellcheck_language("zh-Hans-CN").as_deref(), Some("zh-CN"));
    }

    #[test]
    fn a_bare_language_is_enough() {
        assert_eq!(spellcheck_language("fi").as_deref(), Some("fi"));
        assert_eq!(spellcheck_language(""), None);
    }
}
