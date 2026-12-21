//! Loopback URL validation and the system browser handoff.

use super::*;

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
