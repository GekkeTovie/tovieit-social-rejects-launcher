//! Banners for the scrolling news strip on the Library page.
//!
//! The content lives in `assets/news.json`, not in the translation files: a new
//! banner is one object in that file with a title and a text per language. A
//! text that is missing falls back to English, so a half-translated banner
//! still shows up. The file is read from disk when the launcher finds one
//! (next to the exe, in the working folder or in the install folder), so an
//! installed launcher can take a new banner without a new build; the copy in
//! this repository is the built-in default.

use macroquad::color::Color;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Language that is used when a banner has no text in the active language.
pub const FALLBACK_LANGUAGE: &str = "en";

/// The copy of the file that ships with this build.
const BUILT_IN_NEWS: &str = include_str!("../assets/news.json");

/// One text in one or more languages, keyed by language code (`en`, `nl`, ...).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(transparent)]
pub struct Localized(BTreeMap<String, String>);

impl Localized {
    /// Text for `code`, else English, else any text; empty when there is none.
    pub fn text(&self, code: &str) -> &str {
        if let Some(found) = self.find(code) {
            return found;
        }
        if let Some(found) = self.find(FALLBACK_LANGUAGE) {
            return found;
        }
        self.0
            .values()
            .map(|value| value.trim())
            .find(|value| !value.is_empty())
            .unwrap_or("")
    }

    /// Text for `code` only, without the fallback.
    #[cfg(test)]
    pub fn text_exact(&self, code: &str) -> Option<&str> {
        self.find(code)
    }

    fn find(&self, code: &str) -> Option<&str> {
        self.0
            .get(code)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    }
}

/// One banner in the strip.
#[derive(Debug, Clone, Deserialize)]
pub struct Banner {
    pub id: String,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub link: String,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub title: Localized,
    #[serde(default)]
    pub text: Localized,
}

fn enabled_by_default() -> bool {
    true
}

impl Banner {
    /// Title in `code`, with English as fallback.
    pub fn title(&self, code: &str) -> &str {
        self.title.text(code)
    }

    /// One-line text in `code`, with English as fallback.
    pub fn text(&self, code: &str) -> &str {
        self.text.text(code)
    }

    /// A banner is shown when it is enabled, has a title and has a link.
    pub fn shows(&self) -> bool {
        self.enabled && !self.link.trim().is_empty() && !self.title.text("").is_empty()
    }

    /// Accent colour from the data file (`#rrggbb` or `#rrggbbaa`).
    pub fn accent_color(&self) -> Option<Color> {
        parse_hex_color(self.accent.as_deref()?)
    }
}

/// All banners from the data file.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewsFeed {
    #[serde(default)]
    pub banners: Vec<Banner>,
}

impl NewsFeed {
    /// Banners that should be on screen, in file order; one per id.
    pub fn visible(&self) -> Vec<&Banner> {
        let mut seen: Vec<&str> = Vec::new();
        self.banners
            .iter()
            .filter(|banner| {
                if !banner.shows() || seen.iter().any(|id| id.eq_ignore_ascii_case(&banner.id)) {
                    return false;
                }
                seen.push(banner.id.as_str());
                true
            })
            .collect()
    }
}

/// Reads the news file; falls back to the built-in copy when no file is found.
pub fn load() -> NewsFeed {
    let parsed = news_file_candidates()
        .into_iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .and_then(|raw| serde_json::from_str::<NewsFeed>(&raw).ok());
    parsed.unwrap_or_else(|| serde_json::from_str::<NewsFeed>(BUILT_IN_NEWS).unwrap_or_default())
}

fn news_file_candidates() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("assets").join("news.json"));
            candidates.push(dir.join("news.json"));
        }
    }
    candidates.push(PathBuf::from("assets").join("news.json"));
    candidates.push(
        crate::mc_engine::standalone_root_dir()
            .join("assets")
            .join("news.json"),
    );
    candidates
}

