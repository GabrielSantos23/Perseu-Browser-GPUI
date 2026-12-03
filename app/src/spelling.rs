//! Which languages pages are spell checked in.
//!
//! On Windows Chromium uses the system's own spell checker for the languages
//! Windows has one for, and downloads Hunspell dictionaries from Google for
//! the rest into `User Data\Dictionaries`. Orbit ships none of its own.

/// The dictionaries Chromium has, by the code it wants. The first of a
/// language's regions is the one a bare language, like `en`, gets.
/// shortcut: copied from Chromium's `kSupportedSpellcheckLanguages`; recheck
/// it when the engine moves to a new major version.
pub const SUPPORTED: &[&str] = &[
    "af", "bg", "ca", "cs", "cy", "da", "de", "de-CH", "el", "en-US", "en-AU", "en-CA", "en-GB",
    "es", "es-419", "es-AR", "es-ES", "es-MX", "es-US", "et", "fa", "fo", "fr", "fr-FR", "he",
    "hi", "hr", "hu", "hy", "id", "it", "it-IT", "ko", "lt", "lv", "nb", "nl", "pl", "pt-BR",
    "pt-PT", "ro", "ru", "sh", "sk", "sl", "sq", "sr", "sv", "sv-SE", "ta", "tg", "tr", "uk", "vi",
];

/// `sv_se` or `zh-Hans-CN` as Chromium writes them: `sv-SE`, `zh-CN`. `None`
/// when there is no telling.
fn spellcheck_language(preferred: &str) -> Option<String> {
    let mut parts = preferred.split(['-', '_']);
    let language = parts.next().filter(|language| !language.is_empty())?;
    let language = language.to_ascii_lowercase();
    let region = parts.find(|part| part.len() == 2);
    Some(match region {
        Some(region) => format!("{language}-{}", region.to_ascii_uppercase()),
        None => language,
    })
}

/// The dictionary for a language tag: the same one, or failing that one for
/// its language, like `pt-BR` for `pt`. `None` when Chromium has none.
fn dictionary_for(tag: &str) -> Option<&'static str> {
    let exact = |tag: &str| SUPPORTED.iter().find(|code| code.eq_ignore_ascii_case(tag));
    if let Some(code) = exact(tag) {
        return Some(code);
    }
    let tag = spellcheck_language(tag)?;
    let language = tag.split('-').next()?;
    exact(&tag)
        .or_else(|| exact(language))
        .or_else(|| {
            SUPPORTED.iter().find(|code| {
                code.strip_prefix(language)
                    .is_some_and(|rest| rest.starts_with('-'))
            })
        })
        .copied()
}

/// What to give `Runtime::set_spellcheck` for tags a person chose: each one's
/// dictionary, once, in their order. Tags with none are left out.
pub fn dictionaries(tags: &[String]) -> Vec<String> {
    let mut codes: Vec<String> = Vec::new();
    for code in tags.iter().filter_map(|tag| dictionary_for(tag)) {
        if !codes.iter().any(|known| known == code) {
            codes.push(code.to_string());
        }
    }
    codes
}

#[cfg(windows)]
fn system_language() -> Option<String> {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    let mut name = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
    let length = unsafe { GetUserDefaultLocaleName(&mut name) };
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    String::from_utf16(&name[..length]).ok()
}

#[cfg(not(windows))]
fn system_language() -> Option<String> {
    None
}

/// The languages spell check starts with: the system's and English.
pub fn default_languages() -> Vec<String> {
    languages_with(system_language())
}

fn languages_with(system: Option<String>) -> Vec<String> {
    dictionaries(
        &system
            .into_iter()
            .chain(["en-US".to_string()])
            .collect::<Vec<_>>(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(tags: &[&str]) -> Vec<String> {
        dictionaries(&tags.iter().map(|tag| tag.to_string()).collect::<Vec<_>>())
    }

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

    #[test]
    fn tags_become_chromium_s_dictionaries() {
        assert_eq!(codes(&["pt-BR", "en-US", "es"]), ["pt-BR", "en-US", "es"]);
        assert_eq!(codes(&["pt_br", "EN-us"]), ["pt-BR", "en-US"]);
        assert_eq!(codes(&["es-419", "sv-SE"]), ["es-419", "sv-SE"]);
        // A language without its own dictionary takes its language's.
        assert_eq!(
            codes(&["pt", "en", "es-CO", "fr-CA"]),
            ["pt-BR", "en-US", "es", "fr"]
        );
        // Each once; none for what Chromium cannot check.
        assert_eq!(codes(&["en-US", "en", "ja", "zh-Hant-TW", "x"]), ["en-US"]);
    }

    #[test]
    fn the_defaults_are_the_system_s_language_and_english() {
        assert_eq!(languages_with(Some("pt-BR".into())), ["pt-BR", "en-US"]);
        assert_eq!(languages_with(Some("en-US".into())), ["en-US"]);
        assert_eq!(languages_with(Some("ja-JP".into())), ["en-US"]);
        assert_eq!(languages_with(None), ["en-US"]);
    }

    #[test]
    fn every_dictionary_is_its_own() {
        for code in SUPPORTED {
            assert_eq!(dictionary_for(code), Some(*code));
        }
    }
}
