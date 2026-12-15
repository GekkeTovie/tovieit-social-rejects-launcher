//! Real remote pack updater (tovie.it.com/launcher), standalone Minecraft 26.3 + Java 25 +
//! NeoForge/Fabric runtime bootstrapper, and Tonebox GitHub Releases installer integration.
//!
//! Uses pure-Rust SHA-256 and native Windows WinHTTP (zero OpenSSL / reqwest bloat).

use crate::mc_engine::{
    maven_coord_to_rel_path, prefer_console_java, resolve_java25, standalone_root_dir, GcMode,
    MinecraftProfile, ModLoader,
};
use crate::updater::{
    is_newer_version, parse_release_json, ReleaseInfo, CURRENT_VERSION,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;


#[cfg(windows)]
mod stillbell_http;

pub const STILLBELL_MANIFEST_URL: &str =
    "https://tovie.it.com/launcher/api/stillbell/manifest";
pub const STILLBELL_VERIFY_CODE_URL: &str =
    "https://tovie.it.com/launcher/api/stillbell/verify-code";
pub const STILLBELL_FEEDBACK_URL: &str =
    "https://tovie.it.com/launcher/api/stillbell/feedback";
pub const STILLBELL_TEST_SERVER_ADDR: &str = "tovie.it.com:40025";
pub const STILLBELL_TEST_SERVER_NAME: &str = "StillBell Dev Test Server";
pub const SOCIALREJECTS_MANIFEST_URL: &str =
    "https://tovie.it.com/launcher/packs/socialrejectssmp/manifest.json";
pub const TONEBOX_GITHUB_REPO: &str = "GekkeTovie/tonebox";

// ============================================================================
// Pure-Rust FIPS 180-4 SHA-256
// ============================================================================

pub struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    pub fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len * 8;
        self.update(&[0x80]);
        if self.buf_len > 56 {
            let pad = [0u8; 64];
            let rem = 64 - self.buf_len;
            self.update(&pad[..rem]);
        }
        let pad_zeros = 56 - self.buf_len;
        if pad_zeros > 0 {
            let pad = [0u8; 56];
            self.update(&pad[..pad_zeros]);
        }
        self.update(&bit_len.to_be_bytes());
        let mut out = String::with_capacity(64);
        for word in self.h {
            out.push_str(&format!("{:08x}", word));
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.h[0] = self.h[0].wrapping_add(a);
        self.h[1] = self.h[1].wrapping_add(b);
        self.h[2] = self.h[2].wrapping_add(c);
        self.h[3] = self.h[3].wrapping_add(d);
        self.h[4] = self.h[4].wrapping_add(e);
        self.h[5] = self.h[5].wrapping_add(f);
        self.h[6] = self.h[6].wrapping_add(g);
        self.h[7] = self.h[7].wrapping_add(h);
    }
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open {}: {}", path.display(), e))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("Could not read {}: {}", path.display(), e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

/// Hashes this process has already computed, valid while a file keeps its size and
/// modification time. The pack check runs every few minutes; without this it would
/// read every mod JAR again each time.
static SHA256_SEEN: Mutex<Option<HashMap<PathBuf, (u64, SystemTime, String)>>> = Mutex::new(None);

fn sha256_file_cached(path: &Path, meta: &fs::Metadata) -> Result<String, String> {
    let stamp = meta.modified().ok().map(|modified| (meta.len(), modified));
    if let (Some(stamp), Ok(seen)) = (stamp, SHA256_SEEN.lock()) {
        if let Some((len, modified, hash)) = seen.as_ref().and_then(|m| m.get(path)) {
            if (*len, *modified) == stamp {
                return Ok(hash.clone());
            }
        }
    }
    let hash = sha256_file(path)?;
    if let (Some((len, modified)), Ok(mut seen)) = (stamp, SHA256_SEEN.lock()) {
        seen.get_or_insert_with(HashMap::new)
            .insert(path.to_path_buf(), (len, modified, hash.clone()));
    }
    Ok(hash)
}

pub fn parse_sha256_text(text: &str) -> Option<String> {
    let tok = text.split_whitespace().next()?.trim().to_ascii_lowercase();
    if tok.len() == 64 && tok.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(tok)
    } else {
        None
    }
}

// ============================================================================
// Tonebox Local Install Detection & GitHub Installer Runner
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct ToneboxInstallInfo {
    pub installed: bool,
    pub version: Option<String>,
    pub exe_path: Option<PathBuf>,
}

pub fn default_tonebox_exe() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
                .join("AppData")
                .join("Local")
        });
    base.join("Programs").join("Tonebox").join("Tonebox.exe")
}

#[cfg(windows)]
fn read_hkcu_reg_string(subkey: &str, value_name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
    };
    let sub_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val_w: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut kind: u32 = 0;
        let mut byte_len: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            &mut byte_len,
        );
        if rc != 0 || kind != REG_SZ || byte_len < 2 {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (byte_len as usize + 1) / 2];
        let rc2 = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            buf.as_mut_ptr() as *mut u8,
            &mut byte_len,
        );
        RegCloseKey(hkey);
        if rc2 != 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
}

#[cfg(not(windows))]
fn read_hkcu_reg_string(_subkey: &str, _value_name: &str) -> Option<String> {
    None
}

pub fn detect_tonebox_install() -> ToneboxInstallInfo {
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Tonebox";
    let reg_ver = read_hkcu_reg_string(KEY, "DisplayVersion");
    let reg_dir = read_hkcu_reg_string(KEY, "InstallLocation");

    let mut exe_candidates = Vec::new();
    if let Some(dir) = reg_dir {
        exe_candidates.push(PathBuf::from(dir).join("Tonebox.exe"));
    }
    exe_candidates.push(default_tonebox_exe());

    for cand in exe_candidates {
        if cand.is_file() {
            return ToneboxInstallInfo {
                installed: true,
                version: reg_ver.or_else(|| Some("0.1.0".to_string())),
                exe_path: Some(cand),
            };
        }
    }

    ToneboxInstallInfo {
        installed: false,
        version: None,
        exe_path: None,
    }
}

#[derive(Debug, Clone)]
pub struct ToneboxCheckResult {
    pub local: ToneboxInstallInfo,
    pub release: Option<ReleaseInfo>,
    pub sha256_url: Option<String>,
    #[allow(dead_code)]
    pub error: Option<String>,
    /// True when the check itself failed, so the card must not say "up to date".
    pub failed: bool,
}

/// Fallback for when the plain GitHub pages do not answer: the JSON API.
fn tonebox_release_from_api(repo: &str) -> Result<Option<ReleaseInfo>, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo);
    match http_get_text(&url, true) {
        Ok((200, body)) => {
            let v: Value = serde_json::from_str(&body)
                .map_err(|e| format!("Invalid Tonebox GitHub JSON: {}", e))?;
            Ok(parse_release_json(repo, &v))
        }
        Ok((404, _)) => Ok(None),
        Ok((code, _)) => Err(format!("Tonebox release check returned HTTP {}", code)),
        Err(e) => Err(e),
    }
}

pub fn spawn_tonebox_check(repo: String) -> Arc<Mutex<Option<ToneboxCheckResult>>> {
    let slot = Arc::new(Mutex::new(None));
    let bg = Arc::clone(&slot);
    std::thread::spawn(move || {
        let local = detect_tonebox_install();
        // Plain GitHub pages first: they never touch the 60-per-hour API budget.
        let res = match crate::release_source::latest_release(&repo) {
            Ok(Some(rel)) => ToneboxCheckResult {
                local,
                sha256_url: rel.sha256_url.clone(),
                release: Some(rel),
                error: None,
                failed: false,
            },
            Ok(None) => ToneboxCheckResult {
                local,
                release: None,
                sha256_url: None,
                error: Some(format!("No published Tonebox release yet for {}.", repo)),
                failed: false,
            },
            Err(web_err) => match tonebox_release_from_api(&repo) {
                Ok(Some(rel)) => ToneboxCheckResult {
                    local,
                    sha256_url: rel.sha256_url.clone(),
                    release: Some(rel),
                    error: None,
                    failed: false,
                },
                _ => ToneboxCheckResult {
                    local,
                    release: None,
                    sha256_url: None,
                    error: Some(web_err),
                    failed: true,
                },
            },
        };
        if let Ok(mut g) = bg.lock() {
            *g = Some(res);
        }
    });
    slot
}

#[derive(Debug, Clone)]
pub struct ToneboxInstallJobState {
    pub running: bool,
    pub finished: bool,
    pub succeeded: bool,
    pub phase: String,
    pub downloaded: u64,
    pub total: u64,
    pub local_after: Option<ToneboxInstallInfo>,
    pub error: Option<String>,
}

impl ToneboxInstallJobState {
    pub fn ratio(&self) -> f32 {
        if self.total == 0 {
            if self.succeeded { 1.0 } else { 0.05 }
        } else {
            (self.downloaded as f32 / self.total as f32).clamp(0.02, 1.0)
        }
    }
}

/// Downloads `Tonebox-Setup-<ver>.exe` from GitHub, verifies `.sha256`, and runs the official
/// Tonebox Setup installer interactively (then waits for Setup to exit and refreshes install info).
pub fn spawn_tonebox_installer_job(
    release: ReleaseInfo,
    sha256_url: Option<String>,
) -> Arc<Mutex<ToneboxInstallJobState>> {
    let total_hint = release.asset.as_ref().map(|a| a.size_bytes).unwrap_or(0);
    let state = Arc::new(Mutex::new(ToneboxInstallJobState {
        running: true,
        finished: false,
        succeeded: false,
        phase: "Connecting to GitHub for Tonebox Setup...".to_string(),
        downloaded: 0,
        total: total_hint,
        local_after: None,
        error: None,
    }));
    let bg = Arc::clone(&state);
    std::thread::spawn(move || {
        let res = run_tonebox_installer_blocking(&release, sha256_url.as_deref(), &bg);
        if let Ok(mut g) = bg.lock() {
            g.running = false;
            g.finished = true;
            match res {
                Ok(info) => {
                    g.succeeded = true;
                    g.phase = if info.installed {
                        format!(
                            "Tonebox v{} ready!",
                            info.version.as_deref().unwrap_or(&release.version)
                        )
                    } else {
                        "Tonebox Setup closed".to_string()
                    };
                    g.local_after = Some(info);
                }
                Err(err) => {
                    g.succeeded = false;
                    g.phase = "Tonebox setup failed".to_string();
                    g.error = Some(err);
                }
            }
        }
    });
    state
}

fn run_tonebox_installer_blocking(
    release: &ReleaseInfo,
    sha256_url: Option<&str>,
    state: &Arc<Mutex<ToneboxInstallJobState>>,
) -> Result<ToneboxInstallInfo, String> {
    let asset = release
        .asset
        .as_ref()
        .ok_or_else(|| "No Tonebox Windows installer (.exe) found on this release.".to_string())?;

    let dir = standalone_root_dir()
        .join("updates")
        .join("tonebox")
        .join(format!("v{}", release.version));
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create Tonebox temp folder: {}", e))?;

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
    let dest = dir.join(&safe_name);
    let part = dir.join(format!("{}.part", safe_name));

    let expected_sha = if let Some(u) = sha256_url {
        http_get_text(u, false)
            .ok()
            .filter(|(code, _)| *code == 200)
            .and_then(|(_, body)| parse_sha256_text(&body))
    } else {
        None
    };

    if let Ok(mut g) = state.lock() {
        g.phase = format!("Downloading {}...", safe_name);
    }

    let bg_dl = Arc::clone(state);
    let (written, actual_sha) = http_download_file(&asset.download_url, &part, move |dl, tot| {
        if let Ok(mut g) = bg_dl.lock() {
            g.downloaded = dl;
            if tot > 0 {
                g.total = tot;
            }
        }
    })?;

    if written == 0 {
        let _ = fs::remove_file(&part);
        return Err("Downloaded Tonebox installer was empty.".to_string());
    }
    if asset.size_bytes > 0 && written != asset.size_bytes {
        let _ = fs::remove_file(&part);
        return Err(format!(
            "Incomplete Tonebox download ({} of {} bytes).",
            written, asset.size_bytes
        ));
    }
    if let Some(expected) = expected_sha {
        if let Ok(mut g) = state.lock() {
            g.phase = "Verifying Tonebox Setup SHA-256...".to_string();
        }
        if actual_sha != expected {
            let _ = fs::remove_file(&part);
            return Err("Tonebox installer SHA-256 checksum mismatch!".to_string());
        }
    }

    let _ = fs::remove_file(&dest);
    fs::rename(&part, &dest)
        .map_err(|e| format!("Could not save Tonebox installer: {}", e))?;

    if let Ok(mut g) = state.lock() {
        g.phase = "Running Tonebox Setup installer...".to_string();
        g.downloaded = g.total.max(1);
    }

    // Explicitly run Tonebox's own interactive Setup GUI so the user gets the full Tonebox installer!
    let mut child = Command::new(&dest)
        .spawn()
        .map_err(|e| format!("Could not launch Tonebox Setup: {}", e))?;
    let _ = child.wait();

    Ok(detect_tonebox_install())
}

