//! Shared file claims with expiry: one agent claims a file path before it
//! edits, and another agent sees who holds it. Claims expire on their own so a
//! dead agent never blocks work for long. Local file plus the control/helper
//! layer; nothing here starts a chat, types a prompt, or calls an LLM.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// One process-wide lock for every claims read-modify-write.
static CLAIMS_LOCK: Mutex<()> = Mutex::new(());

/// Longest stored path.
pub const MAX_CLAIM_CHARS: usize = 200;
/// Default claim length (10 minutes).
pub const DEFAULT_CLAIM_TTL_MS: i64 = 600_000;
/// Longest claim length (4 hours).
pub const MAX_CLAIM_TTL_MS: i64 = 4 * 60 * 60 * 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    pub path: String,
    pub owner: String,
    #[serde(default)]
    pub note: String,
    pub since_ms: i64,
    pub until_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ClaimFile {
    #[serde(default)]
    claims: Vec<Claim>,
}

pub fn claims_path() -> PathBuf {
    crate::config::buffdeck_home().join("claims.json")
}

fn load_file() -> ClaimFile {
    let Ok(text) = fs::read_to_string(claims_path()) else {
        return ClaimFile::default();
    };
    serde_json::from_str::<ClaimFile>(&text).unwrap_or_default()
}

