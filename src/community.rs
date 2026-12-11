//! Community section: projects from other people that TovieIT | Social Rejects works with.
//!
//! The whole list lives in `assets/community.json`. Add one object to `projects`
//! there and the section shows it; the page code does not change.
//!
//! Every download link comes from the author's own GitHub release. This launcher
//! never mirrors, re-hosts or bundles a partner's files. If the GitHub API fails,
//! or the release has no file for this platform, the section falls back to the
//! author's releases page.

use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Partner list, embedded at build time from `assets/community.json`.
const COMMUNITY_DATA: &str = include_str!("../assets/community.json");

/// Operating system the launcher runs on, used to pick the right install file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOs {
    Windows,
    Linux,
    MacOs,
    Other,
}

impl HostOs {
    pub fn from_key(key: &str) -> Self {
        match key {
            "windows" => HostOs::Windows,
            "linux" => HostOs::Linux,
            "macos" => HostOs::MacOs,
            _ => HostOs::Other,
        }
    }

    /// Key used in `assets/community.json` under `install`.
    pub fn key(self) -> &'static str {
        match self {
            HostOs::Windows => "windows",
            HostOs::Linux => "linux",
            HostOs::MacOs => "macos",
            HostOs::Other => "",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HostOs::Windows => "Windows",
            HostOs::Linux => "Linux",
            HostOs::MacOs => "macOS",
            HostOs::Other => "Unknown system",
        }
    }
}

/// The system this build runs on.
pub fn host_os() -> HostOs {
    HostOs::from_key(std::env::consts::OS)
}

/// Where people find the SocialRejects community. The button texts are translated
/// in `assets/i18n/`; only the addresses live here.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct CommunityLinks {
    #[serde(default)]
    pub discord_url: String,
    #[serde(default)]
    pub github_url: String,
}

/// One install file type for one platform, for example the Windows `.exe`.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct PlatformTarget {
    /// Translation key for the button text, for example `community_target_windows`.
    #[serde(default)]
    pub label_key: Option<String>,
    #[serde(default)]
    pub label: String,
    /// File endings that are acceptable, for example `[".exe"]`.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Words that should appear in the file name; a match scores higher.
    #[serde(default)]
    pub must_contain: Vec<String>,
    /// Words that rule a file out, for example `uninstall`.
    #[serde(default)]
    pub avoid: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PartnerProject {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub author: String,
    /// Translation key for the one-line description, for example `summary_sidetone`.
    #[serde(default)]
    pub summary_key: Option<String>,
    /// Plain text fallback when no `summary_key` is set.
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub repo_url: String,
    #[serde(default)]
    pub releases_url: String,
    #[serde(default)]
    pub release_api: Option<String>,
    /// File name of the author's logo in `assets/community/`, optional.
    #[serde(default)]
    pub logo: Option<String>,
    /// Keyed by `HostOs::key()`, for example `windows` and `linux`.
    #[serde(default)]
    pub install: HashMap<String, PlatformTarget>,
}

impl PartnerProject {
    /// One-line description in the active language.
    pub fn summary_text(&self) -> String {
        match self.summary_key.as_deref().map(str::trim) {
            Some(key) if !key.is_empty() => crate::i18n::t(key).to_string(),
            _ => self.summary.clone(),
        }
    }

    pub fn target(&self, os: HostOs) -> Option<&PlatformTarget> {
        self.install.get(os.key())
    }

