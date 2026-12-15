//! UI text in more than one language.
//!
//! Every language is one JSON file in `assets/i18n/`. `build.rs` collects those
//! files, so adding a language means adding a file with the same keys; no code
//! change is needed. English is the fallback: a key that is missing in the current
//! language shows the English text.

use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, RwLock};

/// One JSON text per file in `assets/i18n/`, written by `build.rs`.
mod generated {
    include!(concat!(env!("OUT_DIR"), "/i18n_languages.rs"));
}

pub use generated::LANGUAGE_FILES;

/// Language used when the saved or system language is not available.
pub const FALLBACK_LANGUAGE: &str = "en";
/// Saved setting that means "follow the operating system".
pub const SYSTEM_LANGUAGE: &str = "system";

#[derive(Debug, Clone, Deserialize)]
pub struct LanguageFile {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub strings: BTreeMap<String, String>,
}

struct Active {
    code: String,
    strings: HashMap<String, &'static str>,
}

static ACTIVE: RwLock<Option<Active>> = RwLock::new(None);
static MISSING: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);

fn parse_language(code: &str) -> Option<LanguageFile> {
    LANGUAGE_FILES
        .iter()
        .filter_map(|raw| serde_json::from_str::<LanguageFile>(raw).ok())
        .find(|f| f.code.eq_ignore_ascii_case(code.trim()))
}

/// Every language in the app: `(code, name as the language calls itself)`.
pub fn languages() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for raw in LANGUAGE_FILES {
        if let Ok(file) = serde_json::from_str::<LanguageFile>(raw) {
            if file.code.trim().is_empty() || file.name.trim().is_empty() {
                continue;
            }
            if out.iter().any(|(c, _)| c.eq_ignore_ascii_case(&file.code)) {
                continue;
            }
            out.push((file.code, file.name));
        }
    }
    out.sort_by(|a, b| {
        let rank = |code: &str| if code == FALLBACK_LANGUAGE { 0 } else { 1 };
        rank(&a.0)
            .cmp(&rank(&b.0))
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
    });
    out
}

/// Makes `code` the language of every following `t()` call. Unknown codes fall back to English.
pub fn set_language(code: &str) {
    let file = parse_language(code);
    let active_code = file
        .as_ref()
        .map(|f| f.code.clone())
        .unwrap_or_else(|| FALLBACK_LANGUAGE.to_string());

    let mut strings: HashMap<String, &'static str> = HashMap::new();
    if let Some(fallback) = parse_language(FALLBACK_LANGUAGE) {
        for (key, value) in fallback.strings {
            strings.insert(key, Box::leak(value.into_boxed_str()));
        }
    }
    if let Some(file) = file {
        for (key, value) in file.strings {
            strings.insert(key, Box::leak(value.into_boxed_str()));
        }
    }

    let mut guard = ACTIVE.write().unwrap_or_else(|e| e.into_inner());
    *guard = Some(Active {
        code: active_code,
        strings,
    });
}

/// Code of the language that is active now.
pub fn current() -> String {
    let guard = ACTIVE.read().unwrap_or_else(|e| e.into_inner());
    guard
        .as_ref()
        .map(|a| a.code.clone())
        .unwrap_or_else(|| FALLBACK_LANGUAGE.to_string())
}

/// Turns a saved setting (`system`, `en`, `nl`, ...) into a language this build has.
pub fn resolve(saved: &str) -> String {
    let wanted = saved.trim();
    if wanted.is_empty() || wanted.eq_ignore_ascii_case(SYSTEM_LANGUAGE) {
        return system_language();
    }
    if parse_language(wanted).is_some() {
        return wanted.to_string();
    }
    FALLBACK_LANGUAGE.to_string()
}

/// Language of the operating system; English when it cannot be read or has no language file.
pub fn system_language() -> String {
    match system_locale_code() {
        Some(code) if parse_language(&code).is_some() => code,
        _ => FALLBACK_LANGUAGE.to_string(),
    }
}

#[cfg(windows)]
fn system_locale_code() -> Option<String> {
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

    let langid = unsafe { GetUserDefaultUILanguage() } as u32;
    let primary = (langid & 0x03ff) as u16;
    let code = match primary {
        0x09 => "en",
        0x13 => "nl",
        0x07 => "de",
        0x0c => "fr",
        0x0a => "es",
        0x10 => "it",
        0x16 => "pt",
        0x1d => "sv",
        0x06 => "da",
        0x14 => "nb",
        0x15 => "pl",
        0x19 => "ru",
        0x04 => "zh",
        0x11 => "ja",
        0x12 => "ko",
        _ => return None,
    };
    Some(code.to_string())
}

#[cfg(not(windows))]
fn system_locale_code() -> Option<String> {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(var) {
            let value = value.trim();
            if !value.is_empty() && value != "C" && value != "POSIX" {
                let prefix = value.split(['_', '.', '@']).next().unwrap_or(value);
                if !prefix.is_empty() {
                    return Some(prefix.to_lowercase());
                }
            }
        }
    }
    None
}