// ============================================================================
// VPS Remote Pack Manifest + Differential Sync + Standalone Runtime Bootstrap
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackMinecraftSpec {
    pub mc_version: String,
    pub lwjgl_version: String,
    pub asset_index: String,
    pub loader_type: String, // "neoforge" | "fabric" | "vanilla"
    pub loader_version: String,
    #[serde(default)]
    pub neoform_version: String,
    #[serde(default = "default_ram")]
    pub recommended_ram_mb: u32,
    #[serde(default = "default_min_ram")]
    pub min_ram_mb: u32,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub quick_play_server: Option<String>,
}

fn default_ram() -> u32 {
    4096
}
fn default_min_ram() -> u32 {
    512
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackFileEntry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    pub url: String,
    #[serde(default)]
    pub preserve_if_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackManifest {
    pub schema_version: u32,
    pub pack_id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub changelog: String,
    pub minecraft: PackMinecraftSpec,
    #[serde(default)]
    pub managed_dirs: Vec<String>,
    #[serde(default)]
    pub server_name: Option<String>,
    #[serde(default)]
    pub server_address: Option<String>,
    pub files: Vec<PackFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalPackState {
    pub pack_id: String,
    pub version: String,
    pub file_count: usize,
}

pub fn pack_state_path(game_dir: &Path) -> PathBuf {
    game_dir.join(".tovieit-pack-state.json")
}

pub fn read_local_pack_state(game_dir: &Path) -> Option<LocalPackState> {
    let raw = fs::read_to_string(pack_state_path(game_dir)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn write_local_pack_state(game_dir: &Path, st: &LocalPackState) -> Result<(), String> {
    fs::create_dir_all(game_dir)
        .map_err(|e| format!("Could not create game dir {}: {}", game_dir.display(), e))?;
    let json = serde_json::to_string_pretty(st).map_err(|e| e.to_string())?;
    fs::write(pack_state_path(game_dir), json)
        .map_err(|e| format!("Could not write pack state: {}", e))
}

const STILLBELL_SYNC_PENDING: &str = ".tovieit-pack-sync-pending-v1";
const STILLBELL_SYNC_LOCK: &str = ".tovieit-pack-sync.lock";

pub fn stillbell_pack_sync_pending(game_dir: &Path) -> bool {
    match fs::symlink_metadata(game_dir.join(STILLBELL_SYNC_PENDING)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        _ => true,
    }
}

pub fn stillbell_pending_target(game_dir: &Path) -> io::Result<Option<String>> {
    match fs::read(game_dir.join(STILLBELL_SYNC_PENDING)) {
        Ok(bytes) if bytes.is_empty() => Ok(None), // An earlier launcher wrote only a flag.
        Ok(bytes) => {
            let version: String = serde_json::from_slice(&bytes)
                .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
            if version.trim().is_empty() {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "Empty StillBell sync target"));
            }
            Ok(Some(version))
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn check_stillbell_sync_version(game_dir: &Path, offered: &str) -> Result<Option<String>, String> {
    if offered.trim().is_empty() {
        return Err("The StillBell manifest has no version.".into());
    }
    let target = stillbell_pending_target(game_dir)
        .map_err(|e| format!("Could not read StillBell repair target: {}", e))?;
    if let Some(version) = target.as_deref().filter(|version| is_newer_version(offered, version)) {
        return Err(format!("StillBell manifest {} is older than interrupted target {}.", offered, version));
    }
    if let Some(state) = read_local_pack_state(game_dir) {
        if is_older_stillbell_manifest(&state.pack_id, &state.version, offered) {
            return Err("The StillBell manifest is older than the installed pack.".into());
        }
    }
    Ok(target)
}

// Keep both state writes on the pack's volume. Never remove the destination first.
fn write_stillbell_state_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let draft = path.with_extension("tovieit-part");
    let mut file = File::create(&draft)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&draft, path));
    if result.is_err() {
        let _ = fs::remove_file(&draft);
    }
    result
}

struct StillbellPackSync {
    _lock: File,
    marker: PathBuf,
    target_to_write: Option<String>,
    had_marker: bool,
    created_marker: bool,
    changed: bool,
}

impl StillbellPackSync {
    fn acquire(game_dir: &Path, offered: &str) -> Result<Self, String> {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(game_dir.join(STILLBELL_SYNC_LOCK))
            .map_err(|e| format!("Could not open StillBell repair lock: {}", e))?;
        lock.try_lock()
            .map_err(|e| format!("Could not acquire StillBell repair lock: {}", e))?;
        let current_target = check_stillbell_sync_version(game_dir, offered)?;
        let target_to_write = (current_target.as_deref() != Some(offered)).then(|| offered.to_owned());
        Ok(Self {
            _lock: lock,
            marker: game_dir.join(STILLBELL_SYNC_PENDING),
            target_to_write,
            had_marker: stillbell_pack_sync_pending(game_dir),
            created_marker: false,
            changed: false,
        })
    }

    fn mutate(&mut self, operation: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        if let Some(target) = self.target_to_write.as_deref() {
            let bytes = serde_json::to_vec(target).map_err(io::Error::other)?;
            write_stillbell_state_atomic(&self.marker, &bytes)?;
            self.target_to_write = None;
            self.created_marker = !self.had_marker;
        }
        operation()?;
        self.changed = true;
        Ok(())
    }

    fn clear(self) -> Result<(), String> {
        match fs::remove_file(&self.marker) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Could not clear StillBell repair status: {}", e)),
        }
    }
}

impl Drop for StillbellPackSync {
    fn drop(&mut self) {
        // A failed first replacement left the previous files in place.
        if self.created_marker && !self.changed {
            let _ = fs::remove_file(&self.marker);
        }
    }
}

fn finish_pack_sync(
    manifest: &PackManifest,
    game_dir: &Path,
    recovery: Option<StillbellPackSync>,
) -> Result<(), String> {
    let state = LocalPackState {
        pack_id: manifest.pack_id.clone(),
        version: manifest.version.clone(),
        file_count: manifest.files.len(),
    };
    let Some(recovery) = recovery else {
        return write_local_pack_state(game_dir, &state);
    };

    let fresh = pack_drift_checked(manifest, game_dir, false)?;
    if let Some((path, reason)) = fresh.changed.first() {
        return Err(format!("StillBell repair verification failed for {}: {}", path, reason));
    }
    if let Some(path) = fresh.stale.first() {
        return Err(format!("StillBell repair left a managed file: {}", path));
    }

    let json = serde_json::to_vec_pretty(&state).map_err(|e| e.to_string())?;
    write_stillbell_state_atomic(&pack_state_path(game_dir), &json)
        .map_err(|e| format!("Could not commit StillBell pack state: {}", e))?;
    recovery.clear()
}

/// Validates a relative path from a remote manifest to prevent path traversal attacks.
pub fn validate_safe_rel_path(rel: &str) -> Result<PathBuf, String> {
    let trimmed = rel.trim().replace('\\', "/");
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return Err(format!("Unsafe manifest path: {}", rel));
    }
    let p = Path::new(&trimmed);
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                // `C:` is only a prefix on Windows, so reject drive letters here too.
                if seg.to_string_lossy().contains(':') {
                    return Err(format!("Unsafe manifest path segment in: {}", rel));
                }
                clean.push(seg)
            }
            _ => return Err(format!("Unsafe manifest path segment in: {}", rel)),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(format!("Empty manifest path: {}", rel));
    }
    Ok(clean)
}

#[derive(Debug, Clone)]
pub struct PackCheckResult {
    pub entry_id: String,
    pub manifest: Option<PackManifest>,
    pub local_version: Option<String>,
    /// Installed files that differ from the manifest although the installed version
    /// is the manifest's. Above zero the pack has to be synced again.
    pub files_to_repair: usize,
    pub requires_dev_code: bool,
    pub error: Option<String>,
}

pub fn spawn_pack_manifest_check(
    entry_id: String,
    manifest_url: String,
    game_dir: Option<PathBuf>,
    dev_code: Option<String>,
) -> Arc<Mutex<Option<PackCheckResult>>> {
    let slot = Arc::new(Mutex::new(None));
    let bg = Arc::clone(&slot);
    std::thread::spawn(move || {
        let res = check_pack_blocking(
            entry_id,
            &manifest_url,
            game_dir.as_deref(),
            dev_code.as_deref(),
        );
        if let Ok(mut g) = bg.lock() {
            *g = Some(res);
        }
    });
    slot
}

/// Fetches the pack manifest and compares it with what is installed in `game_dir`.
/// Reads and hashes files, so it belongs on a background thread.
pub fn check_pack_blocking(
    entry_id: String,
    manifest_url: &str,
    game_dir: Option<&Path>,
    dev_code: Option<&str>,
) -> PackCheckResult {
    let mut res = PackCheckResult {
        entry_id,
        manifest: None,
        local_version: game_dir.and_then(read_local_pack_state).map(|s| s.version),
        files_to_repair: 0,
        requires_dev_code: false,
        error: None,
    };
    let mut hdrs: Vec<(&str, &str)> = Vec::new();
    let trimmed_code = dev_code.map(str::trim).unwrap_or("");
    if !trimmed_code.is_empty() {
        hdrs.push(("X-Dev-Code", trimmed_code));
    }
    let result = if res.entry_id == "stillbell" {
        http_request_stillbell_text("GET", manifest_url, &hdrs, None)
    } else {
        http_request_text("GET", manifest_url, &hdrs, None)
    };
    match result {
        Ok((200, body)) => match serde_json::from_str::<PackManifest>(&body) {
            Ok(m) => {
                if !res.local_version.as_deref().is_some_and(|installed| {
                    is_older_stillbell_manifest(&res.entry_id, installed, &m.version)
                }) {
                    res.files_to_repair =
                        pack_files_to_repair(&m, game_dir, res.local_version.as_deref());
                }
                res.manifest = Some(m);
            }
            Err(e) => res.error = Some(format!("Invalid manifest JSON: {}", e)),
        },
        Ok((401, _)) => {
            res.requires_dev_code = true;
            res.error = Some("StillBell Dev Build Code required.".to_string());
        }
        Ok((code, _)) => res.error = Some(format!("Pack manifest returned HTTP {}", code)),
        Err(e) => res.error = Some(e),
    }
    res
}