    /// Shown under the card title, for example "github.com/Dolfijn004/Sidetone".
    pub fn repo_slug(&self) -> String {
        self.repo_url
            .trim()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_start_matches("www.")
            .trim_end_matches('/')
            .to_string()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommunityContent {
    #[serde(default)]
    pub links: CommunityLinks,
    #[serde(default)]
    pub projects: Vec<PartnerProject>,
}

impl Default for CommunityContent {
    fn default() -> Self {
        Self {
            links: CommunityLinks::default(),
            projects: Vec::new(),
        }
    }
}

pub fn load() -> CommunityContent {
    serde_json::from_str(COMMUNITY_DATA).unwrap_or_default()
}

/// A download link on the author's own GitHub release.
#[derive(Debug, Clone)]
pub struct CommunityDownload {
    /// Translation key for the button text; empty means "use the plain text or the OS name".
    pub label_key: String,
    /// Untranslated text from the data file, used when there is no key.
    pub plain_label: String,
    pub url: String,
}

impl CommunityDownload {
    /// Button text in the active language; falls back to "<OS> build".
    pub fn label(&self, os: HostOs) -> String {
        let key = self.label_key.trim();
        if !key.is_empty() {
            return crate::i18n::t(key).to_string();
        }
        let plain = self.plain_label.trim();
        if !plain.is_empty() {
            return plain.to_string();
        }
        crate::i18n::tf("community_target_other", &[&(os.label())])
    }
}

/// Result of one GitHub release lookup.
#[derive(Debug, Clone)]
pub struct CommunityRelease {
    pub version: Option<String>,
    pub download: Option<CommunityDownload>,
    pub error: Option<String>,
}

/// Picks the best asset for one platform from a GitHub release `assets` array.
///
/// Returns `(file name, download url)`. Any file with an accepted extension
/// beats nothing, so a slightly different file name still gives a working button.
pub fn pick_asset(target: &PlatformTarget, assets: &[Value]) -> Option<(String, String)> {
    let mut best: Option<(i32, String, String)> = None;

    for item in assets {
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let url = item
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if name.is_empty() || url.is_empty() {
            continue;
        }
        let lower = name.to_lowercase();

        let ext_ok = target
            .extensions
            .iter()
            .any(|e| lower.ends_with(&e.to_lowercase()));
        if !ext_ok {
            continue;
        }
        if target
            .avoid
            .iter()
            .any(|a| lower.contains(&a.to_lowercase()))
        {
            continue;
        }

        let mut score = 40;
        if !target.must_contain.is_empty() {
            if target
                .must_contain
                .iter()
                .any(|m| lower.contains(&m.to_lowercase()))
            {
                score += 60;
            } else {
                score -= 30;
            }
        }
        if lower.contains("x64") || lower.contains("x86_64") || lower.contains("amd64") {
            score += 5;
        }

        if best.as_ref().map(|(s, _, _)| score > *s).unwrap_or(true) {
            best = Some((score, name.to_string(), url.to_string()));
        }
    }

    best.map(|(_, name, url)| (name, url))
}

/// Asks the GitHub API for the latest release and resolves the install file for `os`.
pub fn fetch_latest_release(project: &PartnerProject, os: HostOs) -> CommunityRelease {
    let mut result = CommunityRelease {
        version: None,
        download: None,
        error: None,
    };

    let api = match project.release_api.as_deref().map(str::trim) {
        Some(url) if !url.is_empty() => url.to_string(),
        _ => {
            result.error = Some("No release API configured.".to_string());
            return result;
        }
    };

    // Public GitHub pages first, so the Community tab costs no API requests.
    // The JSON API stays as a fallback for any other release host.
    let json: Value = match github_repo_from_api_url(&api)
        .and_then(|repo| crate::release_source::release_json(&repo))
    {
        Some(v) => v,
        None => {
            let body = match http_get_json(&api) {
                Ok(body) => body,
                Err(err) => {
                    result.error = Some(err);
                    return result;
                }
            };
            match serde_json::from_str(&body) {
                Ok(v) => v,
                Err(_) => {
                    result.error = Some("GitHub sent an unexpected answer.".to_string());
                    return result;
                }
            }
        }
    };

    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if !tag.is_empty() {
        result.version = Some(tag.trim_start_matches(['v', 'V']).to_string());
    }

    let assets: Vec<Value> = json
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    if let Some(target) = project.target(os) {
        if let Some((_file, url)) = pick_asset(target, &assets) {
            result.download = Some(CommunityDownload {
                label_key: target
                    .label_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|k| !k.is_empty())
                    .unwrap_or_default()
                    .to_string(),
                plain_label: target.label.trim().to_string(),
                url,
            });
        }
    }

    result
}

/// Turns `https://api.github.com/repos/<owner>/<repo>/releases/latest` into
/// `owner/repo`, so the public pages can be used instead.
pub fn github_repo_from_api_url(url: &str) -> Option<String> {
    let rest = url.split("api.github.com/repos/").nth(1)?;
    let mut parts = rest.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some(format!("{}/{}", owner, repo))
}

fn http_get_json(url: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        let (status, body) = crate::pack_updater::http_get_text(url, true)?;
        if !(200..300).contains(&status) {
            return Err(format!("GitHub API answered HTTP {}.", status));
        }
        Ok(body)
    }
    #[cfg(not(windows))]
    {
        // The launcher is built for Windows. Other builds try `curl`, so the
        // official release link can still be resolved when it is installed.
        let out = std::process::Command::new("curl")
            .args([
                "-sSfL",
                "-H",
                "Accept: application/vnd.github+json",
                "-H",
                "X-GitHub-Api-Version: 2022-11-28",
                url,
            ])
            .output()
            .map_err(|_| "Could not reach the GitHub API.".to_string())?;
        if !out.status.success() {
            return Err("Could not reach the GitHub API.".to_string());
        }
        String::from_utf8(out.stdout).map_err(|_| "GitHub sent unreadable text.".to_string())
    }
}

