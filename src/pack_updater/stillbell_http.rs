use super::STILLBELL_MANIFEST_URL;
use crate::http::to_wide_null;
use crate::updater::CURRENT_VERSION;
use std::{ffi::c_void, mem, ptr, slice};
use windows_sys::Win32::{Networking::WinHttp::*, UI::Shell::UrlCombineW};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Control,
    Blob,
}

struct HttpsUrl {
    raw: String,
    host: String,
    port: u16,
    target: String,
}

impl HttpsUrl {
    fn parse(raw: &str) -> Result<Self, String> {
        let raw = raw.split('#').next().unwrap_or("");
        let prefix = raw.get(..8).unwrap_or("");
        if !prefix.eq_ignore_ascii_case("https://") || raw.contains('\\')
            || raw.chars().any(char::is_control)
        {
            return Err("Invalid StillBell HTTPS URL.".into());
        }
        let authority = raw[8..].split(['/', '?']).next().unwrap_or("");
        if authority.contains('@') || authority.contains('%') || authority.contains(char::is_whitespace) {
            return Err("Invalid StillBell HTTPS authority.".into());
        }
        let wide = to_wide_null(raw);
        let mut parts: URL_COMPONENTS = unsafe { mem::zeroed() };
        parts.dwStructSize = mem::size_of::<URL_COMPONENTS>() as u32;
        parts.dwHostNameLength = 1;
        parts.dwUrlPathLength = 1;
        parts.dwExtraInfoLength = 1;
        let valid = unsafe { WinHttpCrackUrl(wide.as_ptr(), (wide.len() - 1) as u32, 0, &mut parts) };
        if valid == 0 || parts.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS
            || parts.nPort == 0 || parts.dwHostNameLength == 0
        {
            return Err("Invalid StillBell HTTPS URL.".into());
        }

        // WinHttpCrackUrl returns slices into the input while it remains alive.
        let component = |p: *const u16, len: u32| {
            if len == 0 {
                Ok(String::new())
            } else {
                String::from_utf16(unsafe { slice::from_raw_parts(p, len as usize) })
                    .map_err(|_| "Invalid StillBell HTTPS URL.".to_string())
            }
        };
        let host = component(parts.lpszHostName, parts.dwHostNameLength)?;
        let mut target = component(parts.lpszUrlPath, parts.dwUrlPathLength)?;
        if target.is_empty() {
            target.push('/');
        }
        target.push_str(&component(parts.lpszExtraInfo, parts.dwExtraInfoLength)?);
        Ok(Self { raw: raw.to_owned(), host, port: parts.nPort, target })
    }

    fn same_origin(&self, other: &Self) -> bool {
        self.port == other.port && self.host.eq_ignore_ascii_case(&other.host)
    }

    fn follow(&self, location: &str) -> Result<Self, String> {
        if location.is_empty() || location.contains('\\') || location.chars().any(char::is_control) {
            return Err("Invalid StillBell redirect location.".into());
        }
        if let Some(rest) = location.strip_prefix("//") {
            return Self::parse(&format!("https://{}", rest));
        }
        if location.split(['/', '?', '#']).next().is_some_and(|part| part.contains(':')) {
            return Self::parse(location);
        }

        let base = to_wide_null(&self.raw);
        let relative = to_wide_null(location);
        let mut resolved = vec![0u16; 32768];
        let mut length = resolved.len() as u32;
        let status = unsafe {
            UrlCombineW(base.as_ptr(), relative.as_ptr(), resolved.as_mut_ptr(), &mut length, 0)
        };
        if status < 0 {
            return Err("Invalid StillBell redirect location.".into());
        }
        let resolved = String::from_utf16(&resolved[..length as usize])
            .map_err(|_| "Invalid StillBell redirect location.".to_string())?;
        Self::parse(&resolved)
    }
}

pub(super) struct Response {
    session: *mut c_void,
    connection: *mut c_void,
    pub(super) request: *mut c_void,
    pub(super) status: u16,
}

impl Drop for Response {
    fn drop(&mut self) {
        for handle in [self.request, self.connection, self.session] {
            if !handle.is_null() {
                unsafe { WinHttpCloseHandle(handle); }
            }
        }
    }
}

