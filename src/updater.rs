use crate::mc_engine::standalone_root_dir;
use serde_json::Value;
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

/// Version the launcher shows and compares, taken from `VERSION` by `build.rs`.
///
/// `VERSION` holds the full release number and may have any count of numbers:
/// `0.6.2`, `0.6.1.2` or `0.6.1.2.3`, with or without a suffix (`0.6.2-beta`).
/// Cargo stops at three, so `Cargo.toml` keeps the first three numbers.
pub const CURRENT_VERSION: &str = include!(concat!(env!("OUT_DIR"), "/release_version.rs"));
pub const DEFAULT_GITHUB_REPO: &str = "GekkeTovie/tovieit-social-rejects-launcher";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    PortableExe,
    InstallerExe,
    ZipArchive,
    MsiInstaller,
}

impl AssetKind {
    /// i18n key for the primary button text.
    pub fn action_key(self) -> &'static str {
        match self {
            AssetKind::PortableExe | AssetKind::ZipArchive => "update_action_install",
            AssetKind::InstallerExe | AssetKind::MsiInstaller => "update_action_setup",
        }
    }

    /// i18n key for the one-line hint under the package name.
    pub fn hint_key(self) -> &'static str {
        match self {
            AssetKind::PortableExe => "update_hint_portable",
            AssetKind::ZipArchive => "update_hint_zip",
            AssetKind::InstallerExe => "update_hint_installer",
            AssetKind::MsiInstaller => "update_hint_msi",
        }
    }
}

use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

static RESTART_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Asks the main loop to stop so the update helper can replace the launcher.
pub fn request_restart() {
    RESTART_REQUESTED.store(true, AtomicOrdering::SeqCst);
}

/// True once an update asked for a restart. Clears the flag.
pub fn take_restart_request() -> bool {
    RESTART_REQUESTED.swap(false, AtomicOrdering::SeqCst)
}

#[derive(Debug, Clone)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size_bytes: u64,
    pub kind: AssetKind,
}

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub repo: String,
    pub tag_name: String,
    pub version: String,
    pub title: String,
    pub changelog: String,
    pub published_at: String,
    pub html_url: String,
    pub prerelease: bool,
    pub asset: Option<ReleaseAsset>,
    pub sha256_url: Option<String>,
    pub is_preview: bool,
}

