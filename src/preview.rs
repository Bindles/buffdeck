//! Local-only CODE preview (DP6).
//!
//! There is no webview in this app. The PREVIEW tab reads a local HTML/text
//! file inside the project folder or fetches one loopback HTTP URL
//! (`127.0.0.1`, `localhost`, or `[::1]`) with a short timeout and a byte cap.
//! HTML is rendered to readable lines; scripts, styles, and remote redirects
//! are stripped/refused. Nothing here contacts a non-loopback address.
//! A separate browser handoff validates a loopback HTTP or HTTPS URL and
//! opens it in the system default browser for real rendering (no webview).

use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

/// Maximum HTTP body bytes kept for one preview.
pub const PREVIEW_MAX_BYTES: usize = 256 * 1024;
/// Maximum local HTML/text file bytes shown in one preview.
pub const PREVIEW_FILE_MAX_BYTES: usize = 512 * 1024;
/// Loopback HTTP connect and read timeout.
pub const PREVIEW_TIMEOUT_MS: u64 = 1500;
/// Maximum rendered lines in the readable view.
pub const PREVIEW_MAX_LINES: usize = 600;
/// Maximum characters kept from one rendered line.
pub const PREVIEW_MAX_LINE_CHARS: usize = 400;
/// Maximum redirects followed (loopback only).
const PREVIEW_MAX_REDIRECTS: u8 = 3;
/// Maximum HTTP response header bytes.
const PREVIEW_MAX_HEADER_BYTES: usize = 32 * 1024;
/// Maximum `package.json` bytes read for candidate detection.
const PACKAGE_JSON_MAX_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewKind {
    #[default]
    None,
    LocalFile,
    LoopbackHttp,
}

impl PreviewKind {
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    pub fn as_str(self) -> &'static str {
        match self {
            PreviewKind::None => "none",
            PreviewKind::LocalFile => "local-file",
            PreviewKind::LoopbackHttp => "loopback-http",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewLineKind {
    Text,
    Heading,
    Link,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewLine {
    pub kind: PreviewLineKind,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreviewPage {
    pub target: String,
    pub kind: PreviewKind,
    pub status: Option<u16>,
    pub title: String,
    pub bytes: usize,
    pub lines: Vec<PreviewLine>,
    pub truncated: bool,
    pub error: String,
}

impl PreviewPage {
    pub fn ok(&self) -> bool {
        self.error.is_empty()
    }
}

/// One selectable preview source discovered from the open project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub label: String,
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopbackUrl {
    pub host: String,
    pub port: u16,
    /// Request path plus optional query, no fragment.
    pub path: String,
    /// Host header value (host:port).
    pub host_header: String,
}

impl LoopbackUrl {
    pub fn display(&self) -> String {
        format!("http://{}{}", self.host_header, self.path)
    }

    fn connect_addr(&self) -> SocketAddr {
        if self.host == "[::1]" {
            SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), self.port)
        } else {
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), self.port)
        }
    }
}

/// A validated loopback URL handed to the system default browser. It keeps
/// the scheme (`http` or `https`) and the normalized `host:port`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub path: String,
    pub host_header: String,
}

impl BrowserUrl {
    pub fn display(&self) -> String {
        format!("{}://{}{}", self.scheme, self.host_header, self.path)
    }
}

/// Parse a loopback URL. In-app preview only allows `http`; browser handoff
/// allows `http` and `https`. Both use the same strict host, port, path, and
/// character checks.
fn parse_loopback(raw: &str, allow_https: bool) -> Result<BrowserUrl, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(if allow_https {
            "Enter an http:// or https:// loopback URL (127.0.0.1, localhost, or [::1]).".into()
        } else {
            "Enter a local HTML file or an http://127.0.0.1 URL.".into()
        });
    }
    if raw.len() > 2048 {
        return Err("URL is longer than 2048 characters.".into());
    }
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("URL must not contain spaces or control characters.".into());
    }
    if !raw.is_ascii() {
        return Err("URL must use ASCII characters.".into());
    }
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("//") {
        return Err("Scheme-relative URLs are not allowed.".into());
    }
    let (scheme, rest, default_port) = if lower.starts_with("http://") {
        ("http", &raw[7..], 80u16)
    } else if lower.starts_with("https://") {
        if allow_https {
            ("https", &raw[8..], 443u16)
        } else {
            return Err(
                "Only http:// loopback URLs are supported in the readable preview; use OPEN IN BROWSER for https:// loopback URLs."
                    .into(),
            );
        }
    } else if allow_https {
        return Err(
            "OPEN IN BROWSER accepts only http:// or https:// loopback URLs (127.0.0.1, localhost, or [::1])."
                .into(),
        );
    } else {
        return Err("Use a local HTML file or an http://127.0.0.1 URL.".into());
    };
    if allow_https
        && raw
            .chars()
            .any(|c| matches!(c, '"' | '`' | '<' | '>' | '|' | '^' | '{' | '}'))
    {
        return Err("URL contains characters that are not allowed for browser handoff.".into());
    }
    let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..cut];
    let tail = &rest[cut..];
    if authority.is_empty() {
        return Err("URL has no host.".into());
    }
    if authority.contains('@') {
        return Err("URL credentials are not allowed.".into());
    }
    let (host_raw, port_raw) = if let Some(after_open) = authority.strip_prefix('[') {
        let Some(end) = after_open.find(']') else {
            return Err("URL has an unclosed IPv6 host.".into());
        };
        let host = &authority[..end + 2];
        let tail = &authority[end + 2..];
        let port = if tail.is_empty() {
            None
        } else if let Some(p) = tail.strip_prefix(':') {
            Some(p)
        } else {
            return Err("URL host after ] is not valid.".into());
        };
        (host, port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        if h.contains(':') {
            return Err("IPv6 hosts must use brackets, for example http://[::1]:3000/.".into());
        }
        (h, Some(p))
    } else {
        (authority, None)
    };
    let host = match host_raw.to_ascii_lowercase().as_str() {
        "127.0.0.1" => "127.0.0.1".to_string(),
        "localhost" => "localhost".to_string(),
        "[::1]" => "[::1]".to_string(),
        _ => {
            return Err(if allow_https {
                "Browser handoff loads local addresses only (127.0.0.1, localhost, or [::1])."
                    .into()
            } else {
                "Preview loads local addresses only (http://127.0.0.1, http://localhost, or http://[::1])."
                    .into()
            });
        }
    };
    let port = match port_raw {
        Some(p) => {
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return Err("URL port must be a number from 1 to 65535.".into());
            }
            match p.parse::<u16>() {
                Ok(n) if n > 0 => n,
                _ => return Err("URL port must be a number from 1 to 65535.".into()),
            }
        }
        None => default_port,
    };
    let no_fragment = tail.split('#').next().unwrap_or("");
    let mut path = if no_fragment.is_empty() {
        "/".to_string()
    } else if no_fragment.starts_with('?') {
        format!("/{}", no_fragment)
    } else if no_fragment.starts_with('/') {
        no_fragment.to_string()
    } else {
        return Err("URL path is not valid.".into());
    };
    if path.contains('\\') {
        return Err("URL path must not contain backslashes.".into());
    }
    if path.len() > 1024 {
        return Err("URL path is longer than 1024 characters.".into());
    }
    if path.is_empty() {
        path = "/".into();
    }
    let host_header = format!("{}:{}", host, port);
    Ok(BrowserUrl {
        scheme: scheme.to_string(),
        host,
        port,
        path,
        host_header,
    })
}

