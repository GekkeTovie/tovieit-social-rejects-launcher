use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModLoader {
    NeoForge {
        version: String,
        neoform_version: String,
    },
    Fabric {
        loader_version: String,
        intermediary_version: String,
    },
    Vanilla,
}

impl ModLoader {
    pub fn short_badge(&self) -> String {
        match self {
            ModLoader::NeoForge { version, .. } => format!("NEOFORGE {}", version),
            ModLoader::Fabric { loader_version, .. } => format!("FABRIC {}", loader_version),
            ModLoader::Vanilla => "VANILLA".to_string(),
        }
    }

    pub fn display_name(&self) -> String {
        match self {
            ModLoader::NeoForge { version, .. } => format!("NeoForge {}", version),
            ModLoader::Fabric { loader_version, .. } => format!("Fabric Loader {}", loader_version),
            ModLoader::Vanilla => "Vanilla Minecraft".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GcMode {
    G1Gc,
    Zgc,
    LowMemory,
}

impl GcMode {
    pub fn label(self) -> &'static str {
        match self {
            GcMode::G1Gc => "G1GC (Balanced)",
            GcMode::Zgc => "ZGC (Low Latency)",
            GcMode::LowMemory => "Low Memory",
        }
    }

    /// GC flag presets sourced from reference app.asar `out/shared/hardware.js`.
    pub fn jvm_flags(self) -> &'static [&'static str] {
        match self {
            GcMode::Zgc => &["-XX:+UseZGC", "-XX:+ZGenerational", "-XX:+AlwaysPreTouch"],
            GcMode::LowMemory => &[
                "-XX:+UseG1GC",
                "-XX:G1HeapRegionSize=8M",
                "-XX:MaxGCPauseMillis=35",
                "-XX:+UseStringDeduplication",
            ],
            GcMode::G1Gc => &[
                "-XX:+UseG1GC",
                "-XX:+ParallelRefProcEnabled",
                "-XX:MaxGCPauseMillis=50",
                "-XX:+UnlockExperimentalVMOptions",
                "-XX:G1NewSizePercent=20",
                "-XX:G1ReservePercent=15",
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinecraftProfile {
    pub mc_version: String,
    pub lwjgl_version: String,
    pub asset_index: String,
    pub loader: ModLoader,
    pub game_dir: String,
    pub runtime_root: String,
    pub java_path: String,
    pub min_ram_mb: u32,
    pub max_ram_mb: u32,
    pub gc_mode: GcMode,
    pub custom_jvm_args: String,
    pub window_width: u32,
    pub window_height: u32,
    pub fullscreen: bool,
    pub quick_play_server: Option<String>,
    pub quick_play_world: Option<String>,
    pub source_prism_instance: Option<String>,
    pub standalone_migrated: bool,
    #[serde(default = "default_true")]
    pub auto_sync_prism: bool,
    #[serde(default)]
    pub last_prism_fingerprint: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ProfileReadiness {
    pub game_dir_exists: bool,
    pub java_found: bool,
    pub java_resolved: String,
    pub runtime_root_resolved: String,
    pub active_mods: usize,
    pub disabled_mods: usize,
    pub worlds: Vec<String>,
    pub resource_packs: usize,
    pub libraries_resolved: usize,
    pub libraries_missing: usize,
    pub patched_client_ready: bool,
    pub asset_index_ready: bool,
    pub is_standalone: bool,
    pub summary_line: String,
    pub error_hint: Option<String>,
}

impl ProfileReadiness {
    pub fn ready_to_launch(&self) -> bool {
        self.game_dir_exists
            && self.java_found
            && self.libraries_missing == 0
            && self.patched_client_ready
            && self.asset_index_ready
    }
}

#[derive(Debug, Clone)]
pub struct LaunchAccount {
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    pub is_microsoft: bool,
}

#[derive(Debug, Clone)]
pub struct LaunchSpec {
    pub java_exe: PathBuf,
    pub game_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub classpath: Vec<PathBuf>,
    pub jvm_args: Vec<String>,
    pub main_class: String,
    pub game_args: Vec<String>,
    pub argfile_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct CrashDiagnosis {
    pub code: &'static str,
    pub title: String,
    pub summary: String,
    pub advice: String,
}

#[derive(Debug, Clone)]
pub struct ActiveSessionInfo {
    pub title: String,
    pub pid: u32,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub status_text: String,
    pub uptime_secs: u64,
    pub logs: Vec<String>,
    pub crash: Option<CrashDiagnosis>,
}

struct SharedProcessState {
    entry_id: String,
    title: String,
    pid: u32,
    running: bool,
    exit_code: Option<i32>,
    status_text: String,
    started_at: Instant,
    logs: VecDeque<String>,
    crash: Option<CrashDiagnosis>,
}

pub struct GameRunner {
    state: Arc<Mutex<Option<SharedProcessState>>>,
    child_handle: Arc<Mutex<Option<Child>>>,
}

impl GameRunner {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(None)),
            child_handle: Arc::new(Mutex::new(None)),
        }
    }

    pub fn is_running(&self) -> bool {
        self.state
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.running))
            .unwrap_or(false)
    }

    pub fn running_entry_id(&self) -> Option<String> {
        self.state.lock().ok().and_then(|g| {
            g.as_ref()
                .filter(|s| s.running)
                .map(|s| s.entry_id.clone())
        })
    }

    pub fn snapshot(&self) -> Option<ActiveSessionInfo> {
        let guard = self.state.lock().ok()?;
        let s = guard.as_ref()?;
        Some(ActiveSessionInfo {
            title: s.title.clone(),
            pid: s.pid,
            running: s.running,
            exit_code: s.exit_code,
            status_text: s.status_text.clone(),
            uptime_secs: if s.running {
                s.started_at.elapsed().as_secs()
            } else {
                0
            },
            logs: s.logs.iter().cloned().collect(),
            crash: s.crash.clone(),
        })
    }

    pub fn stop_game(&self) -> bool {
        let mut killed = false;
        if let Ok(mut ch) = self.child_handle.lock() {
            if let Some(child) = ch.as_mut() {
                if child.kill().is_ok() {
                    killed = true;
                }
            }
        }
        if killed {
            if let Ok(mut g) = self.state.lock() {
                if let Some(s) = g.as_mut() {
                    s.status_text = "Stopped by user".to_string();
                    s.running = false;
                }
            }
        }
        killed
    }

    pub fn launch_minecraft(
        &self,
        entry_id: &str,
        title: &str,
        profile: &MinecraftProfile,
        account: &LaunchAccount,
    ) -> Result<u32, String> {
        if self.is_running() {
            return Err("A Minecraft instance is already running. Stop it first.".to_string());
        }

        let spec = build_launch_spec(profile, account)?;
        write_classpath_argfile(&spec)?;

        // A fullscreen game can change the HDR state or the display mode and
        // leave it that way. Record the state before Java starts, so the monitor
        // thread can put it back when the game exits.
        let display_state = crate::display_guard::capture();
        crate::display_guard::log_trace("game launch display", &display_state);

        for sub in ["java", "jna", "lwjgl", "netty"] {
            let _ = fs::create_dir_all(spec.natives_dir.join(sub));
        }

        let mut cmd = Command::new(&spec.java_exe);
        cmd.current_dir(&spec.game_dir)
            .args(&spec.jvm_args)
            .arg(format!("@{}", forward_slashes(&spec.argfile_path)))
            .arg(&spec.main_class)
            .args(&spec.game_args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "Failed to spawn Java ({}): {}",
                spec.java_exe.display(),
                e
            )
        })?;

        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        {
            let mut st = match self.state.lock() {
                Ok(guard) => guard,
                Err(_) => {
                    let _ = child.kill();
                    return Err("Lock error".to_string());
                }
            };
            let mut logs = VecDeque::with_capacity(300);
            logs.push_back(format!(
                "[TovieIT | SR] Launching {} ({} / {}) directly — no PrismLauncher!",
                title,
                profile.mc_version,
                profile.loader.display_name()
            ));
            logs.push_back(format!(
                "[TovieIT | SR] Java: {}  |  RAM: {}-{} MB  |  GC: {}",
                spec.java_exe.display(),
                profile.min_ram_mb,
                profile.max_ram_mb,
                profile.gc_mode.label()
            ));
            logs.push_back(format!(
                "[TovieIT | SR] GameDir: {}  |  Classpath JARs: {}",
                spec.game_dir.display(),
                spec.classpath.len()
            ));
            logs.push_back(format!(
                "[TovieIT | SR] Account: {} ({})",
                account.username,
                if account.is_microsoft {
                    "Microsoft Online"
                } else {
                    "Offline Dev"
                }
            ));
            *st = Some(SharedProcessState {
                entry_id: entry_id.to_string(),
                title: title.to_string(),
                pid,
                running: true,
                exit_code: None,
                status_text: format!("Running {} (PID {})", title, pid),
                started_at: Instant::now(),
                logs,
                crash: None,
            });
        }

        {
            let mut ch = self
                .child_handle
                .lock()
                .map_err(|_| "Child lock error".to_string())?;
            *ch = Some(child);
        }

        if let Some(out) = stdout {
            let state_arc = Arc::clone(&self.state);
            std::thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    append_state_log(&state_arc, &line);
                }
            });
        }

        if let Some(err) = stderr {
            let state_arc = Arc::clone(&self.state);
            std::thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    append_state_log(&state_arc, &format!("[ERR] {}", line));
                }
            });
        }

        let state_arc = Arc::clone(&self.state);
        let child_arc = Arc::clone(&self.child_handle);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(250));
            let exit_status = {
                let Ok(mut guard) = child_arc.lock() else {
                    let before = crate::display_guard::capture();
                    crate::display_guard::log_trace("game exit before restore display", &before);
                    let restore = crate::display_guard::restore(&display_state);
                    append_state_log(
                        &state_arc,
                        &format!("[TovieIT | SR] {}", restore.summary()),
                    );
                    break;
                };
                match guard.as_mut() {
                    Some(ch) => match ch.try_wait() {
                        Ok(Some(status)) => {
                            *guard = None;
                            Some(status.code().unwrap_or(-1))
                        }
                        Ok(None) => None,
                        Err(_) => {
                            *guard = None;
                            Some(-1)
                        }
                    },
                    None => break,
                }
            };
            if let Some(code) = exit_status {
                if let Ok(mut st) = state_arc.lock() {
                    if let Some(s) = st.as_mut() {
                        s.running = false;
                        s.exit_code = Some(code);
                        if code == 0 {
                            s.status_text = "Closed cleanly".to_string();
                            s.logs
                                .push_back("[TovieIT | SR] Game exited cleanly (code 0).".into());
                        } else {
                            let all_logs: String =
                                s.logs.iter().cloned().collect::<Vec<_>>().join("\n");
                            let diag = diagnose_crash(code, &all_logs);
                            s.status_text = format!("Exited with code {}", code);
                            s.logs.push_back(format!(
                                "[TovieIT | SR] {} (exit code {})",
                                diag.title, code
                            ));
                            s.crash = Some(diag);
                        }
                    }
                }
                let before = crate::display_guard::capture();
                crate::display_guard::log_trace("game exit before restore display", &before);
                let mut restore = crate::display_guard::restore(&display_state);
                if !restore.changed() {
                    let reset = crate::display_guard::reset_colours();
                    if reset > 0 {
                        restore.colours_reset = reset;
                    }
                }
                append_state_log(
                    &state_arc,
                    &format!("[TovieIT | SR] {}", restore.summary()),
                );
                let _ = crate::report::log_event(&format!("game exit: {}", restore.summary()));
                let after = crate::display_guard::capture();
                crate::display_guard::log_trace("game exit display", &after);
                break;
            }
        });

        Ok(pid)
    }
}

