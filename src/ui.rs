use crate::artwork::{
    draw_entry_artwork, draw_stillbell_emblem, draw_texture_cover, StillBellAssets,
};
use crate::community::{
    host_os, logo_path, CommunityContent, CommunityDownload, CommunityRelease,
};
use crate::i18n::{t, tf};

use crate::mc_auth::{
    create_offline_account, demo_placeholder_account, import_prism_account, load_or_import_account,
    refresh_microsoft_session, resolve_client_id, save_account, start_device_code_login, AuthMode,
    DeviceLoginState, StoredAccount,
};
use crate::mc_engine::{
    discover_prism_instances, inspect_profile_readiness, is_pack_managed,
    prism_profile_has_update, prism_root_dir, spawn_prism_sync_job, start_standalone_migration,
    DiscoveredPrismInstance, GameRunner, GcMode, MigrationProgress, MinecraftProfile,
    PrismSyncOutcome, ProfileReadiness,
};
use crate::mc_ping::{spawn_server_ping, ServerPingResult};
use crate::model::{
    default_entries, load_saved_state, save_state, ArtworkTheme, EntryKind, InstallStatus,
    LauncherConfig, LibraryEntry, SavedState,
};
use crate::pack_updater::{
    check_needs_pack_update, collect_sanitized_log_tail, detect_tonebox_install,
    ensure_minecraft_server_entry, new_feedback_request_id, spawn_pack_install_or_update,
    spawn_pack_manifest_check, spawn_submit_stillbell_feedback, spawn_tonebox_check,
    spawn_tonebox_installer_job,
    spawn_verify_stillbell_code, stillbell_pack_sync_pending, DevCodeVerifyResult, FeedbackRequest, FeedbackSubmitResult,
    PackCheckResult, PackManifest, PackSyncProgress, ToneboxCheckResult, ToneboxInstallJobState,
    STILLBELL_TEST_SERVER_ADDR, STILLBELL_TEST_SERVER_NAME, TONEBOX_GITHUB_REPO,
};
use crate::report;
use crate::theme::{
    draw_horizontal_gradient, draw_rounded_rect, draw_rounded_rect_gradient,
    draw_rounded_rect_lines, draw_tovie_background, draw_vertical_gradient, lerp_color,
    mask_rounded_corners, palette, point_in, truncate_text, with_alpha, Fonts,
};
use crate::updater::{
    apply_downloaded_update_and_relaunch, format_bytes, normalize_github_repo,
    parse_changelog_lines, sample_preview_release, spawn_github_release_check,
    spawn_update_download, ReleaseInfo, UpdateCheckResult, UpdateCheckStatus, UpdateDownloadState,
    CURRENT_VERSION,
};
use macroquad::prelude::*;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

/// Top of the navigation list in the sidebar. The launcher name and mark sit in
/// the title bar, so the list starts at the top of the sidebar.
pub const NAV_LIST_TOP: f32 = 40.0;

/// Height of the bottom status bar. The sidebar cards stop above it.
pub const STATUS_BAR_H: f32 = 30.0;

/// Inner margin of the status bar on both sides. It is the same 24 pixels the
/// top bar keeps, so the two bars line up on the right edge.
pub const BAR_INSET: f32 = 24.0;

/// Height of the scrollable "what is sent" panel in the report form.
const REPORT_VIEW_H: f32 = 296.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Library,
    Games,
    Apps,
    Servers,
    Community,
    Updates,
    Settings,
}

impl NavTab {
    pub const ALL: [NavTab; 7] = [
        NavTab::Library,
        NavTab::Games,
        NavTab::Apps,
        NavTab::Servers,
        NavTab::Community,
        NavTab::Updates,
        NavTab::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NavTab::Library => t("nav_library"),
            NavTab::Games => t("nav_games"),
            NavTab::Apps => t("nav_apps"),
            NavTab::Servers => t("nav_servers"),
            NavTab::Community => t("nav_community"),
            NavTab::Updates => t("nav_updates"),
            NavTab::Settings => t("nav_settings"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickFilter {
    All,
    Pinned,
    Updates,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct HudMetrics {
    pub sidebar_drawn: bool,
    pub topbar_drawn: bool,
    pub hero_drawn: bool,
    pub cards_drawn: usize,
    pub status_bar_drawn: bool,
    pub focus_rect: (f32, f32, f32, f32),
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub accent: Color,
    pub timer: f32,
    copy_address: Option<String>,
}

struct ManualConnectToastLayout {
    panel: Rect,
    copy: Rect,
    lines: Vec<String>,
}

impl Toast {
    fn manual_connect_layout(&self, fonts: &Fonts, sw: f32, bottom_y: f32) -> ManualConnectToastLayout {
        let copy_width = fonts.measure(t("action_copy_ip"), 12.0, true).width + 24.0;
        let text_width = fonts.measure(&self.message, 13.0, false).width;
        let width = (text_width + 40.0).max(copy_width + 36.0).min(sw - 260.0);
        let content_width = width - 30.0;
        let mut lines = Vec::new();
        for line in wrap_lines(fonts, &self.message, 13.0, content_width, usize::MAX) {
            if fonts.measure(&line, 13.0, false).width <= content_width {
                lines.push(line);
                continue;
            }
            // A long address can be wider than a line even after word wrapping.
            let mut part = String::new();
            for ch in line.chars() {
                part.push(ch);
                if part.len() > ch.len_utf8() && fonts.measure(&part, 13.0, false).width > content_width {
                    part.pop();
                    lines.push(std::mem::take(&mut part));
                    part.push(ch);
                }
            }
            lines.push(part);
        }
        let x = sw - width - 22.0;
        let bottom = bottom_y - 14.0;
        let height = 46.0 + 17.0 * lines.len() as f32;
        ManualConnectToastLayout {
            panel: Rect::new(x, bottom - height, width, height),
            copy: Rect::new(x + 18.0, bottom - 36.0, copy_width, 26.0),
            lines,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EntryModal {
    pub editing_index: Option<usize>,
    pub name: String,
    pub subtitle: String,
    pub kind: EntryKind,
    pub version: String,
    pub target: String,
    pub active_field: usize,
}

impl EntryModal {
    pub fn new_add() -> Self {
        Self {
            editing_index: None,
            name: String::new(),
            subtitle: String::new(),
            kind: EntryKind::App,
            version: "1.0.0".to_string(),
            target: String::new(),
            active_field: 0,
        }
    }

    pub fn new_edit(idx: usize, entry: &LibraryEntry) -> Self {
        let target = if !entry.launch_target.is_empty() {
            entry.launch_target.clone()
        } else if let Some(mc) = &entry.minecraft {
            mc.game_dir.clone()
        } else {
            entry.server_address.clone().unwrap_or_default()
        };
        Self {
            editing_index: Some(idx),
            name: entry.name.clone(),
            subtitle: entry.subtitle.clone(),
            kind: entry.kind,
            version: entry.version.clone(),
            target,
            active_field: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProfileModal {
    pub entry_index: usize,
    pub entry_id: String,
    pub entry_name: String,
    pub entry_kind: EntryKind,
    pub profile: MinecraftProfile,
    pub readiness: ProfileReadiness,
    pub jvm_focused: bool,
}

#[derive(Debug, Clone)]
pub struct AccountModal {
    pub client_id: String,
    pub offline_name: String,
    pub active_field: usize, // 0 = client_id, 1 = offline_name
}

#[derive(Debug, Clone)]
pub struct UpdatePromptModal {
    pub release: ReleaseInfo,
    pub scroll_y: f32,
}

impl UpdatePromptModal {
    pub fn new(release: ReleaseInfo) -> Self {
        Self {
            release,
            scroll_y: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PatchNotesModal {
    pub entry_index: usize,
    pub scroll_y: f32,
}

#[derive(Debug, Clone)]
pub struct DevCodeModal {
    pub code_input: String,
    pub status_message: Option<String>,
    pub status_is_error: bool,
    pub verifying: bool,
}

impl DevCodeModal {
    pub fn new(existing_code: Option<&str>, note: Option<&str>) -> Self {
        Self {
            code_input: existing_code.unwrap_or("").to_string(),
            status_message: note.map(str::to_string),
            status_is_error: false,
            verifying: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackCategory {
    Combat,
    Professions,
    Bug,
    Visual,
    Balance,
}

impl FeedbackCategory {
    pub const ALL: [FeedbackCategory; 5] = [
        FeedbackCategory::Combat,
        FeedbackCategory::Professions,
        FeedbackCategory::Bug,
        FeedbackCategory::Visual,
        FeedbackCategory::Balance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FeedbackCategory::Combat => t("category_combat"),
            FeedbackCategory::Professions => t("category_professions"),
            FeedbackCategory::Bug => "Bug / Crash",
            FeedbackCategory::Visual => t("category_visual"),
            FeedbackCategory::Balance => t("category_balance"),
        }
    }

    pub fn api_slug(self) -> &'static str {
        match self {
            FeedbackCategory::Combat => "combat",
            FeedbackCategory::Professions => "professions",
            FeedbackCategory::Bug => "bug",
            FeedbackCategory::Visual => "visual",
            FeedbackCategory::Balance => "balance",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FeedbackModal {
    pub request_id: String,
    pub category: FeedbackCategory,
    pub title: String,
    pub description: String,
    pub tester_name: String,
    pub attach_logs: bool,
    pub active_field: usize, // 0 = title, 1 = description, 2 = tester_name
    pub submitting: bool,
    pub status_message: Option<String>,
    pub status_is_error: bool,
}

impl FeedbackModal {
    pub fn new(default_tester: String) -> Self {
        Self {
            request_id: new_feedback_request_id(),
            category: FeedbackCategory::Combat,
            title: String::new(),
            description: String::new(),
            tester_name: default_tester,
            attach_logs: true,
            active_field: 0,
            submitting: false,
            status_message: None,
            status_is_error: false,
        }
    }
}

/// State of the "Report a problem" form and its copy fallback.
#[derive(Debug, Clone)]
pub struct ReportModal {
    pub problem: String,
    pub include_logs: bool,
    pub data: report::ReportData,
    pub preview: report::PreparedReport,
    /// Set when the browser did not open or the link was too long.
    pub fallback: Option<report::PreparedReport>,
    pub rows_form: Vec<String>,
    pub rows_fallback: Vec<String>,
    pub dirty: bool,
    pub scroll_y: f32,
    pub status: Option<(String, bool)>,
    pub copied: bool,
}

impl ReportModal {
    pub fn new() -> Self {
        let data = report::ReportData::collect();
        let preview = report::prepare(&data, "", true);
        Self {
            problem: String::new(),
            include_logs: true,
            data,
            preview,
            fallback: None,
            rows_form: Vec::new(),
            rows_fallback: Vec::new(),
            dirty: true,
            scroll_y: 0.0,
            status: None,
            copied: false,
        }
    }

    pub fn with_problem(problem: &str) -> Self {
        let mut modal = Self::new();
        modal.problem = problem.to_string();
        modal.refresh();
        modal
    }

    /// Rebuilds the text shown in the form after the problem text or checkbox changes.
    pub fn refresh(&mut self) {
        self.preview = report::prepare(&self.data, &self.problem, self.include_logs);
        self.dirty = true;
    }
}

#[derive(Debug, Clone, Default)]
pub struct FrameInput {
    pub move_left: bool,
    pub move_right: bool,
    pub move_up: bool,
    pub move_down: bool,
    pub activate: bool,
    pub switch_tab: Option<NavTab>,
    pub trigger_update_check: bool,
}

pub struct StartupScanResult {
    pub readiness: HashMap<String, ProfileReadiness>,
    pub discovered_prism: Vec<DiscoveredPrismInstance>,
}

pub struct LauncherApp {
    pub entries: Vec<LibraryEntry>,
    pub config: LauncherConfig,
    pub active_tab: NavTab,
    pub filter: QuickFilter,
    pub selected_id: String,
    pub search_query: String,
    pub search_focused: bool,
    pub scroll_y: f32,
    pub target_scroll_y: f32,
    /// Press point and scroll offset while the Settings page is dragged.
    scroll_drag: Option<(f32, f32)>,
    pub show_changelog: bool,
    pub show_console: bool,
    pub modal: Option<EntryModal>,
    pub profile_modal: Option<ProfileModal>,
    pub account_modal: Option<AccountModal>,
    pub update_modal: Option<UpdatePromptModal>,
    pub dev_code_modal: Option<DevCodeModal>,
    pub feedback_modal: Option<FeedbackModal>,
    pub report_modal: Option<ReportModal>,
    /// Last report opened in the browser, to block an accidental duplicate.
    pub last_report_issue: Option<(String, std::time::Instant)>,
    pub patch_notes_modal: Option<PatchNotesModal>,
    pub toast: Option<Toast>,
    pub time: f32,
    pub stillbell_scene: usize,
    pub check_spin_timer: f32,
    pub hero_fade: f32,
    pub focus_x: f32,
    pub focus_y: f32,
    pub focus_w: f32,
    pub focus_h: f32,
    pub focus_initialized: bool,
    pub hud: HudMetrics,
    pub persist_changes: bool,
    pub total_updates_completed: u32,
    pub total_launches: u32,

    // Real Minecraft 26.3 runtime, auth, migration & live ping
    pub runner: GameRunner,
    pub account: StoredAccount,
    pub readiness_cache: HashMap<String, ProfileReadiness>,
    pub discovered_prism: Vec<DiscoveredPrismInstance>,
    pub active_migration: Option<Arc<Mutex<MigrationProgress>>>,
    pub device_login: Option<Arc<Mutex<DeviceLoginState>>>,
    pub pending_refresh: Option<Arc<Mutex<Option<Result<StoredAccount, String>>>>>,
    pub pending_launch_after_refresh: Option<usize>,
    pub pending_prism_sync: Option<Arc<Mutex<Option<Result<PrismSyncOutcome, String>>>>>,
    pub pending_launch_after_sync: Option<usize>,
    pub sync_silent_if_unchanged: bool,
    pub prism_watch_timer: f32,
    pub last_prism_sync_note: Option<String>,
    pub pending_startup_scan: Option<Arc<Mutex<Option<StartupScanResult>>>>,
    pub pending_pings: Vec<(String, Arc<Mutex<Option<ServerPingResult>>>)>,
    pub last_exit_seen: Option<i32>,

    // GitHub Launcher Self-Updater
    pub pending_update_check: Option<Arc<Mutex<Option<UpdateCheckResult>>>>,
    pub active_update_download: Option<Arc<Mutex<UpdateDownloadState>>>,
    pub available_release: Option<ReleaseInfo>,
    pub launcher_update_status: String,
    /// True when the last launcher release check failed (offline, rate limit).
    pub launcher_check_failed: bool,
    pub settings_repo_focused: bool,

    // Real VPS Modpack Updater (StillBell + SocialRejectsSMP) & Tonebox GitHub Installer
    pub pending_pack_checks: Vec<Arc<Mutex<Option<PackCheckResult>>>>,
    pub remote_manifests: HashMap<String, PackManifest>,
    pub active_pack_sync: Option<Arc<Mutex<PackSyncProgress>>>,
    pub pending_tonebox_check: Option<Arc<Mutex<Option<ToneboxCheckResult>>>>,
    pub tonebox_release: Option<(ReleaseInfo, Option<String>)>,
    pub active_tonebox_job: Option<Arc<Mutex<ToneboxInstallJobState>>>,

    // StillBell Dev Code Verification & GitHub Feedback Submission
    pub pending_dev_verify: Option<Arc<Mutex<Option<DevCodeVerifyResult>>>>,
    pub pending_feedback_submit: Option<Arc<Mutex<Option<FeedbackSubmitResult>>>>,
    pub stillbell_needs_code: bool,
    pub pack_auto_check_timer: f32,
    pub notified_pack_versions: HashMap<String, String>,
    /// Entry that starts as soon as its pack check is back, with the seconds it may
    /// still wait; after that it starts unchecked, the way it always did.
    pub launch_after_pack_check: Option<(String, f32)>,
    /// Entry that starts once the pack sync asked for by that check is done.
    pub launch_after_pack_sync: Option<String>,

    // Library news strip: banners from assets/news.json
    news_banners: Vec<crate::news::Banner>,
    news_icons: HashMap<String, Texture2D>,
    news_scroll: f32,

    // Community tab: partner projects from assets/community.json
    pub community: CommunityContent,
    pub community_releases: HashMap<String, CommunityRelease>,
    pub pending_community_check: Option<Arc<Mutex<Option<HashMap<String, CommunityRelease>>>>>,
    pub community_logos: HashMap<String, Texture2D>,
}

/// How long the launcher waits before it looks for GitHub releases again on
/// its own. The update button ignores this and always checks.
pub const GITHUB_CHECK_INTERVAL_SECS: i64 = 3 * 3600;

/// Longest a launch waits for the pack check it asked for. A server that does not
/// answer in this time must not keep the game from starting.
const PACK_CHECK_BEFORE_LAUNCH_SECS: f32 = 20.0;

impl LauncherApp {
    pub fn new(persist_changes: bool) -> Self {
        let state = if persist_changes {
            load_saved_state()
        } else {
            SavedState {
                config: LauncherConfig::default(),
                entries: default_entries(false),
            }
        };
        // Pick the language and theme before the first frame is drawn.
        crate::i18n::set_language(&crate::i18n::resolve(&state.config.language));
        crate::theme::palette::set_mode(crate::theme::resolve_theme(&state.config.theme));

        let selected_id = state
            .entries
            .first()
            .map(|e| e.id.clone())
            .unwrap_or_default();

        let account = if persist_changes {
            load_or_import_account()
        } else {
            demo_placeholder_account()
        };

        let readiness_cache = HashMap::new();
        let discovered_prism = Vec::new();

        // Run all filesystem readiness & Prism discovery asynchronously so Frame 1 opens in <50ms!
        let pending_startup_scan = if persist_changes {
            let mc_profiles: Vec<(String, MinecraftProfile)> = state
                .entries
                .iter()
                .filter_map(|e| e.minecraft.as_ref().map(|m| (e.id.clone(), m.clone())))
                .collect();
            let slot: Arc<Mutex<Option<StartupScanResult>>> = Arc::new(Mutex::new(None));
            let bg = Arc::clone(&slot);
            std::thread::spawn(move || {
                let mut readiness = HashMap::new();
                for (id, mc) in mc_profiles {
                    readiness.insert(id, inspect_profile_readiness(&mc));
                }
                let discovered = discover_prism_instances();
                if let Ok(mut g) = bg.lock() {
                    *g = Some(StartupScanResult {
                        readiness,
                        discovered_prism: discovered,
                    });
                }
            });
            Some(slot)
        } else {
            None
        };

        let mut pending_pings = Vec::new();
        if persist_changes {
            for e in &state.entries {
                if let Some(addr) = &e.server_address {
                    if !addr.trim().is_empty() {
                        pending_pings.push((e.id.clone(), spawn_server_ping(addr.clone())));
                    }
                }
            }
        }

        // Automatically check GitHub Releases in background on real startup
        // (zero frame delay). Spaced out: once every few hours, not every start.
        let gh_due = persist_changes
            && state.config.auto_check_updates
            && crate::model::unix_now() - state.config.last_update_check_at
                >= GITHUB_CHECK_INTERVAL_SECS;
        let (pending_update_check, launcher_update_status) = if gh_due
            && !state.config.github_repo.trim().is_empty()
        {
            let include_pre = state.config.release_channel.eq_ignore_ascii_case("Beta");
            (
                Some(spawn_github_release_check(
                    state.config.github_repo.clone(),
                    include_pre,
                    false,
                )),
                t("update_status_checking_updates").to_string(),
            )
        } else {
            (None, t("sidebar_ready").replace("{}", CURRENT_VERSION))
        };

        // Automatically check VPS modpack manifests (StillBell + SocialRejectsSMP) and Tonebox GitHub Releases
        let mut pending_pack_checks = Vec::new();
        let mut pending_tonebox_check = None;
        if persist_changes && state.config.auto_check_updates {
            for e in &state.entries {
                if let Some(url) = &e.pack_manifest_url {
                    if !url.trim().is_empty() {
                        let gdir = e.minecraft.as_ref().map(|m| std::path::PathBuf::from(&m.game_dir));
                        let dev_code = if e.is_stillbell() {
                            state.config.stillbell_dev_code.clone()
                        } else {
                            None
                        };
                        pending_pack_checks.push(spawn_pack_manifest_check(
                            e.id.clone(),
                            url.clone(),
                            gdir,
                            dev_code,
                        ));
                    }
                }
                if e.is_tonebox() && gh_due {
                    let repo = e
                        .github_release_repo
                        .clone()
                        .unwrap_or_else(|| TONEBOX_GITHUB_REPO.to_string());
                    pending_tonebox_check = Some(spawn_tonebox_check(repo));
                }
            }
        }

        let stillbell_needs_code = state
            .config
            .stillbell_dev_code
            .as_deref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true);

        // Library news strip: enabled banners plus any icon that sits on disk
        let news_feed = crate::news::load();
        let news_banners: Vec<crate::news::Banner> = news_feed
            .visible()
            .into_iter()
            .cloned()
            .collect();
        let mut news_icons = HashMap::new();
        for banner in &news_banners {
            let Some(file) = banner.icon.as_deref() else {
                continue;
            };
            if news_icons.contains_key(file) {
                continue;
            }
            if let Some(path) = crate::news::icon_path(file) {
                if let Ok(bytes) = std::fs::read(&path) {
                    let tex = Texture2D::from_file_with_format(&bytes, Some(ImageFormat::Png));
                    tex.set_filter(FilterMode::Linear);
                    news_icons.insert(file.to_string(), tex);
                }
            }
        }

        // Community tab: partner list plus any author logo that sits on disk
        let community = crate::community::load();
        let mut community_logos = HashMap::new();
        for project in &community.projects {
            if let Some(path) = logo_path(project) {
                if let Ok(bytes) = std::fs::read(&path) {
                    let tex = Texture2D::from_file_with_format(&bytes, Some(ImageFormat::Png));
                    tex.set_filter(FilterMode::Linear);
                    community_logos.insert(project.id.clone(), tex);
                }
            }
        }

        let mut app = Self {
            entries: state.entries,
            config: state.config,
            active_tab: NavTab::Library,
            filter: QuickFilter::All,
            selected_id,
            search_query: String::new(),
            search_focused: false,
            scroll_y: 0.0,
            target_scroll_y: 0.0,
            scroll_drag: None,
            show_changelog: false,
            show_console: false,
            modal: None,
            profile_modal: None,
            account_modal: None,
            update_modal: None,
            dev_code_modal: None,
            feedback_modal: None,
            report_modal: None,
            last_report_issue: None,
            patch_notes_modal: None,
            toast: None,
            time: 0.0,
            stillbell_scene: 0,
            check_spin_timer: 0.0,
            hero_fade: 1.0,
            focus_x: 0.0,
            focus_y: 0.0,
            focus_w: 0.0,
            focus_h: 0.0,
            focus_initialized: false,
            hud: HudMetrics::default(),
            persist_changes,
            total_updates_completed: 0,
            total_launches: 0,
            runner: GameRunner::new(),
            account,
            readiness_cache,
            discovered_prism,
            active_migration: None,
            device_login: None,
            pending_refresh: None,
            pending_launch_after_refresh: None,
            pending_prism_sync: None,
            pending_launch_after_sync: None,
            sync_silent_if_unchanged: false,
            prism_watch_timer: 1.0,
            last_prism_sync_note: None,
            pending_startup_scan,
            pending_pings,
            last_exit_seen: None,
            pending_update_check,
            active_update_download: None,
            available_release: None,
            launcher_update_status,
            launcher_check_failed: false,
            settings_repo_focused: false,
            pending_pack_checks,
            remote_manifests: HashMap::new(),
            active_pack_sync: None,
            pending_tonebox_check,
            tonebox_release: None,
            active_tonebox_job: None,
            pending_dev_verify: None,
            pending_feedback_submit: None,
            stillbell_needs_code,
            pack_auto_check_timer: 300.0,
            notified_pack_versions: HashMap::new(),
            launch_after_pack_check: None,
            launch_after_pack_sync: None,
            news_banners,
            news_icons,
            news_scroll: 0.0,
            community,
            community_releases: HashMap::new(),
            pending_community_check: None,
            community_logos,
        };
        app.ensure_community_check();
        if gh_due {
            app.config.last_update_check_at = crate::model::unix_now();
            app.save();
        }
        app
    }

    /// True when the next automatic GitHub check is allowed by the interval.
    fn github_check_due(&self) -> bool {
        crate::model::unix_now() - self.config.last_update_check_at >= GITHUB_CHECK_INTERVAL_SECS
    }

    /// Remembers when the last GitHub check started, so the next start waits.
    fn mark_github_check(&mut self) {
        self.config.last_update_check_at = crate::model::unix_now();
        self.save();
    }

    /// Starts one background GitHub lookup for the partner projects, once per run.
    fn ensure_community_check(&mut self) {
        if self.pending_community_check.is_some() || !self.community_releases.is_empty() {
            return;
        }
        let projects: Vec<crate::community::PartnerProject> = self
            .community
            .projects
            .iter()
            .filter(|p| {
                p.release_api
                    .as_deref()
                    .map(|u| !u.trim().is_empty())
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if !projects.is_empty() {
            self.pending_community_check = Some(crate::community::spawn_release_checks(projects));
        }
    }

    /// Rebuilds texts that were turned into a string before the language was known.
    pub fn refresh_language_texts(&mut self) {
        if self.pending_update_check.is_none() && self.available_release.is_none() {
            self.launcher_update_status = tf("sidebar_ready", &[&(CURRENT_VERSION)]);
        }
    }

    pub fn open_settings_tab(&mut self) {
        self.active_tab = NavTab::Settings;
        self.target_scroll_y = 0.0;
        self.scroll_y = 0.0;
    }

    pub fn open_community_tab(&mut self) {
        self.active_tab = NavTab::Community;
        self.target_scroll_y = 0.0;
        self.scroll_y = 0.0;
        self.ensure_community_check();
    }

    pub fn has_any_overlay(&self) -> bool {
        self.modal.is_some()
            || self.profile_modal.is_some()
            || self.account_modal.is_some()
            || self.update_modal.is_some()
            || self.dev_code_modal.is_some()
            || self.feedback_modal.is_some()
            || self.report_modal.is_some()
            || self.patch_notes_modal.is_some()
            || self.show_console
    }

    pub fn open_patch_notes_modal(&mut self, entry_index: usize) {
        if entry_index < self.entries.len() {
            self.patch_notes_modal = Some(PatchNotesModal {
                entry_index,
                scroll_y: 0.0,
            });
        }
    }

    fn trigger_silent_pack_refresh(&mut self) {
        for e in &self.entries {
            if let Some(url) = &e.pack_manifest_url {
                if !url.trim().is_empty() {
                    if e.is_stillbell() && !self.stillbell_has_dev_code() {
                        continue;
                    }
                    let gdir = e.minecraft.as_ref().map(|m| std::path::PathBuf::from(&m.game_dir));
                    let dev_code = if e.is_stillbell() {
                        self.config.stillbell_dev_code.clone()
                    } else {
                        None
                    };
                    self.pending_pack_checks.push(spawn_pack_manifest_check(
                        e.id.clone(),
                        url.clone(),
                        gdir,
                        dev_code,
                    ));
                }
            }
            if e.is_tonebox() && self.pending_tonebox_check.is_none() && self.github_check_due() {
                let repo = e
                    .github_release_repo
                    .clone()
                    .unwrap_or_else(|| TONEBOX_GITHUB_REPO.to_string());
                self.pending_tonebox_check = Some(spawn_tonebox_check(repo));
            }
        }
        if self.github_check_due() {
            self.trigger_launcher_update_check(false);
        }
    }

    pub fn stillbell_has_dev_code(&self) -> bool {
        self.config
            .stillbell_dev_code
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
    }

    pub fn open_dev_code_modal(&mut self, note: Option<&str>) {
        self.dev_code_modal = Some(DevCodeModal::new(
            self.config.stillbell_dev_code.as_deref(),
            note,
        ));
    }

    pub fn open_feedback_modal(&mut self) {
        let default_name = if !self.account.username.trim().is_empty()
            && self.account.username != "Player"
        {
            self.account.username.clone()
        } else {
            self.config
                .stillbell_tester_label
                .clone()
                .unwrap_or_else(|| self.account.username.clone())
        };
        self.feedback_modal = Some(FeedbackModal::new(default_name));
    }

    pub fn open_report_modal(&mut self) {
        if self.report_modal.is_none() {
            self.report_modal = Some(ReportModal::new());
            report::log_event("report: form opened");
        }
    }

    pub fn open_report_preview(&mut self, problem: &str) {
        self.report_modal = Some(ReportModal::with_problem(problem));
    }

    /// Makes the issue link and opens it in the browser. When the browser does
    /// not open or the link is too long, the same text is shown to copy.
    fn create_report_issue(&mut self) {
        let Some(modal) = self.report_modal.as_mut() else {
            return;
        };
        let clean = report::clean_problem(&modal.problem);
        if clean.chars().count() < 8 {
            modal.status = Some((t("report_need_text").to_string(), true));
            return;
        }
        modal.preview = report::prepare(&modal.data, &modal.problem, modal.include_logs);
        let prepared = modal.preview.clone();
        let key = report::duplicate_key(&prepared);
        let duplicate = self
            .last_report_issue
            .as_ref()
            .is_some_and(|(last_key, at)| last_key == &key && at.elapsed().as_secs() < 600);
        if duplicate {
            modal.status = Some((t("report_duplicate_toast").to_string(), true));
            return;
        }
        if !prepared.url.is_empty()
            && prepared.url.len() < report::MAX_URL_LEN
            && open_url(&prepared.url)
        {
            let title = prepared.title.clone();
            self.last_report_issue = Some((key, std::time::Instant::now()));
            self.report_modal = None;
            report::log_event(&format!("report: opened GitHub issue page: {}", title));
            self.push_toast(t("toast_report_opened"), palette::active().online);
            return;
        }
        if let Some(modal) = self.report_modal.as_mut() {
            modal.fallback = Some(prepared);
            modal.dirty = true;
            modal.scroll_y = 0.0;
            modal.status = None;
            modal.copied = false;
        }
        report::log_event("report: copy window shown (link too long or browser did not open)");
    }

    fn submit_dev_code_modal(&mut self) {
        let code = match &self.dev_code_modal {
            Some(m) if !m.verifying => m.code_input.trim().to_string(),
            _ => return,
        };
        if code.len() < 6 {
            if let Some(m) = &mut self.dev_code_modal {
                m.status_message = Some(t("devcode_enter_hint").into());
                m.status_is_error = true;
            }
            return;
        }
        if !self.persist_changes {
            if let Some(m) = &mut self.dev_code_modal {
                m.status_message = Some(t("devcode_preview_ok").into());
                m.status_is_error = false;
            }
            return;
        }
        if let Some(m) = &mut self.dev_code_modal {
            m.verifying = true;
            m.status_message = Some(t("devcode_verifying").into());
            m.status_is_error = false;
        }
        let mc_name = if self.account.mode == AuthMode::Microsoft
            && !self.account.username.trim().is_empty()
            && self.account.username != "Player"
        {
            Some(self.account.username.clone())
        } else if !self.account.username.trim().is_empty() && self.account.username != "Player" {
            Some(self.account.username.clone())
        } else {
            None
        };
        self.pending_dev_verify = Some(spawn_verify_stillbell_code(code, mc_name));
    }

    fn submit_feedback_modal(&mut self) {
        let Some(fm) = self.feedback_modal.clone() else {
            return;
        };
        if fm.submitting {
            return;
        }
        let dev_code = self
            .config
            .stillbell_dev_code
            .clone()
            .unwrap_or_default();
        if dev_code.trim().is_empty() && self.persist_changes {
            if let Some(m) = &mut self.feedback_modal {
                m.status_message = Some(t("feedback_need_code_toast").into());
                m.status_is_error = true;
            }
            return;
        }
        if fm.title.trim().len() < 4 {
            if let Some(m) = &mut self.feedback_modal {
                m.status_message = Some(t("error_title_short").into());
                m.status_is_error = true;
            }
            return;
        }
        if fm.description.trim().len() < 10 {
            if let Some(m) = &mut self.feedback_modal {
                m.status_message = Some(t("error_details_short").into());
                m.status_is_error = true;
            }
            return;
        }
        if !self.persist_changes {
            self.feedback_modal = None;
            self.push_toast(t("toast_preview_feedback"), palette::active().online);
            return;
        }
        let sb = self.entries.iter().find(|e| e.is_stillbell());
        let pack_version = sb.map(|e| e.version.clone()).unwrap_or_else(|| "unknown".into());
        let server_address = sb
            .and_then(|e| e.server_address.clone())
            .unwrap_or_else(|| STILLBELL_TEST_SERVER_ADDR.to_string());
        let log_snippet = if fm.attach_logs {
            let live = self
                .runner
                .snapshot()
                .map(|s| s.logs)
                .unwrap_or_default();
            let gdir = sb
                .and_then(|e| e.minecraft.as_ref())
                .map(|m| std::path::PathBuf::from(&m.game_dir));
            collect_sanitized_log_tail(gdir.as_deref(), &live)
        } else {
            String::new()
        };
        if let Some(m) = &mut self.feedback_modal {
            m.submitting = true;
            m.status_message = Some(t("feedback_creating_issue").to_string());
            m.status_is_error = false;
        }
        self.pending_feedback_submit = Some(spawn_submit_stillbell_feedback(FeedbackRequest {
            request_id: fm.request_id.clone(),
            dev_code,
            category: fm.category.api_slug().to_string(),
            title: fm.title.trim().to_string(),
            description: fm.description.trim().to_string(),
            tester_name: fm.tester_name.trim().to_string(),
            pack_version,
            launcher_version: CURRENT_VERSION.to_string(),
            server_address,
            log_snippet,
        }));
    }

    pub fn open_preview_update_modal(&mut self) {
        let preview = sample_preview_release(&self.config.github_repo);
        self.update_modal = Some(UpdatePromptModal::new(preview));
    }

    pub fn trigger_launcher_update_check(&mut self, manual: bool) {
        if self.pending_update_check.is_some() {
            return;
        }
        let repo = self.config.github_repo.trim().to_string();
        if repo.is_empty() {
            if manual {
                self.push_toast(t("error_set_repo"),
                    palette::active().accent3,
                );
            }
            return;
        }
        if let Some(norm) = normalize_github_repo(&repo) {
            if norm != self.config.github_repo {
                self.config.github_repo = norm;
                self.save();
            }
        }
        let include_pre = self.config.release_channel.eq_ignore_ascii_case("Beta");
        self.launcher_update_status = t("update_status_checking").to_string();
        self.pending_update_check = Some(spawn_github_release_check(
            self.config.github_repo.clone(),
            include_pre,
            manual,
        ));
        self.mark_github_check();
    }

    pub fn save(&self) {
        if self.persist_changes {
            save_state(&SavedState {
                config: self.config.clone(),
                entries: self.entries.clone(),
            });
        }
    }

    /// Remembers the window placement in the config and saves it.
    pub fn set_window_geometry(&mut self, geometry: crate::model::WindowGeometry) {
        if self.config.window.as_ref() == Some(&geometry) {
            return;
        }
        self.config.window = Some(geometry);
        self.save();
    }

    pub fn refresh_readiness_for(&mut self, entry_id: &str) {
        if !self.persist_changes {
            return;
        }
        if let Some(entry) = self.entries.iter().find(|e| e.id == entry_id) {
            if let Some(mc) = &entry.minecraft {
                let r = inspect_profile_readiness(mc);
                self.readiness_cache.insert(entry.id.clone(), r);
            }
        }
    }

    pub fn push_toast(&mut self, message: impl Into<String>, accent: Color) {
        self.toast = Some(Toast {
            message: message.into(),
            accent,
            timer: 3.4,
            copy_address: None,
        });
    }

    fn push_manual_connect_toast(&mut self, address: &str) {
        self.toast = Some(Toast {
            message: tf("toast_stillbell_direct_connection", &[&address]),
            accent: palette::active().accent3,
            timer: 3.4,
            copy_address: Some(address.to_string()),
        });
    }

    pub fn pending_update_count(&self) -> usize {
        self.entries.iter().filter(|e| e.has_update()).count()
    }

    pub fn is_entry_running(&self, entry_id: &str) -> bool {
        self.runner.running_entry_id().as_deref() == Some(entry_id)
    }

    pub fn migration_snapshot(&self) -> Option<MigrationProgress> {
        self.active_migration
            .as_ref()
            .and_then(|m| m.lock().ok().map(|g| g.clone()))
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        let q = self.search_query.trim().to_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                let tab_ok = match self.active_tab {
                    NavTab::Library => true,
                    NavTab::Games => e.kind == EntryKind::Game,
                    NavTab::Apps => e.kind == EntryKind::App,
                    NavTab::Servers => e.kind == EntryKind::Server,
                    NavTab::Updates => true,
                    NavTab::Community => false,
                    NavTab::Settings => false,
                };
                let filter_ok = match self.filter {
                    QuickFilter::All => true,
                    QuickFilter::Pinned => e.pinned,
                    QuickFilter::Updates => e.has_update() || e.updating,
                };
                let query_ok = q.is_empty()
                    || e.name.to_lowercase().contains(&q)
                    || e.subtitle.to_lowercase().contains(&q)
                    || e.kind.label().to_lowercase().contains(&q);
                tab_ok && filter_ok && query_ok
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn selected_entry_index(&self, visible: &[usize]) -> Option<usize> {
        if let Some(idx) = self.entries.iter().position(|e| e.id == self.selected_id) {
            if visible.contains(&idx) {
                return Some(idx);
            }
        }
        visible.first().copied()
    }

    pub fn select_entry(&mut self, idx: usize) {
        if let Some(entry) = self.entries.get(idx) {
            if self.selected_id != entry.id {
                self.selected_id = entry.id.clone();
                self.hero_fade = 0.25;
                self.show_changelog = false;
            }
        }
    }

    pub fn open_profile_modal(&mut self, idx: usize) {
        let Some(entry) = self.entries.get(idx) else {
            return;
        };
        let Some(mc) = &entry.minecraft else {
            self.modal = Some(EntryModal::new_edit(idx, entry));
            return;
        };
        let readiness = if self.persist_changes {
            inspect_profile_readiness(mc)
        } else {
            ProfileReadiness::default()
        };
        self.profile_modal = Some(ProfileModal {
            entry_index: idx,
            entry_id: entry.id.clone(),
            entry_name: entry.name.clone(),
            entry_kind: entry.kind,
            profile: mc.clone(),
            readiness,
            jvm_focused: false,
        });
    }

    pub fn open_account_modal(&mut self) {
        let client_id = if !self.account.msa_client_id.is_empty() {
            self.account.msa_client_id.clone()
        } else if self.persist_changes {
            resolve_client_id("").unwrap_or_default()
        } else {
            String::new()
        };
        self.account_modal = Some(AccountModal {
            client_id,
            offline_name: self.account.username.clone(),
            active_field: 1,
        });
    }

    pub fn trigger_refresh_session(&mut self, launch_idx_after: Option<usize>) {
        if self.pending_refresh.is_some() {
            return;
        }
        let acc = self.account.clone();
        let slot: Arc<Mutex<Option<Result<StoredAccount, String>>>> = Arc::new(Mutex::new(None));
        let bg = Arc::clone(&slot);
        std::thread::spawn(move || {
            let res = refresh_microsoft_session(&acc);
            if let Ok(mut g) = bg.lock() {
                *g = Some(res);
            }
        });
        self.pending_refresh = Some(slot);
        self.pending_launch_after_refresh = launch_idx_after;
        self.push_toast(t("toast_refreshing_session"), palette::active().accent3);
    }

    pub fn trigger_prism_sync(
        &mut self,
        idx: usize,
        launch_after: bool,
        silent_if_unchanged: bool,
    ) {
        if self.pending_prism_sync.is_some() || self.active_migration.is_some() {
            return;
        }
        let Some(entry) = self.entries.get(idx) else {
            return;
        };
        let Some(mc) = entry.minecraft.clone() else {
            return;
        };
        if mc.source_prism_instance.is_none() {
            if !silent_if_unchanged {
                self.push_toast(
                    tf("toast_not_prism_linked", &[&(entry.name)]),
                    palette::active().muted,
                );
            }
            return;
        }
        let handle = spawn_prism_sync_job(entry.id.clone(), entry.name.clone(), mc);
        self.pending_prism_sync = Some(handle);
        self.pending_launch_after_sync = if launch_after { Some(idx) } else { None };
        self.sync_silent_if_unchanged = silent_if_unchanged;
        if launch_after {
            self.push_toast(
                tf("toast_prism_install_first", &[&(entry.name)]),
                palette::active().accent3,
            );
        } else if !silent_if_unchanged {
            self.push_toast(
                tf("toast_syncing_prism", &[&(entry.name)]),
                palette::active().accent3,
            );
        }
    }

    fn poll_prism_auto_sync(&mut self, dt: f32) {
        if !self.persist_changes || !self.config.auto_sync_prism {
            return;
        }
        if self.pending_prism_sync.is_some() || self.active_migration.is_some() {
            return;
        }
        self.prism_watch_timer -= dt;
        if self.prism_watch_timer > 0.0 {
            return;
        }
        self.prism_watch_timer = 3.5;

        // Check every Prism-linked profile for changes (skip currently running game to avoid file locks)
        let running_id = self.runner.running_entry_id();
        let mut changed_idx: Option<usize> = None;
        for (i, entry) in self.entries.iter().enumerate() {
            if running_id.as_deref() == Some(entry.id.as_str()) {
                continue;
            }
            if let Some(mc) = &entry.minecraft {
                if mc.auto_sync_prism && prism_profile_has_update(mc).is_some() {
                    changed_idx = Some(i);
                    break;
                }
            }
        }
        if let Some(idx) = changed_idx {
            self.trigger_prism_sync(idx, false, true);
        }
    }

    pub fn trigger_primary_action(&mut self, idx: usize) {
        self.primary_action(idx, true);
    }

    /// `verify_pack` is false when the pack check or sync this launch waited for has
    /// just finished, so the game starts without asking for another one.
    fn pack_recovery_pending(entry: &LibraryEntry) -> bool {
        entry.is_stillbell()
            && entry.minecraft.as_ref().is_some_and(|profile| {
                stillbell_pack_sync_pending(Path::new(&profile.game_dir))
            })
    }

    fn reject_stillbell_manifest_below_target(&mut self, entry_id: &str, manifest: &PackManifest) -> bool {
        if entry_id != "stillbell" {
            return false;
        }
        let Some(profile) = self.entries.iter().find(|entry| entry.id == entry_id)
            .and_then(|entry| entry.minecraft.as_ref()) else {
            return false;
        };
        let message = match crate::pack_updater::stillbell_pending_target(Path::new(&profile.game_dir)) {
            Ok(Some(target)) if crate::updater::is_newer_version(&manifest.version, &target) =>
                tf("toast_pack_recovery_older_manifest", &[&target, &manifest.version]),
            Ok(_) => return false,
            Err(_) => t("toast_pack_recovery_target_unreadable").into(),
        };
        self.remote_manifests.remove(entry_id);
        self.push_toast(message, palette::active().destructive);
        true
    }

    fn primary_action(&mut self, idx: usize, verify_pack: bool) {
        let Some(entry_snapshot) = self.entries.get(idx).cloned() else {
            return;
        };

        // If this entry is currently running, primary button stops it cleanly
        if self.is_entry_running(&entry_snapshot.id) {
            if self.runner.stop_game() {
                self.push_toast(tf("toast_stopped", &[&(entry_snapshot.name)]), palette::active().accent);
            }
            return;
        }

        if entry_snapshot.updating {
            return;
        }

        // Real Tonebox install / update via official Tonebox Setup installer
        if entry_snapshot.is_tonebox() && (!entry_snapshot.installed || entry_snapshot.has_update()) {
            if !self.persist_changes {
                if let Some(entry) = self.entries.get_mut(idx) {
                    entry.updating = true;
                    entry.update_progress = 0.05;
                    entry.update_phase = t("phase_running_tonebox").into();
                }
                self.push_toast(t("toast_updating_tonebox"), palette::active().accent3);
                return;
            }
            if self.active_tonebox_job.is_some() {
                self.push_toast(t("toast_tonebox_running"), palette::active().accent3);
                return;
            }
            if let Some((rel, sha_url)) = self.tonebox_release.clone() {
                if let Some(entry) = self.entries.get_mut(idx) {
                    entry.updating = true;
                    entry.update_progress = 0.02;
                    entry.update_phase = tf("phase_downloading_tonebox", &[&(rel.version)]);
                }
                self.active_tonebox_job = Some(spawn_tonebox_installer_job(rel.clone(), sha_url));
                self.push_toast(
                    tf("toast_downloading_tonebox", &[&(rel.version)]),
                    palette::active().accent3,
                );
            } else {
                let repo = entry_snapshot
                    .github_release_repo
                    .clone()
                    .unwrap_or_else(|| TONEBOX_GITHUB_REPO.to_string());
                self.pending_tonebox_check = Some(spawn_tonebox_check(repo));
                self.push_toast(t("toast_fetching_tonebox"),
                    palette::active().accent3,
                );
            }
            return;
        }

        // Real VPS modpack install / delta update (StillBell & SocialRejectsSMP)
        let recovery_pending = self.persist_changes && Self::pack_recovery_pending(&entry_snapshot);
        if entry_snapshot.pack_manifest_url.is_some()
            && (!entry_snapshot.installed || entry_snapshot.has_update() || recovery_pending)
        {
            if !self.persist_changes {
                if let Some(entry) = self.entries.get_mut(idx) {
                    entry.updating = true;
                    entry.update_progress = 0.05;
                    entry.update_phase = t("phase_syncing_pack").into();
                }
                return;
            }
            if self.active_pack_sync.is_some() {
                self.push_toast(t("toast_pack_busy"), palette::active().accent3);
                return;
            }
            if entry_snapshot.is_stillbell() && !self.stillbell_has_dev_code() {
                self.open_dev_code_modal(Some(
                    t("devcode_modal_intro"),
                ));
                return;
            }
            if let Some(manifest) = self.remote_manifests.get(&entry_snapshot.id).cloned() {
                if self.reject_stillbell_manifest_below_target(&entry_snapshot.id, &manifest) {
                    return;
                }
                let folder_name = if entry_snapshot.id == "stillbell" {
                    "StillBell".to_string()
                } else if entry_snapshot.id == "socialrejectssmp" {
                    "SocialRejectsSMP".to_string()
                } else {
                    entry_snapshot
                        .name
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                        .collect()
                };
                if let Some(entry) = self.entries.get_mut(idx) {
                    entry.updating = true;
                    entry.update_progress = 0.02;
                    entry.update_phase =
                        tf("phase_preparing", &[&(entry.name), &(manifest.version)]);
                }
                let dev_code = if entry_snapshot.is_stillbell() {
                    self.config.stillbell_dev_code.clone()
                } else {
                    None
                };
                let handle = spawn_pack_install_or_update(
                    entry_snapshot.id.clone(),
                    folder_name,
                    manifest.clone(),
                    entry_snapshot.minecraft.clone(),
                    dev_code,
                );
                self.active_pack_sync = Some(handle);
                self.push_toast(
                    tf("toast_syncing_pack", &[&(entry_snapshot.name), &(manifest.version)]),
                    palette::active().accent3,
                );
            } else if let Some(url) = entry_snapshot.pack_manifest_url.clone() {
                if recovery_pending {
                    if !verify_pack {
                        self.push_toast(t("toast_pack_recovery_pending"), palette::active().destructive);
                        return;
                    }
                    self.launch_after_pack_check =
                        Some((entry_snapshot.id.clone(), PACK_CHECK_BEFORE_LAUNCH_SECS));
                }
                let gdir = entry_snapshot
                    .minecraft
                    .as_ref()
                    .map(|m| std::path::PathBuf::from(&m.game_dir));
                let dev_code = if entry_snapshot.is_stillbell() {
                    self.config.stillbell_dev_code.clone()
                } else {
                    None
                };
                self.pending_pack_checks.push(spawn_pack_manifest_check(
                    entry_snapshot.id.clone(),
                    url,
                    gdir,
                    dev_code,
                ));
                self.push_toast(
                    tf("toast_checking_pack", &[&(entry_snapshot.name)]),
                    palette::active().accent3,
                );
            }
            return;
        }

        // Generic fallback update flow (for user-added custom entries)
        if entry_snapshot.has_update() {
            if let Some(entry) = self.entries.get_mut(idx) {
                entry.updating = true;
                entry.update_progress = 0.02;
                let name = entry.name.clone();
                let target_ver = entry.latest_version.clone();
                self.push_toast(
                    tf("toast_updating_to", &[&(name), &(target_ver)]),
                    palette::active().accent3,
                );
            }
            return;
        }

        // Real Minecraft direct launch (NeoForge 26.3 / Fabric 0.19.5 / Vanilla)
        if let Some(mc_profile) = entry_snapshot.minecraft.clone() {
            // A pack-installed instance is compared with its manifest first, so files
            // that changed since the last check are repaired before the game starts.
            if verify_pack && self.persist_changes && self.check_pack_before_launch(&entry_snapshot)
            {
                return;
            }
            if let Some(entry) = self.entries.get_mut(idx) {
                entry.launch_timer = 1.6;
                entry.last_played = "Just now".into();
                entry.launches_count += 1;
            }
            self.total_launches += 1;
            self.save();

            if !self.persist_changes {
                // Automated --screenshot / --self-test: never spawn real Minecraft
                self.push_toast(
                    tf("toast_verified_launch", &[&(mc_profile.loader.short_badge()), &(entry_snapshot.name)]),
                    palette::active().online,
                );
                return;
            }

            // Install any pending Prism profile updates automatically right before launching!
            if self.config.auto_sync_prism
                && mc_profile.auto_sync_prism
                && prism_profile_has_update(&mc_profile).is_some()
            {
                self.trigger_prism_sync(idx, true, false);
                return;
            }

            // Refresh expired Microsoft token automatically before launching
            if self.account.mode == AuthMode::Microsoft
                && !self.account.is_token_fresh()
                && !self.account.refresh_token.is_empty()
            {
                self.trigger_refresh_session(Some(idx));
                return;
            }

            self.launch_minecraft_entry_now(idx, &entry_snapshot, &mc_profile);
            return;
        }

        // Non-Minecraft Launch or Server IP copy
        let name = entry_snapshot.name.clone();
        let kind = entry_snapshot.kind;
        let target = entry_snapshot.launch_target.clone();
        let server_addr = entry_snapshot.server_address.clone();
        if let Some(entry) = self.entries.get_mut(idx) {
            entry.launch_timer = 1.6;
            entry.last_played = "Just now".into();
            entry.launches_count += 1;
        }
        self.total_launches += 1;
        self.save();

        if !target.trim().is_empty() && self.persist_changes {
            let trimmed = target.trim();
            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                open_url(trimmed);
                self.push_toast(tf("toast_opened_browser", &[&(name)]), palette::active().online);
            } else {
                match Command::new(trimmed).spawn() {
                    Ok(_) => self.push_toast(tf("toast_launched", &[&(name)]), palette::active().online),
                    Err(_) => self.push_toast(
                        tf("toast_could_not_start", &[&(name)]),
                        palette::active().destructive,
                    ),
                }
            }
        } else if kind == EntryKind::Server {
            if let Some(addr) = server_addr {
                if self.persist_changes {
                    copy_to_clipboard(&addr);
                }
                self.push_toast(
                    tf("toast_server_copied", &[&(addr)]),
                    palette::active().online,
                );
            } else {
                self.push_toast(tf("toast_connecting", &[&(name)]), palette::active().online);
            }
        } else {
            self.push_toast(
                tf("toast_launching_local", &[&(name)]),
                palette::active().online,
            );
        }
    }

    /// Starts a manifest check for a pack-installed entry right before it launches.
    /// Returns false when there is nothing to check and the game can start at once.
    fn check_pack_before_launch(&mut self, entry: &LibraryEntry) -> bool {
        if !self.config.auto_check_updates {
            return false;
        }
        let Some(url) = entry
            .pack_manifest_url
            .clone()
            .filter(|u| !u.trim().is_empty())
        else {
            return false;
        };
        let Some(game_dir) = entry
            .minecraft
            .as_ref()
            .map(|m| std::path::PathBuf::from(&m.game_dir))
        else {
            return false;
        };
        if !is_pack_managed(&game_dir) || (entry.is_stillbell() && !self.stillbell_has_dev_code())
        {
            return false;
        }
        if self.launch_after_pack_check.is_none() {
            let dev_code = if entry.is_stillbell() {
                self.config.stillbell_dev_code.clone()
            } else {
                None
            };
            self.pending_pack_checks.push(spawn_pack_manifest_check(
                entry.id.clone(),
                url,
                Some(game_dir),
                dev_code,
            ));
            self.launch_after_pack_check = Some((entry.id.clone(), PACK_CHECK_BEFORE_LAUNCH_SECS));
            self.push_toast(tf("toast_checking_pack", &[&(entry.name)]), palette::active().accent3);
        }
        true
    }

    /// The pack check a launch waited for is back, or took too long: sync first when
    /// the pack needs it and start the game after that, otherwise start the game.
    fn continue_launch_after_pack_check(&mut self, entry_id: &str) {
        let Some(idx) = self.entries.iter().position(|e| e.id == entry_id) else {
            return;
        };
        let needs_sync = self.entries[idx].has_update() || Self::pack_recovery_pending(&self.entries[idx]);
        self.primary_action(idx, false);
        if needs_sync && self.entries.get(idx).map(|e| e.updating).unwrap_or(false) {
            self.launch_after_pack_sync = Some(entry_id.to_string());
        }
    }

    fn launch_minecraft_entry_now(
        &mut self,
        _idx: usize,
        entry: &LibraryEntry,
        profile: &MinecraftProfile,
    ) {
        let manual_connect_address = if entry.is_stillbell() {
            if stillbell_pack_sync_pending(Path::new(&profile.game_dir)) {
                self.push_toast(t("toast_pack_recovery_pending"), palette::active().destructive);
                return;
            }
            let addr = entry
                .server_address
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(STILLBELL_TEST_SERVER_ADDR);
            let server_list = ensure_minecraft_server_entry(
                Path::new(&profile.game_dir),
                STILLBELL_TEST_SERVER_NAME,
                addr,
            );
            let has_quick_play = profile
                .quick_play_world
                .as_deref()
                .or(profile.quick_play_server.as_deref())
                .is_some_and(|target| !target.trim().is_empty());
            (server_list.is_err() && !has_quick_play).then_some(addr)
        } else {
            None
        };
        let launch_acc = self.account.to_launch_account();
        match self
            .runner
            .launch_minecraft(&entry.id, &entry.name, profile, &launch_acc)
        {
            Ok(pid) => {
                self.last_exit_seen = None;
                if let Some(addr) = manual_connect_address {
                    self.push_manual_connect_toast(addr);
                } else {
                    self.push_toast(
                        tf("toast_launched_java", &[&(entry.name), &(pid)]),
                        palette::active().online,
                    );
                }
            }
            Err(err) => {
                self.push_toast(tf("error_launch_failed", &[&(err)]), palette::active().destructive);
            }
        }
    }

    pub fn trigger_standalone_migration(&mut self, idx: usize) {
        if self.active_migration.is_some() {
            self.push_toast(t("toast_migration_running"), palette::active().accent3);
            return;
        }
        let Some(entry) = self.entries.get(idx) else {
            return;
        };
        let Some(mc) = &entry.minecraft else {
            return;
        };
        let folder_name = if entry.id == "stillbell" {
            "StillBell".to_string()
        } else {
            entry
                .name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect::<String>()
        };
        let folder_name = if folder_name.is_empty() {
            "Instance".to_string()
        } else {
            folder_name
        };
        let handle = start_standalone_migration(entry.id.clone(), folder_name, mc.clone());
        self.active_migration = Some(handle);
        self.push_toast(
            tf("toast_copying_runtime", &[&(entry.name)]),
            palette::active().accent3,
        );
    }

    pub fn import_prism_instance_entry(&mut self, inst: &DiscoveredPrismInstance) {
        let id = format!(
            "prism-{}",
            inst.folder_name
                .to_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
        );
        if self.entries.iter().any(|e| e.id == id) {
            self.push_toast(
                tf("toast_already_in_library", &[&(inst.display_name)]),
                palette::active().accent,
            );
            return;
        }
        let new_entry = LibraryEntry {
            id: id.clone(),
            name: inst.display_name.clone(),
            subtitle: tf("card_mc_loader", &[&(inst.profile.mc_version), &(inst.profile.loader.display_name())]),
            description: tf("toast_imported_prism_mods", &[&(inst.active_mods)]),
            kind: EntryKind::Game,
            artwork: ArtworkTheme::Custom,
            version: inst.profile.mc_version.clone(),
            latest_version: inst.profile.mc_version.clone(),
            launch_target: String::new(),
            server_address: None,
            players_online: None,
            max_players: None,
            changelog: tf("toast_imported_profile", &[&(inst.folder_name)]),
            last_played: "Imported".into(),
            pinned: false,
            installed: true,
            pack_manifest_url: None,
            github_release_repo: None,
            minecraft: Some(inst.profile.clone()),
            update_progress: 0.0,
            update_phase: String::new(),
            updating: false,
            launch_timer: 0.0,
            launches_count: 0,
            latency_ms: None,
                check_failed: false,
                needs_repair: false,
        };
        self.entries.push(new_entry);
        self.refresh_readiness_for(&id);
        self.selected_id = id;
        self.save();
        self.push_toast(
            tf("toast_imported", &[&(inst.display_name)]),
            palette::active().online,
        );
    }

    pub fn start_update_all(&mut self) {
        let pending_indices: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| (e.has_update() || !e.installed) && !e.updating)
            .map(|(i, _)| i)
            .collect();
        if let Some(&first_idx) = pending_indices.first() {
            self.trigger_primary_action(first_idx);
        } else {
            self.push_toast(t("toast_all_updated"), palette::active().online);
        }
    }

    pub fn check_for_updates(&mut self) {
        self.check_spin_timer = 1.2;
        if self.persist_changes {
            // Re-ping servers and re-scan StillBell readiness
            self.pending_pings.clear();
            let ids_and_addrs: Vec<(String, String)> = self
                .entries
                .iter()
                .filter_map(|e| {
                    e.server_address
                        .as_ref()
                        .filter(|a| !a.trim().is_empty())
                        .map(|a| (e.id.clone(), a.clone()))
                })
                .collect();
            for (id, addr) in ids_and_addrs {
                self.pending_pings.push((id, spawn_server_ping(addr)));
            }
            let mc_ids: Vec<String> = self
                .entries
                .iter()
                .filter(|e| e.minecraft.is_some())
                .map(|e| e.id.clone())
                .collect();
            for id in mc_ids {
                self.refresh_readiness_for(&id);
            }
            // Also immediately trigger Prism sync on StillBell / first Prism-linked profile
            if let Some(sb_idx) = self
                .entries
                .iter()
                .position(|e| {
                    e.minecraft
                        .as_ref()
                        .map(|m| {
                            m.source_prism_instance.is_some()
                                && !is_pack_managed(Path::new(&m.game_dir))
                        })
                        .unwrap_or(false)
                })
            {
                self.trigger_prism_sync(sb_idx, false, true);
            }
            // Also check VPS modpack manifests for StillBell & SocialRejectsSMP + Tonebox GitHub releases
            for e in &self.entries {
                if let Some(url) = &e.pack_manifest_url {
                    if !url.trim().is_empty() {
                        let gdir = e.minecraft.as_ref().map(|m| std::path::PathBuf::from(&m.game_dir));
                        let dev_code = if e.is_stillbell() {
                            self.config.stillbell_dev_code.clone()
                        } else {
                            None
                        };
                        self.pending_pack_checks.push(spawn_pack_manifest_check(
                            e.id.clone(),
                            url.clone(),
                            gdir,
                            dev_code,
                        ));
                    }
                }
                if e.is_tonebox() && self.pending_tonebox_check.is_none() {
                    let repo = e
                        .github_release_repo
                        .clone()
                        .unwrap_or_else(|| TONEBOX_GITHUB_REPO.to_string());
                    self.pending_tonebox_check = Some(spawn_tonebox_check(repo));
                }
            }
            // Also check GitHub Releases for a newer launcher build
            self.trigger_launcher_update_check(true);
        }
        let pending = self.pending_update_count();
        if pending > 0 {
            self.push_toast(
                tf("toast_updates_ready", &[&(pending)]),
                palette::active().accent3,
            );
        } else {
            self.push_toast(t("toast_all_refreshed"),
                palette::active().online,
            );
        }
    }

    fn poll_background_tasks(&mut self) {
        // 0. Async startup readiness & Prism profile scan
        let startup_done = self
            .pending_startup_scan
            .as_ref()
            .and_then(|s| s.lock().ok().and_then(|mut g| g.take()));
        if let Some(scan) = startup_done {
            self.pending_startup_scan = None;
            self.readiness_cache = scan.readiness;
            self.discovered_prism = scan.discovered_prism;
        }

        // 1. Live Minecraft Server SLP Pings
        let mut completed_pings = Vec::new();
        self.pending_pings.retain(|(entry_id, slot)| {
            if let Ok(guard) = slot.lock() {
                if let Some(res) = guard.as_ref() {
                    completed_pings.push((entry_id.clone(), res.clone()));
                    return false;
                }
            }
            true
        });
        for (entry_id, res) in completed_pings {
            if let Some(e) = self.entries.iter_mut().find(|x| x.id == entry_id) {
                if res.online {
                    e.players_online = Some(res.players_online);
                    e.max_players = Some(res.players_max);
                    e.latency_ms = Some(res.latency_ms);
                } else {
                    e.players_online = Some(0);
                    e.max_players = Some(0);
                    e.latency_ms = None;
                }
            }
        }

        // 2. Standalone Migration completion
        let mig_done = self
            .active_migration
            .as_ref()
            .and_then(|m| m.lock().ok().filter(|p| p.finished).map(|p| p.clone()));
        if let Some(done) = mig_done {
            self.active_migration = None;
            if done.succeeded {
                if let Some(new_prof) = done.updated_profile {
                    if let Some(e) = self
                        .entries
                        .iter_mut()
                        .find(|x| x.id == done.target_entry_id)
                    {
                        e.minecraft = Some(new_prof.clone());
                    }
                    self.refresh_readiness_for(&done.target_entry_id);
                    if let Some(pm) = &mut self.profile_modal {
                        if pm.entry_id == done.target_entry_id {
                            pm.profile = new_prof.clone();
                            pm.readiness = inspect_profile_readiness(&new_prof);
                        }
                    }
                    self.save();
                }
                self.push_toast(t("toast_standalone_ready"),
                    palette::active().online,
                );
            } else {
                let err = done.error.unwrap_or_else(|| t("error_unknown").to_string());
                self.push_toast(tf("error_migration_failed", &[&(err)]), palette::active().destructive);
            }
        }

        // 3. Microsoft Device-Code Login completion
        let dev_done = self
            .device_login
            .as_ref()
            .and_then(|d| d.lock().ok().filter(|s| !s.running).map(|s| s.clone()));
        if let Some(done) = dev_done {
            if let Some(acc) = done.completed_account {
                self.account = acc.clone();
                self.device_login = None;
                self.push_toast(
                    tf("toast_signed_in", &[&(acc.username)]),
                    palette::active().online,
                );
            } else if let Some(err) = done.error {
                self.device_login = None;
                self.push_toast(tf("error_signin_failed", &[&(err)]), palette::active().destructive);
            } else if done.cancelled {
                self.device_login = None;
            }
        }

        // 4. Microsoft Token Refresh completion
        let refresh_res = self
            .pending_refresh
            .as_ref()
            .and_then(|r| r.lock().ok().and_then(|g| g.clone()));
        if let Some(res) = refresh_res {
            self.pending_refresh = None;
            let launch_idx = self.pending_launch_after_refresh.take();
            match res {
                Ok(acc) => {
                    self.account = acc;
                    self.push_toast(
                        tf("toast_session_refreshed", &[&(self.account.username)]),
                        palette::active().online,
                    );
                    if let Some(idx) = launch_idx {
                        if let Some(entry) = self.entries.get(idx).cloned() {
                            if let Some(mc) = entry.minecraft.clone() {
                                self.launch_minecraft_entry_now(idx, &entry, &mc);
                            }
                        }
                    }
                }
                Err(err) => {
                    self.push_toast(
                        tf("error_token_refresh", &[&(err)]),
                        palette::active().destructive,
                    );
                }
            }
        }

        // 4b. Automatic Prism Profile Update Sync completion
        let prism_sync_res = self
            .pending_prism_sync
            .as_ref()
            .and_then(|r| r.lock().ok().and_then(|g| g.clone()));
        if let Some(res) = prism_sync_res {
            self.pending_prism_sync = None;
            let launch_idx = self.pending_launch_after_sync.take();
            let silent = self.sync_silent_if_unchanged;
            match res {
                Ok(outcome) => {
                    if let Some(e) = self.entries.iter_mut().find(|x| x.id == outcome.entry_id) {
                        e.version = outcome.updated_profile.mc_version.clone();
                        e.latest_version = outcome.updated_profile.mc_version.clone();
                        e.minecraft = Some(outcome.updated_profile.clone());
                    }
                    self.refresh_readiness_for(&outcome.entry_id);
                    if let Some(pm) = &mut self.profile_modal {
                        if pm.entry_id == outcome.entry_id {
                            pm.profile = outcome.updated_profile.clone();
                            pm.readiness = inspect_profile_readiness(&outcome.updated_profile);
                        }
                    }
                    self.save();
                    if outcome.had_changes {
                        self.last_prism_sync_note = Some(outcome.summary.clone());
                        self.push_toast(outcome.summary, palette::active().online);
                    } else if !silent {
                        self.push_toast(outcome.summary, palette::active().online);
                    }

                    if let Some(idx) = launch_idx {
                        if let Some(entry) = self.entries.get(idx).cloned() {
                            if let Some(mc) = entry.minecraft.clone() {
                                if self.account.mode == AuthMode::Microsoft
                                    && !self.account.is_token_fresh()
                                    && !self.account.refresh_token.is_empty()
                                {
                                    self.trigger_refresh_session(Some(idx));
                                } else {
                                    self.launch_minecraft_entry_now(idx, &entry, &mc);
                                }
                            }
                        }
                    }
                }
                Err(err) => {
                    if !silent {
                        self.push_toast(tf("error_prism_sync", &[&(err)]), palette::active().destructive);
                    }
                    if let Some(idx) = launch_idx {
                        if let Some(entry) = self.entries.get(idx).cloned() {
                            if let Some(mc) = entry.minecraft.clone() {
                                self.launch_minecraft_entry_now(idx, &entry, &mc);
                            }
                        }
                    }
                }
            }
        }

        // 5. Notify on unexpected Minecraft crash
        if let Some(sess) = self.runner.snapshot() {
            if !sess.running {
                if let Some(code) = sess.exit_code {
                    if code != 0 && self.last_exit_seen != Some(code) {
                        self.last_exit_seen = Some(code);
                        self.push_toast(
                            tf("toast_game_exited", &[&(sess.title), &(code)]),
                            palette::active().destructive,
                        );
                    }
                }
            }
        }

        // 6. GitHub Launcher Release check completion
        let update_check_done = self
            .pending_update_check
            .as_ref()
            .and_then(|slot| slot.lock().ok().and_then(|mut g| g.take()));
        if let Some(res) = update_check_done {
            self.pending_update_check = None;
            match res.status {
                UpdateCheckStatus::UpdateAvailable(rel) => {
                    self.launcher_check_failed = false;
                    self.launcher_update_status =
                        tf("toast_update_on_github", &[&(rel.tag_name)]);
                    self.available_release = Some(rel.clone());
                    let is_skipped = self
                        .config
                        .skipped_launcher_version
                        .as_deref()
                        == Some(rel.version.as_str());
                    if res.manual || !is_skipped {
                        self.update_modal = Some(UpdatePromptModal::new(rel));
                    }
                }
                UpdateCheckStatus::UpToDate { latest_version } => {
                    self.launcher_check_failed = false;
                    let note = match latest_version {
                        Some(v) => tf("update_status_uptodate_github", &[&(CURRENT_VERSION), &(v)]),
                        None => tf("update_status_uptodate", &[&(CURRENT_VERSION)]),
                    };
                    self.launcher_update_status = note;
                    if res.manual {
                        self.push_toast(
                            tf("toast_launcher_uptodate", &[&(CURRENT_VERSION)]),
                            palette::active().online,
                        );
                    }
                }
                UpdateCheckStatus::NotPublishedYet(msg) => {
                    self.launcher_update_status = tf("update_status_no_release", &[&(res.repo)]);
                    if res.manual {
                        self.push_toast(msg, palette::active().accent3);
                    }
                }
                UpdateCheckStatus::Error(err) => {
                    self.launcher_check_failed = true;
                    self.launcher_update_status = tf("update_status_check", &[&(err)]);
                    if res.manual {
                        self.push_toast(tf("update_status_check_failed", &[&(err)]), palette::active().destructive);
                    }
                }
            }
        }

        // 7. GitHub Update download -> auto-install & relaunch
        let dl_snap = self
            .active_update_download
            .as_ref()
            .and_then(|d| d.lock().ok().map(|g| g.clone()));
        if let Some(dl) = dl_snap {
            if dl.finished && dl.succeeded && !dl.installing {
                if let Some(slot) = &self.active_update_download {
                    if let Ok(mut g) = slot.lock() {
                        g.installing = true;
                        g.phase = t("phase_applying_update").to_string();
                    }
                }
                if let (Some(kind), Some(path)) = (dl.asset_kind, dl.downloaded_path) {
                    match apply_downloaded_update_and_relaunch(kind, &path) {
                        Ok(msg) => {
                            self.push_toast(msg, palette::active().online);
                            crate::updater::request_restart();
                        }
                        Err(err) => {
                            self.active_update_download = None;
                            self.push_toast(tf("error_install_failed", &[&(err)]), palette::active().destructive);
                        }
                    }
                }
            } else if dl.finished && !dl.succeeded {
                self.active_update_download = None;
                if let Some(err) = dl.error {
                    self.push_toast(tf("error_update_download", &[&(err)]), palette::active().destructive);
                }
            }
        }

        // 8. VPS Modpack Manifest Checks (StillBell & SocialRejectsSMP)
        let mut completed_pack_checks = Vec::new();
        self.pending_pack_checks.retain(|slot| {
            if let Ok(mut g) = slot.lock() {
                if let Some(res) = g.take() {
                    completed_pack_checks.push(res);
                    return false;
                }
            }
            true
        });
        for res in completed_pack_checks {
            if res.requires_dev_code && res.entry_id == "stillbell" {
                self.stillbell_needs_code = true;
            }
            let launching = self
                .launch_after_pack_check
                .as_ref()
                .map(|(id, _)| id == &res.entry_id)
                .unwrap_or(false);
            if let Some(manifest) = res.manifest.as_ref() {
                if self.reject_stillbell_manifest_below_target(&res.entry_id, manifest) {
                    self.stillbell_needs_code = false;
                    if launching {
                        self.launch_after_pack_check = None;
                    }
                    continue;
                }
            }
            let installed_for_older_offer = res.local_version.as_deref().filter(|installed| {
                res.manifest.as_ref().is_some_and(|manifest| {
                    crate::pack_updater::is_older_stillbell_manifest(
                        &res.entry_id, installed, &manifest.version,
                    )
                })
            });
            if let Some(installed) = installed_for_older_offer {
                self.stillbell_needs_code = false;
                let current_manifest = self.remote_manifests.get(&res.entry_id).is_some_and(|cached| {
                    crate::updater::compare_versions(&cached.version, installed).is_eq()
                });
                if !current_manifest {
                    self.remote_manifests.remove(&res.entry_id);
                }
                if let Some(entry) = self.entries.iter_mut().find(|e| e.id == res.entry_id) {
                    entry.needs_repair &= current_manifest
                        && crate::updater::compare_versions(&entry.version, installed).is_eq();
                    entry.version = installed.to_owned();
                    entry.latest_version = installed.to_owned();
                    entry.installed = true;
                }
                self.save();
            } else if let Some(manifest) = res.manifest {
                if res.entry_id == "stillbell" {
                    self.stillbell_needs_code = false;
                }
                self.remote_manifests
                    .insert(res.entry_id.clone(), manifest.clone());
                let mut newly_available: Option<(String, String)> = None;
                let mut repair_note: Option<(String, usize)> = None;
                if let Some(entry) = self.entries.iter_mut().find(|e| e.id == res.entry_id) {
                    entry.latest_version = manifest.version.clone();
                    if !manifest.changelog.trim().is_empty() {
                        entry.changelog = manifest.changelog.clone();
                    }
                    if let Some(srv) = manifest.server_address.as_ref().filter(|s| !s.trim().is_empty()) {
                        entry.server_address = Some(srv.clone());
                    }
                    if let Some(local_v) = res.local_version {
                        entry.version = local_v;
                        entry.installed = true;
                    }
                    // Same version, different files: offer the sync again as a repair.
                    if res.files_to_repair > 0 && !entry.needs_repair && !launching {
                        repair_note = Some((entry.name.clone(), res.files_to_repair));
                    }
                    entry.needs_repair = res.files_to_repair > 0;
                    if entry.installed && check_needs_pack_update(Some(&entry.version), &manifest.version) {
                        let already_notified = self
                            .notified_pack_versions
                            .get(&entry.id)
                            .map(|v| v == &manifest.version)
                            .unwrap_or(false);
                        if !already_notified {
                            newly_available = Some((entry.name.clone(), manifest.version.clone()));
                        }
                    }
                }
                if let Some((name, ver)) = newly_available {
                    self.notified_pack_versions
                        .insert(res.entry_id.clone(), ver.clone());
                    self.push_toast(
                        tf("toast_entry_update_available", &[&(name), &(ver)]),
                        palette::active().accent3,
                    );
                }
                if let Some((name, count)) = repair_note {
                    self.push_toast(
                        tf("toast_pack_repair_needed", &[&(name), &(count)]),
                        palette::active().accent3,
                    );
                }
                self.save();
            } else if let Some(entry) = self.entries.iter_mut().find(|e| e.id == res.entry_id) {
                // No manifest (offline, no code, server error): nothing is known about
                // the files, so an earlier repair request must not keep the game closed.
                entry.needs_repair = false;
            }
            if launching {
                self.launch_after_pack_check = None;
                self.continue_launch_after_pack_check(&res.entry_id);
            }
        }

        // 8b. StillBell Dev Code Verification & Auto-Whitelist Result
        let dev_verify = self
            .pending_dev_verify
            .as_ref()
            .and_then(|s| s.lock().ok().and_then(|mut g| g.take()));
        if let Some(res) = dev_verify {
            self.pending_dev_verify = None;
            if res.ok {
                self.config.stillbell_dev_code = Some(res.code.clone());
                self.config.stillbell_tester_label = Some(res.tester.clone());
                self.stillbell_needs_code = false;
                if let Some(sb) = self.entries.iter_mut().find(|e| e.is_stillbell()) {
                    sb.server_address = Some(res.server_address.clone());
                    if let Some(mc) = &sb.minecraft {
                        let _ = ensure_minecraft_server_entry(
                            Path::new(&mc.game_dir),
                            &res.server_name,
                            &res.server_address,
                        );
                    }
                    if let Some(url) = sb.pack_manifest_url.clone() {
                        let gdir = sb.minecraft.as_ref().map(|m| std::path::PathBuf::from(&m.game_dir));
                        self.pending_pack_checks.push(spawn_pack_manifest_check(
                            sb.id.clone(),
                            url,
                            gdir,
                            Some(res.code.clone()),
                        ));
                    }
                }
                self.pending_pings.push((
                    "stillbell".to_string(),
                    spawn_server_ping(res.server_address.clone()),
                ));
                self.dev_code_modal = None;
                self.save();
                let wl_msg = if res.whitelisted {
                    tf("toast_dev_unlocked_whitelisted", &[&(res.tester), &(res.server_address)])
                } else if !res.whitelist_note.trim().is_empty() {
                    tf("toast_dev_unlocked", &[&(res.tester), &(res.whitelist_note)])
                } else {
                    tf("toast_dev_unlocked_server", &[&(res.tester), &(res.server_address)])
                };
                self.push_toast(wl_msg, palette::active().online);
            } else if let Some(m) = &mut self.dev_code_modal {
                m.verifying = false;
                m.status_message = Some(
                    res.error
                        .unwrap_or_else(|| t("error_dev_code_invalid").to_string()),
                );
                m.status_is_error = true;
            }
        }

        // 8c. StillBell Feedback -> GitHub Issues Submission Result
        let fb_res = self
            .pending_feedback_submit
            .as_ref()
            .and_then(|s| s.lock().ok().and_then(|mut g| g.take()));
        if let Some(res) = fb_res {
            self.pending_feedback_submit = None;
            if res.ok {
                self.feedback_modal = None;
                if let Some(url) = res.html_url.as_deref() {
                    if self.persist_changes {
                        copy_to_clipboard(url);
                    }
                }
                let msg = match res.issue_number {
                    Some(n) => tf("toast_feedback_sent", &[&(n)]),
                    None => t("feedback_submitted").to_string(),
                };
                self.push_toast(msg, palette::active().online);
            } else if let Some(m) = &mut self.feedback_modal {
                m.submitting = false;
                m.status_message = Some(
                    res.error
                        .unwrap_or_else(|| t("error_feedback_submit").to_string()),
                );
                m.status_is_error = true;
            }
        }

        // 9. Active VPS Modpack Install / Delta Sync Job
        let pack_snap = self
            .active_pack_sync
            .as_ref()
            .and_then(|s| s.lock().ok().map(|g| g.clone()));
        if let Some(ps) = pack_snap {
            if let Some(entry) = self.entries.iter_mut().find(|e| e.id == ps.entry_id) {
                entry.updating = ps.running;
                entry.update_progress = ps.ratio();
                entry.update_phase = ps.phase.clone();
            }
            if ps.finished {
                self.active_pack_sync = None;
                if ps.succeeded {
                    if let Some(entry) = self.entries.iter_mut().find(|e| e.id == ps.entry_id) {
                        entry.updating = false;
                        entry.update_progress = 0.0;
                        entry.update_phase.clear();
                        entry.installed = true;
                        entry.needs_repair = false;
                        entry.last_played = "Ready".into();
                        if let Some(ver) = ps.installed_version.clone() {
                            entry.version = ver.clone();
                            entry.latest_version = ver;
                        }
                        if let Some(prof) = ps.updated_profile.clone() {
                            entry.minecraft = Some(prof);
                        }
                    }
                    self.total_updates_completed += 1;
                    self.refresh_readiness_for(&ps.entry_id);
                    self.save();
                    self.push_toast(ps.phase, palette::active().online);
                    // Start the game that was waiting for this sync
                    if self.launch_after_pack_sync.take().as_deref() == Some(ps.entry_id.as_str()) {
                        if let Some(idx) = self.entries.iter().position(|e| e.id == ps.entry_id) {
                            self.primary_action(idx, false);
                        }
                    }
                } else {
                    self.launch_after_pack_sync = None;
                    if let Some(entry) = self.entries.iter_mut().find(|e| e.id == ps.entry_id) {
                        entry.updating = false;
                        entry.update_progress = 0.0;
                        entry.update_phase.clear();
                    }
                    let err = ps.error.unwrap_or_else(|| t("error_pack_sync").to_string());
                    self.push_toast(tf("error_pack_update", &[&(err)]), palette::active().destructive);
                }
            }
        }

        // 10. Tonebox GitHub Release + Local Registry Check
        let tb_check = self
            .pending_tonebox_check
            .as_ref()
            .and_then(|s| s.lock().ok().and_then(|mut g| g.take()));
        if let Some(res) = tb_check {
            self.pending_tonebox_check = None;
            if let Some(entry) = self.entries.iter_mut().find(|e| e.is_tonebox()) {
                entry.installed = res.local.installed;
                entry.check_failed = res.failed;
                if let Some(v) = res.local.version.clone() {
                    entry.version = v;
                    entry.last_played = "Installed".into();
                } else if !res.local.installed {
                    entry.version = "Not Installed".into();
                    entry.last_played = "Not installed".into();
                }
                if let Some(exe) = res.local.exe_path.clone() {
                    entry.launch_target = exe.to_string_lossy().to_string();
                }
                if let Some(rel) = res.release.clone() {
                    entry.latest_version = rel.version.clone();
                    if !rel.changelog.trim().is_empty() {
                        entry.changelog = rel.changelog.clone();
                    }
                    self.tonebox_release = Some((rel, res.sha256_url));
                }
            }
            self.save();
        }

        // 11. Active Tonebox Setup Download & Interactive Installer Job
        let tb_job = self
            .active_tonebox_job
            .as_ref()
            .and_then(|s| s.lock().ok().map(|g| g.clone()));
        if let Some(job) = tb_job {
            if let Some(entry) = self.entries.iter_mut().find(|e| e.is_tonebox()) {
                entry.updating = job.running;
                entry.update_progress = job.ratio();
                entry.update_phase = job.phase.clone();
            }
            if job.finished {
                self.active_tonebox_job = None;
                let refreshed = job.local_after.unwrap_or_else(detect_tonebox_install);
                if let Some(entry) = self.entries.iter_mut().find(|e| e.is_tonebox()) {
                    entry.updating = false;
                    entry.update_progress = 0.0;
                    entry.update_phase.clear();
                    entry.installed = refreshed.installed;
                    if let Some(v) = refreshed.version.clone() {
                        entry.version = v;
                        entry.last_played = "Installed".into();
                    } else if !refreshed.installed {
                        entry.version = "Not Installed".into();
                        entry.last_played = "Not installed".into();
                    }
                    if let Some(exe) = refreshed.exe_path.clone() {
                        entry.launch_target = exe.to_string_lossy().to_string();
                    }
                }
                if job.succeeded {
                    if refreshed.installed {
                        self.total_updates_completed += 1;
                    }
                    self.save();
                    self.push_toast(job.phase, palette::active().online);
                } else {
                    let err = job.error.unwrap_or_else(|| t("error_tonebox_installer").to_string());
                    self.push_toast(tf("error_tonebox_setup", &[&(err)]), palette::active().destructive);
                }
            }
        }
    }

    pub fn update_simulation(&mut self, dt: f32, scripted: Option<FrameInput>) {
        let dt = dt.clamp(0.0, 0.05);
        self.time += dt;
        self.hero_fade = (self.hero_fade + dt * 5.0).min(1.0);
        self.scroll_y += (self.target_scroll_y - self.scroll_y) * (dt * 14.0).min(1.0);
        if self.check_spin_timer > 0.0 {
            self.check_spin_timer = (self.check_spin_timer - dt).max(0.0);
        }
        if let Some(toast) = &mut self.toast {
            toast.timer -= dt;
            if toast.timer <= 0.0 {
                self.toast = None;
            }
        }

        if self.persist_changes {
            self.poll_background_tasks();
            self.poll_prism_auto_sync(dt);
            // A launch never waits longer than this for its pack check
            let overdue = match self.launch_after_pack_check.as_mut() {
                Some((_, left)) => {
                    *left -= dt;
                    *left <= 0.0
                }
                None => false,
            };
            if overdue {
                if let Some((id, _)) = self.launch_after_pack_check.take() {
                    self.continue_launch_after_pack_check(&id);
                }
            }
            if self.config.auto_check_updates {
                self.pack_auto_check_timer -= dt;
                if self.pack_auto_check_timer <= 0.0 {
                    self.pack_auto_check_timer = 300.0;
                    self.trigger_silent_pack_refresh();
                }
            }
        }

        let mut completed_names = Vec::new();
        for entry in &mut self.entries {
            if entry.updating && !self.persist_changes {
                // Automated --self-test mode advances update bar deterministically
                entry.update_progress += dt * 0.82;
                if entry.update_progress >= 1.0 {
                    entry.updating = false;
                    entry.update_progress = 0.0;
                    entry.installed = true;
                    entry.version = entry.latest_version.clone();
                    completed_names.push((entry.name.clone(), entry.version.clone()));
                }
            }
            if entry.launch_timer > 0.0 {
                entry.launch_timer = (entry.launch_timer - dt).max(0.0);
            }
        }
        if !completed_names.is_empty() {
            self.total_updates_completed += completed_names.len() as u32;
            let (name, ver) = completed_names.pop().unwrap();
            self.push_toast(tf("toast_updated", &[&(name), &(ver)]), palette::active().online);
            self.save();
        }

        // Community tab: pick up the GitHub release links once the lookup is done
        let community_snapshot = self
            .pending_community_check
            .as_ref()
            .and_then(|s| s.lock().ok().and_then(|mut g| g.take()));
        if let Some(releases) = community_snapshot {
            self.community_releases = releases;
            self.pending_community_check = None;
        }

        let input = if let Some(s) = scripted {
            s
        } else {
            self.poll_keyboard_input()
        };

        // Drag to scroll the Settings page. A press that does not move stays a click.
        if matches!(self.active_tab, NavTab::Settings) && !self.has_any_overlay() {
            let (_, my) = mouse_position();
            if is_mouse_button_pressed(MouseButton::Left) {
                self.scroll_drag = Some((my, self.target_scroll_y));
            }
            if let Some((start_y, start_scroll)) = self.scroll_drag {
                if is_mouse_button_down(MouseButton::Left) {
                    let dy = my - start_y;
                    if dy.abs() > 4.0 {
                        self.target_scroll_y = (start_scroll - dy).max(0.0);
                    }
                } else {
                    self.scroll_drag = None;
                }
            }
        } else {
            self.scroll_drag = None;
        }

        if let Some(tab) = input.switch_tab {
            self.active_tab = tab;
            self.target_scroll_y = 0.0;
            self.scroll_y = 0.0;
        }
        if input.trigger_update_check {
            self.check_for_updates();
        }

        let visible = self.filtered_indices();
        if !visible.is_empty()
            && !matches!(self.active_tab, NavTab::Settings)
            && !self.has_any_overlay()
        {
            let cols = if screen_width() >= 1060.0 { 3 } else { 2 };
            let cur_pos = self
                .selected_entry_index(&visible)
                .and_then(|idx| visible.iter().position(|&v| v == idx))
                .unwrap_or(0);

            let mut next_pos = cur_pos;
            if input.move_right && cur_pos + 1 < visible.len() {
                next_pos = cur_pos + 1;
            } else if input.move_left && cur_pos > 0 {
                next_pos = cur_pos - 1;
            } else if input.move_down && cur_pos + cols < visible.len() {
                next_pos = cur_pos + cols;
            } else if input.move_up && cur_pos >= cols {
                next_pos = cur_pos - cols;
            }
            if next_pos != cur_pos {
                self.select_entry(visible[next_pos]);
            }
            if input.activate {
                if let Some(sel) = self.selected_entry_index(&visible) {
                    self.trigger_primary_action(sel);
                }
            }
        }
    }

    fn poll_keyboard_input(&mut self) -> FrameInput {
        let mut inp = FrameInput::default();

        // Console overlay keyboard handling
        if self.show_console {
            if is_key_pressed(KeyCode::Escape) {
                self.show_console = false;
            }
            while get_char_pressed().is_some() {}
            return inp;
        }

        // Patch Notes modal keyboard & scroll wheel handling
        if let Some(pm) = &mut self.patch_notes_modal {
            if is_key_pressed(KeyCode::Escape) {
                self.patch_notes_modal = None;
                return inp;
            }
            let (_, wheel_y) = mouse_wheel();
            if wheel_y.abs() > 0.01 {
                pm.scroll_y = (pm.scroll_y - wheel_y * 28.0).max(0.0);
            }
            while get_char_pressed().is_some() {}
            return inp;
        }

        // StillBell Dev Code modal keyboard handling
        if self.dev_code_modal.is_some() {
            if is_key_pressed(KeyCode::Escape) {
                self.dev_code_modal = None;
                return inp;
            }
            if is_key_pressed(KeyCode::Enter) {
                self.submit_dev_code_modal();
                return inp;
            }
            if is_key_pressed(KeyCode::Backspace) {
                if let Some(m) = &mut self.dev_code_modal {
                    if !m.verifying {
                        m.code_input.pop();
                    }
                }
            }
            if is_ctrl_v_pressed() {
                if let Some(clip) = read_clipboard_text() {
                    if let Some(m) = &mut self.dev_code_modal {
                        if !m.verifying {
                            let clean: String = clip
                                .chars()
                                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                                .take(40)
                                .collect();
                            m.code_input = clean.to_ascii_uppercase();
                        }
                    }
                }
            }
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() {
                    if let Some(m) = &mut self.dev_code_modal {
                        if !m.verifying && m.code_input.len() < 40 {
                            m.code_input.push(ch.to_ascii_uppercase());
                        }
                    }
                }
            }
            return inp;
        }

        // Report a problem modal keyboard handling
        if self.report_modal.is_some() {
            if is_key_pressed(KeyCode::Escape) {
                self.report_modal = None;
                return inp;
            }
            let (_, wheel_y) = mouse_wheel();
            if wheel_y.abs() > 0.01 {
                if let Some(m) = &mut self.report_modal {
                    m.scroll_y = (m.scroll_y - wheel_y * 32.0).max(0.0);
                }
            }
            let in_fallback = self
                .report_modal
                .as_ref()
                .map(|m| m.fallback.is_some())
                .unwrap_or(false);
            if in_fallback {
                while get_char_pressed().is_some() {}
                return inp;
            }
            if is_key_pressed(KeyCode::Tab) {
                if let Some(m) = &mut self.report_modal {
                    m.include_logs = !m.include_logs;
                    m.scroll_y = 0.0;
                    m.refresh();
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                if let Some(m) = &mut self.report_modal {
                    m.problem.pop();
                    m.refresh();
                }
            }
            if is_ctrl_v_pressed() {
                if let Some(clip) = read_clipboard_text() {
                    if let Some(m) = &mut self.report_modal {
                        let clean: String = clip.chars().filter(|c| !c.is_control()).collect();
                        let rem = report::MAX_PROBLEM_CHARS
                            .saturating_sub(m.problem.chars().count());
                        let add: String = clean.chars().take(rem).collect();
                        m.problem.push_str(&add);
                        m.refresh();
                    }
                }
            }
            let mut changed = false;
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() {
                    if let Some(m) = &mut self.report_modal {
                        if m.problem.chars().count() < report::MAX_PROBLEM_CHARS {
                            m.problem.push(ch);
                            changed = true;
                        }
                    }
                }
            }
            if changed {
                if let Some(m) = &mut self.report_modal {
                    m.refresh();
                }
            }
            return inp;
        }

        // StillBell Feedback modal keyboard handling
        if self.feedback_modal.is_some() {
            if is_key_pressed(KeyCode::Escape) {
                self.feedback_modal = None;
                return inp;
            }
            if is_key_pressed(KeyCode::Tab) {
                if let Some(m) = &mut self.feedback_modal {
                    m.active_field = (m.active_field + 1) % 3;
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                if let Some(m) = &mut self.feedback_modal {
                    if !m.submitting {
                        match m.active_field {
                            0 => { m.title.pop(); }
                            1 => { m.description.pop(); }
                            _ => { m.tester_name.pop(); }
                        }
                    }
                }
            }
            if is_key_pressed(KeyCode::Enter) {
                let active = self.feedback_modal.as_ref().map(|m| m.active_field).unwrap_or(0);
                if active == 1 {
                    if let Some(m) = &mut self.feedback_modal {
                        if !m.submitting && m.description.len() < 2000 {
                            m.description.push('\n');
                        }
                    }
                } else {
                    if let Some(m) = &mut self.feedback_modal {
                        m.active_field = (m.active_field + 1) % 3;
                    }
                }
            }
            if is_ctrl_v_pressed() {
                if let Some(clip) = read_clipboard_text() {
                    if let Some(m) = &mut self.feedback_modal {
                        if !m.submitting {
                            match m.active_field {
                                0 => {
                                    let clean: String = clip.chars().filter(|c| !c.is_control()).collect();
                                    let rem = 100usize.saturating_sub(m.title.len());
                                    m.title.push_str(&clean.chars().take(rem).collect::<String>());
                                }
                                1 => {
                                    let clean: String = clip
                                        .chars()
                                        .filter(|c| !c.is_control() || *c == '\n')
                                        .collect();
                                    let rem = 2000usize.saturating_sub(m.description.len());
                                    m.description.push_str(&clean.chars().take(rem).collect::<String>());
                                }
                                _ => {
                                    let clean: String = clip.chars().filter(|c| !c.is_control()).collect();
                                    let rem = 48usize.saturating_sub(m.tester_name.len());
                                    m.tester_name.push_str(&clean.chars().take(rem).collect::<String>());
                                }
                            }
                        }
                    }
                }
            }
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() {
                    if let Some(m) = &mut self.feedback_modal {
                        if !m.submitting {
                            match m.active_field {
                                0 if m.title.len() < 100 => m.title.push(ch),
                                1 if m.description.len() < 2000 => m.description.push(ch),
                                2 if m.tester_name.len() < 48 => m.tester_name.push(ch),
                                _ => {}
                            }
                        }
                    }
                }
            }
            return inp;
        }

        // GitHub Launcher Update modal keyboard & wheel handling
        if let Some(um) = &mut self.update_modal {
            if is_key_pressed(KeyCode::Escape) {
                if let Some(dl) = &self.active_update_download {
                    if let Ok(mut g) = dl.lock() {
                        g.cancelled = true;
                    }
                }
                self.active_update_download = None;
                self.update_modal = None;
                return inp;
            }
            let (_, wheel_y) = mouse_wheel();
            if wheel_y.abs() > 0.01 {
                um.scroll_y = (um.scroll_y - wheel_y * 28.0).max(0.0);
            }
            while get_char_pressed().is_some() {}
            return inp;
        }

        // Profile modal keyboard handling
        if let Some(pm) = &mut self.profile_modal {
            if is_key_pressed(KeyCode::Escape) {
                self.profile_modal = None;
                return inp;
            }
            if pm.jvm_focused {
                if is_key_pressed(KeyCode::Backspace) {
                    pm.profile.custom_jvm_args.pop();
                } else if is_key_pressed(KeyCode::Enter) {
                    pm.jvm_focused = false;
                }
                while let Some(ch) = get_char_pressed() {
                    if !ch.is_control() && pm.profile.custom_jvm_args.len() < 180 {
                        pm.profile.custom_jvm_args.push(ch);
                    }
                }
            } else {
                while get_char_pressed().is_some() {}
            }
            return inp;
        }

        // Account modal keyboard handling
        if let Some(am) = &mut self.account_modal {
            if is_key_pressed(KeyCode::Escape) {
                self.account_modal = None;
                return inp;
            }
            if is_key_pressed(KeyCode::Tab) {
                am.active_field = (am.active_field + 1) % 2;
            }
            if is_key_pressed(KeyCode::Backspace) {
                if am.active_field == 0 {
                    am.client_id.pop();
                } else {
                    am.offline_name.pop();
                }
            }
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() {
                    if am.active_field == 0 && am.client_id.len() < 64 {
                        am.client_id.push(ch);
                    } else if am.active_field == 1 && am.offline_name.len() < 16 {
                        am.offline_name.push(ch);
                    }
                }
            }
            return inp;
        }

        // Entry add/edit modal text entry
        if self.modal.is_some() {
            if is_key_pressed(KeyCode::Escape) {
                self.modal = None;
                return inp;
            }
            if is_key_pressed(KeyCode::Tab) {
                if let Some(m) = &mut self.modal {
                    m.active_field = (m.active_field + 1) % 4;
                }
            }
            if is_key_pressed(KeyCode::Enter) {
                self.commit_modal();
                return inp;
            }
            if is_key_pressed(KeyCode::Backspace) {
                if let Some(m) = &mut self.modal {
                    match m.active_field {
                        0 => {
                            m.name.pop();
                        }
                        1 => {
                            m.subtitle.pop();
                        }
                        2 => {
                            m.version.pop();
                        }
                        _ => {
                            m.target.pop();
                        }
                    }
                }
            }
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() {
                    if let Some(m) = &mut self.modal {
                        let target_str = match m.active_field {
                            0 => &mut m.name,
                            1 => &mut m.subtitle,
                            2 => &mut m.version,
                            _ => &mut m.target,
                        };
                        if target_str.len() < 120 {
                            target_str.push(ch);
                        }
                    }
                }
            }
            return inp;
        }

        // Settings GitHub repository text input mode
        if self.settings_repo_focused && matches!(self.active_tab, NavTab::Settings) {
            if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Enter) {
                self.settings_repo_focused = false;
                if let Some(norm) = normalize_github_repo(&self.config.github_repo) {
                    self.config.github_repo = norm;
                }
                self.save();
            } else if is_key_pressed(KeyCode::Backspace) {
                self.config.github_repo.pop();
            }
            if is_ctrl_v_pressed() {
                if let Some(clip) = read_clipboard_text() {
                    let clean: String = clip.chars().filter(|c| !c.is_control()).collect();
                    let rem = 96usize.saturating_sub(self.config.github_repo.len());
                    self.config.github_repo.push_str(&clean.chars().take(rem).collect::<String>());
                }
            }
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() && self.config.github_repo.len() < 96 {
                    self.config.github_repo.push(ch);
                }
            }
            return inp;
        }

        // Search input mode
        if self.search_focused {
            if is_key_pressed(KeyCode::Escape) {
                self.search_focused = false;
                self.search_query.clear();
            } else if is_key_pressed(KeyCode::Enter) {
                self.search_focused = false;
            } else if is_key_pressed(KeyCode::Backspace) {
                self.search_query.pop();
            }
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() && self.search_query.len() < 48 {
                    self.search_query.push(ch);
                }
            }
            return inp;
        } else {
            while get_char_pressed().is_some() {}
        }

        // Global shortcuts
        if is_key_pressed(KeyCode::Slash) {
            self.search_focused = true;
            return inp;
        }
        if is_key_pressed(KeyCode::N) {
            self.modal = Some(EntryModal::new_add());
            return inp;
        }
        if is_key_pressed(KeyCode::L) {
            self.show_console = !self.show_console;
            return inp;
        }
        if is_key_pressed(KeyCode::U) {
            inp.trigger_update_check = true;
        }
        if is_key_pressed(KeyCode::Key1) {
            inp.switch_tab = Some(NavTab::Library);
        } else if is_key_pressed(KeyCode::Key2) {
            inp.switch_tab = Some(NavTab::Games);
        } else if is_key_pressed(KeyCode::Key3) {
            inp.switch_tab = Some(NavTab::Apps);
        } else if is_key_pressed(KeyCode::Key4) {
            inp.switch_tab = Some(NavTab::Servers);
        } else if is_key_pressed(KeyCode::Key5) {
            inp.switch_tab = Some(NavTab::Community);
        } else if is_key_pressed(KeyCode::Key6) {
            inp.switch_tab = Some(NavTab::Updates);
        } else if is_key_pressed(KeyCode::Key7) {
            inp.switch_tab = Some(NavTab::Settings);
        }

        inp.move_left = is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A);
        inp.move_right = is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D);
        inp.move_up = is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W);
        inp.move_down = is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S);
        inp.activate = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space);

        let (_, wheel_y) = mouse_wheel();
        if wheel_y.abs() > 0.01 {
            self.target_scroll_y = (self.target_scroll_y - wheel_y * 42.0).max(0.0);
        }

        if matches!(self.active_tab, NavTab::Settings) {
            let step = if is_key_pressed(KeyCode::PageDown) || is_key_pressed(KeyCode::PageUp) {
                400.0
            } else {
                60.0
            };
            if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::PageDown) {
                self.target_scroll_y += step;
            }
            if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::PageUp) {
                self.target_scroll_y = (self.target_scroll_y - step).max(0.0);
            }
        }

        inp
    }

    fn commit_modal(&mut self) {
        let Some(m) = self.modal.take() else {
            return;
        };
        let name = m.name.trim().to_string();
        if name.is_empty() {
            self.push_toast(t("error_title_required"), palette::active().destructive);
            self.modal = Some(m);
            return;
        }
        let subtitle = if m.subtitle.trim().is_empty() {
            match m.kind {
                EntryKind::Game => t("entry_custom_game").to_string(),
                EntryKind::App => t("entry_custom_app").to_string(),
                EntryKind::Server => t("entry_custom_server").to_string(),
            }
        } else {
            m.subtitle.trim().to_string()
        };
        let version = if m.version.trim().is_empty() {
            "1.0.0".to_string()
        } else {
            m.version.trim().to_string()
        };
        let target = m.target.trim().to_string();

        if let Some(idx) = m.editing_index {
            if let Some(e) = self.entries.get_mut(idx) {
                e.name = name.clone();
                e.subtitle = subtitle;
                e.kind = m.kind;
                e.version = version.clone();
                if e.latest_version.is_empty() || !e.has_update() {
                    e.latest_version = version;
                }
                if let Some(mc) = &mut e.minecraft {
                    if !target.is_empty() && (target.contains('\\') || target.contains('/')) {
                        mc.game_dir = target;
                    } else if m.kind == EntryKind::Server && !target.is_empty() {
                        e.server_address = Some(target.clone());
                        mc.quick_play_server = Some(target);
                    }
                } else if m.kind == EntryKind::Server
                    && !target.contains('\\')
                    && !target.contains('/')
                {
                    e.server_address = if target.is_empty() {
                        None
                    } else {
                        Some(target)
                    };
                } else {
                    e.launch_target = target;
                }
            }
            self.push_toast(tf("toast_saved_changes", &[&(name)]), palette::active().online);
        } else {
            let id = format!(
                "custom-{}",
                name.to_lowercase()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .collect::<String>()
            );
            let is_server_addr =
                m.kind == EntryKind::Server && !target.contains('\\') && !target.contains('/');
            let new_entry = LibraryEntry {
                id: id.clone(),
                name: name.clone(),
                subtitle,
                description:
                    t("entry_added_desc").to_string(),
                kind: m.kind,
                artwork: ArtworkTheme::Custom,
                version: version.clone(),
                latest_version: version,
                launch_target: if is_server_addr {
                    String::new()
                } else {
                    target.clone()
                },
                server_address: if is_server_addr && !target.is_empty() {
                    Some(target)
                } else {
                    None
                },
                players_online: if m.kind == EntryKind::Server {
                    Some(1)
                } else {
                    None
                },
                max_players: if m.kind == EntryKind::Server {
                    Some(20)
                } else {
                    None
                },
                changelog: t("entry_initial_changelog").into(),
                last_played: "Never".into(),
                pinned: false,
                installed: true,
                pack_manifest_url: None,
                github_release_repo: None,
                minecraft: None,
                update_progress: 0.0,
                update_phase: String::new(),
                updating: false,
                launch_timer: 0.0,
                launches_count: 0,
                latency_ms: None,
                check_failed: false,
                needs_repair: false,
            };
            self.entries.push(new_entry);
            self.selected_id = id;
            self.push_toast(tf("toast_added_library", &[&(name)]), palette::active().online);
        }
        self.save();
    }

    pub fn draw(&mut self, fonts: &Fonts, assets: &StillBellAssets, interactive: bool) {
        let sw = screen_width();
        // `inset()` is the height of our own title bar: the scene starts below it.
        let sh = screen_height() - crate::titlebar::inset();
        let (mx, mut my) = mouse_position();
        my -= crate::titlebar::inset();
        let overlay_open = self.has_any_overlay();
        let clicked = interactive && is_mouse_button_pressed(MouseButton::Left) && !overlay_open
            && !self.manual_toast_click(fonts, sw, sh - STATUS_BAR_H, mx, my);
        let overlay_clicked = interactive && is_mouse_button_pressed(MouseButton::Left);

        self.hud = HudMetrics::default();

        // 1. Tovie.it.com warm dark background + ambient glows + faint grid
        draw_tovie_background(sw, sh, self.time);

        let sidebar_w = 244.0_f32;
        let topbar_h = 66.0_f32;
        let statusbar_h = STATUS_BAR_H;

        // 2. Main content area
        let content_x = sidebar_w;
        let content_y = topbar_h;
        let content_w = (sw - sidebar_w).max(320.0);
        let content_h = (sh - topbar_h - statusbar_h).max(200.0);

        // A page draws only inside its own rectangle. Without this the scrolled
        // content painted over the top bar and showed through it.
        clip_push(content_x, content_y, content_w, content_h);
        match self.active_tab {
            NavTab::Settings => {
                self.draw_settings_view(
                    fonts, content_x, content_y, content_w, content_h, mx, my, clicked,
                );
            }
            NavTab::Updates => {
                self.draw_updates_view(
                    fonts, content_x, content_y, content_w, content_h, mx, my, clicked,
                );
            }
            NavTab::Community => {
                self.draw_community_view(
                    fonts, content_x, content_y, content_w, content_h, mx, my, clicked,
                );
            }
            _ => {
                self.draw_library_view(
                    fonts, assets, content_x, content_y, content_w, content_h, mx, my, clicked,
                );
            }
        }
        clip_pop();

        // 3. Top Header Bar
        //    It gets the room up to the window edge, so at a narrow width it can
        //    leave out buttons instead of drawing them outside the window.
        let topbar_w = (sw - sidebar_w).max(1.0);
        self.draw_topbar(fonts, sidebar_w, 0.0, topbar_w, topbar_h, mx, my, clicked);
        self.hud.topbar_drawn = true;

        // 4. Left Navigation Sidebar
        self.draw_sidebar(fonts, 0.0, 0.0, sidebar_w, sh, mx, my, clicked);
        self.hud.sidebar_drawn = true;

        // 5. Bottom Status Bar
        //    The status bar ends at the window edge too, so its texts keep their
        //    margin on a narrow window.
        self.draw_statusbar(
            fonts, sidebar_w, sh - statusbar_h, topbar_w, statusbar_h, mx, my, clicked,
        );
        self.hud.status_bar_drawn = true;

        // 6. Floating Toast
        let toast_pointer = (interactive && !self.has_any_overlay()).then_some((mx, my));
        self.draw_toast(fonts, sw, sh - statusbar_h, toast_pointer);

        // 7. Modals & Console Overlay
        if self.show_console {
            self.draw_console_overlay(fonts, sw, sh, mx, my, overlay_clicked);
        } else if self.patch_notes_modal.is_some() {
            self.draw_patch_notes_modal(fonts, sw, sh, mx, my, overlay_clicked);
        } else if self.report_modal.is_some() {
            self.draw_report_modal(fonts, sw, sh, mx, my, overlay_clicked);
        } else if self.feedback_modal.is_some() {
            self.draw_feedback_modal(fonts, sw, sh, mx, my, overlay_clicked);
        } else if self.dev_code_modal.is_some() {
            self.draw_dev_code_modal(fonts, sw, sh, mx, my, overlay_clicked);
        } else if self.update_modal.is_some() {
            self.draw_update_modal(fonts, sw, sh, mx, my, overlay_clicked);
        } else if self.profile_modal.is_some() {
            self.draw_profile_modal(fonts, assets, sw, sh, mx, my, overlay_clicked);
        } else if self.account_modal.is_some() {
            self.draw_account_modal(fonts, sw, sh, mx, my, overlay_clicked);
        } else if self.modal.is_some() {
            self.draw_modal(fonts, sw, sh, mx, my, overlay_clicked);
        }
    }

    fn draw_sidebar(
        &mut self,
        fonts: &Fonts,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(x, y, w, h, palette::active().bg2);
        draw_line(x + w, y, x + w, y + h, 1.0, palette::active().line);

        // The name and mark are in the title bar; the list fills the top instead.
        fonts.draw(t("nav_section"), x + 20.0, y + NAV_LIST_TOP - 12.0, 10.5, palette::active().faint, true);

        let pending_updates = self.pending_update_count();
        let mut ny = y + NAV_LIST_TOP;
        for tab in NavTab::ALL {
            let bx = x + 12.0;
            let bw = w - 24.0;
            let bh = 38.0;
            let active = self.active_tab == tab;
            let hovered = point_in(mx, my, bx, ny, bw, bh);

            if active {
                draw_rounded_rect(bx, ny, bw, bh, 10.0, palette::active().surface2);
                draw_rounded_rect_lines(bx, ny, bw, bh, 10.0, 1.0, palette::active().line2);
                draw_rounded_rect(bx + 2.0, ny + 8.0, 3.5, bh - 16.0, 2.0, palette::active().accent);
            } else if hovered {
                draw_rounded_rect(bx, ny, bw, bh, 10.0, with_alpha(palette::active().surface, 0.85));
            }

            draw_nav_icon(
                tab,
                bx + 18.0,
                ny + bh * 0.5,
                if active { palette::active().accent3 } else { palette::active().muted },
            );

            let text_col = if active || hovered {
                palette::active().txt
            } else {
                palette::active().muted
            };
            fonts.draw(tab.label(), bx + 36.0, ny + 24.0, 13.5, text_col, active);

            match tab {
                NavTab::Library => {
                    let cnt = format!("{}", self.entries.len());
                    let tw = fonts.measure_mono(&cnt, 11.0).width;
                    fonts.draw_mono(&cnt, bx + bw - tw - 12.0, ny + 23.0, 11.0, palette::active().faint);
                }
                NavTab::Servers => {
                    let pulse = 0.65 + 0.35 * (self.time * 2.8).sin();
                    draw_circle(
                        bx + bw - 16.0,
                        ny + bh * 0.5,
                        3.8,
                        with_alpha(palette::active().online, pulse),
                    );
                }
                NavTab::Updates if pending_updates > 0 => {
                    let badge = format!("{}", pending_updates);
                    let bw_pill = 22.0;
                    draw_rounded_rect_gradient(
                        bx + bw - bw_pill - 8.0,
                        ny + 10.0,
                        bw_pill,
                        18.0,
                        9.0,
                        palette::active().accent3,
                        palette::active().accent,
                        palette::active().accent2,
                    );
                    let tw = fonts.measure(&badge, 11.0, true).width;
                    fonts.draw(
                        &badge,
                        bx + bw - bw_pill - 8.0 + (bw_pill - tw) * 0.5,
                        ny + 22.5,
                        11.0,
                        palette::active().btn_ink,
                        true,
                    );
                }
                _ => {}
            }

            if clicked && hovered {
                self.active_tab = tab;
                self.target_scroll_y = 0.0;
                self.scroll_y = 0.0;
            }

            ny += bh + 5.0;
        }

        // Compact Minecraft Account Card above TovieIT Hub card
        let card_h = 112.0;
        let card_x = x + 14.0;
        // The cards sit above the status bar, not above the window edge: with
        // the old anchor their bottom 14 pixels were drawn into the status bar.
        let card_y = y + h - STATUS_BAR_H - card_h - 16.0;
        let card_w = w - 28.0;

        let acc_h = 60.0;
        let acc_y = card_y - acc_h - 10.0;
        // In a short window the two bottom cards would cover the navigation
        // list, so leave them out: the nav must stay readable.
        if acc_y < ny + 8.0 {
            return;
        }
        let acc_hov = point_in(mx, my, card_x, acc_y, card_w, acc_h);
        draw_rounded_rect(
            card_x,
            acc_y,
            card_w,
            acc_h,
            12.0,
            if acc_hov { palette::active().surface2 } else { palette::active().surface },
        );
        draw_rounded_rect_lines(
            card_x,
            acc_y,
            card_w,
            acc_h,
            12.0,
            1.0,
            if acc_hov { palette::active().accent } else { palette::active().line2 },
        );
        let dot_col = match self.account.mode {
            AuthMode::Microsoft if self.account.is_token_fresh() => palette::active().online,
            AuthMode::Microsoft => palette::active().accent3,
            AuthMode::Offline => palette::active().accent,
        };
        draw_circle(card_x + 15.0, acc_y + 22.0, 4.0, dot_col);
        let uname = truncate_text(fonts, &self.account.username, 13.0, true, card_w - 72.0);
        fonts.draw(&uname, card_x + 26.0, acc_y + 26.0, 13.0, palette::active().txt, true);
        let status_lbl = if self.persist_changes {
            self.account.status_badge()
        } else {
            "Direct MC 26.3".to_string()
        };
        let status_short = truncate_text(fonts, &status_lbl, 10.5, false, card_w - 28.0);
        fonts.draw(&status_short, card_x + 14.0, acc_y + 46.0, 10.5, palette::active().muted, false);
        // Right subtle "Auth" pill. Its width follows the label, so the text is
        // centred in it and keeps the same 14 pixel inset as the card lines; the
        // old 32 pixel pill let the label run 9 pixels past its right edge.
        let auth_lbl = t("sidebar_auth");
        let auth_tw = fonts.measure(auth_lbl, 9.5, true).width;
        let auth_w = (auth_tw + 12.0).round();
        let auth_x = card_x + card_w - 14.0 - auth_w;
        draw_rounded_rect(auth_x, acc_y + 11.0, auth_w, 19.0, 6.0, palette::active().bg2);
        fonts.draw(
            auth_lbl,
            auth_x + (auth_w - auth_tw) * 0.5,
            acc_y + 24.0,
            9.5,
            palette::active().accent3,
            true,
        );
        if clicked && acc_hov {
            self.open_account_modal();
        }

        // Bottom TovieIT Status Card
        draw_rounded_rect(card_x, card_y, card_w, card_h, 14.0, palette::active().surface);
        draw_rounded_rect_lines(card_x, card_y, card_w, card_h, 14.0, 1.0, palette::active().line2);

        let sess = self.runner.snapshot();
        let is_game_running = sess.as_ref().map(|s| s.running).unwrap_or(false);
        let pulse = 0.65 + 0.35 * (self.time * 2.5).sin();
        draw_circle(
            card_x + 16.0,
            card_y + 20.0,
            4.0,
            with_alpha(palette::active().online, pulse),
        );
        fonts.draw(
            if is_game_running { t("sidebar_game_active") } else { "TovieIT Hub" },
            card_x + 28.0,
            card_y + 24.0,
            13.0,
            palette::active().txt,
            true,
        );

        let has_launcher_update = self.available_release.is_some();
        let sub = if let Some(s) = sess.filter(|s| s.running) {
            format!("{} • {:02}:{:02}", s.title, s.uptime_secs / 60, s.uptime_secs % 60)
        } else if let Some(rel) = &self.available_release {
            tf("sidebar_ready", &[&(rel.tag_name)])
        } else if pending_updates > 0 {
            tf("sidebar_hub_updates", &[&(pending_updates)])
        } else if self.launcher_check_failed
            || self.entries.iter().any(|e| e.check_failed && !e.updating)
        {
            t("sidebar_check_failed").to_string()
        } else {
            t("sidebar_all_up_to_date").to_string()
        };
        let sub_trunc = truncate_text(fonts, &sub, 11.5, false, card_w - 26.0);
        fonts.draw(
            &sub_trunc,
            card_x + 14.0,
            card_y + 44.0,
            11.5,
            if has_launcher_update && !is_game_running {
                palette::active().accent3
            } else {
                palette::active().muted
            },
            false,
        );

        let btn_x = card_x + 12.0;
        let btn_y = card_y + 56.0;
        let btn_w = card_w - 24.0;
        let btn_h = 30.0;
        let btn_hov = point_in(mx, my, btn_x, btn_y, btn_w, btn_h);
        if has_launcher_update && !is_game_running {
            draw_rounded_rect_gradient(
                btn_x,
                btn_y,
                btn_w,
                btn_h,
                8.0,
                palette::active().accent3,
                palette::active().accent,
                palette::active().accent2,
            );
        } else {
            draw_rounded_rect(
                btn_x,
                btn_y,
                btn_w,
                btn_h,
                8.0,
                if btn_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                btn_x,
                btn_y,
                btn_w,
                btn_h,
                8.0,
                1.0,
                if btn_hov { palette::active().accent } else { palette::active().line2 },
            );
        }
        let check_lbl = if is_game_running {
            t("sidebar_open_console")
        } else if has_launcher_update {
            t("sidebar_update_launcher")
        } else if self.check_spin_timer > 0.0 || self.pending_update_check.is_some() {
            t("sidebar_checking")
        } else {
            t("sidebar_check_updates")
        };
        let tw = fonts.measure(check_lbl, 12.0, true).width;
        fonts.draw(
            check_lbl,
            btn_x + (btn_w - tw) * 0.5,
            btn_y + 19.5,
            12.0,
            if has_launcher_update && !is_game_running {
                palette::active().btn_ink
            } else {
                palette::active().accent3
            },
            true,
        );
        if clicked && btn_hov {
            if is_game_running {
                self.show_console = true;
            } else if let Some(rel) = self.available_release.clone() {
                self.update_modal = Some(UpdatePromptModal::new(rel));
            } else {
                self.check_for_updates();
            }
        }

        let ver_footer = tf("sidebar_version", &[&(CURRENT_VERSION)]);
        fonts.draw_mono(
            &ver_footer,
            card_x + 14.0,
            card_y + 102.0,
            10.5,
            palette::active().faint,
        );
    }

    fn draw_topbar(
        &mut self,
        fonts: &Fonts,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(x, y, w, h, with_alpha(palette::active().bg, 0.94));
        draw_line(x, y + h, x + w, y + h, 1.0, palette::active().line);

        let title = self.active_tab.label();
        fonts.draw(title, x + 26.0, y + 39.0, 21.0, palette::active().txt, true);

        let title_w = fonts.measure(title, 21.0, true).width;
        let badge = match self.active_tab {
            NavTab::Community => {
                let n = self.community.projects.len();
                if n == 1 {
                    t("topbar_partner_one").to_string()
                } else {
                    tf("topbar_partners", &[&(n)])
                }
            }
            NavTab::Settings => String::new(),
            _ => tf("topbar_items", &[&(self.filtered_indices().len())]),
        };
        let badge_w = if badge.is_empty() {
            0.0
        } else {
            fonts.measure(&badge, 11.5, false).width + 18.0
        };
        if !badge.is_empty() {
            draw_rounded_rect(x + 38.0 + title_w, y + 21.0, badge_w, 24.0, 12.0, palette::active().surface);
            draw_rounded_rect_lines(x + 38.0 + title_w, y + 21.0, badge_w, 24.0, 12.0, 1.0, palette::active().line);
            fonts.draw(&badge, x + 47.0 + title_w, y + 37.0, 11.5, palette::active().muted, false);
        }

        // Nothing may start left of the title: at a narrow width the button that
        // does not fit is left out, so it never slides outside the window.
        let controls_min = x + 38.0 + title_w + badge_w + 12.0;

        let add_w = 114.0;
        let add_h = 36.0;
        let add_x = x + w - add_w - 24.0;
        let add_y = y + (h - add_h) * 0.5;
        let add_visible = control_fits(x, w, add_w, 24.0, controls_min);
        let add_hov = add_visible && point_in(mx, my, add_x, add_y, add_w, add_h);
        if add_visible {
            draw_rounded_rect(
                add_x,
                add_y,
                add_w,
                add_h,
                10.0,
                if add_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                add_x,
                add_y,
                add_w,
                add_h,
                10.0,
                1.0,
                if add_hov { palette::active().accent } else { palette::active().line2 },
            );
            let add_lbl = t("topbar_add_app");
            let add_tw = fonts.measure(add_lbl, 13.0, true).width;
            fonts.draw(
                add_lbl,
                add_x + (add_w - add_tw) * 0.5,
                add_y + 22.5,
                13.0,
                palette::active().txt,
                true,
            );
            if clicked && add_hov {
                self.modal = Some(EntryModal::new_add());
            }
        }

        let search_w = (w * 0.25).clamp(180.0, 260.0);
        let search_h = 36.0;
        let search_x = if add_visible {
            add_x - search_w - 12.0
        } else {
            x + w - search_w - 24.0
        };
        let search_y = add_y;
        let search_visible = control_fits(x, w, search_w, 24.0, controls_min)
            && (!add_visible || search_x >= controls_min);
        let search_hov =
            search_visible && point_in(mx, my, search_x, search_y, search_w, search_h);
        if search_visible {
            draw_rounded_rect(search_x, search_y, search_w, search_h, 10.0, palette::active().surface);
            draw_rounded_rect_lines(
                search_x,
                search_y,
                search_w,
                search_h,
                10.0,
                if self.search_focused { 1.5 } else { 1.0 },
                if self.search_focused {
                    palette::active().accent
                } else if search_hov {
                    palette::active().line_strong
                } else {
                    palette::active().line2
                },
            );
            if self.search_query.is_empty() {
                fonts.draw(t("topbar_search"),
                    search_x + 14.0,
                    search_y + 22.5,
                    12.5,
                    palette::active().faint,
                    false,
                );
                draw_rounded_rect(search_x + search_w - 28.0, search_y + 9.0, 18.0, 18.0, 4.0, palette::active().surface2);
                fonts.draw_mono(t("hint_slash"), search_x + search_w - 22.0, search_y + 22.0, 11.0, palette::active().muted);
            } else {
                let caret = if self.search_focused && ((self.time * 2.0) as i32 % 2 == 0) {
                    "|"
                } else {
                    ""
                };
                let display = truncate_text(
                    fonts,
                    &format!("{}{}", self.search_query, caret),
                    12.5,
                    false,
                    search_w - 28.0,
                );
                fonts.draw(&display, search_x + 14.0, search_y + 22.5, 12.5, palette::active().txt, false);
            }
        }
        if clicked {
            self.search_focused = search_visible && search_hov;
        }
    }

    /// One-row news strip: banners scroll right to left, hover pauses them.
    fn draw_news_strip(
        &mut self,
        fonts: &Fonts,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        let lang = crate::i18n::current();
        let hovered = point_in(mx, my, x, y, w, h);
        let view_label = t("news_view");
        let title_size = 13.0f32;
        let text_size = 11.5f32;
        let icon_s = 26.0f32;
        let title_max = 280.0f32;
        let text_max = 330.0f32;

        struct Block {
            width: f32,
            title: String,
            text: String,
            title_w: f32,
            text_w: f32,
            link: String,
            accent: Color,
            icon: Option<Texture2D>,
            label_w: f32,
        }

        // Measured once per frame; the strings do not change between frames.
        let mut blocks: Vec<Block> = Vec::with_capacity(self.news_banners.len());
        for banner in &self.news_banners {
            let title = truncate_text(fonts, banner.title(&lang), title_size, true, title_max);
            let text = truncate_text(fonts, banner.text(&lang), text_size, false, text_max);
            let title_w = fonts.measure(&title, title_size, true).width;
            let text_w = fonts.measure(&text, text_size, false).width;
            let label_w = fonts.measure(view_label, 11.5, true).width;
            let icon = banner
                .icon
                .as_deref()
                .and_then(|file| self.news_icons.get(file).cloned());
            let mut width = 12.0;
            if icon.is_some() {
                width += icon_s + 10.0;
            }
            width += 12.0 + title_w + 10.0 + text_w + 12.0 + label_w + 22.0 + 18.0;
            blocks.push(Block {
                width,
                title,
                text,
                title_w,
                text_w,
                link: banner.link.clone(),
                accent: banner.accent_color().unwrap_or(palette::active().accent),
                icon,
                label_w,
            });
        }
        let total: f32 = blocks.iter().map(|block| block.width).sum();
        if total <= 1.0 {
            return;
        }

        draw_rounded_rect(x, y, w, h, 13.0, with_alpha(palette::active().surface, 0.92));
        draw_rounded_rect_lines(
            x,
            y,
            w,
            h,
            13.0,
            1.0,
            if hovered { palette::active().line2 } else { palette::active().line },
        );

        if !hovered {
            let dt = get_frame_time().clamp(0.0, 0.05);
            self.news_scroll += dt * 26.0;
        }
        let mut offset = self.news_scroll % total;
        if offset < 0.0 {
            offset += total;
        }

        // Clip the moving row to the strip so nothing leaks out of the corners.
        clip_push(x, y, w, h);

        let mut hit: Option<usize> = None;
        let mid_y = y + h * 0.5;
        // Title, line and View label share one baseline, 4 pixels below the
        // middle, as the label already had. Measured on the 1280x760 screenshot:
        // the dot and the chip centre on row 176.5, the 9 pixel caps fill
        // 172..180, so the text block centres on the same row.
        let text_y = (mid_y + 4.0).round();
        let mut base = -offset;
        while base < w {
            let mut bx = base;
            for (i, block) in blocks.iter().enumerate() {
                let left = x + bx;
                let right = left + block.width;
                if right > x - 2.0 && left < x + w + 2.0 {
                    let mut cx = left + 12.0;
                    if let Some(tex) = block.icon.as_ref() {
                        draw_rounded_rect(
                            cx,
                            mid_y - icon_s * 0.5,
                            icon_s,
                            icon_s,
                            8.0,
                            palette::active().bg2,
                        );
                        draw_texture_ex(
                            tex,
                            cx + 2.0,
                            mid_y - icon_s * 0.5 + 2.0,
                            WHITE,
                            DrawTextureParams {
                                dest_size: Some(vec2(icon_s - 4.0, icon_s - 4.0)),
                                ..Default::default()
                            },
                        );
                        cx += icon_s + 10.0;
                    }
                    draw_rounded_rect(cx, mid_y - 3.0, 6.0, 6.0, 3.0, block.accent);
                    cx += 12.0;
                    fonts.draw(&block.title, cx, text_y, title_size, palette::active().txt, true);
                    cx += block.title_w + 10.0;
                    fonts.draw(&block.text, cx, text_y, text_size, palette::active().muted, false);
                    cx += block.text_w + 12.0;

                    let chip_w = block.label_w + 22.0;
                    let chip_h = 26.0;
                    let chip_y = mid_y - chip_h * 0.5;
                    let chip_hov = hovered && point_in(mx, my, cx, chip_y, chip_w, chip_h);
                    draw_rounded_rect(
                        cx,
                        chip_y,
                        chip_w,
                        chip_h,
                        8.0,
                        with_alpha(block.accent, if chip_hov { 0.42 } else { 0.20 }),
                    );
                    draw_rounded_rect_lines(
                        cx,
                        chip_y,
                        chip_w,
                        chip_h,
                        8.0,
                        1.0,
                        with_alpha(block.accent, 0.68),
                    );
                    fonts.draw(
                        view_label,
                        cx + 11.0,
                        text_y,
                        11.5,
                        palette::active().txt,
                        true,
                    );
                    if chip_hov {
                        hit = Some(i);
                    }
                }
                bx += block.width;
            }
            base += total;
        }

        clip_pop();

        if clicked && hovered {
            if let Some(i) = hit {
                open_url(&blocks[i].link);
            }
        }
    }

    fn draw_library_view(
        &mut self,
        fonts: &Fonts,
        assets: &StillBellAssets,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        let pad = 26.0;
        let inner_x = x + pad;
        let inner_w = (w - pad * 2.0).max(260.0);
        let visible = self.filtered_indices();
        let selected_idx = self.selected_entry_index(&visible);

        let cols = if inner_w >= 800.0 { 3 } else { 2 };
        let card_gap = 14.0;
        let card_h = 168.0;
        let total_cards = visible.len() + 1;
        let rows = (total_cards + cols - 1) / cols;
        let hero_h = 204.0;
        let news_h = if self.active_tab == NavTab::Library && !self.news_banners.is_empty() {
            58.0
        } else {
            0.0
        };
        let news_gap = if news_h > 0.0 { 16.0 } else { 0.0 };
        let total_content_h =
            16.0 + news_h + news_gap + hero_h + 50.0 + rows as f32 * (card_h + card_gap) + 14.0;
        let max_scroll = (total_content_h - h).max(0.0);
        self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_scroll);
        self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);

        let mut cursor_y = y + 16.0 - self.scroll_y;

        if news_h > 0.0 {
            self.draw_news_strip(fonts, inner_x, cursor_y, inner_w, news_h, mx, my, clicked);
            cursor_y += news_h + news_gap;
        }

        if let Some(sel_idx) = selected_idx {
            self.draw_hero_card(
                fonts, assets, sel_idx, inner_x, cursor_y, inner_w, hero_h, mx, my, clicked,
            );
            self.hud.hero_drawn = true;
            cursor_y += hero_h + 16.0;
        }

        let section_title = match self.active_tab {
            NavTab::Library => t("library_title"),
            NavTab::Games => "Games",
            NavTab::Apps => "TovieIT Apps",
            NavTab::Servers => "Community Servers",
            _ => "Library",
        };
        fonts.draw(section_title, inner_x, cursor_y + 18.0, 16.0, palette::active().txt, true);

        let filters = [
            (QuickFilter::All, t("filter_all")),
            (QuickFilter::Pinned, t("filter_pinned")),
            (QuickFilter::Updates, t("filter_updates")),
        ];
        let mut fx = inner_x + fonts.measure(section_title, 16.0, true).width + 18.0;
        for (flt, lbl) in filters {
            let pw = fonts.measure(lbl, 11.5, true).width + 20.0;
            let py = cursor_y + 1.0;
            let ph = 24.0;
            let active = self.filter == flt;
            let hov = point_in(mx, my, fx, py, pw, ph);
            draw_rounded_rect(
                fx,
                py,
                pw,
                ph,
                12.0,
                if active {
                    with_alpha(palette::active().accent, 0.22)
                } else if hov {
                    palette::active().surface2
                } else {
                    palette::active().surface
                },
            );
            draw_rounded_rect_lines(
                fx,
                py,
                pw,
                ph,
                12.0,
                1.0,
                if active { palette::active().accent } else { palette::active().line },
            );
            fonts.draw(
                lbl,
                fx + 10.0,
                py + 16.0,
                11.5,
                if active { palette::active().accent3 } else { palette::active().muted },
                active,
            );
            if clicked && hov {
                self.filter = flt;
            }
            fx += pw + 8.0;
        }

        let hint = t("hint_library_nav");
        let hint_w = fonts.measure(hint, 11.5, false).width;
        if inner_w > 640.0 {
            fonts.draw(
                hint,
                inner_x + inner_w - hint_w,
                cursor_y + 16.0,
                11.5,
                palette::active().faint,
                false,
            );
        }

        cursor_y += 36.0;

        let card_w = (inner_w - card_gap * (cols as f32 - 1.0)) / cols as f32;
        let mut selected_rect = None;

        for (grid_i, &entry_idx) in visible.iter().enumerate() {
            let col = grid_i % cols;
            let row = grid_i / cols;
            let cx = inner_x + col as f32 * (card_w + card_gap);
            let cy = cursor_y + row as f32 * (card_h + card_gap);

            let is_selected = Some(entry_idx) == selected_idx;
            if is_selected {
                selected_rect = Some((cx, cy, card_w, card_h));
            }

            self.draw_library_card(
                fonts, assets, entry_idx, cx, cy, card_w, card_h, is_selected, mx, my, clicked,
            );
            self.hud.cards_drawn += 1;
        }

        if let Some((tx, ty, tw, th)) = selected_rect {
            if !self.focus_initialized {
                self.focus_x = tx;
                self.focus_y = ty;
                self.focus_w = tw;
                self.focus_h = th;
                self.focus_initialized = true;
            } else {
                let k = (get_frame_time().clamp(0.008, 0.05) * 18.0).min(1.0);
                self.focus_x += (tx - self.focus_x) * k;
                self.focus_y += (ty - self.focus_y) * k;
                self.focus_w += (tw - self.focus_w) * k;
                self.focus_h += (th - self.focus_h) * k;
            }
            draw_rounded_rect_lines(
                self.focus_x - 1.5,
                self.focus_y - 1.5,
                self.focus_w + 3.0,
                self.focus_h + 3.0,
                15.0,
                2.0,
                palette::active().accent,
            );
            self.hud.focus_rect = (self.focus_x, self.focus_y, self.focus_w, self.focus_h);
        }

        let add_i = visible.len();
        let add_col = add_i % cols;
        let add_row = add_i / cols;
        let ax = inner_x + add_col as f32 * (card_w + card_gap);
        let ay = cursor_y + add_row as f32 * (card_h + card_gap);
        let add_hov = point_in(mx, my, ax, ay, card_w, card_h);
        draw_rounded_rect(
            ax,
            ay,
            card_w,
            card_h,
            14.0,
            if add_hov {
                with_alpha(palette::active().surface2, 0.75)
            } else {
                with_alpha(palette::active().surface, 0.45)
            },
        );
        draw_rounded_rect_lines(
            ax,
            ay,
            card_w,
            card_h,
            14.0,
            1.2,
            if add_hov { palette::active().accent } else { palette::active().line2 },
        );
        let plus_cx = ax + card_w * 0.5;
        let plus_cy = ay + card_h * 0.42;
        draw_circle(plus_cx, plus_cy, 20.0, palette::active().surface2);
        draw_circle_lines(plus_cx, plus_cy, 20.0, 1.2, palette::active().line2);
        draw_line(plus_cx - 7.0, plus_cy, plus_cx + 7.0, plus_cy, 2.0, palette::active().accent3);
        draw_line(plus_cx, plus_cy - 7.0, plus_cx, plus_cy + 7.0, 2.0, palette::active().accent3);
        let lbl = t("action_add_entry");
        let tw = fonts.measure(lbl, 13.5, true).width;
        fonts.draw(lbl, ax + (card_w - tw) * 0.5, ay + card_h * 0.68, 13.5, palette::active().txt, true);
        let sub = t("action_add_entry_sub");
        let sw_txt = fonts.measure(sub, 11.5, false).width;
        fonts.draw(sub, ax + (card_w - sw_txt) * 0.5, ay + card_h * 0.79, 11.5, palette::active().muted, false);

        if clicked && add_hov {
            self.modal = Some(EntryModal::new_add());
        }
    }

    fn draw_hero_card(
        &mut self,
        fonts: &Fonts,
        assets: &StillBellAssets,
        idx: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        let entry = self.entries[idx].clone();
        let seed = idx as u32 + 1;
        let is_running = self.is_entry_running(&entry.id);
        let mig = self
            .migration_snapshot()
            .filter(|m| m.running && m.target_entry_id == entry.id);

        draw_entry_artwork(
            assets,
            entry.artwork,
            x,
            y,
            w,
            h,
            self.time,
            seed,
            true,
            self.stillbell_scene,
        );

        // Non-photo procedural entries still use the soft horizontal scrim
        if entry.artwork != ArtworkTheme::StillBell {
            let solid_w = w * 0.46;
            let fade_w = w * 0.30;
            draw_rectangle(x, y, solid_w, h, with_alpha(palette::active().surface, 0.94));
            draw_horizontal_gradient(
                x + solid_w,
                y,
                fade_w,
                h,
                with_alpha(palette::active().surface, 0.94),
                with_alpha(palette::active().surface, 0.0),
            );
        }

        mask_rounded_corners(x, y, w, h, 18.0, palette::active().bg, true);
        draw_rounded_rect_lines(x, y, w, h, 18.0, 1.2, palette::active().line2);

        let left_x = x + 24.0;
        let top_y = y + 18.0;
        let alpha = self.hero_fade;

        // Interactive 3-scene photo switcher pill in top-right corner for StillBell
        if entry.artwork == ArtworkTheme::StillBell {
            let labels = [t("scene_citadel"), t("scene_spire"), t("scene_pier")];
            let pill_w = 146.0;
            let pill_h = 22.0;
            let pill_x = x + w - pill_w - 16.0;
            let pill_y = y + 13.0;
            draw_rounded_rect(pill_x, pill_y, pill_w, pill_h, 11.0, palette::active().surface2);
            draw_rounded_rect_lines(pill_x, pill_y, pill_w, pill_h, 11.0, 1.0, palette::active().line2);
            let seg_w = (pill_w - 6.0) / 3.0;
            for (si, slbl) in labels.iter().enumerate() {
                let sx_p = pill_x + 3.0 + si as f32 * seg_w;
                let active = self.stillbell_scene == si;
                let hov = point_in(mx, my, sx_p, pill_y + 2.0, seg_w, pill_h - 4.0);
                if active {
                    draw_rounded_rect(
                        sx_p,
                        pill_y + 2.0,
                        seg_w,
                        pill_h - 4.0,
                        9.0,
                        with_alpha(palette::active().accent, 0.28),
                    );
                }
                let tw = fonts.measure(slbl, 9.5, active).width;
                fonts.draw(
                    slbl,
                    sx_p + (seg_w - tw) * 0.5,
                    pill_y + 14.5,
                    9.5,
                    if active {
                        palette::active().accent3
                    } else if hov {
                        palette::active().txt
                    } else {
                        palette::active().muted
                    },
                    active,
                );
                if clicked && hov {
                    self.stillbell_scene = si;
                }
            }
        }

        // Top badges row
        let kind_lbl = entry.kind.label();
        let kw = fonts.measure(kind_lbl, 10.5, true).width + 20.0;
        draw_rounded_rect_gradient(
            left_x,
            top_y,
            kw,
            22.0,
            11.0,
            with_alpha(palette::active().accent3, alpha),
            with_alpha(palette::active().accent, alpha),
            with_alpha(palette::active().accent2, alpha),
        );
        fonts.draw(kind_lbl, left_x + 10.0, top_y + 15.0, 10.5, palette::active().btn_ink, true);

        let mut sx = left_x + kw + 10.0;
        if let Some(mc) = &entry.minecraft {
            let loader_txt = mc.loader.short_badge();
            let lw = fonts.measure(&loader_txt, 10.5, true).width + 20.0;
            draw_rounded_rect(sx, top_y, lw, 22.0, 11.0, palette::active().surface2);
            draw_rounded_rect_lines(sx, top_y, lw, 22.0, 11.0, 1.0, palette::active().line2);
            fonts.draw(&loader_txt, sx + 10.0, top_y + 15.0, 10.5, palette::active().txt, true);
            sx += lw + 8.0;

            let (pill_txt, pill_col, pill_bg) = if is_running {
                (t("hero_running_live").to_string(), palette::active().online, palette::active().online_bg)
            } else if entry.has_update() {
                (
                    tf("hero_update_ready", &[&(entry.latest_version)]),
                    palette::active().accent3,
                    palette::active().update_bg,
                )
            } else if entry.is_stillbell() {
                if self.stillbell_has_dev_code() {
                    (t("hero_dev_unlocked").to_string(), palette::active().online, palette::active().online_bg)
                } else {
                    (t("hero_dev_required").to_string(), palette::active().accent3, palette::active().update_bg)
                }
            } else if mc.standalone_migrated && mc.auto_sync_prism {
                (t("hero_standalone_sync").to_string(), palette::active().online, palette::active().online_bg)
            } else if mc.standalone_migrated {
                (t("hero_standalone_noprism").to_string(), palette::active().online, palette::active().online_bg)
            } else if mc.auto_sync_prism {
                (t("hero_direct_autosync").to_string(), palette::active().accent3, palette::active().update_bg)
            } else {
                (t("hero_direct_java").to_string(), palette::active().accent3, palette::active().update_bg)
            };
            let pw = fonts.measure(&pill_txt, 10.0, true).width + 26.0;
            draw_rounded_rect(sx, top_y, pw, 22.0, 11.0, pill_bg);
            draw_rounded_rect_lines(sx, top_y, pw, 22.0, 11.0, 1.0, with_alpha(pill_col, 0.45));
            draw_circle(sx + 10.0, top_y + 11.0, 3.3, pill_col);
            fonts.draw(&pill_txt, sx + 19.0, top_y + 15.0, 10.0, pill_col, true);
            sx += pw + 8.0;

            if let (Some(online), Some(max_p)) = (entry.players_online, entry.max_players) {
                if max_p > 0 && sx + 150.0 < x + w - 170.0 {
                    let s_txt = tf("hero_test_server", &[&(online), &(max_p)]);
                    let sw_p = fonts.measure(&s_txt, 10.0, true).width + 24.0;
                    draw_rounded_rect(sx, top_y, sw_p, 22.0, 11.0, palette::active().online_bg);
                    draw_rounded_rect_lines(sx, top_y, sw_p, 22.0, 11.0, 1.0, with_alpha(palette::active().online, 0.45));
                    draw_circle(sx + 10.0, top_y + 11.0, 3.2, palette::active().online);
                    fonts.draw(&s_txt, sx + 18.0, top_y + 15.0, 10.0, palette::active().online, true);
                }
            }
        } else if let (Some(online), Some(max_p)) = (entry.players_online, entry.max_players) {
            let s_txt = tf("hero_online", &[&(online), &(max_p)]);
            let sw_p = fonts.measure(&s_txt, 10.5, true).width + 28.0;
            draw_rounded_rect(sx, top_y, sw_p, 22.0, 11.0, palette::active().online_bg);
            draw_rounded_rect_lines(sx, top_y, sw_p, 22.0, 11.0, 1.0, with_alpha(palette::active().online, 0.45));
            draw_circle(sx + 11.0, top_y + 11.0, 3.5, palette::active().online);
            fonts.draw(&s_txt, sx + 20.0, top_y + 15.0, 10.5, palette::active().online, true);
        } else if entry.has_update() {
            let s_txt = tf("hero_update_available", &[&(entry.latest_version)]);
            let sw_p = fonts.measure(&s_txt, 10.5, true).width + 20.0;
            draw_rounded_rect(sx, top_y, sw_p, 22.0, 11.0, palette::active().update_bg);
            draw_rounded_rect_lines(sx, top_y, sw_p, 22.0, 11.0, 1.0, with_alpha(palette::active().accent3, 0.5));
            fonts.draw(&s_txt, sx + 10.0, top_y + 15.0, 10.5, palette::active().accent3, true);
        } else if entry.check_failed {
            let s_txt = tf("hero_check_failed", &[&(entry.version)]);
            let sw_p = fonts.measure(&s_txt, 10.5, true).width + 20.0;
            draw_rounded_rect(sx, top_y, sw_p, 22.0, 11.0, palette::active().surface2);
            draw_rounded_rect_lines(sx, top_y, sw_p, 22.0, 11.0, 1.0, with_alpha(palette::active().accent3, 0.45));
            fonts.draw(&s_txt, sx + 10.0, top_y + 15.0, 10.5, palette::active().accent3, true);
        } else {
            let s_txt = tf("hero_up_to_date", &[&(entry.version)]);
            let sw_p = fonts.measure(&s_txt, 10.5, true).width + 20.0;
            draw_rounded_rect(sx, top_y, sw_p, 22.0, 11.0, palette::active().surface2);
            draw_rounded_rect_lines(sx, top_y, sw_p, 22.0, 11.0, 1.0, palette::active().line2);
            fonts.draw(&s_txt, sx + 10.0, top_y + 15.0, 10.5, palette::active().muted, true);
        }

        // Title & Subtitle (with painted StillBell emblem medallion for StillBell)
        let title_x = if entry.artwork == ArtworkTheme::StillBell {
            draw_stillbell_emblem(assets, left_x, top_y + 30.0, 44.0, alpha);
            left_x + 54.0
        } else {
            left_x
        };
        fonts.draw(
            &entry.name,
            title_x,
            top_y + 54.0,
            27.0,
            with_alpha(palette::active().txt, alpha),
            true,
        );
        fonts.draw(
            &entry.subtitle,
            title_x,
            top_y + 74.0,
            13.0,
            with_alpha(palette::active().accent, alpha),
            false,
        );

        let body_text = if entry.updating && !entry.update_phase.is_empty() {
            &entry.update_phase
        } else if self.show_changelog {
            &entry.changelog
        } else {
            &entry.description
        };
        let max_desc_w = (w * 0.56).max(280.0);
        let lines = wrap_lines(fonts, body_text, 12.5, max_desc_w, 2);
        for (i, line) in lines.iter().enumerate() {
            fonts.draw(
                line,
                left_x,
                top_y + 96.0 + i as f32 * 18.0,
                12.5,
                with_alpha(palette::active().muted, alpha),
                false,
            );
        }

        // Action Buttons Row
        let btn_y = y + h - 50.0;
        let btn_h = 36.0;
        let primary_w = 154.0;
        // The action row is a fixed set of buttons. In a narrow window they do
        // not all fit, so the last ones are left out instead of running past
        // the card edge.
        let action_right = x + w - 22.0;
        let primary_hov = point_in(mx, my, left_x, btn_y, primary_w, btn_h);

        if let Some(m) = mig {
            draw_rounded_rect(left_x, btn_y, primary_w, btn_h, 10.0, palette::active().surface2);
            let fill_w = (primary_w * m.ratio()).max(12.0);
            draw_rounded_rect_gradient(
                left_x,
                btn_y,
                fill_w,
                btn_h,
                10.0,
                palette::active().accent3,
                palette::active().accent,
                palette::active().accent2,
            );
            draw_rounded_rect_lines(left_x, btn_y, primary_w, btn_h, 10.0, 1.0, palette::active().accent);
            let pct = tf("progress_migrating", &[&((m.ratio() * 100.0) as u32)]);
            let tw = fonts.measure(&pct, 12.5, true).width;
            draw_rounded_rect(
                left_x + (primary_w - tw) * 0.5 - 7.0,
                btn_y + 5.0,
                tw + 14.0,
                btn_h - 10.0,
                6.0,
                palette::active().surface2,
            );
            fonts.draw(&pct, left_x + (primary_w - tw) * 0.5, btn_y + 23.5, 12.5, palette::active().txt, true);
        } else if entry.updating {
            draw_rounded_rect(left_x, btn_y, primary_w, btn_h, 10.0, palette::active().surface2);
            let fill_w = (primary_w * entry.update_progress).max(12.0);
            draw_rounded_rect_gradient(
                left_x,
                btn_y,
                fill_w,
                btn_h,
                10.0,
                palette::active().accent3,
                palette::active().accent,
                palette::active().accent2,
            );
            draw_rounded_rect_lines(left_x, btn_y, primary_w, btn_h, 10.0, 1.0, palette::active().accent);
            let pct = tf("progress_updating", &[&((entry.update_progress * 100.0) as u32)]);
            let tw = fonts.measure(&pct, 13.0, true).width;
            draw_rounded_rect(
                left_x + (primary_w - tw) * 0.5 - 7.0,
                btn_y + 5.0,
                tw + 14.0,
                btn_h - 10.0,
                6.0,
                palette::active().surface2,
            );
            fonts.draw(&pct, left_x + (primary_w - tw) * 0.5, btn_y + 24.0, 13.0, palette::active().txt, true);
        } else if is_running {
            draw_rounded_rect(
                left_x,
                btn_y,
                primary_w,
                btn_h,
                10.0,
                if primary_hov {
                    palette::active().destructive_bg_hover
                } else {
                    palette::active().destructive_bg
                },
            );
            draw_rounded_rect_lines(left_x, btn_y, primary_w, btn_h, 10.0, 1.2, palette::active().destructive);
            let lbl = t("action_stop_game");
            let tw = fonts.measure(lbl, 14.0, true).width;
            fonts.draw(lbl, left_x + (primary_w - tw) * 0.5, btn_y + 24.0, 14.0, palette::active().destructive, true);
            if clicked && primary_hov {
                self.trigger_primary_action(idx);
            }
        } else {
            let (c1, c2, c3) = if primary_hov {
                (
                    lerp_color(palette::active().accent3, WHITE, 0.14),
                    lerp_color(palette::active().accent, WHITE, 0.10),
                    palette::active().accent,
                )
            } else {
                (palette::active().accent3, palette::active().accent, palette::active().accent2)
            };
            draw_rounded_rect_gradient(left_x, btn_y, primary_w, btn_h, 10.0, c1, c2, c3);
            let lbl = entry.primary_action_label(false);
            let tw = fonts.measure(lbl, 14.0, true).width;
            fonts.draw(lbl, left_x + (primary_w - tw) * 0.5, btn_y + 24.0, 14.0, palette::active().btn_ink, true);
            if clicked && primary_hov {
                self.trigger_primary_action(idx);
            }
        }

        // Secondary buttons
        let mut sx_btn = left_x + primary_w + 7.0;

        if entry.is_stillbell() {
            // Patch Notes & Update Checker button (always accessible on StillBell!)
            let pn_w = 96.0;
            let pn_hov = point_in(mx, my, sx_btn, btn_y, pn_w, btn_h);
            let has_upd = entry.has_update();
            draw_rounded_rect(
                sx_btn,
                btn_y,
                pn_w,
                btn_h,
                10.0,
                if has_upd {
                    if pn_hov { with_alpha(palette::active().accent, 0.28) } else { palette::active().update_bg }
                } else if pn_hov {
                    palette::active().surface_elevated
                } else {
                    palette::active().surface2
                },
            );
            draw_rounded_rect_lines(
                sx_btn,
                btn_y,
                pn_w,
                btn_h,
                10.0,
                if has_upd { 1.3 } else { 1.0 },
                if has_upd || pn_hov { palette::active().accent3 } else { palette::active().line2 },
            );
            let pnlbl = t("action_patch_notes");
            let tw = fonts.measure(pnlbl, 12.0, true).width;
            fonts.draw(
                pnlbl,
                sx_btn + (pn_w - tw) * 0.5,
                btn_y + 23.5,
                12.0,
                if has_upd { palette::active().accent3 } else { palette::active().txt },
                true,
            );
            if clicked && pn_hov {
                self.open_patch_notes_modal(idx);
            }
            sx_btn += pn_w + 7.0;

            // Dev Code button
            let unlocked = self.stillbell_has_dev_code();
            let code_w = 88.0;
            let code_hov = point_in(mx, my, sx_btn, btn_y, code_w, btn_h);
            draw_rounded_rect(
                sx_btn,
                btn_y,
                code_w,
                btn_h,
                10.0,
                if unlocked {
                    if code_hov { palette::active().surface_elevated } else { palette::active().online_bg }
                } else if code_hov {
                    with_alpha(palette::active().accent, 0.22)
                } else {
                    palette::active().update_bg
                },
            );
            draw_rounded_rect_lines(
                sx_btn,
                btn_y,
                code_w,
                btn_h,
                10.0,
                1.2,
                if unlocked {
                    palette::active().online
                } else {
                    palette::active().accent3
                },
            );
            let clbl = if unlocked { t("badge_dev_active") } else { t("badge_dev_code") };
            let tw = fonts.measure(clbl, 12.0, true).width;
            fonts.draw(
                clbl,
                sx_btn + (code_w - tw) * 0.5,
                btn_y + 23.5,
                12.0,
                if unlocked { palette::active().online } else { palette::active().accent3 },
                true,
            );
            if clicked && code_hov {
                self.open_dev_code_modal(None);
            }
            sx_btn += code_w + 7.0;

            // Feedback -> GitHub Issues button
            let fb_w = 84.0;
            let fb_hov = point_in(mx, my, sx_btn, btn_y, fb_w, btn_h);
            draw_rounded_rect(
                sx_btn,
                btn_y,
                fb_w,
                btn_h,
                10.0,
                if fb_hov {
                    with_alpha(palette::active().accent, 0.24)
                } else {
                    palette::active().surface2
                },
            );
            draw_rounded_rect_lines(
                sx_btn,
                btn_y,
                fb_w,
                btn_h,
                10.0,
                1.2,
                if fb_hov { palette::active().accent3 } else { palette::active().accent },
            );
            let flbl = t("action_feedback");
            let tw = fonts.measure(flbl, 12.0, true).width;
            fonts.draw(
                flbl,
                sx_btn + (fb_w - tw) * 0.5,
                btn_y + 23.5,
                12.0,
                palette::active().accent3,
                true,
            );
            if clicked && fb_hov {
                self.open_feedback_modal();
            }
            sx_btn += fb_w + 7.0;
        }

        if entry.is_minecraft() {
            // Profile & Runtime button
            let prof_w = if entry.is_stillbell() { 68.0 } else { 112.0 };
            let prof_hov = point_in(mx, my, sx_btn, btn_y, prof_w, btn_h);
            draw_rounded_rect(
                sx_btn,
                btn_y,
                prof_w,
                btn_h,
                10.0,
                if prof_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                sx_btn,
                btn_y,
                prof_w,
                btn_h,
                10.0,
                1.0,
                if prof_hov { palette::active().accent } else { palette::active().line2 },
            );
            let plbl = t("action_profile");
            let tw = fonts.measure(plbl, 12.0, true).width;
            fonts.draw(plbl, sx_btn + (prof_w - tw) * 0.5, btn_y + 23.5, 12.0, palette::active().txt, true);
            if clicked && prof_hov {
                self.open_profile_modal(idx);
            }
            sx_btn += prof_w + 7.0;
        }

        // Logs / Console button; dropped when the row has no room left.
        let log_w = if entry.is_stillbell() { 54.0 } else { 82.0 };
        if entry.is_minecraft() && sx_btn + log_w <= action_right {
            let log_hov = point_in(mx, my, sx_btn, btn_y, log_w, btn_h);
            draw_rounded_rect(
                sx_btn,
                btn_y,
                log_w,
                btn_h,
                10.0,
                if log_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                sx_btn,
                btn_y,
                log_w,
                btn_h,
                10.0,
                1.0,
                if log_hov { palette::active().accent } else { palette::active().line2 },
            );
            let llbl = t("action_logs");
            let tw = fonts.measure(llbl, 12.0, false).width;
            fonts.draw(llbl, sx_btn + (log_w - tw) * 0.5, btn_y + 23.5, 12.0, palette::active().muted, false);
            if clicked && log_hov {
                self.show_console = true;
            }
            sx_btn += log_w + 7.0;
        }

        // Copy IP for Servers & StillBell Test Server
        let copy_w = if entry.is_stillbell() { 70.0 } else { 90.0 };
        if let Some(addr) = entry
            .server_address
            .as_ref()
            .filter(|_| sx_btn + copy_w <= action_right)
        {
            let copy_hov = point_in(mx, my, sx_btn, btn_y, copy_w, btn_h);
            draw_rounded_rect(
                sx_btn,
                btn_y,
                copy_w,
                btn_h,
                10.0,
                if copy_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                sx_btn,
                btn_y,
                copy_w,
                btn_h,
                10.0,
                1.0,
                if copy_hov { palette::active().accent } else { palette::active().line2 },
            );
            let clbl = t("action_copy_ip");
            let tw = fonts.measure(clbl, 12.0, true).width;
            fonts.draw(clbl, sx_btn + (copy_w - tw) * 0.5, btn_y + 23.5, 12.0, palette::active().txt, true);
            if clicked && copy_hov {
                if self.persist_changes {
                    copy_to_clipboard(addr);
                }
                self.push_toast(tf("toast_copied_ip", &[&(addr)]), palette::active().online);
            }
            sx_btn += copy_w + 7.0;
        } else if entry.server_address.is_none() {
            // Patch Notes button for Tonebox / non-server entries
            let chg_w = 104.0;
            let chg_hov = point_in(mx, my, sx_btn, btn_y, chg_w, btn_h);
            draw_rounded_rect(
                sx_btn,
                btn_y,
                chg_w,
                btn_h,
                10.0,
                if chg_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                sx_btn,
                btn_y,
                chg_w,
                btn_h,
                10.0,
                1.0,
                if chg_hov { palette::active().accent } else { palette::active().line2 },
            );
            let clbl = t("action_patch_notes");
            let tw = fonts.measure(clbl, 12.5, false).width;
            fonts.draw(clbl, sx_btn + (chg_w - tw) * 0.5, btn_y + 23.5, 12.5, palette::active().txt, false);
            if clicked && chg_hov {
                self.open_patch_notes_modal(idx);
            }
            sx_btn += chg_w + 10.0;
        }

        // Configure button (if room remains on hero row; StillBell keeps compact row so meta pill never overlaps)
        if !entry.is_stillbell() && (!entry.is_minecraft() || w > 900.0) {
            let cfg_w = 96.0;
            let cfg_hov = point_in(mx, my, sx_btn, btn_y, cfg_w, btn_h);
            draw_rounded_rect(
                sx_btn,
                btn_y,
                cfg_w,
                btn_h,
                10.0,
                if cfg_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                sx_btn,
                btn_y,
                cfg_w,
                btn_h,
                10.0,
                1.0,
                if cfg_hov { palette::active().accent } else { palette::active().line2 },
            );
            let cfglbl = t("action_configure");
            let tw = fonts.measure(cfglbl, 12.5, false).width;
            fonts.draw(cfglbl, sx_btn + (cfg_w - tw) * 0.5, btn_y + 24.0, 12.5, palette::active().muted, false);
            if clicked && cfg_hov {
                self.modal = Some(EntryModal::new_edit(idx, &self.entries[idx]));
            }
        }

        // Right-bottom meta pill (live readiness / RAM / server ping)
        let meta = if let Some(mc) = &entry.minecraft {
            if let Some(r) = self.readiness_cache.get(&entry.id) {
                if r.ready_to_launch() {
                    tf("card_mods_ram", &[&(r.active_mods), &(mc.max_ram_mb / 1024)])
                } else {
                    tf("card_mc_ram", &[&(mc.mc_version), &(mc.max_ram_mb / 1024)])
                }
            } else {
                tf("card_mc_ram_java", &[&(mc.mc_version), &(mc.max_ram_mb / 1024)])
            }
        } else if let Some(addr) = &entry.server_address {
            if let Some(ms) = entry.latency_ms {
                tf("card_players_latency", &[&(addr), &(ms)])
            } else {
                tf("card_last_played", &[&(addr), &(entry.last_played)])
            }
        } else {
            tf("card_version_last", &[&(entry.version), &(entry.last_played)])
        };
        let meta_w = fonts.measure_mono(&meta, 11.0).width;
        if w > 860.0 {
            draw_rounded_rect(
                x + w - meta_w - 34.0,
                y + h - 38.0,
                meta_w + 18.0,
                22.0,
                8.0,
                palette::active().surface2,
            );
            fonts.draw_mono(&meta, x + w - meta_w - 25.0, y + h - 23.0, 11.0, palette::active().muted);
        }
    }

    fn draw_library_card(
        &mut self,
        fonts: &Fonts,
        assets: &StillBellAssets,
        idx: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        selected: bool,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        let entry = self.entries[idx].clone();
        let is_running = self.is_entry_running(&entry.id);
        let hovered = point_in(mx, my, x, y, w, h);

        let bg = if hovered || selected {
            palette::active().surface2
        } else {
            palette::active().surface
        };
        draw_rounded_rect(x, y, w, h, 14.0, bg);

        let art_h = 76.0;
        draw_entry_artwork(
            assets,
            entry.artwork,
            x,
            y,
            w,
            art_h,
            self.time,
            idx as u32 + 3,
            false,
            self.stillbell_scene,
        );
        mask_rounded_corners(x, y, w, h, 14.0, palette::active().bg, false);

        // Top-left kind pill
        let kind_lbl = entry.kind.label();
        let kw = fonts.measure(kind_lbl, 9.5, true).width + 14.0;
        draw_rounded_rect(x + 10.0, y + 10.0, kw, 19.0, 9.5, palette::active().surface2);
        draw_rounded_rect_lines(x + 10.0, y + 10.0, kw, 19.0, 9.5, 1.0, palette::active().line2);
        fonts.draw(kind_lbl, x + 17.0, y + 23.0, 9.5, palette::active().accent3, true);

        // Top-right status pill
        match entry.status(is_running) {
            InstallStatus::Running => {
                let lbl = t("status_running_word");
                let rw = fonts.measure(lbl, 9.5, true).width + 20.0;
                draw_rounded_rect(x + w - rw - 10.0, y + 10.0, rw, 19.0, 9.5, palette::active().surface2);
                draw_circle(x + w - rw - 2.0, y + 19.5, 3.0, palette::active().online);
                fonts.draw(lbl, x + w - rw + 5.0, y + 23.0, 9.5, palette::active().online, true);
            }
            InstallStatus::NotInstalled => {
                let u_lbl = t("status_install_word");
                let uw = fonts.measure(u_lbl, 9.5, true).width + 14.0;
                draw_rounded_rect(
                    x + w - uw - 10.0,
                    y + 10.0,
                    uw,
                    19.0,
                    9.5,
                    palette::active().surface2,
                );
                draw_rounded_rect_lines(
                    x + w - uw - 10.0,
                    y + 10.0,
                    uw,
                    19.0,
                    9.5,
                    1.0,
                    palette::active().accent,
                );
                fonts.draw(u_lbl, x + w - uw - 3.0, y + 23.0, 9.5, palette::active().accent3, true);
            }
            InstallStatus::UpdateAvailable => {
                let u_lbl = t("status_update_word");
                let uw = fonts.measure(u_lbl, 9.5, true).width + 14.0;
                draw_rounded_rect_gradient(
                    x + w - uw - 10.0,
                    y + 10.0,
                    uw,
                    19.0,
                    9.5,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
                fonts.draw(u_lbl, x + w - uw - 3.0, y + 23.0, 9.5, palette::active().btn_ink, true);
            }
            InstallStatus::Updating => {
                let pct = tf("card_percent", &[&((entry.update_progress * 100.0) as u32)]);
                let uw = fonts.measure_mono(&pct, 10.0).width + 14.0;
                draw_rounded_rect(x + w - uw - 10.0, y + 10.0, uw, 19.0, 9.5, palette::active().surface2);
                fonts.draw_mono(&pct, x + w - uw - 3.0, y + 23.0, 10.0, palette::active().accent3);
            }
            _ => {
                if let Some(online) = entry.players_online {
                    let s = if entry.max_players == Some(0) {
                        "offline".to_string()
                    } else {
                        tf("card_online_count", &[&(online)])
                    };
                    let col = if entry.max_players == Some(0) {
                        palette::active().muted
                    } else {
                        palette::active().online
                    };
                    let sw_p = fonts.measure(&s, 9.5, true).width + 20.0;
                    draw_rounded_rect(x + w - sw_p - 10.0, y + 10.0, sw_p, 19.0, 9.5, palette::active().surface2);
                    draw_circle(x + w - sw_p - 2.0, y + 19.5, 3.0, col);
                    fonts.draw(&s, x + w - sw_p + 5.0, y + 23.0, 9.5, col, true);
                } else if let Some(mc) = &entry.minecraft {
                    let tag = if mc.standalone_migrated {
                        t("badge_standalone")
                    } else {
                        t("badge_direct")
                    };
                    let col = if mc.standalone_migrated {
                        palette::active().online
                    } else {
                        palette::active().accent3
                    };
                    let tw_p = fonts.measure(tag, 9.5, true).width + 14.0;
                    draw_rounded_rect(x + w - tw_p - 10.0, y + 10.0, tw_p, 19.0, 9.5, palette::active().surface2);
                    draw_rounded_rect_lines(x + w - tw_p - 10.0, y + 10.0, tw_p, 19.0, 9.5, 1.0, with_alpha(col, 0.45));
                    fonts.draw(tag, x + w - tw_p - 3.0, y + 23.0, 9.5, col, true);
                }
            }
        }

        // Body text (with miniature StillBell emblem next to title on the StillBell card)
        let bx = x + 14.0;
        let by = y + art_h + 21.0;
        let ver_str = tf("card_version", &[&(entry.version)]);
        let ver_w = fonts.measure_mono(&ver_str, 10.5).width;
        let card_title_x = if entry.artwork == ArtworkTheme::StillBell {
            draw_stillbell_emblem(assets, bx, by - 15.0, 20.0, 1.0);
            bx + 26.0
        } else {
            bx
        };
        let title_str = truncate_text(
            fonts,
            &entry.name,
            14.5,
            true,
            w - (card_title_x - x) - 20.0 - ver_w,
        );
        fonts.draw(&title_str, card_title_x, by, 14.5, palette::active().txt, true);
        fonts.draw_mono(&ver_str, x + w - ver_w - 14.0, by - 1.0, 10.5, palette::active().faint);

        let sub_str = truncate_text(fonts, &entry.subtitle, 11.5, false, w - 28.0);
        fonts.draw(&sub_str, bx, by + 19.0, 11.5, palette::active().muted, false);

        // Footer
        let foot_y = y + h - 32.0;
        if entry.updating {
            let bar_w = w - 28.0;
            draw_rounded_rect(bx, foot_y + 10.0, bar_w, 6.0, 3.0, palette::active().bg2);
            draw_rounded_rect_gradient(
                bx,
                foot_y + 10.0,
                (bar_w * entry.update_progress).max(6.0),
                6.0,
                3.0,
                palette::active().accent3,
                palette::active().accent,
                palette::active().accent2,
            );
        } else {
            let last_played = localized_state_text(&entry.last_played);
            fonts.draw(&last_played, bx, foot_y + 18.0, 11.0, palette::active().faint, false);

            let act_lbl = entry.primary_action_label(is_running);
            let act_w = fonts.measure(act_lbl, 11.5, true).width + 22.0;
            let act_x = x + w - act_w - 12.0;
            let act_y = foot_y + 1.0;
            let act_h = 24.0;
            let act_hov = point_in(mx, my, act_x, act_y, act_w, act_h);

            if is_running {
                draw_rounded_rect(act_x, act_y, act_w, act_h, 7.0, palette::active().destructive_bg);
                draw_rounded_rect_lines(act_x, act_y, act_w, act_h, 7.0, 1.0, palette::active().destructive);
                fonts.draw(act_lbl, act_x + 11.0, act_y + 16.0, 11.5, palette::active().destructive, true);
            } else if entry.has_update() || act_hov {
                draw_rounded_rect_gradient(
                    act_x,
                    act_y,
                    act_w,
                    act_h,
                    7.0,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
                fonts.draw(act_lbl, act_x + 11.0, act_y + 16.0, 11.5, palette::active().btn_ink, true);
            } else {
                draw_rounded_rect(act_x, act_y, act_w, act_h, 7.0, palette::active().surface_elevated);
                draw_rounded_rect_lines(act_x, act_y, act_w, act_h, 7.0, 1.0, palette::active().line2);
                fonts.draw(act_lbl, act_x + 11.0, act_y + 16.0, 11.5, palette::active().txt, true);
            }

            if clicked && act_hov {
                self.select_entry(idx);
                self.trigger_primary_action(idx);
                return;
            }
        }

        if !selected {
            draw_rounded_rect_lines(
                x,
                y,
                w,
                h,
                14.0,
                1.0,
                if hovered { palette::active().line_strong } else { palette::active().line },
            );
        }

        if clicked && hovered {
            self.select_entry(idx);
        }
    }

    /// Community tab: partner projects straight from `assets/community.json`, plus
    /// the SocialRejects community links. Each card links to the author's own
    /// GitHub release; the releases page is the fallback when no file matches.
    fn draw_community_view(
        &mut self,
        fonts: &Fonts,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        self.ensure_community_check();
        let os = host_os();
        let content = self.community.clone();

        let pad = 26.0;
        let ix = x + pad;
        let iw = (w - pad * 2.0).max(320.0);
        let mut cy = y + 24.0;
        let mut open_target: Option<String> = None;

        // Header: what this tab is, and which install file this PC gets
        draw_rounded_rect(ix, cy, iw, 82.0, 16.0, palette::active().surface);
        draw_rounded_rect_lines(ix, cy, iw, 82.0, 16.0, 1.0, palette::active().line2);
        fonts.draw(t("community_title"), ix + 22.0, cy + 34.0, 18.0, palette::active().txt, true);

        let platform = tf("community_downloads_for", &[&(os.label())]);
        let plat_w = fonts.measure_mono(&platform, 11.5).width + 24.0;
        let plat_x = ix + iw - plat_w - 18.0;
        let intro_w = (plat_x - (ix + 22.0) - 24.0).max(120.0);
        let intro = truncate_text(fonts, t("community_intro"), 12.5, false, intro_w);
        fonts.draw(&intro, ix + 22.0, cy + 58.0, 12.5, palette::active().muted, false);
        draw_rounded_rect(plat_x, cy + 24.0, plat_w, 26.0, 8.0, palette::active().surface2);
        draw_rounded_rect_lines(plat_x, cy + 24.0, plat_w, 26.0, 8.0, 1.0, palette::active().line2);
        fonts.draw_mono(&platform, plat_x + 12.0, cy + 41.0, 11.5, palette::active().accent3);

        self.hud.hero_drawn = true;
        cy += 106.0;

        let left_w = ((iw - 24.0) * 0.63).max(320.0);
        let right_x = ix + left_w + 24.0;
        let right_w = (iw - left_w - 24.0).max(200.0);

        let card_h = 152.0;
        let card_gap = 14.0;
        let mut py = cy;
        for project in &content.projects {
            draw_rounded_rect(ix, py, left_w, card_h, 16.0, palette::active().surface);
            draw_rounded_rect_lines(ix, py, left_w, card_h, 16.0, 1.0, palette::active().line2);

            // Author logo when the file is on disk, otherwise a neutral mark
            let logo_s = 58.0;
            let logo_x = ix + 18.0;
            let logo_y = py + 18.0;
            if let Some(tex) = self.community_logos.get(&project.id) {
                draw_rounded_rect(logo_x, logo_y, logo_s, logo_s, 14.0, palette::active().bg2);
                draw_texture_ex(
                    tex,
                    logo_x + 6.0,
                    logo_y + 6.0,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(logo_s - 12.0, logo_s - 12.0)),
                        ..Default::default()
                    },
                );
            } else {
                draw_rounded_rect(logo_x, logo_y, logo_s, logo_s, 14.0, palette::active().surface2);
                draw_rounded_rect_lines(logo_x, logo_y, logo_s, logo_s, 14.0, 1.0, palette::active().line2);
                let gx = logo_x + logo_s * 0.5;
                let gy = logo_y + logo_s * 0.5;
                draw_rectangle(gx - 13.0, gy - 4.5, 7.0, 9.0, palette::active().accent);
                draw_triangle(
                    vec2(gx - 6.0, gy - 4.5),
                    vec2(gx + 3.0, gy - 12.0),
                    vec2(gx + 3.0, gy + 12.0),
                    palette::active().accent,
                );
                draw_circle_lines(gx + 8.0, gy, 6.0, 1.4, with_alpha(palette::active().accent, 0.75));
            }

            let tx = logo_x + logo_s + 16.0;
            let by_line = tf("community_by_line", &[&(project.name), &(project.author)]);
            fonts.draw(&by_line, tx, py + 33.0, 16.0, palette::active().txt, true);

            let release: Option<CommunityRelease> =
                self.community_releases.get(&project.id).cloned();
            let version_text = match &release {
                Some(r) => match &r.version {
                    Some(v) => tf("card_version", &[&(v)]),
                    None => t("community_version").to_string(),
                },
                None => t("community_checking").to_string(),
            };
            let vw = fonts.measure_mono(&version_text, 11.5).width;
            fonts.draw_mono(
                &version_text,
                ix + left_w - vw - 18.0,
                py + 31.0,
                11.5,
                palette::active().faint,
            );

            let source = tf("community_source", &[&(project.repo_slug())]);
            let source = truncate_text(fonts, &source, 10.5, false, left_w - (tx - ix) - 24.0);
            fonts.draw(&source, tx, py + 51.0, 10.5, palette::active().faint, false);

            let summary_w = left_w - (tx - ix) - 24.0;
            let summary = project.summary_text();
            for (i, line) in wrap_lines(fonts, &summary, 12.5, summary_w, 2)
                .iter()
                .enumerate()
            {
                fonts.draw(line, tx, py + 72.0 + i as f32 * 17.0, 12.5, palette::active().muted, false);
            }

            // Buttons: the platform install file first, then repo and releases page
            let btn_y = py + card_h - 46.0;
            let btn_h = 34.0;
            let download: Option<CommunityDownload> =
                release.as_ref().and_then(|r| r.download.clone());
            let (primary_label, primary_url) = match &download {
                Some(d) => {
                    let tag = release
                        .as_ref()
                        .and_then(|r| r.version.clone())
                        .map(|v| format!(" (v{})", v))
                        .unwrap_or_default();
                    let target_label = d.label(os);
                    (
                        tf("community_get", &[&(target_label), &(tag)]),
                        d.url.clone(),
                    )
                }
                None => (
                    t("community_open_releases").to_string(),
                    project.releases_url.clone(),
                ),
            };
            let primary_w = (fonts.measure(&primary_label, 12.5, true).width + 34.0).max(170.0);
            let primary_hov = point_in(mx, my, tx, btn_y, primary_w, btn_h);
            draw_rounded_rect_gradient(
                tx,
                btn_y,
                primary_w,
                btn_h,
                9.0,
                palette::active().accent3,
                palette::active().accent,
                palette::active().accent2,
            );
            let tw = fonts.measure(&primary_label, 12.5, true).width;
            fonts.draw(
                &primary_label,
                tx + (primary_w - tw) * 0.5,
                btn_y + 21.5,
                12.5,
                palette::active().btn_ink,
                true,
            );
            if clicked && primary_hov && !primary_url.trim().is_empty() {
                open_target = Some(primary_url);
            }

            let mut bx = tx + primary_w + 10.0;
            for (label, url, width) in [
                (t("action_github"), project.repo_url.clone(), 88.0),
                (t("community_releases"), project.releases_url.clone(), 108.0),
            ] {
                let hov = point_in(mx, my, bx, btn_y, width, btn_h);
                draw_rounded_rect(
                    bx,
                    btn_y,
                    width,
                    btn_h,
                    9.0,
                    if hov {
                        palette::active().surface_elevated
                    } else {
                        palette::active().surface2
                    },
                );
                draw_rounded_rect_lines(
                    bx,
                    btn_y,
                    width,
                    btn_h,
                    9.0,
                    1.0,
                    if hov { palette::active().accent } else { palette::active().line2 },
                );
                let lw = fonts.measure(label, 12.0, true).width;
                fonts.draw(label, bx + (width - lw) * 0.5, btn_y + 21.5, 12.0, palette::active().txt, true);
                if clicked && hov && !url.trim().is_empty() {
                    open_target = Some(url);
                }
                bx += width + 8.0;
            }

            self.hud.cards_drawn += 1;
            py += card_h + card_gap;
        }

        let left_bottom = if content.projects.is_empty() {
            cy
        } else {
            py - card_gap
        };
        let note = truncate_text(fonts, t("community_note"),
            11.5,
            false,
            left_w,
        );
        fonts.draw(&note, ix, left_bottom + 24.0, 11.5, palette::active().faint, false);

        // Right: the SocialRejects community block
        let right_h = ((left_bottom - cy) + 36.0).max(240.0);
        draw_rounded_rect(right_x, cy, right_w, right_h, 16.0, palette::active().surface2);
        draw_rounded_rect_lines(right_x, cy, right_w, right_h, 16.0, 1.0, palette::active().line2);

        let rx = right_x + 20.0;
        let rw = right_w - 40.0;
        fonts.draw(
            t("community_heading"),
            rx,
            cy + 34.0,
            16.0,
            palette::active().txt,
            true,
        );
        for (i, line) in wrap_lines(fonts, t("community_body"), 12.5, rw, 4)
            .iter()
            .enumerate()
        {
            fonts.draw(line, rx, cy + 60.0 + i as f32 * 17.0, 12.5, palette::active().muted, false);
        }

        let link_h = 40.0;
        let first_y = cy + right_h - 106.0;
        let discord_hov = point_in(mx, my, rx, first_y, rw, link_h);
        draw_rounded_rect_gradient(
            rx,
            first_y,
            rw,
            link_h,
            10.0,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );
        let dl = t("community_discord");
        let dlw = fonts.measure(dl, 13.0, true).width;
        fonts.draw(dl, rx + (rw - dlw) * 0.5, first_y + 25.0, 13.0, palette::active().btn_ink, true);
        if clicked && discord_hov && !content.links.discord_url.trim().is_empty() {
            open_target = Some(content.links.discord_url.clone());
        }

        let second_y = first_y + link_h + 10.0;
        let gh_hov = point_in(mx, my, rx, second_y, rw, link_h);
        draw_rounded_rect(
            rx,
            second_y,
            rw,
            link_h,
            10.0,
            if gh_hov {
                palette::active().surface_elevated
            } else {
                palette::active().surface
            },
        );
        draw_rounded_rect_lines(
            rx,
            second_y,
            rw,
            link_h,
            10.0,
            1.0,
            if gh_hov { palette::active().accent } else { palette::active().line2 },
        );
        let gl = t("community_github");
        let glw = fonts.measure(gl, 13.0, true).width;
        fonts.draw(gl, rx + (rw - glw) * 0.5, second_y + 25.0, 13.0, palette::active().txt, true);
        if clicked && gh_hov && !content.links.github_url.trim().is_empty() {
            open_target = Some(content.links.github_url.clone());
        }

        if let Some(url) = open_target {
            open_url(&url);
        }
    }

    fn draw_updates_view(
        &mut self,
        fonts: &Fonts,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        let pad = 26.0;
        let ix = x + pad;
        let iw = (w - pad * 2.0).max(300.0);
        let mut cy = y + 24.0;

        let pending: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.has_update() || e.updating)
            .map(|(i, _)| i)
            .collect();

        draw_rounded_rect(ix, cy, iw, 82.0, 16.0, palette::active().surface);
        draw_rounded_rect_lines(ix, cy, iw, 82.0, 16.0, 1.0, palette::active().line2);

        let headline = if pending.is_empty() {
            t("updates_headline_ok")
        } else {
            t("updates_headline_available")
        };
        fonts.draw(headline, ix + 22.0, cy + 34.0, 18.0, palette::active().txt, true);
        let sub = tf("updates_pending_line", &[&(self.pending_update_count()), &(self.config.release_channel)]);
        fonts.draw(&sub, ix + 22.0, cy + 58.0, 13.0, palette::active().muted, false);

        let btn_w = 136.0;
        let btn_h = 38.0;
        let btn_x = ix + iw - btn_w - 20.0;
        let btn_y = cy + 22.0;
        let btn_hov = point_in(mx, my, btn_x, btn_y, btn_w, btn_h);
        if self.pending_update_count() > 0 {
            draw_rounded_rect_gradient(
                btn_x,
                btn_y,
                btn_w,
                btn_h,
                10.0,
                palette::active().accent3,
                palette::active().accent,
                palette::active().accent2,
            );
            let lbl = t("action_update_all");
            let tw = fonts.measure(lbl, 13.5, true).width;
            fonts.draw(lbl, btn_x + (btn_w - tw) * 0.5, btn_y + 24.0, 13.5, palette::active().btn_ink, true);
            if clicked && btn_hov {
                self.start_update_all();
            }
        } else {
            draw_rounded_rect(btn_x, btn_y, btn_w, btn_h, 10.0, palette::active().surface2);
            draw_rounded_rect_lines(btn_x, btn_y, btn_w, btn_h, 10.0, 1.0, palette::active().line2);
            let lbl = t("action_check_again");
            let tw = fonts.measure(lbl, 13.5, true).width;
            fonts.draw(lbl, btn_x + (btn_w - tw) * 0.5, btn_y + 24.0, 13.5, palette::active().txt, true);
            if clicked && btn_hov {
                self.check_for_updates();
            }
        }
        self.hud.hero_drawn = true;
        cy += 106.0;

        // If a newer launcher build was found on GitHub, show a dedicated Update Card here
        if let Some(rel) = self.available_release.clone() {
            let row_h = 84.0;
            draw_rounded_rect(ix, cy, iw, row_h, 14.0, palette::active().surface2);
            draw_rounded_rect_lines(ix, cy, iw, row_h, 14.0, 1.3, palette::active().accent);
            fonts.draw(
                "TovieIT | Social Rejects Launcher",
                ix + 20.0,
                cy + 30.0,
                16.0,
                palette::active().txt,
                true,
            );
            let ver = tf("updates_jump_github", &[&(CURRENT_VERSION), &(rel.version)]);
            fonts.draw_mono(
                &ver,
                ix + 20.0 + fonts.measure("TovieIT | Social Rejects Launcher", 16.0, true).width + 14.0,
                cy + 29.0,
                11.5,
                palette::active().accent3,
            );
            let summary = truncate_text(fonts, &rel.title, 12.5, false, iw - 230.0);
            fonts.draw(&summary, ix + 20.0, cy + 54.0, 12.5, palette::active().muted, false);

            let act_w = 156.0;
            let act_h = 34.0;
            let act_x = ix + iw - act_w - 18.0;
            let act_y = cy + 25.0;
            let act_hov = point_in(mx, my, act_x, act_y, act_w, act_h);
            draw_rounded_rect_gradient(
                act_x,
                act_y,
                act_w,
                act_h,
                9.0,
                palette::active().accent3,
                palette::active().accent,
                palette::active().accent2,
            );
            let lbl = t("action_view_changelog");
            let tw = fonts.measure(lbl, 12.5, true).width;
            fonts.draw(lbl, act_x + (act_w - tw) * 0.5, act_y + 21.5, 12.5, palette::active().btn_ink, true);
            if clicked && act_hov {
                self.update_modal = Some(UpdatePromptModal::new(rel));
            }
            cy += row_h + 14.0;
        }

        for idx in pending {
            let e = self.entries[idx].clone();
            let row_h = 86.0;
            draw_rounded_rect(ix, cy, iw, row_h, 14.0, palette::active().surface);
            draw_rounded_rect_lines(ix, cy, iw, row_h, 14.0, 1.0, palette::active().line2);

            fonts.draw(&e.name, ix + 20.0, cy + 30.0, 16.0, palette::active().txt, true);
            let ver = tf("updates_jump", &[&(e.version), &(e.latest_version)]);
            fonts.draw_mono(
                &ver,
                ix + 20.0 + fonts.measure(&e.name, 16.0, true).width + 14.0,
                cy + 29.0,
                12.0,
                palette::active().accent3,
            );

            let first_line = e
                .changelog
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or(&e.changelog)
                .trim_start_matches('#')
                .trim();
            let notes = truncate_text(fonts, first_line, 12.5, false, iw - 340.0);
            fonts.draw(&notes, ix + 20.0, cy + 54.0, 12.5, palette::active().muted, false);

            let act_w = 132.0;
            let act_h = 34.0;
            let act_x = ix + iw - act_w - 18.0;
            let act_y = cy + 26.0;
            let act_hov = point_in(mx, my, act_x, act_y, act_w, act_h);

            let pn_w = 104.0;
            let pn_x = act_x - pn_w - 10.0;
            let pn_hov = point_in(mx, my, pn_x, act_y, pn_w, act_h);
            draw_rounded_rect(
                pn_x,
                act_y,
                pn_w,
                act_h,
                9.0,
                if pn_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                pn_x,
                act_y,
                pn_w,
                act_h,
                9.0,
                1.0,
                if pn_hov { palette::active().accent } else { palette::active().line2 },
            );
            let pnlbl = t("action_patch_notes");
            let pntw = fonts.measure(pnlbl, 12.0, true).width;
            fonts.draw(pnlbl, pn_x + (pn_w - pntw) * 0.5, act_y + 21.5, 12.0, palette::active().txt, true);
            if clicked && pn_hov {
                self.open_patch_notes_modal(idx);
            }

            if e.updating {
                draw_rounded_rect(act_x, act_y, act_w, act_h, 9.0, palette::active().surface2);
                draw_rounded_rect_gradient(
                    act_x,
                    act_y,
                    (act_w * e.update_progress).max(10.0),
                    act_h,
                    9.0,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
                let pct = tf("card_percent", &[&((e.update_progress * 100.0) as u32)]);
                let tw = fonts.measure(&pct, 12.0, true).width;
                draw_rounded_rect(
                    act_x + (act_w - tw) * 0.5 - 7.0,
                    act_y + 5.0,
                    tw + 14.0,
                    act_h - 10.0,
                    6.0,
                    palette::active().surface2,
                );
                fonts.draw(&pct, act_x + (act_w - tw) * 0.5, act_y + 21.0, 12.0, palette::active().txt, true);
            } else {
                draw_rounded_rect_gradient(
                    act_x,
                    act_y,
                    act_w,
                    act_h,
                    9.0,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
                let lbl = t("action_update_now");
                let tw = fonts.measure(lbl, 12.5, true).width;
                fonts.draw(lbl, act_x + (act_w - tw) * 0.5, act_y + 21.5, 12.5, palette::active().btn_ink, true);
                if clicked && act_hov {
                    self.trigger_primary_action(idx);
                }
            }
            self.hud.cards_drawn += 1;
            cy += row_h + 12.0;
        }

        cy += 8.0;
        fonts.draw(t("updates_up_to_date"), ix, cy + 16.0, 14.5, palette::active().muted, true);
        cy += 28.0;
        let up_to_date_indices: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.has_update() && !e.updating)
            .map(|(i, _)| i)
            .collect();
        for idx in up_to_date_indices {
            let entry = self.entries[idx].clone();
            let row_h = 46.0;
            draw_rounded_rect(ix, cy, iw, row_h, 10.0, with_alpha(palette::active().surface, 0.72));
            draw_rounded_rect_lines(ix, cy, iw, row_h, 10.0, 1.0, palette::active().line);
            draw_circle(ix + 18.0, cy + row_h * 0.5, 4.0, palette::active().online);
            fonts.draw(&entry.name, ix + 32.0, cy + 28.0, 14.0, palette::active().txt, true);

            let pn_w = 96.0;
            let pn_x = ix + iw - pn_w - 14.0;
            let pn_y = cy + 9.0;
            let pn_hov = point_in(mx, my, pn_x, pn_y, pn_w, 28.0);
            draw_rounded_rect(
                pn_x,
                pn_y,
                pn_w,
                28.0,
                8.0,
                if pn_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                pn_x,
                pn_y,
                pn_w,
                28.0,
                8.0,
                1.0,
                if pn_hov { palette::active().accent } else { palette::active().line2 },
            );
            let pnlbl = t("action_patch_notes");
            let pntw = fonts.measure(pnlbl, 11.5, false).width;
            fonts.draw(pnlbl, pn_x + (pn_w - pntw) * 0.5, pn_y + 18.5, 11.5, palette::active().txt, false);
            if clicked && pn_hov {
                self.open_patch_notes_modal(idx);
            }

            let v = tf("updates_current", &[&(entry.version)]);
            let vw = fonts.measure_mono(&v, 11.5).width;
            fonts.draw_mono(&v, pn_x - vw - 14.0, cy + 28.0, 11.5, palette::active().faint);
            self.hud.cards_drawn += 1;
            cy += row_h + 8.0;
        }
    }

    fn draw_settings_view(
        &mut self,
        fonts: &Fonts,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        let pad = 26.0;
        let ix = x + pad;
        let iw = (w - pad * 2.0).max(320.0);

        let prism_importable: Vec<DiscoveredPrismInstance> = self
            .discovered_prism
            .iter()
            .filter(|inst| {
                inst.folder_name != "Aetherfall Combat Testbuild 26.3"
                    && !self.entries.iter().any(|e| {
                        e.minecraft
                            .as_ref()
                            .and_then(|m| m.source_prism_instance.as_deref())
                            == Some(inst.folder_name.as_str())
                    })
            })
            .take(4)
            .cloned()
            .collect();

        let prism_card_h = 160.0 + prism_importable.len() as f32 * 40.0;
        let updater_card_h = 166.0;
        let prefs_card_h = 216.0;
        let lang_card_h = 122.0;
        let theme_card_h = 204.0;
        let report_card_h = 100.0;
        let storage_card_h = 74.0;
        let gap = 18.0;
        let total_h = 20.0
            + prism_card_h
            + gap
            + updater_card_h
            + gap
            + prefs_card_h
            + gap
            + lang_card_h
            + gap
            + theme_card_h
            + gap
            + report_card_h
            + gap
            + storage_card_h
            + 24.0;
        let max_scroll = (total_h - h).max(0.0);
        self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_scroll);
        self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);

        let mut cy = y + 20.0 - self.scroll_y;

        // Card 0: PrismLauncher Auto-Sync, Independence & Profile Importer
        draw_rounded_rect(ix, cy, iw, prism_card_h, 16.0, palette::active().surface);
        draw_rounded_rect_lines(ix, cy, iw, prism_card_h, 16.0, 1.0, palette::active().line2);
        fonts.draw(t("settings_prism_title"),
            ix + 22.0,
            cy + 32.0,
            17.0,
            palette::active().txt,
            true,
        );

        let stillbell_idx = self.entries.iter().position(|e| e.id == "stillbell");
        let is_sb_standalone = stillbell_idx
            .and_then(|i| self.entries[i].minecraft.as_ref())
            .map(|m| m.standalone_migrated)
            .unwrap_or(false);

        let sb_desc = if let Some(note) = &self.last_prism_sync_note {
            note.as_str()
        } else if is_sb_standalone {
            t("prism_desc_standalone")
        } else {
            t("prism_desc_direct")
        };
        let sb_desc_t = truncate_text(fonts, sb_desc, 12.0, false, iw - 240.0);
        fonts.draw(&sb_desc_t, ix + 22.0, cy + 54.0, 12.0, palette::active().muted, false);

        // Auto-sync Prism toggle row inside Card 0
        let as_y = cy + 72.0;
        fonts.draw(t("settings_prism_auto"),
            ix + 22.0,
            as_y + 18.0,
            13.0,
            palette::active().txt,
            false,
        );
        if draw_toggle(ix + iw - 70.0, as_y + 4.0, self.config.auto_sync_prism, mx, my, clicked) {
            self.config.auto_sync_prism = !self.config.auto_sync_prism;
            self.save();
        }
        let sync_now_x = ix + iw - 196.0;
        let sync_hov = point_in(mx, my, sync_now_x, as_y + 2.0, 114.0, 28.0);
        draw_rounded_rect(
            sync_now_x,
            as_y + 2.0,
            114.0,
            28.0,
            8.0,
            if sync_hov { palette::active().surface_elevated } else { palette::active().surface2 },
        );
        draw_rounded_rect_lines(
            sync_now_x,
            as_y + 2.0,
            114.0,
            28.0,
            8.0,
            1.0,
            if sync_hov { palette::active().accent } else { palette::active().line2 },
        );
        let sn_lbl = if self.pending_prism_sync.is_some() {
            t("prism_syncing")
        } else {
            t("prism_sync_now")
        };
        let sn_tw = fonts.measure(sn_lbl, 11.5, true).width;
        fonts.draw(sn_lbl, sync_now_x + (114.0 - sn_tw) * 0.5, as_y + 20.0, 11.5, palette::active().accent3, true);
        if clicked && sync_hov {
            if let Some(i) = stillbell_idx {
                self.trigger_prism_sync(i, false, false);
            }
        }

        // Make Standalone button or progress bar
        let mig_snap = self.migration_snapshot();
        let mbtn_w = 188.0;
        let mbtn_h = 34.0;
        let mbtn_x = ix + iw - mbtn_w - 20.0;
        let mbtn_y = cy + 20.0;
        let mbtn_hov = point_in(mx, my, mbtn_x, mbtn_y, mbtn_w, mbtn_h);

        if let Some(m) = mig_snap.filter(|m| m.running) {
            draw_rounded_rect(mbtn_x, mbtn_y, mbtn_w, mbtn_h, 9.0, palette::active().surface2);
            draw_rounded_rect_gradient(
                mbtn_x,
                mbtn_y,
                (mbtn_w * m.ratio()).max(12.0),
                mbtn_h,
                9.0,
                palette::active().accent3,
                palette::active().accent,
                palette::active().accent2,
            );
            let lbl = tf("progress_copying", &[&((m.ratio() * 100.0) as u32)]);
            let tw = fonts.measure(&lbl, 12.0, true).width;
            draw_rounded_rect(
                mbtn_x + (mbtn_w - tw) * 0.5 - 7.0,
                mbtn_y + 5.0,
                tw + 14.0,
                mbtn_h - 10.0,
                6.0,
                palette::active().surface2,
            );
            fonts.draw(&lbl, mbtn_x + (mbtn_w - tw) * 0.5, mbtn_y + 21.5, 12.0, palette::active().txt, true);
        } else {
            if is_sb_standalone {
                draw_rounded_rect(mbtn_x, mbtn_y, mbtn_w, mbtn_h, 9.0, palette::active().online_bg);
                draw_rounded_rect_lines(mbtn_x, mbtn_y, mbtn_w, mbtn_h, 9.0, 1.0, palette::active().online);
                let lbl = t("action_re_sync");
                let tw = fonts.measure(lbl, 12.5, true).width;
                fonts.draw(lbl, mbtn_x + (mbtn_w - tw) * 0.5, mbtn_y + 21.5, 12.5, palette::active().online, true);
            } else {
                draw_rounded_rect_gradient(
                    mbtn_x,
                    mbtn_y,
                    mbtn_w,
                    mbtn_h,
                    9.0,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
                let lbl = t("action_make_standalone");
                let tw = fonts.measure(lbl, 12.5, true).width;
                fonts.draw(lbl, mbtn_x + (mbtn_w - tw) * 0.5, mbtn_y + 21.5, 12.5, palette::active().btn_ink, true);
            }
            if clicked && mbtn_hov {
                if let Some(i) = stillbell_idx {
                    self.trigger_standalone_migration(i);
                }
            }
        }

        // Importable Prism Profiles list
        let mut py = cy + 120.0;
        draw_line(ix + 22.0, py - 8.0, ix + iw - 22.0, py - 8.0, 1.0, palette::active().line);
        if prism_importable.is_empty() {
            fonts.draw(t("settings_prism_none"),
                ix + 22.0,
                py + 16.0,
                12.0,
                palette::active().faint,
                false,
            );
        } else {
            fonts.draw(t("settings_prism_detected"),
                ix + 22.0,
                py + 14.0,
                12.0,
                palette::active().accent,
                true,
            );
            py += 26.0;
            let mut to_import: Option<DiscoveredPrismInstance> = None;
            for inst in &prism_importable {
                draw_rounded_rect(ix + 22.0, py, iw - 44.0, 32.0, 8.0, palette::active().bg2);
                fonts.draw(&inst.display_name, ix + 34.0, py + 21.0, 12.5, palette::active().txt, true);
                let info = format!(
                    "MC {} • {} • {} mods",
                    inst.profile.mc_version,
                    inst.profile.loader.short_badge(),
                    inst.active_mods
                );
                fonts.draw_mono(&info, ix + 270.0, py + 20.5, 10.5, palette::active().muted);

                let imp_x = ix + iw - 108.0;
                let imp_hov = point_in(mx, my, imp_x, py + 4.0, 76.0, 24.0);
                draw_rounded_rect(
                    imp_x,
                    py + 4.0,
                    76.0,
                    24.0,
                    6.0,
                    if imp_hov { palette::active().surface_elevated } else { palette::active().surface2 },
                );
                draw_rounded_rect_lines(
                    imp_x,
                    py + 4.0,
                    76.0,
                    24.0,
                    6.0,
                    1.0,
                    if imp_hov { palette::active().accent } else { palette::active().line2 },
                );
                fonts.draw(t("action_import"), imp_x + 12.0, py + 19.5, 11.0, palette::active().accent3, true);
                if clicked && imp_hov {
                    to_import = Some(inst.clone());
                }
                py += 38.0;
            }
            if let Some(inst) = to_import {
                self.import_prism_instance_entry(&inst);
            }
        }

        cy += prism_card_h + 18.0;

        // Card 1: GitHub Self-Updater
        draw_rounded_rect(ix, cy, iw, updater_card_h, 16.0, palette::active().surface);
        draw_rounded_rect_lines(ix, cy, iw, updater_card_h, 16.0, 1.0, palette::active().line2);
        fonts.draw(t("settings_github_title"),
            ix + 22.0,
            cy + 32.0,
            17.0,
            palette::active().txt,
            true,
        );
        let ver_badge = tf("updater_installed", &[&(CURRENT_VERSION)]);
        let vb_w = fonts.measure_mono(&ver_badge, 10.5).width + 16.0;
        let vb_x = ix + 22.0 + fonts.measure(t("settings_github_title"), 17.0, true).width + 12.0;
        draw_rounded_rect(vb_x, cy + 16.0, vb_w, 20.0, 10.0, palette::active().surface2);
        draw_rounded_rect_lines(vb_x, cy + 16.0, vb_w, 20.0, 10.0, 1.0, palette::active().line2);
        fonts.draw_mono(&ver_badge, vb_x + 8.0, cy + 30.0, 10.5, palette::active().accent3);

        let up_sub = truncate_text(fonts, &self.launcher_update_status, 12.0, false, iw - 280.0);
        fonts.draw(&up_sub, ix + 22.0, cy + 54.0, 12.0, palette::active().muted, false);

        // Top-right Check GitHub Now button
        let chk_w = 148.0;
        let chk_h = 32.0;
        let chk_x = ix + iw - chk_w - 20.0;
        let chk_y = cy + 18.0;
        let chk_hov = point_in(mx, my, chk_x, chk_y, chk_w, chk_h);
        draw_rounded_rect_gradient(
            chk_x,
            chk_y,
            chk_w,
            chk_h,
            9.0,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );
        let chk_lbl = if self.pending_update_check.is_some() {
            t("updater_checking")
        } else {
            t("updater_check_now")
        };
        let chk_tw = fonts.measure(chk_lbl, 12.0, true).width;
        fonts.draw(
            chk_lbl,
            chk_x + (chk_w - chk_tw) * 0.5,
            chk_y + 20.5,
            12.0,
            palette::active().btn_ink,
            true,
        );
        if clicked && chk_hov {
            self.trigger_launcher_update_check(true);
        }

        // Secondary Preview / View Release button next to Check Now
        let prev_w = 118.0;
        let prev_x = chk_x - prev_w - 10.0;
        let prev_hov = point_in(mx, my, prev_x, chk_y, prev_w, chk_h);
        draw_rounded_rect(
            prev_x,
            chk_y,
            prev_w,
            chk_h,
            9.0,
            if prev_hov { palette::active().surface_elevated } else { palette::active().surface2 },
        );
        draw_rounded_rect_lines(
            prev_x,
            chk_y,
            prev_w,
            chk_h,
            9.0,
            1.0,
            if prev_hov { palette::active().accent } else { palette::active().line2 },
        );
        let prev_lbl = if self.available_release.is_some() {
            t("updater_view_update")
        } else {
            t("updater_preview")
        };
        let prev_tw = fonts.measure(prev_lbl, 11.5, true).width;
        fonts.draw(
            prev_lbl,
            prev_x + (prev_w - prev_tw) * 0.5,
            chk_y + 20.5,
            11.5,
            palette::active().txt,
            true,
        );
        if clicked && prev_hov {
            if let Some(rel) = self.available_release.clone() {
                self.update_modal = Some(UpdatePromptModal::new(rel));
            } else {
                self.open_preview_update_modal();
            }
        }

        // Editable GitHub Repository input
        let repo_lbl_y = cy + 84.0;
        fonts.draw(t("settings_github_repo"),
            ix + 22.0,
            repo_lbl_y,
            12.0,
            palette::active().muted,
            false,
        );
        let rbox_y = repo_lbl_y + 10.0;
        let rbox_w = iw - 44.0;
        let rbox_h = 34.0;
        let rbox_hov = point_in(mx, my, ix + 22.0, rbox_y, rbox_w, rbox_h);
        draw_rounded_rect(ix + 22.0, rbox_y, rbox_w, rbox_h, 9.0, palette::active().bg2);
        draw_rounded_rect_lines(
            ix + 22.0,
            rbox_y,
            rbox_w,
            rbox_h,
            9.0,
            if self.settings_repo_focused { 1.5 } else { 1.0 },
            if self.settings_repo_focused {
                palette::active().accent
            } else if rbox_hov {
                palette::active().line_strong
            } else {
                palette::active().line2
            },
        );
        let r_caret = if self.settings_repo_focused && ((self.time * 2.2) as i32 % 2 == 0) {
            "|"
        } else {
            ""
        };
        let repo_disp = if self.config.github_repo.is_empty() && !self.settings_repo_focused {
            "owner/repo (e.g. GekkeTovie/tovieit-social-rejects-launcher)".to_string()
        } else {
            truncate_text(
                fonts,
                &format!("{}{}", self.config.github_repo, r_caret),
                12.5,
                false,
                rbox_w - 24.0,
            )
        };
        fonts.draw(
            &repo_disp,
            ix + 34.0,
            rbox_y + 22.0,
            12.5,
            if self.config.github_repo.is_empty() && !self.settings_repo_focused {
                palette::active().faint
            } else {
                palette::active().txt
            },
            false,
        );
        if clicked {
            if rbox_hov {
                self.settings_repo_focused = true;
            } else if self.settings_repo_focused {
                self.settings_repo_focused = false;
                if let Some(norm) = normalize_github_repo(&self.config.github_repo) {
                    self.config.github_repo = norm;
                }
                self.save();
            }
        }
        fonts.draw(t("settings_github_tip"),
            ix + 22.0,
            rbox_y + 52.0,
            11.0,
            palette::active().faint,
            false,
        );

        cy += updater_card_h + 18.0;

        // Card: Report a problem (GitHub issue with the launcher data)
        draw_rounded_rect(ix, cy, iw, report_card_h, 16.0, palette::active().surface);
        draw_rounded_rect_lines(ix, cy, iw, report_card_h, 16.0, 1.0, palette::active().line2);
        fonts.draw(t("report_card_title"), ix + 22.0, cy + 30.0, 17.0, palette::active().txt, true);
        let rep_btn_w = 172.0;
        let rep_btn_h = 34.0;
        let rep_btn_x = ix + iw - rep_btn_w - 20.0;
        let rep_btn_y = cy + 20.0;
        let rep_btn_hov = point_in(mx, my, rep_btn_x, rep_btn_y, rep_btn_w, rep_btn_h);
        let rep_desc = truncate_text(fonts, t("report_card_desc"), 12.0, false, iw - 250.0);
        fonts.draw(&rep_desc, ix + 22.0, cy + 52.0, 12.0, palette::active().muted, false);
        let rep_note = truncate_text(fonts, t("report_not_included"), 11.0, false, iw - 250.0);
        fonts.draw(&rep_note, ix + 22.0, cy + 74.0, 11.0, palette::active().faint, false);
        draw_rounded_rect_gradient(
            rep_btn_x,
            rep_btn_y,
            rep_btn_w,
            rep_btn_h,
            9.0,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );
        let rep_lbl = t("report_open_btn");
        let rep_tw = fonts.measure(rep_lbl, 12.5, true).width;
        fonts.draw(
            rep_lbl,
            rep_btn_x + (rep_btn_w - rep_tw) * 0.5,
            rep_btn_y + 21.5,
            12.5,
            palette::active().btn_ink,
            true,
        );
        if clicked && rep_btn_hov {
            self.open_report_modal();
        }

        cy += report_card_h + 18.0;

        // Card 2: Launcher Preferences
        let card1_h = prefs_card_h;
        draw_rounded_rect(ix, cy, iw, card1_h, 16.0, palette::active().surface);
        draw_rounded_rect_lines(ix, cy, iw, card1_h, 16.0, 1.0, palette::active().line2);
        fonts.draw(t("settings_title"), ix + 22.0, cy + 32.0, 17.0, palette::active().txt, true);

        let t1_y = cy + 56.0;
        fonts.draw(t("settings_updates_title"), ix + 22.0, t1_y + 18.0, 14.0, palette::active().txt, false);
        fonts.draw(t("settings_updates_desc"), ix + 22.0, t1_y + 36.0, 12.0, palette::active().muted, false);
        if draw_toggle(ix + iw - 70.0, t1_y + 10.0, self.config.auto_check_updates, mx, my, clicked) {
            self.config.auto_check_updates = !self.config.auto_check_updates;
            self.save();
        }

        draw_line(ix + 22.0, t1_y + 52.0, ix + iw - 22.0, t1_y + 52.0, 1.0, palette::active().line);

        let t2_y = t1_y + 62.0;
        fonts.draw(t("settings_minimize_title"), ix + 22.0, t2_y + 18.0, 14.0, palette::active().txt, false);
        fonts.draw(t("settings_minimize_desc"), ix + 22.0, t2_y + 36.0, 12.0, palette::active().muted, false);
        if draw_toggle(ix + iw - 70.0, t2_y + 10.0, self.config.minimize_on_launch, mx, my, clicked) {
            self.config.minimize_on_launch = !self.config.minimize_on_launch;
            self.save();
        }

        draw_line(ix + 22.0, t2_y + 52.0, ix + iw - 22.0, t2_y + 52.0, 1.0, palette::active().line);

        let t3_y = t2_y + 62.0;
        fonts.draw(t("settings_channel"), ix + 22.0, t3_y + 18.0, 14.0, palette::active().txt, false);
        let ch_btn_x = ix + iw - 144.0;
        let ch_hov = point_in(mx, my, ch_btn_x, t3_y, 122.0, 30.0);
        draw_rounded_rect(ch_btn_x, t3_y, 122.0, 30.0, 8.0, palette::active().surface2);
        draw_rounded_rect_lines(ch_btn_x, t3_y, 122.0, 30.0, 8.0, 1.0, if ch_hov { palette::active().accent } else { palette::active().line2 });
        let ch_lbl = tf("updates_channel", &[&(self.config.release_channel)]);
        let tw = fonts.measure(&ch_lbl, 12.0, true).width;
        fonts.draw(&ch_lbl, ch_btn_x + (122.0 - tw) * 0.5, t3_y + 19.5, 12.0, palette::active().accent3, true);
        if clicked && ch_hov {
            self.config.release_channel = if self.config.release_channel == "Stable" {
                "Beta".to_string()
            } else {
                "Stable".to_string()
            };
            self.save();
        }

        cy += card1_h + 18.0;

        // Language card: the languages come from the files in assets/i18n
        draw_rounded_rect(ix, cy, iw, lang_card_h, 16.0, palette::active().surface);
        draw_rounded_rect_lines(ix, cy, iw, lang_card_h, 16.0, 1.0, palette::active().line2);
        fonts.draw(t("settings_language_title"), ix + 22.0, cy + 32.0, 17.0, palette::active().txt, true);
        fonts.draw(t("settings_language_desc"), ix + 22.0, cy + 54.0, 12.0, palette::active().muted, false);

        let mut language_options: Vec<(String, String)> = vec![(
            crate::i18n::SYSTEM_LANGUAGE.to_string(),
            t("settings_language_system").to_string(),
        )];
        language_options.extend(crate::i18n::languages());

        let mut picked_language: Option<(String, String)> = None;
        let mut lang_x = ix + 22.0;
        let lang_y = cy + 74.0;
        for (code, label) in &language_options {
            let chip_w = fonts.measure(label, 12.5, true).width + 30.0;
            let selected = if code == crate::i18n::SYSTEM_LANGUAGE {
                self.config
                    .language
                    .eq_ignore_ascii_case(crate::i18n::SYSTEM_LANGUAGE)
            } else {
                crate::i18n::current() == *code
            };
            let chip_hov = point_in(mx, my, lang_x, lang_y, chip_w, 32.0);
            if selected {
                draw_rounded_rect_gradient(
                    lang_x,
                    lang_y,
                    chip_w,
                    32.0,
                    9.0,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
            } else {
                draw_rounded_rect(lang_x, lang_y, chip_w, 32.0, 9.0, palette::active().surface2);
                draw_rounded_rect_lines(
                    lang_x,
                    lang_y,
                    chip_w,
                    32.0,
                    9.0,
                    1.0,
                    if chip_hov { palette::active().accent } else { palette::active().line2 },
                );
            }
            let tw = fonts.measure(label, 12.5, true).width;
            fonts.draw(
                label,
                lang_x + (chip_w - tw) * 0.5,
                lang_y + 21.0,
                12.5,
                if selected {
                    palette::active().btn_ink
                } else {
                    palette::active().txt
                },
                true,
            );
            if clicked && chip_hov && !selected {
                picked_language = Some((code.clone(), label.clone()));
            }
            lang_x += chip_w + 10.0;
        }
        if let Some((code, label)) = picked_language {
            self.config.language = code;
            crate::i18n::set_language(&crate::i18n::resolve(&self.config.language));
            self.refresh_language_texts();
            self.save();
            self.push_toast(tf("toast_language_changed", &[&(label)]), palette::active().online);
        }

        cy += lang_card_h + 18.0;

        // Card: Appearance (theme switch + active palette tokens)
        let card2_h = theme_card_h;
        draw_rounded_rect(ix, cy, iw, card2_h, 16.0, palette::active().surface);
        draw_rounded_rect_lines(ix, cy, iw, card2_h, 16.0, 1.0, palette::active().line2);
        fonts.draw(t("settings_theme_title"), ix + 22.0, cy + 32.0, 17.0, palette::active().txt, true);
        fonts.draw(t("settings_theme_desc"), ix + 22.0, cy + 54.0, 12.0, palette::active().muted, false);

        let theme_options = [
            ("dark", t("settings_theme_dark")),
            ("light", t("settings_theme_light")),
            (crate::theme::SYSTEM_THEME, t("settings_theme_system")),
        ];
        let mut picked_theme: Option<(String, &'static str)> = None;
        let mut th_x = ix + 22.0;
        let th_y = cy + 70.0;
        for (code, label) in theme_options {
            let chip_w = fonts.measure(label, 12.5, true).width + 30.0;
            let selected = self.config.theme.eq_ignore_ascii_case(code);
            let chip_hov = point_in(mx, my, th_x, th_y, chip_w, 32.0);
            if selected {
                draw_rounded_rect_gradient(
                    th_x,
                    th_y,
                    chip_w,
                    32.0,
                    9.0,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
            } else {
                draw_rounded_rect(th_x, th_y, chip_w, 32.0, 9.0, palette::active().surface2);
                draw_rounded_rect_lines(
                    th_x,
                    th_y,
                    chip_w,
                    32.0,
                    9.0,
                    1.0,
                    if chip_hov { palette::active().accent } else { palette::active().line2 },
                );
            }
            let tw = fonts.measure(label, 12.5, true).width;
            fonts.draw(
                label,
                th_x + (chip_w - tw) * 0.5,
                th_y + 21.0,
                12.5,
                if selected {
                    palette::active().btn_ink
                } else {
                    palette::active().txt
                },
                true,
            );
            if clicked && chip_hov && !selected {
                picked_theme = Some((code.to_string(), label));
            }
            th_x += chip_w + 10.0;
        }
        if let Some((code, label)) = picked_theme {
            self.config.theme = code;
            crate::theme::palette::set_mode(crate::theme::resolve_theme(&self.config.theme));
            crate::window::apply_theme_frame();
            self.save();
            self.push_toast(
                tf("toast_theme_changed", &[&label]),
                palette::active().online,
            );
        }

        let p = palette::active();
        let swatches = [
            (t("settings_theme_swatch_bg"), p.bg),
            (t("settings_theme_swatch_surface"), p.surface2),
            (t("settings_theme_swatch_accent_hi"), p.accent3),
            (t("settings_theme_swatch_accent"), p.accent),
            (t("settings_theme_swatch_accent_lo"), p.accent2),
            (t("settings_theme_swatch_text"), p.txt),
        ];
        let sw_w = ((iw - 44.0) - 5.0 * 12.0) / 6.0;
        for (i, (name, col)) in swatches.iter().enumerate() {
            let sx = ix + 22.0 + i as f32 * (sw_w + 12.0);
            let sy = cy + 122.0;
            draw_rounded_rect(sx, sy, sw_w, 34.0, 8.0, *col);
            draw_rounded_rect_lines(sx, sy, sw_w, 34.0, 8.0, 1.0, p.line2);
            fonts.draw(name, sx, sy + 50.0, 11.5, p.txt, true);
            let hex_s = palette::hex_code(*col);
            fonts.draw_mono(&hex_s, sx, sy + 64.0, 10.5, p.faint);
        }

        cy += card2_h + 18.0;

        // Card 3: Reset Library
        let card3_h = storage_card_h;
        draw_rounded_rect(ix, cy, iw, card3_h, 16.0, palette::active().surface);
        draw_rounded_rect_lines(ix, cy, iw, card3_h, 16.0, 1.0, palette::active().line2);
        fonts.draw(t("settings_storage_title"), ix + 22.0, cy + 30.0, 15.0, palette::active().txt, true);
        fonts.draw(t("settings_storage_desc"), ix + 22.0, cy + 50.0, 12.0, palette::active().muted, false);
        let rst_x = ix + iw - 148.0;
        let rst_y = cy + 20.0;
        let rst_hov = point_in(mx, my, rst_x, rst_y, 126.0, 34.0);
        draw_rounded_rect(rst_x, rst_y, 126.0, 34.0, 9.0, palette::active().surface2);
        draw_rounded_rect_lines(
            rst_x,
            rst_y,
            126.0,
            34.0,
            9.0,
            1.0,
            if rst_hov { palette::active().destructive } else { palette::active().line2 },
        );
        let rlbl = t("action_reset_defaults");
        let tw = fonts.measure(rlbl, 12.5, true).width;
        fonts.draw(rlbl, rst_x + (126.0 - tw) * 0.5, rst_y + 21.5, 12.5, palette::active().destructive, true);
        if clicked && rst_hov {
            self.entries = default_entries(self.persist_changes);
            self.selected_id = self.entries[0].id.clone();
            self.save();
            self.push_toast(t("toast_restored_defaults"), palette::active().accent3);
        }

        self.hud.hero_drawn = true;
        self.hud.cards_drawn = 6;
    }

    fn draw_statusbar(
        &mut self,
        fonts: &Fonts,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(x, y, w, h, palette::active().bg2);
        draw_line(x, y, x + w, y, 1.0, palette::active().line);

        let left = t("status_shortcuts");
        let left_w = fonts.measure(left, 11.0, false).width;

        let right = if let Some(m) = self.migration_snapshot().filter(|m| m.running) {
            tf("status_phase", &[&(m.phase), &((m.ratio() * 100.0) as u32)])
        } else if let Some(s) = self.runner.snapshot().filter(|s| s.running) {
            tf("status_running", &[&(s.title), &(s.pid)])
        } else {
            tf("status_totals", &[&(self.entries.len()), &(self.pending_update_count())])
        };
        let rw = fonts.measure(&right, 11.0, false).width;

        // "Report a problem" sits at the right end of the footer, so it is in
        // view on every page. The texts beside it keep their room to the edges.
        let link = t("report_footer_link");
        let link_w = fonts.measure(link, 11.0, true).width;
        let room = (w - BAR_INSET * 2.0).max(0.0);
        let show_link = link_w <= room;
        let link_space = if show_link { link_w + 18.0 } else { 0.0 };
        // Only a text that fits between the two margins is drawn, so nothing
        // runs into the edge of a narrow window.
        let (show_left, show_right) = statusbar_room(left_w, rw, w - link_space);
        if show_link {
            let rx = x + w - BAR_INSET - link_w;
            let hov = point_in(mx, my, rx - 4.0, y + 4.0, link_w + 8.0, h - 8.0);
            fonts.draw(
                link,
                rx,
                y + 19.0,
                11.0,
                if hov { palette::active().accent3 } else { palette::active().accent },
                true,
            );
            if clicked && hov {
                self.open_report_modal();
            }
        }
        if show_left {
            // MUTED, not FAINT: FAINT on the bar was 5.50:1, this is 8.16:1.
            fonts.draw(left, x + BAR_INSET, y + 19.0, 11.0, palette::active().muted, false);
        }
        if show_right {
            fonts.draw(
                &right,
                x + w - link_space - rw - BAR_INSET,
                y + 19.0,
                11.0,
                palette::active().muted,
                false,
            );
        }
    }

    fn manual_toast_click(&mut self, fonts: &Fonts, sw: f32, bottom_y: f32, mx: f32, my: f32) -> bool {
        let Some(toast) = &self.toast else { return false; };
        let Some(address) = toast.copy_address.as_deref() else { return false; };
        let layout = toast.manual_connect_layout(fonts, sw, bottom_y);
        let Rect { x, y, w, h } = layout.panel;
        if !point_in(mx, my, x, y, w, h) {
            return false;
        }
        let Rect { x, y, w, h } = layout.copy;
        if point_in(mx, my, x, y, w, h) {
            if self.persist_changes {
                copy_to_clipboard(address);
            }
            let message = tf("toast_copied_ip", &[&address]);
            self.push_toast(message, palette::active().online);
        }
        true
    }

    fn draw_toast(&self, fonts: &Fonts, sw: f32, bottom_y: f32, pointer: Option<(f32, f32)>) {
        let Some(toast) = &self.toast else {
            return;
        };
        let manual = toast.copy_address.as_ref().map(|_| toast.manual_connect_layout(fonts, sw, bottom_y));
        let alpha = (toast.timer / 0.45).min(1.0);
        let Rect { x: bx, y: by, w: bw, h: bh } = if let Some(layout) = &manual {
            layout.panel
        } else {
            let tw = fonts.measure(&toast.message, 13.0, false).width;
            let width = (tw + 40.0).min(sw - 260.0);
            Rect::new(sw - width - 22.0, bottom_y - 54.0, width, 40.0)
        };

        draw_rounded_rect(bx, by, bw, bh, 11.0, with_alpha(palette::active().surface_elevated, 0.96 * alpha));
        draw_rounded_rect_lines(bx, by, bw, bh, 11.0, 1.2, with_alpha(palette::active().line_strong, alpha));
        draw_rounded_rect(bx + 4.0, by + 8.0, 4.0, bh - 16.0, 2.0, with_alpha(toast.accent, alpha));
        if let Some(layout) = manual {
            for (i, line) in layout.lines.iter().enumerate() {
                fonts.draw(line, bx + 18.0, by + 20.0 + 17.0 * i as f32, 13.0, with_alpha(palette::active().txt, alpha), false);
            }
            let Rect { x, y, w, h } = layout.copy;
            let hover = pointer.is_some_and(|(mx, my)| point_in(mx, my, x, y, w, h));
            let bg = if hover { palette::active().surface_elevated } else { palette::active().surface2 };
            let border = if hover { palette::active().accent } else { palette::active().line2 };
            draw_rounded_rect(x, y, w, h, 8.0, with_alpha(bg, alpha));
            draw_rounded_rect_lines(x, y, w, h, 8.0, 1.0, with_alpha(border, alpha));
            let label = t("action_copy_ip");
            let tw = fonts.measure(label, 12.0, true).width;
            fonts.draw(label, x + (w - tw) * 0.5, y + 17.0, 12.0, with_alpha(palette::active().txt, alpha), true);
        } else {
            let msg = truncate_text(fonts, &toast.message, 13.0, false, bw - 30.0);
            fonts.draw(&msg, bx + 18.0, by + 25.0, 13.0, with_alpha(palette::active().txt, alpha), false);
        }
    }

    // ========================================================================
    // GitHub Launcher Self-Updater Prompt Modal (Changelog + Yes / No)
    // ========================================================================

    fn draw_update_modal(
        &mut self,
        fonts: &Fonts,
        sw: f32,
        sh: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(0.0, 0.0, sw, sh, palette::active().scrim);

        let mw = 640.0;
        let mh = 504.0;
        let mx0 = (sw - mw) * 0.5;
        let my0 = (sh - mh) * 0.5;

        draw_rounded_rect(mx0, my0, mw, mh, 18.0, palette::active().surface);
        draw_rounded_rect_lines(mx0, my0, mw, mh, 18.0, 1.2, palette::active().line2);
        draw_rounded_rect_gradient(
            mx0 + 24.0,
            my0 + 1.0,
            mw - 48.0,
            3.0,
            1.5,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );

        let dl_snap = self
            .active_update_download
            .as_ref()
            .and_then(|d| d.lock().ok().map(|g| g.clone()));
        let is_downloading = dl_snap.as_ref().map(|d| d.running).unwrap_or(false);

        let mut close_later = false;
        let mut skip_version: Option<String> = None;
        let mut open_github_url: Option<String> = None;
        let mut start_download_rel: Option<ReleaseInfo> = None;
        let mut cancel_download = false;
        let mut preview_confirmed = false;

        if let Some(um) = &mut self.update_modal {
            let rel = um.release.clone();

            // Top badges row
            let top_y = my0 + 20.0;
            let badge_lbl = if rel.is_preview {
                t("updater_preview_badge")
            } else {
                t("update_modal_available")
            };
            let bw = fonts.measure(badge_lbl, 10.5, true).width + 20.0;
            draw_rounded_rect_gradient(
                mx0 + 24.0,
                top_y,
                bw,
                22.0,
                11.0,
                palette::active().accent3,
                palette::active().accent,
                palette::active().accent2,
            );
            fonts.draw(badge_lbl, mx0 + 34.0, top_y + 15.0, 10.5, palette::active().btn_ink, true);

            if rel.prerelease {
                let px = mx0 + 24.0 + bw + 8.0;
                draw_rounded_rect(px, top_y, 78.0, 22.0, 11.0, palette::active().update_bg);
                draw_rounded_rect_lines(px, top_y, 78.0, 22.0, 11.0, 1.0, palette::active().accent);
                fonts.draw(t("settings_beta"), px + 22.0, top_y + 15.0, 10.0, palette::active().accent3, true);
            }

            // Version jump pill top-right
            let ver_pill = tf("updates_jump", &[&(CURRENT_VERSION), &(rel.version)]);
            let vp_w = fonts.measure_mono(&ver_pill, 11.5).width + 22.0;
            let vp_x = mx0 + mw - vp_w - 24.0;
            draw_rounded_rect(vp_x, top_y, vp_w, 24.0, 12.0, palette::active().bg2);
            draw_rounded_rect_lines(vp_x, top_y, vp_w, 24.0, 12.0, 1.0, palette::active().accent);
            fonts.draw_mono(&ver_pill, vp_x + 11.0, top_y + 16.0, 11.5, palette::active().accent3);

            // Release title & repository subtitle
            let title_t = truncate_text(fonts, &rel.title, 20.0, true, mw - 48.0);
            fonts.draw(&title_t, mx0 + 24.0, my0 + 70.0, 20.0, palette::active().txt, true);

            let meta = if rel.published_at.is_empty() {
                tf("update_source", &[&(rel.repo)])
            } else {
                tf("update_source_released", &[&(rel.repo), &(rel.published_at)])
            };
            let meta_t = truncate_text(fonts, &meta, 12.0, false, mw - 48.0);
            fonts.draw(&meta_t, mx0 + 24.0, my0 + 91.0, 12.0, palette::active().muted, false);

            // Changelog section header & recessed scrollable box
            fonts.draw(t("updates_changelog_title"),
                mx0 + 24.0,
                my0 + 118.0,
                12.5,
                palette::active().accent,
                true,
            );

            let box_x = mx0 + 24.0;
            let box_y = my0 + 126.0;
            let box_w = mw - 48.0;
            let box_h = 216.0;
            draw_rounded_rect(box_x, box_y, box_w, box_h, 12.0, palette::active().bg2);
            draw_rounded_rect_lines(box_x, box_y, box_w, box_h, 12.0, 1.0, palette::active().line2);

            // Build wrapped visual lines from release markdown
            struct DisplayRow {
                is_heading: bool,
                is_bullet_start: bool,
                indent: f32,
                text: String,
                row_h: f32,
            }
            let parsed = parse_changelog_lines(&rel.changelog);
            let mut rows: Vec<DisplayRow> = Vec::new();
            for item in parsed {
                if item.is_heading {
                    if !rows.is_empty() {
                        rows.push(DisplayRow {
                            is_heading: false,
                            is_bullet_start: false,
                            indent: 0.0,
                            text: String::new(),
                            row_h: 6.0,
                        });
                    }
                    let htxt = truncate_text(fonts, &item.text, 13.0, true, box_w - 36.0);
                    rows.push(DisplayRow {
                        is_heading: true,
                        is_bullet_start: false,
                        indent: 0.0,
                        text: htxt,
                        row_h: 22.0,
                    });
                } else {
                    let indent = if item.is_bullet { 14.0 } else { 0.0 };
                    let wrapped = wrap_lines(fonts, &item.text, 12.5, box_w - 40.0 - indent, 4);
                    for (wi, line) in wrapped.into_iter().enumerate() {
                        rows.push(DisplayRow {
                            is_heading: false,
                            is_bullet_start: item.is_bullet && wi == 0,
                            indent,
                            text: line,
                            row_h: 19.0,
                        });
                    }
                }
            }

            let total_content_h: f32 = rows.iter().map(|r| r.row_h).sum();
            let view_h = box_h - 22.0;
            let max_scroll = (total_content_h - view_h).max(0.0);
            um.scroll_y = um.scroll_y.clamp(0.0, max_scroll);

            let mut cur_y = box_y + 12.0 - um.scroll_y;
            let min_vis_y = box_y + 6.0;
            let max_vis_y = box_y + box_h - 8.0;
            for r in &rows {
                let baseline = cur_y + 14.0;
                if baseline >= min_vis_y + 10.0 && baseline <= max_vis_y {
                    if r.is_heading {
                        fonts.draw(&r.text, box_x + 14.0, baseline, 13.0, palette::active().accent3, true);
                    } else if !r.text.is_empty() {
                        if r.is_bullet_start {
                            draw_circle(box_x + 18.0, baseline - 4.0, 2.5, palette::active().accent);
                        }
                        let col = if r.indent > 0.0 {
                            palette::active().txt
                        } else {
                            palette::active().muted
                        };
                        fonts.draw(&r.text, box_x + 14.0 + r.indent, baseline, 12.5, col, false);
                    }
                }
                cur_y += r.row_h;
            }

            // Sleek vertical scrollbar if changelog overflows
            if max_scroll > 1.0 {
                let track_x = box_x + box_w - 8.0;
                let track_y = box_y + 10.0;
                let track_h = box_h - 20.0;
                draw_rounded_rect(track_x, track_y, 3.0, track_h, 1.5, palette::active().surface2);
                let thumb_h = (track_h * (view_h / total_content_h.max(1.0))).clamp(24.0, track_h);
                let thumb_y = track_y + (track_h - thumb_h) * (um.scroll_y / max_scroll);
                draw_rounded_rect(track_x, thumb_y, 3.0, thumb_h, 1.5, palette::active().accent);
            }

            // Package details OR active download progress bar
            let pkg_y = my0 + 354.0;
            if let Some(dl) = &dl_snap {
                draw_rounded_rect(mx0 + 24.0, pkg_y, mw - 48.0, 42.0, 10.0, palette::active().bg2);
                draw_rounded_rect_lines(mx0 + 24.0, pkg_y, mw - 48.0, 42.0, 10.0, 1.0, palette::active().accent);
                let fill_w = ((mw - 48.0) * dl.ratio()).clamp(14.0, mw - 48.0);
                draw_rounded_rect_gradient(
                    mx0 + 24.0,
                    pkg_y,
                    fill_w,
                    42.0,
                    10.0,
                    with_alpha(palette::active().accent3, 0.32),
                    with_alpha(palette::active().accent, 0.28),
                    with_alpha(palette::active().accent2, 0.24),
                );
                let prog = truncate_text(fonts, &dl.progress_label(), 12.5, true, mw - 72.0);
                fonts.draw(&prog, mx0 + 38.0, pkg_y + 25.5, 12.5, palette::active().txt, true);
            } else {
                draw_rounded_rect(mx0 + 24.0, pkg_y, mw - 48.0, 42.0, 10.0, palette::active().surface2);
                draw_rounded_rect_lines(mx0 + 24.0, pkg_y, mw - 48.0, 42.0, 10.0, 1.0, palette::active().line);
                if let Some(asset) = &rel.asset {
                    let pkg_line = format!("{}  ({})", asset.name, format_bytes(asset.size_bytes));
                    let pkg_t = truncate_text(fonts, &pkg_line, 12.0, true, mw - 76.0);
                    fonts.draw(&pkg_t, mx0 + 36.0, pkg_y + 18.0, 12.0, palette::active().txt, true);
                    fonts.draw(
                        t(asset.kind.hint_key()),
                        mx0 + 36.0,
                        pkg_y + 34.0,
                        11.0,
                        palette::active().muted,
                        false,
                    );
                } else {
                    fonts.draw(t("updates_no_windows_binary"),
                        mx0 + 36.0,
                        pkg_y + 18.0,
                        12.0,
                        palette::active().accent3,
                        true,
                    );
                    fonts.draw(t("update_yes_hint"),
                        mx0 + 36.0,
                        pkg_y + 34.0,
                        11.0,
                        palette::active().muted,
                        false,
                    );
                }
            }

            // Explicit Yes / No confirmation question & action buttons
            fonts.draw(t("update_question"),
                mx0 + 24.0,
                my0 + 422.0,
                13.0,
                palette::active().txt,
                true,
            );

            let btn_y = my0 + 440.0;
            let btn_h = 38.0;

            // Primary YES button (or Cancel Download while downloading)
            let yes_w = 216.0;
            let yes_x = mx0 + 24.0;
            let yes_hov = point_in(mx, my, yes_x, btn_y, yes_w, btn_h);
            if is_downloading {
                draw_rounded_rect(
                    yes_x,
                    btn_y,
                    yes_w,
                    btn_h,
                    10.0,
                    if yes_hov {
                        palette::active().destructive_bg_hover
                    } else {
                        palette::active().destructive_bg
                    },
                );
                draw_rounded_rect_lines(yes_x, btn_y, yes_w, btn_h, 10.0, 1.2, palette::active().destructive);
                let lbl = t("action_cancel_download");
                let tw = fonts.measure(lbl, 13.0, true).width;
                fonts.draw(lbl, yes_x + (yes_w - tw) * 0.5, btn_y + 24.0, 13.0, palette::active().destructive, true);
                if clicked && yes_hov {
                    cancel_download = true;
                }
            } else {
                let (c1, c2, c3) = if yes_hov {
                    (
                        lerp_color(palette::active().accent3, WHITE, 0.14),
                        lerp_color(palette::active().accent, WHITE, 0.10),
                        palette::active().accent,
                    )
                } else {
                    (palette::active().accent3, palette::active().accent, palette::active().accent2)
                };
                draw_rounded_rect_gradient(yes_x, btn_y, yes_w, btn_h, 10.0, c1, c2, c3);
                let lbl = if let Some(asset) = &rel.asset {
                    t(asset.kind.action_key())
                } else {
                    t("action_yes_github")
                };
                let tw = fonts.measure(lbl, 13.0, true).width;
                fonts.draw(lbl, yes_x + (yes_w - tw) * 0.5, btn_y + 24.0, 13.0, palette::active().btn_ink, true);
                if clicked && yes_hov {
                    if rel.is_preview {
                        preview_confirmed = true;
                    } else if rel.asset.is_some() {
                        start_download_rel = Some(rel.clone());
                    } else {
                        open_github_url = Some(rel.html_url.clone());
                    }
                }
            }

            // Secondary NO button ("No, Later")
            let no_x = yes_x + yes_w + 10.0;
            let no_w = 122.0;
            let no_hov = point_in(mx, my, no_x, btn_y, no_w, btn_h);
            draw_rounded_rect(
                no_x,
                btn_y,
                no_w,
                btn_h,
                10.0,
                if no_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                no_x,
                btn_y,
                no_w,
                btn_h,
                10.0,
                1.0,
                if no_hov { palette::active().accent } else { palette::active().line2 },
            );
            let no_lbl = t("action_no_later");
            let no_tw = fonts.measure(no_lbl, 13.0, true).width;
            fonts.draw(no_lbl, no_x + (no_w - no_tw) * 0.5, btn_y + 24.0, 13.0, palette::active().txt, true);
            if clicked && no_hov && !is_downloading {
                close_later = true;
            }

            // Right utility buttons: GitHub link + Skip Version
            let gh_w = 78.0;
            let gh_x = mx0 + mw - 24.0 - gh_w;
            let gh_hov = point_in(mx, my, gh_x, btn_y, gh_w, btn_h);
            draw_rounded_rect(
                gh_x,
                btn_y,
                gh_w,
                btn_h,
                10.0,
                if gh_hov { palette::active().surface_elevated } else { palette::active().bg2 },
            );
            draw_rounded_rect_lines(
                gh_x,
                btn_y,
                gh_w,
                btn_h,
                10.0,
                1.0,
                if gh_hov { palette::active().accent } else { palette::active().line },
            );
            let gh_tw = fonts.measure(t("action_github"), 12.0, false).width;
            fonts.draw(t("action_github"), gh_x + (gh_w - gh_tw) * 0.5, btn_y + 23.5, 12.0, palette::active().muted, false);
            if clicked && gh_hov {
                open_github_url = Some(rel.html_url.clone());
            }

            if !rel.is_preview && !is_downloading {
                let sk_w = 104.0;
                let sk_x = gh_x - sk_w - 8.0;
                let sk_hov = point_in(mx, my, sk_x, btn_y, sk_w, btn_h);
                draw_rounded_rect(
                    sk_x,
                    btn_y,
                    sk_w,
                    btn_h,
                    10.0,
                    if sk_hov { palette::active().surface_elevated } else { palette::active().bg2 },
                );
                draw_rounded_rect_lines(
                    sk_x,
                    btn_y,
                    sk_w,
                    btn_h,
                    10.0,
                    1.0,
                    if sk_hov { palette::active().accent } else { palette::active().line },
                );
                let sk_lbl = tf("action_skip_version", &[&(rel.version)]);
                let sk_t = truncate_text(fonts, &sk_lbl, 11.5, false, sk_w - 12.0);
                let sk_tw = fonts.measure(&sk_t, 11.5, false).width;
                fonts.draw(&sk_t, sk_x + (sk_w - sk_tw) * 0.5, btn_y + 23.5, 11.5, palette::active().faint, false);
                if clicked && sk_hov {
                    skip_version = Some(rel.version.clone());
                }
            }
        }

        if cancel_download {
            if let Some(dl) = &self.active_update_download {
                if let Ok(mut g) = dl.lock() {
                    g.cancelled = true;
                }
            }
            self.active_update_download = None;
            self.push_toast(t("toast_download_cancelled"), palette::active().muted);
        }
        if preview_confirmed {
            self.update_modal = None;
            self.push_toast(t("toast_preview_release"),
                palette::active().accent3,
            );
        }
        if let Some(rel) = start_download_rel {
            self.active_update_download = Some(spawn_update_download(rel));
        }
        if let Some(url) = open_github_url {
            if self.persist_changes {
                open_url(&url);
            }
            self.push_toast(t("toast_opened_release"), palette::active().accent3);
        }
        if let Some(ver) = skip_version {
            self.config.skipped_launcher_version = Some(ver.clone());
            self.save();
            self.update_modal = None;
            self.push_toast(
                tf("toast_skipped_version", &[&(ver)]),
                palette::active().muted,
            );
        }
        if close_later {
            self.update_modal = None;
            self.push_toast(t("toast_update_postponed"),
                palette::active().muted,
            );
        }
    }

    // ========================================================================
    // Minecraft Profile & Runtime Modal (RAM, GC, JVM Args, Worlds, Standalone)
    // ========================================================================

    fn draw_profile_modal(
        &mut self,
        fonts: &Fonts,
        assets: &StillBellAssets,
        sw: f32,
        sh: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(0.0, 0.0, sw, sh, palette::active().scrim);

        let mw = 640.0;
        let mh = 564.0;
        let mx0 = (sw - mw) * 0.5;
        let my0 = (sh - mh) * 0.5;

        draw_rounded_rect(mx0, my0, mw, mh, 18.0, palette::active().surface);

        // Rich StillBell environment banner header inside the StillBell Profile modal
        let is_stillbell_modal = self
            .profile_modal
            .as_ref()
            .map(|p| p.entry_id == "stillbell")
            .unwrap_or(false);
        if is_stillbell_modal {
            draw_texture_cover(&assets.environment, mx0, my0, mw, 76.0, 0.50, 0.52, WHITE);
            draw_rectangle(mx0, my0, mw, 76.0, with_alpha(palette::active().bg, 0.52));
            draw_horizontal_gradient(
                mx0,
                my0,
                mw * 0.78,
                76.0,
                with_alpha(palette::active().surface, 0.96),
                with_alpha(palette::active().surface, 0.62),
            );
            draw_vertical_gradient(
                mx0,
                my0 + 48.0,
                mw,
                28.0,
                with_alpha(palette::active().surface, 0.0),
                palette::active().surface,
            );
            mask_rounded_corners(mx0, my0, mw, mh, 18.0, palette::active().bg, false);
        }

        draw_rounded_rect_lines(mx0, my0, mw, mh, 18.0, 1.2, palette::active().line2);
        draw_rounded_rect_gradient(
            mx0 + 24.0,
            my0 + 1.0,
            mw - 48.0,
            3.0,
            1.5,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );

        let mig_snap = self.migration_snapshot();
        let mut close_it = false;
        let mut save_it = false;
        let mut start_mig_idx: Option<usize> = None;
        let mut trigger_sync_idx: Option<usize> = None;
        let mut switch_to_prism = false;
        let mut open_folder_path: Option<String> = None;

        if let Some(pm) = &mut self.profile_modal {
            let head_x = if pm.entry_id == "stillbell" {
                draw_stillbell_emblem(assets, mx0 + 24.0, my0 + 16.0, 44.0, 1.0);
                mx0 + 78.0
            } else {
                mx0 + 24.0
            };
            fonts.draw(
                &tf("profile_title", &[&(pm.entry_name)]),
                head_x,
                my0 + 36.0,
                19.0,
                palette::active().txt,
                true,
            );
            let sub = tf("profile_mc_line", &[&(pm.profile.mc_version), &(pm.profile.loader.display_name()), &(if pm.readiness.summary_line.is_empty() {
                    "Ready".to_string()
                } else {
                    pm.readiness.summary_line.clone()
                })]);
            let sub_t = truncate_text(fonts, &sub, 11.5, false, mw - (head_x - mx0) - 24.0);
            fonts.draw(&sub_t, head_x, my0 + 56.0, 11.5, palette::active().accent3, false);

            // 1. RAM Allocation Presets
            let ry = my0 + 78.0;
            fonts.draw(t("profile_ram"), mx0 + 24.0, ry + 14.0, 12.0, palette::active().muted, false);
            let ram_opts = [4096u32, 6144, 8192, 12288, 16384];
            let mut rx = mx0 + 24.0;
            for mb in ram_opts {
                let lbl = tf("profile_gb", &[&(mb / 1024)]);
                let bw = 72.0;
                let active = pm.profile.max_ram_mb == mb;
                let hov = point_in(mx, my, rx, ry + 22.0, bw, 30.0);
                if active {
                    draw_rounded_rect_gradient(rx, ry + 22.0, bw, 30.0, 8.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
                    let tw = fonts.measure(&lbl, 12.0, true).width;
                    fonts.draw(&lbl, rx + (bw - tw) * 0.5, ry + 41.0, 12.0, palette::active().btn_ink, true);
                } else {
                    draw_rounded_rect(rx, ry + 22.0, bw, 30.0, 8.0, if hov { palette::active().surface_elevated } else { palette::active().bg2 });
                    draw_rounded_rect_lines(rx, ry + 22.0, bw, 30.0, 8.0, 1.0, if hov { palette::active().accent } else { palette::active().line2 });
                    let tw = fonts.measure(&lbl, 12.0, false).width;
                    fonts.draw(&lbl, rx + (bw - tw) * 0.5, ry + 41.0, 12.0, palette::active().txt, false);
                }
                if clicked && hov {
                    pm.profile.max_ram_mb = mb;
                }
                rx += bw + 10.0;
            }

            // 2. GC Mode selector
            let gy = my0 + 144.0;
            fonts.draw(t("profile_gc"), mx0 + 24.0, gy + 14.0, 12.0, palette::active().muted, false);
            let mut gx = mx0 + 24.0;
            for mode in [GcMode::G1Gc, GcMode::Zgc, GcMode::LowMemory] {
                let lbl = mode.label();
                let bw = fonts.measure(lbl, 12.0, true).width + 24.0;
                let active = pm.profile.gc_mode == mode;
                let hov = point_in(mx, my, gx, gy + 22.0, bw, 30.0);
                if active {
                    draw_rounded_rect_gradient(gx, gy + 22.0, bw, 30.0, 8.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
                    fonts.draw(lbl, gx + 12.0, gy + 41.0, 12.0, palette::active().btn_ink, true);
                } else {
                    draw_rounded_rect(gx, gy + 22.0, bw, 30.0, 8.0, if hov { palette::active().surface_elevated } else { palette::active().bg2 });
                    draw_rounded_rect_lines(gx, gy + 22.0, bw, 30.0, 8.0, 1.0, if hov { palette::active().accent } else { palette::active().line2 });
                    fonts.draw(lbl, gx + 12.0, gy + 41.0, 12.0, palette::active().txt, false);
                }
                if clicked && hov {
                    pm.profile.gc_mode = mode;
                }
                gx += bw + 10.0;
            }

            // 3. JVM Arguments input
            let jy = my0 + 210.0;
            fonts.draw(t("profile_jvm"), mx0 + 24.0, jy + 14.0, 12.0, palette::active().muted, false);
            let jbox_y = jy + 22.0;
            let jbox_w = mw - 48.0;
            let jhov = point_in(mx, my, mx0 + 24.0, jbox_y, jbox_w, 34.0);
            draw_rounded_rect(mx0 + 24.0, jbox_y, jbox_w, 34.0, 9.0, palette::active().bg2);
            draw_rounded_rect_lines(
                mx0 + 24.0,
                jbox_y,
                jbox_w,
                34.0,
                9.0,
                if pm.jvm_focused { 1.5 } else { 1.0 },
                if pm.jvm_focused { palette::active().accent } else if jhov { palette::active().line_strong } else { palette::active().line2 },
            );
            let caret = if pm.jvm_focused && ((self.time * 2.2) as i32 % 2 == 0) { "|" } else { "" };
            let jtext = if pm.profile.custom_jvm_args.is_empty() && !pm.jvm_focused {
                t("profile_jvm_none").to_string()
            } else {
                truncate_text(fonts, &format!("{}{}", pm.profile.custom_jvm_args, caret), 12.0, false, jbox_w - 24.0)
            };
            fonts.draw_mono(
                &jtext,
                mx0 + 36.0,
                jbox_y + 22.0,
                12.0,
                if pm.profile.custom_jvm_args.is_empty() && !pm.jvm_focused { palette::active().faint } else { palette::active().txt },
            );
            if clicked {
                pm.jvm_focused = jhov;
            }

            // 4. Quick-Play World (for Game) or Quick-Join Server (for Server)
            let wy = my0 + 276.0;
            if pm.entry_kind == EntryKind::Game {
                fonts.draw(t("profile_quickplay"), mx0 + 24.0, wy + 14.0, 12.0, palette::active().muted, false);
                let cur_world = pm
                    .profile
                    .quick_play_world
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(t("profile_world_default"));
                let wbtn_w = mw - 180.0;
                let whov = point_in(mx, my, mx0 + 24.0, wy + 22.0, wbtn_w, 32.0);
                draw_rounded_rect(mx0 + 24.0, wy + 22.0, wbtn_w, 32.0, 8.0, palette::active().bg2);
                draw_rounded_rect_lines(mx0 + 24.0, wy + 22.0, wbtn_w, 32.0, 8.0, 1.0, if whov { palette::active().accent } else { palette::active().line2 });
                let wt = truncate_text(fonts, cur_world, 12.5, false, wbtn_w - 24.0);
                fonts.draw(&wt, mx0 + 36.0, wy + 42.0, 12.5, palette::active().txt, false);

                let cyc_x = mx0 + 24.0 + wbtn_w + 10.0;
                let cyc_w = 122.0;
                let cyc_hov = point_in(mx, my, cyc_x, wy + 22.0, cyc_w, 32.0);
                draw_rounded_rect(cyc_x, wy + 22.0, cyc_w, 32.0, 8.0, if cyc_hov { palette::active().surface_elevated } else { palette::active().surface2 });
                draw_rounded_rect_lines(cyc_x, wy + 22.0, cyc_w, 32.0, 8.0, 1.0, if cyc_hov { palette::active().accent } else { palette::active().line2 });
                let clbl = t("action_next_world");
                let tw = fonts.measure(clbl, 12.0, true).width;
                fonts.draw(clbl, cyc_x + (cyc_w - tw) * 0.5, wy + 42.0, 12.0, palette::active().accent3, true);
                if clicked && (whov || cyc_hov) {
                    if !pm.readiness.worlds.is_empty() {
                        match &pm.profile.quick_play_world {
                            None => {
                                pm.profile.quick_play_world = Some(pm.readiness.worlds[0].clone());
                            }
                            Some(cur) => {
                                let pos = pm.readiness.worlds.iter().position(|w| w == cur);
                                match pos {
                                    Some(i) if i + 1 < pm.readiness.worlds.len() => {
                                        pm.profile.quick_play_world = Some(pm.readiness.worlds[i + 1].clone());
                                    }
                                    _ => pm.profile.quick_play_world = None,
                                }
                            }
                        }
                    }
                }
            } else {
                fonts.draw(t("profile_quickjoin"), mx0 + 24.0, wy + 14.0, 12.0, palette::active().muted, false);
                let addr = pm.profile.quick_play_server.as_deref().unwrap_or(t("profile_disabled"));
                draw_rounded_rect(mx0 + 24.0, wy + 22.0, mw - 48.0, 32.0, 8.0, palette::active().bg2);
                fonts.draw_mono(addr, mx0 + 36.0, wy + 42.0, 12.0, palette::active().online);
            }

            // 5. Prism Auto-Sync & Independence Box
            let py = my0 + 344.0;
            let ph = 144.0;
            draw_rounded_rect(mx0 + 24.0, py, mw - 48.0, ph, 12.0, palette::active().bg2);
            draw_rounded_rect_lines(
                mx0 + 24.0,
                py,
                mw - 48.0,
                ph,
                12.0,
                1.0,
                if pm.profile.standalone_migrated { palette::active().online } else { palette::active().line2 },
            );

            let mode_title = if pm.profile.standalone_migrated {
                t("profile_standalone_active")
            } else {
                t("profile_direct_active")
            };
            fonts.draw(
                mode_title,
                mx0 + 38.0,
                py + 24.0,
                13.0,
                if pm.profile.standalone_migrated { palette::active().online } else { palette::active().accent3 },
                true,
            );

            let dir_display = truncate_text(fonts, &pm.profile.game_dir, 10.5, false, mw - 84.0);
            fonts.draw_mono(&dir_display, mx0 + 38.0, py + 43.0, 10.5, palette::active().muted);

            // Auto-sync Prism toggle row
            let tr_y = py + 56.0;
            fonts.draw(t("profile_autosync"),
                mx0 + 38.0,
                tr_y + 16.0,
                12.0,
                palette::active().txt,
                false,
            );
            if draw_toggle(mx0 + mw - 86.0, tr_y + 2.0, pm.profile.auto_sync_prism, mx, my, clicked) {
                pm.profile.auto_sync_prism = !pm.profile.auto_sync_prism;
            }

            if let Some(m) = mig_snap.filter(|m| m.running) {
                let bar_w = mw - 80.0;
                draw_rounded_rect(mx0 + 38.0, py + 94.0, bar_w, 12.0, 6.0, palette::active().surface);
                draw_rounded_rect_gradient(
                    mx0 + 38.0,
                    py + 94.0,
                    (bar_w * m.ratio()).max(14.0),
                    12.0,
                    6.0,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
                let ptxt = truncate_text(fonts, &m.phase, 11.0, false, bar_w);
                fonts.draw(&ptxt, mx0 + 38.0, py + 124.0, 11.0, palette::active().txt, false);
            } else {
                let act_w = 216.0;
                let act_y = py + 96.0;
                let act_hov = point_in(mx, my, mx0 + 38.0, act_y, act_w, 32.0);
                draw_rounded_rect_gradient(
                    mx0 + 38.0,
                    act_y,
                    act_w,
                    32.0,
                    8.0,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
                let mlbl = if pm.profile.standalone_migrated {
                    t("profile_recopy")
                } else {
                    t("profile_make_standalone_copy")
                };
                let tw = fonts.measure(mlbl, 12.0, true).width;
                fonts.draw(mlbl, mx0 + 38.0 + (act_w - tw) * 0.5, act_y + 20.0, 12.0, palette::active().btn_ink, true);
                if clicked && act_hov {
                    start_mig_idx = Some(pm.entry_index);
                }

                // Instant Sync Prism Now button
                let sy_x = mx0 + 38.0 + act_w + 10.0;
                let sy_w = 128.0;
                let sy_hov = point_in(mx, my, sy_x, act_y, sy_w, 32.0);
                draw_rounded_rect(sy_x, act_y, sy_w, 32.0, 8.0, if sy_hov { palette::active().surface_elevated } else { palette::active().surface2 });
                draw_rounded_rect_lines(sy_x, act_y, sy_w, 32.0, 8.0, 1.0, if sy_hov { palette::active().accent } else { palette::active().line2 });
                let sylbl = if self.pending_prism_sync.is_some() {
                    t("prism_syncing")
                } else {
                    t("prism_sync_now")
                };
                let tw = fonts.measure(sylbl, 11.5, true).width;
                fonts.draw(sylbl, sy_x + (sy_w - tw) * 0.5, act_y + 20.0, 11.5, palette::active().accent3, true);
                if clicked && sy_hov {
                    trigger_sync_idx = Some(pm.entry_index);
                }

                if pm.profile.standalone_migrated && pm.profile.source_prism_instance.is_some() {
                    let sw_x = sy_x + sy_w + 10.0;
                    let sw_w = 152.0;
                    let sw_hov = point_in(mx, my, sw_x, act_y, sw_w, 32.0);
                    draw_rounded_rect(sw_x, act_y, sw_w, 32.0, 8.0, palette::active().surface2);
                    draw_rounded_rect_lines(sw_x, act_y, sw_w, 32.0, 8.0, 1.0, if sw_hov { palette::active().accent } else { palette::active().line2 });
                    let slbl = t("action_use_live_prism");
                    let tw = fonts.measure(slbl, 11.0, false).width;
                    fonts.draw(slbl, sw_x + (sw_w - tw) * 0.5, act_y + 20.0, 11.0, palette::active().muted, false);
                    if clicked && sw_hov {
                        switch_to_prism = true;
                    }
                }
            }

            // Bottom action row
            let by = my0 + mh - 54.0;
            let open_w = 148.0;
            let open_hov = point_in(mx, my, mx0 + 24.0, by, open_w, 34.0);
            draw_rounded_rect(mx0 + 24.0, by, open_w, 34.0, 9.0, palette::active().surface2);
            draw_rounded_rect_lines(mx0 + 24.0, by, open_w, 34.0, 9.0, 1.0, if open_hov { palette::active().accent } else { palette::active().line2 });
            let olbl = t("action_open_game_folder");
            let tw = fonts.measure(olbl, 12.5, false).width;
            fonts.draw(olbl, mx0 + 24.0 + (open_w - tw) * 0.5, by + 21.5, 12.5, palette::active().txt, false);
            if clicked && open_hov {
                open_folder_path = Some(pm.profile.game_dir.clone());
            }

            let save_x = mx0 + mw - 134.0;
            let save_hov = point_in(mx, my, save_x, by, 110.0, 34.0);
            draw_rounded_rect_gradient(save_x, by, 110.0, 34.0, 9.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
            let slbl = t("action_save");
            let tw = fonts.measure(slbl, 13.0, true).width;
            fonts.draw(slbl, save_x + (110.0 - tw) * 0.5, by + 22.0, 13.0, palette::active().btn_ink, true);
            if clicked && save_hov {
                save_it = true;
            }

            let cancel_x = save_x - 102.0;
            let cancel_hov = point_in(mx, my, cancel_x, by, 92.0, 34.0);
            draw_rounded_rect(cancel_x, by, 92.0, 34.0, 9.0, palette::active().surface2);
            draw_rounded_rect_lines(cancel_x, by, 92.0, 34.0, 9.0, 1.0, palette::active().line2);
            let clbl = t("action_close");
            let tw = fonts.measure(clbl, 12.5, false).width;
            fonts.draw(clbl, cancel_x + (92.0 - tw) * 0.5, by + 21.5, 12.5, palette::active().muted, false);
            if clicked && cancel_hov {
                close_it = true;
            }
        }

        if let Some(dir) = open_folder_path {
            open_folder(&dir);
        }
        if switch_to_prism {
            if let Some(pm) = &mut self.profile_modal {
                if let Some(inst) = &pm.profile.source_prism_instance {
                    let p_root = prism_root_dir();
                    pm.profile.game_dir = p_root
                        .join("instances")
                        .join(inst)
                        .join("minecraft")
                        .to_string_lossy()
                        .to_string();
                    pm.profile.runtime_root = p_root.to_string_lossy().to_string();
                    pm.profile.standalone_migrated = false;
                    pm.readiness = inspect_profile_readiness(&pm.profile);
                }
            }
        }
        if let Some(idx) = start_mig_idx {
            if let Some(pm) = &self.profile_modal {
                if let Some(e) = self.entries.get_mut(pm.entry_index) {
                    e.minecraft = Some(pm.profile.clone());
                }
            }
            self.trigger_standalone_migration(idx);
        }
        if let Some(idx) = trigger_sync_idx {
            if let Some(pm) = &self.profile_modal {
                if let Some(e) = self.entries.get_mut(pm.entry_index) {
                    e.minecraft = Some(pm.profile.clone());
                }
            }
            self.trigger_prism_sync(idx, false, false);
        }
        if save_it {
            if let Some(pm) = self.profile_modal.take() {
                if let Some(e) = self.entries.get_mut(pm.entry_index) {
                    e.minecraft = Some(pm.profile);
                }
                self.refresh_readiness_for(&pm.entry_id);
                self.save();
                self.push_toast(tf("toast_saved_runtime", &[&(pm.entry_name)]), palette::active().online);
            }
        } else if close_it {
            self.profile_modal = None;
        }
    }

    // ========================================================================
    // Account & Microsoft Auth Modal
    // ========================================================================

    fn draw_account_modal(
        &mut self,
        fonts: &Fonts,
        sw: f32,
        sh: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(0.0, 0.0, sw, sh, palette::active().scrim);

        let mw = 560.0;
        let mh = 472.0;
        let mx0 = (sw - mw) * 0.5;
        let my0 = (sh - mh) * 0.5;

        draw_rounded_rect(mx0, my0, mw, mh, 18.0, palette::active().surface);
        draw_rounded_rect_lines(mx0, my0, mw, mh, 18.0, 1.2, palette::active().line2);
        draw_rounded_rect_gradient(
            mx0 + 24.0,
            my0 + 1.0,
            mw - 48.0,
            3.0,
            1.5,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );

        fonts.draw(t("account_title"), mx0 + 24.0, my0 + 36.0, 18.5, palette::active().txt, true);

        // Current account summary box
        draw_rounded_rect(mx0 + 24.0, my0 + 52.0, mw - 48.0, 62.0, 12.0, palette::active().bg2);
        draw_rounded_rect_lines(mx0 + 24.0, my0 + 52.0, mw - 48.0, 62.0, 12.0, 1.0, palette::active().line2);
        let dot_c = if self.account.mode == AuthMode::Microsoft && self.account.is_token_fresh() {
            palette::active().online
        } else {
            palette::active().accent3
        };
        draw_circle(mx0 + 42.0, my0 + 75.0, 5.0, dot_c);
        fonts.draw(&self.account.username, mx0 + 56.0, my0 + 80.0, 16.0, palette::active().txt, true);
        let acc_meta = format!("{}  •  {}", self.account.status_badge(), self.account.source);
        fonts.draw(&acc_meta, mx0 + 56.0, my0 + 100.0, 11.5, palette::active().muted, false);

        let dev_snap = self
            .device_login
            .as_ref()
            .and_then(|d| d.lock().ok().map(|g| g.clone()));

        let mut close_it = false;
        let mut start_device_flow: Option<String> = None;
        let mut cancel_device_flow = false;
        let mut do_refresh = false;
        let mut do_prism_import = false;
        let mut switch_offline: Option<String> = None;
        let mut copy_and_open: Option<(String, String)> = None;

        if let Some(am) = &mut self.account_modal {
            // Microsoft Sign-in Section
            let sy = my0 + 132.0;
            fonts.draw(t("account_ms_title"), mx0 + 24.0, sy + 12.0, 12.5, palette::active().accent, true);

            if let Some(dev) = dev_snap {
                draw_rounded_rect(mx0 + 24.0, sy + 22.0, mw - 48.0, 108.0, 12.0, palette::active().bg2);
                draw_rounded_rect_lines(mx0 + 24.0, sy + 22.0, mw - 48.0, 108.0, 12.0, 1.2, palette::active().accent);
                if let Some(code) = &dev.user_code {
                    fonts.draw_mono(code, mx0 + 40.0, sy + 58.0, 24.0, palette::active().accent3);
                    let uri = dev
                        .verification_uri
                        .clone()
                        .unwrap_or_else(|| "https://www.microsoft.com/link".to_string());
                    let b_x = mx0 + mw - 220.0;
                    let b_hov = point_in(mx, my, b_x, sy + 36.0, 180.0, 34.0);
                    draw_rounded_rect_gradient(b_x, sy + 36.0, 180.0, 34.0, 8.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
                    fonts.draw(t("action_copy_code"), b_x + 16.0, sy + 57.0, 12.0, palette::active().btn_ink, true);
                    if clicked && b_hov {
                        copy_and_open = Some((code.clone(), uri));
                    }
                }
                let mtxt = truncate_text(fonts, &dev.message, 12.0, false, mw - 80.0);
                fonts.draw(&mtxt, mx0 + 40.0, sy + 88.0, 12.0, palette::active().txt, false);

                let cx = mx0 + 40.0;
                let cy_b = sy + 98.0;
                let chov = point_in(mx, my, cx, cy_b, 110.0, 22.0);
                fonts.draw(t("action_cancel_signin"), cx, cy_b + 15.0, 11.5, if chov { palette::active().destructive } else { palette::active().muted }, true);
                if clicked && chov {
                    cancel_device_flow = true;
                }
            } else {
                fonts.draw(t("account_client_id"), mx0 + 24.0, sy + 34.0, 11.5, palette::active().muted, false);
                let box_y = sy + 42.0;
                let box_w = mw - 48.0;
                let active = am.active_field == 0;
                let hov = point_in(mx, my, mx0 + 24.0, box_y, box_w, 32.0);
                draw_rounded_rect(mx0 + 24.0, box_y, box_w, 32.0, 8.0, palette::active().bg2);
                draw_rounded_rect_lines(mx0 + 24.0, box_y, box_w, 32.0, 8.0, if active { 1.5 } else { 1.0 }, if active { palette::active().accent } else { palette::active().line2 });
                let caret = if active && ((self.time * 2.2) as i32 % 2 == 0) { "|" } else { "" };
                let shown = if am.client_id.is_empty() && !active {
                    t("account_client_id_optional").to_string()
                } else {
                    truncate_text(fonts, &format!("{}{}", am.client_id, caret), 12.0, false, box_w - 20.0)
                };
                fonts.draw_mono(&shown, mx0 + 34.0, box_y + 20.5, 11.5, if am.client_id.is_empty() && !active { palette::active().faint } else { palette::active().txt });
                if clicked && hov {
                    am.active_field = 0;
                }

                // 3 Microsoft action buttons
                let by = sy + 86.0;
                let b1_w = 176.0;
                let b1_hov = point_in(mx, my, mx0 + 24.0, by, b1_w, 34.0);
                draw_rounded_rect_gradient(mx0 + 24.0, by, b1_w, 34.0, 9.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
                fonts.draw(t("action_signin_ms"), mx0 + 40.0, by + 21.5, 12.5, palette::active().btn_ink, true);
                if clicked && b1_hov {
                    start_device_flow = Some(am.client_id.clone());
                }

                let b2_x = mx0 + 24.0 + b1_w + 10.0;
                let b2_w = 148.0;
                let b2_hov = point_in(mx, my, b2_x, by, b2_w, 34.0);
                draw_rounded_rect(b2_x, by, b2_w, 34.0, 9.0, if b2_hov { palette::active().surface_elevated } else { palette::active().surface2 });
                draw_rounded_rect_lines(b2_x, by, b2_w, 34.0, 9.0, 1.0, if b2_hov { palette::active().accent } else { palette::active().line2 });
                fonts.draw(t("action_refresh_session"), b2_x + 22.0, by + 21.5, 12.0, palette::active().txt, true);
                if clicked && b2_hov {
                    do_refresh = true;
                }

                let b3_x = b2_x + b2_w + 10.0;
                let b3_w = 168.0;
                let b3_hov = point_in(mx, my, b3_x, by, b3_w, 34.0);
                draw_rounded_rect(b3_x, by, b3_w, 34.0, 9.0, if b3_hov { palette::active().surface_elevated } else { palette::active().surface2 });
                draw_rounded_rect_lines(b3_x, by, b3_w, 34.0, 9.0, 1.0, if b3_hov { palette::active().accent } else { palette::active().line2 });
                fonts.draw(t("action_import_prism"), b3_x + 24.0, by + 21.5, 12.0, palette::active().accent3, true);
                if clicked && b3_hov {
                    do_prism_import = true;
                }
            }

            // Offline Dev Section
            let oy = my0 + 286.0;
            draw_line(mx0 + 24.0, oy - 10.0, mx0 + mw - 24.0, oy - 10.0, 1.0, palette::active().line);
            fonts.draw(t("account_offline_title"), mx0 + 24.0, oy + 12.0, 12.5, palette::active().accent, true);
            fonts.draw(t("account_username"), mx0 + 24.0, oy + 34.0, 11.5, palette::active().muted, false);

            let ob_y = oy + 42.0;
            let ob_w = mw - 220.0;
            let o_active = am.active_field == 1;
            let o_hov = point_in(mx, my, mx0 + 24.0, ob_y, ob_w, 34.0);
            draw_rounded_rect(mx0 + 24.0, ob_y, ob_w, 34.0, 8.0, palette::active().bg2);
            draw_rounded_rect_lines(mx0 + 24.0, ob_y, ob_w, 34.0, 8.0, if o_active { 1.5 } else { 1.0 }, if o_active { palette::active().accent } else { palette::active().line2 });
            let caret = if o_active && ((self.time * 2.2) as i32 % 2 == 0) { "|" } else { "" };
            fonts.draw(&format!("{}{}", am.offline_name, caret), mx0 + 36.0, ob_y + 22.0, 13.0, palette::active().txt, false);
            if clicked && o_hov {
                am.active_field = 1;
            }

            let obtn_x = mx0 + 24.0 + ob_w + 12.0;
            let obtn_w = 160.0;
            let obtn_hov = point_in(mx, my, obtn_x, ob_y, obtn_w, 34.0);
            draw_rounded_rect(obtn_x, ob_y, obtn_w, 34.0, 9.0, if obtn_hov { palette::active().surface_elevated } else { palette::active().surface2 });
            draw_rounded_rect_lines(obtn_x, ob_y, obtn_w, 34.0, 9.0, 1.0, if obtn_hov { palette::active().accent } else { palette::active().line2 });
            fonts.draw(t("action_use_offline"), obtn_x + 28.0, ob_y + 21.5, 12.5, palette::active().txt, true);
            if clicked && obtn_hov {
                switch_offline = Some(am.offline_name.clone());
            }

            // Close button
            let c_x = mx0 + mw - 118.0;
            let c_y = my0 + mh - 52.0;
            let c_hov = point_in(mx, my, c_x, c_y, 94.0, 34.0);
            draw_rounded_rect(c_x, c_y, 94.0, 34.0, 9.0, palette::active().surface2);
            draw_rounded_rect_lines(c_x, c_y, 94.0, 34.0, 9.0, 1.0, if c_hov { palette::active().accent } else { palette::active().line2 });
            let tw = fonts.measure(t("action_done"), 13.0, true).width;
            fonts.draw(t("action_done"), c_x + (94.0 - tw) * 0.5, c_y + 22.0, 13.0, palette::active().txt, true);
            if clicked && c_hov {
                close_it = true;
            }
        }

        if let Some((code, uri)) = copy_and_open {
            copy_to_clipboard(&code);
            open_url(&uri);
            self.push_toast(tf("toast_copied_code", &[&(code)]), palette::active().online);
        }
        if cancel_device_flow {
            if let Some(d) = &self.device_login {
                if let Ok(mut g) = d.lock() {
                    g.cancelled = true;
                }
            }
            self.device_login = None;
        }
        if let Some(cid) = start_device_flow {
            self.device_login = Some(start_device_code_login(cid));
        }
        if do_refresh {
            self.trigger_refresh_session(None);
        }
        if do_prism_import {
            if let Some(acc) = import_prism_account() {
                save_account(&acc);
                self.account = acc.clone();
                if let Some(am) = &mut self.account_modal {
                    am.client_id = acc.msa_client_id;
                    am.offline_name = acc.username.clone();
                }
                self.push_toast(
                    tf("toast_imported_ms_account", &[&(acc.username)]),
                    palette::active().online,
                );
            } else {
                self.push_toast(t("error_no_prism_account"), palette::active().destructive);
            }
        }
        if let Some(name) = switch_offline {
            let acc = create_offline_account(&name);
            if self.persist_changes {
                save_account(&acc);
            }
            self.account = acc.clone();
            self.push_toast(tf("toast_switched_offline", &[&(acc.username)]), palette::active().accent3);
        }
        if close_it {
            self.account_modal = None;
        }
    }

    // ========================================================================
    // Live Game Console & Crash Doctor Overlay
    // ========================================================================

    fn draw_console_overlay(
        &mut self,
        fonts: &Fonts,
        sw: f32,
        sh: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(0.0, 0.0, sw, sh, palette::active().scrim);

        let mw = (sw - 140.0).clamp(620.0, 920.0);
        let mh = (sh - 120.0).clamp(420.0, 580.0);
        let mx0 = (sw - mw) * 0.5;
        let my0 = (sh - mh) * 0.5;

        draw_rounded_rect(mx0, my0, mw, mh, 16.0, palette::active().surface);
        draw_rounded_rect_lines(mx0, my0, mw, mh, 16.0, 1.2, palette::active().line2);

        let sess = self.runner.snapshot();
        fonts.draw(t("console_title"), mx0 + 24.0, my0 + 34.0, 18.0, palette::active().txt, true);

        let status_str = match &sess {
            Some(s) if s.running => tf("console_line", &[&(s.title), &(s.pid), &(s.uptime_secs / 60), &(s.uptime_secs % 60)]),
            Some(s) => format!("{}  •  {}", s.title, s.status_text),
            None => t("console_empty").to_string(),
        };
        fonts.draw(
            &status_str,
            mx0 + 24.0,
            my0 + 54.0,
            12.0,
            if sess.as_ref().map(|s| s.running).unwrap_or(false) {
                palette::active().online
            } else {
                palette::active().muted
            },
            false,
        );

        let mut log_y = my0 + 68.0;

        // Crash Doctor banner if non-zero exit
        if let Some(crash) = sess.as_ref().and_then(|s| s.crash.as_ref()) {
            let bh = 68.0;
            draw_rounded_rect(mx0 + 24.0, log_y, mw - 48.0, bh, 10.0, palette::active().destructive_bg);
            draw_rounded_rect_lines(mx0 + 24.0, log_y, mw - 48.0, bh, 10.0, 1.2, palette::active().destructive);
            fonts.draw(
                &tf("console_crash", &[&(crash.code), &(crash.title)]),
                mx0 + 36.0,
                log_y + 22.0,
                13.0,
                palette::active().destructive,
                true,
            );
            fonts.draw(&crash.summary, mx0 + 36.0, log_y + 40.0, 11.5, palette::active().txt, false);
            fonts.draw(&tf("console_tip", &[&(crash.advice)]), mx0 + 36.0, log_y + 56.0, 11.5, palette::active().accent3, false);
            log_y += bh + 12.0;
        }

        // Monospace log viewport
        let log_h = (my0 + mh - 64.0 - log_y).max(120.0);
        draw_rounded_rect(mx0 + 24.0, log_y, mw - 48.0, log_h, 10.0, palette::active().bg);
        draw_rounded_rect_lines(mx0 + 24.0, log_y, mw - 48.0, log_h, 10.0, 1.0, palette::active().line);

        let line_h = 16.5;
        let max_lines = ((log_h - 18.0) / line_h) as usize;
        if let Some(s) = &sess {
            let start = s.logs.len().saturating_sub(max_lines);
            for (i, line) in s.logs[start..].iter().enumerate() {
                let col = if line.contains("[ERR]") || line.contains("ERROR") || line.contains("Exception") {
                    palette::active().destructive
                } else if line.contains("WARN") {
                    palette::active().accent3
                } else if line.starts_with("[TovieIT | SR]") {
                    palette::active().accent
                } else {
                    palette::active().muted
                };
                let shown = truncate_text(fonts, line, 11.0, false, mw - 76.0);
                fonts.draw_mono(&shown, mx0 + 36.0, log_y + 20.0 + i as f32 * line_h, 11.0, col);
            }
        } else {
            fonts.draw_mono(t("console_ready"),
                mx0 + 36.0,
                log_y + 24.0,
                11.5,
                palette::active().faint,
            );
        }

        // Bottom buttons
        let by = my0 + mh - 50.0;
        if sess.as_ref().map(|s| s.running).unwrap_or(false) {
            let stop_hov = point_in(mx, my, mx0 + 24.0, by, 118.0, 34.0);
            draw_rounded_rect(mx0 + 24.0, by, 118.0, 34.0, 9.0, palette::active().destructive_bg);
            draw_rounded_rect_lines(mx0 + 24.0, by, 118.0, 34.0, 9.0, 1.0, palette::active().destructive);
            fonts.draw(t("action_stop_game"), mx0 + 47.0, by + 21.5, 12.5, palette::active().destructive, true);
            if clicked && stop_hov {
                self.runner.stop_game();
                self.push_toast(t("toast_process_stopped"), palette::active().accent);
            }
        }

        let cp_x = mx0 + mw - 230.0;
        let cp_hov = point_in(mx, my, cp_x, by, 102.0, 34.0);
        draw_rounded_rect(cp_x, by, 102.0, 34.0, 9.0, palette::active().surface2);
        draw_rounded_rect_lines(cp_x, by, 102.0, 34.0, 9.0, 1.0, if cp_hov { palette::active().accent } else { palette::active().line2 });
        fonts.draw(t("action_copy_logs"), cp_x + 18.0, by + 21.5, 12.5, palette::active().txt, false);
        if clicked && cp_hov {
            if let Some(s) = &sess {
                copy_to_clipboard(&s.logs.join("\n"));
                self.push_toast(t("toast_logs_copied"), palette::active().online);
            }
        }

        let cl_x = mx0 + mw - 118.0;
        let cl_hov = point_in(mx, my, cl_x, by, 94.0, 34.0);
        draw_rounded_rect_gradient(cl_x, by, 94.0, 34.0, 9.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
        let tw = fonts.measure(t("action_close"), 13.0, true).width;
        fonts.draw(t("action_close"), cl_x + (94.0 - tw) * 0.5, by + 22.0, 13.0, palette::active().btn_ink, true);
        if clicked && cl_hov {
            self.show_console = false;
        }
    }

    // ========================================================================
    // Add / Edit Entry Modal
    // ========================================================================

    fn draw_modal(
        &mut self,
        fonts: &Fonts,
        sw: f32,
        sh: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(0.0, 0.0, sw, sh, palette::active().scrim);

        let mw = 510.0;
        let mh = 432.0;
        let mx0 = (sw - mw) * 0.5;
        let my0 = (sh - mh) * 0.5;

        draw_rounded_rect(mx0, my0, mw, mh, 18.0, palette::active().surface);
        draw_rounded_rect_lines(mx0, my0, mw, mh, 18.0, 1.2, palette::active().line2);

        draw_rounded_rect_gradient(
            mx0 + 24.0,
            my0 + 1.0,
            mw - 48.0,
            3.0,
            1.5,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );

        let is_edit = self.modal.as_ref().and_then(|m| m.editing_index).is_some();
        let heading = if is_edit {
            t("modal_configure_entry")
        } else {
            t("modal_add_entry")
        };
        fonts.draw(heading, mx0 + 24.0, my0 + 38.0, 19.0, palette::active().txt, true);

        let mut close_modal = false;
        let mut save_modal = false;
        let mut delete_idx: Option<usize> = None;

        if let Some(m) = &mut self.modal {
            let ky = my0 + 54.0;
            fonts.draw(t("console_type"), mx0 + 24.0, ky + 16.0, 12.0, palette::active().muted, false);
            let mut kx = mx0 + 82.0;
            for k in [EntryKind::Game, EntryKind::App, EntryKind::Server] {
                let lbl = k.label();
                let kw = fonts.measure(lbl, 11.0, true).width + 22.0;
                let active = m.kind == k;
                let hov = point_in(mx, my, kx, ky, kw, 26.0);
                if active {
                    draw_rounded_rect_gradient(kx, ky, kw, 26.0, 8.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
                    fonts.draw(lbl, kx + 11.0, ky + 17.0, 11.0, palette::active().btn_ink, true);
                } else {
                    draw_rounded_rect(kx, ky, kw, 26.0, 8.0, if hov { palette::active().surface_elevated } else { palette::active().surface2 });
                    draw_rounded_rect_lines(kx, ky, kw, 26.0, 8.0, 1.0, palette::active().line2);
                    fonts.draw(lbl, kx + 11.0, ky + 17.0, 11.0, palette::active().muted, true);
                }
                if clicked && hov {
                    m.kind = k;
                }
                kx += kw + 8.0;
            }

            let fields = [
                (t("modal_title_name"), m.name.clone(), t("modal_title_placeholder")),
                (t("modal_subtitle"), m.subtitle.clone(), t("modal_subtitle_placeholder")),
                (t("modal_version"), m.version.clone(), t("modal_version_placeholder")),
                (
                    if m.kind == EntryKind::Server {
                        t("modal_target")
                    } else {
                        "Game Directory, Local .exe Path or Web URL"
                    },
                    m.target.clone(),
                    if m.kind == EntryKind::Server {
                        t("modal_target_placeholder")
                    } else {
                        r"e.g. C:\Games\StillBell\StillBell.exe"
                    },
                ),
            ];

            let mut fy = my0 + 96.0;
            for (fi, (label, val, placeholder)) in fields.iter().enumerate() {
                fonts.draw(label, mx0 + 24.0, fy + 14.0, 12.0, palette::active().muted, false);
                let box_y = fy + 20.0;
                let box_w = mw - 48.0;
                let box_h = 36.0;
                let active = m.active_field == fi;
                let hov = point_in(mx, my, mx0 + 24.0, box_y, box_w, box_h);
                draw_rounded_rect(mx0 + 24.0, box_y, box_w, box_h, 9.0, palette::active().bg2);
                draw_rounded_rect_lines(
                    mx0 + 24.0,
                    box_y,
                    box_w,
                    box_h,
                    9.0,
                    if active { 1.5 } else { 1.0 },
                    if active {
                        palette::active().accent
                    } else if hov {
                        palette::active().line_strong
                    } else {
                        palette::active().line2
                    },
                );
                if val.is_empty() && !active {
                    fonts.draw(placeholder, mx0 + 36.0, box_y + 23.0, 12.5, palette::active().faint, false);
                } else {
                    let caret = if active && ((self.time * 2.2) as i32 % 2 == 0) { "|" } else { "" };
                    let shown = truncate_text(fonts, &format!("{}{}", val, caret), 13.0, false, box_w - 24.0);
                    fonts.draw(&shown, mx0 + 36.0, box_y + 23.0, 13.0, palette::active().txt, false);
                }
                if clicked && hov {
                    m.active_field = fi;
                }
                fy += 68.0;
            }

            let by = my0 + mh - 56.0;
            let save_x = mx0 + mw - 134.0;
            let save_hov = point_in(mx, my, save_x, by, 110.0, 36.0);
            draw_rounded_rect_gradient(save_x, by, 110.0, 36.0, 9.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
            let slbl = t("action_save");
            let tw = fonts.measure(slbl, 13.5, true).width;
            fonts.draw(slbl, save_x + (110.0 - tw) * 0.5, by + 23.0, 13.5, palette::active().btn_ink, true);
            if clicked && save_hov {
                save_modal = true;
            }

            let cancel_x = save_x - 104.0;
            let cancel_hov = point_in(mx, my, cancel_x, by, 94.0, 36.0);
            draw_rounded_rect(cancel_x, by, 94.0, 36.0, 9.0, palette::active().surface2);
            draw_rounded_rect_lines(cancel_x, by, 94.0, 36.0, 9.0, 1.0, palette::active().line2);
            let clbl = t("action_cancel");
            let tw = fonts.measure(clbl, 13.0, false).width;
            fonts.draw(clbl, cancel_x + (94.0 - tw) * 0.5, by + 23.0, 13.0, palette::active().muted, false);
            if clicked && cancel_hov {
                close_modal = true;
            }

            if let Some(eidx) = m.editing_index {
                let del_x = mx0 + 24.0;
                let del_hov = point_in(mx, my, del_x, by, 96.0, 36.0);
                draw_rounded_rect(del_x, by, 96.0, 36.0, 9.0, palette::active().surface2);
                draw_rounded_rect_lines(
                    del_x,
                    by,
                    96.0,
                    36.0,
                    9.0,
                    1.0,
                    if del_hov { palette::active().destructive } else { palette::active().line2 },
                );
                let dlbl = t("action_remove");
                let tw = fonts.measure(dlbl, 12.5, true).width;
                fonts.draw(dlbl, del_x + (96.0 - tw) * 0.5, by + 23.0, 12.5, palette::active().destructive, true);
                if clicked && del_hov {
                    delete_idx = Some(eidx);
                }
            }
        }

        if close_modal {
            self.modal = None;
        } else if save_modal {
            self.commit_modal();
        } else if let Some(eidx) = delete_idx {
            if self.entries.len() > 1 && eidx < self.entries.len() {
                let removed = self.entries.remove(eidx);
                self.selected_id = self.entries[0].id.clone();
                self.modal = None;
                self.save();
                self.push_toast(tf("toast_removed", &[&(removed.name)]), palette::active().accent);
            } else {
                self.push_toast(t("error_keep_one"), palette::active().destructive);
            }
        }
    }

    // ========================================================================
    // StillBell Dev Build Access Code Modal
    // ========================================================================

    fn draw_dev_code_modal(
        &mut self,
        fonts: &Fonts,
        sw: f32,
        sh: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(0.0, 0.0, sw, sh, palette::active().scrim);

        let mw = 540.0;
        let mh = 354.0;
        let mx0 = (sw - mw) * 0.5;
        let my0 = (sh - mh) * 0.5;

        draw_rounded_rect(mx0, my0, mw, mh, 18.0, palette::active().surface);
        draw_rounded_rect_lines(mx0, my0, mw, mh, 18.0, 1.3, palette::active().line2);
        draw_rounded_rect_gradient(
            mx0 + 24.0,
            my0 + 1.0,
            mw - 48.0,
            3.0,
            1.5,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );

        fonts.draw(t("devcode_title"),
            mx0 + 24.0,
            my0 + 38.0,
            20.0,
            palette::active().txt,
            true,
        );

        let unlocked = self.stillbell_has_dev_code();
        let badge_txt = if unlocked {
            tf("devcode_unlocked", &[&(self.config
                    .stillbell_tester_label
                    .as_deref()
                    .unwrap_or(t("badge_playtester")))])
        } else {
            t("devcode_locked").to_string()
        };
        let bw = fonts.measure(&badge_txt, 10.5, true).width + 22.0;
        let bx = mx0 + mw - 24.0 - bw;
        draw_rounded_rect(
            bx,
            my0 + 20.0,
            bw,
            22.0,
            11.0,
            if unlocked { palette::active().online_bg } else { palette::active().update_bg },
        );
        draw_rounded_rect_lines(
            bx,
            my0 + 20.0,
            bw,
            22.0,
            11.0,
            1.0,
            if unlocked { palette::active().online } else { palette::active().accent3 },
        );
        fonts.draw(
            &badge_txt,
            bx + 11.0,
            my0 + 34.5,
            10.5,
            if unlocked { palette::active().online } else { palette::active().accent3 },
            true,
        );

        fonts.draw(t("devcode_body_1"),
            mx0 + 24.0,
            my0 + 66.0,
            12.5,
            palette::active().muted,
            false,
        );
        fonts.draw(t("devcode_body_2"),
            mx0 + 24.0,
            my0 + 84.0,
            12.5,
            palette::active().muted,
            false,
        );
        fonts.draw(t("devcode_body_3"),
            mx0 + 24.0,
            my0 + 102.0,
            12.5,
            palette::active().muted,
            false,
        );

        // Info strip showing MC account that will be auto-whitelisted
        let info_y = my0 + 118.0;
        draw_rounded_rect(mx0 + 24.0, info_y, mw - 48.0, 34.0, 9.0, palette::active().bg2);
        draw_rounded_rect_lines(mx0 + 24.0, info_y, mw - 48.0, 34.0, 9.0, 1.0, palette::active().line);
        let acct_line = tf("account_whitelist_line", &[&(self.account.username), &(STILLBELL_TEST_SERVER_ADDR)]);
        fonts.draw(&acct_line, mx0 + 36.0, info_y + 21.5, 11.5, palette::active().accent3, false);

        let mut do_verify = false;
        let mut do_close = false;
        let mut do_clear = false;

        if let Some(m) = &mut self.dev_code_modal {
            let fy = my0 + 170.0;
            fonts.draw(t("devcode_label"), mx0 + 24.0, fy, 12.0, palette::active().muted, false);

            let box_y = fy + 10.0;
            let paste_w = 78.0;
            let box_w = mw - 48.0 - paste_w - 8.0;
            draw_rounded_rect(mx0 + 24.0, box_y, box_w, 38.0, 9.0, palette::active().bg2);
            draw_rounded_rect_lines(mx0 + 24.0, box_y, box_w, 38.0, 9.0, 1.5, palette::active().accent);

            if m.code_input.is_empty() {
                fonts.draw(t("devcode_placeholder"), mx0 + 36.0, box_y + 24.0, 13.5, palette::active().faint, false);
            } else {
                let caret = if !m.verifying && ((self.time * 2.2) as i32 % 2 == 0) { "|" } else { "" };
                fonts.draw_mono(
                    &format!("{}{}", m.code_input, caret),
                    mx0 + 36.0,
                    box_y + 24.0,
                    13.5,
                    palette::active().txt,
                );
            }

            let px = mx0 + 24.0 + box_w + 8.0;
            let p_hov = point_in(mx, my, px, box_y, paste_w, 38.0);
            draw_rounded_rect(
                px,
                box_y,
                paste_w,
                38.0,
                9.0,
                if p_hov { palette::active().surface_elevated } else { palette::active().surface2 },
            );
            draw_rounded_rect_lines(
                px,
                box_y,
                paste_w,
                38.0,
                9.0,
                1.0,
                if p_hov { palette::active().accent } else { palette::active().line2 },
            );
            let plbl = t("action_paste");
            let tw = fonts.measure(plbl, 12.5, true).width;
            fonts.draw(plbl, px + (paste_w - tw) * 0.5, box_y + 24.0, 12.5, palette::active().txt, true);
            if clicked && p_hov && !m.verifying {
                if let Some(clip) = read_clipboard_text() {
                    let clean: String = clip
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                        .take(40)
                        .collect();
                    m.code_input = clean.to_ascii_uppercase();
                }
            }

            if let Some(msg) = &m.status_message {
                let lines = wrap_lines(fonts, msg, 11.5, mw - 48.0, 2);
                let col = if m.status_is_error {
                    palette::active().destructive
                } else {
                    palette::active().accent3
                };
                for (i, line) in lines.iter().enumerate() {
                    fonts.draw(line, mx0 + 24.0, box_y + 58.0 + i as f32 * 16.0, 11.5, col, false);
                }
            }

            // Bottom buttons
            let by = my0 + mh - 56.0;
            if unlocked {
                let clr_hov = point_in(mx, my, mx0 + 24.0, by, 112.0, 36.0);
                draw_rounded_rect(mx0 + 24.0, by, 112.0, 36.0, 9.0, palette::active().surface2);
                draw_rounded_rect_lines(
                    mx0 + 24.0,
                    by,
                    112.0,
                    36.0,
                    9.0,
                    1.0,
                    if clr_hov { palette::active().destructive } else { palette::active().line2 },
                );
                let lbl = t("action_remove_code");
                let tw = fonts.measure(lbl, 12.0, true).width;
                fonts.draw(lbl, mx0 + 24.0 + (112.0 - tw) * 0.5, by + 23.0, 12.0, palette::active().destructive, true);
                if clicked && clr_hov && !m.verifying {
                    do_clear = true;
                }
            }

            let ok_w = 152.0;
            let ok_x = mx0 + mw - 24.0 - ok_w;
            let ok_hov = point_in(mx, my, ok_x, by, ok_w, 36.0);
            draw_rounded_rect_gradient(
                ok_x,
                by,
                ok_w,
                36.0,
                9.0,
                palette::active().accent3,
                palette::active().accent,
                palette::active().accent2,
            );
            let ok_lbl = if m.verifying { t("devcode_verifying_btn") } else { t("devcode_verify") };
            let tw = fonts.measure(ok_lbl, 13.0, true).width;
            fonts.draw(ok_lbl, ok_x + (ok_w - tw) * 0.5, by + 23.0, 13.0, palette::active().btn_ink, true);
            if clicked && ok_hov && !m.verifying {
                do_verify = true;
            }

            let cancel_x = ok_x - 102.0;
            let cancel_hov = point_in(mx, my, cancel_x, by, 92.0, 36.0);
            draw_rounded_rect(cancel_x, by, 92.0, 36.0, 9.0, palette::active().surface2);
            draw_rounded_rect_lines(cancel_x, by, 92.0, 36.0, 9.0, 1.0, palette::active().line2);
            let tw = fonts.measure(t("action_cancel"), 13.0, false).width;
            fonts.draw(t("action_cancel"), cancel_x + (92.0 - tw) * 0.5, by + 23.0, 13.0, palette::active().muted, false);
            if clicked && cancel_hov {
                do_close = true;
            }
        }

        if do_close {
            self.dev_code_modal = None;
        } else if do_clear {
            self.config.stillbell_dev_code = None;
            self.config.stillbell_tester_label = None;
            self.stillbell_needs_code = true;
            self.remote_manifests.remove("stillbell");
            self.dev_code_modal = None;
            self.save();
            self.push_toast(t("toast_dev_code_removed"), palette::active().accent);
        } else if do_verify {
            self.submit_dev_code_modal();
        }
    }

    // ========================================================================
    // StillBell Feedback -> GitHub Issues Modal
    // ========================================================================

    fn draw_feedback_modal(
        &mut self,
        fonts: &Fonts,
        sw: f32,
        sh: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(0.0, 0.0, sw, sh, palette::active().scrim);

        let mw = 600.0;
        let mh = 516.0;
        let mx0 = (sw - mw) * 0.5;
        let my0 = (sh - mh) * 0.5;

        draw_rounded_rect(mx0, my0, mw, mh, 18.0, palette::active().surface);
        draw_rounded_rect_lines(mx0, my0, mw, mh, 18.0, 1.3, palette::active().line2);
        draw_rounded_rect_gradient(
            mx0 + 24.0,
            my0 + 1.0,
            mw - 48.0,
            3.0,
            1.5,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );

        fonts.draw(t("action_send_feedback"), mx0 + 24.0, my0 + 38.0, 20.0, palette::active().txt, true);
        fonts.draw(t("feedback_sub"),
            mx0 + 24.0,
            my0 + 58.0,
            12.0,
            palette::active().muted,
            false,
        );

        let mut do_submit = false;
        let mut do_close = false;
        let mut open_code_instead = false;
        let has_code = self.stillbell_has_dev_code() || !self.persist_changes;

        if let Some(m) = &mut self.feedback_modal {
            // Category pills
            let cy = my0 + 74.0;
            fonts.draw(t("feedback_category"), mx0 + 24.0, cy + 16.0, 12.0, palette::active().muted, false);
            let mut cx = mx0 + 96.0;
            for cat in FeedbackCategory::ALL {
                let lbl = cat.label();
                let cw = fonts.measure(lbl, 11.5, true).width + 20.0;
                let active = m.category == cat;
                let hov = point_in(mx, my, cx, cy, cw, 26.0);
                if active {
                    draw_rounded_rect_gradient(cx, cy, cw, 26.0, 8.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
                    fonts.draw(lbl, cx + 10.0, cy + 17.0, 11.5, palette::active().btn_ink, true);
                } else {
                    draw_rounded_rect(cx, cy, cw, 26.0, 8.0, if hov { palette::active().surface_elevated } else { palette::active().surface2 });
                    draw_rounded_rect_lines(cx, cy, cw, 26.0, 8.0, 1.0, palette::active().line2);
                    fonts.draw(lbl, cx + 10.0, cy + 17.0, 11.5, palette::active().txt, false);
                }
                if clicked && hov && !m.submitting {
                    m.category = cat;
                }
                cx += cw + 7.0;
            }

            // Title field (active_field == 0)
            let t_y = my0 + 114.0;
            fonts.draw(t("feedback_short_title"), mx0 + 24.0, t_y + 12.0, 12.0, palette::active().muted, false);
            let t_box = t_y + 18.0;
            let bw = mw - 48.0;
            let t_active = m.active_field == 0;
            let t_hov = point_in(mx, my, mx0 + 24.0, t_box, bw, 36.0);
            draw_rounded_rect(mx0 + 24.0, t_box, bw, 36.0, 9.0, palette::active().bg2);
            draw_rounded_rect_lines(
                mx0 + 24.0,
                t_box,
                bw,
                36.0,
                9.0,
                if t_active { 1.5 } else { 1.0 },
                if t_active { palette::active().accent } else if t_hov { palette::active().line_strong } else { palette::active().line2 },
            );
            if m.title.is_empty() && !t_active {
                fonts.draw(t("feedback_title_example"), mx0 + 36.0, t_box + 23.0, 12.5, palette::active().faint, false);
            } else {
                let caret = if t_active && ((self.time * 2.2) as i32 % 2 == 0) { "|" } else { "" };
                let shown = truncate_text(fonts, &format!("{}{}", m.title, caret), 13.0, false, bw - 24.0);
                fonts.draw(&shown, mx0 + 36.0, t_box + 23.0, 13.0, palette::active().txt, false);
            }
            if clicked && t_hov {
                m.active_field = 0;
            }

            // Description multi-line field (active_field == 1)
            let d_y = my0 + 180.0;
            fonts.draw(t("feedback_details"), mx0 + 24.0, d_y + 12.0, 12.0, palette::active().muted, false);
            let d_box = d_y + 18.0;
            let d_h = 128.0;
            let d_active = m.active_field == 1;
            let d_hov = point_in(mx, my, mx0 + 24.0, d_box, bw, d_h);
            draw_rounded_rect(mx0 + 24.0, d_box, bw, d_h, 9.0, palette::active().bg2);
            draw_rounded_rect_lines(
                mx0 + 24.0,
                d_box,
                bw,
                d_h,
                9.0,
                if d_active { 1.5 } else { 1.0 },
                if d_active { palette::active().accent } else if d_hov { palette::active().line_strong } else { palette::active().line2 },
            );
            if m.description.is_empty() && !d_active {
                fonts.draw(t("feedback_details_example"), mx0 + 36.0, d_box + 24.0, 12.5, palette::active().faint, false);
            } else {
                let caret = if d_active && ((self.time * 2.2) as i32 % 2 == 0) { "|" } else { "" };
                let display = format!("{}{}", m.description, caret);
                let mut wrapped: Vec<String> = Vec::new();
                for para in display.split('\n') {
                    if para.is_empty() {
                        wrapped.push(String::new());
                    } else {
                        wrapped.extend(wrap_lines(fonts, para, 12.5, bw - 24.0, 6));
                    }
                }
                let start = wrapped.len().saturating_sub(6);
                for (li, line) in wrapped[start..].iter().enumerate() {
                    fonts.draw(line, mx0 + 36.0, d_box + 24.0 + li as f32 * 18.5, 12.5, palette::active().txt, false);
                }
            }
            if clicked && d_hov {
                m.active_field = 1;
            }

            // Tester name field (active_field == 2)
            let n_y = my0 + 338.0;
            fonts.draw(t("feedback_name"), mx0 + 24.0, n_y + 12.0, 12.0, palette::active().muted, false);
            let n_box = n_y + 18.0;
            let n_w = 240.0;
            let n_active = m.active_field == 2;
            let n_hov = point_in(mx, my, mx0 + 24.0, n_box, n_w, 34.0);
            draw_rounded_rect(mx0 + 24.0, n_box, n_w, 34.0, 9.0, palette::active().bg2);
            draw_rounded_rect_lines(
                mx0 + 24.0,
                n_box,
                n_w,
                34.0,
                9.0,
                if n_active { 1.5 } else { 1.0 },
                if n_active { palette::active().accent } else if n_hov { palette::active().line_strong } else { palette::active().line2 },
            );
            let caret = if n_active && ((self.time * 2.2) as i32 % 2 == 0) { "|" } else { "" };
            let shown_name = truncate_text(fonts, &format!("{}{}", m.tester_name, caret), 12.5, false, n_w - 20.0);
            fonts.draw(&shown_name, mx0 + 34.0, n_box + 22.0, 12.5, palette::active().txt, false);
            if clicked && n_hov {
                m.active_field = 2;
            }

            // Attach sanitized logs toggle on the right of Tester Name
            let tog_x = mx0 + 284.0;
            fonts.draw(t("feedback_attach"), tog_x + 54.0, n_box + 21.5, 11.5, palette::active().txt, false);
            if draw_toggle(tog_x, n_box + 5.0, m.attach_logs, mx, my, clicked) && !m.submitting {
                m.attach_logs = !m.attach_logs;
            }

            // Status / warning banner
            let st_y = my0 + 412.0;
            if !has_code {
                fonts.draw(t("feedback_need_code"),
                    mx0 + 24.0,
                    st_y + 12.0,
                    12.0,
                    palette::active().accent3,
                    false,
                );
            } else if let Some(msg) = &m.status_message {
                let col = if m.status_is_error {
                    palette::active().destructive
                } else {
                    palette::active().accent3
                };
                let shown = truncate_text(fonts, msg, 12.0, false, bw);
                fonts.draw(&shown, mx0 + 24.0, st_y + 12.0, 12.0, col, false);
            } else {
                fonts.draw(t("feedback_privacy"),
                    mx0 + 24.0,
                    st_y + 12.0,
                    11.0,
                    palette::active().faint,
                    false,
                );
            }

            // Bottom buttons
            let by = my0 + mh - 56.0;
            let sub_w = 172.0;
            let sub_x = mx0 + mw - 24.0 - sub_w;
            let sub_hov = point_in(mx, my, sub_x, by, sub_w, 36.0);
            draw_rounded_rect_gradient(sub_x, by, sub_w, 36.0, 9.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
            let slbl = if !has_code {
                t("feedback_enter_devcode")
            } else if m.submitting {
                t("feedback_submitting")
            } else {
                t("feedback_submit")
            };
            let tw = fonts.measure(slbl, 13.0, true).width;
            fonts.draw(slbl, sub_x + (sub_w - tw) * 0.5, by + 23.0, 13.0, palette::active().btn_ink, true);
            if clicked && sub_hov && !m.submitting {
                if has_code {
                    do_submit = true;
                } else {
                    open_code_instead = true;
                }
            }

            let cancel_x = sub_x - 102.0;
            let cancel_hov = point_in(mx, my, cancel_x, by, 92.0, 36.0);
            draw_rounded_rect(cancel_x, by, 92.0, 36.0, 9.0, palette::active().surface2);
            draw_rounded_rect_lines(cancel_x, by, 92.0, 36.0, 9.0, 1.0, palette::active().line2);
            let tw = fonts.measure(t("action_cancel"), 13.0, false).width;
            fonts.draw(t("action_cancel"), cancel_x + (92.0 - tw) * 0.5, by + 23.0, 13.0, palette::active().muted, false);
            if clicked && cancel_hov {
                do_close = true;
            }
        }

        if do_close {
            self.feedback_modal = None;
        } else if open_code_instead {
            self.feedback_modal = None;
            self.open_dev_code_modal(Some(t("devcode_modal_short")));
        } else if do_submit {
            self.submit_feedback_modal();
        }
    }

    // ========================================================================
    // Report a problem -> GitHub issue form (with copy fallback)
    // ========================================================================

    fn draw_report_modal(
        &mut self,
        fonts: &Fonts,
        sw: f32,
        sh: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        draw_rectangle(0.0, 0.0, sw, sh, palette::active().scrim);

        let mw = 760.0_f32;
        let mh = 640.0_f32.min(sh - 16.0);
        let mx0 = ((sw - mw) * 0.5).round();
        let my0 = ((sh - mh) * 0.5).round();

        draw_rounded_rect(mx0, my0, mw, mh, 18.0, palette::active().surface);
        draw_rounded_rect_lines(mx0, my0, mw, mh, 18.0, 1.3, palette::active().line2);
        draw_rounded_rect_gradient(
            mx0 + 24.0,
            my0 + 1.0,
            mw - 48.0,
            3.0,
            1.5,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );

        let mut action_create = false;
        let mut action_close = false;
        let mut action_copy = false;
        let mut action_back = false;
        let mut toggle_logs = false;

        if let Some(m) = &mut self.report_modal {
            if m.dirty {
                let cpl = mono_chars_per_line(fonts, 10.5, mw - 48.0 - 28.0);
                m.rows_form = mono_rows(&report::readable_preview(&m.preview.body), cpl);
                m.rows_fallback = match &m.fallback {
                    Some(fb) => mono_rows(&fb.plain_text(), cpl),
                    None => Vec::new(),
                };
                m.dirty = false;
            }
            let by = my0 + mh - 54.0;

            if m.fallback.is_some() {
                // Copy fallback: the same title and body, ready to paste.
                fonts.draw(
                    t("report_fallback_title"),
                    mx0 + 24.0,
                    my0 + 38.0,
                    20.0,
                    palette::active().txt,
                    true,
                );
                fonts.draw(
                    t("report_fallback_why"),
                    mx0 + 24.0,
                    my0 + 60.0,
                    12.0,
                    palette::active().muted,
                    false,
                );
                let paste_lbl = t("report_fallback_paste");
                fonts.draw(paste_lbl, mx0 + 24.0, my0 + 80.0, 12.0, palette::active().muted, false);
                let paste_w = fonts.measure(paste_lbl, 12.0, false).width;
                fonts.draw(
                    report::ISSUES_PAGE_URL,
                    mx0 + 24.0 + paste_w + 6.0,
                    my0 + 80.0,
                    12.0,
                    palette::active().accent3,
                    true,
                );

                let box_x = mx0 + 24.0;
                let box_y = my0 + 94.0;
                let box_w = mw - 48.0;
                let box_h = (mh - 94.0 - 106.0).max(120.0);
                draw_rounded_rect(box_x, box_y, box_w, box_h, 12.0, palette::active().bg2);
                draw_rounded_rect_lines(box_x, box_y, box_w, box_h, 12.0, 1.0, palette::active().line2);
                let view_h = box_h - 20.0;
                let total_h = m.rows_fallback.len() as f32 * 15.0;
                let max_scroll = (total_h - view_h).max(0.0);
                m.scroll_y = m.scroll_y.clamp(0.0, max_scroll);
                clip_push(box_x, box_y, box_w, box_h);
                let first = (m.scroll_y / 15.0).floor() as usize;
                let count = (view_h / 15.0).ceil() as usize + 1;
                for (i, row) in m.rows_fallback.iter().enumerate().skip(first).take(count) {
                    let ry = box_y + 16.0 + i as f32 * 15.0 - m.scroll_y;
                    fonts.draw_mono(row, box_x + 14.0, ry, 10.5, palette::active().txt);
                }
                clip_pop();
                if max_scroll > 1.0 {
                    let track_x = box_x + box_w - 8.0;
                    let track_y = box_y + 10.0;
                    let track_h = box_h - 20.0;
                    draw_rounded_rect(track_x, track_y, 3.0, track_h, 1.5, palette::active().surface2);
                    let thumb_h = (track_h * (view_h / total_h.max(1.0))).clamp(24.0, track_h);
                    let thumb_y = track_y + (track_h - thumb_h) * (m.scroll_y / max_scroll);
                    draw_rounded_rect(track_x, thumb_y, 3.0, thumb_h, 1.5, palette::active().accent);
                }

                if let Some((msg, is_err)) = &m.status {
                    fonts.draw(
                        msg,
                        mx0 + 24.0,
                        my0 + mh - 74.0,
                        11.5,
                        if *is_err { palette::active().destructive } else { palette::active().accent3 },
                        false,
                    );
                } else {
                    fonts.draw(
                        t("report_never_posts"),
                        mx0 + 24.0,
                        my0 + mh - 74.0,
                        11.5,
                        palette::active().muted,
                        false,
                    );
                }

                // Copy: puts the title and body on the clipboard.
                let copy_w = 148.0;
                let copy_x = mx0 + mw - 24.0 - copy_w;
                let copy_hov = point_in(mx, my, copy_x, by, copy_w, 36.0);
                draw_rounded_rect_gradient(
                    copy_x,
                    by,
                    copy_w,
                    36.0,
                    9.0,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
                let copy_lbl = t("report_copy_btn");
                let copy_tw = fonts.measure(copy_lbl, 13.0, true).width;
                fonts.draw(
                    copy_lbl,
                    copy_x + (copy_w - copy_tw) * 0.5,
                    by + 23.0,
                    13.0,
                    palette::active().btn_ink,
                    true,
                );
                if clicked && copy_hov {
                    action_copy = true;
                }

                // Back to the form.
                let back_w = 96.0;
                let back_x = copy_x - back_w - 10.0;
                let back_hov = point_in(mx, my, back_x, by, back_w, 36.0);
                draw_rounded_rect(
                    back_x,
                    by,
                    back_w,
                    36.0,
                    9.0,
                    if back_hov { palette::active().surface_elevated } else { palette::active().surface2 },
                );
                draw_rounded_rect_lines(
                    back_x,
                    by,
                    back_w,
                    36.0,
                    9.0,
                    1.0,
                    if back_hov { palette::active().accent } else { palette::active().line2 },
                );
                let back_lbl = t("report_back_btn");
                let back_tw = fonts.measure(back_lbl, 12.5, true).width;
                fonts.draw(
                    back_lbl,
                    back_x + (back_w - back_tw) * 0.5,
                    by + 23.0,
                    12.5,
                    palette::active().txt,
                    true,
                );
                if clicked && back_hov {
                    action_back = true;
                }

                // Close.
                let cl_w = 92.0;
                let cl_x = mx0 + 24.0;
                let cl_hov = point_in(mx, my, cl_x, by, cl_w, 36.0);
                draw_rounded_rect(cl_x, by, cl_w, 36.0, 9.0, palette::active().surface2);
                draw_rounded_rect_lines(cl_x, by, cl_w, 36.0, 9.0, 1.0, palette::active().line2);
                let cl_lbl = t("action_close");
                let cl_tw = fonts.measure(cl_lbl, 13.0, false).width;
                fonts.draw(
                    cl_lbl,
                    cl_x + (cl_w - cl_tw) * 0.5,
                    by + 23.0,
                    13.0,
                    palette::active().muted,
                    false,
                );
                if clicked && cl_hov {
                    action_close = true;
                }
            } else {
                // Form: what went wrong, the log checkbox and the full preview.
                fonts.draw(t("report_title"), mx0 + 24.0, my0 + 38.0, 20.0, palette::active().txt, true);
                fonts.draw(
                    t("report_sub"),
                    mx0 + 24.0,
                    my0 + 58.0,
                    12.0,
                    palette::active().muted,
                    false,
                );

                let bw = mw - 48.0;
                fonts.draw(
                    t("report_problem_label"),
                    mx0 + 24.0,
                    my0 + 84.0,
                    12.0,
                    palette::active().muted,
                    false,
                );
                let pbox_y = my0 + 92.0;
                let pbox_h = 62.0;
                let pbox_hov = point_in(mx, my, mx0 + 24.0, pbox_y, bw, pbox_h);
                draw_rounded_rect(mx0 + 24.0, pbox_y, bw, pbox_h, 9.0, palette::active().bg2);
                draw_rounded_rect_lines(
                    mx0 + 24.0,
                    pbox_y,
                    bw,
                    pbox_h,
                    9.0,
                    1.5,
                    if pbox_hov { palette::active().accent } else { palette::active().accent2 },
                );
                let caret = if (self.time * 2.2) as i32 % 2 == 0 { "|" } else { "" };
                if m.problem.is_empty() {
                    fonts.draw(
                        t("report_problem_ph"),
                        mx0 + 36.0,
                        pbox_y + 24.0,
                        12.5,
                        palette::active().faint,
                        false,
                    );
                } else {
                    let wrapped = wrap_lines(
                        fonts,
                        &format!("{}{}", m.problem, caret),
                        12.5,
                        bw - 24.0,
                        2,
                    );
                    for (i, line) in wrapped.iter().enumerate() {
                        fonts.draw(
                            line,
                            mx0 + 36.0,
                            pbox_y + 24.0 + i as f32 * 19.0,
                            12.5,
                            palette::active().txt,
                            false,
                        );
                    }
                }

                // Checkbox: include my logs.
                let cb_x = mx0 + 24.0;
                let cb_y = my0 + 166.0;
                let cb = 18.0;
                let cb_hov = point_in(mx, my, cb_x - 2.0, cb_y - 3.0, bw, 24.0);
                draw_rounded_rect(
                    cb_x,
                    cb_y,
                    cb,
                    cb,
                    5.0,
                    if m.include_logs { palette::active().accent } else { palette::active().bg2 },
                );
                draw_rounded_rect_lines(
                    cb_x,
                    cb_y,
                    cb,
                    cb,
                    5.0,
                    1.0,
                    if cb_hov {
                        palette::active().accent3
                    } else if m.include_logs {
                        palette::active().accent
                    } else {
                        palette::active().line_strong
                    },
                );
                if m.include_logs {
                    draw_line(cb_x + 4.0, cb_y + 9.5, cb_x + 7.5, cb_y + 13.0, 2.0, palette::active().btn_ink);
                    draw_line(cb_x + 7.5, cb_y + 13.0, cb_x + 14.0, cb_y + 5.0, 2.0, palette::active().btn_ink);
                }
                fonts.draw(
                    t("report_include_logs"),
                    cb_x + 28.0,
                    cb_y + 14.0,
                    12.0,
                    palette::active().txt,
                    false,
                );
                if clicked && cb_hov {
                    toggle_logs = true;
                }

                // What is not included, in one line.
                let ni = truncate_text(fonts, t("report_not_included"), 11.0, false, bw);
                fonts.draw(&ni, mx0 + 24.0, my0 + 204.0, 11.0, palette::active().muted, false);

                // Preview header: link length and whether the log was cut.
                fonts.draw(
                    t("report_sent_title"),
                    mx0 + 24.0,
                    my0 + 228.0,
                    12.5,
                    palette::active().accent,
                    true,
                );
                let sent_w = fonts.measure(t("report_sent_title"), 12.5, true).width;
                if m.preview.log_cut {
                    let cut_lbl = tf("report_log_cut_hint", &[&(m.preview.log_kept)]);
                    fonts.draw(
                        &cut_lbl,
                        mx0 + 24.0 + sent_w + 12.0,
                        my0 + 228.0,
                        11.0,
                        palette::active().accent3,
                        false,
                    );
                }
                let size_lbl = tf("report_link_size", &[&(m.preview.url.chars().count())]);
                let size_w = fonts.measure_mono(&size_lbl, 10.5).width;
                fonts.draw_mono(
                    &size_lbl,
                    mx0 + mw - 24.0 - size_w,
                    my0 + 228.0,
                    10.5,
                    if m.preview.url.is_empty() {
                        palette::active().destructive
                    } else {
                        palette::active().faint
                    },
                );

                let box_x = mx0 + 24.0;
                let box_y = my0 + 238.0;
                let box_w = mw - 48.0;
                let box_h = (mh - 238.0 - 112.0).max(120.0).min(REPORT_VIEW_H);
                draw_rounded_rect(box_x, box_y, box_w, box_h, 12.0, palette::active().bg2);
                draw_rounded_rect_lines(box_x, box_y, box_w, box_h, 12.0, 1.0, palette::active().line2);
                let view_h = box_h - 20.0;
                let total_h = m.rows_form.len() as f32 * 15.0;
                let max_scroll = (total_h - view_h).max(0.0);
                m.scroll_y = m.scroll_y.clamp(0.0, max_scroll);
                clip_push(box_x, box_y, box_w, box_h);
                let first = (m.scroll_y / 15.0).floor() as usize;
                let count = (view_h / 15.0).ceil() as usize + 1;
                for (i, row) in m.rows_form.iter().enumerate().skip(first).take(count) {
                    let ry = box_y + 16.0 + i as f32 * 15.0 - m.scroll_y;
                    fonts.draw_mono(row, box_x + 14.0, ry, 10.5, palette::active().txt);
                }
                clip_pop();
                if max_scroll > 1.0 {
                    let track_x = box_x + box_w - 8.0;
                    let track_y = box_y + 10.0;
                    let track_h = box_h - 20.0;
                    draw_rounded_rect(track_x, track_y, 3.0, track_h, 1.5, palette::active().surface2);
                    let thumb_h = (track_h * (view_h / total_h.max(1.0))).clamp(24.0, track_h);
                    let thumb_y = track_y + (track_h - thumb_h) * (m.scroll_y / max_scroll);
                    draw_rounded_rect(track_x, thumb_y, 3.0, thumb_h, 1.5, palette::active().accent);
                }

                // Status line: an error, or that nothing is posted by itself.
                if let Some((msg, is_err)) = &m.status {
                    let shown = truncate_text(fonts, msg, 11.5, false, bw);
                    fonts.draw(
                        &shown,
                        mx0 + 24.0,
                        my0 + mh - 74.0,
                        11.5,
                        if *is_err { palette::active().destructive } else { palette::active().accent3 },
                        false,
                    );
                } else {
                    fonts.draw(
                        t("report_never_posts"),
                        mx0 + 24.0,
                        my0 + mh - 74.0,
                        11.5,
                        palette::active().muted,
                        false,
                    );
                }

                // Create GitHub issue (primary) and Cancel.
                let create_w = 196.0;
                let create_x = mx0 + mw - 24.0 - create_w;
                let create_hov = point_in(mx, my, create_x, by, create_w, 36.0);
                draw_rounded_rect_gradient(
                    create_x,
                    by,
                    create_w,
                    36.0,
                    9.0,
                    palette::active().accent3,
                    palette::active().accent,
                    palette::active().accent2,
                );
                let create_lbl = t("report_create_btn");
                let create_tw = fonts.measure(create_lbl, 13.0, true).width;
                fonts.draw(
                    create_lbl,
                    create_x + (create_w - create_tw) * 0.5,
                    by + 23.0,
                    13.0,
                    palette::active().btn_ink,
                    true,
                );
                if clicked && create_hov {
                    action_create = true;
                }

                let cancel_w = 96.0;
                let cancel_x = create_x - cancel_w - 10.0;
                let cancel_hov = point_in(mx, my, cancel_x, by, cancel_w, 36.0);
                draw_rounded_rect(cancel_x, by, cancel_w, 36.0, 9.0, palette::active().surface2);
                draw_rounded_rect_lines(cancel_x, by, cancel_w, 36.0, 9.0, 1.0, palette::active().line2);
                let cancel_lbl = t("action_cancel");
                let cancel_tw = fonts.measure(cancel_lbl, 13.0, false).width;
                fonts.draw(
                    cancel_lbl,
                    cancel_x + (cancel_w - cancel_tw) * 0.5,
                    by + 23.0,
                    13.0,
                    palette::active().muted,
                    false,
                );
                if clicked && cancel_hov {
                    action_close = true;
                }
            }
        }

        if action_copy {
            let text = self
                .report_modal
                .as_ref()
                .and_then(|m| m.fallback.as_ref())
                .map(|fb| fb.plain_text());
            if let Some(text) = text {
                copy_to_clipboard(&text);
                if let Some(m) = &mut self.report_modal {
                    m.copied = true;
                    m.status = Some((t("report_copied_toast").to_string(), false));
                }
                self.push_toast(t("report_copied_toast"), palette::active().online);
            }
        } else if action_back {
            if let Some(m) = &mut self.report_modal {
                m.fallback = None;
                m.scroll_y = 0.0;
                m.status = None;
                m.copied = false;
                m.dirty = true;
            }
        } else if toggle_logs {
            if let Some(m) = &mut self.report_modal {
                m.include_logs = !m.include_logs;
                m.scroll_y = 0.0;
                m.status = None;
                m.refresh();
            }
        } else if action_close {
            self.report_modal = None;
        } else if action_create {
            self.create_report_issue();
        }
    }

    // ========================================================================
    // Readable Patch Notes & Update Modal (StillBell, SocialRejectsSMP, Tonebox)
    // ========================================================================

    fn draw_patch_notes_modal(
        &mut self,
        fonts: &Fonts,
        sw: f32,
        sh: f32,
        mx: f32,
        my: f32,
        clicked: bool,
    ) {
        let Some(idx) = self.patch_notes_modal.as_ref().map(|m| m.entry_index) else {
            return;
        };
        let Some(entry) = self.entries.get(idx).cloned() else {
            self.patch_notes_modal = None;
            return;
        };

        draw_rectangle(0.0, 0.0, sw, sh, palette::active().scrim);

        let mw = 640.0;
        let mh = 510.0;
        let mx0 = (sw - mw) * 0.5;
        let my0 = (sh - mh) * 0.5;

        draw_rounded_rect(mx0, my0, mw, mh, 18.0, palette::active().surface);
        draw_rounded_rect_lines(mx0, my0, mw, mh, 18.0, 1.3, palette::active().line2);
        draw_rounded_rect_gradient(
            mx0 + 24.0,
            my0 + 1.0,
            mw - 48.0,
            3.0,
            1.5,
            palette::active().accent3,
            palette::active().accent,
            palette::active().accent2,
        );

        let heading = tf("patchnotes_title", &[&(entry.name)]);
        fonts.draw(&heading, mx0 + 24.0, my0 + 38.0, 20.0, palette::active().txt, true);

        let has_update = entry.has_update();
        let pill_txt = if !entry.installed {
            tf("patchnotes_available", &[&(entry.latest_version)])
        } else if has_update {
            tf("patchnotes_ready", &[&(entry.version), &(entry.latest_version)])
        } else {
            tf("patchnotes_current", &[&(entry.version)])
        };
        let pw = fonts.measure(&pill_txt, 10.5, true).width + 22.0;
        let px = mx0 + mw - 24.0 - pw;
        draw_rounded_rect(
            px,
            my0 + 20.0,
            pw,
            22.0,
            11.0,
            if has_update || !entry.installed { palette::active().update_bg } else { palette::active().online_bg },
        );
        draw_rounded_rect_lines(
            px,
            my0 + 20.0,
            pw,
            22.0,
            11.0,
            1.0,
            if has_update || !entry.installed { palette::active().accent3 } else { palette::active().online },
        );
        fonts.draw(
            &pill_txt,
            px + 11.0,
            my0 + 34.5,
            10.5,
            if has_update || !entry.installed { palette::active().accent3 } else { palette::active().online },
            true,
        );

        let meta_line = if let Some(man) = self.remote_manifests.get(&entry.id) {
            let pub_str = if man.published_at.is_empty() {
                "latest".to_string()
            } else {
                man.published_at.chars().take(10).collect()
            };
            tf("patchnotes_manifest", &[&(man.version), &(pub_str), &(man.files.len())])
        } else if entry.is_stillbell() && !self.stillbell_has_dev_code() && self.persist_changes {
            t("patchnotes_dev_hint").to_string()
        } else {
            tf("patchnotes_auto", &[&(entry.subtitle)])
        };
        let meta_t = truncate_text(fonts, &meta_line, 12.0, false, mw - 48.0);
        fonts.draw(&meta_t, mx0 + 24.0, my0 + 62.0, 12.0, palette::active().muted, false);

        // Scrollable Markdown Patch Notes viewport
        let box_x = mx0 + 24.0;
        let box_y = my0 + 78.0;
        let box_w = mw - 48.0;
        let box_h = 356.0;
        draw_rounded_rect(box_x, box_y, box_w, box_h, 12.0, palette::active().bg2);
        draw_rounded_rect_lines(box_x, box_y, box_w, box_h, 12.0, 1.0, palette::active().line);

        struct NoteRow {
            is_heading: bool,
            is_bullet_start: bool,
            indent: f32,
            text: String,
            row_h: f32,
        }
        let parsed = parse_changelog_lines(&entry.changelog);
        let mut rows: Vec<NoteRow> = Vec::new();
        for item in parsed {
            if item.is_heading {
                if !rows.is_empty() {
                    rows.push(NoteRow {
                        is_heading: false,
                        is_bullet_start: false,
                        indent: 0.0,
                        text: String::new(),
                        row_h: 8.0,
                    });
                }
                let htxt = truncate_text(fonts, &item.text, 13.5, true, box_w - 36.0);
                rows.push(NoteRow {
                    is_heading: true,
                    is_bullet_start: false,
                    indent: 0.0,
                    text: htxt,
                    row_h: 24.0,
                });
            } else {
                let indent = if item.is_bullet { 15.0 } else { 0.0 };
                let wrapped = wrap_lines(fonts, &item.text, 12.5, box_w - 42.0 - indent, 4);
                for (wi, line) in wrapped.into_iter().enumerate() {
                    rows.push(NoteRow {
                        is_heading: false,
                        is_bullet_start: item.is_bullet && wi == 0,
                        indent,
                        text: line,
                        row_h: 20.0,
                    });
                }
            }
        }

        let total_content_h: f32 = rows.iter().map(|r| r.row_h).sum();
        let view_h = box_h - 24.0;
        let max_scroll = (total_content_h - view_h).max(0.0);
        let scroll_y = if let Some(pm) = &mut self.patch_notes_modal {
            pm.scroll_y = pm.scroll_y.clamp(0.0, max_scroll);
            pm.scroll_y
        } else {
            0.0
        };

        let mut cur_y = box_y + 14.0 - scroll_y;
        let min_vis_y = box_y + 8.0;
        let max_vis_y = box_y + box_h - 10.0;
        for r in &rows {
            let baseline = cur_y + 14.0;
            if baseline >= min_vis_y + 10.0 && baseline <= max_vis_y {
                if r.is_heading {
                    fonts.draw(&r.text, box_x + 16.0, baseline, 13.5, palette::active().accent3, true);
                } else if !r.text.is_empty() {
                    if r.is_bullet_start {
                        draw_circle(box_x + 20.0, baseline - 4.0, 2.6, palette::active().accent);
                    }
                    let col = if r.indent > 0.0 {
                        palette::active().txt
                    } else {
                        palette::active().muted
                    };
                    fonts.draw(&r.text, box_x + 16.0 + r.indent, baseline, 12.5, col, false);
                }
            }
            cur_y += r.row_h;
        }

        if max_scroll > 1.0 {
            let track_x = box_x + box_w - 8.0;
            let track_y = box_y + 10.0;
            let track_h = box_h - 20.0;
            draw_rounded_rect(track_x, track_y, 3.0, track_h, 1.5, palette::active().surface2);
            let thumb_h = (track_h * (view_h / total_content_h.max(1.0))).clamp(24.0, track_h);
            let thumb_y = track_y + (track_h - thumb_h) * (scroll_y / max_scroll);
            draw_rounded_rect(track_x, thumb_y, 3.0, thumb_h, 1.5, palette::active().accent);
        }

        // Bottom action buttons
        let by = my0 + mh - 56.0;
        let mut do_close = false;
        let mut do_check = false;
        let mut do_update = false;

        // Check for Update button (left)
        let chk_w = 148.0;
        let chk_hov = point_in(mx, my, mx0 + 24.0, by, chk_w, 36.0);
        draw_rounded_rect(
            mx0 + 24.0,
            by,
            chk_w,
            36.0,
            9.0,
            if chk_hov { palette::active().surface_elevated } else { palette::active().surface2 },
        );
        draw_rounded_rect_lines(
            mx0 + 24.0,
            by,
            chk_w,
            36.0,
            9.0,
            1.0,
            if chk_hov { palette::active().accent } else { palette::active().line2 },
        );
        let chklbl = t("action_check_update");
        let tw = fonts.measure(chklbl, 12.5, true).width;
        fonts.draw(chklbl, mx0 + 24.0 + (chk_w - tw) * 0.5, by + 23.0, 12.5, palette::active().txt, true);
        if clicked && chk_hov {
            do_check = true;
        }

        // Close button (right)
        let cl_w = 94.0;
        let cl_x = mx0 + mw - 24.0 - cl_w;
        let cl_hov = point_in(mx, my, cl_x, by, cl_w, 36.0);
        draw_rounded_rect(cl_x, by, cl_w, 36.0, 9.0, palette::active().surface2);
        draw_rounded_rect_lines(cl_x, by, cl_w, 36.0, 9.0, 1.0, if cl_hov { palette::active().accent } else { palette::active().line2 });
        let tw = fonts.measure(t("action_close"), 13.0, false).width;
        fonts.draw(t("action_close"), cl_x + (cl_w - tw) * 0.5, by + 23.0, 13.0, palette::active().muted, false);
        if clicked && cl_hov {
            do_close = true;
        }

        // Primary Update Now / Install button if update is pending or not installed
        if (has_update || !entry.installed) && !entry.updating {
            let up_w = 152.0;
            let up_x = cl_x - up_w - 10.0;
            let up_hov = point_in(mx, my, up_x, by, up_w, 36.0);
            draw_rounded_rect_gradient(
                up_x,
                by,
                up_w,
                36.0,
                9.0,
                if up_hov { lerp_color(palette::active().accent3, WHITE, 0.12) } else { palette::active().accent3 },
                palette::active().accent,
                palette::active().accent2,
            );
            let uplbl = if !entry.installed { t("action_install_now") } else { "Update Now" };
            let tw = fonts.measure(uplbl, 13.0, true).width;
            fonts.draw(uplbl, up_x + (up_w - tw) * 0.5, by + 23.0, 13.0, palette::active().btn_ink, true);
            if clicked && up_hov {
                do_update = true;
            }
        }

        if do_close {
            self.patch_notes_modal = None;
        } else if do_update {
            self.patch_notes_modal = None;
            self.trigger_primary_action(idx);
        } else if do_check {
            self.check_for_updates();
        }
    }
}

#[cfg(all(windows, feature = "stillbell-upgrade-fixture"))]
#[path = "stillbell_upgrade_fixture.rs"]
pub(crate) mod stillbell_upgrade_fixture;

fn draw_nav_icon(tab: NavTab, cx: f32, cy: f32, color: Color) {
    match tab {
        NavTab::Library => {
            let s = 4.2;
            draw_rectangle(cx - 5.5, cy - 5.5, s, s, color);
            draw_rectangle(cx + 1.0, cy - 5.5, s, s, color);
            draw_rectangle(cx - 5.5, cy + 1.0, s, s, color);
            draw_rectangle(cx + 1.0, cy + 1.0, s, s, color);
        }
        NavTab::Games => {
            draw_triangle(
                vec2(cx - 4.0, cy - 5.5),
                vec2(cx + 5.5, cy),
                vec2(cx - 4.0, cy + 5.5),
                color,
            );
        }
        NavTab::Apps => {
            draw_poly_lines(cx, cy, 4, 6.0, 0.0, 1.6, color);
            draw_circle(cx, cy, 2.0, color);
        }
        NavTab::Servers => {
            draw_rectangle(cx - 5.5, cy - 5.0, 11.0, 3.0, color);
            draw_rectangle(cx - 5.5, cy + 1.5, 11.0, 3.0, color);
        }
        NavTab::Updates => {
            draw_circle_lines(cx, cy, 5.5, 1.5, color);
            draw_line(cx, cy - 3.0, cx, cy + 3.0, 1.5, color);
            draw_line(cx - 2.5, cy - 0.5, cx, cy - 3.0, 1.5, color);
            draw_line(cx + 2.5, cy - 0.5, cx, cy - 3.0, 1.5, color);
        }
        NavTab::Community => {
            draw_circle_lines(cx - 2.6, cy, 4.6, 1.5, color);
            draw_circle_lines(cx + 2.6, cy, 4.6, 1.5, color);
        }
        NavTab::Settings => {
            draw_circle_lines(cx, cy, 5.2, 1.8, color);
            draw_circle(cx, cy, 1.8, color);
        }
    }
}

fn draw_toggle(x: f32, y: f32, on: bool, mx: f32, my: f32, clicked: bool) -> bool {
    let w = 44.0;
    let h = 24.0;
    let hov = point_in(mx, my, x, y, w, h);
    if on {
        draw_rounded_rect_gradient(x, y, w, h, 12.0, palette::active().accent3, palette::active().accent, palette::active().accent2);
        draw_circle(x + w - 12.0, y + 12.0, 8.5, palette::active().btn_ink);
    } else {
        draw_rounded_rect(x, y, w, h, 12.0, palette::active().bg2);
        draw_rounded_rect_lines(x, y, w, h, 12.0, 1.0, if hov { palette::active().accent } else { palette::active().line2 });
        draw_circle(x + 12.0, y + 12.0, 8.0, palette::active().muted);
    }
    clicked && hov
}

fn wrap_lines(fonts: &Fonts, text: &str, size: f32, max_w: f32, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{} {}", current, word)
        };
        if fonts.measure(&candidate, size, false).width <= max_w {
            current = candidate;
        } else {
            if !current.is_empty() {
                lines.push(current);
                if lines.len() >= max_lines {
                    if let Some(last) = lines.last_mut() {
                        *last = truncate_text(fonts, &format!("{} ...", last), size, false, max_w);
                    }
                    return lines;
                }
            }
            current = word.to_string();
        }
    }
    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    }
    lines
}

/// Stored entry states are kept in English in `library.json`; show them translated.
fn localized_state_text(text: &str) -> String {
    let key = match text {
        "Ready" => "state_ready",
        "Installed" => "state_installed",
        "Not installed" => "state_not_installed",
        "Not Installed" => "state_not_installed",
        "Just now" => "state_just_now",
        "Never" => "state_never",
        "Imported" => "state_imported",
        other => return other.to_string(),
    };
    t(key).to_string()
}

fn is_ctrl_v_pressed() -> bool {
    let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
    ctrl && is_key_pressed(KeyCode::V)
}

fn read_clipboard_text() -> Option<String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        const CF_UNICODETEXT: u32 = 13;
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let handle = GetClipboardData(CF_UNICODETEXT);
            let mut out = None;
            if !handle.is_null() {
                let ptr = GlobalLock(handle) as *const u16;
                if !ptr.is_null() {
                    let mut len = 0usize;
                    while len < 4096 && *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    out = Some(String::from_utf16_lossy(slice));
                    GlobalUnlock(handle);
                }
            }
            CloseClipboard();
            out
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Which of the two status bar texts fit in `w` pixels.
///
/// The texts are drawn `BAR_INSET` pixels from each side and need 24 pixels
/// between them. A text that does not fit is left out, so it never runs into the
/// window edge or over the other text.
fn statusbar_room(left_w: f32, right_w: f32, w: f32) -> (bool, bool) {
    let room = (w - BAR_INSET * 2.0).max(0.0);
    if left_w + right_w + 24.0 <= room {
        (true, true)
    } else if right_w <= room {
        (false, true)
    } else if left_w <= room {
        (true, false)
    } else {
        (false, false)
    }
}

/// True when a control of `ctrl_w` that ends `right_gap` before the right edge
/// still starts at or right of `min_left`.
fn control_fits(x: f32, w: f32, ctrl_w: f32, right_gap: f32, min_left: f32) -> bool {
    x + w - ctrl_w - right_gap >= min_left
}

/// One clip rectangle in the world the app draws in.
pub(crate) type ClipRect = (f32, f32, f32, f32);

thread_local! {
    /// Clips that are active, innermost last. The scissor is a single rectangle
    /// in the window, so a nested clip has to be taken back afterwards.
    static CLIPS: RefCell<Vec<ClipRect>> = const { RefCell::new(Vec::new()) };
}

/// Rect of a clip in window pixels: the title bar sits above the app world.
fn clip_in_window(x: f32, y: f32, w: f32, h: f32) -> (i32, i32, i32, i32) {
    (
        x as i32,
        (y + crate::titlebar::inset()) as i32,
        w.max(0.0) as i32,
        h.max(0.0) as i32,
    )
}

/// Starts a clip: everything drawn from now on stays inside this rectangle.
pub(crate) fn clip_push(x: f32, y: f32, w: f32, h: f32) {
    CLIPS.with(|clips| {
        let mut clips = clips.borrow_mut();
        clips.push((x, y, w, h));
        let top = *clips.last().expect("a clip was just pushed");
        apply_clip(Some(clip_in_window(top.0, top.1, top.2, top.3)));
    });
}

/// Ends the innermost clip and brings back the clip below it, if any.
pub(crate) fn clip_pop() {
    CLIPS.with(|clips| {
        let mut clips = clips.borrow_mut();
        clips.pop();
        let rect = clips
            .last()
            .map(|&(x, y, w, h)| clip_in_window(x, y, w, h));
        apply_clip(rect);
    });
}

/// Clears every clip and the scissor rectangle.
///
/// The title bar is drawn over the whole window, above every page. A clip that
/// is still open would cut the bar away and leave the strip behind it, so the
/// bar is drawn with no clip at all.
pub(crate) fn clear_clips() {
    CLIPS.with(|clips| clips.borrow_mut().clear());
    apply_clip(None);
}

fn apply_clip(rect: Option<(i32, i32, i32, i32)>) {
    unsafe {
        let mut gl = macroquad::window::get_internal_gl();
        gl.flush();
        gl.quad_gl.scissor(rect);
    }
}

fn copy_to_clipboard(text: &str) {
    #[cfg(windows)]
    {
        use std::io::Write;
        use std::process::Stdio;
        if let Ok(mut child) = Command::new("clip").stdin(Stdio::piped()).spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = text;
    }
}

/// Opens `url` in the default browser. Returns false when the system refused.
fn open_url(url: &str) -> bool {
    let url = url.trim();
    if url.is_empty() {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let target: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        (result as isize) > 32
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(url).spawn().is_ok()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // xdg-open comes with xdg-utils; gio is the fallback on minimal systems.
        let opened = Command::new("xdg-open").arg(url).spawn().is_ok();
        if opened {
            true
        } else {
            Command::new("gio").args(["open", url]).spawn().is_ok()
        }
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = url;
        false
    }
}

/// How many characters of the mono font at `size` fit in `max_w` pixels.
fn mono_chars_per_line(fonts: &Fonts, size: f32, max_w: f32) -> usize {
    let advance = fonts.measure_mono("M", size).width;
    if advance <= 0.1 {
        return 80;
    }
    ((max_w / advance).floor() as usize).max(20)
}

/// Breaks text into fixed-width rows for the report preview.
///
/// The preview keeps printable text, including non-ASCII characters, so the
/// form shows the user's own words instead of question marks.
fn mono_rows(text: &str, chars_per_line: usize) -> Vec<String> {
    let mut rows = Vec::new();
    for raw in text.replace('\t', "    ").lines() {
        if raw.is_empty() {
            rows.push(String::new());
            continue;
        }
        let chars: Vec<char> = raw
            .chars()
            .map(|c| if c.is_control() { '?' } else { c })
            .collect();
        let mut i = 0usize;
        while i < chars.len() {
            let end = (i + chars_per_line).min(chars.len());
            rows.push(chars[i..end].iter().collect());
            i = end;
        }
    }
    rows
}

fn open_folder(path: &str) {
    #[cfg(windows)]
    {
        if Path::new(path).exists() {
            let _ = Command::new("explorer").arg(path).spawn();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_clipped_below_the_top_bar() {
        // A 1280x760 window: title bar 66, top bar 66 and status bar 30, so the
        // page gets 1036 by 598 and starts one title bar lower on screen.
        let (x, y, w, h) = clip_in_window(244.0, 66.0, 1036.0, 598.0);
        assert_eq!(x, 244);
        assert_eq!(y, (66.0 + crate::titlebar::inset()) as i32);
        assert!(y >= 66, "the page never starts in the title bar");
        assert_eq!((w, h), (1036, 598));
    }

    #[test]
    fn a_clip_never_has_a_negative_size() {
        let (_, _, w, h) = clip_in_window(0.0, 0.0, -20.0, -5.0);
        assert_eq!((w, h), (0, 0));
    }

    #[test]
    fn the_status_bar_keeps_its_text_inside_the_window() {
        // Measured on the 1280x760 screenshot: the shortcuts line runs about
        // 450 pixels, the totals line 157.
        let left_w = 450.0;
        let right_w = 157.0;
        let sidebar_w = 244.0;
        for window_w in [1280.0f32, 900.0, 600.0, 480.0, 360.0] {
            let w = (window_w - sidebar_w).max(1.0);
            let (show_left, show_right) = statusbar_room(left_w, right_w, w);
            if show_left {
                assert!(
                    BAR_INSET + left_w <= w - BAR_INSET,
                    "the left text runs into the edge of a {window_w} px wide window"
                );
            }
            if show_right {
                assert!(
                    w - BAR_INSET - right_w >= BAR_INSET,
                    "the right text runs into the edge of a {window_w} px wide window"
                );
            }
            if show_left && show_right {
                assert!(
                    BAR_INSET + left_w + 24.0 <= w - BAR_INSET - right_w,
                    "the two texts overlap in a {window_w} px wide window"
                );
            }
        }
        // Both texts fit in a full window, neither fits in a very narrow one.
        assert_eq!(statusbar_room(left_w, right_w, 1280.0 - sidebar_w), (true, true));
        assert_eq!(statusbar_room(left_w, right_w, (360.0 - sidebar_w).max(1.0)), (false, false));
    }

    #[test]
    fn the_sidebar_leaves_no_room_for_a_brand_block() {
        // A brand block in the sidebar pushes the first navigation item down:
        // 0.6.7 started it at 104 px; the title bar already shows the name.
        assert!(
            NAV_LIST_TOP < 70.0,
            "the list starts at {NAV_LIST_TOP} px, which leaves room for a brand block"
        );
        assert!(NAV_LIST_TOP > 12.0, "the section label needs room above the list");
    }

    #[test]
    fn the_top_bar_drops_a_control_that_would_cover_the_title() {
        // 1036 px of room: the add button and the search field both fit.
        assert!(control_fits(244.0, 1036.0, 114.0, 24.0, 411.0));
        assert!(control_fits(244.0, 1036.0, 180.0, 24.0, 411.0));
        // 276 px of room on the same left edge: the add button fits, 180 px of
        // search does not.
        assert!(control_fits(244.0, 276.0, 114.0, 24.0, 363.0));
        assert!(!control_fits(244.0, 276.0, 180.0, 24.0, 363.0));
    }

    #[test]
    fn the_report_preview_keeps_non_ascii_text() {
        let rows = mono_rows("HDR \u{2014} caf\u{e9}\n\nnext", 10);
        assert_eq!(rows[0], "HDR \u{2014} caf\u{e9}");
        assert_eq!(rows[1], "");
        assert_eq!(rows[2], "next");
        let long = "abcdefghij".repeat(3);
        let rows = mono_rows(&long, 10);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.chars().count() == 10));
    }

    #[test]
    fn the_report_link_fits_beside_the_other_status_texts() {
        // 11 px widths: shortcuts about 500, totals 157, "Report a problem" 105.
        let left_w = 500.0;
        let right_w = 157.0;
        let link_w = 105.0;
        let sidebar_w = 244.0;
        let mut seen_link_and_right = false;
        for window_w in [1280.0f32, 900.0, 600.0, 480.0, 360.0] {
            let w = (window_w - sidebar_w).max(1.0);
            let room = (w - BAR_INSET * 2.0).max(0.0);
            let show_link = link_w <= room;
            let link_space = if show_link { link_w + 18.0 } else { 0.0 };
            let (show_left, show_right) = statusbar_room(left_w, right_w, w - link_space);
            if show_link {
                assert!(w - BAR_INSET - link_w >= BAR_INSET);
                if show_right {
                    seen_link_and_right = true;
                    // The totals stop 18 px before the link starts.
                    let right_x = w - link_space - right_w - BAR_INSET;
                    assert!(right_x >= BAR_INSET + if show_left { left_w + 24.0 } else { 0.0 });
                    assert!(w - BAR_INSET - link_w - (right_x + right_w) >= 18.0);
                }
            }
        }
        assert!(seen_link_and_right);
        assert_eq!(
            statusbar_room(left_w, right_w, 1280.0 - sidebar_w - (link_w + 18.0)),
            (true, true)
        );
        // A 360 px window has no room for any of the three texts.
        let w360 = (360.0 - sidebar_w).max(1.0);
        assert!(link_w > (w360 - BAR_INSET * 2.0).max(0.0));
        assert_eq!(statusbar_room(left_w, right_w, w360), (false, false));
    }
}
