use std::collections::HashMap;
use std::io::Read;
use std::net::TcpStream;

pub struct HttpRequest {
    pub method: String,
    /// Path without the query string.
    pub path: String,
    /// Raw query string (without `?`).
    pub query: String,
    pub headers: HashMap<String, String>,
    pub body: String,
    /// Raw body bytes (for binary endpoints such as `/msg-file`).
    pub bytes: Vec<u8>,
}

pub(crate) fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Why a request could not be read.
pub(crate) enum ReadRequestError {
    /// The request head was read, but `Content-Length` is over the limit.
    TooLarge { path: String, max: usize },
    /// Malformed, incomplete or missing request.
    Bad,
}

/// Read one HTTP request (headers + Content-Length body). Returns `None` on error/timeout.
#[allow(dead_code)] // used by tests; the server calls `read_http_request_limited`
pub fn read_http_request(stream: &mut TcpStream, max_body: usize) -> Option<HttpRequest> {
    read_http_request_with(stream, &|_, _| max_body)
}

/// Like [`read_http_request`], with a body limit that can depend on the request
/// path and headers (for example `/msg-file` allows one 25 MB file).
pub fn read_http_request_with(
    stream: &mut TcpStream,
    max_body: &dyn Fn(&str, &HashMap<String, String>) -> usize,
) -> Option<HttpRequest> {
    read_http_request_limited(stream, max_body).ok()
}

/// Like [`read_http_request_with`], but tells a body over the limit apart from
/// a bad request, so the server can answer with a 413 JSON error.
pub(crate) fn read_http_request_limited(
    stream: &mut TcpStream,
    max_body: &dyn Fn(&str, &HashMap<String, String>) -> usize,
) -> Result<HttpRequest, ReadRequestError> {
    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 8192];
    let head_end;
    loop {
        if let Some(pos) = find_bytes(&raw, b"\r\n\r\n") {
            head_end = pos;
            break;
        }
        if raw.len() > 32 * 1024 {
            return Err(ReadRequestError::Bad);
        }
        match stream.read(&mut buf) {
            Ok(0) => return Err(ReadRequestError::Bad),
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(_) => return Err(ReadRequestError::Bad),
        }
    }
    let head = String::from_utf8_lossy(&raw[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let first = lines.next().ok_or(ReadRequestError::Bad)?;
    let mut parts = first.split_whitespace();
    let method = parts.next().ok_or(ReadRequestError::Bad)?.to_string();
    let target = parts.next().ok_or(ReadRequestError::Bad)?;
    let (path_raw, query) = match target.split_once('?') {
        Some((p, q)) => (p, q.to_string()),
        None => (target, String::new()),
    };
    let path = path_raw.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let content_len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let max = max_body(&path, &headers);
    if content_len > max {
        return Err(ReadRequestError::TooLarge { path, max });
    }
    let body_start = head_end + 4;
    let mut body_bytes: Vec<u8> = raw[body_start..].to_vec();
    while body_bytes.len() < content_len {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => body_bytes.extend_from_slice(&buf[..n]),
            Err(_) => break,
        }
    }
    body_bytes.truncate(content_len);
    Ok(HttpRequest {
        method,
        path,
        query,
        headers,
        body: String::from_utf8_lossy(&body_bytes).to_string(),
        bytes: body_bytes,
    })
}