#[derive(Debug, Clone)]
pub struct ChangelogLine {
    pub is_heading: bool,
    pub is_bullet: bool,
    pub text: String,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckStatus {
    UpdateAvailable(ReleaseInfo),
    UpToDate { latest_version: Option<String> },
    NotPublishedYet(String),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct UpdateCheckResult {
    pub repo: String,
    pub manual: bool,
    pub status: UpdateCheckStatus,
}

#[derive(Debug, Clone)]
pub struct UpdateDownloadState {
    pub running: bool,
    pub finished: bool,
    pub succeeded: bool,
    pub installing: bool,
    pub phase: String,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub downloaded_path: Option<PathBuf>,
    pub asset_kind: Option<AssetKind>,
    pub error: Option<String>,
    pub cancelled: bool,
}

impl UpdateDownloadState {
    pub fn ratio(&self) -> f32 {
        if self.total_bytes == 0 {
            if self.succeeded {
                1.0
            } else {
                0.0
            }
        } else {
            (self.bytes_downloaded as f32 / self.total_bytes as f32).clamp(0.0, 1.0)
        }
    }

    pub fn progress_label(&self) -> String {
        let dl_mb = self.bytes_downloaded as f64 / (1024.0 * 1024.0);
        if self.total_bytes > 0 {
            let tot_mb = self.total_bytes as f64 / (1024.0 * 1024.0);
            format!(
                "{} — {:.1} / {:.1} MB ({}%)",
                self.phase,
                dl_mb,
                tot_mb,
                (self.ratio() * 100.0) as u32
            )
        } else if self.bytes_downloaded > 0 {
            format!("{} — {:.1} MB", self.phase, dl_mb)
        } else {
            self.phase.clone()
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

/// Normalizes either `owner/repo` or a full `https://github.com/owner/repo(.git)` URL to `owner/repo`.
pub fn normalize_github_repo(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    for prefix in [
        "https://github.com/",
        "http://github.com/",
        "https://www.github.com/",
        "http://www.github.com/",
        "github.com/",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    let s = s.trim_matches('/').trim_end_matches(".git");
    let mut parts = s.split('/').filter(|p| !p.is_empty());
    let owner = parts.next()?;
    let repo = parts.next()?;
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    let valid_seg = |seg: &str| {
        seg.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !valid_seg(owner) || !valid_seg(repo) {
        return None;
    }
    Some(format!("{}/{}", owner, repo))
}

/// Parses `v1.2.3`, `1.2`, `0.6.1.2` or `v1.2.3-beta.1` into its number parts
/// and prerelease.
///
/// Every number counts. Releases carry a fourth number (`0.6.1.2`), and
/// dropping it made `0.6.1` compare equal to `0.6.1.2`.
pub fn parse_semver(raw: &str) -> Option<(Vec<u64>, String)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        return None;
    }
    let no_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, pre) = match no_build.split_once('-') {
        Some((c, p)) => (c, p.to_lowercase()),
        None => (no_build, String::new()),
    };
    let mut nums: Vec<u64> = Vec::new();
    for part in core.split('.') {
        nums.push(part.parse::<u64>().ok()?);
    }
    if nums.is_empty() {
        return None;
    }
    Some((nums, pre))
}

/// Compares two version strings (`remote` vs `current`), following SemVer
/// prerelease precedence. Missing numbers count as `0`, so `0.6.1` and
/// `0.6.1.0` are the same release.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (Some((a_nums, a_pre)), Some((b_nums, b_pre))) = (parse_semver(a), parse_semver(b)) else {
        return a.trim().cmp(b.trim());
    };
    let len = a_nums.len().max(b_nums.len());
    for i in 0..len {
        let left = a_nums.get(i).copied().unwrap_or(0);
        let right = b_nums.get(i).copied().unwrap_or(0);
        match left.cmp(&right) {
            Ordering::Equal => {}
            ord => return ord,
        }
    }
    match (a_pre.is_empty(), b_pre.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater, // 1.0.0 > 1.0.0-beta.1
        (false, true) => Ordering::Less,    // 1.0.0-beta.1 < 1.0.0
        (false, false) => compare_prerelease(&a_pre, &b_pre),
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let a_parts: Vec<&str> = a.split('.').collect();
    let b_parts: Vec<&str> = b.split('.').collect();
    let len = a_parts.len().max(b_parts.len());
    for i in 0..len {
        match (a_parts.get(i), b_parts.get(i)) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(sa), Some(sb)) => {
                let ord = match (sa.parse::<u64>(), sb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    _ => sa.cmp(sb),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
    Ordering::Equal
}

pub fn is_newer_version(current: &str, remote: &str) -> bool {
    compare_versions(remote, current) == Ordering::Greater
}

/// Picks the best Windows binary/archive asset attached to a GitHub Release.
pub fn select_best_windows_asset(assets: &[Value]) -> Option<ReleaseAsset> {
    let mut best: Option<(i32, ReleaseAsset)> = None;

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

        // Explicitly skip non-Windows targets, checksums, and signatures
        if lower.ends_with(".sha256")
            || lower.ends_with(".sig")
            || lower.ends_with(".asc")
            || lower.ends_with(".dmg")
            || lower.ends_with(".pkg")
            || lower.ends_with(".appimage")
            || lower.ends_with(".deb")
            || lower.ends_with(".rpm")
            || lower.ends_with(".tar.gz")
            || lower.contains("linux")
            || lower.contains("macos")
            || lower.contains("darwin")
            || lower.contains("arm64")
            || lower.contains("aarch64")
        {
            continue;
        }

        let (kind, mut score) = if lower.ends_with(".exe") {
            if lower.contains("uninstall") {
                continue;
            } else if lower.contains("setup") || lower.contains("installer") {
                (AssetKind::InstallerExe, 80)
            } else {
                // Standalone portable exe supports silent atomic self-swap + instant relaunch!
                (AssetKind::PortableExe, 100)
            }
        } else if lower.ends_with(".zip") {
            (AssetKind::ZipArchive, 70)
        } else if lower.ends_with(".msi") {
            (AssetKind::MsiInstaller, 60)
        } else {
            continue;
        };

        if lower.contains("launcher") || lower.contains("tovie") || lower.contains("social") {
            score += 15;
        }
        if lower.contains("win") || lower.contains("x64") || lower.contains("x86_64") {
            score += 8;
        }

        let size_bytes = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let candidate = ReleaseAsset {
            name: name.to_string(),
            download_url: url.to_string(),
            size_bytes,
            kind,
        };
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, candidate));
        }
    }

    best.map(|(_, a)| a)
}

pub fn parse_release_json(repo: &str, v: &Value) -> Option<ReleaseInfo> {
    if v.get("draft").and_then(|b| b.as_bool()) == Some(true) {
        return None;
    }
    let tag_name = v.get("tag_name").and_then(|s| s.as_str())?.trim().to_string();
    if tag_name.is_empty() {
        return None;
    }
    let version = tag_name.trim_start_matches(['v', 'V']).to_string();
    let raw_name = v
        .get("name")
        .and_then(|s| s.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let title = raw_name
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("TovieIT | Social Rejects Launcher {}", tag_name));
    let changelog = v
        .get("body")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let published_at = v
        .get("published_at")
        .and_then(|s| s.as_str())
        .map(|s| s.split('T').next().unwrap_or(s).to_string())
        .unwrap_or_default();
    let html_url = v
        .get("html_url")
        .and_then(|s| s.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("https://github.com/{}/releases/tag/{}", repo, tag_name));
    let prerelease = v
        .get("prerelease")
        .and_then(|b| b.as_bool())
        .unwrap_or(false);
    let assets = v
        .get("assets")
        .and_then(|a| a.as_array())
        .map(|a| a.as_slice())
        .unwrap_or(&[]);
    let asset = select_best_windows_asset(assets);
    let sha256_url = asset.as_ref().and_then(|chosen| {
        let want = format!("{}.sha256", chosen.name.to_ascii_lowercase());
        assets.iter().find_map(|item| {
            let n = item.get("name")?.as_str()?.to_ascii_lowercase();
            if n == want {
                item.get("browser_download_url")?
                    .as_str()
                    .map(str::to_string)
            } else {
                None
            }
        })
    });

    Some(ReleaseInfo {
        repo: repo.to_string(),
        tag_name,
        version,
        title,
        changelog,
        published_at,
        html_url,
        prerelease,
        asset,
        sha256_url,
        is_preview: false,
    })
}

/// Converts GitHub release markdown notes into clean visual lines for the update prompt modal.
pub fn parse_changelog_lines(body: &str) -> Vec<ChangelogLine> {
    let mut lines = Vec::new();
    for raw in body.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with("---") || trimmed.starts_with("<!--") {
            continue;
        }
        if trimmed.starts_with('#') {
            let heading = clean_inline_markdown(trimmed.trim_start_matches('#').trim());
            if !heading.is_empty() {
                lines.push(ChangelogLine {
                    is_heading: true,
                    is_bullet: false,
                    text: heading,
                });
            }
        } else if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            let cleaned = clean_inline_markdown(rest.trim());
            if !cleaned.is_empty() {
                lines.push(ChangelogLine {
                    is_heading: false,
                    is_bullet: true,
                    text: cleaned,
                });
            }
        } else {
            let cleaned = clean_inline_markdown(trimmed);
            if !cleaned.is_empty() {
                lines.push(ChangelogLine {
                    is_heading: false,
                    is_bullet: false,
                    text: cleaned,
                });
            }
        }
    }
    if lines.is_empty() {
        lines.push(ChangelogLine {
            is_heading: false,
            is_bullet: false,
            text: "No release notes were provided for this version on GitHub.".to_string(),
        });
    }
    lines
}