fn save_file(f: &ClaimFile) -> Result<(), String> {
    let path = claims_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(f).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    fs::write(&tmp, body.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

/// Clean a claim path: trim, forward slashes, no leading `./`, no duplicate or
/// trailing slashes, at most MAX_CLAIM_CHARS chars.
pub fn clean_path(raw: &str) -> String {
    let mut s: String = raw
        .trim()
        .replace('\\', "/")
        .chars()
        .take(MAX_CLAIM_CHARS.saturating_mul(2))
        .collect();
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_string();
    }
    while s.contains("//") {
        s = s.replace("//", "/");
    }
    let s = s.trim_end_matches('/').to_string();
    s.chars().take(MAX_CLAIM_CHARS).collect()
}

fn clean_owner(raw: &str) -> String {
    raw.trim().chars().take(80).collect()
}

/// Claim a path for `owner` until `now + ttl_ms`. Refused when another owner
/// holds an active claim for the same clean path. The same owner renews.
#[cfg(test)]
pub fn claim(path: &str, owner: &str, note: &str, now: i64, ttl_ms: i64) -> Result<Claim, String> {
    claim_checked(path, owner, note, now, ttl_ms, &[])
}

/// Like [`claim`], but also refused when `remote` holds an active claim on
/// the same path for another owner (claims pulled from paired PCs).
pub fn claim_checked(
    path: &str,
    owner: &str,
    note: &str,
    now: i64,
    ttl_ms: i64,
    remote: &[Claim],
) -> Result<Claim, String> {
    let path = clean_path(path);
    if path.is_empty() {
        return Err("empty claim path".into());
    }
    let owner = clean_owner(owner);
    if owner.is_empty() {
        return Err("claim needs an owner".into());
    }
    if let Some(rc) = remote.iter().find(|c| {
        clean_path(&c.path) == path
            && c.until_ms > now
            && !clean_owner(&c.owner).eq_ignore_ascii_case(&owner)
    }) {
        return Err(format!("{} is claimed by {} on another PC", path, rc.owner));
    }
    let _guard = CLAIMS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let ttl = ttl_ms.clamp(1_000, MAX_CLAIM_TTL_MS);
    let note: String = note.trim().chars().take(MAX_CLAIM_CHARS).collect();
    let mut f = load_file();
    f.claims.retain(|c| c.until_ms > now);
    if let Some(existing) = f.claims.iter_mut().find(|c| c.path == path) {
        if clean_owner(&existing.owner) != owner {
            return Err(format!("{} is claimed by {}", path, existing.owner));
        }
        existing.until_ms = now.saturating_add(ttl);
        if !note.is_empty() {
            existing.note = note;
        }
        let out = existing.clone();
        f.claims.sort_by(|a, b| a.path.cmp(&b.path));
        save_file(&f)?;
        return Ok(out);
    }
    let c = Claim {
        path,
        owner,
        note,
        since_ms: now,
        until_ms: now.saturating_add(ttl),
    };
    f.claims.push(c.clone());
    f.claims.sort_by(|a, b| a.path.cmp(&b.path));
    save_file(&f)?;
    Ok(c)
}

/// Release a path if `owner` holds an active claim for it.
pub fn release(path: &str, owner: &str, now: i64) -> bool {
    let _guard = CLAIMS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = clean_path(path);
    let owner = clean_owner(owner);
    if path.is_empty() || owner.is_empty() {
        return false;
    }
    let mut f = load_file();
    let before = f.claims.len();
    let mut removed = false;
    f.claims.retain(|c| {
        let live = c.until_ms > now;
        let mine = c.path == path && clean_owner(&c.owner) == owner;
        if live && mine {
            removed = true;
        }
        !(live && mine)
    });
    if f.claims.len() != before || f.claims.iter().any(|c| c.until_ms <= now) {
        let _ = save_file(&f);
    }
    removed
}

/// Active claims at `now`, sorted by path. Expired claims are dropped on disk.
pub fn active(now: i64) -> Vec<Claim> {
    let _guard = CLAIMS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let before = f.claims.len();
    f.claims.retain(|c| c.until_ms > now);
    if f.claims.len() != before {
        let _ = save_file(&f);
    }
    f.claims.sort_by(|a, b| a.path.cmp(&b.path));
    f.claims
}

/// Active claim for `path`, if any.
#[allow(dead_code)] // public helper for callers that check a path before editing
pub fn owner_of(path: &str, now: i64) -> Option<Claim> {
    let _guard = CLAIMS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = clean_path(path);
    if path.is_empty() {
        return None;
    }
    load_file()
        .claims
        .into_iter()
        .find(|c| c.path == path && c.until_ms > now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_home<T>(tag: &str, f: impl FnOnce() -> T) -> T {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!(
            "bd_claims_test_{}_{}_{}",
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
    fn remote_claims_block_other_owners() {
        with_home("remote", || {
            let now = 1_700_000_000_000i64;
            let remote = vec![Claim {
                path: "src/lib.rs".into(),
                owner: "windows/a2".into(),
                note: String::new(),
                since_ms: now,
                until_ms: now + 60_000,
            }];
            let err =
                claim_checked("src/lib.rs", "linux/a1", "", now, 60_000, &remote).unwrap_err();
            assert!(err.contains("another PC"), "{}", err);
            // The same owner label may renew; other paths are free.
            assert!(claim_checked("src/lib.rs", "windows/a2", "", now, 60_000, &remote).is_ok());
            assert!(claim_checked("src/main.rs", "linux/a1", "", now, 60_000, &remote).is_ok());
            // An expired remote claim does not block.
            let stale = vec![Claim {
                path: "src/other.rs".into(),
                owner: "windows/a2".into(),
                note: String::new(),
                since_ms: now - 120_000,
                until_ms: now - 1,
            }];
            assert!(claim_checked("src/other.rs", "linux/a1", "", now, 60_000, &stale).is_ok());
        });
    }

    #[test]
    fn claim_blocks_other_owner_and_same_owner_renews() {
        with_home("basic", || {
            let now = 1_700_000_000_000i64;
            assert!(active(now).is_empty());
            let c = claim(
                "src/app.rs",
                "linux/a1",
                "layout",
                now,
                DEFAULT_CLAIM_TTL_MS,
            )
            .unwrap();
            assert_eq!(c.path, "src/app.rs");
            assert_eq!(c.owner, "linux/a1");
            assert_eq!(c.note, "layout");
            assert_eq!(c.since_ms, now);
            assert_eq!(c.until_ms, now + DEFAULT_CLAIM_TTL_MS);
            // Another owner is refused and the message names the holder.
            let err = claim(
                "src/app.rs",
                "windows/a2",
                "",
                now + 1_000,
                DEFAULT_CLAIM_TTL_MS,
            )
            .unwrap_err();
            assert!(err.contains("is claimed by linux/a1"), "{}", err);
            // Same owner renews: since_ms stays, until_ms extends.
            let c2 = claim("src/app.rs", "linux/a1", "", now + 5_000, 30_000).unwrap();
            assert_eq!(c2.since_ms, now);
            assert_eq!(c2.until_ms, now + 5_000 + 30_000);
            assert_eq!(c2.note, "layout");
            // After expiry another owner may claim.
            let later = now + 5_000 + 30_000 + 1;
            assert_eq!(owner_of("src/app.rs", later), None);
            let c3 = claim("src/app.rs", "windows/a2", "take over", later, 10_000).unwrap();
            assert_eq!(c3.owner, "windows/a2");
            assert_eq!(active(later).len(), 1);
            // Release only works for the owner.
            assert!(!release("src/app.rs", "linux/a1", later + 1));
            assert!(release("src/app.rs", "windows/a2", later + 1));
            assert!(active(later + 1).is_empty());
        });
    }

    #[test]
    fn path_cleaning_and_refusals() {
        with_home("paths", || {
            let now = 1_700_000_000_000i64;
            assert_eq!(clean_path("  ./src//app.rs/ "), "src/app.rs");
            assert_eq!(clean_path(".\\src\\views\\deck.rs"), "src/views/deck.rs");
            assert_eq!(clean_path("././a//b/"), "a/b");
            assert_eq!(clean_path("   "), "");
            assert_eq!(
                clean_path(&"a".repeat(400)).chars().count(),
                MAX_CLAIM_CHARS
            );
            // Same path written two ways is one claim.
            let _ = claim("./src//app.rs", "linux/a1", "", now, 60_000).unwrap();
            let err = claim("src/app.rs/", "windows/a2", "", now + 1, 60_000).unwrap_err();
            assert!(err.contains("claimed by linux/a1"), "{}", err);
            assert!(claim("   ", "linux/a1", "", now, 60_000).is_err());
            assert!(claim("src/x.rs", "  ", "", now, 60_000).is_err());
            // Tiny TTL clamps up to 1s; huge TTL clamps to the max.
            let c = claim("big.rs", "linux/a1", "", now, i64::MAX).unwrap();
            assert_eq!(c.until_ms, now + MAX_CLAIM_TTL_MS);
            let c = claim("small.rs", "linux/a1", "", now, 1).unwrap();
            assert_eq!(c.until_ms, now + 1_000);
        });
    }

    #[test]
    fn active_sorts_and_drops_expired() {
        with_home("active", || {
            let now = 1_700_000_000_000i64;
            let _ = claim("z.rs", "linux/a1", "", now, 60_000).unwrap();
            let _ = claim("a.rs", "linux/a2", "", now, 10_000).unwrap();
            let _ = claim("m.rs", "linux/a3", "", now, 60_000).unwrap();
            let list = active(now + 1);
            let paths: Vec<&str> = list.iter().map(|c| c.path.as_str()).collect();
            assert_eq!(paths, vec!["a.rs", "m.rs", "z.rs"]);
            // After a.rs expires only the two live claims remain.
            let list = active(now + 20_000);
            let paths: Vec<&str> = list.iter().map(|c| c.path.as_str()).collect();
            assert_eq!(paths, vec!["m.rs", "z.rs"]);
        });
    }

    #[test]
    fn concurrent_claim_same_path_has_one_winner() {
        with_home("race", || {
            let now = 1_700_000_000_000i64;
            let home = crate::config::buffdeck_home();
            let handles: Vec<_> = (0..8)
                .map(|i| {
                    let home = home.clone();
                    std::thread::spawn(move || {
                        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
                        claim(
                            "src/shared.rs",
                            &format!("agent-{}", i),
                            "",
                            now,
                            DEFAULT_CLAIM_TTL_MS,
                        )
                        .is_ok()
                    })
                })
                .collect();
            let wins: usize = handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .filter(|ok| *ok)
                .count();
            assert_eq!(wins, 1, "exactly one owner wins a path race");
            let list = active(now + 1);
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].path, "src/shared.rs");
            // The file is still valid JSON and the winner can renew.
            let winner = list[0].owner.clone();
            assert!(claim("src/shared.rs", &winner, "", now + 1, DEFAULT_CLAIM_TTL_MS).is_ok());
        });
    }
}