/// Validate a loopback-only HTTP URL for the readable in-app preview.
/// Rejects remote hosts, credentials, https, non-http schemes, spaces/control/
/// non-ASCII characters, and bad ports.
pub fn validate_url(raw: &str) -> Result<LoopbackUrl, String> {
    let u = parse_loopback(raw, false)?;
    Ok(LoopbackUrl {
        host: u.host,
        port: u.port,
        path: u.path,
        host_header: u.host_header,
    })
}

/// Validate a loopback-only HTTP or HTTPS URL for the system browser handoff.
/// Uses the same strict checks as [`validate_url`] and keeps the scheme.
pub fn validate_browser_url(raw: &str) -> Result<BrowserUrl, String> {
    parse_loopback(raw, true)
}

/// Pure command builder for the system browser handoff. `os` is the value of
/// `std::env::consts::OS` (`linux`, `macos`, `windows`, ...).
/// Windows uses `rundll32.exe` instead of `cmd /C start` so the URL is never
/// parsed by a shell.
pub fn browser_open_command(url: &str, os: &str) -> (String, Vec<String>) {
    match os {
        "windows" => (
            "rundll32.exe".to_string(),
            vec!["url.dll,FileProtocolHandler".to_string(), url.to_string()],
        ),
        "macos" => ("open".to_string(), vec![url.to_string()]),
        _ => ("xdg-open".to_string(), vec![url.to_string()]),
    }
}

/// Validate a loopback HTTP/HTTPS URL and open it in the system default
/// browser, where JS, CSS, images, and HTTPS loopback dev servers work. The
/// readable in-app preview never fetches the URL. `BUFFDECK_PREVIEW_BROWSER`
/// overrides the opener program (the URL is passed as one argument) for
/// tests and custom desktop setups. Returns the URL once the opener process
/// spawned; the child is reaped on a background thread and its later exit
/// status is not reported (a spawn failure is an error).
pub fn open_in_browser(raw: &str) -> Result<String, String> {
    let url = validate_browser_url(raw)?;
    let display = url.display();
    let override_program = std::env::var("BUFFDECK_PREVIEW_BROWSER")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let (program, args) = match override_program {
        Some(program) => (program, vec![display.clone()]),
        None => browser_open_command(&display, std::env::consts::OS),
    };
    let mut child = Command::new(&program)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            format!(
                "Could not open your browser ({}): {}. URL: {}",
                program, e, display
            )
        })?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(display)
}

fn map_connect_err(e: std::io::Error, url: &LoopbackUrl) -> String {
    match e.kind() {
        std::io::ErrorKind::ConnectionRefused => format!(
            "Server is not running at {} (connection refused). Start the dev server, then press RELOAD.",
            url.display()
        ),
        std::io::ErrorKind::TimedOut => format!(
            "Server is not running at {} or did not answer within {} ms. Start the dev server, then press RELOAD.",
            url.display(),
            PREVIEW_TIMEOUT_MS
        ),
        _ => format!("Could not reach {}: {}.", url.display(), e),
    }
}

fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((pos, 4));
    }
    buf.windows(2).position(|w| w == b"\n\n").map(|p| (p, 2))
}

fn decode_chunked(input: &[u8]) -> (Vec<u8>, bool) {
    let mut out = Vec::new();
    let mut i = 0;
    let mut saw_any = false;
    while i < input.len() {
        let Some(rel) = input[i..].windows(2).position(|w| w == b"\r\n") else {
            return if saw_any {
                (out, true)
            } else {
                (input.to_vec(), false)
            };
        };
        let line = match std::str::from_utf8(&input[i..i + rel]) {
            Ok(s) => s.trim(),
            Err(_) => return (input.to_vec(), false),
        };
        let size_part = line.split(';').next().unwrap_or("").trim();
        if size_part.is_empty() || !size_part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return if saw_any {
                (out, true)
            } else {
                (input.to_vec(), false)
            };
        }
        saw_any = true;
        let Ok(size) = usize::from_str_radix(size_part, 16) else {
            return (out, true);
        };
        i += rel + 2;
        if size == 0 {
            break;
        }
        if i + size > input.len() {
            out.extend_from_slice(&input[i..]);
            if out.len() > PREVIEW_MAX_BYTES {
                out.truncate(PREVIEW_MAX_BYTES);
            }
            return (out, true);
        }
        let room = PREVIEW_MAX_BYTES.saturating_sub(out.len());
        out.extend_from_slice(&input[i..i + size.min(room)]);
        i += size;
        if input.get(i..i + 2) == Some(b"\r\n") {
            i += 2;
        }
        if out.len() >= PREVIEW_MAX_BYTES {
            return (out, true);
        }
    }
    (out, false)
}

struct RawResponse {
    status: u16,
    reason: String,
    content_type: String,
    body: Vec<u8>,
    truncated: bool,
}

fn resolve_redirect(base: &LoopbackUrl, location: &str) -> Result<LoopbackUrl, String> {
    let loc = location.trim();
    if loc.is_empty() {
        return Err("Redirect has no location.".into());
    }
    let lower = loc.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        if lower.starts_with("https://") {
            return Err("Redirect refused: only loopback http:// URLs are allowed.".into());
        }
        return validate_url(loc).map_err(|e| format!("Redirect refused: {}", e));
    }
    if loc.starts_with("//") {
        return Err("Redirect refused: scheme-relative URLs are not allowed.".into());
    }
    let scheme_end = loc.find(':').filter(|&i| {
        let head = &loc[..i];
        !head.is_empty()
            && head
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.')
    });
    if scheme_end.is_some() {
        return Err("Redirect refused: non-http schemes are not allowed.".into());
    }
    let base_path = base.path.split('?').next().unwrap_or("/");
    let joined = if loc.starts_with('/') {
        loc.to_string()
    } else if let Some(rest) = loc.strip_prefix('?') {
        format!("{}?{}", base_path, rest)
    } else if loc.starts_with('#') {
        format!(
            "{}?{}",
            base_path,
            base.path.split_once('?').map(|x| x.1).unwrap_or("")
        )
    } else {
        let dir = match base_path.rfind('/') {
            Some(i) => &base_path[..=i],
            None => "/",
        };
        format!("{}{}", dir, loc)
    };
    validate_url(&format!("http://{}{}", base.host_header, joined))
        .map_err(|e| format!("Redirect refused: {}", e))
}

