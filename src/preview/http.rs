//! Loopback HTTP fetch: one GET with a deadline, loopback redirects, and
//! chunked decoding.

use super::*;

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

pub(super) struct RawResponse {
    pub(super) status: u16,
    pub(super) reason: String,
    pub(super) content_type: String,
    pub(super) body: Vec<u8>,
    pub(super) truncated: bool,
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

pub(super) fn http_get(url: &LoopbackUrl, redirects_left: u8) -> Result<RawResponse, String> {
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