fn clean_inline_markdown(s: &str) -> String {
    let mut out = s.replace("**", "").replace("__", "").replace('`', "");
    // Convert simple markdown links `[label](url)` into `label`
    while let Some(open_b) = out.find('[') {
        let Some(mid) = out[open_b..].find("](").map(|i| open_b + i) else {
            break;
        };
        let Some(close_p) = out[mid + 2..].find(')').map(|i| mid + 2 + i) else {
            break;
        };
        let label = out[open_b + 1..mid].to_string();
        out.replace_range(open_b..=close_p, &label);
    }
    out.trim().to_string()
}

/// Generates a realistic preview dialog payload so the user can test the changelog prompt
/// before publishing their first GitHub Release.
/// One number higher than the running version, so the preview never looks like a downgrade.
pub fn next_preview_version(current: &str) -> String {
    if let Some((mut nums, _pre)) = parse_semver(current) {
        if let Some(last) = nums.last_mut() {
            *last += 1;
        }
        return nums
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(".");
    }
    format!("{}.1", current)
}

pub fn sample_preview_release(repo: &str) -> ReleaseInfo {
    let clean_repo = normalize_github_repo(repo).unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_string());
    let version = next_preview_version(CURRENT_VERSION);
    ReleaseInfo {
        repo: clean_repo.clone(),
        tag_name: format!("v{}", version),
        version: version.clone(),
        title: format!("TovieIT | Social Rejects Launcher v{}", version),
        changelog: "## What's New\n- Direct GitHub self-updater checks releases on startup and asks before installing\n- Faster StillBell 26.3 NeoForge mod sync and cleaner shader profile switching\n- Improved SocialRejectsSMP live ping status and crash diagnostics\n\n## Bug Fixes\n- Fixed occasional Java 25 path detection when moving standalone folders".to_string(),
        published_at: String::new(),
        html_url: format!("https://github.com/{}/releases", clean_repo),
        prerelease: false,
        asset: Some(ReleaseAsset {
            name: "tovieit-social-rejects-launcher.exe".to_string(),
            download_url: String::new(),
            size_bytes: 4_722_176,
            kind: AssetKind::PortableExe,
        }),
        sha256_url: None,
        is_preview: true,
    }
}

/// Checks GitHub Releases asynchronously on a background thread without blocking frame rendering.
pub fn spawn_github_release_check(
    raw_repo: String,
    include_prereleases: bool,
    manual: bool,
) -> Arc<Mutex<Option<UpdateCheckResult>>> {
    let slot = Arc::new(Mutex::new(None));
    let bg = Arc::clone(&slot);
    std::thread::spawn(move || {
        let res = check_github_release_blocking(&raw_repo, include_prereleases, manual);
        if let Ok(mut g) = bg.lock() {
            *g = Some(res);
        }
    });
    slot
}

fn check_github_release_blocking(
    raw_repo: &str,
    include_prereleases: bool,
    manual: bool,
) -> UpdateCheckResult {
    let Some(repo) = normalize_github_repo(raw_repo) else {
        return UpdateCheckResult {
            repo: raw_repo.to_string(),
            manual,
            status: UpdateCheckStatus::Error(
                "Invalid GitHub repository format. Use owner/repo (e.g. GekkeTovie/tovieit-social-rejects-launcher)."
                    .to_string(),
            ),
        };
    };

    let release_res = if include_prereleases {
        // The beta channel still needs the API: it is the only place that marks
        // a release as a prerelease.
        fetch_first_release_from_list(&repo)
    } else {
        // Plain GitHub pages first, so a used-up API budget cannot hide a release.
        match crate::release_source::latest_release(&repo) {
            Ok(Some(info)) => Ok(Some(info)),
            Ok(None) => fetch_first_release_from_list(&repo),
            Err(_) => match fetch_latest_stable_release(&repo) {
                Ok(Some(info)) => Ok(Some(info)),
                Ok(None) => fetch_first_release_from_list(&repo),
                Err(api_err) => Err(api_err),
            },
        }
    };

    let status = match release_res {
        Ok(Some(info)) => {
            if is_newer_version(CURRENT_VERSION, &info.version) {
                UpdateCheckStatus::UpdateAvailable(info)
            } else {
                UpdateCheckStatus::UpToDate {
                    latest_version: Some(info.version),
                }
            }
        }
        Ok(None) => UpdateCheckStatus::NotPublishedYet(format!(
            "No published GitHub releases found yet for {}.",
            repo
        )),
        Err(err) => UpdateCheckStatus::Error(err),
    };

    UpdateCheckResult {
        repo,
        manual,
        status,
    }
}

fn fetch_latest_stable_release(repo: &str) -> Result<Option<ReleaseInfo>, String> {
    let path = format!("/repos/{}/releases/latest", repo);
    let (status, body) = github_api_get(&path)?;
    match status {
        200 => {
            let v: Value = serde_json::from_str(&body)
                .map_err(|e| format!("Invalid GitHub JSON response: {}", e))?;
            Ok(parse_release_json(repo, &v))
        }
        404 => Ok(None),
        403 => Err("GitHub API rate limit reached — try again in a few minutes.".to_string()),
        code => Err(format!("GitHub API returned HTTP {}.", code)),
    }
}