fn http_get(url: &LoopbackUrl, redirects_left: u8) -> Result<RawResponse, String> {
    let timeout = Duration::from_millis(PREVIEW_TIMEOUT_MS);
    // One overall deadline covers connect, request write, and the whole read,
    // so a server that trickles bytes cannot hold the UI thread past it.
    let deadline = Instant::now() + timeout;
    let left = || deadline.saturating_duration_since(Instant::now());
    let timed_out = || {
        format!(
            "Server at {} did not answer within {} ms.",
            url.display(),
            PREVIEW_TIMEOUT_MS
        )
    };
    let wait = left();
    if wait.is_zero() {
        return Err(timed_out());
    }
    let mut stream = TcpStream::connect_timeout(&url.connect_addr(), wait)
        .map_err(|e| map_connect_err(e, url))?;
    let req = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: BuffDeck-Preview/1.0\r\nAccept: text/html, text/plain;q=0.9, */*;q=0.1\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
        url.path, url.host_header
    );
    let wait = left();
    if wait.is_zero() {
        return Err(timed_out());
    }
    let _ = stream.set_write_timeout(Some(wait));
    let _ = stream.set_read_timeout(Some(wait));
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("Could not send request to {}: {}.", url.display(), e))?;
    let _ = stream.flush();
    let max_total = PREVIEW_MAX_BYTES + PREVIEW_MAX_HEADER_BYTES + 64;
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let wait = left();
        if wait.is_zero() {
            return Err(timed_out());
        }
        let _ = stream.set_read_timeout(Some(wait));
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let room = max_total.saturating_sub(buf.len());
                if room == 0 {
                    break;
                }
                let take = n.min(room);
                buf.extend_from_slice(&chunk[..take]);
                if take < n {
                    break;
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                return Err(timed_out());
            }
            Err(e) => {
                return Err(format!(
                    "Connection error while reading {}: {}.",
                    url.display(),
                    e
                ));
            }
        }
    }
    let Some((head_end, sep_len)) = find_header_end(&buf) else {
        return Err(format!(
            "{} did not return valid HTTP headers.",
            url.display()
        ));
    };
    if head_end > PREVIEW_MAX_HEADER_BYTES {
        return Err("HTTP response headers are larger than 32 KB.".into());
    }
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("").trim();
    let mut parts = status_line.split_whitespace();
    let version = parts.next().unwrap_or("");
    if !version.to_ascii_uppercase().starts_with("HTTP/") {
        return Err(format!(
            "{} did not return an HTTP response.",
            url.display()
        ));
    }
    let status: u16 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("{} returned a bad HTTP status line.", url.display()))?;
    let reason = parts.collect::<Vec<_>>().join(" ");
    let mut content_type = String::new();
    let mut location = String::new();
    let mut chunked = false;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        match name.as_str() {
            "content-type" => content_type = value.to_string(),
            "location" => location = value.to_string(),
            "transfer-encoding" => chunked = value.to_ascii_lowercase().contains("chunked"),
            _ => {}
        }
    }
    if (300..400).contains(&status) {
        if location.is_empty() {
            return Err(format!(
                "Server returned HTTP {} without a redirect location.",
                status
            ));
        }
        if redirects_left == 0 {
            return Err("Too many redirects (max 3).".into());
        }
        let next = resolve_redirect(url, &location)?;
        return http_get(&next, redirects_left - 1);
    }
    let raw_body = &buf[head_end + sep_len..];
    let mut truncated = raw_body.len() > PREVIEW_MAX_BYTES;
    let mut body = raw_body[..raw_body.len().min(PREVIEW_MAX_BYTES)].to_vec();
    if chunked {
        let (decoded, cut) = decode_chunked(&body);
        body = decoded;
        truncated = truncated || cut;
    }
    Ok(RawResponse {
        status,
        reason,
        content_type,
        body,
        truncated,
    })
}

fn validate_rel_path(rel: &str) -> Result<String, String> {
    let rel = rel.trim();
    if rel.is_empty() {
        return Err("Enter a local HTML file path such as index.html.".into());
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return Err("Local preview paths must be relative to the project folder.".into());
    }
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => return Err("Preview path must stay inside the project folder.".into()),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("Enter a local HTML file path such as index.html.".into());
    }
    let clean = clean.to_string_lossy().replace('\\', "/");
    for part in clean.split('/') {
        let norm = part.trim_end_matches(['.', ' ']).to_ascii_lowercase();
        if norm == ".git"
            || crate::code::CODE_SKIP_DIRS
                .iter()
                .any(|d| d.eq_ignore_ascii_case(&norm))
        {
            return Err(format!(
                "{} is a hidden or build folder and is not previewed here",
                part
            ));
        }
    }
    Ok(clean)
}

fn read_local_file(root: &Path, rel: &str, max_bytes: usize) -> Result<(Vec<u8>, bool), String> {
    let clean = validate_rel_path(rel)?;
    let root_canon = fs::canonicalize(root).map_err(|e| format!("cannot open folder: {}", e))?;
    if !root_canon.is_dir() {
        return Err("not a folder".into());
    }
    let mut target = root_canon.clone();
    for part in clean.split('/') {
        target.push(part);
        match fs::symlink_metadata(&target) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err("preview path uses a symbolic link, so it is refused".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(format!("file not found: {}", clean));
            }
            Err(e) => return Err(format!("cannot read {}: {}", clean, e)),
        }
    }
    let meta = fs::metadata(&target).map_err(|e| format!("cannot read {}: {}", clean, e))?;
    if !meta.is_file() {
        return Err("not a regular file".into());
    }
    let mut f = fs::File::open(&target).map_err(|e| format!("cannot read {}: {}", clean, e))?;
    let mut bytes = Vec::new();
    let mut take = Read::by_ref(&mut f).take((max_bytes as u64) + 1);
    take.read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read {}: {}", clean, e))?;
    let truncated = bytes.len() > max_bytes;
    if truncated {
        bytes.truncate(max_bytes);
    }
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return Err("binary file; the preview shows text and HTML only".into());
    }
    Ok((bytes, truncated))
}

fn looks_like_html(body: &str, content_type: &str) -> bool {
    let ct = content_type.to_ascii_lowercase();
    if ct.contains("html") || ct.contains("xhtml") {
        return true;
    }
    let start = body.trim_start().to_ascii_lowercase();
    start.starts_with("<!doctype html") || start.starts_with("<html")
}

fn looks_like_html_path(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm") || lower.ends_with(".xhtml")
}

fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    let hb = hay.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || hb.len() < nb.len() {
        return None;
    }
    hb.windows(nb.len())
        .position(|w| w.eq_ignore_ascii_case(nb))
}

fn tag_name(s: &str) -> &str {
    let end = s
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '-' || *c == ':' || *c == '_'))
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    &s[..end]
}

fn attr_value(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let bytes = attrs.as_bytes();
    let lb = lower.as_bytes();
    let nb = name.as_bytes();
    let mut i = 0;
    while i + nb.len() <= lb.len() {
        if &lb[i..i + nb.len()] == nb {
            let before_ok = i == 0 || lb[i - 1].is_ascii_whitespace();
            let mut j = i + nb.len();
            while j < lb.len() && lb[j].is_ascii_whitespace() {
                j += 1;
            }
            if before_ok && j < lb.len() && lb[j] == b'=' {
                j += 1;
                while j < lb.len() && lb[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let q = bytes[j];
                    let start = j + 1;
                    if let Some(end) = bytes[start..].iter().position(|&b| b == q) {
                        return Some(decode_entities(&attrs[start..start + end]));
                    }
                    return None;
                }
                let start = j;
                let mut end = j;
                while end < bytes.len()
                    && !lb[end].is_ascii_whitespace()
                    && lb[end] != b'>'
                    && lb[end] != b'/'
                {
                    end += 1;
                }
                return Some(decode_entities(&attrs[start..end]));
            }
        }
        i += 1;
    }
    None
}

fn entity_char(ent: &str) -> Option<char> {
    match ent {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" | "#39" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let num = ent.strip_prefix('#')?;
            let code = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                num.parse::<u32>().ok()?
            };
            char::from_u32(code).filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        }
    }
}

fn decode_entities(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            let limit = bytes.len().min(i + 14);
            if let Some(semi) = bytes[i + 1..limit].iter().position(|&b| b == b';') {
                let ent = &input[i + 1..i + 1 + semi];
                if let Some(ch) = entity_char(ent) {
                    out.push(ch);
                    i += semi + 2;
                    continue;
                }
            }
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(s: &str, max: usize) -> (String, bool) {
    let mut out = String::new();
    let mut cut = false;
    for (i, ch) in s.chars().enumerate() {
        if i >= max {
            cut = true;
            break;
        }
        out.push(ch);
    }
    (out, cut)
}

fn extract_title(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let Some(start) = lower.find("<title") else {
        return String::new();
    };
    let after = &lower[start + 6..];
    if !after.starts_with(['>', ' ', '\t', '\r', '\n']) {
        return String::new();
    }
    let Some(gt) = lower[start..].find('>') else {
        return String::new();
    };
    let content_start = start + gt + 1;
    let Some(end) = lower[content_start..].find("</title") else {
        return String::new();
    };
    let raw = &html[content_start..content_start + end];
    let clean = collapse_ws(&decode_entities(raw));
    truncate_chars(&clean, 160).0
}

fn push_line(
    lines: &mut Vec<PreviewLine>,
    kind: PreviewLineKind,
    text: String,
    truncated: &mut bool,
) {
    if lines.len() >= PREVIEW_MAX_LINES {
        *truncated = true;
        return;
    }
    let text = text.trim_end();
    if text.trim().is_empty() {
        return;
    }
    let (text, cut) = truncate_chars(text, PREVIEW_MAX_LINE_CHARS);
    if cut {
        *truncated = true;
    }
    lines.push(PreviewLine { kind, text });
}

fn flush_cur(
    lines: &mut Vec<PreviewLine>,
    cur: &mut String,
    kind: PreviewLineKind,
    href: &mut Option<String>,
    in_pre: bool,
    truncated: &mut bool,
) {
    if lines.len() >= PREVIEW_MAX_LINES {
        if !cur.trim().is_empty() {
            *truncated = true;
        }
        cur.clear();
        href.take();
        return;
    }
    let raw = std::mem::take(cur);
    let link = href.take();
    for part in raw.split('\n') {
        let text = if in_pre {
            part.trim_end().to_string()
        } else {
            part.trim().to_string()
        };
        if text.is_empty() {
            continue;
        }
        if lines.len() >= PREVIEW_MAX_LINES {
            *truncated = true;
            break;
        }
        let text = if let Some(h) = &link {
            format!("{} → {}", text, h)
        } else {
            text
        };
        push_line(
            lines,
            if link.is_some() {
                PreviewLineKind::Link
            } else {
                kind
            },
            text,
            truncated,
        );
    }
}

fn find_tag_end(s: &str, start_after_lt: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start_after_lt;
    let mut quote = 0u8;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn is_block_close(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "li"
            | "ul"
            | "ol"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "main"
            | "nav"
            | "aside"
            | "form"
            | "fieldset"
            | "table"
            | "thead"
            | "tbody"
            | "tr"
            | "blockquote"
            | "pre"
            | "figure"
            | "figcaption"
            | "dl"
            | "dt"
            | "dd"
            | "address"
            | "details"
            | "summary"
            | "dialog"
            | "body"
    )
}

fn is_raw_skip(name: &str) -> bool {
    matches!(name, "script" | "style" | "head" | "svg" | "template")
}

/// Render HTML to readable lines without running scripts or loading assets.
pub fn render_html(html: &str) -> (String, Vec<PreviewLine>, bool) {
    let title = extract_title(html);
    let mut lines: Vec<PreviewLine> = Vec::new();
    let mut cur = String::new();
    let mut href: Option<String> = None;
    let mut in_pre: usize = 0;
    let mut heading: usize = 0;
    let mut truncated = false;
    let mut skip_raw: Option<String> = None;
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if lines.len() >= PREVIEW_MAX_LINES {
            truncated = true;
            break;
        }
        if let Some(tag) = skip_raw.clone() {
            let needle = format!("</{}", tag);
            let Some(rel) = find_ci(&html[i..], &needle) else {
                break;
            };
            let close_start = i + rel;
            let after = &html[close_start..];
            if let Some(gt) = after.find('>') {
                i = close_start + gt + 1;
            } else {
                i = bytes.len();
            }
            skip_raw = None;
            continue;
        }
        if html[i..].starts_with("<!--") {
            if let Some(rel) = html[i + 4..].find("-->") {
                i = i + 4 + rel + 3;
            } else {
                break;
            }
            continue;
        }
        if bytes[i] == b'<' {
            let Some(end) = find_tag_end(html, i + 1) else {
                let rest = decode_entities(&html[i..]);
                cur.push_str(&collapse_ws(&rest));
                break;
            };
            let tag = html[i + 1..end].trim();
            if tag.starts_with('!') || tag.starts_with('?') {
                i = end + 1;
                continue;
            }
            let closing = tag.starts_with('/');
            let body = tag.trim_start_matches('/').trim_start();
            let raw_name = tag_name(body);
            let name = raw_name.to_ascii_lowercase();
            let attrs = body.get(raw_name.len()..).unwrap_or("");
            if closing {
                match name.as_str() {
                    "a" => {
                        flush_cur(
                            &mut lines,
                            &mut cur,
                            PreviewLineKind::Text,
                            &mut href,
                            in_pre > 0,
                            &mut truncated,
                        );
                    }
                    "pre" => {
                        flush_cur(
                            &mut lines,
                            &mut cur,
                            PreviewLineKind::Text,
                            &mut href,
                            in_pre > 0,
                            &mut truncated,
                        );
                        in_pre = in_pre.saturating_sub(1);
                    }
                    n if n.starts_with('h') && n.len() == 2 && n.as_bytes()[1].is_ascii_digit() => {
                        flush_cur(
                            &mut lines,
                            &mut cur,
                            PreviewLineKind::Heading,
                            &mut href,
                            in_pre > 0,
                            &mut truncated,
                        );
                        heading = heading.saturating_sub(1);
                    }
                    "td" | "th" => {
                        if !cur.ends_with("  ") && !cur.is_empty() {
                            cur.push_str("  ");
                        }
                    }
                    n if is_block_close(n) => {
                        let kind = if heading > 0 {
                            PreviewLineKind::Heading
                        } else {
                            PreviewLineKind::Text
                        };
                        flush_cur(
                            &mut lines,
                            &mut cur,
                            kind,
                            &mut href,
                            in_pre > 0,
                            &mut truncated,
                        );
                    }
                    _ => {}
                }
                i = end + 1;
                continue;
            }
            if name == "title" {
                // The title is extracted above; drop the head/title text here.
                if let Some(rel) = find_ci(&html[end + 1..], "</title") {
                    let after = end + 1 + rel;
                    if let Some(gt) = html[after..].find('>') {
                        i = after + gt + 1;
                    } else {
                        i = bytes.len();
                    }
                } else {
                    i = bytes.len();
                }
                continue;
            }
            if is_raw_skip(&name) {
                skip_raw = Some(name);
                i = end + 1;
                continue;
            }
            match name.as_str() {
                "a" => {
                    if let Some(h) = attr_value(attrs, "href") {
                        let clean = h.trim();
                        if !clean.is_empty()
                            && !clean.to_ascii_lowercase().starts_with("javascript:")
                            && !clean.to_ascii_lowercase().starts_with("data:")
                        {
                            href = Some(truncate_chars(clean, 100).0);
                        }
                    }
                }
                "br" | "hr" => {
                    flush_cur(
                        &mut lines,
                        &mut cur,
                        if heading > 0 {
                            PreviewLineKind::Heading
                        } else {
                            PreviewLineKind::Text
                        },
                        &mut href,
                        in_pre > 0,
                        &mut truncated,
                    );
                }
                "li" => {
                    flush_cur(
                        &mut lines,
                        &mut cur,
                        PreviewLineKind::Text,
                        &mut href,
                        in_pre > 0,
                        &mut truncated,
                    );
                    cur.push_str("• ");
                }
                "pre" => {
                    flush_cur(
                        &mut lines,
                        &mut cur,
                        PreviewLineKind::Text,
                        &mut href,
                        in_pre > 0,
                        &mut truncated,
                    );
                    in_pre += 1;
                }
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    flush_cur(
                        &mut lines,
                        &mut cur,
                        PreviewLineKind::Text,
                        &mut href,
                        in_pre > 0,
                        &mut truncated,
                    );
                    heading += 1;
                }
                "input" => {
                    if let Some(ph) = attr_value(attrs, "placeholder") {
                        let ph = collapse_ws(&ph);
                        if !ph.is_empty() {
                            push_line(
                                &mut lines,
                                PreviewLineKind::Text,
                                format!("[input: {}]", truncate_chars(&ph, 80).0),
                                &mut truncated,
                            );
                        }
                    }
                }
                "img" => {
                    if let Some(alt) = attr_value(attrs, "alt") {
                        let alt = collapse_ws(&alt);
                        if !alt.is_empty() {
                            push_line(
                                &mut lines,
                                PreviewLineKind::Text,
                                format!("[image: {}]", truncate_chars(&alt, 80).0),
                                &mut truncated,
                            );
                        }
                    }
                }
                n if is_block_close(n) => {
                    let kind = if heading > 0 {
                        PreviewLineKind::Heading
                    } else {
                        PreviewLineKind::Text
                    };
                    flush_cur(
                        &mut lines,
                        &mut cur,
                        kind,
                        &mut href,
                        in_pre > 0,
                        &mut truncated,
                    );
                }
                _ => {}
            }
            i = end + 1;
            continue;
        }
        let next_lt = html[i..].find('<').map(|r| i + r).unwrap_or(bytes.len());
        let segment = &html[i..next_lt];
        let decoded = decode_entities(segment);
        if in_pre > 0 {
            cur.push_str(&decoded.replace("\r\n", "\n").replace('\r', "\n"));
        } else {
            let clean = collapse_ws(&decoded);
            if !clean.is_empty() {
                if !cur.is_empty() && !cur.ends_with(' ') && !cur.ends_with('\n') {
                    cur.push(' ');
                }
                cur.push_str(&clean);
            }
        }
        i = next_lt;
    }
    let kind = if heading > 0 {
        PreviewLineKind::Heading
    } else {
        PreviewLineKind::Text
    };
    flush_cur(
        &mut lines,
        &mut cur,
        kind,
        &mut href,
        in_pre > 0,
        &mut truncated,
    );
    (title, lines, truncated)
}

fn render_plain(text: &str) -> (Vec<PreviewLine>, bool) {
    let mut lines = Vec::new();
    let mut truncated = false;
    for line in text.lines() {
        if lines.len() >= PREVIEW_MAX_LINES {
            truncated = true;
            break;
        }
        let line = line.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        let (line, cut) = truncate_chars(line, PREVIEW_MAX_LINE_CHARS);
        if cut {
            truncated = true;
        }
        lines.push(PreviewLine {
            kind: PreviewLineKind::Text,
            text: line,
        });
    }
    (lines, truncated)
}

/// Load a local HTML/text file or a loopback HTTP URL. Never fails with a
/// panic: errors are returned in `PreviewPage.error`.
pub fn load_target(root: Option<&Path>, raw: &str) -> PreviewPage {
    let raw = raw.trim().to_string();
    let mut page = PreviewPage {
        target: raw.clone(),
        ..Default::default()
    };
    if raw.is_empty() {
        page.error = "Enter a local HTML file or http://127.0.0.1 URL.".into();
        return page;
    }
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || raw.starts_with("//") {
        page.kind = PreviewKind::LoopbackHttp;
        let url = match validate_url(&raw) {
            Ok(u) => u,
            Err(e) => {
                page.error = e;
                return page;
            }
        };
        page.target = url.display();
        match http_get(&url, PREVIEW_MAX_REDIRECTS) {
            Ok(resp) => {
                page.status = Some(resp.status);
                page.bytes = resp.body.len();
                if resp.status >= 400 {
                    page.error = format!(
                        "Server returned HTTP {} {}.",
                        resp.status,
                        if resp.reason.is_empty() {
                            "error"
                        } else {
                            &resp.reason
                        }
                    );
                    page.truncated = resp.truncated;
                    return page;
                }
                let body = String::from_utf8_lossy(&resp.body).into_owned();
                page.truncated = resp.truncated;
                if looks_like_html(&body, &resp.content_type) {
                    let (title, lines, cut) = render_html(&body);
                    page.title = title;
                    page.lines = lines;
                    page.truncated = page.truncated || cut;
                } else {
                    let (lines, cut) = render_plain(&body);
                    page.lines = lines;
                    page.truncated = page.truncated || cut;
                }
            }
            Err(e) => page.error = e,
        }
        return page;
    }
    if raw.contains("://") || raw.to_ascii_lowercase().starts_with("file:") {
        page.error = "Only local files and http:// loopback URLs are supported.".into();
        return page;
    }
    page.kind = PreviewKind::LocalFile;
    let Some(root) = root else {
        page.error = "Open a project folder first.".into();
        return page;
    };
    match read_local_file(root, &raw, PREVIEW_FILE_MAX_BYTES) {
        Ok((bytes, truncated)) => {
            let body = String::from_utf8_lossy(&bytes).into_owned();
            page.bytes = bytes.len();
            page.truncated = truncated;
            let html = looks_like_html_path(&raw) || looks_like_html(&body, "");
            if html {
                let (title, lines, cut) = render_html(&body);
                page.title = title;
                page.lines = lines;
                page.truncated = page.truncated || cut;
            } else {
                let (lines, cut) = render_plain(&body);
                page.lines = lines;
                page.truncated = page.truncated || cut;
            }
        }
        Err(e) => page.error = e,
    }
    page
}

fn parse_port_token(tok: &str) -> Option<u16> {
    let t = tok.trim_matches(|c: char| {
        matches!(
            c,
            ',' | ';' | ')' | '(' | '"' | '\'' | ']' | '[' | '.' | '!'
        )
    });
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 5 {
        return None;
    }
    let n: u16 = digits.parse().ok()?;
    (1..=65535).contains(&n).then_some(n)
}

/// Find an explicit port in a package.json script command.
pub fn port_in_script(cmd: &str) -> Option<u16> {
    let toks: Vec<&str> = cmd.split_whitespace().collect();
    for (i, tok) in toks.iter().enumerate() {
        let t = tok.trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '(' | '"' | '\''));
        if let Some(rest) = t.strip_prefix("--port=")
            && let Some(p) = parse_port_token(rest)
        {
            return Some(p);
        }
        if (t == "--port" || t == "-p")
            && let Some(next) = toks.get(i + 1)
            && let Some(p) = parse_port_token(next)
        {
            return Some(p);
        }
        if let Some(rest) = t.strip_prefix("-p=")
            && let Some(p) = parse_port_token(rest)
        {
            return Some(p);
        }
        for prefix in ["PORT=", "port="] {
            if let Some(rest) = t.strip_prefix(prefix)
                && let Some(p) = parse_port_token(rest)
            {
                return Some(p);
            }
        }
        for prefix in ["127.0.0.1:", "localhost:"] {
            if let Some(pos) = t.find(prefix) {
                let rest = &t[pos + prefix.len()..];
                if let Some(p) = parse_port_token(rest) {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn default_port_for_script(name: &str, cmd: &str) -> Option<u16> {
    let c = cmd.to_ascii_lowercase();
    if c.contains("vite") && !c.contains("build") {
        Some(5173)
    } else if (c.contains("next") && (c.contains("dev") || c.contains("start")))
        || (c.contains("react-scripts") && c.contains("start"))
    {
        Some(3000)
    } else if c.contains("astro") && (c.contains("dev") || c.contains("preview")) {
        Some(4321)
    } else if c.contains("nuxt") && c.contains("dev") {
        Some(3000)
    } else if c.contains("ng serve") || (c.contains("angular") && c.contains("serve")) {
        Some(4200)
    } else if c.contains("webpack") && c.contains("serve") {
        Some(8080)
    } else if name.contains("dev") || name.contains("serve") || name.contains("preview") {
        Some(3000)
    } else {
        None
    }
}

fn is_regular_no_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.is_file() && !m.file_type().is_symlink())
        .unwrap_or(false)
}

fn package_script_candidates(
    root: &Path,
    seen: &mut std::collections::HashSet<String>,
) -> Vec<Candidate> {
    let mut out = Vec::new();
    let path = root.join("package.json");
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return out;
    };
    if !meta.is_file()
        || meta.file_type().is_symlink()
        || meta.len() > PACKAGE_JSON_MAX_BYTES as u64
    {
        return out;
    }
    let Ok(text) = fs::read_to_string(&path) else {
        return out;
    };
    let Ok(json) = serde_json::from_str::<Value>(&text) else {
        return out;
    };
    let Some(scripts) = json.get("scripts").and_then(|s| s.as_object()) else {
        return out;
    };
    for (name, cmd_val) in scripts {
        if out.len() >= 6 {
            break;
        }
        let cmd = cmd_val.as_str().unwrap_or("");
        let lname = name.to_ascii_lowercase();
        if cmd.trim().is_empty() {
            continue;
        }
        if lname.contains("test") || lname.contains("lint") || lname.contains("build") {
            continue;
        }
        let looks_web = lname.contains("dev")
            || lname.contains("serve")
            || lname.contains("start")
            || lname.contains("preview")
            || lname.contains("watch");
        let explicit_port = port_in_script(cmd);
        if !looks_web && explicit_port.is_none() {
            continue;
        }
        let Some(port) = explicit_port.or_else(|| default_port_for_script(&lname, cmd)) else {
            continue;
        };
        let target = format!("http://127.0.0.1:{}/", port);
        if seen.insert(target.clone()) {
            out.push(Candidate {
                label: format!("script \"{}\" · port {}", name, port),
                target,
            });
        }
    }
    out
}

/// Candidate preview targets for a project: local HTML files, package.json
/// dev/serve/start scripts (with explicit or framework-default ports), and
/// common local dev ports. Capped and de-duplicated.
pub fn candidates(root: &Path) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut local_files: Vec<String> = vec![
        "index.html".into(),
        "public/index.html".into(),
        "dist/index.html".into(),
        "site/index.html".into(),
    ];
    if let Ok(rd) = fs::read_dir(root) {
        let mut names: Vec<String> = rd
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                let lower = n.to_ascii_lowercase();
                !n.starts_with('.') && (lower.ends_with(".html") || lower.ends_with(".htm"))
            })
            .collect();
        names.sort();
        local_files.extend(names);
    }
    local_files.dedup();
    for rel in local_files {
        if out.len() >= 4 {
            break;
        }
        if validate_rel_path(&rel).is_err() {
            continue;
        }
        if !is_regular_no_symlink(&root.join(&rel)) {
            continue;
        }
        if seen.insert(rel.clone()) {
            out.push(Candidate {
                label: format!("{} (local file)", rel),
                target: rel,
            });
        }
    }
    for c in package_script_candidates(root, &mut seen) {
        if out.len() >= 10 {
            break;
        }
        out.push(c);
    }
    for port in [3000u16, 5173, 8000, 8080, 4173, 4200] {
        if out.len() >= 12 {
            break;
        }
        let target = format!("http://127.0.0.1:{}/", port);
        if seen.insert(target.clone()) {
            out.push(Candidate {
                label: format!("Common local port {}", port),
                target,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bd_preview_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn serve_pairs(responses: Vec<(String, String)>) -> (u16, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            for (expected_path, response) in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut req = Vec::new();
                let mut buf = [0u8; 1024];
                while req.len() < 16384 {
                    match stream.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            req.extend_from_slice(&buf[..n]);
                            if req.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let text = String::from_utf8_lossy(&req);
                let first = text.lines().next().unwrap_or("");
                assert!(
                    first.contains(&expected_path),
                    "expected request path {}, got {}",
                    expected_path,
                    first
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
        });
        (port, handle)
    }

    fn http_response(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n{}\r\n{}",
            status,
            body.len(),
            headers,
            body
        )
    }

    #[test]
    fn url_validation_accepts_only_loopback_http() {
        let u = validate_url("http://127.0.0.1:5173/app?x=1#frag").unwrap();
        assert_eq!(u.host, "127.0.0.1");
        assert_eq!(u.port, 5173);
        assert_eq!(u.path, "/app?x=1");
        assert_eq!(u.host_header, "127.0.0.1:5173");
        assert_eq!(
            validate_url("http://localhost:8000").unwrap().host,
            "localhost"
        );
        assert_eq!(validate_url("http://[::1]:3000/x").unwrap().host, "[::1]");
        assert_eq!(validate_url("http://127.0.0.1").unwrap().port, 80);
        assert_eq!(
            validate_url("http://127.0.0.1:3000?x=1").unwrap().path,
            "/?x=1"
        );
        for bad in [
            "",
            "https://127.0.0.1:3000/",
            "http://example.com/",
            "http://127.0.0.1.evil.test:3000/",
            "http://192.168.1.5:3000/",
            "http://user@127.0.0.1:3000/",
            "http://127.0.0.1:0/",
            "http://127.0.0.1:70000/",
            "http://127.0.0.1:abc/",
            "http://127.0.0.1:3000/a b",
            "http://127.0.0.1:3000/a\\b",
            "file:///etc/passwd",
            "//127.0.0.1:3000/",
            "http://[::1/",
            "http://127.0.0.1:3000/\u{00e9}",
        ] {
            assert!(validate_url(bad).is_err(), "should reject {:?}", bad);
        }
    }

    #[test]
    fn browser_url_validation_accepts_loopback_http_and_https() {
        let u = validate_browser_url("HTTPS://LocalHost/app?x=1#frag").unwrap();
        assert_eq!(u.scheme, "https");
        assert_eq!(u.host, "localhost");
        assert_eq!(u.port, 443);
        assert_eq!(u.path, "/app?x=1");
        assert_eq!(u.display(), "https://localhost:443/app?x=1");
        let u = validate_browser_url("http://127.0.0.1:5173/app?x=1#frag").unwrap();
        assert_eq!(u.scheme, "http");
        assert_eq!(u.display(), "http://127.0.0.1:5173/app?x=1");
        assert_eq!(
            validate_browser_url("https://[::1]/x").unwrap().display(),
            "https://[::1]:443/x"
        );
        assert_eq!(
            validate_browser_url("https://127.0.0.1:8443")
                .unwrap()
                .display(),
            "https://127.0.0.1:8443/"
        );
        assert_eq!(validate_browser_url("http://localhost").unwrap().port, 80);
        assert_eq!(
            validate_browser_url("https://localhost:3000/dashboard?tab=1")
                .unwrap()
                .display(),
            "https://localhost:3000/dashboard?tab=1"
        );
    }

    #[test]
    fn browser_url_validation_rejects_remote_creds_schemes_and_bad_ports() {
        for bad in [
            "",
            "http://example.com/",
            "https://127.0.0.1.evil.test:3000/",
            "https://192.168.1.5:3000/",
            "http://user@127.0.0.1:3000/",
            "https://user:pass@localhost:3000/",
            "ftp://127.0.0.1:3000/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "//127.0.0.1:3000/",
            "http://127.0.0.1:0/",
            "https://localhost:70000/",
            "http://localhost:abc/",
            "http://127.0.0.1:3000/a b",
            "http://127.0.0.1:3000/a\\b",
            "https://localhost:3000/\u{00e9}",
            "https://localhost:3000/<script>",
            "https://localhost:3000/a\"b",
            "https://localhost:3000/a`b",
            "http://[::1/",
            "index.html",
        ] {
            assert!(
                validate_browser_url(bad).is_err(),
                "should reject {:?}",
                bad
            );
        }
    }

    #[test]
    fn in_app_preview_still_refuses_https_and_browser_handoff_rejects_non_urls() {
        let err = validate_url("https://localhost:3000/").unwrap_err();
        assert!(err.contains("OPEN IN BROWSER"), "err={}", err);
        let page = load_target(None, "https://localhost:3000/");
        assert!(!page.ok());
        assert!(page.error.contains("OPEN IN BROWSER"), "err={}", page.error);
        assert_eq!(page.status, None, "https must not be fetched in-app");
        for bad in ["", "index.html", "https://example.com/", "ftp://localhost/"] {
            let err = open_in_browser(bad).unwrap_err();
            assert!(!err.is_empty(), "should refuse {:?}", bad);
        }
    }

    #[test]
    fn browser_open_command_builds_per_os_without_a_shell() {
        let url = "https://localhost:3000/app?x=1&y=2";
        let (p, a) = browser_open_command(url, "linux");
        assert_eq!(p, "xdg-open");
        assert_eq!(a, vec![url.to_string()]);
        let (p, a) = browser_open_command(url, "macos");
        assert_eq!(p, "open");
        assert_eq!(a, vec![url.to_string()]);
        let (p, a) = browser_open_command(url, "windows");
        assert_eq!(p, "rundll32.exe");
        assert_eq!(
            a,
            vec!["url.dll,FileProtocolHandler".to_string(), url.to_string()]
        );
        assert!(
            !p.contains("cmd"),
            "Windows handoff must not parse the URL with cmd"
        );
        let (p, a) = browser_open_command("http://127.0.0.1:5173/", "freebsd");
        assert_eq!(p, "xdg-open");
        assert_eq!(a, vec!["http://127.0.0.1:5173/".to_string()]);
    }

    #[test]
    fn local_file_rejects_traversal_links_binary_and_caps() {
        let root = temp_dir("local");
        fs::write(
            root.join("index.html"),
            "<html><head><title>Local</title></head><body><h1>Hi</h1></body></html>",
        )
        .unwrap();
        let page = load_target(Some(&root), "index.html");
        assert!(page.ok(), "err={}", page.error);
        assert_eq!(page.kind, PreviewKind::LocalFile);
        assert_eq!(page.title, "Local");
        assert!(page.lines.iter().any(|l| l.text == "Hi"));
        for bad in [
            "",
            "../outside.html",
            "/etc/passwd",
            ".git/config",
            ".GIT/config",
            "target/new.html",
            "missing.html",
        ] {
            let p = load_target(Some(&root), bad);
            assert!(!p.ok(), "should fail {:?}", bad);
        }
        let outside = temp_dir("outside");
        fs::write(outside.join("secret.html"), "secret").unwrap();
        let abs = outside.join("secret.html");
        assert!(
            load_target(Some(&root), &abs.to_string_lossy())
                .error
                .contains("relative")
        );
        fs::write(root.join("bin.html"), [0u8, 1, 2, 3]).unwrap();
        assert!(
            load_target(Some(&root), "bin.html")
                .error
                .contains("binary")
        );
        let big = format!(
            "<html><body>{}</body></html>",
            "a".repeat(PREVIEW_FILE_MAX_BYTES + 64)
        );
        fs::write(root.join("big.html"), big).unwrap();
        let p = load_target(Some(&root), "big.html");
        assert!(p.ok());
        assert!(p.truncated);
        assert!(p.bytes <= PREVIEW_FILE_MAX_BYTES);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("index.html"), root.join("alias.html")).unwrap();
            let p = load_target(Some(&root), "alias.html");
            assert!(p.error.contains("symbolic link"), "err={}", p.error);
        }
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn http_fetch_handles_local_page_error_redirects_and_chunked() {
        let (port, handle) = serve_pairs(vec![
            (
                "/ok".into(),
                http_response(
                    "200 OK",
                    "",
                    "<html><head><title>Dev Page</title></head><body><h1>Hello</h1><p>World</p></body></html>",
                ),
            ),
            ("/missing".into(), http_response("404 Not Found", "", "no")),
        ]);
        let page = load_target(None, &format!("http://127.0.0.1:{}/ok", port));
        assert!(page.ok(), "err={}", page.error);
        assert_eq!(page.status, Some(200));
        assert_eq!(page.kind, PreviewKind::LoopbackHttp);
        assert_eq!(page.title, "Dev Page");
        assert!(page.lines.iter().any(|l| l.text == "Hello"));
        if let Some(first) = page.lines.first() {
            assert_eq!(first.kind, PreviewLineKind::Heading);
        }
        let missing = load_target(None, &format!("http://127.0.0.1:{}/missing", port));
        assert!(!missing.ok());
        assert_eq!(missing.status, Some(404));
        assert!(missing.error.contains("HTTP 404"));
        handle.join().unwrap();

        let (port2, handle2) = serve_pairs(vec![(
            "/go".into(),
            "HTTP/1.1 302 Found\r\nLocation: http://example.com/\r\nContent-Length: 0\r\n\r\n"
                .into(),
        )]);
        let bad = load_target(None, &format!("http://127.0.0.1:{}/go", port2));
        assert!(!bad.ok());
        assert!(bad.error.contains("Redirect refused"), "err={}", bad.error);
        handle2.join().unwrap();

        let (port3, handle3) = serve_pairs(vec![
            (
                "/go".into(),
                "HTTP/1.1 302 Found\r\nLocation: /ok\r\nContent-Length: 0\r\n\r\n".into(),
            ),
            ("/ok".into(), http_response("200 OK", "", "<p>followed</p>")),
        ]);
        let followed = load_target(None, &format!("http://127.0.0.1:{}/go", port3));
        assert!(followed.ok(), "err={}", followed.error);
        assert!(followed.lines.iter().any(|l| l.text == "followed"));
        handle3.join().unwrap();

        let (port4, handle4) = serve_pairs(vec![(
            "/chunk".into(),
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n".into(),
        )]);
        let chunk = load_target(None, &format!("http://127.0.0.1:{}/chunk", port4));
        assert!(chunk.ok(), "err={}", chunk.error);
        assert!(chunk.lines.iter().any(|l| l.text == "hello"));
        handle4.join().unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_port = listener.local_addr().unwrap().port();
        drop(listener);
        let down = load_target(None, &format!("http://127.0.0.1:{}/", dead_port));
        assert!(!down.ok());
        assert!(
            down.error.contains("not running") || down.error.contains("refused"),
            "err={}",
            down.error
        );
    }

    #[test]
    fn http_fetch_rejects_3xx_without_location_and_caps_total_read_time() {
        let (port, handle) = serve_pairs(vec![(
            "/noloc".into(),
            "HTTP/1.1 302 Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
        )]);
        let noloc = load_target(None, &format!("http://127.0.0.1:{}/noloc", port));
        assert!(!noloc.ok());
        assert!(
            noloc.error.contains("redirect location"),
            "err={}",
            noloc.error
        );
        handle.join().unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let trickle = std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut req = [0u8; 1024];
            let _ = stream.read(&mut req);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 200\r\nConnection: close\r\n\r\n",
            );
            let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(100)));
            // Trickle longer than the fetch timeout so a stuck read can never
            // pass the elapsed-time cap by finishing the response.
            for _ in 0..30 {
                if stream.write_all(b"x").is_err() {
                    break;
                }
                let _ = stream.flush();
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        });
        let started = std::time::Instant::now();
        let page = load_target(None, &format!("http://127.0.0.1:{}/trickle", addr.port()));
        let elapsed = started.elapsed();
        assert!(!page.ok(), "trickled body should time out");
        assert!(page.error.contains("did not answer"), "err={}", page.error);
        // The cap must hold with a wide margin for Windows timer granularity
        // (the server keeps trickling for 6 s, so an uncapped read cannot pass).
        assert!(
            elapsed < std::time::Duration::from_millis(PREVIEW_TIMEOUT_MS + 2500),
            "elapsed={:?}",
            elapsed
        );
        trickle.join().unwrap();
    }

    #[test]
    fn html_render_strips_script_style_and_decodes_entities() {
        let html = r#"<html><head><title>My &amp; Page</title><style>body{color:red}</style><script>alert("xss")</script><!-- hidden --></head><body><h1>Hello &lt;world&gt;</h1><p>One &amp; two &#35;3</p><ul><li>First</li><li>Second</li></ul><a href="/next?a=1&amp;b=2">Next page</a><br><input placeholder="Email"><img alt="Logo"></body></html>"#;
        let (title, lines, _trunc) = render_html(html);
        assert_eq!(title, "My & Page");
        assert!(
            lines
                .iter()
                .any(|l| l.kind == PreviewLineKind::Heading && l.text == "Hello <world>")
        );
        assert!(lines.iter().any(|l| l.text == "One & two #3"));
        assert!(lines.iter().any(|l| l.text == "• First"));
        assert!(lines.iter().any(|l| l.text == "• Second"));
        assert!(lines.iter().any(|l| l.text.contains("Next page")
            && l.text.contains("→ /next?a=1&b=2")
            && l.kind == PreviewLineKind::Link));
        assert!(lines.iter().any(|l| l.text == "[input: Email]"));
        assert!(lines.iter().any(|l| l.text == "[image: Logo]"));
        let all = lines
            .iter()
            .map(|l| l.text.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!all.contains("xss"));
        assert!(!all.contains("color:red"));
        assert!(!all.contains("hidden"));
    }

    #[test]
    fn candidates_detect_scripts_ports_and_local_files() {
        let root = temp_dir("cand");
        fs::write(root.join("index.html"), "<html><body>hi</body></html>").unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"scripts":{"dev":"vite --port 5199","start":"next dev","test":"vitest","api":"node server.js --port=8088","serve":"npx serve -p 5055"}}"#,
        )
        .unwrap();
        let list = candidates(&root);
        assert!(
            list.iter()
                .any(|c| c.target == "index.html" && c.label.contains("local file"))
        );
        assert!(
            list.iter()
                .any(|c| c.target == "http://127.0.0.1:5199/" && c.label.contains("\"dev\""))
        );
        assert!(
            list.iter()
                .any(|c| c.target == "http://127.0.0.1:3000/" && c.label.contains("\"start\"")),
            "list={:?}",
            list
        );
        assert!(list.iter().any(|c| c.target == "http://127.0.0.1:8088/"));
        assert!(list.iter().any(|c| c.target == "http://127.0.0.1:5055/"));
        assert!(!list.iter().any(|c| c.label.contains("\"test\"")));
        assert!(
            list.iter()
                .any(|c| c.target == "http://127.0.0.1:5173/"
                    && c.label.contains("Common local port"))
        );
        assert!(list.len() <= 12);
        assert_eq!(port_in_script("vite --port 5173"), Some(5173));
        assert_eq!(port_in_script("PORT=4321 node app.js"), Some(4321));
        assert_eq!(port_in_script("serve -p=8080"), Some(8080));
        assert_eq!(port_in_script("node app.js --port=70000"), None);
        // Missing or bad package.json must not panic.
        let empty = temp_dir("empty");
        let list = candidates(&empty);
        assert!(
            list.iter()
                .all(|c| c.target.starts_with("http://127.0.0.1:"))
        );
        fs::write(empty.join("package.json"), "{bad").unwrap();
        assert!(!candidates(&empty).is_empty());
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&empty);
    }
}
