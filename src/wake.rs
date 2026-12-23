//! Wake-on-LAN: magic packet builder, UDP sender and saved MAC store.
//!
//! The packet builder and sender are pure enough to test offline by passing
//! the send closure. Saved MACs live in BuffDeck's own config folder, never in
//! another app's data.

use std::collections::BTreeMap;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};

pub const WAKE_PORTS: [u16; 2] = [9, 7];

#[derive(Clone, Debug, Default)]
pub struct WakeResult {
    pub ok: bool,
    pub mac: String,
    pub port: Option<u16>,
    pub broadcast: String,
    pub error: String,
}

/// Parse a MAC address with `:`, `-` or no separators into 6 bytes.
pub fn parse_mac(raw: &str) -> Result<[u8; 6], String> {
    let s = raw.trim();
    let bad = || {
        format!(
            "Bad MAC address \"{}\". Use AA:BB:CC:DD:EE:FF, AA-BB-CC-DD-EE-FF or AABBCCDDEEFF.",
            s
        )
    };
    if s.is_empty() {
        return Err(
            "Bad MAC address: it is empty. Use AA:BB:CC:DD:EE:FF, AA-BB-CC-DD-EE-FF or AABBCCDDEEFF."
                .into(),
        );
    }
    if !s.is_ascii() {
        return Err(bad());
    }
    let groups: Vec<&str> = if s.len() == 17 && (s.contains(':') || s.contains('-')) {
        let sep = if s.contains(':') { ':' } else { '-' };
        let seps: Vec<char> = s.chars().filter(|c| *c == ':' || *c == '-').collect();
        if seps.len() != 5 || seps.iter().any(|c| *c != sep) {
            return Err(bad());
        }
        let parts: Vec<&str> = s.split(sep).collect();
        if parts.len() != 6 || parts.iter().any(|p| p.len() != 2) {
            return Err(bad());
        }
        parts
    } else if s.len() == 12 {
        (0..6).map(|i| &s[i * 2..i * 2 + 2]).collect()
    } else {
        return Err(bad());
    };
    let mut out = [0u8; 6];
    for (i, g) in groups.iter().enumerate() {
        if !g.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(bad());
        }
        out[i] = u8::from_str_radix(g, 16).map_err(|_| bad())?;
    }
    Ok(out)
}

/// Canonical display form `AA:BB:CC:DD:EE:FF`.
pub fn format_mac(bytes: &[u8; 6]) -> String {
    bytes
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(":")
}

pub fn normalize_mac(raw: &str) -> Option<String> {
    parse_mac(raw).ok().map(|b| format_mac(&b))
}

fn packet_from_bytes(mac: &[u8; 6]) -> Vec<u8> {
    let mut out = vec![0xFFu8; 6];
    for _ in 0..16 {
        out.extend_from_slice(mac);
    }
    out
}

/// Build the 102-byte Wake-on-LAN magic packet: 6 bytes of 0xFF then the
/// target MAC 16 times. Accepts `:`, `-` or no separators.
#[allow(dead_code)] // pure builder kept as the public packet API and tested offline
pub fn build_magic_packet(mac: &str) -> Result<Vec<u8>, String> {
    let bytes = parse_mac(mac)?;
    Ok(packet_from_bytes(&bytes))
}

fn ipv4_octets(s: &str) -> Option<[u8; 4]> {
    let ip: Ipv4Addr = s.trim().parse().ok()?;
    Some(ip.octets())
}

/// Subnet broadcast address for an interface, or 255.255.255.255 if unknown.
pub fn broadcast_for(ip: &str, prefix: u8) -> Ipv4Addr {
    let Some(o) = ipv4_octets(ip) else {
        return Ipv4Addr::BROADCAST;
    };
    let prefix = if prefix == 0 || prefix > 32 {
        24
    } else {
        prefix
    };
    let bits = u32::from_be_bytes(o);
    let mask = if prefix == 32 {
        u32::MAX
    } else {
        !0u32 << (32 - prefix)
    };
    Ipv4Addr::from((bits | !mask).to_be_bytes())
}