fn fetch_first_release_from_list(repo: &str) -> Result<Option<ReleaseInfo>, String> {
    let path = format!("/repos/{}/releases?per_page=10", repo);
    let (status, body) = github_api_get(&path)?;
    match status {
        200 => {
            let v: Value = serde_json::from_str(&body)
                .map_err(|e| format!("Invalid GitHub releases list JSON: {}", e))?;
            let Some(arr) = v.as_array() else {
                return Ok(None);
            };
            for item in arr {
                if let Some(info) = parse_release_json(repo, item) {
                    return Ok(Some(info));
                }
            }
            Ok(None)
        }
        404 => Ok(None),
        403 => Err("GitHub API rate limit reached — try again in a few minutes.".to_string()),
        code => Err(format!("GitHub API returned HTTP {}.", code)),
    }
}

fn require_sha256_url(sha_url: Option<&str>) -> Result<&str, String> {
    let Some(url) = sha_url else {
        return Err("This release has no SHA-256 checksum; update refused.".to_string());
    };
    if !url.starts_with("https://") {
        return Err("The update checksum URL must use https://.".to_string());
    }
    Ok(url)
}

/// Streams a GitHub Release asset to `%LOCALAPPDATA%\TovieITLauncher\updates\v<version>\` with live progress.
pub fn spawn_update_download(release: ReleaseInfo) -> Arc<Mutex<UpdateDownloadState>> {
    let total_hint = release.asset.as_ref().map(|a| a.size_bytes).unwrap_or(0);
    let asset_kind = release.asset.as_ref().map(|a| a.kind);
    let state = Arc::new(Mutex::new(UpdateDownloadState {
        running: true,
        finished: false,
        succeeded: false,
        installing: false,
        phase: "Connecting to GitHub...".to_string(),
        bytes_downloaded: 0,
        total_bytes: total_hint,
        downloaded_path: None,
        asset_kind,
        error: None,
        cancelled: false,
    }));

    let bg = Arc::clone(&state);
    std::thread::spawn(move || {
        let sha_url = match require_sha256_url(release.sha256_url.as_deref()) {
            Ok(url) => url.to_string(),
            Err(err) => {
                if let Ok(mut g) = bg.lock() {
                    g.running = false;
                    g.finished = true;
                    g.error = Some(err);
                }
                return;
            }
        };
        let Some(asset) = release.asset else {
            if let Ok(mut g) = bg.lock() {
                g.running = false;
                g.finished = true;
                g.error = Some("No Windows binary is attached to this GitHub Release.".to_string());
            }
            return;
        };

        let updates_dir = standalone_root_dir()
            .join("updates")
            .join(format!("v{}", release.version));
        if let Err(err) = fs::create_dir_all(&updates_dir) {
            if let Ok(mut g) = bg.lock() {
                g.running = false;
                g.finished = true;
                g.error = Some(format!("Could not create updates folder: {}", err));
            }
            return;
        }

        let safe_name: String = asset
            .name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let dest_path = updates_dir.join(safe_name);
        let part_path = updates_dir.join(format!("{}.part", asset.name));

        if let Ok(mut g) = bg.lock() {
            g.phase = "Fetching SHA-256 checksum...".to_string();
        }
        let expected = match crate::http::get(&sha_url, &[]) {
            Ok((200, txt)) => match crate::pack_updater::parse_sha256_text(&txt) {
                Some(value) => value,
                None => {
                    if let Ok(mut g) = bg.lock() {
                        g.running = false;
                        g.finished = true;
                        g.error = Some("The SHA-256 checksum file is empty or invalid.".to_string());
                    }
                    return;
                }
            },
            Ok((code, _)) => {
                if let Ok(mut g) = bg.lock() {
                    g.running = false;
                    g.finished = true;
                    g.error = Some(format!("SHA-256 checksum download returned HTTP {}.", code));
                }
                return;
            }
            Err(err) => {
                if let Ok(mut g) = bg.lock() {
                    g.running = false;
                    g.finished = true;
                    g.error = Some(format!("Could not fetch SHA-256 checksum: {}", err));
                }
                return;
            }
        };

        if let Ok(mut g) = bg.lock() {
            g.phase = "Downloading update from GitHub".to_string();
        }
        match download_https_to_file(&asset.download_url, &part_path, &bg) {
            Ok((written, actual_sha)) => {
                if written == 0 {
                    let _ = fs::remove_file(&part_path);
                    if let Ok(mut g) = bg.lock() {
                        g.running = false;
                        g.finished = true;
                        g.error = Some("Downloaded update file was empty.".to_string());
                    }
                    return;
                }
                if asset.size_bytes > 0 && written != asset.size_bytes {
                    let _ = fs::remove_file(&part_path);
                    if let Ok(mut g) = bg.lock() {
                        g.running = false;
                        g.finished = true;
                        g.error = Some(format!(
                            "Incomplete download ({} of {} bytes).",
                            written, asset.size_bytes
                        ));
                    }
                    return;
                }
                if let Ok(mut g) = bg.lock() {
                    g.phase = "Verifying SHA-256 checksum...".to_string();
                }
                if actual_sha != expected {
                    let _ = fs::remove_file(&part_path);
                    if let Ok(mut g) = bg.lock() {
                        g.running = false;
                        g.finished = true;
                        g.error = Some(format!(
                            "SHA-256 mismatch (expected {}, got {}).",
                            &expected[..12],
                            &actual_sha[..12]
                        ));
                    }
                    return;
                }
                let _ = fs::remove_file(&dest_path);
                if let Err(err) = fs::rename(&part_path, &dest_path) {
                    if let Ok(mut g) = bg.lock() {
                        g.running = false;
                        g.finished = true;
                        g.error = Some(format!("Could not finalize downloaded file: {}", err));
                    }
                    return;
                }
                if let Ok(mut g) = bg.lock() {
                    g.running = false;
                    g.finished = true;
                    g.succeeded = true;
                    g.phase = "Download verified — preparing install...".to_string();
                    g.downloaded_path = Some(dest_path);
                }
            }
            Err(err) => {
                let _ = fs::remove_file(&part_path);
                if let Ok(mut g) = bg.lock() {
                    g.running = false;
                    g.finished = true;
                    g.succeeded = false;
                    if !g.cancelled {
                        g.error = Some(err);
                    }
                }
            }
        }
    });

    state
}