fn append_state_log(state_arc: &Arc<Mutex<Option<SharedProcessState>>>, raw: &str) {
    let clean = sanitize_log_line(raw);
    if clean.is_empty() {
        return;
    }
    if let Ok(mut guard) = state_arc.lock() {
        if let Some(s) = guard.as_mut() {
            if s.logs.len() >= 300 {
                s.logs.pop_front();
            }
            s.logs.push_back(clean);
        }
    }
}

pub fn sanitize_log_line(raw: &str) -> String {
    let trimmed = raw.trim_end();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut out = trimmed.to_string();
    for needle in ["--accessToken ", "accessToken=", "Bearer "] {
        if let Some(pos) = out.find(needle) {
            let start = pos + needle.len();
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || c == '"' || c == ',' || c == '}')
                .map(|o| start + o)
                .unwrap_or(out.len());
            out.replace_range(start..end, "[REDACTED]");
        }
    }
    out
}

/// Crash Doctor diagnosis ported from reference `out/shared/crashDoctor.js`.
pub fn diagnose_crash(exit_code: i32, log_text: &str) -> CrashDiagnosis {
    let lower = log_text.to_lowercase();
    if lower.contains("outofmemoryerror")
        || lower.contains("java heap space")
        || lower.contains("gc overhead limit exceeded")
        || exit_code == -805_306_369
        || exit_code == 137
    {
        return CrashDiagnosis {
            code: "OUT_OF_MEMORY",
            title: "Minecraft ran out of memory".to_string(),
            summary: "Allocated heap memory filled up or Windows reclaimed RAM.".to_string(),
            advice: "Raise Max RAM to 8-12 GB in Profile & Runtime settings.".to_string(),
        };
    }
    if lower.contains("glfw error")
        || lower.contains("gl_out_of_memory")
        || lower.contains("atio6axx")
        || lower.contains("nvoglv64")
        || lower.contains("shaderpack")
        || lower.contains("net.irisshaders")
    {
        return CrashDiagnosis {
            code: "GRAPHICS_DRIVER",
            title: "Graphics driver or shader issue".to_string(),
            summary: "The GPU driver or shader pipeline rejected a render step.".to_string(),
            advice: "Check GPU drivers or temporarily disable shaderpacks in Profile settings."
                .to_string(),
        };
    }
    if lower.contains("unsupportedclassversionerror") || lower.contains("class file version 69") {
        return CrashDiagnosis {
            code: "JAVA_RUNTIME",
            title: "Java 25 runtime mismatch".to_string(),
            summary: "Minecraft 26.3 and StillBell require Java 25.".to_string(),
            advice: "Select Microsoft OpenJDK 25 (java-runtime-epsilon) in Profile settings."
                .to_string(),
        };
    }
    if lower.contains("parsingexception")
        || lower.contains("malformedjsonexception")
        || lower.contains("configloadingexception")
    {
        return CrashDiagnosis {
            code: "CORRUPT_CONFIG",
            title: "A mod config file could not be read".to_string(),
            summary: "One of the configuration files in config/ was incomplete or invalid."
                .to_string(),
            advice: "Inspect the last error line in the console and verify config/.".to_string(),
        };
    }
    CrashDiagnosis {
        code: "UNEXPECTED_EXIT",
        title: format!("Minecraft stopped unexpectedly (code {})", exit_code),
        summary: "Review the recent log lines in the console drawer for the root cause."
            .to_string(),
        advice: "Verify Java 25, RAM allocation, and recently added mods in mods/.".to_string(),
    }
}

/// Game files and runtime; `%LOCALAPPDATA%` on Windows, XDG data on Linux.
pub fn standalone_root_dir() -> PathBuf {
    crate::paths::data_dir()
}

/// Prism Launcher's own folder, per system.
pub fn prism_root_dir() -> PathBuf {
    crate::paths::prism_dir()
}

/// Name of the Java launcher on this system (`java.exe` on Windows).
pub const fn java_bin_name() -> &'static str {
    if cfg!(windows) {
        "java.exe"
    } else {
        "java"
    }
}

pub fn prefer_console_java(path: &Path) -> PathBuf {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if name.eq_ignore_ascii_case("javaw.exe") {
            let sibling = path.with_file_name("java.exe");
            if sibling.is_file() {
                return sibling;
            }
        }
    }
    path.to_path_buf()
}

pub fn resolve_java25(profile: &MinecraftProfile) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if !profile.java_path.trim().is_empty() {
        candidates.push(PathBuf::from(profile.java_path.trim()));
    }
    let standalone_java = standalone_root_dir().join("runtime").join("java-25");
    candidates.push(standalone_java.join("bin").join(java_bin_name()));
    if let Ok(entries) = fs::read_dir(&standalone_java) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                candidates.push(entry.path().join("bin").join(java_bin_name()));
            }
        }
    }
    if !profile.runtime_root.trim().is_empty() {
        let rt = PathBuf::from(profile.runtime_root.trim());
        candidates.push(rt.join("java-25").join("bin").join(java_bin_name()));
        candidates.push(
            rt.join("java")
                .join("java-runtime-epsilon")
                .join("bin")
                .join(java_bin_name()),
        );
    }
    let prism_eps = prism_root_dir()
        .join("java")
        .join("java-runtime-epsilon")
        .join("bin")
        .join(java_bin_name());
    candidates.push(prism_eps);

    if let Ok(jh) = std::env::var("JAVA_HOME") {
        if !jh.trim().is_empty() {
            candidates.push(PathBuf::from(jh).join("bin").join(java_bin_name()));
        }
    }
    if let Ok(entries) = fs::read_dir(r"C:\Program Files\Eclipse Adoptium") {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.file_name().and_then(|s| s.to_str()).unwrap_or("").contains("25") {
                candidates.push(p.join("bin").join(java_bin_name()));
            }
        }
    }

    for cand in candidates {
        if cand.is_file() {
            return Some(prefer_console_java(&cand));
        }
    }
    None
}

pub fn resolve_runtime_root(profile: &MinecraftProfile) -> PathBuf {
    let standalone_rt = standalone_root_dir().join("runtime");
    if profile.standalone_migrated && standalone_rt.join("libraries").is_dir() {
        return standalone_rt;
    }
    if !profile.runtime_root.trim().is_empty() {
        let p = PathBuf::from(profile.runtime_root.trim());
        if p.join("libraries").is_dir() {
            return p;
        }
    }
    if standalone_rt.join("libraries").is_dir() {
        return standalone_rt;
    }
    prism_root_dir()
}

pub fn default_stillbell_profile(discover_local: bool) -> MinecraftProfile {
    let standalone = standalone_root_dir();
    let standalone_game = standalone.join("instances").join("StillBell").join("minecraft");
    let standalone_rt = standalone.join("runtime");
    let prism = prism_root_dir();
    let prism_inst_name = "Aetherfall Combat Testbuild 26.3";
    let prism_inst_dir = prism.join("instances").join(prism_inst_name);
    let prism_game = prism_inst_dir.join("minecraft");

    let (game_dir, runtime_root, java_path, standalone_migrated, min_ram, max_ram, jvm_args) =
        if discover_local && standalone_game.is_dir() && standalone_rt.join("libraries").is_dir() {
            let java = standalone_rt.join("java-25").join("bin").join(java_bin_name());
            (
                standalone_game.to_string_lossy().to_string(),
                standalone_rt.to_string_lossy().to_string(),
                java.to_string_lossy().to_string(),
                true,
                512,
                8192,
                "-Daetherfall.headbasis.helmet=true".to_string(),
            )
        } else {
            let cfg = if discover_local {
                parse_prism_instance_cfg(&prism_inst_dir.join("instance.cfg"))
            } else {
                PrismCfgData::default()
            };
            let java_cand = cfg.java_path.unwrap_or_else(|| {
                prism
                    .join("java")
                    .join("java-runtime-epsilon")
                    .join("bin")
                    .join(java_bin_name())
                    .to_string_lossy()
                    .to_string()
            });
            (
                prism_game.to_string_lossy().to_string(),
                prism.to_string_lossy().to_string(),
                java_cand,
                false,
                cfg.min_ram_mb.unwrap_or(512),
                cfg.max_ram_mb.unwrap_or(8192),
                cfg.jvm_args
                    .unwrap_or_else(|| "-Daetherfall.headbasis.helmet=true".to_string()),
            )
        };

    let fp = 0;

    MinecraftProfile {
        mc_version: "26.3".to_string(),
        lwjgl_version: "3.4.3".to_string(),
        asset_index: "34".to_string(),
        loader: ModLoader::NeoForge {
            version: "26.3.0.115".to_string(),
            neoform_version: "1".to_string(),
        },
        game_dir,
        runtime_root,
        java_path,
        min_ram_mb: min_ram,
        max_ram_mb: max_ram,
        gc_mode: GcMode::G1Gc,
        custom_jvm_args: jvm_args,
        window_width: 1280,
        window_height: 720,
        fullscreen: false,
        quick_play_server: None,
        quick_play_world: None,
        source_prism_instance: Some(prism_inst_name.to_string()),
        standalone_migrated,
        auto_sync_prism: true,
        last_prism_fingerprint: fp,
    }
}

