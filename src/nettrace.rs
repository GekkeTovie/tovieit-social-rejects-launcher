//! Optional trace of every outgoing HTTP request.
//!
//! Set `TOVIEIT_NET_TRACE=1` before starting the launcher to get one line per
//! request on stderr (`[net] GET <url> -> 200`). It is off by default and it
//! never changes what the launcher does.

use std::sync::OnceLock;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("TOVIEIT_NET_TRACE")
            .map(|v| !v.trim().is_empty() && v.trim() != "0")
            .unwrap_or(false)
    })
}

/// Test-only fault injection for the GitHub API.
///
/// `TOVIEIT_NET_SIMULATE=403` makes every api.github.com call answer 403, and
/// `TOVIEIT_NET_SIMULATE=offline` makes it fail like a machine without network.
/// It exists only in debug builds, so a release binary can never fake a failure.
#[cfg(debug_assertions)]
pub fn simulate(url: &str) -> Option<Result<(u16, String), String>> {
    if !url.starts_with("https://api.github.com/") && !url.starts_with("https://github.com/") {
        return None;
    }
    let mode = std::env::var("TOVIEIT_NET_SIMULATE").ok()?;
    match mode.trim().to_ascii_lowercase().as_str() {
        "403" => Some(Ok((
            403,
            "{\"message\":\"API rate limit exceeded\"}".to_string(),
        ))),
        "offline" => Some(Err("Could not reach GitHub (offline or blocked).".to_string())),
        _ => None,
    }
}

#[cfg(not(debug_assertions))]
pub fn simulate(_url: &str) -> Option<Result<(u16, String), String>> {
    None
}

/// Writes one line for a finished request: the URL and the status or the error.
pub fn record(method: &str, url: &str, result: &Result<(u16, String), String>) {
    if !enabled() {
        return;
    }
    match result {
        Ok((status, body)) => eprintln!(
            "[net] {} {} -> {} ({} bytes)",
            method,
            url,
            status,
            body.len()
        ),
        Err(err) => eprintln!("[net] {} {} -> error: {}", method, url, err),
    }
}