/// Text for `key` in the active language, or English, or the key itself.
pub fn t(key: &str) -> &'static str {
    let unset = ACTIVE
        .read()
        .map(|guard| guard.is_none())
        .unwrap_or(true);
    if unset {
        // Text is read before the saved language is applied; start on the fallback.
        set_language(FALLBACK_LANGUAGE);
    }
    {
        let guard = ACTIVE.read().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = guard.as_ref() {
            if let Some(text) = active.strings.get(key) {
                return text;
            }
        }
    }
    let mut cache = MISSING.lock().unwrap_or_else(|e| e.into_inner());
    let map = cache.get_or_insert_with(HashMap::new);
    if let Some(text) = map.get(key) {
        return text;
    }
    let leaked: &'static str = Box::leak(key.to_string().into_boxed_str());
    map.insert(key.to_string(), leaked);
    leaked
}

/// Text for `key` with the `{}` placeholders filled from `args`, in order.
pub fn tf(key: &str, args: &[&dyn std::fmt::Display]) -> String {
    let template = t(key);
    let mut out = String::with_capacity(template.len() + 32);
    let mut rest = template;
    let mut index = 0;
    while let Some(pos) = rest.find("{}") {
        out.push_str(&rest[..pos]);
        if let Some(arg) = args.get(index) {
            out.push_str(&arg.to_string());
        }
        index += 1;
        rest = &rest[pos + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn language(code: &str) -> LanguageFile {
        parse_language(code).unwrap_or_else(|| panic!("language file {} is missing", code))
    }

    fn t_lookup(file: &LanguageFile, key: &str) -> String {
        file.strings
            .get(key)
            .cloned()
            .unwrap_or_else(|| panic!("{} is missing in {}", key, file.code))
    }

    /// Formats a key in a named language without touching the global language,
    /// so tests can run in parallel.
    fn tf_in(code: &str, key: &str, args: &[&dyn std::fmt::Display]) -> String {
        let file = language(code);
        let mut out = t_lookup(&file, key);
        for arg in args {
            out = out.replacen("{}", &arg.to_string(), 1);
        }
        out
    }

    #[test]
    fn english_and_dutch_have_the_same_keys() {
        let en = language("en");
        let nl = language("nl");
        let missing_in_nl: Vec<&String> = en
            .strings
            .keys()
            .filter(|k| !nl.strings.contains_key(*k))
            .collect();
        let missing_in_en: Vec<&String> = nl
            .strings
            .keys()
            .filter(|k| !en.strings.contains_key(*k))
            .collect();
        assert!(
            missing_in_nl.is_empty(),
            "nl.json misses keys: {:?}",
            missing_in_nl
        );
        assert!(
            missing_in_en.is_empty(),
            "en.json misses keys: {:?}",
            missing_in_en
        );
    }

    #[test]
    fn every_language_has_full_and_non_empty_text() {
        let english_keys = language("en").strings.len();
        for (code, name) in languages() {
            let file = language(&code);
            assert!(!name.trim().is_empty(), "{} has no name", code);
            assert!(
                file.strings.len() >= english_keys,
                "{} has fewer keys than English",
                code
            );
            for (key, value) in &file.strings {
                assert!(
                    !value.trim().is_empty(),
                    "{} has an empty text for {}",
                    code,
                    key
                );
            }
        }
    }

    #[test]
    fn dutch_and_english_text_differ_where_it_matters() {
        let en = language("en");
        let nl = language("nl");
        assert_eq!(t_lookup(&en, "nav_library"), "Library");
        assert_eq!(t_lookup(&nl, "nav_library"), "Bibliotheek");
        assert_eq!(t_lookup(&en, "community_by_line"), "{} by {}");
        assert_eq!(t_lookup(&nl, "community_by_line"), "{} door {}");
        assert_eq!(
            tf_in(
                "nl",
                "community_by_line",
                &[&"Sidetone", &"Dolfijn004"],
            ),
            "Sidetone door Dolfijn004"
        );
        assert_eq!(
            tf_in(
                "en",
                "community_by_line",
                &[&"Sidetone", &"Dolfijn004"],
            ),
            "Sidetone by Dolfijn004"
        );
    }

    #[test]
    fn unknown_language_falls_back_to_english() {
        set_language("xx");
        assert_eq!(current(), FALLBACK_LANGUAGE);
        assert_eq!(t("nav_library"), "Library");
        set_language("nl");
        assert_eq!(current(), "nl");
        assert_eq!(t("nav_library"), "Bibliotheek");
        set_language(FALLBACK_LANGUAGE);
    }

    #[test]
    fn missing_key_returns_the_key_instead_of_panicking() {
        assert_eq!(t("this_key_does_not_exist"), "this_key_does_not_exist");
    }

    /// Narrow regression check: no direct `fonts.draw`/`fonts.draw_mono` call in
    /// `ui.rs` passes a literal string. Text through other helpers is not checked.
    #[test]
    fn ui_fonts_draw_has_no_literal_text() {
        let ui = include_str!("ui.rs");
        assert!(
            !ui.contains("fonts.draw(\""),
            "ui.rs still draws a hard-coded string with fonts.draw"
        );
        assert!(
            !ui.contains("fonts.draw_mono(\""),
            "ui.rs still draws a hard-coded string with fonts.draw_mono"
        );
    }
}