pub fn default_socialrejects_profile(discover_local: bool) -> MinecraftProfile {
    let standalone = standalone_root_dir();
    let standalone_game = standalone
        .join("instances")
        .join("SocialRejectsSMP")
        .join("minecraft");
    let standalone_rt = standalone.join("runtime");
    let prism = prism_root_dir();
    let preferred_instances = ["Fabulously Optimized 26.3", "SocialSMP Capture 26.3"];
    let found_prism = preferred_instances
        .iter()
        .find(|name| prism.join("instances").join(name).join("minecraft").is_dir())
        .copied();

    let (game_dir, runtime_root, java_path, standalone_migrated, source_prism) =
        if discover_local && standalone_game.is_dir() && standalone_rt.join("libraries").is_dir() {
            let java = standalone_rt.join("java-25").join("bin").join(java_bin_name());
            (
                standalone_game.to_string_lossy().to_string(),
                standalone_rt.to_string_lossy().to_string(),
                java.to_string_lossy().to_string(),
                true,
                found_prism.map(str::to_string),
            )
        } else if discover_local {
            if let Some(name) = found_prism {
                let java = prism
                    .join("java")
                    .join("java-runtime-epsilon")
                    .join("bin")
                    .join(java_bin_name());
                (
                    prism
                        .join("instances")
                        .join(name)
                        .join("minecraft")
                        .to_string_lossy()
                        .to_string(),
                    prism.to_string_lossy().to_string(),
                    java.to_string_lossy().to_string(),
                    false,
                    Some(name.to_string()),
                )
            } else {
                let java = standalone_rt.join("java-25").join("bin").join(java_bin_name());
                (
                    standalone_game.to_string_lossy().to_string(),
                    standalone_rt.to_string_lossy().to_string(),
                    java.to_string_lossy().to_string(),
                    true,
                    None,
                )
            }
        } else {
            let java = prism
                .join("java")
                .join("java-runtime-epsilon")
                .join("bin")
                .join(java_bin_name());
            (
                prism
                    .join("instances")
                    .join(preferred_instances[0])
                    .join("minecraft")
                    .to_string_lossy()
                    .to_string(),
                prism.to_string_lossy().to_string(),
                java.to_string_lossy().to_string(),
                false,
                Some(preferred_instances[0].to_string()),
            )
        };

    MinecraftProfile {
        mc_version: "26.3".to_string(),
        lwjgl_version: "3.4.3".to_string(),
        asset_index: "34".to_string(),
        loader: ModLoader::Fabric {
            loader_version: "0.19.5".to_string(),
            intermediary_version: "26.3".to_string(),
        },
        game_dir,
        runtime_root,
        java_path,
        min_ram_mb: 512,
        max_ram_mb: 4096,
        gc_mode: GcMode::G1Gc,
        custom_jvm_args: String::new(),
        window_width: 1280,
        window_height: 720,
        fullscreen: false,
        quick_play_server: Some("smp.socialrejects.xyz".to_string()),
        quick_play_world: None,
        source_prism_instance: source_prism,
        standalone_migrated,
        auto_sync_prism: !standalone_migrated,
        last_prism_fingerprint: 0,
    }
}

#[derive(Debug, Clone, Default)]
pub struct PrismCfgData {
    pub name: Option<String>,
    pub java_path: Option<String>,
    pub jvm_args: Option<String>,
    pub min_ram_mb: Option<u32>,
    pub max_ram_mb: Option<u32>,
    pub total_time_played: Option<u64>,
}

pub fn parse_prism_instance_cfg(cfg_path: &Path) -> PrismCfgData {
    let mut out = PrismCfgData::default();
    let Ok(raw) = fs::read_to_string(cfg_path) else {
        return out;
    };
    let mut section = String::new();
    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        if !section.is_empty() && section != "General" {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim().trim_matches('"').to_string();
            match key {
                "name" if !val.is_empty() => out.name = Some(val),
                "JavaPath" if !val.is_empty() => out.java_path = Some(val),
                "JvmArgs" if !val.is_empty() => out.jvm_args = Some(val),
                "MinMemAlloc" => {
                    if let Ok(n) = val.parse::<u32>() {
                        if n >= 256 {
                            out.min_ram_mb = Some(n);
                        }
                    }
                }
                "MaxMemAlloc" => {
                    if let Ok(n) = val.parse::<u32>() {
                        if n >= 512 {
                            out.max_ram_mb = Some(n);
                        }
                    }
                }
                "totalTimePlayed" => {
                    if let Ok(n) = val.parse::<u64>() {
                        out.total_time_played = Some(n);
                    }
                }
                _ => {}
            }
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct ParsedMmcPack {
    pub mc_version: String,
    pub lwjgl_version: String,
    pub loader: ModLoader,
}

pub fn parse_mmc_pack_json(pack_path: &Path) -> Option<ParsedMmcPack> {
    let raw = fs::read_to_string(pack_path).ok()?;
    let v = serde_json::from_str::<Value>(&raw).ok()?;
    let comps = v.get("components")?.as_array()?;
    let mut mc_version = "26.3".to_string();
    let mut lwjgl_version = "3.4.3".to_string();
    let mut loader = ModLoader::Vanilla;
    let mut fabric_loader_ver = None;
    let mut fabric_interm_ver = None;

    for comp in comps {
        let uid = comp.get("uid").and_then(|u| u.as_str()).unwrap_or("");
        let ver = comp.get("version").and_then(|u| u.as_str()).unwrap_or("");
        match uid {
            "net.minecraft" if !ver.is_empty() => mc_version = ver.to_string(),
            "org.lwjgl3" if !ver.is_empty() => lwjgl_version = ver.to_string(),
            "net.neoforged" if !ver.is_empty() => {
                loader = ModLoader::NeoForge {
                    version: ver.to_string(),
                    neoform_version: "1".to_string(),
                };
            }
            "net.fabricmc.fabric-loader" if !ver.is_empty() => {
                fabric_loader_ver = Some(ver.to_string());
            }
            "net.fabricmc.intermediary" if !ver.is_empty() => {
                fabric_interm_ver = Some(ver.to_string());
            }
            _ => {}
        }
    }
    if let Some(fl) = fabric_loader_ver {
        loader = ModLoader::Fabric {
            loader_version: fl,
            intermediary_version: fabric_interm_ver.unwrap_or_else(|| mc_version.clone()),
        };
    }
    Some(ParsedMmcPack {
        mc_version,
        lwjgl_version,
        loader,
    })
}

#[derive(Debug, Clone)]
pub struct DiscoveredPrismInstance {
    pub folder_name: String,
    pub display_name: String,
    pub profile: MinecraftProfile,
    pub active_mods: usize,
}

pub fn discover_prism_instances() -> Vec<DiscoveredPrismInstance> {
    let prism = prism_root_dir();
    let instances_dir = prism.join("instances");
    let Ok(entries) = fs::read_dir(&instances_dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().to_string();
        let pack_path = path.join("mmc-pack.json");
        let game_dir = if path.join("minecraft").is_dir() {
            path.join("minecraft")
        } else if path.join(".minecraft").is_dir() {
            path.join(".minecraft")
        } else {
            continue;
        };
        let cfg = parse_prism_instance_cfg(&path.join("instance.cfg"));
        let display_name = cfg.name.clone().unwrap_or_else(|| folder_name.clone());

        let parsed = parse_mmc_pack_json(&pack_path).unwrap_or(ParsedMmcPack {
            mc_version: "26.3".to_string(),
            lwjgl_version: "3.4.3".to_string(),
            loader: ModLoader::Vanilla,
        });

        let asset_index =
            read_asset_index_id(&prism, &parsed.mc_version).unwrap_or_else(|| "34".into());
        let active_mods = count_mods(&game_dir).0;
        let java_path = cfg.java_path.unwrap_or_else(|| {
            prism
                .join("java")
                .join("java-runtime-epsilon")
                .join("bin")
                .join(java_bin_name())
                .to_string_lossy()
                .to_string()
        });
        let fp = compute_prism_profile_fingerprint(&path);

        found.push(DiscoveredPrismInstance {
            folder_name: folder_name.clone(),
            display_name,
            active_mods,
            profile: MinecraftProfile {
                mc_version: parsed.mc_version,
                lwjgl_version: parsed.lwjgl_version,
                asset_index,
                loader: parsed.loader,
                game_dir: game_dir.to_string_lossy().to_string(),
                runtime_root: prism.to_string_lossy().to_string(),
                java_path,
                min_ram_mb: cfg.min_ram_mb.unwrap_or(512),
                max_ram_mb: cfg.max_ram_mb.unwrap_or(4096),
                gc_mode: GcMode::G1Gc,
                custom_jvm_args: cfg.jvm_args.unwrap_or_default(),
                window_width: 1280,
                window_height: 720,
                fullscreen: false,
                quick_play_server: None,
                quick_play_world: None,
                source_prism_instance: Some(folder_name),
                standalone_migrated: false,
                auto_sync_prism: true,
                last_prism_fingerprint: fp,
            },
        });
    }
    found.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
    found
}

fn read_asset_index_id(runtime_root: &Path, mc_version: &str) -> Option<String> {
    let meta = runtime_root
        .join("meta")
        .join("net.minecraft")
        .join(format!("{}.json", mc_version));
    let raw = fs::read_to_string(meta).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    v.get("assetIndex")
        .and_then(|a| a.get("id"))
        .and_then(|s| s.as_str())
        .map(|s| s.to_string())
}

pub fn count_mods(game_dir: &Path) -> (usize, usize) {
    let mut active = 0;
    let mut disabled = 0;
    if let Ok(entries) = fs::read_dir(game_dir.join("mods")) {
        for e in entries.flatten() {
            if !e.path().is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".jar") {
                active += 1;
            } else if name.ends_with(".jar.disabled") {
                disabled += 1;
            }
        }
    }
    (active, disabled)
}

pub fn list_worlds(game_dir: &Path) -> Vec<String> {
    let mut items: Vec<(String, std::time::SystemTime)> = Vec::new();
    if let Ok(entries) = fs::read_dir(game_dir.join("saves")) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                let name = e.file_name().to_string_lossy().to_string();
                let mtime = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH);
                items.push((name, mtime));
            }
        }
    }
    items.sort_by(|a, b| b.1.cmp(&a.1));
    items.into_iter().map(|(n, _)| n).collect()
}

