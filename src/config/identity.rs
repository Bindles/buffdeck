//! Host name, stable machine id and the public LAN beacon id.

use std::fs;

use super::paths::buffdeck_home;

pub fn hostname() -> String {
    if let Ok(v) = std::env::var("BUFFDECK_MACHINE_NAME")
        && !v.trim().is_empty()
    {
        return v.trim().to_string();
    }
    if let Ok(v) = std::env::var("COMPUTERNAME")
        && !v.trim().is_empty()
    {
        return v.trim().to_string();
    }
    for p in ["/proc/sys/kernel/hostname", "/etc/hostname"] {
        if let Ok(t) = fs::read_to_string(p) {
            let t = t.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    "this-pc".into()
}

/// Stable machine id: prefer the OS machine id, else a generated id kept in BuffDeck's config.
pub fn machine_id() -> String {
    if let Ok(v) = std::env::var("BUFFDECK_MACHINE_ID")
        && !v.trim().is_empty()
    {
        return v.trim().to_string();
    }
    if let Ok(t) = fs::read_to_string("/etc/machine-id") {
        let t = t.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    let dir = buffdeck_home();
    let path = dir.join("machine-id");
    if let Ok(t) = fs::read_to_string(&path) {
        let t = t.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    let _ = fs::create_dir_all(&dir);
    let raw = format!(
        "{:x}-{:x}-{:x}",
        crate::util::now_ms(),
        std::process::id(),
        hostname().len()
    );
    // Simple stable-enough fallback id.
    let id = format!("pc-{:016x}", simple_hash(&raw));
    let _ = fs::write(&path, &id);
    id
}

/// Public id announced on the LAN. It is a hash, so the raw machine id never leaves this PC.
pub fn beacon_id() -> String {
    format!(
        "bd-{:016x}",
        simple_hash(&format!("buffdeck-beacon:{}", machine_id()))
    )
}

fn simple_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
