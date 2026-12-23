//! Factory home PC and lease marker helpers (ONE-SPEC §5.7, §5.11, D14).
#![allow(dead_code)]

use crate::config::{self, Settings};
use crate::factory::PcUse;
use crate::folder;
use crate::usage::UsageRow;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A factory lease is renewed every tick and ends when the run ends.
pub const LEASE_TTL_MS: i64 = 30_000;
/// The receiver accepts only these factory actions on a directory root.
pub const FACTORY_ACTIONS: [&str; 4] = ["run", "stop", "lease", "open"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactoryLease {
    pub root: String,
    pub pc: String,
    #[serde(default)]
    pub expires_at: i64,
}

pub fn lease_path(root: &Path) -> PathBuf {
    root.join(".buffdeck").join("factory-lease.json")
}

fn canon_root(root: &Path) -> PathBuf {
    folder::directory_of(root)
        .map(|d| d.root)
        .unwrap_or_else(|_| root.to_path_buf())
}

/// Write the lease marker under `<root>/.buffdeck/factory-lease.json`.
pub fn write_lease(
    root: &Path,
    pc: &str,
    now_ms: i64,
    ttl_ms: i64,
) -> Result<FactoryLease, String> {
    let dir = folder::directory_of(root)?;
    let pc = pc.trim();
    if pc.is_empty() {
        return Err("PC name is empty".to_string());
    }
    let lease = FactoryLease {
        root: dir.root.to_string_lossy().to_string(),
        pc: pc.to_string(),
        expires_at: now_ms.saturating_add(ttl_ms.max(1)),
    };
    let path = lease_path(&dir.root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
    }
    let body = serde_json::to_string_pretty(&lease)
        .map_err(|e| format!("cannot encode factory lease: {}", e))?;
    std::fs::write(&path, body).map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
    Ok(lease)
}

/// Read the lease marker, or `None` when missing or corrupt.
pub fn read_lease(root: &Path) -> Option<FactoryLease> {
    let path = lease_path(&canon_root(root));
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<FactoryLease>(&text).ok()
}

/// True when the marker belongs to `pc` (case-insensitive) and has not expired.
pub fn lease_is_live(root: &Path, pc: &str, now_ms: i64) -> bool {
    let pc = pc.trim();
    if pc.is_empty() {
        return false;
    }
    read_lease(root)
        .map(|l| l.pc.eq_ignore_ascii_case(pc) && l.expires_at > now_ms)
        .unwrap_or(false)
}

/// Remove the lease marker; true when one existed and is gone.
pub fn release_lease(root: &Path) -> bool {
    let path = lease_path(&canon_root(root));
    path.is_file() && std::fs::remove_file(path).is_ok()
}

pub fn this_pc(settings: &Settings) -> String {
    let name = settings.machine_name.trim();
    if name.is_empty() {
        config::hostname()
    } else {
        name.to_string()
    }
}

/// Home PC for one factory: the `Settings.factory_home_pc` override wins, else
/// the most recent token use, else this PC.
pub fn home_pc_for_root(
    settings: &Settings,
    root: &str,
    this_pc: &str,
    uses: &[UsageRow],
    peer_uses: &[PcUse],
) -> String {
    let key = folder::root_key(root);
    let chosen = settings
        .factory_home_pc
        .iter()
        .find(|(k, _)| folder::root_key(k) == key)
        .map(|(_, v)| v.clone());
    crate::factory::home_pc_for(root, this_pc, uses, peer_uses, chosen.as_deref())
}

/// Store the home PC override for one canonical directory root.
pub fn set_home_pc(settings: &mut Settings, root: &str, pc: &str) -> Result<String, String> {
    let pc = pc.trim();
    if pc.is_empty() {
        return Err("PC name is empty".to_string());
    }
    let canon = folder::directory_of(Path::new(root))
        .map(|d| d.root.to_string_lossy().to_string())
        .unwrap_or_else(|_| root.trim().to_string());
    if canon.is_empty() {
        return Err("No project folder is open.".to_string());
    }
    let key = folder::root_key(&canon);
    settings
        .factory_home_pc
        .retain(|k, _| folder::root_key(k) != key);
    settings
        .factory_home_pc
        .insert(canon.clone(), pc.to_string());
    Ok(canon)
}

/// Move a factory's home PC. A move to another PC also pins the factory when
/// it was not pinned; a 5th pin fails before the home PC changes.
pub fn move_home_pc(
    settings: &mut Settings,
    root: &str,
    target_pc: &str,
    this_pc: &str,
) -> Result<String, String> {
    let target = target_pc.trim();
    if target.is_empty() {
        return Err("PC name is empty".to_string());
    }
    let dir = folder::directory_of(Path::new(root))?;
    let canon = dir.root.to_string_lossy().to_string();
    if !target.eq_ignore_ascii_case(this_pc.trim())
        && !folder::is_pinned(&settings.factory_pins, &canon)
    {
        folder::toggle_pin(&mut settings.factory_pins, &canon)?;
    }
    set_home_pc(settings, &canon, target)?;
    Ok(canon)
}

/// Validate a factory action; remote settings, accounts, models and shell are refused.
pub fn valid_factory_action(action: &str) -> Result<&'static str, String> {
    let clean = action.trim().to_ascii_lowercase();
    for allowed in FACTORY_ACTIONS {
        if clean == allowed {
            return Ok(allowed);
        }
    }
    Err("remote factory actions only: run, stop, lease, open".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;
    use crate::folder;
    use crate::usage::UsageRow;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-remote-factory-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn root_text(dir: &Path) -> String {
        folder::directory_of(dir)
            .unwrap()
            .root
            .to_string_lossy()
            .to_string()
    }

    #[test]
    fn lease_marker_is_written_live_and_released() {
        let base = temp_dir("lease");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        let lease = write_lease(&app, "PC-A", 1_000, LEASE_TTL_MS).unwrap();
        assert_eq!(lease.pc, "PC-A");
        assert_eq!(lease.root, root_text(&app));
        assert_eq!(lease.expires_at, 1_000 + LEASE_TTL_MS);
        assert!(lease_path(&app).is_file());
        assert!(lease_is_live(&app, "pc-a", 1_500));
        assert!(lease_is_live(&app, "PC-A", 1_000 + LEASE_TTL_MS - 1));
        assert!(!lease_is_live(&app, "PC-A", 1_000 + LEASE_TTL_MS));
        assert!(!lease_is_live(&app, "PC-B", 1_500));
        assert!(release_lease(&app));
        assert!(read_lease(&app).is_none());
        assert!(!release_lease(&app));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn lease_on_missing_folder_is_empty() {
        let base = temp_dir("missing");
        let gone = base.join("gone");
        assert!(read_lease(&gone).is_none());
        assert!(!lease_is_live(&gone, "PC-A", 1));
        assert!(write_lease(&gone, "PC-A", 1, LEASE_TTL_MS).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn set_home_pc_stores_canonical_root_and_replaces_same_root() {
        let base = temp_dir("home");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        let root = root_text(&app);
        let mut settings = Settings::default();
        let stored = set_home_pc(&mut settings, &app.to_string_lossy(), "PC-B").unwrap();
        assert_eq!(stored, root);
        assert_eq!(settings.factory_home_pc.len(), 1);
        assert_eq!(
            settings.factory_home_pc.get(&root).map(String::as_str),
            Some("PC-B")
        );
        assert!(set_home_pc(&mut settings, &format!("{root}/"), "PC-C").is_ok());
        assert_eq!(settings.factory_home_pc.len(), 1);
        assert_eq!(
            settings.factory_home_pc.get(&root).map(String::as_str),
            Some("PC-C")
        );
        assert!(set_home_pc(&mut settings, &root, "  ").is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn move_home_pc_pins_on_move_and_honours_pin_cap() {
        let base = temp_dir("move");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        let root = root_text(&app);
        let mut settings = Settings::default();
        // Moving to this PC does not pin.
        move_home_pc(&mut settings, &root, "PC-A", "PC-A").unwrap();
        assert!(settings.factory_pins.is_empty());
        // Moving to another PC pins the factory.
        move_home_pc(&mut settings, &root, "PC-B", "PC-A").unwrap();
        assert_eq!(settings.factory_pins, vec![root.clone()]);
        assert_eq!(
            settings.factory_home_pc.get(&root).map(String::as_str),
            Some("PC-B")
        );
        // With 4 other pins, a 5th move that needs a pin fails and changes nothing.
        let mut full = Settings::default();
        for name in ["a", "b", "c", "d"] {
            full.factory_pins.push(format!("C:/work/{name}"));
        }
        let err = move_home_pc(&mut full, &root, "PC-B", "PC-A").unwrap_err();
        assert!(err.contains("4 factories max"), "{err}");
        assert!(full.factory_home_pc.is_empty());
        assert_eq!(full.factory_pins.len(), 4);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn home_pc_for_root_uses_override_then_usage_default() {
        let base = temp_dir("homepc");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        let root = root_text(&app);
        let mut settings = Settings::default();
        let uses = vec![UsageRow {
            ts: 5_000,
            dir_root: root.clone(),
            chat: "c1".into(),
            prompt_tokens: 60_000,
            ..Default::default()
        }];
        let peers = vec![PcUse {
            pc: "PC-B".into(),
            prompt_tokens: 10,
            last_used: 9_000,
        }];
        assert_eq!(
            home_pc_for_root(&settings, &root, "PC-A", &uses, &peers),
            "PC-B"
        );
        set_home_pc(&mut settings, &root, "PC-C").unwrap();
        assert_eq!(
            home_pc_for_root(&settings, &root, "PC-A", &uses, &peers),
            "PC-C"
        );
        assert_eq!(this_pc(&Settings::default()).is_empty(), false);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn factory_actions_are_limited_to_run_stop_lease_open() {
        for action in ["run", "stop", "lease", "open", " RUN "] {
            assert!(valid_factory_action(action).is_ok());
        }
        for bad in ["settings", "account", "model", "shell", "exec", ""] {
            let err = valid_factory_action(bad).unwrap_err();
            assert!(err.contains("run, stop, lease, open"), "{err}");
        }
    }
}