/// Looks up all projects in one background thread. `None` in the slot means "still running".
pub fn spawn_release_checks(
    projects: Vec<PartnerProject>,
) -> Arc<Mutex<Option<HashMap<String, CommunityRelease>>>> {
    let slot: Arc<Mutex<Option<HashMap<String, CommunityRelease>>>> = Arc::new(Mutex::new(None));
    let bg = Arc::clone(&slot);
    let os = host_os();
    std::thread::spawn(move || {
        let mut out = HashMap::new();
        for project in &projects {
            out.insert(project.id.clone(), fetch_latest_release(project, os));
        }
        if let Ok(mut guard) = bg.lock() {
            *guard = Some(out);
        }
    });
    slot
}

/// First existing logo file for a project, or `None` so the UI can draw its own mark.
///
/// The author keeps ownership of the logo: it is read from disk and never
/// copied into this repository.
pub fn logo_path(project: &PartnerProject) -> Option<std::path::PathBuf> {
    let file = project.logo.as_deref()?.trim();
    if file.is_empty() {
        return None;
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("community").join(file));
            candidates.push(dir.join("assets").join("community").join(file));
        }
    }
    candidates.push(std::path::PathBuf::from("assets").join("community").join(file));
    candidates.push(
        crate::mc_engine::standalone_root_dir()
            .join("community")
            .join(file),
    );
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_assets() -> Vec<Value> {
        serde_json::json!([
            { "name": "latest.yml", "browser_download_url": "https://example.invalid/latest.yml" },
            { "name": "Sidetone-1.0.8.AppImage", "browser_download_url": "https://example.invalid/Sidetone-1.0.8.AppImage" },
            { "name": "Sidetone-Setup-1.0.8.exe.blockmap", "browser_download_url": "https://example.invalid/Sidetone-Setup-1.0.8.exe.blockmap" },
            { "name": "Sidetone-1.0.8.exe", "browser_download_url": "https://example.invalid/Sidetone-1.0.8.exe" },
            { "name": "Sidetone-Setup-1.0.8.exe", "browser_download_url": "https://example.invalid/Sidetone-Setup-1.0.8.exe" }
        ])
        .as_array()
        .cloned()
        .unwrap_or_default()
    }

    #[test]
    fn community_data_lists_sidetone_from_its_author() {
        let content = load();
        let project = content
            .projects
            .iter()
            .find(|p| p.id == "sidetone")
            .expect("Sidetone must be in assets/community.json");
        assert_eq!(project.author, "Dolfijn004");
        assert!(project.summary_key.is_some());
        assert_eq!(
            project.releases_url,
            "https://github.com/Dolfijn004/Sidetone/releases"
        );
        assert_eq!(project.repo_slug(), "github.com/Dolfijn004/Sidetone");
        assert!(project.target(HostOs::Windows).is_some());
        assert!(project.target(HostOs::Linux).is_some());
    }

    #[test]
    fn windows_picks_the_installer_not_the_portable_exe() {
        let content = load();
        let project = content.projects.iter().find(|p| p.id == "sidetone").unwrap();
        let (name, url) = pick_asset(project.target(HostOs::Windows).unwrap(), &sample_assets()).unwrap();
        assert_eq!(name, "Sidetone-Setup-1.0.8.exe");
        assert_eq!(url, "https://example.invalid/Sidetone-Setup-1.0.8.exe");
    }

    #[test]
    fn linux_picks_the_appimage() {
        let content = load();
        let project = content.projects.iter().find(|p| p.id == "sidetone").unwrap();
        let (name, _url) =
            pick_asset(project.target(HostOs::Linux).unwrap(), &sample_assets()).unwrap();
        assert_eq!(name, "Sidetone-1.0.8.AppImage");
    }

    #[test]
    fn platform_label_comes_from_a_translation_key() {
        let content = load();
        let project = content.projects.iter().find(|p| p.id == "sidetone").unwrap();
        let target = project.target(HostOs::Windows).unwrap();
        assert_eq!(
            target.label_key.as_deref(),
            Some("community_target_windows")
        );
    }

    #[test]
    fn no_matching_file_gives_no_download() {
        let target = PlatformTarget {
            label_key: None,
            label: "macOS build".to_string(),
            extensions: vec![".dmg".to_string()],
            must_contain: vec![],
            avoid: vec![],
        };
        assert!(pick_asset(&target, &sample_assets()).is_none());
    }

    #[test]
    fn api_url_gives_the_repo_for_the_public_pages() {
        assert_eq!(
            github_repo_from_api_url(
                "https://api.github.com/repos/Dolfijn004/Sidetone/releases/latest"
            ),
            Some("Dolfijn004/Sidetone".to_string())
        );
        assert_eq!(github_repo_from_api_url("https://example.invalid/x"), None);
    }

    #[test]
    fn os_keys_match_data_file() {
        assert_eq!(host_os().key(), std::env::consts::OS);
        assert_eq!(HostOs::from_key("windows"), HostOs::Windows);
        assert_eq!(HostOs::from_key("linux"), HostOs::Linux);
        assert_eq!(HostOs::from_key("macos"), HostOs::MacOs);
    }
}