/// What a differential sync would change in an installed pack.
#[derive(Debug, Clone, Default)]
pub struct PackDrift {
    /// Manifest paths whose installed file is missing or differs, with the reason.
    pub changed: Vec<(String, &'static str)>,
    /// Files in `managed_dirs` that the manifest does not list; a sync removes them.
    pub stale: Vec<String>,
}

/// Compares the installed files with the manifest without downloading anything.
pub fn pack_drift(manifest: &PackManifest, game_dir: &Path) -> Result<PackDrift, String> {
    pack_drift_checked(manifest, game_dir, true)
}

fn pack_drift_checked(
    manifest: &PackManifest,
    game_dir: &Path,
    reuse_known_hash: bool,
) -> Result<PackDrift, String> {
    let mut drift = PackDrift::default();
    let mut expected: HashSet<PathBuf> = HashSet::new();
    for entry in &manifest.files {
        let rel = validate_safe_rel_path(&entry.path)?;
        if let Some(why) = pack_file_problem(entry, &game_dir.join(&rel), reuse_known_hash) {
            drift.changed.push((entry.path.clone(), why));
        }
        expected.insert(rel);
    }
    for f in stale_managed_files(manifest, game_dir, &expected, !reuse_known_hash)? {
        if let Ok(rel) = f.strip_prefix(game_dir) {
            drift.stale.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(drift)
}

/// How many installed files a sync has to replace although the installed version is
/// already the manifest's. The stored version only records what was installed once;
/// files that changed afterwards (another tool copying over them, a damaged download,
/// a manual edit) show up here. Zero while no pack sync has installed the instance,
/// and zero while a newer version is waiting, because that one syncs anyway.
pub fn pack_files_to_repair(
    manifest: &PackManifest,
    game_dir: Option<&Path>,
    local_version: Option<&str>,
) -> usize {
    let (Some(dir), Some(installed)) = (game_dir, local_version) else {
        return 0;
    };
    if check_needs_pack_update(Some(installed), &manifest.version) {
        return 0;
    }
    pack_drift(manifest, dir)
        .map(|d| d.changed.len())
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct PackSyncProgress {
    pub entry_id: String,
    pub running: bool,
    pub finished: bool,
    pub succeeded: bool,
    pub phase: String,
    pub step_current: usize,
    pub step_total: usize,
    pub files_downloaded: usize,
    pub files_removed: usize,
    pub updated_profile: Option<MinecraftProfile>,
    pub installed_version: Option<String>,
    pub error: Option<String>,
}

impl PackSyncProgress {
    pub fn ratio(&self) -> f32 {
        if self.step_total == 0 {
            if self.succeeded { 1.0 } else { 0.05 }
        } else {
            (self.step_current as f32 / self.step_total as f32).clamp(0.02, 1.0)
        }
    }
}

pub fn spawn_pack_install_or_update(
    entry_id: String,
    pack_folder_name: String,
    manifest: PackManifest,
    existing_profile: Option<MinecraftProfile>,
    dev_code: Option<String>,
) -> Arc<Mutex<PackSyncProgress>> {
    let state = Arc::new(Mutex::new(PackSyncProgress {
        entry_id: entry_id.clone(),
        running: true,
        finished: false,
        succeeded: false,
        phase: format!("Preparing {} v{}...", manifest.name, manifest.version),
        step_current: 0,
        step_total: 1,
        files_downloaded: 0,
        files_removed: 0,
        updated_profile: None,
        installed_version: None,
        error: None,
    }));

    let bg = Arc::clone(&state);
    std::thread::spawn(move || {
        match run_pack_install_blocking(
            &pack_folder_name,
            &manifest,
            existing_profile.as_ref(),
            dev_code.as_deref(),
            &bg,
        ) {
            Ok((profile, dl, rm)) => {
                if let Ok(mut g) = bg.lock() {
                    g.running = false;
                    g.finished = true;
                    g.succeeded = true;
                    g.files_downloaded = dl;
                    g.files_removed = rm;
                    g.step_current = g.step_total.max(1);
                    g.phase = format!(
                        "{} v{} ready ({} updated, {} removed)",
                        manifest.name, manifest.version, dl, rm
                    );
                    g.updated_profile = Some(profile);
                    g.installed_version = Some(manifest.version.clone());
                }
            }
            Err(err) => {
                if let Ok(mut g) = bg.lock() {
                    g.running = false;
                    g.finished = true;
                    g.succeeded = false;
                    g.phase = format!("{} update failed", manifest.name);
                    g.error = Some(err);
                }
            }
        }
    });

    state
}

fn set_sync_phase(prog: &Arc<Mutex<PackSyncProgress>>, phase: &str, cur: usize, tot: usize) {
    if let Ok(mut g) = prog.lock() {
        g.phase = phase.to_string();
        g.step_current = cur;
        g.step_total = tot.max(1);
    }
}

fn run_pack_install_blocking(
    pack_folder_name: &str,
    manifest: &PackManifest,
    existing_profile: Option<&MinecraftProfile>,
    dev_code: Option<&str>,
    prog: &Arc<Mutex<PackSyncProgress>>,
) -> Result<(MinecraftProfile, usize, usize), String> {
    let root = standalone_root_dir();
    let runtime_root = root.join("runtime");
    let dest_game = root
        .join("instances")
        .join(pack_folder_name)
        .join("minecraft");
    let stillbell = pack_folder_name == "StillBell" || manifest.pack_id == "stillbell";
    if stillbell {
        check_stillbell_sync_version(&dest_game, &manifest.version)?;
        if let Some(profile) = existing_profile {
            check_stillbell_sync_version(Path::new(&profile.game_dir), &manifest.version)?;
        }
    }
    fs::create_dir_all(&dest_game)
        .map_err(|e| format!("Could not create instance folder: {}", e))?;
    let mut recovery = stillbell
        .then(|| StillbellPackSync::acquire(&dest_game, &manifest.version))
        .transpose()?;
    fs::create_dir_all(&runtime_root)
        .map_err(|e| format!("Could not create runtime folder: {}", e))?;

    let loader = match manifest.minecraft.loader_type.to_ascii_lowercase().as_str() {
        "neoforge" => ModLoader::NeoForge {
            version: manifest.minecraft.loader_version.clone(),
            neoform_version: if manifest.minecraft.neoform_version.is_empty() {
                "1".to_string()
            } else {
                manifest.minecraft.neoform_version.clone()
            },
        },
        "fabric" => ModLoader::Fabric {
            loader_version: manifest.minecraft.loader_version.clone(),
            intermediary_version: manifest.minecraft.mc_version.clone(),
        },
        _ => ModLoader::Vanilla,
    };

    let mut profile = MinecraftProfile {
        mc_version: manifest.minecraft.mc_version.clone(),
        lwjgl_version: manifest.minecraft.lwjgl_version.clone(),
        asset_index: manifest.minecraft.asset_index.clone(),
        loader: loader.clone(),
        game_dir: dest_game.to_string_lossy().to_string(),
        runtime_root: runtime_root.to_string_lossy().to_string(),
        java_path: existing_profile
            .map(|p| p.java_path.clone())
            .unwrap_or_default(),
        min_ram_mb: existing_profile
            .map(|p| p.min_ram_mb)
            .unwrap_or(manifest.minecraft.min_ram_mb),
        max_ram_mb: existing_profile
            .map(|p| p.max_ram_mb.max(manifest.minecraft.recommended_ram_mb))
            .unwrap_or(manifest.minecraft.recommended_ram_mb),
        gc_mode: existing_profile.map(|p| p.gc_mode).unwrap_or(GcMode::G1Gc),
        custom_jvm_args: if !manifest.minecraft.jvm_args.is_empty() {
            manifest.minecraft.jvm_args.clone()
        } else {
            existing_profile
                .map(|p| p.custom_jvm_args.clone())
                .unwrap_or_default()
        },
        window_width: existing_profile.map(|p| p.window_width).unwrap_or(1280),
        window_height: existing_profile.map(|p| p.window_height).unwrap_or(720),
        fullscreen: existing_profile.map(|p| p.fullscreen).unwrap_or(false),
        quick_play_server: manifest
            .minecraft
            .quick_play_server
            .clone()
            .or_else(|| existing_profile.and_then(|p| p.quick_play_server.clone())),
        quick_play_world: existing_profile.and_then(|p| p.quick_play_world.clone()),
        source_prism_instance: existing_profile.and_then(|p| p.source_prism_instance.clone()),
        standalone_migrated: true,
        auto_sync_prism: false, // Remote VPS pack is authoritative once synced
        last_prism_fingerprint: existing_profile
            .map(|p| p.last_prism_fingerprint)
            .unwrap_or(0),
    };

    // Step 1: Ensure Java 25 runtime
    let java_exe = ensure_java25(&profile, &runtime_root, prog)?;
    profile.java_path = java_exe.to_string_lossy().to_string();

    // Step 2: Ensure Minecraft 26.3 meta, libraries, client JAR, assets & loader
    ensure_minecraft_runtime(&profile, &runtime_root, &java_exe, prog)?;

    // Step 3: Differential modpack file sync
    let (downloaded, removed) = sync_pack_files_inner(
        manifest, &dest_game, dev_code, prog, recovery.as_mut(),
    )?;

    // Step 4: Automatically pre-configure StillBell / pack test server inside servers.dat
    if let Some(addr) = manifest.server_address.as_deref().filter(|s| !s.trim().is_empty()) {
        let srv_name = manifest
            .server_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(STILLBELL_TEST_SERVER_NAME);
        let _ = ensure_minecraft_server_entry(&dest_game, srv_name, addr);
    } else if manifest.pack_id == "stillbell" {
        let _ = ensure_minecraft_server_entry(
            &dest_game,
            STILLBELL_TEST_SERVER_NAME,
            STILLBELL_TEST_SERVER_ADDR,
        );
    }

    finish_pack_sync(manifest, &dest_game, recovery)?;

    Ok((profile, downloaded, removed))
}

fn ensure_java25(
    profile: &MinecraftProfile,
    runtime_root: &Path,
    prog: &Arc<Mutex<PackSyncProgress>>,
) -> Result<PathBuf, String> {
    if let Some(found) = resolve_java25(profile) {
        return Ok(prefer_console_java(&found));
    }

    set_sync_phase(prog, "Downloading Java 25 runtime (Adoptium Temurin)...", 1, 100);
    let api_url =
        "https://api.adoptium.net/v3/assets/latest/25/hotspot?architecture=x64&image_type=jre&os=windows";
    let (code, body) = http_get_text(api_url, false)?;
    if code != 200 {
        return Err(format!("Adoptium Java 25 API returned HTTP {}", code));
    }
    let arr: Value =
        serde_json::from_str(&body).map_err(|e| format!("Invalid Adoptium JSON: {}", e))?;
    let pkg = arr
        .as_array()
        .and_then(|a| a.first())
        .and_then(|x| x.get("binary"))
        .and_then(|b| b.get("package"))
        .ok_or_else(|| "Adoptium did not return a Windows x64 Java 25 JRE package.".to_string())?;
    let dl_url = pkg
        .get("link")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing Adoptium download link.".to_string())?;
    let expected_sha = pkg
        .get("checksum")
        .and_then(|v| v.as_str())
        .map(|s| s.to_ascii_lowercase());

    let tmp_zip = runtime_root.join("java-25.zip.part");
    let prog_dl = Arc::clone(prog);
    let (_, actual_sha) = http_download_file(dl_url, &tmp_zip, move |dl, tot| {
        let pct = if tot > 0 {
            ((dl as f64 / tot as f64) * 100.0) as usize
        } else {
            10
        };
        set_sync_phase(
            &prog_dl,
            &format!(
                "Downloading Java 25 ({:.1} / {:.1} MB)...",
                dl as f64 / 1048576.0,
                tot.max(1) as f64 / 1048576.0
            ),
            pct.clamp(1, 99),
            100,
        );
    })?;

    if let Some(exp) = expected_sha {
        if actual_sha != exp {
            let _ = fs::remove_file(&tmp_zip);
            return Err("Java 25 archive SHA-256 checksum mismatch!".to_string());
        }
    }

    set_sync_phase(prog, "Extracting Java 25 runtime...", 95, 100);
    let java_dir = runtime_root.join("java-25");
    let _ = fs::remove_dir_all(&java_dir);
    fs::create_dir_all(&java_dir)
        .map_err(|e| format!("Could not create java-25 dir: {}", e))?;

    extract_zip_windows(&tmp_zip, &java_dir)?;
    let _ = fs::remove_file(&tmp_zip);

    // Find bin/java.exe inside extracted jdk-25... subdirectory
    let direct = java_dir.join("bin").join("java.exe");
    if direct.is_file() {
        return Ok(direct);
    }
    if let Ok(rd) = fs::read_dir(&java_dir) {
        for e in rd.flatten() {
            let cand = e.path().join("bin").join("java.exe");
            if cand.is_file() {
                return Ok(cand);
            }
        }
    }
    Err("Extracted Java 25 archive did not contain bin/java.exe.".to_string())
}

#[cfg(windows)]
fn extract_zip_windows(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let zp = zip_path.to_string_lossy().replace('\'', "''");
    let dd = dest_dir.to_string_lossy().replace('\'', "''");
    let cmd = format!(
        "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
        zp, dd
    );
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to extract archive: {}", e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Archive extraction failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(not(windows))]
fn extract_zip_windows(_zip_path: &Path, _dest_dir: &Path) -> Result<(), String> {
    Err("ZIP extraction is implemented for Windows.".to_string())
}

fn ensure_meta_json(runtime_root: &Path, uid: &str, version: &str) -> Result<PathBuf, String> {
    let dst = runtime_root
        .join("meta")
        .join(uid)
        .join(format!("{}.json", version));
    if dst.is_file() {
        return Ok(dst);
    }
    // Check if local Prism already has it (read-only copy saves a request)
    let prism_cand = crate::mc_engine::prism_root_dir()
        .join("meta")
        .join(uid)
        .join(format!("{}.json", version));
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if prism_cand.is_file() {
        fs::copy(&prism_cand, &dst).map_err(|e| e.to_string())?;
        return Ok(dst);
    }
    let url = format!("https://meta.prismlauncher.org/v1/{}/{}.json", uid, version);
    let (code, body) = http_get_text(&url, false)?;
    if code != 200 {
        return Err(format!("Could not fetch meta {} {} (HTTP {})", uid, version, code));
    }
    fs::write(&dst, body).map_err(|e| format!("Could not write meta {}: {}", dst.display(), e))?;
    Ok(dst)
}

fn ensure_minecraft_runtime(
    profile: &MinecraftProfile,
    runtime_root: &Path,
    java_exe: &Path,
    prog: &Arc<Mutex<PackSyncProgress>>,
) -> Result<(), String> {
    set_sync_phase(prog, "Verifying Minecraft 26.3 runtime metadata...", 1, 100);
    let lwjgl_meta = ensure_meta_json(runtime_root, "org.lwjgl3", &profile.lwjgl_version)?;
    let mc_meta = ensure_meta_json(runtime_root, "net.minecraft", &profile.mc_version)?;

    let mut meta_files = vec![lwjgl_meta, mc_meta.clone()];
    match &profile.loader {
        ModLoader::NeoForge { version, .. } => {
            meta_files.push(ensure_meta_json(runtime_root, "net.neoforged", version)?);
        }
        ModLoader::Fabric {
            loader_version,
            intermediary_version,
        } => {
            let _ = ensure_meta_json(
                runtime_root,
                "net.fabricmc.intermediary",
                intermediary_version,
            );
            meta_files.push(ensure_meta_json(
                runtime_root,
                "net.fabricmc.fabric-loader",
                loader_version,
            )?);
        }
        ModLoader::Vanilla => {}
    }

    // Collect missing libraries & client JAR across all meta JSONs
    let libs_dir = runtime_root.join("libraries");
    let prism_libs = crate::mc_engine::prism_root_dir().join("libraries");
    let mut lib_jobs: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_dst: HashSet<PathBuf> = HashSet::new();

    for mf in &meta_files {
        let raw = fs::read_to_string(mf).map_err(|e| e.to_string())?;
        let json: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;

        // Main client JAR (in net.minecraft/26.3.json)
        if let Some(main_url) = json
            .get("mainJar")
            .and_then(|m| m.get("downloads"))
            .and_then(|d| d.get("artifact"))
            .and_then(|a| a.get("url"))
            .and_then(|u| u.as_str())
        {
            let client_dst = libs_dir
                .join("com")
                .join("mojang")
                .join("minecraft")
                .join(&profile.mc_version)
                .join(format!("minecraft-{}-client.jar", profile.mc_version));
            if !client_dst.is_file() && seen_dst.insert(client_dst.clone()) {
                lib_jobs.push((main_url.to_string(), client_dst));
            }
        }

        if let Some(libs) = json.get("libraries").and_then(|l| l.as_array()) {
            for lib in libs {
                if !meta_rules_allow_win64(lib.get("rules")) {
                    continue;
                }
                let name = lib.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if name.is_empty() || name.contains("ForgeWrapper") {
                    continue;
                }
                let lower = name.to_ascii_lowercase();
                if lower.contains("natives-linux")
                    || lower.contains("natives-macos")
                    || lower.contains("natives-osx")
                    || lower.contains("natives-windows-x86")
                    || lower.contains("natives-windows-arm64")
                {
                    continue;
                }
                let Some((_, rel_maven)) = maven_coord_to_rel_path(name) else {
                    continue;
                };
                let explicit_path = lib
                    .get("downloads")
                    .and_then(|d| d.get("artifact"))
                    .and_then(|a| a.get("path"))
                    .and_then(|s| s.as_str())
                    .filter(|s| !s.is_empty());
                let rel = explicit_path.unwrap_or(&rel_maven);
                let dst = libs_dir.join(rel);
                if dst.is_file() || !seen_dst.insert(dst.clone()) {
                    continue;
                }
                // Fast local read-only copy from Prism if available
                let prism_src = prism_libs.join(rel);
                if prism_src.is_file() {
                    if let Some(p) = dst.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    if fs::copy(&prism_src, &dst).is_ok() {
                        continue;
                    }
                }
                let url = lib
                    .get("downloads")
                    .and_then(|d| d.get("artifact"))
                    .and_then(|a| a.get("url"))
                    .and_then(|u| u.as_str())
                    .map(str::to_string)
                    .or_else(|| {
                        let base = lib.get("url").and_then(|u| u.as_str())?;
                        Some(format!("{}/{}", base.trim_end_matches('/'), rel))
                    });
                if let Some(u) = url {
                    lib_jobs.push((u, dst));
                }
            }
        }
    }

    if !lib_jobs.is_empty() {
        let total = lib_jobs.len();
        for (i, (url, dst)) in lib_jobs.into_iter().enumerate() {
            set_sync_phase(
                prog,
                &format!("Downloading MC runtime libraries ({}/{})...", i + 1, total),
                i + 1,
                total,
            );
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let part = dst.with_extension("jar.part");
            http_download_file(&url, &part, |_, _| {})?;
            let _ = fs::remove_file(&dst);
            fs::rename(&part, &dst).map_err(|e| e.to_string())?;
        }
    }

    // Ensure NeoForge patched client JAR if NeoForge loader
    if let ModLoader::NeoForge { version, .. } = &profile.loader {
        let patched = libs_dir
            .join("net")
            .join("neoforged")
            .join("minecraft-client-patched")
            .join(version)
            .join(format!("minecraft-client-patched-{}.jar", version));
        let universal = libs_dir
            .join("net")
            .join("neoforged")
            .join("neoforge")
            .join(version)
            .join(format!("neoforge-{}-universal.jar", version));

        if !patched.is_file() || !universal.is_file() {
            let prism_patched = prism_libs
                .join("net")
                .join("neoforged")
                .join("minecraft-client-patched")
                .join(version)
                .join(format!("minecraft-client-patched-{}.jar", version));
            let prism_universal = prism_libs
                .join("net")
                .join("neoforged")
                .join("neoforge")
                .join(version)
                .join(format!("neoforge-{}-universal.jar", version));

            if prism_patched.is_file() && prism_universal.is_file() {
                set_sync_phase(prog, "Copying NeoForge client runtime...", 50, 100);
                for (s, d) in [(&prism_patched, &patched), (&prism_universal, &universal)] {
                    if let Some(p) = d.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    fs::copy(s, d).map_err(|e| e.to_string())?;
                }
            } else {
                bootstrap_neoforge_installer(runtime_root, java_exe, version, prog)?;
            }
        }
    }

    // Ensure Minecraft asset index & asset objects
    ensure_minecraft_assets(&mc_meta, runtime_root, &profile.asset_index, prog)?;
    Ok(())
}

fn bootstrap_neoforge_installer(
    runtime_root: &Path,
    java_exe: &Path,
    nf_version: &str,
    prog: &Arc<Mutex<PackSyncProgress>>,
) -> Result<(), String> {
    set_sync_phase(
        prog,
        &format!("Downloading NeoForge {} installer...", nf_version),
        20,
        100,
    );
    let inst_url = format!(
        "https://maven.neoforged.net/releases/net/neoforged/neoforge/{}/neoforge-{}-installer.jar",
        nf_version, nf_version
    );
    let inst_jar = runtime_root
        .join("libraries")
        .join("net")
        .join("neoforged")
        .join("neoforge")
        .join(nf_version)
        .join(format!("neoforge-{}-installer.jar", nf_version));
    if !inst_jar.is_file() {
        if let Some(p) = inst_jar.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let part = inst_jar.with_extension("jar.part");
        http_download_file(&inst_url, &part, |_, _| {})?;
        fs::rename(&part, &inst_jar).map_err(|e| e.to_string())?;
    }

    // NeoForge --installClient expects a launcher_profiles.json inside the target directory
    let lp_path = runtime_root.join("launcher_profiles.json");
    if !lp_path.is_file() {
        let _ = fs::write(&lp_path, r#"{"profiles":{}}"#);
    }

    set_sync_phase(
        prog,
        &format!("Running NeoForge {} client setup (one-time)...", nf_version),
        60,
        100,
    );
    let mut cmd = Command::new(java_exe);
    cmd.args(["-jar"])
        .arg(&inst_jar)
        .arg("--installClient")
        .arg(runtime_root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to run NeoForge installer: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "NeoForge installer exited with error: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

fn ensure_minecraft_assets(
    mc_meta: &Path,
    runtime_root: &Path,
    asset_index: &str,
    prog: &Arc<Mutex<PackSyncProgress>>,
) -> Result<(), String> {
    let assets_dir = runtime_root.join("assets");
    let idx_path = assets_dir
        .join("indexes")
        .join(format!("{}.json", asset_index));
    let prism_assets = crate::mc_engine::prism_root_dir().join("assets");

    if !idx_path.is_file() {
        if let Some(p) = idx_path.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let prism_idx = prism_assets
            .join("indexes")
            .join(format!("{}.json", asset_index));
        if prism_idx.is_file() {
            fs::copy(&prism_idx, &idx_path).map_err(|e| e.to_string())?;
        } else {
            let raw = fs::read_to_string(mc_meta).map_err(|e| e.to_string())?;
            let json: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let idx_url = json
                .get("assetIndex")
                .and_then(|a| a.get("url"))
                .and_then(|u| u.as_str())
                .ok_or_else(|| "Missing assetIndex URL in net.minecraft meta.".to_string())?;
            let (code, body) = http_get_text(idx_url, false)?;
            if code != 200 {
                return Err(format!("Asset index download returned HTTP {}", code));
            }
            fs::write(&idx_path, body).map_err(|e| e.to_string())?;
        }
    }

    let raw = fs::read_to_string(&idx_path).map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let Some(objs) = json.get("objects").and_then(|o| o.as_object()) else {
        return Ok(());
    };

    let mut missing_hashes: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for obj in objs.values() {
        let Some(hash) = obj.get("hash").and_then(|h| h.as_str()) else {
            continue;
        };
        if hash.len() < 2 || !seen.insert(hash.to_string()) {
            continue;
        }
        let rel = format!("objects/{}/{}", &hash[..2], hash);
        let dst = assets_dir.join(&rel);
        if dst.is_file() {
            continue;
        }
        let prism_src = prism_assets.join(&rel);
        if prism_src.is_file() {
            if let Some(p) = dst.parent() {
                let _ = fs::create_dir_all(p);
            }
            if fs::copy(&prism_src, &dst).is_ok() {
                continue;
            }
        }
        missing_hashes.push(hash.to_string());
    }

    if missing_hashes.is_empty() {
        return Ok(());
    }

    // Download missing Minecraft asset objects in parallel (6 workers) for fast first install!
    let total = missing_hashes.len();
    let queue = Arc::new(Mutex::new(missing_hashes));
    let done_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let first_err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut handles = Vec::new();

    for _ in 0..6 {
        let q = Arc::clone(&queue);
        let done = Arc::clone(&done_count);
        let err_slot = Arc::clone(&first_err);
        let prog_c = Arc::clone(prog);
        let assets_c = assets_dir.clone();
        handles.push(std::thread::spawn(move || loop {
            if err_slot.lock().ok().and_then(|g| g.as_ref().cloned()).is_some() {
                break;
            }
            let next_hash = q.lock().ok().and_then(|mut g| g.pop());
            let Some(hash) = next_hash else { break };
            let dst = assets_c.join("objects").join(&hash[..2]).join(&hash);
            if let Some(p) = dst.parent() {
                let _ = fs::create_dir_all(p);
            }
            let url = format!("https://resources.download.minecraft.net/{}/{}", &hash[..2], hash);
            let part = dst.with_extension("part");
            if let Err(e) = http_download_file(&url, &part, |_, _| {})
                .and_then(|_| fs::rename(&part, &dst).map_err(|e| e.to_string()))
            {
                let _ = fs::remove_file(&part);
                if let Ok(mut g) = err_slot.lock() {
                    if g.is_none() {
                        *g = Some(format!("Asset {} failed: {}", &hash[..8], e));
                    }
                }
                break;
            }
            let cur = done.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            if cur % 15 == 0 || cur == total {
                set_sync_phase(
                    &prog_c,
                    &format!("Downloading Minecraft 26.3 assets ({}/{})...", cur, total),
                    cur,
                    total,
                );
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    if let Some(err) = first_err.lock().ok().and_then(|g| g.clone()) {
        return Err(err);
    }
    Ok(())
}

fn meta_rules_allow_win64(rules: Option<&Value>) -> bool {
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

/// Differential SHA-256 sync of pack files into `dest_game`.
/// Downloads only changed/missing files and prunes stale files inside `manifest.managed_dirs`.
pub fn sync_pack_files(
    manifest: &PackManifest,
    dest_game: &Path,
    dev_code: Option<&str>,
    prog: &Arc<Mutex<PackSyncProgress>>,
) -> Result<(usize, usize), String> {
    sync_pack_files_inner(manifest, dest_game, dev_code, prog, None)
}

fn sync_pack_files_inner(
    manifest: &PackManifest,
    dest_game: &Path,
    dev_code: Option<&str>,
    prog: &Arc<Mutex<PackSyncProgress>>,
    mut recovery: Option<&mut StillbellPackSync>,
) -> Result<(usize, usize), String> {
    let total = manifest.files.len().max(1);
    let mut expected_rel_set: HashSet<PathBuf> = HashSet::new();
    let mut to_download: Vec<(PathBuf, &PackFileEntry)> = Vec::new();

    set_sync_phase(
        prog,
        &format!("Checking {} pack files...", manifest.files.len()),
        0,
        total,
    );

    for (i, entry) in manifest.files.iter().enumerate() {
        let rel = validate_safe_rel_path(&entry.path)?;
        expected_rel_set.insert(rel.clone());
        let dst = dest_game.join(&rel);
        if pack_file_problem(entry, &dst, false).is_some() {
            to_download.push((dst, entry));
        }
        if i % 20 == 0 {
            set_sync_phase(
                prog,
                &format!("Verifying local files ({}/{})...", i + 1, total),
                i + 1,
                total,
            );
        }
    }

    let dl_total = to_download.len();
    let mut downloaded = 0usize;
    for (idx, (dst, entry)) in to_download.into_iter().enumerate() {
        let fname = dst
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&entry.path);
        set_sync_phase(
            prog,
            &format!("Downloading {} ({}/{})...", fname, idx + 1, dl_total),
            idx + 1,
            dl_total.max(1),
        );
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create {}: {}", parent.display(), e))?;
        }
        let part = dst.with_extension("tovieit-part");
        let mut dl_hdrs: Vec<(&str, &str)> = Vec::new();
        if let Some(code) = dev_code.map(str::trim).filter(|c| !c.is_empty()) {
            dl_hdrs.push(("X-Dev-Code", code));
        }
        let (written, actual_sha) = if manifest.pack_id == "stillbell" {
            http_download_stillbell_file(&entry.url, &part, &dl_hdrs, |_, _| {})
        } else {
            http_download_file_with_headers(&entry.url, &part, &dl_hdrs, |_, _| {})
        }?;
        if entry.size > 0 && written != entry.size {
            let _ = fs::remove_file(&part);
            return Err(format!(
                "Size mismatch for {} ({} != {})",
                entry.path, written, entry.size
            ));
        }
        if !actual_sha.eq_ignore_ascii_case(&entry.sha256) {
            let _ = fs::remove_file(&part);
            return Err(format!(
                "SHA-256 mismatch for {} (corrupted download)",
                entry.path
            ));
        }
        let replace = if let Some(sync) = recovery.as_deref_mut() {
            sync.mutate(|| fs::rename(&part, &dst))
        } else {
            let _ = fs::remove_file(&dst);
            fs::rename(&part, &dst)
        };
        if let Err(e) = replace {
            if recovery.is_some() {
                let _ = fs::remove_file(&part);
            }
            return Err(format!("Could not install {}: {}", dst.display(), e));
        }
        downloaded += 1;
    }

    // Prune stale files inside managed_dirs (e.g., replaced mod JARs)
    let mut removed = 0usize;
    for f in stale_managed_files(manifest, dest_game, &expected_rel_set, recovery.is_some())? {
        if let Some(sync) = recovery.as_deref_mut() {
            match sync.mutate(|| fs::remove_file(&f)) {
                Ok(()) => removed += 1,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {},
                Err(e) => return Err(format!("Could not remove {}: {}", f.display(), e)),
            }
        } else if fs::remove_file(&f).is_ok() {
            removed += 1;
        }
    }

    Ok((downloaded, removed))
}

/// Syncs the files of an installed pack again and leaves runtime and profile alone.
/// For `--verify-pack --repair`; the window uses `spawn_pack_install_or_update`.
pub fn repair_pack_files_blocking(
    manifest: &PackManifest,
    game_dir: &Path,
    dev_code: Option<&str>,
) -> Result<(usize, usize), String> {
    let prog = Arc::new(Mutex::new(PackSyncProgress {
        entry_id: manifest.pack_id.clone(),
        running: true,
        finished: false,
        succeeded: false,
        phase: String::new(),
        step_current: 0,
        step_total: 1,
        files_downloaded: 0,
        files_removed: 0,
        updated_profile: None,
        installed_version: None,
        error: None,
    }));
    sync_pack_files(manifest, game_dir, dev_code, &prog)
}

/// Why an installed pack file has to be downloaded again, or `None` when it can stay.
/// A `preserve_if_exists` file only counts while it is missing. The check and the
/// sync share this, so the check never reports something the sync would leave alone.
fn pack_file_problem(
    entry: &PackFileEntry,
    dst: &Path,
    reuse_known_hash: bool,
) -> Option<&'static str> {
    let meta = match fs::metadata(dst) {
        Ok(meta) if meta.is_file() => meta,
        _ => return Some("missing"),
    };
    if entry.preserve_if_exists {
        return None;
    }
    if meta.len() != entry.size {
        return Some("size differs");
    }
    let hash = if reuse_known_hash {
        sha256_file_cached(dst, &meta)
    } else {
        sha256_file(dst)
    };
    match hash {
        Ok(h) if h.eq_ignore_ascii_case(&entry.sha256) => None,
        _ => Some("content differs"),
    }
}

/// Files inside `manifest.managed_dirs` that the manifest does not list.
fn stale_managed_files(
    manifest: &PackManifest,
    dest_game: &Path,
    expected: &HashSet<PathBuf>,
    strict: bool,
) -> Result<Vec<PathBuf>, String> {
    let mut stale = Vec::new();
    for dir_name in &manifest.managed_dirs {
        let rel_dir = match validate_safe_rel_path(dir_name) {
            Ok(dir) => dir,
            Err(err) if strict => return Err(err),
            Err(_) => continue,
        };
        let abs_dir = dest_game.join(&rel_dir);
        match fs::metadata(&abs_dir) {
            Ok(meta) if meta.is_dir() => {},
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            other if strict => {
                return Err(format!("Could not read managed folder {}: {:?}", abs_dir.display(), other));
            }
            _ => continue,
        }
        let mut existing = Vec::new();
        collect_files_recursive(&abs_dir, &mut existing, strict)
            .map_err(|e| format!("Could not enumerate {}: {}", abs_dir.display(), e))?;
        for f in existing {
            let listed = f
                .strip_prefix(dest_game)
                .map(|rel| expected.contains(rel))
                .unwrap_or(true);
            if !listed {
                stale.push(f);
            }
        }
    }
    Ok(stale)
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>, strict: bool) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if strict => return Err(e),
        Err(_) => return Ok(()),
    };
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(e) if strict => return Err(e),
            Err(_) => continue,
        };
        match fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => collect_files_recursive(&path, out, strict)?,
            Ok(meta) if meta.is_file() => out.push(path),
            Err(e) if strict => return Err(e),
            _ => {},
        }
    }
    Ok(())
}

pub fn is_older_stillbell_manifest(pack_id: &str, installed: &str, offered: &str) -> bool {
    pack_id == "stillbell" && !installed.trim().is_empty() && is_newer_version(offered, installed)
}

pub fn check_needs_pack_update(local_ver: Option<&str>, remote_ver: &str) -> bool {
    match local_ver {
        None => true,
        Some(cur) if cur.trim().is_empty() => true,
        Some(cur) => is_newer_version(cur, remote_ver),
    }
}

// ============================================================================
// Generic Native Windows WinHTTP Client (GET text + streaming download + SHA256)
// ============================================================================

fn parse_url(url: &str) -> Result<(String, u16, String, bool), String> {
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(format!("Unsupported URL scheme: {}", url));
    };
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (
            h.to_string(),
            p.parse::<u16>().unwrap_or(if secure { 443 } else { 80 }),
        ),
        None => (host_port.to_string(), if secure { 443 } else { 80 }),
    };
    if host.is_empty() {
        return Err("Empty host in URL.".to_string());
    }
    Ok((host, port, path, secure))
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn http_get_text(url: &str, github_headers: bool) -> Result<(u16, String), String> {
    if let Some(fake) = crate::nettrace::simulate(url) {
        crate::nettrace::record("GET", url, &fake);
        return fake;
    }
    let result = if github_headers {
        http_request_text(
            "GET",
            url,
            &[
                ("Accept", "application/vnd.github+json"),
                ("X-GitHub-Api-Version", "2022-11-28"),
            ],
            None,
        )
    } else {
        http_request_text("GET", url, &[], None)
    };
    crate::nettrace::record("GET", url, &result);
    result
}

#[cfg(windows)]
pub fn http_request_text(
    method: &str,
    url: &str,
    extra_headers: &[(&str, &str)],
    json_body: Option<&str>,
) -> Result<(u16, String), String> {
    if extra_headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("X-Dev-Code")) {
        return http_request_stillbell_text(method, url, extra_headers, json_body);
    }
    use windows_sys::Win32::Networking::WinHttp::*;
    let (host, port, path, secure) = parse_url(url)?;

    unsafe {
        let ua = to_wide_null(&format!("TovieIT-SocialRejects-Launcher/{}", CURRENT_VERSION));
        let h_session = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if h_session.is_null() {
            return Err("Could not initialize WinHTTP session.".to_string());
        }
        let _ = WinHttpSetTimeouts(h_session, 6000, 8000, 10000, 20000);

        let w_host = to_wide_null(&host);
        let h_connect = WinHttpConnect(h_session, w_host.as_ptr(), port, 0);
        if h_connect.is_null() {
            WinHttpCloseHandle(h_session);
            return Err(format!("Could not connect to {}.", host));
        }

        let w_method = to_wide_null(method);
        let w_path = to_wide_null(&path);
        let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
        let h_req = WinHttpOpenRequest(
            h_connect,
            w_method.as_ptr(),
            w_path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            flags,
        );
        if h_req.is_null() {
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("Could not open request to {}.", host));
        }

        let mut hdrs = String::new();
        let has_accept = extra_headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("Accept"));
        if !has_accept {
            hdrs.push_str("Accept: application/json, text/plain, */*\r\n");
        }
        if json_body.is_some()
            && !extra_headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("Content-Type"))
        {
            hdrs.push_str("Content-Type: application/json; charset=utf-8\r\n");
        }
        for (k, v) in extra_headers {
            hdrs.push_str(k);
            hdrs.push_str(": ");
            hdrs.push_str(v);
            hdrs.push_str("\r\n");
        }
        let w_hdrs = to_wide_null(&hdrs);
        let body_bytes = json_body.map(|s| s.as_bytes()).unwrap_or(&[]);
        let body_ptr = if body_bytes.is_empty() {
            std::ptr::null()
        } else {
            body_bytes.as_ptr() as *const core::ffi::c_void
        };
        let ok = WinHttpSendRequest(
            h_req,
            w_hdrs.as_ptr(),
            (w_hdrs.len() - 1) as u32,
            body_ptr,
            body_bytes.len() as u32,
            body_bytes.len() as u32,
            0,
        ) != 0
            && WinHttpReceiveResponse(h_req, std::ptr::null_mut()) != 0;
        if !ok {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("Could not reach {} (offline or blocked).", host));
        }

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status_code as *mut u32 as *mut _,
            &mut status_len,
            std::ptr::null_mut(),
        );

