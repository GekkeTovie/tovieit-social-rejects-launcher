//! Problem reports that go from the launcher to GitHub Issues.
//!
//! The launcher never posts anything by itself. A report becomes a prefilled
//! `issues/new` link that the browser opens, and the user presses "Submit new
//! issue" on GitHub. The report form shows everything the report holds before
//! the link is made.
//!
//! No user name, no path that holds the user name, no account token and no
//! chat or profile content goes into the report.

use crate::i18n;
use crate::updater::CURRENT_VERSION;
use std::io::Write;
use std::path::{Path, PathBuf};

/// GitHub's "new issue" page for the launcher repository.
pub const ISSUES_NEW_URL: &str =
    "https://github.com/GekkeTovie/tovieit-social-rejects-launcher/issues/new";
/// The repository's issue list, shown as plain text when the browser fails.
pub const ISSUES_PAGE_URL: &str =
    "https://github.com/GekkeTovie/tovieit-social-rejects-launcher/issues";
/// Longest URL the report link may have, so no browser or server drops it.
pub const MAX_URL_LEN: usize = 8000;
/// Most lines of the launcher log that go into a report.
pub const LOG_TAIL_LINES: usize = 200;
/// Most characters the user can put in the "what went wrong" box.
pub const MAX_PROBLEM_CHARS: usize = 500;

const MAX_LOG_LINE_CHARS: usize = 300;
const LOG_ROTATE_BYTES: u64 = 128 * 1024;
const LOG_ROTATE_KEEP_LINES: usize = 150;

/// The line that says what a report leaves out. It is in the form and in the issue.
pub const NOT_INCLUDED_LINE: &str =
    "Not included: your user name, paths that contain it, account tokens, chat and profile content.";

/// Stable key for one prepared report. The form keeps the last key for a short
/// while so the same report cannot open twice by accident.
pub fn duplicate_key(rep: &PreparedReport) -> String {
    format!("{}\n{}", rep.title, rep.body)
}

/// One screen as the report lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayInfo {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub scale_percent: u32,
    pub hdr_on: bool,
    pub hdr_note: String,
}

impl DisplayInfo {
    pub fn summary(&self) -> String {
        let refresh = if self.refresh_hz > 0 {
            format!("{} Hz", self.refresh_hz)
        } else {
            "refresh unknown".to_string()
        };
        let scale = if self.scale_percent > 0 {
            format!("{}%", self.scale_percent)
        } else {
            "unknown".to_string()
        };
        format!(
            "{}: {}x{}, {}, scaling {}, {}",
            self.name, self.width, self.height, refresh, scale, self.hdr_note
        )
    }
}

/// Everything a report collects, before the user's own text is added.
#[derive(Debug, Clone)]
pub struct ReportData {
    pub version: String,
    pub build: String,
    pub os: String,
    pub language: String,
    pub colour_depth: String,
    pub gpu: Vec<String>,
    pub displays: Vec<DisplayInfo>,
    pub run_mode: String,
    pub hdr_now: String,
    /// Last lines of the launcher log, newest last.
    pub log: Vec<String>,
}

/// A report ready for the browser: title, body and the prefilled issue link.
#[derive(Debug, Clone)]
pub struct PreparedReport {
    pub title: String,
    pub body: String,
    /// Empty when even the system data alone does not fit under [`MAX_URL_LEN`].
    pub url: String,
    pub log_cut: bool,
    pub log_kept: usize,
}

impl PreparedReport {
    /// Title and body as plain text, for the Copy button.
    pub fn plain_text(&self) -> String {
        format!("{}\n\n{}", self.title, self.body)
    }
}

fn language_description() -> String {
    let code = i18n::current();
    let name = i18n::languages()
        .into_iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(&code))
        .map(|(_, n)| n)
        .unwrap_or_else(|| code.clone());
    format!("{} ({})", name, code)
}

impl ReportData {
    /// System facts only, no log lines.
    pub fn collect_system() -> Self {
        let displays = platform::displays();
        let hdr_count = displays.iter().filter(|d| d.hdr_on).count();
        let hdr_now = if displays.is_empty() {
            "unknown".to_string()
        } else if hdr_count == 0 {
            "off".to_string()
        } else if hdr_count == displays.len() {
            format!("on (all {} displays)", displays.len())
        } else {
            format!("on ({} of {} displays)", hdr_count, displays.len())
        };
        Self {
            version: CURRENT_VERSION.to_string(),
            build: format!(
                "{} {}, {}-bit build",
                std::env::consts::OS,
                std::env::consts::ARCH,
                usize::BITS
            ),
            os: platform::os_description(),
            language: language_description(),
            colour_depth: platform::colour_depth(),
            gpu: platform::gpu_adapters(),
            displays,
            run_mode: platform::run_mode(),
            hdr_now,
            log: Vec::new(),
        }
    }

    /// System facts plus the last [`LOG_TAIL_LINES`] lines of the launcher log.
    pub fn collect() -> Self {
        let mut data = Self::collect_system();
        data.log = read_log_tail(&log_path(), LOG_TAIL_LINES);
        data
    }
}

/// The lines of the system block, in the order the report shows them.
pub fn system_lines(data: &ReportData) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!("Launcher: {} ({})", data.version, data.build));
    lines.push(format!("Launcher language: {}", data.language));
    lines.push(format!("OS: {}", data.os));
    lines.push(format!("Desktop colour depth: {}", data.colour_depth));
    lines.push(format!("Run mode: {}", data.run_mode));
    lines.push(format!("HDR at this moment: {}", data.hdr_now));
    if data.gpu.is_empty() {
        lines.push("GPU: unknown".to_string());
    } else {
        for g in &data.gpu {
            lines.push(format!("GPU: {}", g));
        }
    }
    lines.push("Displays:".to_string());
    if data.displays.is_empty() {
        lines.push("- unknown".to_string());
    } else {
        for (i, d) in data.displays.iter().enumerate() {
            lines.push(format!("- Display {}: {}", i + 1, d.summary()));
        }
    }
    lines
}

