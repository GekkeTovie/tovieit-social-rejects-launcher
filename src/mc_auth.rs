use crate::mc_engine::{prism_root_dir, standalone_root_dir, LaunchAccount};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthMode {
    Microsoft,
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredAccount {
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    pub refresh_token: String,
    pub msa_client_id: String,
    pub expires_at_unix: u64,
    pub mode: AuthMode,
    pub source: String,
}

impl StoredAccount {
    pub fn to_launch_account(&self) -> LaunchAccount {
        LaunchAccount {
            username: self.username.clone(),
            uuid: self.uuid.clone(),
            access_token: if self.mode == AuthMode::Microsoft && !self.access_token.is_empty() {
                self.access_token.clone()
            } else {
                "0".to_string()
            },
            is_microsoft: self.mode == AuthMode::Microsoft && !self.access_token.is_empty(),
        }
    }

    pub fn is_token_fresh(&self) -> bool {
        if self.mode != AuthMode::Microsoft || self.access_token.is_empty() {
            return false;
        }
        if self.expires_at_unix == 0 {
            return true;
        }
        now_unix() + 300 < self.expires_at_unix
    }

    pub fn status_badge(&self) -> String {
        match self.mode {
            AuthMode::Microsoft => {
                if self.is_token_fresh() {
                    "Microsoft Verified".to_string()
                } else if !self.refresh_token.is_empty() {
                    "Microsoft (Auto-Refresh)".to_string()
                } else {
                    "Microsoft (Expired)".to_string()
                }
            }
            AuthMode::Offline => "Offline Dev".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeviceLoginState {
    pub running: bool,
    pub user_code: Option<String>,
    pub verification_uri: Option<String>,
    pub message: String,
    pub completed_account: Option<StoredAccount>,
    pub error: Option<String>,
    pub cancelled: bool,
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn account_store_path() -> PathBuf {
    standalone_root_dir().join("account.json")
}

pub fn save_account(acc: &StoredAccount) {
    let path = account_store_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(acc) {
        let _ = fs::write(path, json);
    }
}

/// Deterministic placeholder account used ONLY in automated `--screenshot` / `--self-test` mode.
pub fn demo_placeholder_account() -> StoredAccount {
    create_offline_account("ToviePlayer")
}

pub fn load_or_import_account() -> StoredAccount {
    // 1. Prefer our own standalone account store
    if let Ok(raw) = fs::read_to_string(account_store_path()) {
        if let Ok(acc) = serde_json::from_str::<StoredAccount>(&raw) {
            if !acc.username.is_empty() {
                return acc;
            }
        }
    }
    // 1b. Inherit existing cached account from previous standalone folder if present
    if let Some(parent) = standalone_root_dir().parent() {
        let prev_acc = parent.join("TeamOfflineLauncher").join("account.json");
        if let Ok(raw) = fs::read_to_string(&prev_acc) {
            if let Ok(acc) = serde_json::from_str::<StoredAccount>(&raw) {
                if !acc.username.is_empty() {
                    save_account(&acc);
                    return acc;
                }
            }
        }
    }
    // 2. One-time import from PrismLauncher's accounts.json so user doesn't have to re-login
    if let Some(imported) = import_prism_account() {
        save_account(&imported);
        return imported;
    }
    // 3. Clean Offline Dev fallback
    create_offline_account("PlayerOne")
}

/// Reads active MSA account from `%APPDATA%\PrismLauncher\accounts.json` (read-only).
pub fn import_prism_account() -> Option<StoredAccount> {
    let candidates = [
        prism_root_dir().join("accounts.json"),
        standalone_root_dir().join("prism-accounts-cache.json"),
    ];
    for path in candidates {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        if v.get("formatVersion").and_then(|x| x.as_u64()) != Some(3) {
            continue;
        }
        let Some(accounts) = v.get("accounts").and_then(|x| x.as_array()) else {
            continue;
        };
        // Prefer active MSA account, then any MSA account
        let chosen = accounts
            .iter()
            .find(|a| {
                a.get("active").and_then(|b| b.as_bool()) == Some(true)
                    && a.get("type").and_then(|t| t.as_str()) == Some("MSA")
            })
            .or_else(|| {
                accounts
                    .iter()
                    .find(|a| a.get("type").and_then(|t| t.as_str()) == Some("MSA"))
            });

        if let Some(acc) = chosen {
            let username = acc
                .get("profile")
                .and_then(|p| p.get("name"))
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let uuid = acc
                .get("profile")
                .and_then(|p| p.get("id"))
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .replace('-', "")
                .to_lowercase();
            let ygg_token = acc
                .get("ygg")
                .and_then(|y| y.get("token"))
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let ygg_exp = acc
                .get("ygg")
                .and_then(|y| y.get("exp"))
                .and_then(|n| n.as_u64())
                .unwrap_or(0);
            let refresh_token = acc
                .get("msa")
                .and_then(|m| m.get("refresh_token"))
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let client_id = acc
                .get("msa-client-id")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();

            if !username.is_empty() && !uuid.is_empty() {
                return Some(StoredAccount {
                    username,
                    uuid,
                    access_token: ygg_token,
                    refresh_token,
                    msa_client_id: client_id,
                    expires_at_unix: ygg_exp,
                    mode: AuthMode::Microsoft,
                    source: "Imported from Prism (Standalone Cached)".to_string(),
                });
            }
        }
    }
    None
}

pub fn create_offline_account(raw_name: &str) -> StoredAccount {
    let clean: String = raw_name
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(16)
        .collect();
    let username = if clean.is_empty() {
        "PlayerOne".to_string()
    } else {
        clean
    };
    let uuid = minecraft_offline_uuid(&username);
    StoredAccount {
        username,
        uuid,
        access_token: "0".to_string(),
        refresh_token: String::new(),
        msa_client_id: String::new(),
        expires_at_unix: 0,
        mode: AuthMode::Offline,
        source: "Offline Dev".to_string(),
    }
}

/// Standard Minecraft Offline UUID v3: MD5("OfflinePlayer:<name>") with RFC 4122 version/variant bits.
pub fn minecraft_offline_uuid(username: &str) -> String {
    let mut digest = md5_bytes(format!("OfflinePlayer:{}", username).as_bytes());
    digest[6] = (digest[6] & 0x0f) | 0x30; // version 3
    digest[8] = (digest[8] & 0x3f) | 0x80; // RFC 4122 variant
    let mut hex = String::with_capacity(32);
    for b in digest {
        hex.push_str(&format!("{:02x}", b));
    }
    hex
}

pub fn resolve_client_id(preferred: &str) -> Option<String> {
    if !preferred.trim().is_empty() {
        return Some(preferred.trim().to_string());
    }
    if let Ok(env_id) = std::env::var("TOVIEIT_LAUNCHER_MS_CLIENT_ID") {
        if !env_id.trim().is_empty() {
            return Some(env_id.trim().to_string());
        }
    }
    if let Some(prism) = import_prism_account() {
        if !prism.msa_client_id.trim().is_empty() {
            return Some(prism.msa_client_id);
        }
    }
    None
}

fn clean_ms_error(raw: &str) -> String {
    let trimmed = raw
        .split("Trace ID:")
        .next()
        .unwrap_or(raw)
        .replace('\r', " ")
        .replace('\n', " ");
    trimmed.trim().to_string()
}

struct DeviceCodeGrant {
    user_code: String,
    device_code: String,
    verification_uri: String,
    interval: u64,
    expires_in: u64,
    error_description: Option<String>,
}

fn parse_device_code_json(body: &str) -> Option<DeviceCodeGrant> {
    let dev: Value = serde_json::from_str(body).ok()?;
    let text = |key: &str| dev.get(key).and_then(|v| v.as_str());
    Some(DeviceCodeGrant {
        user_code: text("user_code").unwrap_or("").to_string(),
        device_code: text("device_code").unwrap_or("").to_string(),
        verification_uri: text("verification_uri")
            .unwrap_or("https://www.microsoft.com/link")
            .to_string(),
        interval: dev
            .get("interval")
            .and_then(|v| v.as_u64())
            .unwrap_or(5)
            .max(2),
        expires_in: dev
            .get("expires_in")
            .and_then(|v| v.as_u64())
            .unwrap_or(600),
        error_description: text("error_description").map(clean_ms_error),
    })
}

struct TokenGrant {
    access_token: Option<String>,
    refresh_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

fn parse_token_json(body: &str) -> Option<TokenGrant> {
    let v: Value = serde_json::from_str(body).ok()?;
    let text = |key: &str| v.get(key).and_then(|x| x.as_str()).map(str::to_string);
    Some(TokenGrant {
        access_token: text("access_token"),
        refresh_token: text("refresh_token"),
        error: text("error"),
        error_description: text("error_description"),
    })
}

/// Refreshes an expired Microsoft Minecraft session natively using OAuth2 -> XBL -> XSTS -> MC.
/// Tries `XboxLive.signin XboxLive.offline_access` (PrismLauncher / Xbox Live standard),
/// then omits `scope` (RFC 6749 default), then `XboxLive.signin offline_access` (custom Azure apps).
pub fn refresh_microsoft_session(acc: &StoredAccount) -> Result<StoredAccount, String> {
    if acc.refresh_token.trim().is_empty() {
        return Err("No refresh token saved. Sign in with Microsoft or re-import.".to_string());
    }
    let client_id = resolve_client_id(&acc.msa_client_id).ok_or_else(|| {
        "No Microsoft OAuth Client ID available. Enter one or re-import from Prism.".to_string()
    })?;

    let scope_candidates: [Option<&str>; 3] = [
        Some("XboxLive.signin XboxLive.offline_access"),
        None,
        Some("XboxLive.signin offline_access"),
    ];

    let mut last_err = "Microsoft session expired. Please sign in again.".to_string();
    let mut token_json_ok: Option<TokenGrant> = None;

    for scope_opt in scope_candidates {
        let form = match scope_opt {
            Some(sc) => format!(
                "client_id={}&grant_type=refresh_token&refresh_token={}&scope={}",
                url_encode(&client_id),
                url_encode(&acc.refresh_token),
                url_encode(sc)
            ),
            None => format!(
                "client_id={}&grant_type=refresh_token&refresh_token={}",
                url_encode(&client_id),
                url_encode(&acc.refresh_token)
            ),
        };
        let (status, body) = http_post(
            "login.microsoftonline.com",
            "/consumers/oauth2/v2.0/token",
            "application/x-www-form-urlencoded",
            &form,
            None,
        )?;
        let Some(parsed) = parse_token_json(&body) else {
            return Err("Invalid response from Microsoft token service.".to_string());
        };
        if (200..300).contains(&status) {
            token_json_ok = Some(parsed);
            break;
        }
        let msg = parsed
            .error_description
            .map(|s| clean_ms_error(&s))
            .unwrap_or_else(|| format!("Microsoft token refresh returned HTTP {}", status));
        let is_scope_err = msg.contains("AADSTS70000") || msg.to_ascii_lowercase().contains("scope");
        last_err = msg;
        if !is_scope_err {
            break;
        }
    }

    let token_json = token_json_ok.ok_or(last_err)?;
    let ms_access = token_json
        .access_token
        .as_deref()
        .ok_or_else(|| "Microsoft did not return an access token.".to_string())?;
    let new_refresh = token_json
        .refresh_token
        .as_deref()
        .unwrap_or(&acc.refresh_token)
        .to_string();

    let mut refreshed = exchange_ms_token_for_minecraft(ms_access, &new_refresh, &client_id)?;
    refreshed.source = "Standalone Microsoft".to_string();
    save_account(&refreshed);
    Ok(refreshed)
}

/// Starts a background Microsoft Device-Code OAuth2 flow.
pub fn start_device_code_login(client_id_input: String) -> Arc<Mutex<DeviceLoginState>> {
    let state = Arc::new(Mutex::new(DeviceLoginState {
        running: true,
        user_code: None,
        verification_uri: None,
        message: "Contacting Microsoft login service...".to_string(),
        completed_account: None,
        error: None,
        cancelled: false,
    }));

    let st_bg = Arc::clone(&state);
    std::thread::spawn(move || {
        let Some(client_id) = resolve_client_id(&client_id_input) else {
            if let Ok(mut s) = st_bg.lock() {
                s.running = false;
                s.error = Some(
                    "Set an Azure Client ID (or import from Prism once) to use Microsoft Device Sign-In."
                        .to_string(),
                );
            }
            return;
        };

        let mut dev_resp: Option<(u16, String)> = None;
        for sc in [
            "XboxLive.signin XboxLive.offline_access",
            "XboxLive.signin offline_access",
        ] {
            let form = format!(
                "client_id={}&scope={}",
                url_encode(&client_id),
                url_encode(sc)
            );
            match http_post(
                "login.microsoftonline.com",
                "/consumers/oauth2/v2.0/devicecode",
                "application/x-www-form-urlencoded",
                &form,
                None,
            ) {
                Ok((status, body)) if (200..300).contains(&status) => {
                    dev_resp = Some((status, body));
                    break;
                }
                Ok((status, body)) => {
                    let retry_scope = body.contains("AADSTS70000")
                        || body.to_ascii_lowercase().contains("scope");
                    dev_resp = Some((status, body));
                    if !retry_scope {
                        break;
                    }
                }
                Err(e) => {
                    if let Ok(mut s) = st_bg.lock() {
                        s.running = false;
                        s.error = Some(e);
                    }
                    return;
                }
            }
        }
        let Some((status, body)) = dev_resp else {
            return;
        };
        let Some(dev) = parse_device_code_json(&body) else {
            if let Ok(mut s) = st_bg.lock() {
                s.running = false;
                s.error = Some("Invalid response from Microsoft device login.".to_string());
            }
            return;
        };
        if status < 200 || status >= 300 {
            if let Ok(mut s) = st_bg.lock() {
                s.running = false;
                s.error = Some(
                    dev.error_description
                        .unwrap_or_else(|| "Microsoft device sign-in could not start.".to_string()),
                );
            }
            return;
        }

        let DeviceCodeGrant {
            user_code,
            device_code,
            verification_uri,
            interval,
            expires_in,
            ..
        } = dev;

        if let Ok(mut s) = st_bg.lock() {
            s.user_code = Some(user_code.clone());
            s.verification_uri = Some(verification_uri.clone());
            s.message = format!("Open {} and enter code {}", verification_uri, user_code);
        }

        let deadline = now_unix() + expires_in;
        while now_unix() < deadline {
            std::thread::sleep(Duration::from_secs(interval));
            if st_bg.lock().map(|s| s.cancelled).unwrap_or(true) {
                if let Ok(mut s) = st_bg.lock() {
                    s.running = false;
                    s.message = "Sign-in cancelled.".to_string();
                }
                return;
            }
            let poll_form = format!(
                "client_id={}&grant_type=urn:ietf:params:oauth:grant-type:device_code&device_code={}",
                url_encode(&client_id),
                url_encode(&device_code)
            );
            let Ok((p_status, p_body)) = http_post(
                "login.microsoftonline.com",
                "/consumers/oauth2/v2.0/token",
                "application/x-www-form-urlencoded",
                &poll_form,
                None,
            ) else {
                continue;
            };
            let Some(tok) = parse_token_json(&p_body) else {
                continue;
            };
            if (200..300).contains(&p_status) {
                if let Some(ms_access) = tok.access_token.as_deref() {
                    let ms_refresh = tok.refresh_token.as_deref().unwrap_or("");
                    if let Ok(mut s) = st_bg.lock() {
                        s.message = "Verifying Xbox Live & Minecraft profile...".to_string();
                    }
                    match exchange_ms_token_for_minecraft(ms_access, ms_refresh, &client_id) {
                        Ok(acc) => {
                            save_account(&acc);
                            if let Ok(mut s) = st_bg.lock() {
                                s.running = false;
                                s.message = format!("Signed in as {}!", acc.username);
                                s.completed_account = Some(acc);
                            }
                        }
                        Err(err) => {
                            if let Ok(mut s) = st_bg.lock() {
                                s.running = false;
                                s.error = Some(err);
                            }
                        }
                    }
                    return;
                }
            }
            let err_code = tok.error.as_deref().unwrap_or("");
            if err_code == "authorization_pending" || err_code == "slow_down" {
                continue;
            }
            if let Ok(mut s) = st_bg.lock() {
                s.running = false;
                s.error = Some(
                    tok.error_description
                        .unwrap_or_else(|| "Microsoft sign-in failed or expired.".to_string()),
                );
            }
            return;
        }

        if let Ok(mut s) = st_bg.lock() {
            s.running = false;
            s.error = Some("Microsoft sign-in timed out. Try again.".to_string());
        }
    });

    state
}

fn exchange_ms_token_for_minecraft(
    ms_access_token: &str,
    ms_refresh_token: &str,
    client_id: &str,
) -> Result<StoredAccount, String> {
    // 1. Xbox Live authenticate
    let xbl_body = serde_json::json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={}", ms_access_token),
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    })
    .to_string();
    let (s1, b1) = http_post(
        "user.auth.xboxlive.com",
        "/user/authenticate",
        "application/json",
        &xbl_body,
        None,
    )?;
    let xbl: Value = serde_json::from_str(&b1).map_err(|_| "Invalid Xbox Live response.")?;
    let xbl_token = xbl
        .get("Token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Xbox Live sign-in failed (HTTP {}).", s1))?;
    let uhs = xbl
        .get("DisplayClaims")
        .and_then(|c| c.get("xui"))
        .and_then(|arr| arr.get(0))
        .and_then(|item| item.get("uhs"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Xbox Live did not return a user hash.".to_string())?;

    // 2. XSTS authorize
    let xsts_body = serde_json::json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl_token]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    })
    .to_string();
    let (s2, b2) = http_post(
        "xsts.auth.xboxlive.com",
        "/xsts/authorize",
        "application/json",
        &xsts_body,
        None,
    )?;
    let xsts: Value = serde_json::from_str(&b2).map_err(|_| "Invalid XSTS response.")?;
    let xsts_token = xsts
        .get("Token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Xbox XSTS verification failed (HTTP {}).", s2))?;
    let xsts_uhs = xsts
        .get("DisplayClaims")
        .and_then(|c| c.get("xui"))
        .and_then(|arr| arr.get(0))
        .and_then(|item| item.get("uhs"))
        .and_then(|v| v.as_str())
        .unwrap_or(uhs);

    // 3. Minecraft Services login (try /authentication/login_with_xbox, fallback /launcher/login)
    let id_token = format!("XBL3.0 x={};{}", xsts_uhs, xsts_token);
    let mc_body = serde_json::json!({ "identityToken": id_token }).to_string();
    let (mut s3, mut b3) = http_post(
        "api.minecraftservices.com",
        "/authentication/login_with_xbox",
        "application/json",
        &mc_body,
        None,
    )?;
    if s3 == 403 {
        let launcher_body = serde_json::json!({
            "xtoken": id_token,
            "platform": "PC_LAUNCHER"
        })
        .to_string();
        if let Ok((sf, bf)) = http_post(
            "api.minecraftservices.com",
            "/launcher/login",
            "application/json",
            &launcher_body,
            None,
        ) {
            s3 = sf;
            b3 = bf;
        }
    }
    let mc_login: Value =
        serde_json::from_str(&b3).map_err(|_| "Invalid Minecraft auth response.")?;
    let mc_access = mc_login
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Minecraft Services rejected login (HTTP {}).", s3))?;
    let expires_in = mc_login
        .get("expires_in")
        .and_then(|v| v.as_u64())
        .unwrap_or(86400);

    // 4. Fetch Minecraft Profile
    let (s4, b4) = http_get(
        "api.minecraftservices.com",
        "/minecraft/profile",
        Some(&format!("Bearer {}", mc_access)),
    )?;
    let prof: Value =
        serde_json::from_str(&b4).map_err(|_| "Invalid Minecraft profile response.")?;
    if s4 < 200 || s4 >= 300 {
        return Err("This Microsoft account does not own Minecraft Java Edition.".to_string());
    }
    let uuid = prof
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .replace('-', "")
        .to_lowercase();
    let username = prof
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if uuid.is_empty() || username.is_empty() {
        return Err("Minecraft profile response was incomplete.".to_string());
    }

    Ok(StoredAccount {
        username,
        uuid,
        access_token: mc_access.to_string(),
        refresh_token: ms_refresh_token.to_string(),
        msa_client_id: client_id.to_string(),
        expires_at_unix: now_unix() + expires_in,
        mode: AuthMode::Microsoft,
        source: "Standalone Microsoft".to_string(),
    })
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

// ============================================================================
// Pure Native Windows WinHTTP HTTPS Client (Zero External Crates)
// ============================================================================

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn http_request(
    method: &str,
    host: &str,
    path: &str,
    content_type: Option<&str>,
    body: Option<&str>,
    auth_header: Option<&str>,
) -> Result<(u16, String), String> {
    use windows_sys::Win32::Networking::WinHttp::*;

    unsafe {
        let ua = to_wide_null(&format!(
            "TovieIT-Social-Rejects-Launcher/{}",
            crate::updater::CURRENT_VERSION
        ));
        let h_session = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if h_session.is_null() {
            return Err("Could not initialize Windows HTTPS session.".to_string());
        }

        let _ = WinHttpSetTimeouts(h_session, 6000, 6000, 8000, 10000);

        let w_host = to_wide_null(host);
        let h_connect = WinHttpConnect(h_session, w_host.as_ptr(), 443, 0);
        if h_connect.is_null() {
            WinHttpCloseHandle(h_session);
            return Err(format!("Could not connect to {}.", host));
        }

        let w_method = to_wide_null(method);
        let w_path = to_wide_null(path);
        let h_request = WinHttpOpenRequest(
            h_connect,
            w_method.as_ptr(),
            w_path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_request.is_null() {
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("Could not open HTTPS request to {}.", host));
        }

        let mut headers = String::from("Accept: application/json\r\n");
        if let Some(ct) = content_type {
            headers.push_str(&format!("Content-Type: {}\r\n", ct));
        }
        if let Some(auth) = auth_header {
            headers.push_str(&format!("Authorization: {}\r\n", auth));
        }
        let w_headers = to_wide_null(&headers);
        let body_bytes = body.map(|b| b.as_bytes()).unwrap_or(&[]);

        let sent = WinHttpSendRequest(
            h_request,
            w_headers.as_ptr(),
            (w_headers.len() - 1) as u32,
            if body_bytes.is_empty() {
                std::ptr::null()
            } else {
                body_bytes.as_ptr() as *const _
            },
            body_bytes.len() as u32,
            body_bytes.len() as u32,
            0,
        );
        if sent == 0 {
            WinHttpCloseHandle(h_request);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("HTTPS request to {} failed to send.", host));
        }

        if WinHttpReceiveResponse(h_request, std::ptr::null_mut()) == 0 {
            WinHttpCloseHandle(h_request);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("No HTTPS response from {}.", host));
        }

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            h_request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status_code as *mut u32 as *mut _,
            &mut status_len,
            std::ptr::null_mut(),
        );

        let mut response_bytes = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(h_request, &mut avail) == 0 || avail == 0 {
                break;
            }
            let chunk_size = (avail as usize).min(32768);
            let mut buf = vec![0u8; chunk_size];
            let mut read_len: u32 = 0;
            if WinHttpReadData(
                h_request,
                buf.as_mut_ptr() as *mut _,
                chunk_size as u32,
                &mut read_len,
            ) == 0
                || read_len == 0
            {
                break;
            }
            response_bytes.extend_from_slice(&buf[..read_len as usize]);
        }

        WinHttpCloseHandle(h_request);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);

        let text = String::from_utf8_lossy(&response_bytes).to_string();
        Ok((status_code as u16, text))
    }
}