/// First existing banner icon: `assets/news/<file>`, then the partner logo
/// folder `assets/community/<file>`, then the install folder.
pub fn icon_path(file: &str) -> Option<PathBuf> {
    let name = file.trim();
    if name.is_empty() {
        return None;
    }
    let folders: [&str; 2] = ["news", "community"];
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for folder in folders {
                candidates.push(dir.join("assets").join(folder).join(name));
                candidates.push(dir.join(folder).join(name));
            }
        }
    }
    for folder in folders {
        candidates.push(PathBuf::from("assets").join(folder).join(name));
        candidates.push(crate::mc_engine::standalone_root_dir().join(folder).join(name));
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa` to a colour; `None` when it does not parse.
pub fn parse_hex_color(value: &str) -> Option<Color> {
    let hex = value.trim().trim_start_matches('#');
    let digits: Vec<u8> = hex
        .chars()
        .map(|c| c.to_digit(16).map(|d| d as u8))
        .collect::<Option<Vec<u8>>>()?;
    let pair = |i: usize| (digits[i] as u32) * 16 + digits[i + 1] as u32;
    match digits.len() {
        3 => Some(crate::theme::palette::hex(
            (digits[0] as u32) * 0x11_0000
                + (digits[1] as u32) * 0x11_00
                + (digits[2] as u32) * 0x11,
            1.0,
        )),
        6 => Some(crate::theme::palette::hex(
            pair(0) << 16 | pair(2) << 8 | pair(4),
            1.0,
        )),
        8 => Some(crate::theme::palette::hex(
            pair(0) << 16 | pair(2) << 8 | pair(4),
            pair(6) as f32 / 255.0,
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built_in() -> NewsFeed {
        serde_json::from_str(BUILT_IN_NEWS).expect("assets/news.json parses")
    }

    #[test]
    fn every_banner_has_a_title_and_a_text_in_both_languages() {
        let feed = built_in();
        assert!(!feed.banners.is_empty(), "the news file has banners");
        for banner in &feed.banners {
            for code in ["en", "nl"] {
                assert!(
                    banner.title.text_exact(code).is_some(),
                    "banner '{}' has no {} title",
                    banner.id,
                    code
                );
                assert!(
                    banner.text.text_exact(code).is_some(),
                    "banner '{}' has no {} text",
                    banner.id,
                    code
                );
            }
        }
    }

    #[test]
    fn banner_ids_are_unique_and_every_link_is_a_url() {
        let feed = built_in();
        let mut ids: Vec<&str> = feed.banners.iter().map(|b| b.id.as_str()).collect();
        ids.sort_unstable();
        let total = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), total, "banner ids are unique");
        for banner in &feed.banners {
            let link = banner.link.trim();
            assert!(
                link.starts_with("https://") || link.starts_with("http://"),
                "banner '{}' needs an http(s) link",
                banner.id
            );
        }
    }

    #[test]
    fn the_sidetone_banner_is_first_and_uses_the_partner_icon() {
        let feed = built_in();
        let first = feed.banners.first().expect("a first banner");
        assert_eq!(first.id, "sidetone");
        assert_eq!(first.icon.as_deref(), Some("sidetone-logo.png"));
        assert!(first.link.contains("Dolfijn004/Sidetone"));
        assert!(first.title.text_exact("nl").is_some());
    }

    #[test]
    fn a_missing_translation_falls_back_to_english() {
        let banner: Banner = serde_json::from_str(
            r#"{"id":"x","link":"https://example.invalid","title":{"en":"Hello"},"text":{"en":"Body"}}"#,
        )
        .unwrap();
        assert_eq!(banner.title("nl"), "Hello");
        assert_eq!(banner.text("nl"), "Body");
        assert_eq!(banner.title("de"), "Hello");
    }

    #[test]
    fn disabled_or_linkless_banners_do_not_show() {
        let feed: NewsFeed = serde_json::from_str(
            r#"{"banners":[
                {"id":"on","link":"https://a.invalid","title":{"en":"On"},"text":{"en":"t"}},
                {"id":"off","enabled":false,"link":"https://b.invalid","title":{"en":"Off"},"text":{"en":"t"}},
                {"id":"nolink","title":{"en":"No link"},"text":{"en":"t"}}
            ]}"#,
        )
        .unwrap();
        let visible: Vec<&str> = feed.visible().iter().map(|b| b.id.as_str()).collect();
        assert_eq!(visible, vec!["on"]);
    }

    #[test]
    fn accent_colours_parse_and_bad_values_are_ignored() {
        assert!(parse_hex_color("#7c6cf0").is_some());
        assert!(parse_hex_color("e6a96b").is_some());
        assert!(parse_hex_color("#fff").is_some());
        assert!(parse_hex_color("#7c6cf080").is_some());
        assert!(parse_hex_color("nope").is_none());
        assert!(parse_hex_color("#12345").is_none());
    }
}