pub fn count_resource_packs(game_dir: &Path) -> usize {
    fs::read_dir(game_dir.join("resourcepacks"))
        .map(|rd| rd.flatten().count())
        .unwrap_or(0)
}

pub fn inspect_profile_readiness(profile: &MinecraftProfile) -> ProfileReadiness {
    let mut r = ProfileReadiness::default();
    let game_dir = PathBuf::from(&profile.game_dir);
    let runtime_root = resolve_runtime_root(profile);
    r.runtime_root_resolved = runtime_root.to_string_lossy().to_string();
    r.is_standalone =
        profile.standalone_migrated || runtime_root.starts_with(standalone_root_dir());
    r.game_dir_exists = game_dir.is_dir();

    if r.game_dir_exists {
        let (act, dis) = count_mods(&game_dir);
        r.active_mods = act;
        r.disabled_mods = dis;
        r.worlds = list_worlds(&game_dir);
        r.resource_packs = count_resource_packs(&game_dir);
    }

    if let Some(j) = resolve_java25(profile) {
        r.java_found = true;
        r.java_resolved = j.to_string_lossy().to_string();
    }

    let libraries_dir = runtime_root.join("libraries");
    let assets_dir = runtime_root.join("assets");
    r.asset_index_ready = assets_dir
        .join("indexes")
        .join(format!("{}.json", profile.asset_index))
        .is_file();

    match resolve_classpath_libraries(profile, &runtime_root) {
        Ok((resolved, missing)) => {
            r.libraries_resolved = resolved.len();
            r.libraries_missing = missing.len();
            if !missing.is_empty() {
                r.error_hint = Some(format!(
                    "Missing {} library jar(s), e.g. {}",
                    missing.len(),
                    missing[0]
                ));
            }
        }
        Err(e) => {
            r.libraries_missing = 1;
            r.error_hint = Some(e);
        }
    }

    r.patched_client_ready = match &profile.loader {
        ModLoader::NeoForge { version, .. } => {
            let patched = libraries_dir
                .join("net")
                .join("neoforged")
                .join("minecraft-client-patched")
                .join(version)
                .join(format!("minecraft-client-patched-{}.jar", version));
            let universal = libraries_dir
                .join("net")
                .join("neoforged")
                .join("neoforge")
                .join(version)
                .join(format!("neoforge-{}-universal.jar", version));
            patched.is_file() && universal.is_file()
        }
        _ => true,
    };

    if !r.game_dir_exists && r.error_hint.is_none() {
        r.error_hint = Some("Game directory not found".to_string());
    } else if !r.java_found && r.error_hint.is_none() {
        r.error_hint = Some("Java 25 executable not found".to_string());
    } else if !r.patched_client_ready && r.error_hint.is_none() {
        r.error_hint = Some("NeoForge patched client JAR missing".to_string());
    } else if !r.asset_index_ready && r.error_hint.is_none() {
        r.error_hint = Some(format!("Asset index {}.json missing", profile.asset_index));
    }

    let mode_tag = if r.is_standalone {
        "Standalone"
    } else {
        "Direct Launch"
    };
    r.summary_line = if r.ready_to_launch() {
        format!(
            "{} mods • {} worlds • Java 25 • {}",
            r.active_mods,
            r.worlds.len(),
            mode_tag
        )
    } else if let Some(hint) = &r.error_hint {
        format!("Setup needed: {}", hint)
    } else {
        "Profile not ready".to_string()
    };

    r
}

fn os_rules_allow_windows_x64(rules: Option<&Value>) -> bool {
    let Some(arr) = rules.and_then(|v| v.as_array()) else {
        return true;
    };
    if arr.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in arr {
        let mut matched = true;
        if let Some(os) = rule.get("os") {
            if let Some(name) = os.get("name").and_then(|v| v.as_str()) {
                if name != "windows" {
                    matched = false;
                }
            }
            if let Some(arch) = os.get("arch").and_then(|v| v.as_str()) {
                if arch != "x86_64" && arch != "amd64" && arch != "x64" {
                    matched = false;
                }
            }
        }
        if matched {
            allowed = rule.get("action").and_then(|v| v.as_str()) == Some("allow");
        }
    }
    allowed
}

fn is_wrong_arch_native(name: &str, rel_path: &str) -> bool {
    let combined = format!("{} {}", name, rel_path).to_lowercase();
    combined.contains("natives-windows-x86")
        || combined.contains("natives-windows-arm64")
        || combined.contains("natives-linux")
        || combined.contains("natives-macos")
        || combined.contains("natives-osx")
}

pub fn maven_coord_to_rel_path(coord: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = coord.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0];
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts.get(3).copied().filter(|s| !s.is_empty());
    let group_path = group.replace('.', "/");
    let filename = match classifier {
        Some(c) => format!("{}-{}-{}.jar", artifact, version, c),
        None => format!("{}-{}.jar", artifact, version),
    };
    let rel = format!("{}/{}/{}/{}", group_path, artifact, version, filename);
    let key = match classifier {
        Some(c) => format!("{}:{}:{}", group, artifact, c),
        None => format!("{}:{}", group, artifact),
    };
    Some((key, rel))
}

fn collect_meta_libraries(
    meta_path: &Path,
    libraries_dir: &Path,
    skip_forge_wrapper: bool,
    ordered_keys: &mut Vec<String>,
    by_key: &mut HashMap<String, PathBuf>,
    missing: &mut Vec<String>,
) -> Result<(), String> {
    let raw = fs::read_to_string(meta_path)
        .map_err(|e| format!("Could not read meta {}: {}", meta_path.display(), e))?;
    let json: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid meta JSON {}: {}", meta_path.display(), e))?;

    let Some(libs) = json.get("libraries").and_then(|l| l.as_array()) else {
        return Ok(());
    };

    for lib in libs {
        if !os_rules_allow_windows_x64(lib.get("rules")) {
            continue;
        }
        let name = lib.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if name.is_empty() {
            continue;
        }
        if skip_forge_wrapper && name.contains("ForgeWrapper") {
            continue;
        }
        let explicit_path = lib
            .get("downloads")
            .and_then(|d| d.get("artifact"))
            .and_then(|a| a.get("path"))
            .and_then(|p| p.as_str())
            .unwrap_or("");

        if is_wrong_arch_native(name, explicit_path) {
            continue;
        }

        let Some((key, maven_rel)) = maven_coord_to_rel_path(name) else {
            continue;
        };

        let resolved = if !explicit_path.is_empty() && libraries_dir.join(explicit_path).is_file() {
            Some(libraries_dir.join(explicit_path))
        } else if libraries_dir.join(&maven_rel).is_file() {
            Some(libraries_dir.join(&maven_rel))
        } else {
            None
        };

        if let Some(jar_path) = resolved {
            if !by_key.contains_key(&key) {
                ordered_keys.push(key.clone());
            }
            by_key.insert(key, jar_path);
        } else {
            missing.push(name.to_string());
        }
    }
    Ok(())
}

pub fn resolve_classpath_libraries(
    profile: &MinecraftProfile,
    runtime_root: &Path,
) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let meta_dir = runtime_root.join("meta");
    let libraries_dir = runtime_root.join("libraries");

    let mut ordered_keys: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, PathBuf> = HashMap::new();
    let mut missing: Vec<String> = Vec::new();

    let lwjgl_meta = meta_dir
        .join("org.lwjgl3")
        .join(format!("{}.json", profile.lwjgl_version));
    collect_meta_libraries(
        &lwjgl_meta,
        &libraries_dir,
        false,
        &mut ordered_keys,
        &mut by_key,
        &mut missing,
    )?;

    let mc_meta = meta_dir
        .join("net.minecraft")
        .join(format!("{}.json", profile.mc_version));
    collect_meta_libraries(
        &mc_meta,
        &libraries_dir,
        false,
        &mut ordered_keys,
        &mut by_key,
        &mut missing,
    )?;

    match &profile.loader {
        ModLoader::NeoForge { version, .. } => {
            let neo_meta = meta_dir
                .join("net.neoforged")
                .join(format!("{}.json", version));
            collect_meta_libraries(
                &neo_meta,
                &libraries_dir,
                true,
                &mut ordered_keys,
                &mut by_key,
                &mut missing,
            )?;
        }
        ModLoader::Fabric {
            loader_version,
            intermediary_version,
        } => {
            let interm_meta = meta_dir
                .join("net.fabricmc.intermediary")
                .join(format!("{}.json", intermediary_version));
            if interm_meta.is_file() {
                collect_meta_libraries(
                    &interm_meta,
                    &libraries_dir,
                    false,
                    &mut ordered_keys,
                    &mut by_key,
                    &mut missing,
                )?;
            }
            let fab_meta = meta_dir
                .join("net.fabricmc.fabric-loader")
                .join(format!("{}.json", loader_version));
            collect_meta_libraries(
                &fab_meta,
                &libraries_dir,
                false,
                &mut ordered_keys,
                &mut by_key,
                &mut missing,
            )?;
        }
        ModLoader::Vanilla => {}
    }

    let mut classpath: Vec<PathBuf> = ordered_keys
        .into_iter()
        .filter_map(|k| by_key.remove(&k))
        .collect();

    let client_jar_prism = libraries_dir
        .join("com")
        .join("mojang")
        .join("minecraft")
        .join(&profile.mc_version)
        .join(format!("minecraft-{}-client.jar", profile.mc_version));
    let client_jar_mojang = runtime_root
        .join("versions")
        .join(&profile.mc_version)
        .join(format!("{}.jar", profile.mc_version));

    if client_jar_prism.is_file() {
        classpath.push(client_jar_prism);
    } else if client_jar_mojang.is_file() {
        classpath.push(client_jar_mojang);
    } else {
        missing.push(format!("com.mojang:minecraft:{}:client", profile.mc_version));
    }

    Ok((classpath, missing))
}