#[cfg(not(windows))]
fn http_request(
    _method: &str,
    _host: &str,
    _path: &str,
    _content_type: Option<&str>,
    _body: Option<&str>,
    _auth_header: Option<&str>,
) -> Result<(u16, String), String> {
    Err("Native HTTPS auth is implemented for Windows WinHTTP.".to_string())
}

fn http_post(
    host: &str,
    path: &str,
    content_type: &str,
    body: &str,
    auth: Option<&str>,
) -> Result<(u16, String), String> {
    http_request("POST", host, path, Some(content_type), Some(body), auth)
}

fn http_get(host: &str, path: &str, auth: Option<&str>) -> Result<(u16, String), String> {
    http_request("GET", host, path, None, None, auth)
}

// ============================================================================
// Pure-Rust RFC 1321 MD5 (for standard Minecraft OfflinePlayer UUID v3)
// ============================================================================

fn md5_bytes(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x6745_2301;
    let mut b0: u32 = 0xefcd_ab89;
    let mut c0: u32 = 0x98ba_dcfe;
    let mut d0: u32 = 0x1032_5476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_ms_error_strips_trace_and_correlation_ids() {
        let raw = "AADSTS70000: Scope unauthorized. Trace ID: bdf5b391 Correlation ID: f5eda024 Timestamp: 2026-12-09Z";
        assert_eq!(clean_ms_error(raw), "AADSTS70000: Scope unauthorized.");
    }

    #[test]
    fn device_code_json_reads_grant_and_defaults() {
        let full = r#"{"user_code":"AB12CD","device_code":"secret","verification_uri":"https://microsoft.com/devicelogin","interval":9,"expires_in":900}"#;
        let grant = parse_device_code_json(full).expect("fixture must parse");
        assert_eq!(grant.user_code, "AB12CD");
        assert_eq!(grant.device_code, "secret");
        assert_eq!(grant.verification_uri, "https://microsoft.com/devicelogin");
        assert_eq!(grant.interval, 9);
        assert_eq!(grant.expires_in, 900);
        assert_eq!(grant.error_description, None);

        let minimal = parse_device_code_json(r#"{"user_code":"X"}"#).expect("fixture must parse");
        assert_eq!(minimal.verification_uri, "https://www.microsoft.com/link");
        assert_eq!(minimal.interval, 5);
        assert_eq!(minimal.expires_in, 600);

        let fast = parse_device_code_json(r#"{"interval":1}"#).expect("fixture must parse");
        assert_eq!(fast.interval, 2);

        let err = parse_device_code_json(r#"{"error":"invalid_client","error_description":"AADSTS70000: bad scope. Trace ID: abc"}"#)
            .expect("fixture must parse");
        assert_eq!(err.error_description.as_deref(), Some("AADSTS70000: bad scope."));

        assert!(parse_device_code_json("not json").is_none());
    }

    #[test]
    fn token_json_reads_grant_and_pending_error() {
        let grant = parse_token_json(r#"{"access_token":"tok","refresh_token":"ref","expires_in":3600}"#)
            .expect("fixture must parse");
        assert_eq!(grant.access_token.as_deref(), Some("tok"));
        assert_eq!(grant.refresh_token.as_deref(), Some("ref"));
        assert_eq!(grant.error, None);

        let no_refresh = parse_token_json(r#"{"access_token":"tok"}"#).expect("fixture must parse");
        assert_eq!(no_refresh.access_token.as_deref(), Some("tok"));
        assert_eq!(no_refresh.refresh_token, None);

        let pending = parse_token_json(r#"{"error":"authorization_pending"}"#).expect("fixture must parse");
        assert_eq!(pending.access_token, None);
        assert_eq!(pending.error.as_deref(), Some("authorization_pending"));

        assert!(parse_token_json("not json").is_none());
    }
}