/// Builds a hidden PowerShell updater script that waits for the running launcher PID to exit,
/// safely backs up and swaps the executable (or extracts a ZIP release), and relaunches the app.
pub fn build_windows_update_script(
    pid: u32,
    current_exe: &Path,
    downloaded_path: &Path,
    asset_kind: AssetKind,
) -> String {
    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let cur_str = esc(current_exe);
    let dl_str = esc(downloaded_path);
    let work_dir = current_exe
        .parent()
        .map(esc)
        .unwrap_or_else(|| esc(Path::new(".")));
    let is_zip = asset_kind == AssetKind::ZipArchive;

    format!(
        r#"$ErrorActionPreference = 'Stop'
$launcherPid = {pid}
$currentExe = '{cur_str}'
$downloadFile = '{dl_str}'
$workDir = '{work_dir}'
$backupExe = "$currentExe.bak"

for ($i = 0; $i -lt 40; $i++) {{
    if (-not (Get-Process -Id $launcherPid -ErrorAction SilentlyContinue)) {{ break }}
    Start-Sleep -Milliseconds 300
}}
Start-Sleep -Milliseconds 350

$sourceExe = $downloadFile
if (${is_zip_ps}) {{
    $extractDir = Join-Path (Split-Path -Parent $downloadFile) 'extracted'
    if (Test-Path $extractDir) {{ Remove-Item -LiteralPath $extractDir -Recurse -Force -ErrorAction SilentlyContinue }}
    Expand-Archive -LiteralPath $downloadFile -DestinationPath $extractDir -Force
    $found = Get-ChildItem -Path $extractDir -Filter '*.exe' -Recurse | Where-Object {{ $_.Name -notmatch 'uninstall' }} | Sort-Object Length -Descending | Select-Object -First 1
    if (-not $found) {{ throw 'No launcher executable found inside release archive.' }}
    $sourceExe = $found.FullName
}}

$swapped = $false
for ($attempt = 0; $attempt -lt 12; $attempt++) {{
    try {{
        if (Test-Path -LiteralPath $currentExe) {{
            Copy-Item -LiteralPath $currentExe -Destination $backupExe -Force
        }}
        Copy-Item -LiteralPath $sourceExe -Destination $currentExe -Force
        $swapped = $true
        break
    }} catch {{
        Start-Sleep -Milliseconds 400
    }}
}}

if (-not $swapped) {{
    if (Test-Path -LiteralPath $backupExe) {{
        Copy-Item -LiteralPath $backupExe -Destination $currentExe -Force -ErrorAction SilentlyContinue
    }}
    exit 1
}}

$started = $false
try {{
    $newProc = Start-Process -FilePath $currentExe -WorkingDirectory $workDir -PassThru -ErrorAction Stop
    if ($null -ne $newProc) {{
        Start-Sleep -Milliseconds 1500
        if (-not $newProc.HasExited) {{ $started = $true }}
    }}
}} catch {{
    $started = $false
}}

if ($started) {{
    Remove-Item -LiteralPath $backupExe -Force -ErrorAction SilentlyContinue
    exit 0
}}

if (Test-Path -LiteralPath $backupExe) {{
    Copy-Item -LiteralPath $backupExe -Destination $currentExe -Force -ErrorAction SilentlyContinue
}}
Start-Process -FilePath $currentExe -WorkingDirectory $workDir -ErrorAction SilentlyContinue | Out-Null
exit 1
"#,
        pid = pid,
        cur_str = cur_str,
        dl_str = dl_str,
        work_dir = work_dir,
        is_zip_ps = if is_zip { "true" } else { "false" }
    )
}