fn read_mc_extra_jvm_args(runtime_root: &Path, mc_version: &str) -> Vec<String> {
    let meta = runtime_root
        .join("meta")
        .join("net.minecraft")
        .join(format!("{}.json", mc_version));
    let Ok(raw) = fs::read_to_string(meta) else {
        return vec![
            "-XX:StackShadowPages=32".to_string(),
            "-XX:+UnlockDiagnosticVMOptions".to_string(),
            "-XX:-UseBASE64Intrinsics".to_string(),
        ];
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    v.get("+jvmArgs")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_custom_jvm_args(raw: &str) -> Vec<String> {
    raw.split_whitespace()
        .map(|s| s.trim_matches('"').to_string())
        .filter(|s| {
            !s.is_empty()
                && !s.to_lowercase().starts_with("-xms")
                && !s.to_lowercase().starts_with("-xmx")
        })
        .collect()
}

/// Attempts to automatically repair missing Maven library JARs in `runtime_root/libraries/`
/// by first copying from local PrismLauncher libraries (if present) and otherwise downloading
/// from official Mojang / NeoForge / Fabric / Maven Central repositories.
fn repair_missing_libraries(runtime_root: &Path, missing: &[String]) {
    let libraries_dir = runtime_root.join("libraries");
    let prism_libs = prism_root_dir().join("libraries");
    let maven_bases = [
        "https://libraries.minecraft.net/",
        "https://maven.neoforged.net/releases/",
        "https://maven.fabricmc.net/",
        "https://repo1.maven.org/maven2/",
    ];

    for coord in missing {
        let Some((_, rel_path)) = maven_coord_to_rel_path(coord) else {
            continue;
        };
        let dst = libraries_dir.join(&rel_path);
        if dst.is_file() {
            continue;
        }
        if let Some(parent) = dst.parent() {
            if fs::create_dir_all(parent).is_err() {
                continue;
            }
        }

        // 1. Instant local repair from PrismLauncher libraries (read-only)
        let prism_src = prism_libs.join(&rel_path);
        if prism_src.is_file() && fs::copy(&prism_src, &dst).is_ok() {
            continue;
        }

        // 2. Online Maven repair for clean Windows PCs without PrismLauncher
        let rel_url = rel_path.replace('\\', "/");
        for base in maven_bases {
            let url = format!("{}{}", base, rel_url);
            let part = dst.with_extension("jar.part");
            if crate::pack_updater::http_download_file(&url, &part, |_, _| {}).is_ok() {
                let _ = fs::remove_file(&dst);
                if fs::rename(&part, &dst).is_ok() {
                    break;
                }
            }
            let _ = fs::remove_file(&part);
        }
    }
}

pub fn build_launch_spec(
    profile: &MinecraftProfile,
    account: &LaunchAccount,
) -> Result<LaunchSpec, String> {
    let java_exe = resolve_java25(profile).ok_or_else(|| {
        "Java 25 executable not found. Configure Java 25 in Profile settings.".to_string()
    })?;
    let game_dir = PathBuf::from(&profile.game_dir);
    if !game_dir.is_dir() {
        return Err(format!("Game directory does not exist: {}", game_dir.display()));
    }

    let runtime_root = resolve_runtime_root(profile);
    let libraries_dir = runtime_root.join("libraries");
    let assets_dir = runtime_root.join("assets");
    let natives_dir = game_dir.join(".tovieit-natives");

    let (mut classpath, mut missing) = resolve_classpath_libraries(profile, &runtime_root)?;
    if !missing.is_empty() {
        repair_missing_libraries(&runtime_root, &missing);
        let (repaired_cp, still_missing) = resolve_classpath_libraries(profile, &runtime_root)?;
        classpath = repaired_cp;
        missing = still_missing;
    }
    if !missing.is_empty() {
        return Err(format!(
            "Missing {} required library JAR(s): {}",
            missing.len(),
            missing.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
        ));
    }

    let min_ram = profile.min_ram_mb.clamp(256, profile.max_ram_mb.max(512));
    let max_ram = profile.max_ram_mb.clamp(1024, 65536);

    let mut jvm_args: Vec<String> = vec![
        format!("-Xms{}M", min_ram),
        format!("-Xmx{}M", max_ram),
    ];
    for flag in profile.gc_mode.jvm_flags() {
        jvm_args.push((*flag).to_string());
    }
    for flag in read_mc_extra_jvm_args(&runtime_root, &profile.mc_version) {
        if !jvm_args.contains(&flag) {
            jvm_args.push(flag);
        }
    }

    jvm_args.push("-Djava.net.preferIPv6Addresses=system".to_string());
    jvm_args.push(format!("-Djava.library.path={}", forward_slashes(&natives_dir)));
    jvm_args.push("-Dminecraft.launcher.brand=TovieIT-SocialRejects".to_string());
    jvm_args.push(format!(
        "-Dminecraft.launcher.version={}",
        env!("CARGO_PKG_VERSION")
    ));

    let main_class = match &profile.loader {
        ModLoader::NeoForge { version, .. } => {
            let patched = libraries_dir
                .join("net")
                .join("neoforged")
                .join("minecraft-client-patched")
                .join(version)
                .join(format!("minecraft-client-patched-{}.jar", version));
            if !patched.is_file() {
                return Err(format!(
                    "NeoForge patched client JAR missing: {}",
                    patched.display()
                ));
            }
            jvm_args.push(format!("-DlibraryDirectory={}", forward_slashes(&libraries_dir)));
            jvm_args.push("--add-opens".to_string());
            jvm_args.push("java.base/java.lang.invoke=ALL-UNNAMED".to_string());
            jvm_args.push("--add-exports".to_string());
            jvm_args.push("jdk.naming.dns/com.sun.jndi.dns=java.naming".to_string());
            "net.neoforged.fml.startup.Client".to_string()
        }
        ModLoader::Fabric { .. } => {
            jvm_args.push(format!("-Dfabric.gameVersion={}", profile.mc_version));
            "net.fabricmc.loader.impl.launch.knot.KnotClient".to_string()
        }
        ModLoader::Vanilla => "net.minecraft.client.main.Main".to_string(),
    };

    for custom in parse_custom_jvm_args(&profile.custom_jvm_args) {
        jvm_args.push(custom);
    }

    let user_type = if account.is_microsoft { "msa" } else { "legacy" };
    let mut game_args = vec![
        "--username".to_string(),
        account.username.clone(),
        "--version".to_string(),
        profile.mc_version.clone(),
        "--gameDir".to_string(),
        game_dir.to_string_lossy().to_string(),
        "--assetsDir".to_string(),
        assets_dir.to_string_lossy().to_string(),
        "--assetIndex".to_string(),
        profile.asset_index.clone(),
        "--uuid".to_string(),
        account.uuid.replace('-', ""),
        "--accessToken".to_string(),
        account.access_token.clone(),
        "--userType".to_string(),
        user_type.to_string(),
        "--versionType".to_string(),
        "release".to_string(),
        "--width".to_string(),
        profile.window_width.max(640).to_string(),
        "--height".to_string(),
        profile.window_height.max(480).to_string(),
    ];

    if profile.fullscreen {
        game_args.push("--fullscreen".to_string());
    }

    if let ModLoader::NeoForge {
        version,
        neoform_version,
    } = &profile.loader
    {
        game_args.push("--fml.neoForgeVersion".to_string());
        game_args.push(version.clone());
        game_args.push("--fml.mcVersion".to_string());
        game_args.push(profile.mc_version.clone());
        game_args.push("--fml.neoFormVersion".to_string());
        game_args.push(neoform_version.clone());
    }

    if let Some(world) = &profile.quick_play_world {
        let w = world.trim();
        if !w.is_empty() {
            game_args.push("--quickPlaySingleplayer".to_string());
            game_args.push(w.to_string());
        }
    } else if let Some(server) = &profile.quick_play_server {
        let s = server.trim();
        if !s.is_empty() {
            game_args.push("--quickPlayMultiplayer".to_string());
            game_args.push(s.to_string());
        }
    }

    let argfile_path = game_dir.join(".tovieit-cp.argfile");

    Ok(LaunchSpec {
        java_exe,
        game_dir,
        natives_dir,
        classpath,
        jvm_args,
        main_class,
        game_args,
        argfile_path,
    })
}

pub fn forward_slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

pub fn write_classpath_argfile(spec: &LaunchSpec) -> Result<(), String> {
    let sep = if cfg!(windows) { ";" } else { ":" };
    let cp_joined = spec
        .classpath
        .iter()
        .map(|p| forward_slashes(p))
        .collect::<Vec<_>>()
        .join(sep);
    let content = format!("-cp\n\"{}\"\n", cp_joined);
    fs::write(&spec.argfile_path, content)
        .map_err(|e| format!("Failed to write classpath argfile: {}", e))
}

// ============================================================================
// Automatic PrismLauncher Profile Update Sync (Live Watcher + Pre-Launch Sync)
// ============================================================================

#[derive(Debug, Clone)]
pub struct PrismSyncOutcome {
    pub entry_id: String,
    pub updated_profile: MinecraftProfile,
    pub files_copied: usize,
    pub files_removed: usize,
    pub metadata_updated: bool,
    pub had_changes: bool,
    pub summary: String,
}

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= b as u64;
        *hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
}

fn hash_file_meta(hash: &mut u64, label: &str, path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        if meta.is_file() {
            fnv1a_update(hash, label.as_bytes());
            fnv1a_update(hash, &meta.len().to_le_bytes());
            let mtime_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            fnv1a_update(hash, &mtime_ms.to_le_bytes());
        }
    }
}