        let text = read_winhttp_text(h_req);

        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);
        Ok((status_code as u16, text))
    }
}

#[cfg(not(windows))]
pub fn http_request_text(
    _method: &str,
    _url: &str,
    _extra_headers: &[(&str, &str)],
    _json_body: Option<&str>,
) -> Result<(u16, String), String> {
    Err("WinHTTP client is Windows-only.".to_string())
}

#[cfg(windows)]
fn http_request_stillbell_text(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    json_body: Option<&str>,
) -> Result<(u16, String), String> {
    let response = stillbell_http::send(stillbell_http::Scope::Control, method, url, headers, json_body)?;
    Ok((response.status, read_winhttp_text(response.request)))
}

#[cfg(not(windows))]
fn http_request_stillbell_text(
    _method: &str,
    _url: &str,
    _headers: &[(&str, &str)],
    _json_body: Option<&str>,
) -> Result<(u16, String), String> {
    Err("WinHTTP client is Windows-only.".to_string())
}

/// Read a response after the request and any redirects have finished.
#[cfg(windows)]
fn read_winhttp_text(h_req: *mut core::ffi::c_void) -> String {
    use windows_sys::Win32::Networking::WinHttp::*;

    unsafe {
        let mut bytes = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(h_req, &mut avail) == 0 || avail == 0 {
                break;
            }
            let chunk = (avail as usize).min(65536);
            let mut buf = vec![0u8; chunk];
            let mut read_len: u32 = 0;
            if WinHttpReadData(h_req, buf.as_mut_ptr() as *mut _, chunk as u32, &mut read_len) == 0
                || read_len == 0
            {
                break;
            }
            bytes.extend_from_slice(&buf[..read_len as usize]);
        }
        String::from_utf8_lossy(&bytes).to_string()
    }
}