/// The problem type shown in the issue title.
pub fn problem_kind(text: &str) -> &'static str {
    let t = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["hdr", "washed", "colour", "color", "too bright", "too dark", "overbright"]) {
        "HDR / colour"
    } else if has(&["fullscreen", "full screen", "full-screen", "borderless"]) {
        "Fullscreen"
    } else if has(&["black screen", "black", "blank", "flicker", "flickers"]) {
        "Black screen"
    } else if has(&["crash", "crashed", "closes", "closed itself", "freeze", "frozen"]) {
        "Crash"
    } else if has(&["lag", "stutter", "fps", "slow", "memory"]) {
        "Performance"
    } else if has(&["install", "update", "download", "modpack", "pack"]) {
        "Update"
    } else if has(&["launch", "start", "startup", "open", "opens"]) {
        "Launch"
    } else {
        "Problem"
    }
}

/// One line, no extra spaces, at most [`MAX_PROBLEM_CHARS`] characters.
pub fn clean_problem(raw: &str) -> String {
    let one_line: String = raw
        .chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .collect();
    let collapsed = one_line.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(MAX_PROBLEM_CHARS).collect()
}

fn build_title(version: &str, problem: &str) -> String {
    let kind = problem_kind(problem);
    let count = problem.chars().count();
    if count == 0 {
        return format!("{} {}: no description", version, kind);
    }
    let mut snippet: String = problem.chars().take(60).collect();
    if count > 60 {
        snippet = snippet.trim_end().to_string();
        snippet.push_str("...");
    }
    format!("{} {}: {}", version, kind, snippet)
}

/// The lines a report may contain from the launcher log, cleaned for GitHub.
fn clean_log_lines(data: &ReportData, names: &[String]) -> Vec<String> {
    let start = data.log.len().saturating_sub(LOG_TAIL_LINES);
    data.log[start..]
        .iter()
        .map(|line| redact_with(&sanitize_line(line), names))
        .collect()
}

/// True when [`sanitize_line`] shortens this line.
fn line_is_cut(raw: &str) -> bool {
    raw.replace('\t', "    ").chars().count() > MAX_LOG_LINE_CHARS
}

/// Removes credentials from one line of text.
fn redact_tokens(raw: &str) -> String {
    let mut out = raw.replace('\t', "    ");
    for needle in [
        "--accessToken ",
        "accessToken=",
        "accessToken:",
        "accessToken\": \"",
        "refreshToken=",
        "refreshToken:",
        "refreshToken\": \"",
        "token=",
        "token:",
        "session=",
        "session:",
        "Bearer ",
        "X-Dev-Code:",
    ] {
        let needle_lower = needle.to_ascii_lowercase();
        let mut from = 0usize;
        loop {
            let lower = out.to_ascii_lowercase();
            let Some(pos) = lower[from..].find(&needle_lower) else {
                break;
            };
            let mut start = from + pos + needle.len();
            while start < out.len() && out.as_bytes()[start].is_ascii_whitespace() {
                start += 1;
            }
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || c == '"' || c == ',' || c == '}' || c == '&')
                .map(|o| start + o)
                .unwrap_or(out.len());
            if end > start {
                out.replace_range(start..end, "[REDACTED]");
                from = start + "[REDACTED]".len();
            } else {
                from = start;
            }
        }
    }
    out
}

/// Removes credentials and very long content from one log line.
pub fn sanitize_line(raw: &str) -> String {
    let out = redact_tokens(raw);
    let chars: Vec<char> = out.chars().collect();
    if chars.len() > MAX_LOG_LINE_CHARS {
        let mut cut: String = chars[..MAX_LOG_LINE_CHARS].iter().collect();
        cut.push_str(" ... [line cut]");
        cut
    } else {
        out
    }
}

fn build_body(
    data: &ReportData,
    problem: &str,
    log_lines: &[String],
    kept: usize,
    include_logs: bool,
    trimmed: bool,
) -> String {
    let total = log_lines.len();
    let shortened = include_logs && (kept < total || trimmed);
    let mut out = String::new();
    out.push_str("### What went wrong\n\n");
    out.push_str(problem);
    out.push_str("\n\n### Not included\n\n");
    out.push_str(NOT_INCLUDED_LINE);
    out.push_str("\n\n### Collected data\n\n");
    if shortened {
        if kept < total {
            out.push_str(&format!(
                "_The launcher log was shortened to the last {} of {} lines so the link stays under {} characters._\n\n",
                kept, total, MAX_URL_LEN
            ));
            if trimmed {
                out.push_str(&format!(
                    "_Lines longer than {} characters were cut._\n\n",
                    MAX_LOG_LINE_CHARS
                ));
            }
        } else {
            out.push_str(&format!(
                "_The launcher log was shortened: lines longer than {} characters were cut._\n\n",
                MAX_LOG_LINE_CHARS
            ));
        }
    }
    out.push_str(
        "<details>\n<summary>Launcher, system, displays, GPU and launcher log</summary>\n\n```text\n",
    );
    for line in system_lines(data) {
        out.push_str(&line);
        out.push('\n');
    }
    if include_logs {
        if shortened {
            out.push_str(&format!(
                "Log (shortened to the last {} of {} lines):\n",
                kept, total
            ));
        } else {
            out.push_str(&format!("Log (last {} of {} lines):\n", kept, total));
        }
        for line in &log_lines[total - kept..] {
            out.push_str(line);
            out.push('\n');
        }
    } else {
        out.push_str("Log: not included (the checkbox was left off).\n");
    }
    out.push_str("```\n</details>\n");
    out
}

/// Turns the Markdown issue body into plain readable text for the form preview.
///
/// The body sent to GitHub keeps its Markdown; only the preview on screen is
/// cleaned: headings lose their `#`, HTML tags such as `<details>` and
/// `<summary>` are removed, code fences and emphasis markers are dropped, and
/// links show their label.
pub fn readable_preview(body: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for raw in body.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("```") {
            continue;
        }
        if trimmed.starts_with("<details") || trimmed.starts_with("</details") {
            continue;
        }
        let line = if let Some(rest) = trimmed.strip_prefix('<') {
            match rest.find('>') {
                Some(end) => strip_tags(&rest[end + 1..]),
                None => strip_tags(trimmed),
            }
        } else if trimmed.starts_with('#') {
            trimmed.trim_start_matches('#').trim().to_string()
        } else {
            strip_tags(trimmed)
        };
        let mut cleaned = clean_markdown(&line);
        if cleaned.starts_with('_') && cleaned.ends_with('_') && cleaned.len() > 2 {
            cleaned = cleaned[1..cleaned.len() - 1].to_string();
        }
        if cleaned.is_empty() && !lines.is_empty() && lines.last().map(|l| l.is_empty()).unwrap_or(false) {
            continue;
        }
        lines.push(cleaned);
    }
    while lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        lines.pop();
    }
    lines.join("\n")
}

fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for ch in text.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn clean_markdown(text: &str) -> String {
    let mut out = text.replace("**", "").replace("__", "").replace('`', "");
    while let Some(open) = out.find('[') {
        let Some(mid) = out[open..].find("](").map(|i| open + i) else {
            break;
        };
        let Some(close) = out[mid + 2..].find(')').map(|i| mid + 2 + i) else {
            break;
        };
        let label = out[open + 1..mid].to_string();
        out.replace_range(open..=close, &label);
    }
    out.trim().to_string()
}

/// Percent-encodes one URL query value.
fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for &b in text.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{:02X}", b));
            }
        }
    }
    out
}

/// The prefilled GitHub "new issue" link.
pub fn build_url(title: &str, body: &str) -> String {
    format!(
        "{}?title={}&body={}",
        ISSUES_NEW_URL,
        encode_component(title),
        encode_component(body)
    )
}

/// The names of the user on this machine, longest first.
///
/// The user name and the last folder of the home folder cover Windows
/// (`USERNAME`, `USERPROFILE`) and Linux/macOS (`USER`, `LOGNAME`, `HOME`).
pub fn user_names() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut push = |value: String| {
        let value = value.trim().to_string();
        if value.len() >= 2 {
            names.push(value);
        }
    };
    for key in ["USERNAME", "USER", "LOGNAME"] {
        if let Ok(value) = std::env::var(key) {
            push(value);
        }
    }
    for key in ["USERPROFILE", "HOME"] {
        if let Ok(value) = std::env::var(key) {
            if let Some(name) = Path::new(value.trim()).file_name().and_then(|n| n.to_str()) {
                push(name.to_string());
            }
        }
    }
    names.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

/// Replaces every mention of the user names on this machine with `[user]`.
pub fn redact(text: &str) -> String {
    redact_with(text, &user_names())
}

/// Replaces every mention of `names` in `text` with `[user]`, ignoring case.
pub fn redact_with(text: &str, names: &[String]) -> String {
    let mut out = text.to_string();
    for name in names {
        let name = name.trim();
        if name.len() < 2 {
            continue;
        }
        out = replace_ci(&out, name, "[user]");
    }
    out
}

fn replace_ci(hay: &str, needle: &str, replacement: &str) -> String {
    let hb = hay.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() {
        return hay.to_string();
    }
    let mut out = String::with_capacity(hay.len());
    let mut i = 0usize;
    let mut last = 0usize;
    while i + nb.len() <= hb.len() {
        if hb[i..i + nb.len()].eq_ignore_ascii_case(nb)
            && hay.is_char_boundary(i)
            && hay.is_char_boundary(i + nb.len())
        {
            out.push_str(&hay[last..i]);
            out.push_str(replacement);
            i += nb.len();
            last = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&hay[last..]);
    out
}

/// Makes the issue title, body and link. Cuts the log, never the system data,
/// when the link would reach [`MAX_URL_LEN`].
pub fn prepare(data: &ReportData, problem_raw: &str, include_logs: bool) -> PreparedReport {
    prepare_with_names(data, problem_raw, include_logs, &user_names())
}

/// [`prepare`] with the user names given, so a test can use its own names.
pub fn prepare_with_names(
    data: &ReportData,
    problem_raw: &str,
    include_logs: bool,
    names: &[String],
) -> PreparedReport {
    let problem = redact_with(&redact_tokens(&clean_problem(problem_raw)), names);
    let title = redact_with(&build_title(&data.version, &problem), names);
    let log_lines: Vec<String> = if include_logs {
        clean_log_lines(data, names)
    } else {
        Vec::new()
    };
    let total = log_lines.len();
    let trimmed = include_logs && data.log.iter().any(|line| line_is_cut(line));

    let full_body = redact_with(
        &build_body(data, &problem, &log_lines, total, include_logs, trimmed),
        names,
    );
    let full_url = build_url(&title, &full_body);
    if full_url.len() < MAX_URL_LEN {
        return PreparedReport {
            title,
            body: full_body,
            url: full_url,
            log_cut: trimmed,
            log_kept: total,
        };
    }

    // Too long: keep as many of the last log lines as fit. The system block
    // stays whole and the body says the log was shortened.
    let mut lo = 0usize;
    let mut hi = total;
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let body = redact_with(
            &build_body(data, &problem, &log_lines, mid, include_logs, trimmed),
            names,
        );
        if build_url(&title, &body).len() < MAX_URL_LEN {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let body = redact_with(
        &build_body(data, &problem, &log_lines, lo, include_logs, trimmed),
        names,
    );
    let url = build_url(&title, &body);
    if url.len() < MAX_URL_LEN {
        PreparedReport {
            title,
            body,
            url,
            log_cut: lo < total || trimmed,
            log_kept: lo,
        }
    } else {
        // Not even the system data fits (a very long problem text, for example).
        PreparedReport {
            title,
            body,
            url: String::new(),
            log_cut: true,
            log_kept: 0,
        }
    }
}

// ============================================================================
// Launcher session log
// ============================================================================

/// `launcher.log` in the launcher data folder.
pub fn log_path() -> PathBuf {
    crate::paths::data_dir().join("launcher.log")
}

/// The last `max_lines` non-empty lines of a text.
pub fn tail_lines(text: &str, max_lines: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].iter().map(|l| l.to_string()).collect()
}

/// The last `max_lines` lines of the log file, or none when there is no file.
pub fn read_log_tail(path: &Path, max_lines: usize) -> Vec<String> {
    match std::fs::read_to_string(path) {
        Ok(raw) => tail_lines(&raw, max_lines),
        Err(_) => Vec::new(),
    }
}

/// Appends lines to `launcher.log`, with the user name taken out. The file is
/// cut back to its last lines when it grows past 128 KB.
pub fn append_log(lines: &[String]) {
    let path = log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > LOG_ROTATE_BYTES {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                let kept = tail_lines(&raw, LOG_ROTATE_KEEP_LINES).join("\n");
                let _ = std::fs::write(&path, format!("{}\n", kept));
            }
        }
    }
    let names = user_names();
    let mut block = String::new();
    for line in lines {
        block.push_str(&redact_with(line, &names));
        block.push('\n');
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = file.write_all(block.as_bytes());
    }
}