fn hash_dir_entries_sorted(hash: &mut u64, root: &Path, prefix: &str, recursive: bool) {
    let Ok(rd) = fs::read_dir(root) else {
        return;
    };
    let mut items: Vec<(String, PathBuf, bool)> = rd
        .flatten()
        .map(|e| {
            let p = e.path();
            let is_dir = p.is_dir();
            let name = e.file_name().to_string_lossy().to_string();
            (name, p, is_dir)
        })
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));

    for (name, path, is_dir) in items {
        let rel = format!("{}/{}", prefix, name);
        if is_dir {
            if recursive {
                hash_dir_entries_sorted(hash, &path, &rel, true);
            } else {
                // For saves/, fingerprint level.dat so world edits are spotted in <1ms
                hash_file_meta(hash, &format!("{}/level.dat", rel), &path.join("level.dat"));
            }
        } else {
            hash_file_meta(hash, &rel, &path);
        }
    }
}

/// Fast (<3 ms) deterministic fingerprint of a PrismLauncher profile's mods, packs, configs,
/// options, saves, instance.cfg, and mmc-pack.json so any update is caught immediately.
pub fn compute_prism_profile_fingerprint(prism_inst_dir: &Path) -> u64 {
    if !prism_inst_dir.is_dir() {
        return 0;
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    hash_file_meta(&mut h, "instance.cfg", &prism_inst_dir.join("instance.cfg"));
    hash_file_meta(&mut h, "mmc-pack.json", &prism_inst_dir.join("mmc-pack.json"));

    let mc_dir = if prism_inst_dir.join("minecraft").is_dir() {
        prism_inst_dir.join("minecraft")
    } else {
        prism_inst_dir.join(".minecraft")
    };
    if mc_dir.is_dir() {
        hash_file_meta(&mut h, "options.txt", &mc_dir.join("options.txt"));
        hash_file_meta(&mut h, "servers.dat", &mc_dir.join("servers.dat"));
        hash_dir_entries_sorted(&mut h, &mc_dir.join("mods"), "mods", false);
        hash_dir_entries_sorted(&mut h, &mc_dir.join("resourcepacks"), "resourcepacks", true);
        hash_dir_entries_sorted(&mut h, &mc_dir.join("shaderpacks"), "shaderpacks", true);
        hash_dir_entries_sorted(&mut h, &mc_dir.join("datapacks"), "datapacks", true);
        hash_dir_entries_sorted(&mut h, &mc_dir.join("config"), "config", true);
        hash_dir_entries_sorted(&mut h, &mc_dir.join("saves"), "saves", false);
    }
    h
}

pub fn prism_instance_dir_for(profile: &MinecraftProfile) -> Option<PathBuf> {
    let inst_name = profile.source_prism_instance.as_deref()?;
    let dir = prism_root_dir().join("instances").join(inst_name);
    if dir.is_dir() {
        Some(dir)
    } else {
        None
    }
}

/// True once a remote pack sync has installed this instance. From then on the pack
/// manifest decides which files belong in it, so nothing is copied over them from
/// the Prism profile the instance may once have been imported from.
pub fn is_pack_managed(game_dir: &Path) -> bool {
    crate::pack_updater::read_local_pack_state(game_dir).is_some()
}

fn pack_managed_error(entry_name: &str) -> String {
    format!(
        "{} is installed from its online pack, so Prism files are not copied over it.",
        entry_name
    )
}

pub fn prism_profile_has_update(profile: &MinecraftProfile) -> Option<u64> {
    if !profile.auto_sync_prism || is_pack_managed(Path::new(&profile.game_dir)) {
        return None;
    }
    let inst_dir = prism_instance_dir_for(profile)?;
    let fp = compute_prism_profile_fingerprint(&inst_dir);
    if fp != 0 && fp != profile.last_prism_fingerprint {
        Some(fp)
    } else {
        None
    }
}

fn file_needs_copy(src: &Path, dst: &Path, only_if_newer: bool) -> bool {
    let Ok(sm) = fs::metadata(src) else {
        return false;
    };
    let Ok(dm) = fs::metadata(dst) else {
        return true;
    };
    if !dm.is_file() {
        return true;
    }
    let s_mtime = sm.modified().unwrap_or(UNIX_EPOCH);
    let d_mtime = dm.modified().unwrap_or(UNIX_EPOCH);
    if only_if_newer {
        s_mtime > d_mtime
    } else {
        sm.len() != dm.len() || s_mtime != d_mtime
    }
}

fn copy_file_preserving_check(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create {}: {}", parent.display(), e))?;
    }
    fs::copy(src, dst)
        .map_err(|e| format!("Could not copy {} -> {}: {}", src.display(), dst.display(), e))?;
    // Windows keeps the timestamp on copy, Unix does not. Without this the next
    // sync would see every mirrored file as changed forever.
    preserve_modified_time(src, dst);
    Ok(())
}

fn preserve_modified_time(src: &Path, dst: &Path) {
    let Ok(modified) = fs::metadata(src).and_then(|meta| meta.modified()) else {
        return;
    };
    let Ok(file) = fs::OpenOptions::new().write(true).open(dst) else {
        return;
    };
    let _ = file.set_times(fs::FileTimes::new().set_modified(modified));
}

/// Mirror-syncs a directory (mods/, resourcepacks/, shaderpacks/, datapacks/):
/// copies new/updated files AND removes stale files deleted in Prism (prevents duplicate mod JARs).
fn mirror_sync_dir(
    src_dir: &Path,
    dst_dir: &Path,
    copied: &mut usize,
    removed: &mut usize,
) -> Result<(), String> {
    if !src_dir.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dst_dir)
        .map_err(|e| format!("Could not create {}: {}", dst_dir.display(), e))?;

    let mut src_rel_files: HashSet<PathBuf> = HashSet::new();
    let mut jobs: Vec<(PathBuf, PathBuf)> = Vec::new();
    collect_dir_files(src_dir, dst_dir, &HashSet::new(), &mut jobs);

    for (s, d) in jobs {
        if let Ok(rel) = s.strip_prefix(src_dir) {
            src_rel_files.insert(rel.to_path_buf());
        }
        if file_needs_copy(&s, &d, false) {
            copy_file_preserving_check(&s, &d)?;
            *copied += 1;
        }
    }

    // Remove files in dst_dir that no longer exist in src_dir
    let mut dst_files: Vec<(PathBuf, PathBuf)> = Vec::new();
    collect_dir_files(dst_dir, dst_dir, &HashSet::new(), &mut dst_files);
    for (d_path, _) in dst_files {
        if let Ok(rel) = d_path.strip_prefix(dst_dir) {
            if !src_rel_files.contains(rel) && fs::remove_file(&d_path).is_ok() {
                *removed += 1;
            }
        }
    }
    Ok(())
}

/// Additive newer-sync (config/, saves/): copies missing or strictly newer files from Prism
/// without deleting worlds/configs created inside our standalone launcher.
fn additive_newer_sync_dir(
    src_dir: &Path,
    dst_dir: &Path,
    copied: &mut usize,
) -> Result<(), String> {
    if !src_dir.is_dir() {
        return Ok(());
    }
    let mut jobs: Vec<(PathBuf, PathBuf)> = Vec::new();
    collect_dir_files(src_dir, dst_dir, &HashSet::new(), &mut jobs);
    for (s, d) in jobs {
        if file_needs_copy(&s, &d, true) {
            copy_file_preserving_check(&s, &d)?;
            *copied += 1;
        }
    }
    Ok(())
}