/// One GET without following redirects. Returns the status and the `Location`
/// header, so `github.com/<repo>/releases/latest` gives the newest tag without
/// touching the rate-limited JSON API.
pub fn http_get_location(url: &str) -> Result<(u16, String), String> {
    if let Some(fake) = crate::nettrace::simulate(url) {
        crate::nettrace::record("GET", url, &fake);
        return fake;
    }
    let result = http_get_location_raw(url);
    crate::nettrace::record("GET", url, &result);
    result
}

#[cfg(windows)]
fn http_get_location_raw(url: &str) -> Result<(u16, String), String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let (host, port, path, secure) = parse_url(url)?;

    unsafe {
        let ua = to_wide_null(&format!("TovieIT-SocialRejects-Launcher/{}", CURRENT_VERSION));
        let h_session = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if h_session.is_null() {
            return Err("Could not initialize WinHTTP session.".to_string());
        }
        let _ = WinHttpSetTimeouts(h_session, 6000, 8000, 10000, 20000);

        let w_host = to_wide_null(&host);
        let h_connect = WinHttpConnect(h_session, w_host.as_ptr(), port, 0);
        if h_connect.is_null() {
            WinHttpCloseHandle(h_session);
            return Err(format!("Could not connect to {}.", host));
        }

        let w_method = to_wide_null("GET");
        let w_path = to_wide_null(&path);
        let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
        let h_req = WinHttpOpenRequest(
            h_connect,
            w_method.as_ptr(),
            w_path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            flags,
        );
        if h_req.is_null() {
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("Could not open HTTP request.".to_string());
        }

        let mut disable: u32 = WINHTTP_DISABLE_REDIRECTS;
        let _ = WinHttpSetOption(
            h_req,
            WINHTTP_OPTION_DISABLE_FEATURE,
            &mut disable as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        );

        if WinHttpSendRequest(
            h_req,
            std::ptr::null(),
            0,
            std::ptr::null(),
            0,
            0,
            0,
        ) == 0
        {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("Could not reach GitHub (offline or blocked).".to_string());
        }
        if WinHttpReceiveResponse(h_req, std::ptr::null_mut()) == 0 {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("No response received from GitHub.".to_string());
        }

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status_code as *mut u32 as *mut _,
            &mut status_len,
            std::ptr::null_mut(),
        );

        let mut location = String::new();
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * std::mem::size_of::<u16>()) as u32;
        if WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_LOCATION,
            std::ptr::null(),
            buf.as_mut_ptr() as *mut _,
            &mut len,
            std::ptr::null_mut(),
        ) != 0
        {
            let chars = (len as usize) / std::mem::size_of::<u16>();
            let end = buf.iter().position(|&c| c == 0).unwrap_or(chars.max(1));
            location = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        }

        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);

        Ok((status_code as u16, location))
    }
}