/// One line with a UTC timestamp, e.g. `2026-12-14 12:34:56 UTC report: form opened`.
pub fn log_event(line: &str) -> String {
    let entry = format!("{} {}", utc_now_string(), redact(line));
    append_log(std::slice::from_ref(&entry));
    entry
}

/// Writes the start of a session to the log: version, run mode, displays, GPU.
pub fn log_session_start(data: &ReportData) {
    let names = user_names();
    let mut lines = Vec::new();
    lines.push(format!(
        "=== session {} | launcher {} | {} ===",
        utc_now_string(),
        data.version,
        data.language
    ));
    lines.push(redact_with(
        &format!(
            "run mode: {} | HDR at this moment: {}",
            data.run_mode, data.hdr_now
        ),
        &names,
    ));
    lines.push(format!("OS: {}", data.os));
    lines.push(format!("colour depth: {}", data.colour_depth));
    for g in &data.gpu {
        lines.push(format!("GPU: {}", g));
    }
    for d in &data.displays {
        lines.push(format!("display: {}", d.summary()));
    }
    append_log(&lines);
}

fn utc_now_string() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_utc(secs)
}

/// Formats Unix seconds as `YYYY-MM-DD HH:MM:SS UTC`.
pub fn format_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        year, month, d, h, m, s
    )
}

// ============================================================================
// System facts
// ============================================================================

#[cfg(windows)]
mod platform {
    use super::DisplayInfo;
    use windows_sys::Win32::Devices::Display::*;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::Registry::*;
    use windows_sys::Win32::UI::HiDpi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    const REG_DWORD: u32 = 4;
    const REGMORE: u32 = 234;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn from_wide(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    unsafe fn reg_open(path: &str) -> Option<HKEY> {
        let p = wide(path);
        let mut key: HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            p.as_ptr(),
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &mut key,
        );
        if status == ERROR_SUCCESS && !key.is_null() {
            Some(key)
        } else {
            None
        }
    }