/// Synchronizes updates from a PrismLauncher instance directory into our launcher profile
/// (both metadata in Direct mode AND full mirrored mods/packs/configs/runtime in Standalone mode).
pub fn sync_profile_from_prism_dir(
    entry_id: &str,
    entry_name: &str,
    profile: &MinecraftProfile,
    prism_root: &Path,
    prism_inst_dir: &Path,
) -> Result<PrismSyncOutcome, String> {
    if !prism_inst_dir.is_dir() {
        return Err(format!(
            "Prism profile folder not found: {}",
            prism_inst_dir.display()
        ));
    }
    // Every Prism sync (automatic, before a launch, "check for updates", "sync now")
    // ends up here. A pack-managed instance is refused as a whole: mirroring would
    // replace pack files and the Prism loader settings would replace the pack's.
    if is_pack_managed(Path::new(&profile.game_dir)) {
        return Err(pack_managed_error(entry_name));
    }
    let new_fp = compute_prism_profile_fingerprint(prism_inst_dir);
    let mut updated = profile.clone();
    let mut metadata_updated = false;
    let mut files_copied = 0usize;
    let mut files_removed = 0usize;

    // 1. Sync instance.cfg (JVM args, RAM)
    let cfg = parse_prism_instance_cfg(&prism_inst_dir.join("instance.cfg"));
    if let Some(jvm) = cfg.jvm_args {
        if jvm != updated.custom_jvm_args {
            updated.custom_jvm_args = jvm;
            metadata_updated = true;
        }
    }
    if let Some(max_ram) = cfg.max_ram_mb {
        if max_ram != updated.max_ram_mb {
            updated.max_ram_mb = max_ram;
            metadata_updated = true;
        }
    }
    if let Some(min_ram) = cfg.min_ram_mb {
        if min_ram != updated.min_ram_mb {
            updated.min_ram_mb = min_ram;
            metadata_updated = true;
        }
    }

    // 2. Sync mmc-pack.json (MC version, NeoForge/Fabric loader, LWJGL)
    if let Some(pack) = parse_mmc_pack_json(&prism_inst_dir.join("mmc-pack.json")) {
        if pack.mc_version != updated.mc_version {
            updated.mc_version = pack.mc_version;
            if let Some(ai) = read_asset_index_id(prism_root, &updated.mc_version) {
                updated.asset_index = ai;
            }
            metadata_updated = true;
        }
        if pack.lwjgl_version != updated.lwjgl_version {
            updated.lwjgl_version = pack.lwjgl_version;
            metadata_updated = true;
        }
        if pack.loader != updated.loader {
            updated.loader = pack.loader;
            metadata_updated = true;
        }
    }

    // 3. If standalone migrated, mirror mods/packs/configs/saves & any updated runtime jars
    let src_mc = if prism_inst_dir.join("minecraft").is_dir() {
        prism_inst_dir.join("minecraft")
    } else {
        prism_inst_dir.join(".minecraft")
    };
    let dst_mc = PathBuf::from(&updated.game_dir);

    if updated.standalone_migrated && src_mc.is_dir() && src_mc != dst_mc {
        for mirrored in ["mods", "resourcepacks", "shaderpacks", "datapacks"] {
            mirror_sync_dir(
                &src_mc.join(mirrored),
                &dst_mc.join(mirrored),
                &mut files_copied,
                &mut files_removed,
            )?;
        }
        additive_newer_sync_dir(&src_mc.join("config"), &dst_mc.join("config"), &mut files_copied)?;
        additive_newer_sync_dir(&src_mc.join("saves"), &dst_mc.join("saves"), &mut files_copied)?;

        for single in ["options.txt", "servers.dat"] {
            let s = src_mc.join(single);
            let d = dst_mc.join(single);
            if s.is_file() && file_needs_copy(&s, &d, true) {
                copy_file_preserving_check(&s, &d)?;
                files_copied += 1;
            }
        }

        // If loader/MC version updated in mmc-pack.json, sync updated meta & libraries too
        if metadata_updated && prism_root.join("libraries").is_dir() {
            let dest_rt = PathBuf::from(&updated.runtime_root);
            let dest_meta = dest_rt.join("meta");
            let dest_libs = dest_rt.join("libraries");
            let meta_rels = vec![
                format!("net.minecraft/{}.json", updated.mc_version),
                format!("org.lwjgl3/{}.json", updated.lwjgl_version),
                match &updated.loader {
                    ModLoader::NeoForge { version, .. } => format!("net.neoforged/{}.json", version),
                    ModLoader::Fabric { loader_version, .. } => {
                        format!("net.fabricmc.fabric-loader/{}.json", loader_version)
                    }
                    ModLoader::Vanilla => String::new(),
                },
            ];
            for rel in meta_rels {
                if !rel.is_empty() {
                    let s = prism_root.join("meta").join(&rel);
                    let d = dest_meta.join(&rel);
                    if s.is_file() && file_needs_copy(&s, &d, false) {
                        copy_file_preserving_check(&s, &d)?;
                        files_copied += 1;
                    }
                }
            }
            if let Ok((cp, _)) = resolve_classpath_libraries(&updated, prism_root) {
                let src_libs = prism_root.join("libraries");
                for jar in cp {
                    if let Ok(rel) = jar.strip_prefix(&src_libs) {
                        let d = dest_libs.join(rel);
                        if file_needs_copy(&jar, &d, false) {
                            copy_file_preserving_check(&jar, &d)?;
                            files_copied += 1;
                        }
                    }
                }
            }
            if let ModLoader::NeoForge { version, .. } = &updated.loader {
                let src_libs = prism_root.join("libraries");
                for rel in [
                    format!(
                        "net/neoforged/minecraft-client-patched/{}/minecraft-client-patched-{}.jar",
                        version, version
                    ),
                    format!("net/neoforged/neoforge/{}/neoforge-{}-universal.jar", version, version),
                ] {
                    let s = src_libs.join(&rel);
                    let d = dest_libs.join(&rel);
                    if s.is_file() && file_needs_copy(&s, &d, false) {
                        copy_file_preserving_check(&s, &d)?;
                        files_copied += 1;
                    }
                }
            }
        }
    }

    let fp_changed = new_fp != 0 && new_fp != profile.last_prism_fingerprint;
    updated.last_prism_fingerprint = new_fp;

    let had_changes = files_copied > 0 || files_removed > 0 || metadata_updated || fp_changed;
    let mut outcome = PrismSyncOutcome {
        entry_id: entry_id.to_string(),
        updated_profile: updated,
        files_copied,
        files_removed,
        metadata_updated,
        had_changes,
        summary: String::new(),
    };
    outcome.summary = if outcome.files_copied > 0 || outcome.files_removed > 0 {
        format!(
            "Prism update synced into {} ({} updated, {} removed)",
            entry_name, outcome.files_copied, outcome.files_removed
        )
    } else if outcome.metadata_updated {
        format!("Prism profile settings synced into {}", entry_name)
    } else if fp_changed {
        format!("{} refreshed from live Prism profile", entry_name)
    } else {
        format!("{} is already in sync with Prism", entry_name)
    };
    Ok(outcome)
}

pub fn sync_profile_from_prism(
    entry_id: &str,
    entry_name: &str,
    profile: &MinecraftProfile,
) -> Result<PrismSyncOutcome, String> {
    let prism_root = prism_root_dir();
    let inst_dir = prism_instance_dir_for(profile)
        .ok_or_else(|| "No linked PrismLauncher profile found.".to_string())?;
    sync_profile_from_prism_dir(entry_id, entry_name, profile, &prism_root, &inst_dir)
}

pub fn spawn_prism_sync_job(
    entry_id: String,
    entry_name: String,
    profile: MinecraftProfile,
) -> Arc<Mutex<Option<Result<PrismSyncOutcome, String>>>> {
    let slot = Arc::new(Mutex::new(None));
    let bg = Arc::clone(&slot);
    std::thread::spawn(move || {
        let res = sync_profile_from_prism(&entry_id, &entry_name, &profile);
        if let Ok(mut g) = bg.lock() {
            *g = Some(res);
        }
    });
    slot
}

// ============================================================================
// Standalone Migration (Detach Profile + Runtime completely from PrismLauncher)
// ============================================================================

#[derive(Debug, Clone)]
pub struct MigrationProgress {
    pub running: bool,
    pub finished: bool,
    pub succeeded: bool,
    pub phase: String,
    pub files_copied: usize,
    pub files_total: usize,
    pub error: Option<String>,
    pub updated_profile: Option<MinecraftProfile>,
    pub target_entry_id: String,
}

impl MigrationProgress {
    pub fn ratio(&self) -> f32 {
        if self.files_total == 0 {
            if self.finished && self.succeeded {
                1.0
            } else {
                0.05
            }
        } else {
            (self.files_copied as f32 / self.files_total as f32).clamp(0.02, 1.0)
        }
    }
}

pub fn start_standalone_migration(
    entry_id: String,
    instance_folder_name: String,
    profile: MinecraftProfile,
) -> Arc<Mutex<MigrationProgress>> {
    let progress = Arc::new(Mutex::new(MigrationProgress {
        running: true,
        finished: false,
        succeeded: false,
        phase: "Scanning StillBell files & runtime...".to_string(),
        files_copied: 0,
        files_total: 1,
        error: None,
        updated_profile: None,
        target_entry_id: entry_id,
    }));

    let prog_bg = Arc::clone(&progress);
    std::thread::spawn(move || {
        match run_standalone_migration(&instance_folder_name, &profile, &prog_bg) {
            Ok(new_profile) => {
                if let Ok(mut p) = prog_bg.lock() {
                    p.running = false;
                    p.finished = true;
                    p.succeeded = true;
                    p.phase = "Standalone ready — PrismLauncher is no longer needed!".to_string();
                    p.updated_profile = Some(new_profile);
                }
            }
            Err(err) => {
                if let Ok(mut p) = prog_bg.lock() {
                    p.running = false;
                    p.finished = true;
                    p.succeeded = false;
                    p.phase = "Migration failed".to_string();
                    p.error = Some(err);
                }
            }
        }
    });

    progress
}

fn update_mig(prog: &Arc<Mutex<MigrationProgress>>, phase: &str, copied: usize, total: usize) {
    if let Ok(mut p) = prog.lock() {
        p.phase = phase.to_string();
        p.files_copied = copied;
        p.files_total = total.max(1);
    }
}

