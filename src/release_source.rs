//! Finds the newest GitHub release without the rate-limited JSON API.
//!
//! The API allows 60 anonymous requests per hour per IP address, and the
//! launcher shares that budget with every other tool on the machine. These
//! three plain web pages carry the same information and have no such limit:
//!
//! 1. `https://github.com/<repo>/releases/latest` answers with a redirect to
//!    the newest stable tag.
//! 2. `https://github.com/<repo>/releases.atom` holds the release notes.
//! 3. `https://github.com/<repo>/releases/expanded_assets/<tag>` lists the
//!    files of that tag with their sizes.
//!
//! Downloads stay on the known path `releases/download/<tag>/<file>`.

use crate::pack_updater::{http_get_location, http_get_text};
use crate::updater::{select_best_windows_asset, ReleaseInfo};
use serde_json::json;

/// Reads the tag from a `releases/latest` redirect location or a tag URL.
pub fn tag_from_location(location: &str) -> Option<String> {
    let trimmed = location.trim().trim_end_matches('/');
    let marker = "/releases/tag/";
    let idx = trimmed.find(marker)? + marker.len();
    let tag = trimmed[idx..]
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if tag.is_empty() {
        None
    } else {
        Some(percent_decode(&tag))
    }
}

/// Percent-decodes the few characters GitHub uses in file names.
pub fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &raw[i + 1..i + 3];
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v as char);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// Turns the escaped release notes of the atom feed into plain text lines.
pub fn notes_from_html(html: &str) -> String {
    // The atom feed escapes its HTML once, so decode before the tags are cut.
    let decoded = decode_entities(html);
    let mut text = decoded
        .replace("\r\n", "\n")
        .replace("<li>", "\n- ")
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p>", "\n")
        .replace("<h1>", "\n# ")
        .replace("<h2>", "\n## ")
        .replace("<h3>", "\n### ")
        .replace("<h4>", "\n#### ");
    text = strip_tags(&text);
    // A second pass turns `&amp;amp;` inside the notes into a real ampersand.
    text = decode_entities(&text);
    let mut lines: Vec<String> = Vec::new();
    let mut last_blank = true;
    for raw in text.lines() {
        let line = raw.trim_end().to_string();
        let blank = line.trim().is_empty();
        if blank && last_blank {
            continue;
        }
        lines.push(line);
        last_blank = blank;
    }
    lines.join("\n").trim().to_string()
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut inside = false;
    for ch in s.chars() {
        match ch {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

fn decode_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// Reads `<title>`, the date and the release notes of one tag out of the feed.
pub fn atom_entry_for_tag(atom: &str, tag: &str) -> Option<(String, String, String)> {
    let marker = format!("/releases/tag/{}", tag);
    for block in atom.split("<entry>").skip(1) {
        let entry = block.split("</entry>").next().unwrap_or(block);
        if !entry.contains(&marker) {
            continue;
        }
        let title = inner_tag(entry, "title").unwrap_or_default();
        let updated = inner_tag(entry, "updated").unwrap_or_default();
        let date = updated.split('T').next().unwrap_or("").to_string();
        let notes_html = inner_tag(entry, "content")
            .map(|c| c.trim_start_matches("type=\"html\"").to_string())
            .unwrap_or_default();
        return Some((
            decode_entities(&title),
            date,
            notes_from_html(&notes_html),
        ));
    }
    None
}

fn inner_tag(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{}", tag);
    let start = block.find(&open)?;
    let after = &block[start..];
    let gt = after.find('>')? + 1;
    let body_start = start + gt;
    let close = format!("</{}>", tag);
    let body_end = block[body_start..].find(&close)? + body_start;
    Some(block[body_start..body_end].to_string())
}

/// Reads the files of one tag from the expanded assets page.
pub fn assets_from_html(repo: &str, tag: &str, html: &str) -> Vec<(String, String, u64)> {
    let marker = format!("/{}/releases/download/{}/", repo, tag);
    let mut out: Vec<(String, String, u64)> = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find(&marker) {
        let after = &rest[pos + marker.len()..];
        let name_raw: String = after
            .chars()
            .take_while(|c| *c != '"' && *c != '\'' && *c != '?' && *c != '<')
            .collect();
        let name = percent_decode(&name_raw);
        let consumed = marker.len() + name_raw.len();
        let next_li = after.find("<li").unwrap_or(after.len());
        let size = size_from_html(&after[..next_li]);
        if !name.is_empty() && !out.iter().any(|(n, _, _)| n == &name) {
            out.push((
                name,
                format!("https://github.com{}{}", marker, name_raw),
                size,
            ));
        }
        rest = &rest[pos + consumed.max(1)..];
    }
    out
}

/// Reads a size such as `5.62 MB` from one asset block.
fn size_from_html(block: &str) -> u64 {
    let units = [
        ("GB", 1024u64 * 1024 * 1024),
        ("MB", 1024 * 1024),
        ("KB", 1024),
        ("B", 1),
    ];
    for (unit, factor) in units {
        let needle = format!(" {}<", unit);
        if let Some(idx) = block.find(&needle) {
            let before = &block[..idx];
            let digits: String = before
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            if let Ok(value) = digits.parse::<f64>() {
                return (value * factor as f64) as u64;
            }
        }
    }
    0
}

fn github_error(status: u16) -> String {
    match status {
        403 | 429 => "GitHub refused the request (rate limit reached).".to_string(),
        404 => "GitHub has no such release page.".to_string(),
        code => format!("GitHub answered HTTP {}.", code),
    }
}

/// Gets the newest stable tag through the `releases/latest` redirect.
pub fn latest_tag(repo: &str) -> Result<Option<String>, String> {
    let url = format!("https://github.com/{}/releases/latest", repo);
    let (status, location) = http_get_location(&url)?;
    match status {
        301 | 302 | 303 | 307 | 308 => match tag_from_location(&location) {
            Some(tag) => Ok(Some(tag)),
            None => Err(format!("GitHub redirected without a tag: {}", &location)),
        },
        404 => Ok(None),
        code => Err(github_error(code)),
    }
}

/// Reads the release notes of one tag from the atom feed. Best effort.
fn changelog_for_tag(repo: &str, tag: &str) -> Option<(String, String, String)> {
    let url = format!("https://github.com/{}/releases.atom", repo);
    let (status, body) = http_get_text(&url, false).ok()?;
    if status != 200 {
        return None;
    }
    atom_entry_for_tag(&body, tag)
}

/// Reads the files of one tag. Best effort: an empty list still gives a version.
fn assets_for_tag(repo: &str, tag: &str) -> Vec<(String, String, u64)> {
    let url = format!(
        "https://github.com/{}/releases/expanded_assets/{}",
        repo, tag
    );
    match http_get_text(&url, false) {
        Ok((200, body)) => assets_from_html(repo, tag, &body),
        _ => Vec::new(),
    }
}

/// Builds the newest release of `repo` from the public GitHub pages.
///
/// `Ok(None)` means GitHub says there is no release yet. `Err` means the check
/// itself failed, so the caller must not pretend the launcher is up to date.
pub fn latest_release(repo: &str) -> Result<Option<ReleaseInfo>, String> {
    let Some(tag) = latest_tag(repo)? else {
        return Ok(None);
    };
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    let (title, published_at, changelog) = match changelog_for_tag(repo, &tag) {
        Some((title, date, notes)) => (
            if title.trim().is_empty() {
                format!("{} {}", repo, tag)
            } else {
                title
            },
            date,
            notes,
        ),
        None => (format!("{} {}", repo, tag), String::new(), String::new()),
    };

    let files = assets_for_tag(repo, &tag);
    let json_assets: Vec<serde_json::Value> = files
        .iter()
        .map(|(name, url, _rounded_size)| {
            // The page rounds the size ("16.5 MB"), so it is not a byte count.
            // 0 means unknown, and the download then trusts its SHA-256 check.
            json!({
                "name": name,
                "browser_download_url": url,
                "size": 0,
            })
        })
        .collect();
    let asset = select_best_windows_asset(&json_assets);
    let sha256_url = asset.as_ref().and_then(|chosen| {
        let want = format!("{}.sha256", chosen.name.to_ascii_lowercase());
        files
            .iter()
            .find(|(name, _, _)| name.to_ascii_lowercase() == want)
            .map(|(_, url, _)| url.clone())
    });

    Ok(Some(ReleaseInfo {
        repo: repo.to_string(),
        tag_name: tag.clone(),
        version,
        title,
        changelog,
        published_at,
        html_url: format!("https://github.com/{}/releases/tag/{}", repo, tag),
        prerelease: false,
        asset,
        sha256_url,
        is_preview: false,
    }))
}

/// Builds the same JSON shape the REST API returns, from the public pages.
///
/// The Community tab and any other reader that expects `tag_name` plus
/// `assets` can use this, so it stays off the API budget too.
pub fn release_json(repo: &str) -> Option<serde_json::Value> {
    let tag = latest_tag(repo).ok().flatten()?;
    let files = assets_for_tag(repo, &tag);
    let assets: Vec<serde_json::Value> = files
        .iter()
        .map(|(name, url, _)| json!({"name": name, "browser_download_url": url, "size": 0}))
        .collect();
    Some(json!({
        "tag_name": tag,
        "draft": false,
        "prerelease": false,
        "assets": assets,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ATOM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed>
  <entry>
    <id>tag:github.com,2008:Repository/1/v0.1.7</id>
    <updated>2026-12-10T20:00:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/GekkeTovie/tonebox/releases/tag/v0.1.7"/>
    <title>Older</title>
    <content type="html">&lt;p&gt;old&lt;/p&gt;</content>
  </entry>
  <entry>
    <id>tag:github.com,2008:Repository/1/v0.1.8</id>
    <updated>2026-12-11T07:53:56Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/GekkeTovie/tonebox/releases/tag/v0.1.8"/>
    <title>Tonebox 0.1.8</title>
    <content type="html">&lt;h2&gt;Wat er nieuw is&lt;/h2&gt;
&lt;p&gt;&lt;strong&gt;Titelbalk&lt;/strong&gt;&lt;/p&gt;
&lt;ul&gt;
&lt;li&gt;Eerste punt met &amp;amp; teken&lt;/li&gt;
&lt;li&gt;Tweede punt&lt;/li&gt;
&lt;/ul&gt;</content>
  </entry>
</feed>"#;

    const ASSETS: &str = r#"<ul>
<li><a href="/GekkeTovie/tonebox/releases/download/v0.1.8/install-linux.sh">install-linux.sh</a>
<span>7.63 KB</span>
<li><a href="/GekkeTovie/tonebox/releases/download/v0.1.8/Tonebox-Setup-0.1.8.exe">Tonebox-Setup-0.1.8.exe</a>
<span>12.5 MB</span>
<li><a href="/GekkeTovie/tonebox/releases/download/v0.1.8/Tonebox-Setup-0.1.8.exe.sha256">sum</a>
<span>103 B</span>
</ul>"#;

    #[test]
    fn tag_comes_out_of_the_redirect_location() {
        assert_eq!(
            tag_from_location("https://github.com/GekkeTovie/tonebox/releases/tag/v0.1.8"),
            Some("v0.1.8".to_string())
        );
        assert_eq!(
            tag_from_location("/releases/tag/v1.2.3?x=1"),
            Some("v1.2.3".into())
        );
        assert_eq!(
            tag_from_location("https://github.com/GekkeTovie/tonebox"),
            None
        );
    }

    #[test]
    fn atom_entry_picks_the_right_tag_and_reads_the_notes() {
        let (title, date, notes) = atom_entry_for_tag(ATOM, "v0.1.8").expect("entry");
        assert_eq!(title, "Tonebox 0.1.8");
        assert_eq!(date, "2026-12-11");
        assert!(notes.contains("## Wat er nieuw is"), "notes: {}", notes);
        assert!(notes.contains("- Eerste punt met & teken"), "notes: {}", notes);
        assert!(!notes.contains('<'), "notes keep no tags: {}", notes);
        assert!(atom_entry_for_tag(ATOM, "v9.9.9").is_none());
    }

    #[test]
    fn asset_list_reads_names_urls_and_sizes() {
        let files = assets_from_html("GekkeTovie/tonebox", "v0.1.8", ASSETS);
        let names: Vec<&str> = files.iter().map(|(n, _, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "install-linux.sh",
                "Tonebox-Setup-0.1.8.exe",
                "Tonebox-Setup-0.1.8.exe.sha256"
            ]
        );
        assert_eq!(files[1].2, 13_107_200);
        assert!(files[1]
            .1
            .starts_with("https://github.com/GekkeTovie/tonebox/releases/download/v0.1.8/"));
        let asset = select_best_windows_asset(
            &files
                .iter()
                .map(|(name, url, size)| {
                    json!({"name": name, "browser_download_url": url, "size": size})
                })
                .collect::<Vec<_>>(),
        )
        .expect("a Windows asset");
        assert_eq!(asset.name, "Tonebox-Setup-0.1.8.exe");
    }

    #[test]
    fn web_assets_carry_no_round_byte_count() {
        // A rounded size would make a complete download look incomplete.
        let files = assets_from_html("GekkeTovie/tonebox", "v0.1.8", ASSETS);
        assert_eq!(files[1].2, 13_107_200, "the parser itself keeps the page size");
        let json_assets: Vec<serde_json::Value> = files
            .iter()
            .map(|(name, url, _s)| json!({"name": name, "browser_download_url": url, "size": 0}))
            .collect();
        let asset = select_best_windows_asset(&json_assets).expect("asset");
        assert_eq!(asset.size_bytes, 0);
    }

    /// The real page of release `v0.6.1.2`: Linux files, checksums and one exe.
    const REAL_PAGE: &str = r#"<ul>
<li><a href="/GekkeTovie/tovieit-social-rejects-launcher/releases/download/v0.6.1.2/tovieit-social-rejects-launcher-0.6.1.2-linux-x86_64.tar.gz" rel="nofollow">tovieit-social-rejects-launcher-0.6.1.2-linux-x86_64.tar.gz</a>
<span>3.64 MB</span>
<li><a href="/GekkeTovie/tovieit-social-rejects-launcher/releases/download/v0.6.1.2/tovieit-social-rejects-launcher-0.6.1.2-linux-x86_64.tar.gz.sha256" rel="nofollow">tovieit-social-rejects-launcher-0.6.1.2-linux-x86_64.tar.gz.sha256</a>
<span>131 B</span>
<li><a href="/GekkeTovie/tovieit-social-rejects-launcher/releases/download/v0.6.1.2/tovieit-social-rejects-launcher.exe" rel="nofollow">tovieit-social-rejects-launcher.exe</a>
<span>5.67 MB</span>
<li><a href="/GekkeTovie/tovieit-social-rejects-launcher/releases/download/v0.6.1.2/tovieit-social-rejects-launcher.exe.sha256" rel="nofollow">tovieit-social-rejects-launcher.exe.sha256</a>
<span>103 B</span>
<li><a href="/GekkeTovie/tovieit-social-rejects-launcher/releases/download/v0.6.1.2/tovieit-social-rejects-launcher_0.6.1.2_amd64.deb" rel="nofollow">tovieit-social-rejects-launcher_0.6.1.2_amd64.deb</a>
<span>3.24 MB</span>
</ul>"#;

    #[test]
    fn the_windows_exe_wins_over_linux_and_checksum_files() {
        let files = assets_from_html(
            "GekkeTovie/tovieit-social-rejects-launcher",
            "v0.6.1.2",
            REAL_PAGE,
        );
        let json_assets: Vec<serde_json::Value> = files
            .iter()
            .map(|(name, url, _)| json!({"name": name, "browser_download_url": url, "size": 0}))
            .collect();
        let asset = select_best_windows_asset(&json_assets).expect("a Windows asset");
        assert_eq!(asset.name, "tovieit-social-rejects-launcher.exe");
        assert_eq!(asset.kind, crate::updater::AssetKind::PortableExe);
        assert_eq!(
            asset.download_url,
            "https://github.com/GekkeTovie/tovieit-social-rejects-launcher/releases/download/v0.6.1.2/tovieit-social-rejects-launcher.exe"
        );
    }

    #[test]
    fn a_403_is_an_error_and_not_an_empty_result() {
        assert!(github_error(403).contains("rate limit"));
        assert!(github_error(429).contains("rate limit"));
    }
}