/// Builds a hidden PowerShell helper for an installer (.exe) or MSI update.
///
/// It waits for the running launcher to exit, keeps a `.bak` copy of the
/// installed launcher, runs the setup to completion, starts the new launcher
/// and keeps `.bak` only when the new one stays alive. On failure it puts
/// `.bak` back and starts the old launcher again.
pub fn build_windows_installer_update_script(
    pid: u32,
    current_exe: &Path,
    downloaded_path: &Path,
    asset_kind: AssetKind,
) -> String {
    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let cur_str = esc(current_exe);
    let dl_str = esc(downloaded_path);
    let work_dir = current_exe
        .parent()
        .map(esc)
        .unwrap_or_else(|| esc(Path::new(".")));
    let is_msi = asset_kind == AssetKind::MsiInstaller;

    format!(
        r#"$ErrorActionPreference = 'Stop'
$launcherPid = {pid}
$currentExe = '{cur_str}'
$downloadFile = '{dl_str}'
$workDir = '{work_dir}'
$backupExe = "$currentExe.bak"
$isMsi = {is_msi_ps}

for ($i = 0; $i -lt 40; $i++) {{
    if (-not (Get-Process -Id $launcherPid -ErrorAction SilentlyContinue)) {{ break }}
    Start-Sleep -Milliseconds 300
}}
Start-Sleep -Milliseconds 350

if (Test-Path -LiteralPath $currentExe) {{
    Copy-Item -LiteralPath $currentExe -Destination $backupExe -Force
}}

$setupOk = $false
try {{
    if ($isMsi) {{
        $setup = Start-Process -FilePath 'msiexec.exe' -ArgumentList @('/i', "`"$downloadFile`"", '/passive', '/norestart') -Wait -PassThru -ErrorAction Stop
    }} else {{
        $setup = Start-Process -FilePath $downloadFile -Wait -PassThru -ErrorAction Stop
    }}
    if ($null -ne $setup -and $setup.ExitCode -eq 0) {{ $setupOk = $true }}
}} catch {{
    $setupOk = $false
}}

$started = $false
if ($setupOk -and (Test-Path -LiteralPath $currentExe)) {{
    try {{
        $newProc = Start-Process -FilePath $currentExe -WorkingDirectory $workDir -PassThru -ErrorAction Stop
        if ($null -ne $newProc) {{
            Start-Sleep -Milliseconds 1500
            if (-not $newProc.HasExited) {{ $started = $true }}
        }}
    }} catch {{
        $started = $false
    }}
}}

if ($started) {{
    Remove-Item -LiteralPath $backupExe -Force -ErrorAction SilentlyContinue
    exit 0
}}

if (Test-Path -LiteralPath $backupExe) {{
    Copy-Item -LiteralPath $backupExe -Destination $currentExe -Force -ErrorAction SilentlyContinue
}}
Start-Process -FilePath $currentExe -WorkingDirectory $workDir -ErrorAction SilentlyContinue | Out-Null
exit 1
"#,
        pid = pid,
        cur_str = cur_str,
        dl_str = dl_str,
        work_dir = work_dir,
        is_msi_ps = if is_msi { "true" } else { "false" }
    )
}

#[cfg(windows)]
fn launch_update_helper(script: &str, pid: u32) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let script_path = standalone_root_dir()
        .join("updates")
        .join(format!("apply-update-{}.ps1", pid));
    if let Some(parent) = script_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut script_bytes = vec![0xEF, 0xBB, 0xBF];
    script_bytes.extend_from_slice(script.as_bytes());
    fs::write(&script_path, script_bytes)
        .map_err(|e| format!("Could not write updater script: {}", e))?;

    Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            &script_path.to_string_lossy(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Could not launch updater helper: {}", e))?;
    Ok(())
}

/// Launches the external installer or self-swap helper so the launcher can exit cleanly and update itself.
#[cfg(windows)]
pub fn apply_downloaded_update_and_relaunch(
    asset_kind: AssetKind,
    downloaded_path: &Path,
) -> Result<String, String> {
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Could not resolve current launcher executable: {}", e))?;
    let pid = std::process::id();
    match asset_kind {
        AssetKind::InstallerExe | AssetKind::MsiInstaller => {
            let script = build_windows_installer_update_script(
                pid,
                &current_exe,
                downloaded_path,
                asset_kind,
            );
            launch_update_helper(&script, pid)?;
            Ok("Installer starts when the launcher closes, then restarts the launcher...".to_string())
        }
        AssetKind::PortableExe | AssetKind::ZipArchive => {
            let script = build_windows_update_script(pid, &current_exe, downloaded_path, asset_kind);
            launch_update_helper(&script, pid)?;
            Ok("Installing update & restarting launcher...".to_string())
        }
    }
}

#[cfg(not(windows))]
pub fn apply_downloaded_update_and_relaunch(
    _asset_kind: AssetKind,
    _downloaded_path: &Path,
) -> Result<String, String> {
    Err("Self-install is implemented for Windows builds.".to_string())
}

// ============================================================================
// GitHub API and asset download (shared client in src/http.rs)
// ============================================================================

fn github_api_get(path: &str) -> Result<(u16, String), String> {
    let url = format!("https://api.github.com{}", path);
    crate::http::get(
        &url,
        &[
            ("Accept", "application/vnd.github+json"),
            ("X-GitHub-Api-Version", "2022-11-28"),
        ],
    )
}

fn download_https_to_file(
    url: &str,
    dest_path: &Path,
    state: &Arc<Mutex<UpdateDownloadState>>,
) -> Result<(u64, String), String> {
    crate::http::download(
        url,
        dest_path,
        &[("Accept", "application/octet-stream")],
        |dl, total| {
            let mut g = state
                .lock()
                .map_err(|_| "Update state is unavailable.".to_string())?;
            if total > 0 {
                g.total_bytes = total;
            }
            if g.cancelled {
                return Err("Update download cancelled.".to_string());
            }
            g.bytes_downloaded = dl;
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_repo_handles_shorthand_and_urls() {
        assert_eq!(
            normalize_github_repo("GekkeTovie/tovieit-social-rejects-launcher"),
            Some("GekkeTovie/tovieit-social-rejects-launcher".to_string())
        );
        assert_eq!(
            normalize_github_repo("https://github.com/GekkeTovie/tovieit-social-rejects-launcher.git/"),
            Some("GekkeTovie/tovieit-social-rejects-launcher".to_string())
        );
        assert_eq!(normalize_github_repo("not-a-repo"), None);
        assert_eq!(normalize_github_repo("  "), None);
    }

    #[test]
    fn a_fourth_number_counts_in_the_comparison() {
        // (installed, newest on GitHub, must the launcher offer the update?)
        let cases = [
            ("0.6.1", "0.6.1.2", true),
            ("0.6.1.1", "0.6.1.2", true),
            ("0.6.1.2", "0.6.1.2", false),
            ("0.6.2", "0.6.1.2", false),
            ("0.6.1.9", "0.6.1.10", true),
            ("0.6.1.10", "0.6.1.9", false),
        ];
        for (installed, latest, must_update) in cases {
            assert_eq!(
                is_newer_version(installed, latest),
                must_update,
                "installed {} vs GitHub {}",
                installed,
                latest
            );
        }
        // A missing number is the same as a zero.
        assert_eq!(compare_versions("0.6.1", "0.6.1.0"), Ordering::Equal);
    }

    #[test]
    fn semver_comparison_handles_v_prefix_and_prereleases() {
        assert!(is_newer_version("0.3.0", "v0.3.1"));
        assert!(is_newer_version("0.3.0", "0.10.0"));
        assert!(is_newer_version("0.3.0-beta.1", "0.3.0"));
        assert!(is_newer_version("0.3.0-beta.1", "0.3.0-beta.2"));
        assert!(!is_newer_version("0.3.0", "v0.3.0"));
        assert!(!is_newer_version("0.4.0", "v0.3.9"));
        assert!(!is_newer_version("0.4.0", "0.4.0-rc.1"));
    }

    #[test]
    fn cargo_and_the_version_file_agree_on_the_first_three_numbers() {
        let cargo: Vec<&str> = env!("CARGO_PKG_VERSION").split('.').collect();
        let release: Vec<&str> = CURRENT_VERSION.split('.').collect();
        assert!(
            release.len() >= 3,
            "{CURRENT_VERSION} needs at least three numbers"
        );
        assert_eq!(
            release[..3],
            cargo[..],
            "Cargo.toml and VERSION disagree on major.minor.patch"
        );
        assert!(
            parse_semver(CURRENT_VERSION).is_some(),
            "{CURRENT_VERSION} must parse as a version"
        );
    }

    #[test]
    fn the_version_file_matches_the_reported_version() {
        let file = include_str!("../VERSION").trim();
        assert_eq!(file, CURRENT_VERSION, "VERSION and CURRENT_VERSION differ");
    }

    #[test]
    fn a_fourth_number_counts_as_newer() {
        assert!(is_newer_version("0.6.1", "v0.6.1.1"));
        assert!(is_newer_version("0.6.1.1", "0.6.1.2"));
        assert!(is_newer_version("0.6.1", "0.6.1.0.1"));
        assert!(!is_newer_version("0.6.1.1", "v0.6.1"));
        assert!(!is_newer_version("0.6.1", "0.6.1.0"));
        assert!(!is_newer_version("0.6.1.1", "v0.6.1.1"));
    }

    #[test]
    fn every_count_of_numbers_compares_the_same_way() {
        // (left, right, order of left against right) - the table is the rule:
        // every number counts, a missing number is 0, a suffix is older.
        let cases = [
            ("0.6.1", "0.6.1.2", Ordering::Less),
            ("0.6.1.2", "0.6.1", Ordering::Greater),
            ("0.6.1", "0.6.1.0", Ordering::Equal),
            ("0.6.1.2", "0.6.1.2.0", Ordering::Equal),
            ("0.6.1.9", "0.6.1.10", Ordering::Less),
            ("0.6.1.10", "0.6.1.9", Ordering::Greater),
            ("0.6.2", "0.6.1.2", Ordering::Greater),
            ("0.6.2", "0.6.2", Ordering::Equal),
            ("0.6.1.2.3", "0.6.1.2", Ordering::Greater),
            ("0.6.1.2.3", "0.6.1.2.4", Ordering::Less),
            ("0.6.1.2.3", "0.6.1.2.3", Ordering::Equal),
            ("0.6.1.2.10", "0.6.1.2.9", Ordering::Greater),
            ("0.6.2-beta", "0.6.2", Ordering::Less),
            ("0.6.2", "0.6.2-beta", Ordering::Greater),
            ("0.6.2-beta", "0.6.1.2", Ordering::Greater),
            ("0.6.2.1-beta", "0.6.2.1", Ordering::Less),
            ("0.6.2-beta.2", "0.6.2-beta.10", Ordering::Less),
            ("0.6.2-rc.1", "0.6.2-beta.9", Ordering::Greater),
            ("v0.6.2", "0.6.2", Ordering::Equal),
            ("0.6.2+build.7", "0.6.2", Ordering::Equal),
        ];
        for (left, right, expected) in cases {
            assert_eq!(
                compare_versions(left, right),
                expected,
                "{left} against {right}"
            );
        }
    }

    #[test]
    fn the_update_check_offers_a_longer_number_to_an_older_one() {
        // (installed, newest on GitHub, must the launcher offer the update?)
        let cases = [
            ("0.6.1.2", "0.6.2", true),
            ("0.6.2", "0.6.2", false),
            ("0.6.2", "0.6.1.2", false),
            ("0.6.1.2", "0.6.2.0.1", true),
            ("0.6.1.2.5", "0.6.1.2.4", false),
            ("0.6.2", "0.6.2-beta", false),
            ("0.6.2-beta", "0.6.2", true),
        ];
        for (installed, latest, must_update) in cases {
            assert_eq!(
                is_newer_version(installed, latest),
                must_update,
                "installed {installed} vs GitHub {latest}"
            );
        }
    }

    #[test]
    fn asset_selection_prefers_portable_exe_and_ignores_non_windows() {
        let payload = serde_json::json!([
            {
                "name": "launcher-linux-x86_64.AppImage",
                "browser_download_url": "https://github.com/a/b/releases/download/v0.4.0/launcher.AppImage",
                "size": 5000000
            },
            {
                "name": "TovieIT-Launcher-Setup-0.4.0.exe",
                "browser_download_url": "https://github.com/a/b/releases/download/v0.4.0/TovieIT-Launcher-Setup-0.4.0.exe",
                "size": 6100000
            },
            {
                "name": "tovieit-social-rejects-launcher.exe",
                "browser_download_url": "https://github.com/a/b/releases/download/v0.4.0/tovieit-social-rejects-launcher.exe",
                "size": 4722176
            },
            {
                "name": "tovieit-social-rejects-launcher.exe.sha256",
                "browser_download_url": "https://github.com/a/b/releases/download/v0.4.0/launcher.sha256",
                "size": 90
            }
        ]);
        let best = select_best_windows_asset(payload.as_array().unwrap()).unwrap();
        assert_eq!(best.name, "tovieit-social-rejects-launcher.exe");
        assert_eq!(best.kind, AssetKind::PortableExe);
        assert_eq!(best.size_bytes, 4722176);
    }

    #[test]
    fn parse_github_release_payload_and_changelog_lines() {
        let json = serde_json::json!({
            "tag_name": "v0.4.0",
            "name": "Launcher v0.4.0 — StillBell Visuals",
            "body": "## Added\n- **GitHub Self-Updater** with changelog prompt\n- Added `StillBell` emblem & artwork\n\n## Fixed\n* Fixed [window activation](https://tovie.it.com)",
            "published_at": "2026-12-09T12:00:00Z",
            "html_url": "https://github.com/GekkeTovie/tovieit-social-rejects-launcher/releases/tag/v0.4.0",
            "prerelease": false,
            "draft": false,
            "assets": [
                {
                    "name": "tovieit-social-rejects-launcher-win64.zip",
                    "browser_download_url": "https://github.com/GekkeTovie/tovieit-social-rejects-launcher/releases/download/v0.4.0/tovieit-social-rejects-launcher-win64.zip",
                    "size": 5200000
                }
            ]
        });
        let info = parse_release_json(DEFAULT_GITHUB_REPO, &json).unwrap();
        assert_eq!(info.version, "0.4.0");
        assert_eq!(info.published_at, "2026-12-09");
        assert_eq!(info.asset.as_ref().unwrap().kind, AssetKind::ZipArchive);

        let lines = parse_changelog_lines(&info.changelog);
        assert!(lines[0].is_heading && lines[0].text == "Added");
        assert!(lines[1].is_bullet && lines[1].text.contains("GitHub Self-Updater"));
        assert!(lines[4].is_bullet && lines[4].text == "Fixed window activation");
    }

    #[test]
    fn windows_update_script_includes_pid_and_paths() {
        let script = build_windows_update_script(
            4242,
            Path::new(r"C:\Apps\tovieit-social-rejects-launcher.exe"),
            Path::new(r"C:\Temp\new.exe"),
            AssetKind::PortableExe,
        );
        assert!(script.contains("$launcherPid = 4242"));
        assert!(script.contains("tovieit-social-rejects-launcher.exe"));
        assert!(script.contains("Start-Process -FilePath $currentExe"));
    }

    #[test]
    fn windows_update_script_removes_backup_only_after_the_new_exe_started() {
        let script = build_windows_update_script(
            4242,
            Path::new(r"C:\Apps\tovieit-social-rejects-launcher.exe"),
            Path::new(r"C:\Temp\new.exe"),
            AssetKind::PortableExe,
        );
        let start = script
            .find("Start-Process -FilePath $currentExe")
            .expect("script starts the new exe");
        let remove = script
            .find("Remove-Item -LiteralPath $backupExe")
            .expect("script removes the backup");
        assert!(remove > start, "backup must stay until the new exe started");
        assert!(script.contains("$newProc.HasExited"), "script checks liveness");
        assert!(
            script.contains("Copy-Item -LiteralPath $backupExe -Destination $currentExe"),
            "script rolls back on a failed start"
        );
    }

    #[test]
    fn windows_installer_update_script_backs_up_and_rolls_back() {
        let script = build_windows_installer_update_script(
            4242,
            Path::new(r"C:\Apps\TovieIT-Social-Rejects-Launcher.exe"),
            Path::new(r"C:\Temp\setup.exe"),
            AssetKind::InstallerExe,
        );
        let backup = script.find("Copy-Item -LiteralPath $currentExe -Destination $backupExe").unwrap();
        let setup = script.find("Start-Process -FilePath $downloadFile -Wait -PassThru").unwrap();
        let start_new = script.find("Start-Process -FilePath $currentExe").unwrap();
        let remove = script.find("Remove-Item -LiteralPath $backupExe").unwrap();
        let restore = script
            .find("Copy-Item -LiteralPath $backupExe -Destination $currentExe")
            .unwrap();
        assert!(backup < setup, "backup is made before setup runs");
        assert!(setup < start_new, "the new launcher starts after setup");
        assert!(start_new < remove, "backup stays until the new launcher runs");
        assert!(remove < restore, "rollback branch comes after success path");
        assert!(script.contains("$setup.ExitCode -eq 0"));
        assert!(script.contains("$newProc.HasExited"));
        assert!(script.contains("$isMsi = false"));

        let msi = build_windows_installer_update_script(
            77,
            Path::new(r"C:\Apps\launcher.exe"),
            Path::new(r"C:\Temp\setup.msi"),
            AssetKind::MsiInstaller,
        );
        assert!(msi.contains("$isMsi = true"));
        assert!(msi.contains("msiexec.exe"));
        assert!(msi.contains("'/passive'"));
    }

    #[test]
    fn the_preview_update_is_newer_and_has_no_downgrade_label() {
        let preview = sample_preview_release(DEFAULT_GITHUB_REPO);
        assert!(
            is_newer_version(CURRENT_VERSION, &preview.version),
            "preview {} must be newer than {}",
            preview.version,
            CURRENT_VERSION
        );
        assert_eq!(preview.tag_name, format!("v{}", preview.version));
        assert!(preview.published_at.is_empty());
        assert!(preview.title.contains(&preview.version));
        assert!(preview.is_preview);
    }

    #[test]
    fn update_checksum_url_must_be_present_and_https() {
        assert!(require_sha256_url(None).is_err());
        assert!(require_sha256_url(Some("http://example.com/a.sha256")).is_err());
        assert_eq!(
            require_sha256_url(Some("https://example.com/a.sha256")),
            Ok("https://example.com/a.sha256")
        );
    }
}