fn run_standalone_migration(
    instance_folder_name: &str,
    profile: &MinecraftProfile,
    prog: &Arc<Mutex<MigrationProgress>>,
) -> Result<MinecraftProfile, String> {
    let prism_root = prism_root_dir();
    let src_runtime = if profile.standalone_migrated && prism_root.join("libraries").is_dir() {
        prism_root.clone()
    } else {
        resolve_runtime_root(profile)
    };
    let src_inst_dir = profile
        .source_prism_instance
        .as_ref()
        .map(|inst| prism_root.join("instances").join(inst));
    let src_game = if profile.standalone_migrated {
        src_inst_dir
            .as_ref()
            .map(|d| d.join("minecraft"))
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| PathBuf::from(&profile.game_dir))
    } else {
        PathBuf::from(&profile.game_dir)
    };
    if !src_game.is_dir() {
        return Err(format!("Source game folder missing: {}", src_game.display()));
    }

    let dest_root = standalone_root_dir();
    let dest_rt = dest_root.join("runtime");
    let dest_java = dest_rt.join("java-25");
    let dest_libs = dest_rt.join("libraries");
    let dest_meta = dest_rt.join("meta");
    let dest_assets = dest_rt.join("assets");
    let dest_game = dest_root
        .join("instances")
        .join(instance_folder_name)
        .join("minecraft");
    // Copying a Prism profile again would overwrite the files a pack sync installed.
    if is_pack_managed(&dest_game) {
        return Err(pack_managed_error(instance_folder_name));
    }

    let mut copy_jobs: Vec<(PathBuf, PathBuf)> = Vec::new();

    if let Some(java_exe) = resolve_java25(profile) {
        if let Some(java_home) = java_exe.parent().and_then(|b| b.parent()) {
            collect_dir_files(java_home, &dest_java, &HashSet::new(), &mut copy_jobs);
        }
    } else {
        return Err("Java 25 runtime not found to copy.".to_string());
    }

    let meta_rels = vec![
        format!("net.minecraft/{}.json", profile.mc_version),
        format!("org.lwjgl3/{}.json", profile.lwjgl_version),
        match &profile.loader {
            ModLoader::NeoForge { version, .. } => format!("net.neoforged/{}.json", version),
            ModLoader::Fabric { loader_version, .. } => {
                format!("net.fabricmc.fabric-loader/{}.json", loader_version)
            }
            ModLoader::Vanilla => String::new(),
        },
        match &profile.loader {
            ModLoader::Fabric {
                intermediary_version,
                ..
            } => format!("net.fabricmc.intermediary/{}.json", intermediary_version),
            _ => String::new(),
        },
    ];
    for rel in meta_rels {
        if rel.is_empty() {
            continue;
        }
        let s = src_runtime.join("meta").join(&rel);
        if s.is_file() {
            copy_jobs.push((s, dest_meta.join(&rel)));
        }
    }

    let (classpath, missing) = resolve_classpath_libraries(profile, &src_runtime)?;
    if !missing.is_empty() {
        return Err(format!(
            "Cannot migrate: missing {} library JAR(s).",
            missing.len()
        ));
    }
    let src_libs = src_runtime.join("libraries");
    for jar in classpath {
        if let Ok(rel) = jar.strip_prefix(&src_libs) {
            copy_jobs.push((jar.clone(), dest_libs.join(rel)));
        }
    }
    if let ModLoader::NeoForge { version, .. } = &profile.loader {
        let extras = [
            format!(
                "net/neoforged/minecraft-client-patched/{}/minecraft-client-patched-{}.jar",
                version, version
            ),
            format!("net/neoforged/neoforge/{}/neoforge-{}-universal.jar", version, version),
            format!("net/neoforged/neoforge/{}/neoforge-{}-installer.jar", version, version),
        ];
        for rel in extras {
            let s = src_libs.join(&rel);
            if s.is_file() {
                copy_jobs.push((s, dest_libs.join(&rel)));
            }
        }
    }

    let idx_rel = format!("indexes/{}.json", profile.asset_index);
    let src_idx = src_runtime.join("assets").join(&idx_rel);
    if src_idx.is_file() {
        copy_jobs.push((src_idx.clone(), dest_assets.join(&idx_rel)));
        if let Ok(raw) = fs::read_to_string(&src_idx) {
            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                if let Some(objs) = v.get("objects").and_then(|o| o.as_object()) {
                    let mut seen_hashes = HashSet::new();
                    for obj in objs.values() {
                        if let Some(hash) = obj.get("hash").and_then(|h| h.as_str()) {
                            if hash.len() >= 2 && seen_hashes.insert(hash.to_string()) {
                                let prefix = &hash[..2];
                                let rel = format!("objects/{}/{}", prefix, hash);
                                let s = src_runtime.join("assets").join(&rel);
                                if s.is_file() {
                                    copy_jobs.push((s, dest_assets.join(&rel)));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let skip_dirs: HashSet<String> = [
        "logs",
        "crash-reports",
        ".cache",
        ".tovieit-natives",
        "natives",
        "libraries",
        "assets",
        "versions",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    if src_game != dest_game {
        collect_dir_files(&src_game, &dest_game, &skip_dirs, &mut copy_jobs);
    }

    let total = copy_jobs.len().max(1);
    update_mig(
        prog,
        &format!("Copying {} standalone files (Java 25 + MC 26.3 + StillBell)...", total),
        0,
        total,
    );

    for (i, (src, dst)) in copy_jobs.into_iter().enumerate() {
        if file_needs_copy(&src, &dst, false) {
            copy_file_preserving_check(&src, &dst)?;
        }
        if i % 25 == 0 || i + 1 == total {
            let phase = if i < total / 4 {
                format!("Copying runtime & Java 25 ({}/{})", i + 1, total)
            } else if i < (total * 3) / 4 {
                format!("Copying MC 26.3 assets ({}/{})", i + 1, total)
            } else {
                format!("Copying StillBell mods, packs & saves ({}/{})", i + 1, total)
            };
            update_mig(prog, &phase, i + 1, total);
        }
    }

    // Mirror-clean removed mods/packs if re-copying into existing standalone dir
    if src_game != dest_game {
        let mut dummy_c = 0;
        let mut dummy_r = 0;
        for mirrored in ["mods", "resourcepacks", "shaderpacks", "datapacks"] {
            let _ = mirror_sync_dir(
                &src_game.join(mirrored),
                &dest_game.join(mirrored),
                &mut dummy_c,
                &mut dummy_r,
            );
        }
    }

    let mut updated = profile.clone();
    updated.game_dir = dest_game.to_string_lossy().to_string();
    updated.runtime_root = dest_rt.to_string_lossy().to_string();
    updated.java_path = dest_java
        .join("bin")
        .join(java_bin_name())
        .to_string_lossy()
        .to_string();
    updated.standalone_migrated = true;
    updated.auto_sync_prism = true;
    if let Some(d) = src_inst_dir.filter(|p| p.is_dir()) {
        updated.last_prism_fingerprint = compute_prism_profile_fingerprint(&d);
    }

    Ok(updated)
}

fn collect_dir_files(
    src_root: &Path,
    dst_root: &Path,
    skip_top_dirs: &HashSet<String>,
    out: &mut Vec<(PathBuf, PathBuf)>,
) {
    collect_dir_files_inner(src_root, src_root, dst_root, skip_top_dirs, true, out);
}

fn collect_dir_files_inner(
    cur: &Path,
    base_src: &Path,
    base_dst: &Path,
    skip_top_dirs: &HashSet<String>,
    is_root: bool,
    out: &mut Vec<(PathBuf, PathBuf)>,
) {
    let Ok(entries) = fs::read_dir(cur) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if is_root && skip_top_dirs.contains(&name.to_lowercase()) {
                continue;
            }
            collect_dir_files_inner(&p, base_src, base_dst, skip_top_dirs, false, out);
        } else if p.is_file() {
            if is_root && name == ".tovieit-cp.argfile" {
                continue;
            }
            if let Ok(rel) = p.strip_prefix(base_src) {
                let dst = base_dst.join(rel);
                out.push((p, dst));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prism_auto_sync_mirrors_mods_updates_cfg_and_is_idempotent() {
        let base = std::env::temp_dir().join(format!(
            "tovieit_prism_sync_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let prism_root = base.join("prism");
        let prism_inst = prism_root.join("instances").join("StillBellTest");
        let prism_mc = prism_inst.join("minecraft");
        let standalone_mc = base.join("standalone").join("StillBell").join("minecraft");

        fs::create_dir_all(prism_mc.join("mods")).unwrap();
        fs::create_dir_all(prism_mc.join("resourcepacks")).unwrap();
        fs::create_dir_all(standalone_mc.join("mods")).unwrap();
        fs::create_dir_all(standalone_mc.join("resourcepacks")).unwrap();

        // Initial state: Prism has new mod v2 + updated pack, standalone still has stale mod v1
        fs::write(
            prism_inst.join("instance.cfg"),
            "[General]\nMaxMemAlloc=10240\nJvmArgs=\"-Daetherfall.headbasis.helmet=true -Dstillbell.sync=1\"\n",
        )
        .unwrap();
        fs::write(prism_mc.join("mods").join("stillbell-core-0.2.jar"), b"NEW_CORE_V2").unwrap();
        fs::write(standalone_mc.join("mods").join("stillbell-core-0.1.jar"), b"OLD_CORE_V1").unwrap();
        fs::write(prism_mc.join("resourcepacks").join("stillbell-pack.zip"), b"PACK_V2").unwrap();

        let profile = MinecraftProfile {
            mc_version: "26.3".into(),
            lwjgl_version: "3.4.3".into(),
            asset_index: "34".into(),
            loader: ModLoader::NeoForge {
                version: "26.3.0.115".into(),
                neoform_version: "1".into(),
            },
            game_dir: standalone_mc.to_string_lossy().to_string(),
            runtime_root: base.join("standalone").join("runtime").to_string_lossy().to_string(),
            java_path: String::new(),
            min_ram_mb: 512,
            max_ram_mb: 8192,
            gc_mode: GcMode::G1Gc,
            custom_jvm_args: "-Daetherfall.headbasis.helmet=true".into(),
            window_width: 1280,
            window_height: 720,
            fullscreen: false,
            quick_play_server: None,
            quick_play_world: None,
            source_prism_instance: Some("StillBellTest".into()),
            standalone_migrated: true,
            auto_sync_prism: true,
            last_prism_fingerprint: 1,
        };

        let out = sync_profile_from_prism_dir(
            "stillbell",
            "StillBell",
            &profile,
            &prism_root,
            &prism_inst,
        )
        .unwrap();

        assert!(out.had_changes);
        assert!(out.metadata_updated);
        assert_eq!(out.files_copied, 2);
        assert_eq!(out.files_removed, 1);
        assert_eq!(out.updated_profile.max_ram_mb, 10240);
        assert!(out.updated_profile.custom_jvm_args.contains("-Dstillbell.sync=1"));
        assert!(standalone_mc.join("mods").join("stillbell-core-0.2.jar").is_file());
        assert!(!standalone_mc.join("mods").join("stillbell-core-0.1.jar").exists());
        assert_eq!(
            fs::read(standalone_mc.join("resourcepacks").join("stillbell-pack.zip")).unwrap(),
            b"PACK_V2"
        );

        // Second sync with unchanged Prism profile must report zero changes
        let out2 = sync_profile_from_prism_dir(
            "stillbell",
            "StillBell",
            &out.updated_profile,
            &prism_root,
            &prism_inst,
        )
        .unwrap();
        assert!(!out2.had_changes);
        assert_eq!(out2.files_copied, 0);
        assert_eq!(out2.files_removed, 0);

        // Once a remote pack sync has installed the instance, Prism may not touch it
        // any more: the pack's files stay, Prism's are not copied in.
        fs::write(prism_mc.join("mods").join("stillbell-core-0.2.jar"), b"PRISM_CORE_V3_LONGER")
            .unwrap();
        fs::write(prism_mc.join("mods").join("prism-only.jar"), b"EXTRA").unwrap();
        fs::write(standalone_mc.join("mods").join("pack-only.jar"), b"FROM_PACK").unwrap();
        crate::pack_updater::write_local_pack_state(
            &standalone_mc,
            &crate::pack_updater::LocalPackState {
                pack_id: "stillbell".into(),
                version: "0.1.1".into(),
                file_count: 2,
            },
        )
        .unwrap();
        assert!(is_pack_managed(&standalone_mc));
        let refused = sync_profile_from_prism_dir(
            "stillbell",
            "StillBell",
            &out2.updated_profile,
            &prism_root,
            &prism_inst,
        );
        assert!(refused.is_err());
        assert_eq!(
            fs::read(standalone_mc.join("mods").join("stillbell-core-0.2.jar")).unwrap(),
            b"NEW_CORE_V2"
        );
        assert!(standalone_mc.join("mods").join("pack-only.jar").is_file());
        assert!(!standalone_mc.join("mods").join("prism-only.jar").exists());

        let _ = fs::remove_dir_all(&base);
    }
}