pub(super) fn send(
    scope: Scope,
    mut method: &str,
    url: &str,
    private_headers: &[(&str, &str)],
    mut body: Option<&str>,
) -> Result<Response, String> {
    let trusted = HttpsUrl::parse(STILLBELL_MANIFEST_URL)?;
    let mut url = HttpsUrl::parse(url)?;
    let mut send_private = url.same_origin(&trusted);
    if scope == Scope::Control && !send_private {
        return Err("Untrusted StillBell manifest or service origin.".into());
    }

    const MAX_REDIRECTS: usize = 10;
    for hop in 0..=MAX_REDIRECTS {
        let headers = if send_private { private_headers } else { &[] };
        let response = send_once(&url, method, headers, body, scope)?;
        if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            return Ok(response);
        }
        if hop == MAX_REDIRECTS {
            return Err("Too many StillBell redirects.".into());
        }
        let next = url.follow(&redirect_location(response.request)?)?;
        if !next.same_origin(&trusted) {
            if scope == Scope::Control {
                return Err("StillBell service redirect changed origin.".into());
            }
            // Keep credentials off every later hop, even if it returns to StillBell.
            send_private = false;
        }
        if (response.status == 303 && method != "HEAD")
            || (matches!(response.status, 301 | 302) && method == "POST")
        {
            method = "GET";
            body = None;
        }
        url = next;
    }
    unreachable!()
}

fn send_once(
    url: &HttpsUrl,
    method: &str,
    private_headers: &[(&str, &str)],
    body: Option<&str>,
    scope: Scope,
) -> Result<Response, String> {
    let mut headers = String::from(match scope {
        Scope::Control => "Accept: application/json, text/plain, */*\r\n",
        Scope::Blob => "Accept: application/octet-stream, */*\r\n",
    });
    if body.is_some() {
        headers.push_str("Content-Type: application/json; charset=utf-8\r\n");
    }
    for (name, value) in private_headers {
        if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || name.eq_ignore_ascii_case("Host") || value.chars().any(char::is_control)
        {
            return Err("Invalid StillBell request header.".into());
        }
        headers.push_str(name);
        headers.push_str(": ");
        headers.push_str(value);
        headers.push_str("\r\n");
    }
    let headers = to_wide_null(&headers);
    let bytes = body.unwrap_or("").as_bytes();

    let mut response = Response {
        session: ptr::null_mut(),
        connection: ptr::null_mut(),
        request: ptr::null_mut(),
        status: 0,
    };
    unsafe {
        let agent = to_wide_null(&format!("TovieIT-SocialRejects-Launcher/{}", CURRENT_VERSION));
        response.session = WinHttpOpen(
            agent.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, ptr::null(), ptr::null(), 0,
        );
        if response.session.is_null() {
            return Err("Could not initialize StillBell WinHTTP session.".into());
        }
        let (resolve, connect, send, receive) = match scope {
            Scope::Control => (6000, 8000, 10000, 20000),
            Scope::Blob => (10000, 12000, 20000, 60000),
        };
        let _ = WinHttpSetTimeouts(response.session, resolve, connect, send, receive);
        let host = to_wide_null(&url.host);
        response.connection = WinHttpConnect(response.session, host.as_ptr(), url.port, 0);
        if response.connection.is_null() {
            return Err("Could not connect to StillBell download endpoint.".into());
        }
        let target = to_wide_null(&url.target);
        let method = to_wide_null(method);
        response.request = WinHttpOpenRequest(
            response.connection, method.as_ptr(), target.as_ptr(), ptr::null(),
            ptr::null(), ptr::null(), WINHTTP_FLAG_SECURE,
        );
        if response.request.is_null() {
            return Err("Could not open StillBell HTTPS request.".into());
        }

        let disabled = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        if WinHttpSetOption(response.request, WINHTTP_OPTION_DISABLE_FEATURE,
            &disabled as *const u32 as *const c_void, mem::size_of::<u32>() as u32) == 0
        {
            return Err("Could not apply StillBell redirect and credential policy.".into());
        }

        let body_ptr = if bytes.is_empty() { ptr::null() } else { bytes.as_ptr().cast() };
        if WinHttpSendRequest(
            response.request, headers.as_ptr(), (headers.len() - 1) as u32,
            body_ptr, bytes.len() as u32, bytes.len() as u32, 0,
        ) == 0 || WinHttpReceiveResponse(response.request, ptr::null_mut()) == 0
        {
            return Err("Could not reach StillBell download endpoint.".into());
        }
        let mut status = 0u32;
        let mut len = mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(response.request, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(), (&mut status as *mut u32).cast(), &mut len, ptr::null_mut()) == 0
        {
            return Err("Could not read StillBell response status.".into());
        }
        response.status = status as u16;
    }
    Ok(response)
}

fn redirect_location(request: *mut c_void) -> Result<String, String> {
    let mut buffer = vec![0u16; 32768];
    let mut bytes = (buffer.len() * mem::size_of::<u16>()) as u32;
    let ok = unsafe {
        WinHttpQueryHeaders(request, WINHTTP_QUERY_LOCATION, ptr::null(),
            buffer.as_mut_ptr().cast(), &mut bytes, ptr::null_mut())
    };
    if ok == 0 {
        return Err("Missing or invalid StillBell redirect location.".into());
    }
    String::from_utf16(&buffer[..bytes as usize / 2])
        .map_err(|_| "Invalid StillBell redirect location.".into())
}