#[cfg(not(windows))]
fn http_get_location_raw(_url: &str) -> Result<(u16, String), String> {
    Err("WinHTTP client is Windows-only.".to_string())
}

pub fn http_download_file<F>(
    url: &str,
    dest_path: &Path,
    on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, u64),
{
    http_download_file_with_headers(url, dest_path, &[], on_progress)
}

#[cfg(windows)]
pub fn http_download_file_with_headers<F>(
    url: &str,
    dest_path: &Path,
    extra_headers: &[(&str, &str)],
    on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, u64),
{
    use windows_sys::Win32::Networking::WinHttp::*;
    if !extra_headers.is_empty() {
        return http_download_stillbell_file(url, dest_path, extra_headers, on_progress);
    }
    let (host, port, path, secure) = parse_url(url)?;

    unsafe {
        let ua = to_wide_null(&format!("TovieIT-SocialRejects-Launcher/{}", CURRENT_VERSION));
        let h_session = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if h_session.is_null() {
            return Err("Could not initialize download session.".to_string());
        }
        let _ = WinHttpSetTimeouts(h_session, 10000, 12000, 20000, 60000);

        let w_host = to_wide_null(&host);
        let h_connect = WinHttpConnect(h_session, w_host.as_ptr(), port, 0);
        if h_connect.is_null() {
            WinHttpCloseHandle(h_session);
            return Err(format!("Could not connect to {}.", host));
        }

        let w_method = to_wide_null("GET");
        let w_path = to_wide_null(&path);
        let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
        let h_req = WinHttpOpenRequest(
            h_connect,
            w_method.as_ptr(),
            w_path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            flags,
        );
        if h_req.is_null() {
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("Could not open download request.".to_string());
        }

        let w_hdrs = to_wide_null("Accept: application/octet-stream, */*\r\n");
        let ok = WinHttpSendRequest(
            h_req,
            w_hdrs.as_ptr(),
            (w_hdrs.len() - 1) as u32,
            std::ptr::null(),
            0,
            0,
            0,
        ) != 0
            && WinHttpReceiveResponse(h_req, std::ptr::null_mut()) != 0;
        if !ok {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("Download request failed for {}.", host));
        }

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status_code as *mut u32 as *mut _,
            &mut status_len,
            std::ptr::null_mut(),
        );
        if !(200..300).contains(&status_code) {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("Download returned HTTP {} for {}", status_code, url));
        }

        let downloaded = read_winhttp_download(h_req, dest_path, on_progress);
        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);
        downloaded
    }
}

#[cfg(not(windows))]
pub fn http_download_file_with_headers<F>(
    _url: &str,
    _dest_path: &Path,
    _extra_headers: &[(&str, &str)],
    _on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, u64),
{
    Err("WinHTTP downloader is Windows-only.".to_string())
}

#[cfg(windows)]
fn http_download_stillbell_file<F>(
    url: &str,
    dest_path: &Path,
    headers: &[(&str, &str)],
    on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, u64),
{
    let response = stillbell_http::send(stillbell_http::Scope::Blob, "GET", url, headers, None)?;
    if !(200..300).contains(&response.status) {
        return Err(format!("StillBell download returned HTTP {}.", response.status));
    }
    read_winhttp_download(response.request, dest_path, on_progress)
}

#[cfg(not(windows))]
fn http_download_stillbell_file<F>(
    _url: &str,
    _dest_path: &Path,
    _headers: &[(&str, &str)],
    _on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, u64),
{
    Err("WinHTTP downloader is Windows-only.".to_string())
}

#[cfg(windows)]
fn read_winhttp_download<F>(
    h_req: *mut core::ffi::c_void,
    dest_path: &Path,
    mut on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, u64),
{
    use windows_sys::Win32::Networking::WinHttp::*;

    unsafe {
        let mut total_bytes: u64 = 0;
        let mut cl_buf = [0u16; 32];
        let mut cl_bytes: u32 = (cl_buf.len() * 2) as u32;
        if WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_CONTENT_LENGTH,
            std::ptr::null(),
            cl_buf.as_mut_ptr() as *mut _,
            &mut cl_bytes,
            std::ptr::null_mut(),
        ) != 0
        {
            let cl_str = String::from_utf16_lossy(&cl_buf[..(cl_bytes as usize) / 2]);
            if let Ok(n) = cl_str.trim().parse::<u64>() {
                total_bytes = n;
            }
        }

        let mut out = File::create(dest_path)
            .map_err(|e| format!("Could not create {}: {}", dest_path.display(), e))?;
        let mut hasher = Sha256::new();
        let mut written: u64 = 0;

        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(h_req, &mut avail) == 0 || avail == 0 {
                break;
            }
            let chunk = (avail as usize).min(65536);
            let mut buf = vec![0u8; chunk];
            let mut read_len: u32 = 0;
            if WinHttpReadData(h_req, buf.as_mut_ptr() as *mut _, chunk as u32, &mut read_len) == 0
                || read_len == 0
            {
                break;
            }
            if let Err(e) = out.write_all(&buf[..read_len as usize]) {
                return Err(format!("Disk write error: {}", e));
            }
            hasher.update(&buf[..read_len as usize]);
            written += read_len as u64;
            on_progress(written, total_bytes);
        }
        let _ = out.flush();
        Ok((written, hasher.finalize_hex()))
    }
}

// ============================================================================
// StillBell Dev Code Verification, Auto-Whitelist & GitHub Issue Feedback API
// ============================================================================

