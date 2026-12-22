use crate::mc_engine::{
    default_socialrejects_profile, default_stillbell_profile, standalone_root_dir, MinecraftProfile,
};
use crate::pack_updater::{
    detect_tonebox_install, read_local_pack_state, SOCIALREJECTS_MANIFEST_URL,
    STILLBELL_MANIFEST_URL, STILLBELL_TEST_SERVER_ADDR, TONEBOX_GITHUB_REPO,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_true() -> bool {
    true
}

fn default_github_repo() -> String {
    crate::updater::DEFAULT_GITHUB_REPO.to_string()
}

/// Default language setting: follow the operating system.
fn default_language() -> String {
    crate::i18n::SYSTEM_LANGUAGE.to_string()
}

/// Default theme setting: dark, so existing users keep the original look.
fn default_theme() -> String {
    crate::theme::DEFAULT_THEME.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryKind {
    Game,
    App,
    Server,
}

impl EntryKind {
    pub fn label(self) -> &'static str {
        match self {
            EntryKind::Game => crate::i18n::t("kind_game"),
            EntryKind::App => crate::i18n::t("kind_app"),
            EntryKind::Server => crate::i18n::t("kind_server"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArtworkTheme {
    #[serde(alias = "AetherFall")]
    StillBell,
    SocialRejects,
    Tonebox,
    TovieToolbox,
    TovieSync,
    #[serde(alias = "TeamOffline")]
    SocialCompanion,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStatus {
    NotInstalled,
    Ready,
    UpdateAvailable,
    Updating,
    Launching,
    Running,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub description: String,
    pub kind: EntryKind,
    pub artwork: ArtworkTheme,
    pub version: String,
    pub latest_version: String,
    pub launch_target: String,
    pub server_address: Option<String>,
    pub players_online: Option<u32>,
    pub max_players: Option<u32>,
    pub changelog: String,
    pub last_played: String,
    pub pinned: bool,
    #[serde(default = "default_true")]
    pub installed: bool,
    #[serde(default)]
    pub pack_manifest_url: Option<String>,
    #[serde(default)]
    pub github_release_repo: Option<String>,
    #[serde(default)]
    pub minecraft: Option<MinecraftProfile>,
    #[serde(skip)]
    pub update_progress: f32,
    #[serde(skip)]
    pub update_phase: String,
    #[serde(skip)]
    pub updating: bool,
    #[serde(skip)]
    pub launch_timer: f32,
    #[serde(skip)]
    pub launches_count: u32,
    #[serde(skip)]
    pub latency_ms: Option<u32>,
    /// True when the last GitHub check failed, so the card shows "could not
    /// check" instead of a stale "up to date". Runtime only.
    #[serde(skip)]
    pub check_failed: bool,
    /// True when the installed files differ from the pack manifest although the
    /// installed version is current, so the pack has to be synced again. Runtime only.
    #[serde(skip)]
    pub needs_repair: bool,
}

impl LibraryEntry {
    pub fn has_update(&self) -> bool {
        if !self.installed {
            return false;
        }
        if self.is_stillbell()
            && self.pack_manifest_url.is_some()
            && !self.latest_version.is_empty()
        {
            return match crate::updater::compare_versions(&self.latest_version, &self.version) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Equal => self.needs_repair,
                std::cmp::Ordering::Less => false,
            };
        }
        self.needs_repair
            || (!self.latest_version.is_empty() && self.version != self.latest_version)
    }

    pub fn is_minecraft(&self) -> bool {
        self.minecraft.is_some()
    }

    pub fn is_tonebox(&self) -> bool {
        self.id == "tonebox"
    }

    pub fn is_stillbell(&self) -> bool {
        self.id == "stillbell"
    }

    pub fn status(&self, is_running: bool) -> InstallStatus {
        if is_running {
            InstallStatus::Running
        } else if self.updating {
            InstallStatus::Updating
        } else if self.launch_timer > 0.0 {
            InstallStatus::Launching
        } else if !self.installed {
            InstallStatus::NotInstalled
        } else if self.has_update() {
            InstallStatus::UpdateAvailable
        } else {
            InstallStatus::Ready
        }
    }

    pub fn primary_action_label(&self, is_running: bool) -> &'static str {
        match self.status(is_running) {
            InstallStatus::Running => crate::i18n::t("action_stop_game"),
            InstallStatus::Updating => {
                if !self.installed {
                    crate::i18n::t("action_installing")
                } else {
                    crate::i18n::t("action_updating_now")
                }
            }
            InstallStatus::Launching => crate::i18n::t("action_starting"),
            InstallStatus::NotInstalled => {
                if self.is_tonebox() {
                    crate::i18n::t("action_install_tonebox")
                } else if self.is_minecraft() {
                    crate::i18n::t("action_install_pack")
                } else {
                    crate::i18n::t("action_install")
                }
            }
            InstallStatus::UpdateAvailable => {
                if self.is_tonebox() {
                    crate::i18n::t("action_update_tonebox")
                } else {
                    crate::i18n::t("action_update_now")
                }
            }
            InstallStatus::Ready => match self.kind {
                EntryKind::Game => crate::i18n::t("action_play"),
                EntryKind::App => {
                    if self.is_tonebox() {
                        crate::i18n::t("action_launch_tonebox")
                    } else {
                        crate::i18n::t("action_launch_app")
                    }
                }
                EntryKind::Server => crate::i18n::t("action_join_server"),
            },
        }
    }
}

/// Saved launcher window placement.
///
/// `width` and `height` are the client area in logical pixels. `x` and `y` are
/// the outer top-left corner on the desktop; they are optional because a window
/// manager may not report a position (Wayland).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowGeometry {
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherConfig {
    pub auto_check_updates: bool,
    pub minimize_on_launch: bool,
    #[serde(default = "default_true")]
    pub auto_sync_prism: bool,
    pub default_install_dir: String,
    pub release_channel: String,
    #[serde(default = "default_github_repo")]
    pub github_repo: String,
    #[serde(default)]
    pub skipped_launcher_version: Option<String>,
    #[serde(default)]
    pub stillbell_dev_code: Option<String>,
    #[serde(default)]
    pub stillbell_tester_label: Option<String>,
    /// "system" to follow the operating system, otherwise a language code such as "en" or "nl".
    #[serde(default = "default_language")]
    pub language: String,
    /// "dark" (default), "light" or "system".
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Unix seconds of the last automatic GitHub release check.
    #[serde(default)]
    pub last_update_check_at: i64,
    /// Last window size, position and maximized state.
    #[serde(default)]
    pub window: Option<WindowGeometry>,
}

/// Seconds since 1 January 1970, used to space out the automatic checks.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            auto_check_updates: true,
            minimize_on_launch: false,
            auto_sync_prism: true,
            default_install_dir: standalone_root_dir().to_string_lossy().to_string(),
            release_channel: "Stable".to_string(),
            github_repo: default_github_repo(),
            skipped_launcher_version: None,
            stillbell_dev_code: None,
            stillbell_tester_label: None,
            language: default_language(),
            theme: default_theme(),
            last_update_check_at: 0,
            window: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedState {
    pub config: LauncherConfig,
    pub entries: Vec<LibraryEntry>,
}

pub fn default_tonebox_entry(discover_local: bool) -> LibraryEntry {
    let local = if discover_local {
        detect_tonebox_install()
    } else {
        // Automated preview / self-test shows a realistic Tonebox entry with update available
        crate::pack_updater::ToneboxInstallInfo {
            installed: true,
            version: Some("0.1.0".to_string()),
            exe_path: None,
        }
    };
    let installed = local.installed;
    let version = local
        .version
        .clone()
        .unwrap_or_else(|| if installed { "0.1.0".into() } else { "Not Installed".into() });
    let latest_version = if discover_local {
        version.clone()
    } else {
        "0.1.1".to_string()
    };
    let launch_target = local
        .exe_path
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    LibraryEntry {
        id: "tonebox".into(),
        name: "Tonebox".into(),
        subtitle: "Light Rust Music Player • Spotify + Spicetify".into(),
        description: "Fast, lightweight desktop music player written in Rust that runs your Spotify desktop app quietly in the background with full Spicetify themes, extensions, and custom CSS/JS. Installs & updates via official Tonebox Setup.".into(),
        kind: EntryKind::App,
        artwork: ArtworkTheme::Tonebox,
        version,
        latest_version,
        launch_target,
        server_address: None,
        players_online: None,
        max_players: None,
        changelog: "v0.1.1: Built-in GitHub Releases update checker with SHA-256 verification and official Tonebox Setup installer.".into(),
        last_played: if installed { "Installed".into() } else { "Not installed".into() },
        pinned: true,
        installed,
        pack_manifest_url: None,
        github_release_repo: Some(TONEBOX_GITHUB_REPO.into()),
        minecraft: None,
        update_progress: 0.0,
        update_phase: String::new(),
        updating: false,
        launch_timer: 0.0,
        launches_count: 0,
        latency_ms: None,
        check_failed: false,
        needs_repair: false,
    }
}

pub fn default_entries(discover_local: bool) -> Vec<LibraryEntry> {
    let sb_profile = default_stillbell_profile(discover_local);
    let sb_game_exists = if discover_local {
        PathBuf::from(&sb_profile.game_dir).is_dir()
    } else {
        true
    };
    let sb_local_ver = if discover_local {
        read_local_pack_state(&PathBuf::from(&sb_profile.game_dir)).map(|s| s.version)
    } else {
        Some("0.1.0".into())
    };
    let sb_ver = sb_local_ver.unwrap_or_else(|| {
        if sb_game_exists {
            "0.1.0".into()
        } else {
            "Not Installed".into()
        }
    });

    let smp_profile = default_socialrejects_profile(discover_local);
    let smp_game_exists = if discover_local {
        PathBuf::from(&smp_profile.game_dir).is_dir()
    } else {
        true
    };
    let smp_local_ver = if discover_local {
        read_local_pack_state(&PathBuf::from(&smp_profile.game_dir)).map(|s| s.version)
    } else {
        Some("0.1.0".into())
    };
    let smp_ver = smp_local_ver.unwrap_or_else(|| {
        if smp_game_exists {
            "0.1.0".into()
        } else {
            "Not Installed".into()
        }
    });

    vec![
        LibraryEntry {
            id: "stillbell".into(),
            name: "StillBell".into(),
            subtitle: "26.3 Dev Playtest • Combat & Professions • NeoForge".into(),
            description: "StillBell Dev Build on Minecraft 26.3 (NeoForge 26.3.0.115). Redeem your Discord Dev Code to unlock private dev builds, auto-whitelist on the Combat & Professions VPS test server, and submit Feedback straight to GitHub.".into(),
            kind: EntryKind::Game,
            artwork: ArtworkTheme::StillBell,
            version: sb_ver.clone(),
            latest_version: sb_ver,
            launch_target: String::new(),
            server_address: Some(STILLBELL_TEST_SERVER_ADDR.into()),
            players_online: if discover_local { None } else { Some(2) },
            max_players: if discover_local { None } else { Some(20) },
            changelog: "## StillBell Dev Playtest v0.1.0\n\n### Combat & Movesets\n- Bundle 1 Core + Epic Fight 26.3 & Weapons of Miracles paired shield movesets\n- OIT-safe weapon glow hotfix, E-key unbound for clean inventory controls\n- Combat Feel guard/parry timing & NPC Duelist arenas\n\n### Professions & Testhal\n- Professions crafting stations, Fisher slice 1, culinary meal buffs & `/aetherfall profession stage <1..10>`\n- Pre-loaded Combat & Ambachten world + `aetherfall_testhal` datapack (`/function th:start`)\n\n### Playtest Infrastructure\n- Dev Code gated delta updates via tovie.it.com (only changed mods are downloaded)\n- Auto-whitelisted VPS test server (`tovie.it.com:40025`) & built-in GitHub Feedback button".into(),
            last_played: if sb_game_exists { "Ready".into() } else { "Not installed".into() },
            pinned: true,
            installed: sb_game_exists,
            pack_manifest_url: Some(STILLBELL_MANIFEST_URL.into()),
            github_release_repo: None,
            minecraft: Some(sb_profile),
            update_progress: 0.0,
            update_phase: String::new(),
            updating: false,
            launch_timer: 0.0,
            launches_count: 0,
            latency_ms: None,
        check_failed: false,
        needs_repair: false,
        },
        LibraryEntry {
            id: "socialrejectssmp".into(),
            name: "SocialRejectsSMP".into(),
            subtitle: "Community Minecraft SMP • 26.3 Fabric".into(),
            description: "The official SocialRejects survival multiplayer realm. Clean Fabric 26.3 performance + Simple Voice Chat pack with direct quick-play join into smp.socialrejects.xyz and live server ping.".into(),
            kind: EntryKind::Server,
            artwork: ArtworkTheme::SocialRejects,
            version: smp_ver.clone(),
            latest_version: smp_ver,
            launch_target: String::new(),
            server_address: Some("smp.socialrejects.xyz".into()),
            players_online: if discover_local { None } else { Some(14) },
            max_players: if discover_local { None } else { Some(50) },
            changelog: "SocialRejectsSMP 0.1.0: Clean Fabric 0.19.5 performance + Simple Voice Chat + JourneyMap pack with direct quick-play join.".into(),
            last_played: if smp_game_exists { "Ready".into() } else { "Not installed".into() },
            pinned: true,
            installed: smp_game_exists,
            pack_manifest_url: Some(SOCIALREJECTS_MANIFEST_URL.into()),
            github_release_repo: None,
            minecraft: Some(smp_profile),
            update_progress: 0.0,
            update_phase: String::new(),
            updating: false,
            launch_timer: 0.0,
            launches_count: 0,
            latency_ms: None,
        check_failed: false,
        needs_repair: false,
        },
        default_tonebox_entry(discover_local),
    ]
}

/// `library.json`: next to the game files on Windows, in `~/.config` on Linux.
pub fn data_file_path() -> PathBuf {
    crate::paths::state_file()
}

/// Reads only the saved window placement, without loading or scanning entries.
/// Used before the window exists so it opens at the remembered size.
pub fn load_saved_window_geometry() -> Option<WindowGeometry> {
    let raw = std::fs::read_to_string(data_file_path()).ok()?;
    let state: SavedState = serde_json::from_str(&raw).ok()?;
    state.config.window
}

/// Older versions wrote the file next to the game folder; Windows only.
fn previous_data_file_path() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let parent = standalone_root_dir().parent()?.to_path_buf();
    Some(parent.join("TeamOfflineLauncher").join("library.json"))
}

pub fn load_saved_state() -> SavedState {
    let primary = data_file_path();
    let mut candidates = vec![primary.clone()];
    if let Some(prev) = previous_data_file_path() {
        candidates.push(prev);
    }
    for (idx, path) in candidates.into_iter().enumerate() {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(mut state) = serde_json::from_str::<SavedState>(&raw) {
                if !state.entries.is_empty() {
                    upgrade_legacy_entries(&mut state);
                    if idx > 0 {
                        save_state(&state);
                    }
                    return state;
                }
            }
        }
    }
    SavedState {
        config: LauncherConfig::default(),
        entries: default_entries(true),
    }
}

/// Automatically upgrades older saved entries to the 3 real flagship titles:
/// StillBell (VPS pack), SocialRejectsSMP (VPS pack), and Tonebox (GitHub Setup installer).
fn upgrade_legacy_entries(state: &mut SavedState) {
    let mut changed = false;

    // Remove legacy placeholder apps that have no real local launch target configured
    let before_len = state.entries.len();
    state.entries.retain(|e| {
        let is_legacy_placeholder = matches!(
            e.id.as_str(),
            "tovieit-toolbox" | "tovieit-sync" | "social-rejects-companion" | "team-offline-hub"
        );
        !(is_legacy_placeholder && e.launch_target.trim().is_empty())
    });
    if state.entries.len() != before_len {
        changed = true;
    }

    for entry in &mut state.entries {
        if entry.id == "aetherfall" || entry.id == "stillbell" {
            if entry.id == "aetherfall" || entry.minecraft.is_none() {
                entry.id = "stillbell".into();
                entry.name = "StillBell".into();
                entry.subtitle = "26.3 Combat Test • NeoForge 26.3.0.115".into();
                entry.artwork = ArtworkTheme::StillBell;
                entry.minecraft = Some(default_stillbell_profile(true));
                changed = true;
            }
            if entry.pack_manifest_url.is_none()
                || entry.pack_manifest_url.as_deref()
                    == Some("https://tovie.it.com/launcher/packs/stillbell/manifest.json")
            {
                entry.pack_manifest_url = Some(STILLBELL_MANIFEST_URL.into());
                changed = true;
            }
            if entry.server_address.is_none() {
                entry.server_address = Some(STILLBELL_TEST_SERVER_ADDR.into());
                changed = true;
            }
            if let Some(mc) = &entry.minecraft {
                let exists = PathBuf::from(&mc.game_dir).is_dir();
                entry.installed = exists;
                if let Some(st) = read_local_pack_state(&PathBuf::from(&mc.game_dir)) {
                    entry.version = st.version.clone();
                    if entry.latest_version == "26.3" || entry.latest_version.is_empty() {
                        entry.latest_version = st.version;
                    }
                } else if entry.version == "26.3" && exists {
                    entry.version = "0.1.0".into();
                    entry.latest_version = "0.1.0".into();
                }
            }
        }
        if entry.id == "socialrejectssmp" {
            if entry.minecraft.is_none() {
                entry.subtitle = "Community Minecraft SMP • 26.3 Fabric".into();
                entry.minecraft = Some(default_socialrejects_profile(true));
                changed = true;
            }
            if entry.server_address.as_deref() == Some("play.socialrejectssmp.net")
                || entry.server_address.is_none()
            {
                entry.server_address = Some("smp.socialrejects.xyz".into());
                changed = true;
            }
            if entry.pack_manifest_url.is_none() {
                entry.pack_manifest_url = Some(SOCIALREJECTS_MANIFEST_URL.into());
                changed = true;
            }
            if let Some(mc) = &entry.minecraft {
                let exists = PathBuf::from(&mc.game_dir).is_dir();
                entry.installed = exists;
                if let Some(st) = read_local_pack_state(&PathBuf::from(&mc.game_dir)) {
                    entry.version = st.version.clone();
                    if entry.latest_version == "26.3" || entry.latest_version.is_empty() {
                        entry.latest_version = st.version;
                    }
                } else if entry.version == "26.3" && exists {
                    entry.version = "0.1.0".into();
                    entry.latest_version = "0.1.0".into();
                }
            }
        }
        if entry.id == "tonebox" {
            let local = detect_tonebox_install();
            entry.installed = local.installed;
            if let Some(v) = local.version {
                entry.version = v;
            } else if !local.installed {
                entry.version = "Not Installed".into();
            }
            if let Some(exe) = local.exe_path {
                entry.launch_target = exe.to_string_lossy().to_string();
            }
            if entry.github_release_repo.is_none() {
                entry.github_release_repo = Some(TONEBOX_GITHUB_REPO.into());
                changed = true;
            }
        }
    }

    if !state.entries.iter().any(|e| e.id == "tonebox") {
        state.entries.push(default_tonebox_entry(true));
        changed = true;
    }

    if changed {
        save_state(state);
    }
}

pub fn save_state(state: &SavedState) {
    let path = data_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let _ = crate::paths::write_atomic(&path, json.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_setting_survives_a_save_and_load() {
        let mut config = LauncherConfig::default();
        assert_eq!(config.language, "system");

        config.language = "nl".to_string();
        let json = serde_json::to_string(&config).unwrap();
        let back: LauncherConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.language, "nl");

        // A config written before the language setting existed still loads.
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value.as_object_mut().unwrap().remove("language");
        let older: LauncherConfig =
            serde_json::from_str(&serde_json::to_string(&value).unwrap()).unwrap();
        assert_eq!(older.language, "system");
    }

    #[test]
    fn theme_setting_survives_a_save_and_load_and_defaults_dark() {
        let mut config = LauncherConfig::default();
        assert_eq!(config.theme, "dark");

        config.theme = "light".to_string();
        let json = serde_json::to_string(&config).unwrap();
        let back: LauncherConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.theme, "light");

        // A config written before the theme setting existed still opens dark.
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value.as_object_mut().unwrap().remove("theme");
        let older: LauncherConfig =
            serde_json::from_str(&serde_json::to_string(&value).unwrap()).unwrap();
        assert_eq!(older.theme, "dark");
    }

    #[test]
    fn window_placement_survives_a_save_and_load() {
        let mut config = LauncherConfig::default();
        assert!(config.window.is_none());
        config.window = Some(WindowGeometry {
            x: Some(-1920),
            y: Some(140),
            width: 1600,
            height: 900,
            maximized: true,
        });
        let json = serde_json::to_string(&config).unwrap();
        let back: LauncherConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.window, config.window);

        // A config written before the window placement existed still loads.
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value.as_object_mut().unwrap().remove("window");
        let older: LauncherConfig =
            serde_json::from_str(&serde_json::to_string(&value).unwrap()).unwrap();
        assert!(older.window.is_none());
    }

    #[test]
    fn old_window_placement_without_position_still_loads() {
        let json = r#"{"width":1280,"height":760}"#;
        let geometry: WindowGeometry = serde_json::from_str(json).unwrap();
        assert_eq!(geometry.x, None);
        assert_eq!(geometry.y, None);
        assert_eq!(geometry.width, 1280);
        assert!(!geometry.maximized);
    }
}
