//! Shared HTTPS client: WinHTTP on Windows, a plain error elsewhere.

use crate::pack_updater::Sha256;
use crate::updater::CURRENT_VERSION;
use std::fs::File;
use std::io::Write;
use std::path::Path;

/// Resolve, connect, send and receive timeouts for text requests, in ms.
pub const REQUEST_TIMEOUTS_MS: (i32, i32, i32, i32) = (6000, 8000, 10000, 20000);
/// Resolve, connect, send and receive timeouts for downloads, in ms.
pub const DOWNLOAD_TIMEOUTS_MS: (i32, i32, i32, i32) = (10000, 12000, 20000, 60000);

pub fn parse_url(url: &str) -> Result<(String, u16, String, bool), String> {
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        // Only the test-only StillBell upgrade fixture may use a loopback HTTP server.
        #[cfg(all(windows, feature = "stillbell-upgrade-fixture"))]
        {
            let authority = r.split(['/', '?', '#']).next().unwrap_or("");
            let host = authority.split(':').next().unwrap_or("");
            if host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost") {
                (false, r)
            } else {
                return Err(format!("Insecure http:// URL refused; use https://: {}", url));
            }
        }
        #[cfg(not(all(windows, feature = "stillbell-upgrade-fixture")))]
        {
            let _ = r;
            return Err(format!("Insecure http:// URL refused; use https://: {}", url));
        }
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

pub fn get(url: &str, headers: &[(&str, &str)]) -> Result<(u16, String), String> {
    if let Some(fake) = crate::nettrace::simulate(url) {
        crate::nettrace::record("GET", url, &fake);
        return fake;
    }
    let result = request("GET", url, headers, None);
    crate::nettrace::record("GET", url, &result);
    result
}

pub fn post(url: &str, headers: &[(&str, &str)], body: &str) -> Result<(u16, String), String> {
    request("POST", url, headers, Some(body))
}

pub fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Result<(u16, String), String> {
    #[cfg(windows)]
    {
        request_winhttp(method, url, headers, body)
    }
    #[cfg(not(windows))]
    {
        let _ = (method, url, headers, body);
        Err("HTTPS requests are supported on Windows only.".to_string())
    }
}

pub fn get_location(url: &str) -> Result<(u16, String), String> {
    if let Some(fake) = crate::nettrace::simulate(url) {
        crate::nettrace::record("GET", url, &fake);
        return fake;
    }
    let result = get_location_raw(url);
    crate::nettrace::record("GET", url, &result);
    result
}

pub fn download<F>(
    url: &str,
    dest_path: &Path,
    extra_headers: &[(&str, &str)],
    on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, u64) -> Result<(), String>,
{
    #[cfg(windows)]
    {
        download_winhttp(url, dest_path, extra_headers, on_progress)
    }
    #[cfg(not(windows))]
    {
        let _ = (url, dest_path, extra_headers, on_progress);
        Err("HTTPS downloads are supported on Windows only.".to_string())
    }
}

#[cfg(windows)]
pub(crate) fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn request_winhttp(
    method: &str,
    url: &str,
    extra_headers: &[(&str, &str)],
    json_body: Option<&str>,
) -> Result<(u16, String), String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let (host, port, path, secure) = parse_url(url)?;

    unsafe {
        let ua = to_wide_null(&format!(
            "TovieIT-Social-Rejects-Launcher/{}",
            CURRENT_VERSION
        ));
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
        let _ = WinHttpSetTimeouts(
            h_session,
            REQUEST_TIMEOUTS_MS.0,
            REQUEST_TIMEOUTS_MS.1,
            REQUEST_TIMEOUTS_MS.2,
            REQUEST_TIMEOUTS_MS.3,
        );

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

        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);
        Ok((status_code as u16, String::from_utf8_lossy(&bytes).to_string()))
    }
}

#[cfg(windows)]
fn get_location_raw(url: &str) -> Result<(u16, String), String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let (host, port, path, secure) = parse_url(url)?;

    unsafe {
        let ua = to_wide_null(&format!(
            "TovieIT-Social-Rejects-Launcher/{}",
            CURRENT_VERSION
        ));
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
        let _ = WinHttpSetTimeouts(
            h_session,
            REQUEST_TIMEOUTS_MS.0,
            REQUEST_TIMEOUTS_MS.1,
            REQUEST_TIMEOUTS_MS.2,
            REQUEST_TIMEOUTS_MS.3,
        );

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
            return Err(format!("Could not open request to {}.", host));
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
            return Err(format!("Could not reach {} (offline or blocked).", host));
        }
        if WinHttpReceiveResponse(h_req, std::ptr::null_mut()) == 0 {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("No response received from {}.", host));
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
fn get_location_raw(_url: &str) -> Result<(u16, String), String> {
    Err("HTTPS requests are supported on Windows only.".to_string())
}

#[cfg(windows)]
fn download_winhttp<F>(
    url: &str,
    dest_path: &Path,
    extra_headers: &[(&str, &str)],
    mut on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, u64) -> Result<(), String>,
{
    use windows_sys::Win32::Networking::WinHttp::*;
    let (host, port, path, secure) = parse_url(url)?;

    unsafe {
        let ua = to_wide_null(&format!(
            "TovieIT-Social-Rejects-Launcher/{}",
            CURRENT_VERSION
        ));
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
        let _ = WinHttpSetTimeouts(
            h_session,
            DOWNLOAD_TIMEOUTS_MS.0,
            DOWNLOAD_TIMEOUTS_MS.1,
            DOWNLOAD_TIMEOUTS_MS.2,
            DOWNLOAD_TIMEOUTS_MS.3,
        );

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

        let mut hdrs = String::from("Accept: application/octet-stream, */*\r\n");
        for (k, v) in extra_headers {
            hdrs.push_str(k);
            hdrs.push_str(": ");
            hdrs.push_str(v);
            hdrs.push_str("\r\n");
        }
        let w_hdrs = to_wide_null(&hdrs);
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
                WinHttpCloseHandle(h_req);
                WinHttpCloseHandle(h_connect);
                WinHttpCloseHandle(h_session);
                return Err(format!("Disk write error: {}", e));
            }
            hasher.update(&buf[..read_len as usize]);
            written += read_len as u64;
            if let Err(e) = on_progress(written, total_bytes) {
                WinHttpCloseHandle(h_req);
                WinHttpCloseHandle(h_connect);
                WinHttpCloseHandle(h_session);
                return Err(e);
            }
        }
        let _ = out.flush();
        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);
        Ok((written, hasher.finalize_hex()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_url_handles_scheme_host_port_and_path() {
        assert_eq!(
            parse_url("https://api.github.com/repos/a/b"),
            Ok((
                "api.github.com".to_string(),
                443,
                "/repos/a/b".to_string(),
                true
            ))
        );
        assert!(parse_url("http://example.com").is_err());
        assert_eq!(
            parse_url("https://example.com:8443/x"),
            Ok(("example.com".to_string(), 8443, "/x".to_string(), true))
        );
        assert!(parse_url("ftp://example.com").is_err());
        assert!(parse_url("https:///path").is_err());
    }

    #[test]
    fn downloads_get_a_longer_receive_timeout_than_requests() {
        assert_eq!(REQUEST_TIMEOUTS_MS.3, 20000);
        assert_eq!(DOWNLOAD_TIMEOUTS_MS.3, 60000);
    }
}