#[derive(Debug, Clone)]
pub struct DevCodeVerifyResult {
    pub ok: bool,
    pub code: String,
    pub tester: String,
    pub server_name: String,
    pub server_address: String,
    pub whitelisted: bool,
    pub whitelist_note: String,
    pub error: Option<String>,
}

pub fn spawn_verify_stillbell_code(
    code: String,
    mc_username: Option<String>,
) -> Arc<Mutex<Option<DevCodeVerifyResult>>> {
    let slot = Arc::new(Mutex::new(None));
    let bg = Arc::clone(&slot);
    std::thread::spawn(move || {
        let norm: String = code
            .trim()
            .to_ascii_uppercase()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let body = serde_json::json!({
            "code": norm,
            "mc_username": mc_username.as_deref().unwrap_or(""),
        })
        .to_string();
        let res = match http_request_stillbell_text(
            "POST",
            STILLBELL_VERIFY_CODE_URL,
            &[("X-Dev-Code", &norm)],
            Some(&body),
        ) {
            Ok((200, text)) => match serde_json::from_str::<Value>(&text) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) => {
                    DevCodeVerifyResult {
                        ok: true,
                        code: norm,
                        tester: v
                            .get("tester")
                            .and_then(|s| s.as_str())
                            .unwrap_or("Playtester")
                            .to_string(),
                        server_name: v
                            .get("server_name")
                            .and_then(|s| s.as_str())
                            .unwrap_or(STILLBELL_TEST_SERVER_NAME)
                            .to_string(),
                        server_address: v
                            .get("server_address")
                            .and_then(|s| s.as_str())
                            .unwrap_or(STILLBELL_TEST_SERVER_ADDR)
                            .to_string(),
                        whitelisted: v
                            .get("whitelisted")
                            .and_then(|b| b.as_bool())
                            .unwrap_or(false),
                        whitelist_note: v
                            .get("whitelist_note")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string(),
                        error: None,
                    }
                }
                Ok(v) => DevCodeVerifyResult {
                    ok: false,
                    code: norm,
                    tester: String::new(),
                    server_name: STILLBELL_TEST_SERVER_NAME.to_string(),
                    server_address: STILLBELL_TEST_SERVER_ADDR.to_string(),
                    whitelisted: false,
                    whitelist_note: String::new(),
                    error: Some(
                        v.get("error")
                            .and_then(|s| s.as_str())
                            .unwrap_or("Invalid Dev Code.")
                            .to_string(),
                    ),
                },
                Err(e) => DevCodeVerifyResult {
                    ok: false,
                    code: norm,
                    tester: String::new(),
                    server_name: STILLBELL_TEST_SERVER_NAME.to_string(),
                    server_address: STILLBELL_TEST_SERVER_ADDR.to_string(),
                    whitelisted: false,
                    whitelist_note: String::new(),
                    error: Some(format!("Invalid server response: {}", e)),
                },
            },
            Ok((status, text)) => {
                let msg = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| v.get("error").and_then(|s| s.as_str()).map(str::to_string))
                    .unwrap_or_else(|| format!("Verification failed (HTTP {})", status));
                DevCodeVerifyResult {
                    ok: false,
                    code: norm,
                    tester: String::new(),
                    server_name: STILLBELL_TEST_SERVER_NAME.to_string(),
                    server_address: STILLBELL_TEST_SERVER_ADDR.to_string(),
                    whitelisted: false,
                    whitelist_note: String::new(),
                    error: Some(msg),
                }
            }
            Err(e) => DevCodeVerifyResult {
                ok: false,
                code: norm,
                tester: String::new(),
                server_name: STILLBELL_TEST_SERVER_NAME.to_string(),
                server_address: STILLBELL_TEST_SERVER_ADDR.to_string(),
                whitelisted: false,
                whitelist_note: String::new(),
                error: Some(e),
            },
        };
        if let Ok(mut g) = bg.lock() {
            *g = Some(res);
        }
    });
    slot
}

#[derive(Debug, Clone)]
pub struct FeedbackRequest {
    pub dev_code: String,
    pub category: String,
    pub title: String,
    pub description: String,
    pub tester_name: String,
    pub pack_version: String,
    pub launcher_version: String,
    pub server_address: String,
    pub log_snippet: String,
}

#[derive(Debug, Clone)]
pub struct FeedbackSubmitResult {
    pub ok: bool,
    pub issue_number: Option<u64>,
    pub html_url: Option<String>,
    pub error: Option<String>,
}

pub fn spawn_submit_stillbell_feedback(
    req: FeedbackRequest,
) -> Arc<Mutex<Option<FeedbackSubmitResult>>> {
    let slot = Arc::new(Mutex::new(None));
    let bg = Arc::clone(&slot);
    std::thread::spawn(move || {
        let body = serde_json::json!({
            "category": req.category,
            "title": req.title,
            "description": req.description,
            "tester_name": req.tester_name,
            "pack_version": req.pack_version,
            "launcher_version": req.launcher_version,
            "server_address": req.server_address,
            "log_snippet": req.log_snippet,
        })
        .to_string();
        let res = match http_request_stillbell_text(
            "POST",
            STILLBELL_FEEDBACK_URL,
            &[("X-Dev-Code", req.dev_code.trim())],
            Some(&body),
        ) {
            Ok((200..=299, text)) => match serde_json::from_str::<Value>(&text) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) => {
                    FeedbackSubmitResult {
                        ok: true,
                        issue_number: v.get("issue_number").and_then(|n| n.as_u64()),
                        html_url: v
                            .get("html_url")
                            .and_then(|s| s.as_str())
                            .map(str::to_string),
                        error: None,
                    }
                }
                Ok(v) => FeedbackSubmitResult {
                    ok: false,
                    issue_number: None,
                    html_url: None,
                    error: Some(
                        v.get("error")
                            .and_then(|s| s.as_str())
                            .unwrap_or("Feedback submission failed.")
                            .to_string(),
                    ),
                },
                Err(e) => FeedbackSubmitResult {
                    ok: false,
                    issue_number: None,
                    html_url: None,
                    error: Some(format!("Invalid feedback response: {}", e)),
                },
            },
            Ok((status, text)) => {
                let msg = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| v.get("error").and_then(|s| s.as_str()).map(str::to_string))
                    .unwrap_or_else(|| format!("Feedback API returned HTTP {}", status));
                FeedbackSubmitResult {
                    ok: false,
                    issue_number: None,
                    html_url: None,
                    error: Some(msg),
                }
            }
            Err(e) => FeedbackSubmitResult {
                ok: false,
                issue_number: None,
                html_url: None,
                error: Some(e),
            },
        };
        if let Ok(mut g) = bg.lock() {
            *g = Some(res);
        }
    });
    slot
}

pub fn collect_sanitized_log_tail(game_dir: Option<&Path>, live_logs: &[String]) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !live_logs.is_empty() {
        let start = live_logs.len().saturating_sub(45);
        for l in &live_logs[start..] {
            lines.push(crate::mc_engine::sanitize_log_line(l));
        }
    } else if let Some(gd) = game_dir {
        let log_path = gd.join("logs").join("latest.log");
        if let Ok(raw) = fs::read_to_string(&log_path) {
            let all: Vec<&str> = raw.lines().collect();
            let start = all.len().saturating_sub(45);
            for l in &all[start..] {
                lines.push(crate::mc_engine::sanitize_log_line(l));
            }
        }
    }
    let joined = lines.join("\n");
    if joined.len() > 6000 {
        joined[joined.len() - 6000..].to_string()
    } else {
        joined
    }
}

// ============================================================================
// Pure-Rust Minecraft `servers.dat` Uncompressed NBT Upserter
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
struct McServerEntry {
    name: String,
    ip: String,
    accept_textures: Option<u8>,
}

fn nbt_write_str(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    let len = b.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&b[..len as usize]);
}

fn nbt_read_u16(data: &[u8], pos: &mut usize) -> Option<u16> {
    if *pos + 2 > data.len() {
        return None;
    }
    let v = u16::from_be_bytes([data[*pos], data[*pos + 1]]);
    *pos += 2;
    Some(v)
}

fn nbt_read_i32(data: &[u8], pos: &mut usize) -> Option<i32> {
    if *pos + 4 > data.len() {
        return None;
    }
    let v = i32::from_be_bytes([data[*pos], data[*pos + 1], data[*pos + 2], data[*pos + 3]]);
    *pos += 4;
    Some(v)
}

fn nbt_read_str(data: &[u8], pos: &mut usize) -> Option<String> {
    let len = nbt_read_u16(data, pos)? as usize;
    if *pos + len > data.len() {
        return None;
    }
    let s = String::from_utf8_lossy(&data[*pos..*pos + len]).to_string();
    *pos += len;
    Some(s)
}

fn nbt_skip_payload(tag: u8, data: &[u8], pos: &mut usize) -> Option<()> {
    match tag {
        1 => { *pos += 1; }
        2 => { *pos += 2; }
        3 | 5 => { *pos += 4; }
        4 | 6 => { *pos += 8; }
        7 => {
            let n = nbt_read_i32(data, pos)?.max(0) as usize;
            *pos += n;
        }
        8 => {
            let _ = nbt_read_str(data, pos)?;
        }
        9 => {
            if *pos >= data.len() { return None; }
            let elem_tag = data[*pos];
            *pos += 1;
            let count = nbt_read_i32(data, pos)?.max(0) as usize;
            for _ in 0..count {
                nbt_skip_payload(elem_tag, data, pos)?;
            }
        }
        10 => {
            loop {
                if *pos >= data.len() { return None; }
                let t = data[*pos];
                *pos += 1;
                if t == 0 { break; }
                let _ = nbt_read_str(data, pos)?;
                nbt_skip_payload(t, data, pos)?;
            }
        }
        11 => {
            let n = nbt_read_i32(data, pos)?.max(0) as usize;
            *pos += n * 4;
        }
        12 => {
            let n = nbt_read_i32(data, pos)?.max(0) as usize;
            *pos += n * 8;
        }
        _ => return None,
    }
    if *pos <= data.len() { Some(()) } else { None }
}

fn parse_servers_dat(data: &[u8]) -> Vec<McServerEntry> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    if data.first() != Some(&10) {
        return out;
    }
    pos += 1;
    if nbt_read_str(data, &mut pos).is_none() {
        return out;
    }
    while pos < data.len() {
        let tag = data[pos];
        pos += 1;
        if tag == 0 {
            break;
        }
        let Some(name) = nbt_read_str(data, &mut pos) else { break };
        if tag == 9 && name == "servers" {
            if pos >= data.len() { break; }
            let elem_tag = data[pos];
            pos += 1;
            let Some(count) = nbt_read_i32(data, &mut pos) else { break };
            if elem_tag == 10 && count > 0 {
                for _ in 0..count {
                    let mut entry = McServerEntry {
                        name: String::new(),
                        ip: String::new(),
                        accept_textures: None,
                    };
                    loop {
                        if pos >= data.len() { break; }
                        let ftag = data[pos];
                        pos += 1;
                        if ftag == 0 { break; }
                        let Some(fname) = nbt_read_str(data, &mut pos) else { break };
                        match (ftag, fname.as_str()) {
                            (8, "name") => {
                                if let Some(s) = nbt_read_str(data, &mut pos) {
                                    entry.name = s;
                                }
                            }
                            (8, "ip") => {
                                if let Some(s) = nbt_read_str(data, &mut pos) {
                                    entry.ip = s;
                                }
                            }
                            (1, "acceptTextures") => {
                                if pos < data.len() {
                                    entry.accept_textures = Some(data[pos]);
                                    pos += 1;
                                }
                            }
                            _ => {
                                if nbt_skip_payload(ftag, data, &mut pos).is_none() {
                                    break;
                                }
                            }
                        }
                    }
                    if !entry.ip.is_empty() {
                        out.push(entry);
                    }
                }
            }
        } else if nbt_skip_payload(tag, data, &mut pos).is_none() {
            break;
        }
    }
    out
}