/// Send the magic packet to the chosen interface broadcast address. Port 9 is
/// tried first and port 7 is the fallback. The `send` closure does the real
/// UDP send so tests stay offline.
pub fn wake_with<F>(mac: &str, local_ip: &str, prefix: u8, mut send: F) -> WakeResult
where
    F: FnMut(&[u8], SocketAddr) -> Result<(), String>,
{
    let bytes = match parse_mac(mac) {
        Ok(b) => b,
        Err(e) => {
            return WakeResult {
                mac: mac.trim().to_string(),
                error: e,
                ..Default::default()
            };
        }
    };
    let canonical = format_mac(&bytes);
    let packet = packet_from_bytes(&bytes);
    let broadcast = broadcast_for(local_ip, prefix);
    let mut errors = Vec::new();
    for port in WAKE_PORTS {
        let addr = SocketAddr::new(IpAddr::V4(broadcast), port);
        match send(&packet, addr) {
            Ok(()) => {
                return WakeResult {
                    ok: true,
                    mac: canonical,
                    port: Some(port),
                    broadcast: broadcast.to_string(),
                    error: String::new(),
                };
            }
            Err(e) => errors.push(format!("UDP port {}: {}", port, e)),
        }
    }
    WakeResult {
        ok: false,
        mac: canonical,
        port: None,
        broadcast: broadcast.to_string(),
        error: format!("Could not send magic packet: {}", errors.join("; ")),
    }
}

fn udp_broadcast_send(packet: &[u8], addr: SocketAddr) -> Result<(), String> {
    let sock =
        UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("cannot open UDP socket: {}", e))?;
    sock.set_broadcast(true)
        .map_err(|e| format!("cannot enable broadcast: {}", e))?;
    sock.send_to(packet, addr)
        .map(|_| ())
        .map_err(|e| format!("send error: {}", e))
}

/// Wake a device on the local LAN broadcast address.
pub fn wake(mac: &str) -> WakeResult {
    let local_ip = crate::config::local_ip().unwrap_or_default();
    wake_with(mac, &local_ip, 24, udp_broadcast_send)
}

/// Plain result line for the UI: what was sent, or the exact error.
pub fn wake_message(r: &WakeResult) -> String {
    if r.ok {
        format!(
            "Sent magic packet to {} on UDP port {} (broadcast {}).",
            r.mac,
            r.port.unwrap_or(WAKE_PORTS[0]),
            r.broadcast
        )
    } else {
        r.error.clone()
    }
}

pub fn macs_path() -> PathBuf {
    crate::config::buffdeck_home().join("network_macs.json")
}

/// Read saved IP -> MAC entries from a file. Missing or bad JSON gives an empty map.
pub fn load_macs_from(path: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return out;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return out;
    };
    let Some(obj) = v
        .get("macs")
        .and_then(|m| m.as_object())
        .or_else(|| v.as_object())
    else {
        return out;
    };
    for (ip, mac) in obj {
        if let Some(m) = mac.as_str()
            && let Some(norm) = normalize_mac(m)
        {
            out.insert(ip.trim().to_string(), norm);
        }
    }
    out
}

pub fn load_macs() -> BTreeMap<String, String> {
    load_macs_from(&macs_path())
}

pub fn save_macs_to(path: &Path, macs: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::json!({ "version": 1, "macs": macs });
    let text = serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())?;
    Ok(path.to_path_buf())
}

#[allow(dead_code)] // default-path wrapper; tests use save_macs_to with a temp path
pub fn save_macs(macs: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    save_macs_to(&macs_path(), macs)
}

/// Merge seen IP -> MAC entries into the saved map. Existing saved entries
/// are never dropped, and a changed MAC for the same IP is updated.
#[cfg_attr(not(test), allow(dead_code))]
pub fn merge_saved_macs(seen: &[(String, String)], macs: &mut BTreeMap<String, String>) -> bool {
    let mut changed = false;
    for (ip, raw) in seen {
        let ip = ip.trim();
        if ip.is_empty() {
            continue;
        }
        if let Some(norm) = normalize_mac(raw)
            && macs.get(ip).map(|m| m != &norm).unwrap_or(true)
        {
            macs.insert(ip.to_string(), norm);
            changed = true;
        }
    }
    changed
}

