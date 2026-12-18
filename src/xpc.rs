//! Cross-PC coordination helpers: one coordinator lease and per-peer bus
//! cursors. No network code here: the control layer wires these into signed
//! LAN requests. The lease is local state that is also published on the bus
//! (topic `coordinator`) so paired PCs converge on the same holder.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

static XPC_LOCK: Mutex<()> = Mutex::new(());

/// Default coordinator lease length (30 s, renewed by the holder every ~10 s).
pub const LEASE_TTL_MS: i64 = 30_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinatorLease {
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub until_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct CursorFile {
    #[serde(default)]
    peers: std::collections::BTreeMap<String, u64>,
}

pub fn lease_path() -> PathBuf {
    crate::config::buffdeck_home().join("coordinator.json")
}

pub fn cursors_path() -> PathBuf {
    crate::config::buffdeck_home().join("peer_cursors.json")
}

fn write_private(path: &PathBuf, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    fs::write(&tmp, body.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

fn clean_owner(raw: &str) -> String {
    raw.trim().chars().take(80).collect()
}

/// Load the stored coordinator lease, if any.
pub fn load_lease() -> Option<CoordinatorLease> {
    let text = fs::read_to_string(lease_path()).ok()?;
    let lease: CoordinatorLease = serde_json::from_str(&text).ok()?;
    if lease.owner.trim().is_empty() {
        None
    } else {
        Some(lease)
    }
}

fn save_lease(lease: &CoordinatorLease) -> Result<(), String> {
    let body = serde_json::to_string_pretty(lease).map_err(|e| e.to_string())?;
    write_private(&lease_path(), &body)
}

/// True while the lease holder still owns the role at `now`.
pub fn lease_active(lease: Option<&CoordinatorLease>, now: i64) -> bool {
    lease.is_some_and(|l| !l.owner.trim().is_empty() && l.until_ms > now)
}

/// Who may claim or renew now: anyone when the lease is free or expired,
/// or the current holder. When `owner` matches the stored holder it is true.
pub fn can_claim(lease: Option<&CoordinatorLease>, owner: &str, now: i64) -> bool {
    let owner = clean_owner(owner);
    if owner.is_empty() {
        return false;
    }
    match lease {
        Some(l) if lease_active(Some(l), now) => clean_owner(&l.owner) == owner,
        _ => true,
    }
}

/// Claim the coordinator role: succeeds when the lease is free or expired,
/// or when the caller already holds it (then it renews). Returns the lease.
pub fn claim(owner: &str, now: i64, ttl_ms: i64) -> Result<CoordinatorLease, String> {
    let _guard = XPC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let owner = clean_owner(owner);
    if owner.is_empty() {
        return Err("coordinator needs an owner name".into());
    }
    let ttl = ttl_ms.max(1_000);
    let cur = load_lease();
    if !can_claim(cur.as_ref(), &owner, now) {
        let holder = cur
            .as_ref()
            .map(|l| l.owner.clone())
            .unwrap_or_else(|| "another PC".into());
        return Err(format!("coordinator is held by {}", holder));
    }
    let lease = CoordinatorLease {
        owner,
        until_ms: now.saturating_add(ttl),
    };
    save_lease(&lease)?;
    Ok(lease)
}

/// Renew a held lease. Refused when another active holder owns it.
pub fn renew(owner: &str, now: i64, ttl_ms: i64) -> Result<CoordinatorLease, String> {
    let _guard = XPC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let owner = clean_owner(owner);
    let cur = load_lease();
    let Some(cur) = cur else {
        return Err("no coordinator lease; claim first".into());
    };
    if clean_owner(&cur.owner) != owner {
        return Err(format!("coordinator is held by {}", cur.owner));
    }
    let lease = CoordinatorLease {
        owner,
        until_ms: now.saturating_add(ttl_ms.max(1_000)),
    };
    save_lease(&lease)?;
    Ok(lease)
}

/// Release the lease if `owner` holds it. True when a lease was released.
pub fn release(owner: &str, now: i64) -> bool {
    let _guard = XPC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let owner = clean_owner(owner);
    let Some(cur) = load_lease() else {
        return false;
    };
    if clean_owner(&cur.owner) != owner || !lease_active(Some(&cur), now) {
        return false;
    }
    let _ = fs::remove_file(lease_path());
    true
}

/// Merge a lease heard on the bus: keep whichever has the later `until_ms`
/// for an active lease (or adopt a newer expiry). Returns true when saved.
/// Longest a remote lease may run ahead of this PC's clock. A peer cannot
/// pin the coordinator role forever with a huge `until_ms`.
pub const REMOTE_LEASE_SKEW_MS: i64 = 5_000;

/// Clamp a remote lease expiry to `now + LEASE_TTL_MS + REMOTE_LEASE_SKEW_MS`.
pub fn clamp_lease_until(until_ms: i64, now: i64) -> i64 {
    until_ms.clamp(0, now.saturating_add(LEASE_TTL_MS + REMOTE_LEASE_SKEW_MS))
}

/// True when `owner` belongs to `peer`: the owner label must start with the
/// authenticated peer name and a `/` (for example `PC-B/a2`).
pub fn lease_owner_matches_peer(peer: &str, owner: &str) -> bool {
    let peer = peer.trim();
    let owner = clean_owner(owner);
    if peer.is_empty() {
        return false;
    }
    let prefix = format!("{}/", peer.to_ascii_lowercase());
    owner.to_ascii_lowercase().starts_with(&prefix)
}

/// Apply a coordinator lease from a paired peer. The owner must belong to
/// that peer and the expiry is clamped near now.
pub fn apply_remote_lease_from(peer: &str, incoming: &CoordinatorLease, now: i64) -> bool {
    if !lease_owner_matches_peer(peer, &incoming.owner) {
        return false;
    }
    apply_remote_lease(incoming, now)
}

pub fn apply_remote_lease(incoming: &CoordinatorLease, now: i64) -> bool {
    let _guard = XPC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let incoming = CoordinatorLease {
        owner: clean_owner(&incoming.owner),
        until_ms: clamp_lease_until(incoming.until_ms, now),
    };
    if incoming.owner.is_empty() || incoming.until_ms <= now {
        return false;
    }
    let cur = load_lease();
    if cur
        .as_ref()
        .is_some_and(|c| lease_active(Some(c), now) && c.until_ms >= incoming.until_ms)
    {
        return false;
    }
    save_lease(&incoming).is_ok()
}

fn load_cursors() -> CursorFile {
    fs::read_to_string(cursors_path())
        .ok()
        .and_then(|t| serde_json::from_str::<CursorFile>(&t).ok())
        .unwrap_or_default()
}

fn save_cursors(c: &CursorFile) -> Result<(), String> {
    let body = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    write_private(&cursors_path(), &body)
}

/// Last bus sequence pulled from `peer` (0 when never pulled).
pub fn cursor_for(peer: &str) -> u64 {
    let _guard = XPC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_cursors().peers.get(peer.trim()).copied().unwrap_or(0)
}

/// Set the cursor for `peer` to `seq`. Never moves backwards.
pub fn set_cursor(peer: &str, seq: u64) -> Result<u64, String> {
    let _guard = XPC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let key = peer.trim();
    if key.is_empty() {
        return Err("peer name is empty".into());
    }
    let mut c = load_cursors();
    let cur = c.peers.get(key).copied().unwrap_or(0);
    let next = cur.max(seq);
    c.peers.insert(key.to_string(), next);
    save_cursors(&c)?;
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_home<T>(tag: &str, f: impl FnOnce() -> T) -> T {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!(
            "bd_xpc_test_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let prev = std::env::var_os("BUFFDECK_HOME");
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let out = f();
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&home);
        out
    }

    #[test]
    fn lease_claim_blocks_others_then_expires_and_renews() {
        with_home("lease", || {
            let now = 1_700_000_000_000i64;
            assert!(load_lease().is_none());
            assert!(can_claim(None, "linux/a1", now));
            let l = claim("linux/a1", now, LEASE_TTL_MS).unwrap();
            assert_eq!(l.owner, "linux/a1");
            assert_eq!(l.until_ms, now + LEASE_TTL_MS);
            assert!(lease_active(load_lease().as_ref(), now + 1));
            // Another owner is refused while the lease is active.
            let err = claim("windows/a2", now + 1_000, LEASE_TTL_MS).unwrap_err();
            assert!(err.contains("held by linux/a1"), "{}", err);
            // The holder may claim again (renew) and renew directly.
            let l2 = claim("linux/a1", now + 10_000, LEASE_TTL_MS).unwrap();
            assert_eq!(l2.until_ms, now + 10_000 + LEASE_TTL_MS);
            let l3 = renew("linux/a1", now + 20_000, LEASE_TTL_MS).unwrap();
            assert_eq!(l3.until_ms, now + 20_000 + LEASE_TTL_MS);
            assert!(renew("windows/a2", now + 20_000, LEASE_TTL_MS).is_err());
            // After the lease expires anyone may take over.
            let later = now + 20_000 + LEASE_TTL_MS + 1;
            assert!(!lease_active(load_lease().as_ref(), later));
            assert!(can_claim(load_lease().as_ref(), "windows/a2", later));
            let l4 = claim("windows/a2", later, LEASE_TTL_MS).unwrap();
            assert_eq!(l4.owner, "windows/a2");
            // Only the holder can release it.
            assert!(!release("linux/a1", later + 1));
            assert!(release("windows/a2", later + 1));
            assert!(load_lease().is_none());
        });
    }

    #[test]
    fn remote_lease_only_moves_forward() {
        with_home("remote", || {
            let now = 1_700_000_000_000i64;
            let _ = claim("linux/a1", now, LEASE_TTL_MS).unwrap();
            // An older remote lease does not overwrite a newer local one.
            assert!(!apply_remote_lease(
                &CoordinatorLease {
                    owner: "windows/a2".into(),
                    until_ms: now + 5_000,
                },
                now,
            ));
            assert_eq!(load_lease().unwrap().owner, "linux/a1");
            // A later remote lease wins, but its expiry is clamped near now.
            assert!(apply_remote_lease(
                &CoordinatorLease {
                    owner: "windows/a2".into(),
                    until_ms: now + 90_000,
                },
                now,
            ));
            let l = load_lease().unwrap();
            assert_eq!(l.owner, "windows/a2");
            assert_eq!(l.until_ms, now + LEASE_TTL_MS + REMOTE_LEASE_SKEW_MS);
            // A huge expiry cannot pin the role forever.
            let _ = release("windows/a2", now);
            let _ = claim("linux/a1", now - 1_000, LEASE_TTL_MS);
            let _ = release("linux/a1", now);
            assert!(apply_remote_lease(
                &CoordinatorLease {
                    owner: "windows/a2".into(),
                    until_ms: i64::MAX,
                },
                now,
            ));
            assert_eq!(
                load_lease().unwrap().until_ms,
                now + LEASE_TTL_MS + REMOTE_LEASE_SKEW_MS
            );
            // A lease from another peer may only name its own owner label.
            let _ = release("windows/a2", now + 1);
            assert!(!apply_remote_lease_from(
                "PC-B",
                &CoordinatorLease {
                    owner: "linux/a1".into(),
                    until_ms: now + 90_000,
                },
                now + 2,
            ));
            assert!(load_lease().is_none());
            assert!(apply_remote_lease_from(
                "PC-B",
                &CoordinatorLease {
                    owner: "pc-b/a2".into(),
                    until_ms: now + 10_000,
                },
                now + 2,
            ));
            assert_eq!(load_lease().unwrap().owner, "pc-b/a2");
            // Expired or empty remote leases are ignored.
            assert!(!apply_remote_lease(
                &CoordinatorLease {
                    owner: "linux/a1".into(),
                    until_ms: now - 1,
                },
                now,
            ));
            assert!(!apply_remote_lease(
                &CoordinatorLease {
                    owner: "  ".into(),
                    until_ms: now + 999_999,
                },
                now,
            ));
        });
    }

    #[test]
    fn cursors_advance_only_forward() {
        with_home("cursors", || {
            assert_eq!(cursor_for("ASUS-TUF-Z790"), 0);
            assert_eq!(set_cursor("ASUS-TUF-Z790", 7).unwrap(), 7);
            assert_eq!(cursor_for("ASUS-TUF-Z790"), 7);
            // A lower value does not move it backwards.
            assert_eq!(set_cursor("ASUS-TUF-Z790", 3).unwrap(), 7);
            assert_eq!(cursor_for("ASUS-TUF-Z790"), 7);
            assert!(set_cursor("  ", 1).is_err());
            assert_eq!(cursor_for("other"), 0);
        });
    }
}
