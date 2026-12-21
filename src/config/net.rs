//! Local IP lookup and peer address normalization.

use std::net::UdpSocket;

pub fn local_ip() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let addr = sock.local_addr().ok()?;
    Some(addr.ip().to_string())
}

pub fn normalize_peer_addr(input: &str, default_port: u16) -> Option<String> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    let s = s
        .strip_prefix("http://")
        .or_else(|| s.strip_prefix("https://"))
        .unwrap_or(s);
    let hostport = s.split('/').next().unwrap_or(s).trim();
    if hostport.is_empty() || hostport.contains(char::is_whitespace) {
        return None;
    }
    if hostport.contains(':') {
        let (host, port) = hostport.rsplit_once(':')?;
        if host.is_empty() || port.parse::<u16>().ok().filter(|p| *p > 0).is_none() {
            return None;
        }
        Some(format!("{}:{}", host, port))
    } else {
        Some(format!("{}:{}", hostport, default_port))
    }
}