    unsafe fn reg_string(key: HKEY, name: &str) -> Option<String> {
        let n = wide(name);
        let mut ty = 0u32;
        let mut size = 0u32;
        let mut status = RegQueryValueExW(
            key,
            n.as_ptr(),
            std::ptr::null(),
            &mut ty,
            std::ptr::null_mut(),
            &mut size,
        );
        if status == REGMORE && size > 0 {
            // A string larger than the first probe: read it into a buffer.
        } else if status != ERROR_SUCCESS || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize + 2];
        status = RegQueryValueExW(
            key,
            n.as_ptr(),
            std::ptr::null(),
            &mut ty,
            buf.as_mut_ptr(),
            &mut size,
        );
        if status != ERROR_SUCCESS {
            return None;
        }
        if ty == REG_SZ || ty == REG_EXPAND_SZ {
            let units = size as usize / 2;
            let ptr = buf.as_ptr() as *const u16;
            let slice = std::slice::from_raw_parts(ptr, units);
            let text = from_wide(slice).trim().to_string();
            if text.is_empty() {
                None
            } else {
                Some(text)
            }
        } else if ty == REG_DWORD && size >= 4 {
            let value = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
            Some(value.to_string())
        } else {
            None
        }
    }

    unsafe fn reg_read(path: &str, name: &str) -> Option<String> {
        let key = reg_open(path)?;
        let value = reg_string(key, name);
        RegCloseKey(key);
        value
    }

    /// e.g. `Windows 11 Pro 25H2, build 26200.7296`.
    pub fn os_description() -> String {
        let base = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let (product, display, build, ubr) = unsafe {
            (
                reg_read(base, "ProductName").unwrap_or_default(),
                reg_read(base, "DisplayVersion").unwrap_or_default(),
                reg_read(base, "CurrentBuild")
                    .or_else(|| reg_read(base, "CurrentBuildNumber"))
                    .unwrap_or_default(),
                reg_read(base, "UBR").unwrap_or_default(),
            )
        };
        if product.is_empty() {
            return format!("Windows ({})", std::env::consts::ARCH);
        }
        // Windows 11 still reports "Windows 10" as ProductName before 24H2.
        let build_num: u32 = build.parse().unwrap_or(0);
        let name = if build_num >= 22000 {
            product.replace("Windows 10", "Windows 11")
        } else {
            product
        };
        let mut out = name;
        if !display.is_empty() {
            out.push(' ');
            out.push_str(&display);
        }
        if !build.is_empty() {
            out.push_str(&format!(", build {}", build));
            if !ubr.is_empty() {
                out.push('.');
                out.push_str(&ubr);
            }
        }
        out
    }

    /// Name and driver version of each display adapter from the display class key.
    pub fn gpu_adapters() -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let base = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
            let Some(root) = reg_open(base) else {
                return out;
            };
            let mut index = 0u32;
            loop {
                let mut name = [0u16; 256];
                let mut len = name.len() as u32;
                let status = RegEnumKeyExW(
                    root,
                    index,
                    name.as_mut_ptr(),
                    &mut len,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if status != ERROR_SUCCESS {
                    break;
                }
                index += 1;
                let sub = from_wide(&name[..len as usize]);
                if sub.is_empty() || !sub.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let path = format!(r"{}\{}", base, sub);
                let Some(key) = reg_open(&path) else {
                    continue;
                };
                let desc = reg_string(key, "DriverDesc").unwrap_or_default();
                let version = reg_string(key, "DriverVersion").unwrap_or_default();
                RegCloseKey(key);
                if desc.is_empty() || desc.to_lowercase().contains("microsoft basic") {
                    continue;
                }
                if version.is_empty() {
                    out.push(desc);
                } else {
                    out.push(format!("{} (driver {})", desc, version));
                }
                if out.len() >= 4 {
                    break;
                }
            }
            RegCloseKey(root);
        }
        out
    }

    pub fn colour_depth() -> String {
        unsafe {
            let dc = GetDC(std::ptr::null_mut());
            if dc.is_null() {
                return "unknown".to_string();
            }
            let bits = GetDeviceCaps(dc, BITSPIXEL as i32);
            ReleaseDC(std::ptr::null_mut(), dc);
            if bits > 0 {
                format!("{}-bit", bits)
            } else {
                "unknown".to_string()
            }
        }
    }

    /// Labels the window from its native frame and rectangles.
    ///
    /// A native maximized window keeps its caption and maximize box, so it is
    /// still a normal desktop window. Only a captionless window that covers the
    /// whole client area of a monitor is reported as borderless fullscreen; the
    /// launcher itself has no such mode, but a window manager or tool could set
    /// one.
    fn run_mode_label(
        zoomed: bool,
        covers: bool,
        has_caption: bool,
        cw: i32,
        ch: i32,
        mw: i32,
        mh: i32,
    ) -> String {
        if zoomed {
            return format!("Maximized ({}x{} client area)", cw, ch);
        }
        if covers && !has_caption && cw == mw && ch == mh {
            return format!("Borderless fullscreen ({}x{})", cw, ch);
        }
        format!("Windowed ({}x{} client area)", cw, ch)
    }

    /// How the launcher window is shown right now. The launcher uses the native
    /// framed window and has no fullscreen mode; "Maximized" is a normal
    /// maximized window with its caption and taskbar, not a fullscreen window.
    pub fn run_mode() -> String {
        let hwnd = crate::find_miniquad_hwnd();
        if hwnd.is_null() {
            return "Windowed".to_string();
        }
        unsafe {
            let mut client: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut client);
            let cw = client.right - client.left;
            let ch = client.bottom - client.top;
            let mut win: RECT = std::mem::zeroed();
            GetWindowRect(hwnd, &mut win);
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let has_monitor = GetMonitorInfoW(monitor, &mut info) != 0;
            let covers = has_monitor
                && win.left <= info.rcMonitor.left
                && win.top <= info.rcMonitor.top
                && win.right >= info.rcMonitor.right
                && win.bottom >= info.rcMonitor.bottom;
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            let has_caption = (style & WS_CAPTION) == WS_CAPTION;
            let mw = info.rcMonitor.right - info.rcMonitor.left;
            let mh = info.rcMonitor.bottom - info.rcMonitor.top;
            run_mode_label(
                IsZoomed(hwnd) != 0,
                covers,
                has_caption,
                cw,
                ch,
                mw,
                mh,
            )
        }
    }

    #[cfg(test)]
    mod hdr_tests {
        use super::modern_hdr_note;

        #[test]
        fn hdr_note_follows_the_active_advanced_color_mode() {
            assert_eq!(modern_hdr_note(true, 2, 10), (true, "HDR on (10-bit)".to_string()));
            assert_eq!(modern_hdr_note(true, 2, 0), (true, "HDR on".to_string()));
            assert_eq!(
                modern_hdr_note(true, 1, 8),
                (false, "HDR off (wide colour on)".to_string())
            );
            assert_eq!(modern_hdr_note(true, 0, 8), (false, "HDR off".to_string()));
            assert_eq!(
                modern_hdr_note(false, 0, 8),
                (false, "HDR not supported".to_string())
            );
        }
    }

    #[cfg(test)]
    mod run_mode_tests {
        use super::run_mode_label;

        #[test]
        fn native_windowed_and_maximized_are_not_fullscreen() {
            assert_eq!(
                run_mode_label(false, false, true, 1280, 760, 3440, 1440),
                "Windowed (1280x760 client area)"
            );
            assert_eq!(
                run_mode_label(true, true, true, 3440, 1392, 3440, 1440),
                "Maximized (3440x1392 client area)"
            );
            assert_eq!(
                run_mode_label(false, true, true, 3440, 1440, 3440, 1440),
                "Windowed (3440x1440 client area)"
            );
        }

        #[test]
        fn a_captionless_monitor_sized_window_is_still_called_borderless() {
            assert_eq!(
                run_mode_label(false, true, false, 3440, 1440, 3440, 1440),
                "Borderless fullscreen (3440x1440)"
            );
        }
    }

    unsafe fn from_wide_until_zero(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len]).trim().to_string()
    }

    unsafe fn target_name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<String> {
        let mut info: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
        info.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        info.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
        info.header.adapterId = path.targetInfo.adapterId;
        info.header.id = path.targetInfo.id;
        if DisplayConfigGetDeviceInfo(&mut info.header) == 0 {
            let name = from_wide_until_zero(&info.monitorFriendlyDeviceName);
            if !name.is_empty() {
                return Some(name);
            }
        }
        None
    }

    /// `DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2` (Windows 11 24H2+).
    const GET_ADVANCED_COLOR_INFO_2: i32 = 15;
    const ADVANCED_COLOR_MODE_WCG: u32 = 1;
    const ADVANCED_COLOR_MODE_HDR: u32 = 2;

    #[repr(C)]
    struct AdvancedColorInfo2 {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        value: u32,
        color_encoding: u32,
        bits_per_color_channel: u32,
        active_color_mode: u32,
    }

    /// HDR state from the modern query: active mode 2 is HDR, 1 is wide colour.
    fn modern_hdr_note(supported: bool, active_mode: u32, bits: u32) -> (bool, String) {
        let hdr_on = active_mode == ADVANCED_COLOR_MODE_HDR;
        let note = if hdr_on {
            if bits > 0 {
                format!("HDR on ({}-bit)", bits)
            } else {
                "HDR on".to_string()
            }
        } else if active_mode == ADVANCED_COLOR_MODE_WCG {
            "HDR off (wide colour on)".to_string()
        } else if supported {
            "HDR off".to_string()
        } else {
            "HDR not supported".to_string()
        };
        (hdr_on, note)
    }

    /// `(HDR on, note)` for one active display path.
    ///
    /// The modern query (Windows 11 24H2+) reports the active advanced-colour
    /// mode directly, also while HDR is on and Windows reports plain RGB at
    /// 8-bit in the old fields. The legacy query is only a fallback for older
    /// Windows versions; there bit 1 = enabled and encoding != RGB means HDR.
    unsafe fn advanced_color(path: &DISPLAYCONFIG_PATH_INFO) -> (bool, String) {
        let mut modern: AdvancedColorInfo2 = std::mem::zeroed();
        modern.header.r#type = GET_ADVANCED_COLOR_INFO_2 as _;
        modern.header.size = std::mem::size_of::<AdvancedColorInfo2>() as u32;
        modern.header.adapterId = path.targetInfo.adapterId;
        modern.header.id = path.targetInfo.id;
        if DisplayConfigGetDeviceInfo(&mut modern.header) == 0 {
            let supported = modern.value & (1 << 4) != 0;
            return modern_hdr_note(supported, modern.active_color_mode, modern.bits_per_color_channel);
        }

        let mut info: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = std::mem::zeroed();
        info.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        info.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        info.header.adapterId = path.targetInfo.adapterId;
        info.header.id = path.targetInfo.id;
        if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
            return (false, "HDR state unknown".to_string());
        }
        let value = info.Anonymous.value;
        let supported = value & 1 != 0;
        let enabled = value & 2 != 0;
        let wide = value & 4 != 0;
        let bits = info.bitsPerColorChannel;
        let hdr_on = enabled && info.colorEncoding != 0;
        let note = if hdr_on {
            if bits > 0 {
                format!("HDR on ({}-bit)", bits)
            } else {
                "HDR on".to_string()
            }
        } else if enabled && wide {
            "HDR off (wide colour on)".to_string()
        } else if enabled {
            "HDR off (advanced colour on)".to_string()
        } else if supported {
            "HDR off".to_string()
        } else {
            "HDR not supported".to_string()
        };
        (hdr_on, note)
    }

    unsafe fn preferred_mode(path: &DISPLAYCONFIG_PATH_INFO) -> Option<(u32, u32)> {
        let mut info: DISPLAYCONFIG_TARGET_PREFERRED_MODE = std::mem::zeroed();
        info.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE;
        info.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_PREFERRED_MODE>() as u32;
        info.header.adapterId = path.targetInfo.adapterId;
        info.header.id = path.targetInfo.id;
        if DisplayConfigGetDeviceInfo(&mut info.header) == 0 && info.width > 0 && info.height > 0 {
            Some((info.width, info.height))
        } else {
            None
        }
    }

    unsafe extern "system" fn monitor_cb(
        monitor: HMONITOR,
        _dc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = &mut *(data as *mut Vec<(HMONITOR, RECT)>);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            list.push((monitor, info.rcMonitor));
        }
        1
    }

    unsafe fn monitors() -> Vec<(HMONITOR, RECT)> {
        let mut list: Vec<(HMONITOR, RECT)> = Vec::new();
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(monitor_cb),
            &mut list as *mut _ as LPARAM,
        );
        list
    }

    fn fallback_display() -> Vec<DisplayInfo> {
        unsafe {
            let w = GetSystemMetrics(SM_CXSCREEN) as u32;
            let h = GetSystemMetrics(SM_CYSCREEN) as u32;
            if w == 0 || h == 0 {
                return Vec::new();
            }
            vec![DisplayInfo {
                name: "Primary display".to_string(),
                width: w,
                height: h,
                refresh_hz: 0,
                scale_percent: 0,
                hdr_on: false,
                hdr_note: "HDR state unknown".to_string(),
            }]
        }
    }

    /// Every active screen: resolution, refresh rate, scaling, HDR and colour bits.
    pub fn displays() -> Vec<DisplayInfo> {
        let mut out = Vec::new();
        unsafe {
            let mut path_count = 0u32;
            let mut mode_count = 0u32;
            if GetDisplayConfigBufferSizes(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                &mut mode_count,
            ) != ERROR_SUCCESS
                || path_count == 0
            {
                return fallback_display();
            }
            let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> =
                vec![std::mem::zeroed(); path_count as usize];
            let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> =
                vec![std::mem::zeroed(); mode_count as usize];
            if QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            ) != ERROR_SUCCESS
            {
                return fallback_display();
            }
            paths.truncate(path_count as usize);
            let mode_total = mode_count as usize;
            let monitor_list = monitors();
            for (i, path) in paths.iter().enumerate() {
                let name = target_name(path).unwrap_or_else(|| format!("Display {}", i + 1));
                let (hdr_on, hdr_note) = advanced_color(path);
                let source_idx = (path.sourceInfo.Anonymous.modeInfoIdx & 0xffff) as usize;
                let (mut width, mut height, mut pos_x, mut pos_y) = (0u32, 0u32, 0i32, 0i32);
                if source_idx < mode_total
                    && modes[source_idx].infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE
                {
                    let source = modes[source_idx].Anonymous.sourceMode;
                    width = source.width;
                    height = source.height;
                    pos_x = source.position.x;
                    pos_y = source.position.y;
                }
                if width == 0 || height == 0 {
                    if let Some((w, h)) = preferred_mode(path) {
                        width = w;
                        height = h;
                    }
                }
                let rate = path.targetInfo.refreshRate;
                let refresh_hz = if rate.Denominator > 0 {
                    ((rate.Numerator as f64) / (rate.Denominator as f64)).round() as u32
                } else {
                    0
                };
                let mut scale_percent = 0u32;
                for (monitor, rect) in &monitor_list {
                    if pos_x >= rect.left
                        && pos_x < rect.right
                        && pos_y >= rect.top
                        && pos_y < rect.bottom
                    {
                        let (mut dx, mut dy) = (0u32, 0u32);
                        if GetDpiForMonitor(*monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) >= 0
                            && dx > 0
                        {
                            scale_percent = ((dx as f64) * 100.0 / 96.0).round() as u32;
                        }
                        break;
                    }
                }
                out.push(DisplayInfo {
                    name,
                    width,
                    height,
                    refresh_hz,
                    scale_percent,
                    hdr_on,
                    hdr_note,
                });
            }
        }
        if out.is_empty() {
            fallback_display()
        } else {
            out
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::DisplayInfo;

    pub fn os_description() -> String {
        let mut pretty = None;
        if let Ok(text) = std::fs::read_to_string("/etc/os-release") {
            for line in text.lines() {
                if let Some(value) = line.strip_prefix("PRETTY_NAME=") {
                    pretty = Some(value.trim_matches('"').to_string());
                }
            }
        }
        let base = pretty.unwrap_or_else(|| std::env::consts::OS.to_string());
        format!("{} ({})", base, std::env::consts::ARCH)
    }

    pub fn gpu_adapters() -> Vec<String> {
        Vec::new()
    }

    pub fn displays() -> Vec<DisplayInfo> {
        Vec::new()
    }

    pub fn colour_depth() -> String {
        "unknown".to_string()
    }

    pub fn run_mode() -> String {
        "Windowed".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_data() -> ReportData {
        ReportData {
            version: "0.6.14".into(),
            build: "windows x86_64, 64-bit build".into(),
            os: "Windows 11 Pro 25H2, build 26200.7296".into(),
            language: "English (en)".into(),
            colour_depth: "32-bit".into(),
            gpu: vec!["NVIDIA GeForce RTX 4070 (driver 32.0.15.6094)".into()],
            displays: vec![
                DisplayInfo {
                    name: "Dell AW3423DW".into(),
                    width: 3440,
                    height: 1440,
                    refresh_hz: 165,
                    scale_percent: 100,
                    hdr_on: true,
                    hdr_note: "HDR on (10-bit)".into(),
                },
                DisplayInfo {
                    name: "LG ULTRAWIDE".into(),
                    width: 2560,
                    height: 1080,
                    refresh_hz: 60,
                    scale_percent: 125,
                    hdr_on: false,
                    hdr_note: "HDR off".into(),
                },
            ],
            run_mode: "Windowed (1280x760 client area)".into(),
            hdr_now: "on (1 of 2 displays)".into(),
            log: vec!["launcher started".into(), "pack sync ok".into()],
        }
    }

    #[test]
    fn a_token_in_the_problem_text_is_redacted() {
        let data = sample_data();
        let rep = prepare_with_names(
            &data,
            "login failed Token: abc123secret and bearer xyz789",
            false,
            &[],
        );
        assert!(!rep.title.contains("abc123secret"));
        assert!(!rep.body.contains("abc123secret"));
        assert!(!rep.body.contains("xyz789"));
        assert!(!rep.url.contains("abc123secret"));
        assert!(rep.body.contains("[REDACTED]"));
    }

    #[test]
    fn the_report_holds_the_version_hdr_state_and_gpu_line() {
        let data = sample_data();
        let rep = prepare_with_names(
            &data,
            "HDR colours look washed out in fullscreen",
            true,
            &[],
        );
        assert!(rep.body.contains("Launcher: 0.6.14"), "{}", rep.body);
        assert!(rep.body.contains("Launcher language: English (en)"));
        assert!(
            rep.body.contains("OS: Windows 11 Pro 25H2, build 26200.7296"),
            "{}",
            rep.body
        );
        assert!(rep.body.contains("Run mode: Windowed (1280x760 client area)"));
        assert!(rep.body.contains("Desktop colour depth: 32-bit"));
        assert!(
            rep.body.contains("HDR at this moment: on (1 of 2 displays)"),
            "{}",
            rep.body
        );
        assert!(rep
            .body
            .contains("- Display 1: Dell AW3423DW: 3440x1440, 165 Hz, scaling 100%, HDR on (10-bit)"));
        assert!(rep
            .body
            .contains("- Display 2: LG ULTRAWIDE: 2560x1080, 60 Hz, scaling 125%, HDR off"));
        assert!(rep
            .body
            .contains("GPU: NVIDIA GeForce RTX 4070 (driver 32.0.15.6094)"));
        assert!(rep.body.contains("HDR colours look washed out in fullscreen"));
        assert!(rep.body.contains(NOT_INCLUDED_LINE));
        // The collected data sits in a collapsed code block.
        assert!(rep.body.contains("<details>"));
        assert!(rep.body.contains("```text"));
        assert!(rep.title.starts_with("0.6.14 HDR / colour:"), "{}", rep.title);
        assert!(rep.url.starts_with(ISSUES_NEW_URL));
        assert!(rep.url.len() < MAX_URL_LEN);
        assert!(!rep.log_cut);
        assert_eq!(rep.log_kept, 2);
        assert!(rep.body.contains("launcher started"));
    }

    #[test]
    fn no_user_name_or_path_with_the_user_name_goes_out() {
        let names = vec!["Merlijn".to_string()];
        let mut data = sample_data();
        data.log = vec![
            r"opened C:\Users\merlijn\AppData\Local\TovieITSocialRejectsLauncher\launcher.log"
                .to_string(),
            r"profile at C:\Users\Merlijn\AppData\Roaming\PrismLauncher\instances\StillBell"
                .to_string(),
            "login ok for merlijn".to_string(),
            "no name here".to_string(),
        ];
        let problem = r"My name is merlijn and C:\Users\merlijn\Desktop broke";
        let rep = prepare_with_names(&data, problem, true, &names);
        let all = format!("{}\n{}\n{}", rep.title, rep.body, rep.url);
        assert!(
            !all.to_lowercase().contains("merlijn"),
            "user name leaked: {all}"
        );
        assert!(rep.body.contains(r"C:\Users\[user]\Desktop"), "{}", rep.body);
        assert!(
            rep.body
                .contains(r"C:\Users\[user]\AppData\Local\TovieITSocialRejectsLauncher"),
            "{}",
            rep.body
        );
        assert!(rep.title.contains("[user]"));
        // Accounts and tokens are gone too.
        let mut d2 = sample_data();
        d2.log = vec![
            "token=abc123secret done".to_string(),
            "Authorization: Bearer eyJhbGciOiJSUzI1NiJ9.payload.sig".to_string(),
            "refreshToken=supersecretrefresh".to_string(),
        ];
        let rep2 = prepare_with_names(&d2, "Crash on start", true, &[]);
        assert!(!rep2.body.contains("abc123secret"), "{}", rep2.body);
        assert!(!rep2.body.contains("eyJhbGciOiJSUzI1NiJ9"), "{}", rep2.body);
        assert!(!rep2.body.contains("supersecretrefresh"), "{}", rep2.body);
    }

    #[test]
    fn the_readable_preview_drops_markdown_syntax_but_keeps_the_words() {
        let body = "### What went wrong\n\nHDR — café knippert\n\n<details>\n<summary>Launcher, system and log</summary>\n\n```text\nLog (last 1 of 1 lines):\nlauncher 0.6.21\n```\n</details>\n";
        let preview = readable_preview(body);
        assert!(preview.contains("What went wrong"));
        assert!(!preview.contains("###"));
        assert!(!preview.contains("<details>"));
        assert!(!preview.contains("<summary>"));
        assert!(!preview.contains("```"));
        assert!(preview.contains("HDR — café knippert"));
        assert!(preview.contains("Launcher, system and log"));
        assert!(preview.contains("Log (last 1 of 1 lines):"));
        assert!(preview.contains("launcher 0.6.21"));
    }

    #[test]
    fn the_real_user_name_from_the_environment_is_redacted() {
        let names = user_names();
        assert!(!names.is_empty(), "the environment gives a user name");
        let name = &names[0];
        let text = format!(r"C:\Users\{}\Documents\launcher.log", name);
        let red = redact(&text);
        assert!(
            !red.to_lowercase().contains(&name.to_lowercase()),
            "{red} still holds {name}"
        );
        assert!(red.contains("[user]"), "{red}");
    }

    #[test]
    fn a_very_long_log_is_cut_so_the_url_stays_under_8000_characters() {
        let mut data = sample_data();
        data.log = (0..200)
            .map(|i| format!("line {:03} {}", i, "x".repeat(180)))
            .collect();
        let rep = prepare_with_names(&data, "Fullscreen turns black when HDR is on", true, &[]);
        assert!(rep.log_cut, "the log must be cut");
        assert!(rep.log_kept < 200, "kept {}", rep.log_kept);
        assert!(
            rep.url.len() < MAX_URL_LEN,
            "URL is {} characters",
            rep.url.len()
        );
        assert!(rep.body.contains("shortened"), "{}", rep.body);
        // The system data stays whole: only the log was cut.
        assert!(rep.body.contains("Launcher: 0.6.14"));
        assert!(rep.body.contains("HDR at this moment: on (1 of 2 displays)"));
        assert!(rep.body.contains("GPU: NVIDIA GeForce RTX 4070 (driver 32.0.15.6094)"));
        assert!(rep.body.contains("- Display 2: LG ULTRAWIDE: 2560x1080, 60 Hz, scaling 125%, HDR off"));
        assert!(rep.url.contains("GPU%3A%20NVIDIA%20GeForce%20RTX%204070"));
        assert!(rep.title.starts_with("0.6.14 HDR / colour:"), "{}", rep.title);
    }

    #[test]
    fn a_single_huge_log_line_is_cut_too() {
        let mut data = sample_data();
        data.log = vec!["y".repeat(60_000)];
        let rep = prepare_with_names(&data, "Crash when opening Settings", true, &[]);
        assert!(rep.url.len() < MAX_URL_LEN, "URL is {} characters", rep.url.len());
        assert!(rep.log_cut);
        assert!(rep.body.contains("shortened"), "{}", rep.body);
        assert!(rep.body.contains("line cut"));
        assert!(rep.body.contains("Launcher: 0.6.14"));
    }

    #[test]
    fn without_the_checkbox_no_log_lines_go_out() {
        let mut data = sample_data();
        data.log = vec!["secret profile content".to_string()];
        let rep = prepare_with_names(&data, "Settings page is slow", false, &[]);
        assert!(!rep.body.contains("secret profile content"));
        assert!(rep.body.contains("Log: not included"));
        assert!(!rep.log_cut);
        assert!(rep.url.len() < MAX_URL_LEN);
    }

    #[test]
    fn the_title_names_the_problem_type_and_version() {
        assert_eq!(problem_kind("HDR looks washed out"), "HDR / colour");
        assert_eq!(problem_kind("Borderless fullscreen is offset"), "Fullscreen");
        assert_eq!(problem_kind("Black screen after launch"), "Black screen");
        assert_eq!(problem_kind("It crashed on start"), "Crash");
        assert_eq!(problem_kind("Very slow and laggy"), "Performance");
        assert_eq!(problem_kind("Update fails"), "Update");
        assert_eq!(problem_kind("Button does nothing"), "Problem");
        let title = build_title("0.6.14", &"a very long description ".repeat(10).to_string());
        assert!(title.starts_with("0.6.14 Problem: "));
        assert!(title.ends_with("..."));
        assert!(title.chars().count() <= 90);
    }

    #[test]
    fn the_link_is_percent_encoded() {
        let url = build_url("0.6.14 HDR: a & b?", "line 1\nline 2 # ok");
        assert!(url.starts_with(ISSUES_NEW_URL));
        assert!(url.contains("title=0.6.14%20HDR%3A%20a%20%26%20b%3F"));
        assert!(url.contains("body=line%201%0Aline%202%20%23%20ok"));
        assert!(!url.contains(' '));
    }

    #[test]
    fn the_log_tail_is_the_last_lines() {
        let raw = "one\ntwo\n\nthree\nfour\n";
        assert_eq!(tail_lines(raw, 2), vec!["three", "four"]);
        assert_eq!(tail_lines(raw, 10).len(), 4);
        assert_eq!(tail_lines("", 5).len(), 0);
    }

    #[test]
    fn timestamps_read_as_utc_dates() {
        assert_eq!(format_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_utc(1_700_000_000), "2023-11-14 22:13:20 UTC");
        assert_eq!(format_utc(1_798_156_800), "2026-12-25 00:00:00 UTC");
    }

    #[test]
    fn identical_reports_share_a_duplicate_key() {
        let data = sample_data();
        let a = prepare_with_names(&data, "Settings page is slow", true, &[]);
        let b = prepare_with_names(&data, "Settings page is slow", true, &[]);
        let c = prepare_with_names(&data, "Settings page is slow", false, &[]);
        assert_eq!(duplicate_key(&a), duplicate_key(&b));
        assert_ne!(duplicate_key(&a), duplicate_key(&c));
    }

    #[test]
    fn a_long_line_is_cut_and_tabs_are_spaced() {
        let line = format!("a\tb{}", "z".repeat(500));
        let clean = sanitize_line(&line);
        assert!(clean.starts_with("a    b"));
        assert!(clean.ends_with("[line cut]"));
        assert!(clean.chars().count() < 330);
    }
}