fn encode_servers_dat(entries: &[McServerEntry]) -> Vec<u8> {
    let mut out = Vec::with_capacity(128 + entries.len() * 64);
    out.push(10); // Root TAG_Compound
    nbt_write_str(&mut out, "");
    out.push(9); // TAG_List "servers"
    nbt_write_str(&mut out, "servers");
    out.push(10); // Element type: TAG_Compound
    out.extend_from_slice(&(entries.len() as i32).to_be_bytes());
    for e in entries {
        out.push(8);
        nbt_write_str(&mut out, "ip");
        nbt_write_str(&mut out, &e.ip);
        out.push(8);
        nbt_write_str(&mut out, "name");
        nbt_write_str(&mut out, &e.name);
        if let Some(at) = e.accept_textures {
            out.push(1);
            nbt_write_str(&mut out, "acceptTextures");
            out.push(at);
        }
        out.push(0); // End server compound
    }
    out.push(0); // End root compound
    out
}

/// Ensures `servers.dat` inside a Minecraft `game_dir` contains the given server entry
/// without overwriting any existing servers the player added.
pub fn ensure_minecraft_server_entry(game_dir: &Path, name: &str, ip: &str) -> Result<(), String> {
    fs::create_dir_all(game_dir)
        .map_err(|e| format!("Could not create {}: {}", game_dir.display(), e))?;
    let path = game_dir.join("servers.dat");
    let mut entries = if let Ok(raw) = fs::read(&path) {
        parse_servers_dat(&raw)
    } else {
        Vec::new()
    };

    if let Some(existing) = entries
        .iter_mut()
        .find(|e| e.ip.eq_ignore_ascii_case(ip))
    {
        existing.name = name.to_string();
        if existing.accept_textures.is_none() {
            existing.accept_textures = Some(1);
        }
    } else {
        entries.insert(
            0,
            McServerEntry {
                name: name.to_string(),
                ip: ip.to_string(),
                accept_textures: Some(1),
            },
        );
    }

    let bytes = encode_servers_dat(&entries);
    let tmp = game_dir.join("servers.dat.tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("Could not write servers.dat.tmp: {}", e))?;
    let _ = fs::remove_file(&path);
    fs::rename(&tmp, &path).map_err(|e| format!("Could not save servers.dat: {}", e))?;
    Ok(())
}

#[allow(dead_code)]
pub fn _keep_hashmap_import(_: HashMap<String, String>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_vectors_match() {
        let mut s = Sha256::new();
        s.update(b"abc");
        assert_eq!(
            s.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn manifest_path_traversal_is_rejected() {
        assert!(validate_safe_rel_path("mods/sodium.jar").is_ok());
        assert!(validate_safe_rel_path("config/stillbell/main.json").is_ok());
        assert!(validate_safe_rel_path("../evil.exe").is_err());
        assert!(validate_safe_rel_path("mods/../../evil.exe").is_err());
        assert!(validate_safe_rel_path("/abs/path.jar").is_err());
        assert!(validate_safe_rel_path("C:\\Windows\\system32\\cmd.exe").is_err());
    }

    #[test]
    fn pack_manifest_json_roundtrips() {
        let raw = r#"{
            "schema_version": 1,
            "pack_id": "stillbell",
            "name": "StillBell",
            "version": "0.1.0",
            "published_at": "2026-12-09T16:00:00Z",
            "changelog": "Initial release",
            "minecraft": {
                "mc_version": "26.3",
                "lwjgl_version": "3.4.3",
                "asset_index": "34",
                "loader_type": "neoforge",
                "loader_version": "26.3.0.115",
                "neoform_version": "1",
                "recommended_ram_mb": 8192,
                "min_ram_mb": 512,
                "jvm_args": "-Daetherfall.headbasis.helmet=true",
                "quick_play_server": null
            },
            "managed_dirs": ["mods", "resourcepacks"],
            "files": [
                {
                    "path": "mods/test.jar",
                    "sha256": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                    "size": 3,
                    "url": "https://tovie.it.com/launcher/blobs/ba/ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                    "preserve_if_exists": false
                }
            ]
        }"#;
        let m: PackManifest = serde_json::from_str(raw).unwrap();
        assert_eq!(m.pack_id, "stillbell");
        assert_eq!(m.files.len(), 1);
        assert!(check_needs_pack_update(None, &m.version));
        assert!(!check_needs_pack_update(Some("0.1.0"), &m.version));
        assert!(check_needs_pack_update(Some("0.1.0"), "0.2.0"));
    }

    fn sha256_hex(data: &[u8]) -> String {
        let mut s = Sha256::new();
        s.update(data);
        s.finalize_hex()
    }

    fn pack_file(path: &str, content: &[u8], preserve_if_exists: bool) -> PackFileEntry {
        PackFileEntry {
            path: path.to_string(),
            sha256: sha256_hex(content),
            size: content.len() as u64,
            url: "http://127.0.0.1:9/never-downloaded".to_string(),
            preserve_if_exists,
        }
    }

    fn test_manifest(version: &str, files: Vec<PackFileEntry>) -> PackManifest {
        PackManifest {
            schema_version: 1,
            pack_id: "testpack".to_string(),
            name: "Test Pack".to_string(),
            version: version.to_string(),
            published_at: String::new(),
            changelog: String::new(),
            minecraft: PackMinecraftSpec {
                mc_version: "26.3".to_string(),
                lwjgl_version: "3.4.3".to_string(),
                asset_index: "34".to_string(),
                loader_type: "vanilla".to_string(),
                loader_version: String::new(),
                neoform_version: String::new(),
                recommended_ram_mb: 4096,
                min_ram_mb: 512,
                jvm_args: String::new(),
                quick_play_server: None,
            },
            managed_dirs: vec!["mods".to_string()],
            server_name: None,
            server_address: None,
            files,
        }
    }

    /// A fresh game folder with `mods/` and `config/` in it.
    fn pack_test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tovieit-pack-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("mods")).unwrap();
        fs::create_dir_all(dir.join("config")).unwrap();
        dir
    }

    #[test]
    fn pack_drift_lists_changed_missing_and_stale_files() {
        let dir = pack_test_dir("drift");
        let manifest = test_manifest(
            "0.1.1",
            vec![
                pack_file("mods/same.jar", b"SAME", false),
                pack_file("mods/core.jar", b"NEW CORE WITH FIX", false),
                pack_file("mods/samesize.jar", b"GOOD", false),
                pack_file("mods/gone.jar", b"GONE", false),
                pack_file("config/keep.toml", b"pack default", true),
                pack_file("config/absent.toml", b"pack default", true),
            ],
        );
        fs::write(dir.join("mods/same.jar"), b"SAME").unwrap();
        fs::write(dir.join("mods/core.jar"), b"OLD CORE").unwrap();
        fs::write(dir.join("mods/samesize.jar"), b"EVIL").unwrap();
        fs::write(dir.join("mods/leftover.jar"), b"NOT IN THE PACK").unwrap();
        fs::write(dir.join("config/keep.toml"), b"changed by the player").unwrap();
        fs::write(dir.join("config/own.toml"), b"outside managed dirs").unwrap();

        let drift = pack_drift(&manifest, &dir).unwrap();
        assert_eq!(
            drift.changed,
            vec![
                ("mods/core.jar".to_string(), "size differs"),
                ("mods/samesize.jar".to_string(), "content differs"),
                ("mods/gone.jar".to_string(), "missing"),
                ("config/absent.toml".to_string(), "missing"),
            ]
        );
        assert_eq!(drift.stale, vec!["mods/leftover.jar".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_version_with_changed_files_asks_for_a_repair() {
        let dir = pack_test_dir("repair");
        let manifest = test_manifest(
            "0.1.1",
            vec![
                pack_file("mods/core.jar", b"NEW CORE WITH FIX", false),
                pack_file("config/keep.toml", b"pack default", true),
            ],
        );
        fs::write(dir.join("mods/core.jar"), b"NEW CORE WITH FIX").unwrap();
        fs::write(dir.join("config/keep.toml"), b"changed by the player").unwrap();

        // Files and version match: nothing to do, a kept config does not count
        assert_eq!(pack_files_to_repair(&manifest, Some(&dir), Some("0.1.1")), 0);

        // Something else puts an older JAR back; the stored version still says 0.1.1
        fs::write(dir.join("mods/core.jar"), b"OLD CORE").unwrap();
        assert!(!check_needs_pack_update(Some("0.1.1"), &manifest.version));
        assert_eq!(pack_files_to_repair(&manifest, Some(&dir), Some("0.1.1")), 1);

        // A newer pack syncs anyway, and without a pack sync there is no claim to check
        assert_eq!(pack_files_to_repair(&manifest, Some(&dir), Some("0.1.0")), 0);
        assert_eq!(pack_files_to_repair(&manifest, Some(&dir), None), 0);
        assert_eq!(pack_files_to_repair(&manifest, None, Some("0.1.1")), 0);

        // Extra files alone are no reason to repair
        fs::write(dir.join("mods/core.jar"), b"NEW CORE WITH FIX").unwrap();
        fs::write(dir.join("mods/own-minimap.jar"), b"ADDED BY THE PLAYER").unwrap();
        assert_eq!(pack_files_to_repair(&manifest, Some(&dir), Some("0.1.1")), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remembered_hash_is_dropped_when_the_file_changes() {
        let dir = pack_test_dir("hash");
        let entry = pack_file("mods/core.jar", b"GOOD", false);
        let dst = dir.join("mods/core.jar");
        fs::write(&dst, b"GOOD").unwrap();
        assert_eq!(pack_file_problem(&entry, &dst, true), None);
        assert_eq!(pack_file_problem(&entry, &dst, true), None);

        // Same size, other content, other timestamp: must be read again
        fs::write(&dst, b"EVIL").unwrap();
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        let file = fs::OpenOptions::new().write(true).open(&dst).unwrap();
        file.set_times(fs::FileTimes::new().set_modified(later)).unwrap();
        drop(file);
        assert_eq!(pack_file_problem(&entry, &dst, true), Some("content differs"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_without_downloads_removes_exactly_the_stale_files() {
        let dir = pack_test_dir("prune");
        let manifest = test_manifest("0.1.1", vec![pack_file("mods/core.jar", b"CORE", false)]);
        fs::write(dir.join("mods/core.jar"), b"CORE").unwrap();
        fs::write(dir.join("mods/old-core.jar"), b"REPLACED").unwrap();
        fs::write(dir.join("config/own.toml"), b"outside managed dirs").unwrap();

        let stale = pack_drift(&manifest, &dir).unwrap().stale;
        assert_eq!(stale, vec!["mods/old-core.jar".to_string()]);
        assert_eq!(repair_pack_files_blocking(&manifest, &dir, None), Ok((0, 1)));
        assert!(dir.join("mods/core.jar").is_file());
        assert!(!dir.join("mods/old-core.jar").exists());
        assert!(dir.join("config/own.toml").is_file());
        assert!(pack_drift(&manifest, &dir).unwrap().stale.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn servers_dat_nbt_upsert_preserves_existing_servers() {
        let dir = std::env::temp_dir().join(format!("tovieit-nbt-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        ensure_minecraft_server_entry(&dir, "My SMP", "smp.example.com").unwrap();
        ensure_minecraft_server_entry(&dir, STILLBELL_TEST_SERVER_NAME, STILLBELL_TEST_SERVER_ADDR)
            .unwrap();
        // Idempotent second upsert should not duplicate
        ensure_minecraft_server_entry(&dir, STILLBELL_TEST_SERVER_NAME, STILLBELL_TEST_SERVER_ADDR)
            .unwrap();
        let raw = fs::read(dir.join("servers.dat")).unwrap();
        let parsed = parse_servers_dat(&raw);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, STILLBELL_TEST_SERVER_NAME);
        assert_eq!(parsed[0].ip, STILLBELL_TEST_SERVER_ADDR);
        assert_eq!(parsed[0].accept_textures, Some(1));
        assert_eq!(parsed[1].ip, "smp.example.com");
        let _ = fs::remove_dir_all(&dir);
    }
}
