use crate::config;
use crate::peers;
use crate::util::now_ms;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// Plain HTTP POST with a JSON body and optional extra headers; returns the status
/// code and body of any HTTP reply.
pub(crate) fn http_post_headers(
    url: &str,
    body: &str,
    timeout_ms: u64,
    headers: &[(&str, String)],
) -> Result<(u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "only http:// addresses are supported".to_string())?;
    let (hostport, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{}", p)),
        None => (rest, "/".to_string()),
    };
    let addr = hostport
        .to_socket_addrs()
        .map_err(|e| format!("resolve: {}", e))?
        .next()
        .ok_or_else(|| "cannot resolve".to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1500))
        .map_err(|e| format!("connect: {}", e))?;
    let wait = Duration::from_millis(timeout_ms.clamp(500, 30_000));
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(wait));
    let mut extra = String::new();
    for (name, value) in headers {
        let clean: String = value
            .chars()
            .filter(|c| c.is_ascii_graphic())
            .take(256)
            .collect();
        extra.push_str(&format!("{}: {}\r\n", name, clean));
    }
    let req = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: BuffDeck/{}\r\nContent-Type: application/json\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
        path,
        hostport,
        config::VERSION,
        extra,
        body.len(),
        body
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write: {}", e))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("read: {}", e))?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "bad response".to_string())?;
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status == 0 {
        return Err(format!(
            "peer returned {}",
            head.lines().next().unwrap_or("an error")
        ));
    }
    Ok((status, b.trim().to_string()))
}

/// Sign and POST raw bytes to a paired peer (used by `/msg-file` uploads).
pub(crate) fn signed_post_bytes(
    url: &str,
    body: &[u8],
    timeout_ms: u64,
    peer: &str,
    sender: &str,
) -> Result<(u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "only http:// addresses are supported".to_string())?;
    let (hostport, path_q) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{}", p)),
        None => (rest, "/".to_string()),
    };
    let path = path_q.split('?').next().unwrap_or("/").to_string();
    let addr = hostport
        .to_socket_addrs()
        .map_err(|e| format!("resolve: {}", e))?
        .next()
        .ok_or_else(|| "cannot resolve".to_string())?;
    let list = peers::load_peers();
    let Some(record) = peers::find_peer(&list, peer) else {
        return Err(format!("{} is not paired", peer.trim()));
    };
    let Some(key) = peers::peer_key(record) else {
        return Err(format!("{} has no valid paired key", peer.trim()));
    };
    let ts = now_ms();
    let nonce: String = peers::random_bytes(16)
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect();
    let sig = peers::sign(&key, "POST", &path, ts, &nonce, body);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1500))
        .map_err(|e| format!("connect: {}", e))?;
    let wait = Duration::from_millis(timeout_ms.clamp(500, 30_000));
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(wait));
    let head = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: BuffDeck/{}\r\nContent-Type: application/octet-stream\r\nX-BuffDeck-Peer: {}\r\nX-BuffDeck-Ts: {}\r\nX-BuffDeck-Nonce: {}\r\nX-BuffDeck-Sig: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        path_q,
        hostport,
        config::VERSION,
        sender,
        ts,
        nonce,
        sig,
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .map_err(|e| format!("write: {}", e))?;
    stream
        .write_all(body)
        .map_err(|e| format!("write: {}", e))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("read: {}", e))?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "bad response".to_string())?;
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status == 0 {
        return Err("peer returned an error".to_string());
    }
    Ok((status, b.trim().to_string()))
}

/// Unsigned JSON POST (used only for `/pair/complete`, which exchanges the pairing secret).
pub(crate) fn post_json_plain(
    url: &str,
    body: &str,
    timeout_ms: u64,
) -> Result<(u16, String), String> {
    http_post_headers(url, body, timeout_ms, &[])
}

/// Sign and POST a request to a paired peer: HMAC-SHA256 over method, path, timestamp,
/// nonce, and body, sent with `X-BuffDeck-Peer`, `X-BuffDeck-Ts`, `X-BuffDeck-Nonce`,
/// and `X-BuffDeck-Sig`. `peer` is the recipient's paired name on this PC.
pub(crate) fn signed_post_status(
    url: &str,
    body: &str,
    timeout_ms: u64,
    peer: &str,
    sender: &str,
) -> Result<(u16, String), String> {
    let list = peers::load_peers();
    let Some(record) = peers::find_peer(&list, peer) else {
        return Err(format!("{} is not paired", peer.trim()));
    };
    let Some(key) = peers::peer_key(record) else {
        return Err(format!("{} has no valid paired key", peer.trim()));
    };
    let path = url
        .strip_prefix("http://")
        .and_then(|rest| rest.split_once('/'))
        .map(|(_, p)| format!("/{}", p.split('?').next().unwrap_or(p)))
        .unwrap_or_else(|| "/".to_string());
    let ts = now_ms();
    let nonce = peers::random_bytes(16)
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>();
    let sig = peers::sign(&key, "POST", &path, ts, &nonce, body.as_bytes());
    let headers = [
        ("X-BuffDeck-Peer", sender.to_string()),
        ("X-BuffDeck-Ts", ts.to_string()),
        ("X-BuffDeck-Nonce", nonce),
        ("X-BuffDeck-Sig", sig),
    ];
    http_post_headers(url, body, timeout_ms, &headers)
}

pub(crate) fn signed_post_json(
    url: &str,
    body: &str,
    timeout_ms: u64,
    peer: &str,
    sender: &str,
) -> Result<String, String> {
    let (status, b) = signed_post_status(url, body, timeout_ms, peer, sender)?;
    if status != 200 {
        if let Ok(v) = serde_json::from_str::<Value>(&b)
            && let Some(e) = v.get("error").and_then(|e| e.as_str())
        {
            return Err(e.to_string());
        }
        return Err(format!("peer returned HTTP {}", status));
    }
    Ok(b)
}