/// Turn a typed IP or MAC into a canonical MAC. A typed IP needs a saved MAC.
pub fn resolve_wake_target(raw: &str, macs: &BTreeMap<String, String>) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("Type an IP or MAC address to wake.".into());
    }
    if s.parse::<Ipv4Addr>().is_ok() {
        return macs.get(s).cloned().ok_or_else(|| {
            format!(
                "No saved MAC for {}. Use a MAC address or add it to network_macs.json.",
                s
            )
        });
    }
    parse_mac(s).map(|b| format_mac(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_macs_path() -> std::path::PathBuf {
        std::env::temp_dir()
            .join(format!("buffdeck-wake-test-{}", std::process::id()))
            .join("network_macs.json")
    }

    #[test]
    fn magic_packet_exact_bytes_and_spellings() {
        let mac = [0x60, 0xCF, 0x84, 0xA9, 0xFA, 0xA0];
        let mut expect = vec![0xFFu8; 6];
        for _ in 0..16 {
            expect.extend_from_slice(&mac);
        }
        let colon = build_magic_packet("60:cf:84:a9:fa:a0").unwrap();
        assert_eq!(colon, expect);
        assert_eq!(colon.len(), 102);
        assert!(colon[..6].iter().all(|b| *b == 0xFF));
        for i in 0..16 {
            assert_eq!(&colon[6 + i * 6..12 + i * 6], &mac);
        }
        assert_eq!(build_magic_packet("60-CF-84-A9-FA-A0").unwrap(), expect);
        assert_eq!(build_magic_packet("60CF84A9FAA0").unwrap(), expect);
    }

    #[test]
    fn magic_packet_rejects_bad_mac() {
        for bad in [
            "",
            "60:CF:84:A9:FA",
            "60:CF:84:A9:FA:A0:11",
            "60:CF:84:A9:FA:ZZ",
            "60.CF.84.A9.FA.A0",
            "60:CF:84-A9:FA:A0",
            "60 CF 84 A9 FA A0",
        ] {
            let err = build_magic_packet(bad).unwrap_err();
            assert!(!err.is_empty(), "bad MAC {:?} must be rejected", bad);
        }
        assert!(
            build_magic_packet("60:CF:84:A9:FA:ZZ")
                .unwrap_err()
                .contains("Bad MAC")
        );
    }

    #[test]
    fn wake_sends_to_port_9_on_interface_broadcast() {
        let mac = "60:CF:84:A9:FA:A0";
        let mut sends: Vec<(Vec<u8>, SocketAddr)> = Vec::new();
        let r = wake_with(mac, "10.0.0.168", 24, |p, a| {
            sends.push((p.to_vec(), a));
            Ok(())
        });
        assert!(r.ok);
        assert_eq!(r.mac, mac);
        assert_eq!(r.port, Some(9));
        assert_eq!(r.broadcast, "10.0.0.255");
        assert_eq!(sends.len(), 1);
        assert_eq!(sends[0].1, "10.0.0.255:9".parse::<SocketAddr>().unwrap());
        assert_eq!(sends[0].0, build_magic_packet(mac).unwrap());
        assert!(r.error.is_empty());
    }

    #[test]
    fn wake_falls_back_to_port_7_when_port_9_fails() {
        let mut ports = Vec::new();
        let r = wake_with("d8-80-83-a4-fa-5b", "10.0.0.168", 24, |_, a| {
            ports.push(a.port());
            if a.port() == 9 {
                Err("port 9 blocked".into())
            } else {
                Ok(())
            }
        });
        assert!(r.ok);
        assert_eq!(r.port, Some(7));
        assert_eq!(ports, vec![9, 7]);
        assert_eq!(r.mac, "D8:80:83:A4:FA:5B");
    }

    #[test]
    fn wake_reports_error_when_sending_fails() {
        let r = wake_with("d8:80:83:a4:fa:5b", "10.0.0.168", 24, |_, a| {
            Err(format!("send failed on {}", a.port()))
        });
        assert!(!r.ok);
        assert_eq!(r.port, None);
        assert!(r.error.contains("port 9"));
        assert!(r.error.contains("port 7"));
        assert!(r.error.contains("send failed"));
        assert_eq!(wake_message(&r), r.error);
        let bad = wake_with("nope", "10.0.0.168", 24, |_, _| panic!("must not send"));
        assert!(!bad.ok);
        assert!(bad.error.contains("Bad MAC"));
    }

    #[test]
    fn saved_macs_survive_rescan_and_never_drop() {
        let mut macs: BTreeMap<String, String> = BTreeMap::new();
        macs.insert("10.0.0.168".into(), "AA:AA:AA:AA:AA:AA".into());
        macs.insert("10.0.0.184".into(), "60:CF:84:A9:FA:A0".into());
        let seen = vec![("10.0.0.168".to_string(), "d8-80-83-a4-fa-5b".to_string())];
        let changed = merge_saved_macs(&seen, &mut macs);
        assert!(changed);
        assert_eq!(macs.get("10.0.0.168").unwrap(), "D8:80:83:A4:FA:5B");
        assert_eq!(macs.get("10.0.0.184").unwrap(), "60:CF:84:A9:FA:A0");
        assert!(!merge_saved_macs(&[], &mut macs));
        assert_eq!(macs.len(), 2);
        let same = vec![("10.0.0.184".to_string(), "60-CF-84-A9-FA-A0".to_string())];
        assert!(!merge_saved_macs(&same, &mut macs));
        assert_eq!(macs.get("10.0.0.184").unwrap(), "60:CF:84:A9:FA:A0");
    }

    #[test]
    fn saved_macs_round_trip_in_buffdeck_config_path() {
        let path = temp_macs_path();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        let mut macs = BTreeMap::new();
        macs.insert("10.0.0.184".to_string(), "60-CF-84-A9-FA-A0".to_string());
        macs.insert("10.0.0.168".to_string(), "d8:80:83:a4:fa:5b".to_string());
        let saved = save_macs_to(&path, &macs).unwrap();
        assert_eq!(saved, path);
        let got = load_macs_from(&path);
        assert_eq!(got.get("10.0.0.184").unwrap(), "60:CF:84:A9:FA:A0");
        assert_eq!(got.get("10.0.0.168").unwrap(), "D8:80:83:A4:FA:5B");
        let text = std::fs::read_to_string(&path).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v.get("version").and_then(|x| x.as_u64()), Some(1));
        assert!(v.get("macs").and_then(|m| m.as_object()).is_some());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn saved_macs_missing_or_corrupt_is_empty() {
        let dir = std::env::temp_dir().join(format!("buffdeck-wake-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("network_macs.json");
        assert!(load_macs_from(&path).is_empty());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "{ not json").unwrap();
        assert!(load_macs_from(&path).is_empty());
        std::fs::write(
            &path,
            "{\"macs\":{\"10.0.0.9\":\"nope\",\"10.0.0.8\":\"AA-BB-CC-DD-EE-FF\"}}",
        )
        .unwrap();
        let got = load_macs_from(&path);
        assert_eq!(got.len(), 1);
        assert_eq!(got.get("10.0.0.8").unwrap(), "AA:BB:CC:DD:EE:FF");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn typed_ip_or_mac_resolves_with_saved_mac() {
        let mut macs = BTreeMap::new();
        macs.insert("10.0.0.184".into(), "60:CF:84:A9:FA:A0".into());
        assert_eq!(
            resolve_wake_target("10.0.0.184", &macs).unwrap(),
            "60:CF:84:A9:FA:A0"
        );
        assert_eq!(
            resolve_wake_target("60-cf-84-a9-fa-a0", &macs).unwrap(),
            "60:CF:84:A9:FA:A0"
        );
        assert!(
            resolve_wake_target("10.0.0.99", &macs)
                .unwrap_err()
                .contains("No saved MAC")
        );
        assert!(
            resolve_wake_target("nope", &macs)
                .unwrap_err()
                .contains("Bad MAC")
        );
        assert!(
            resolve_wake_target("  ", &macs)
                .unwrap_err()
                .contains("Type an IP or MAC")
        );
    }
}
