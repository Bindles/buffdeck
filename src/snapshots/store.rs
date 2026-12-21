//! Snapshot folder layout: manifest and blob I/O, listing and pruning.

use super::manifest::{MANIFEST_VERSION, Manifest};
use super::util::{hash64, valid_id};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Snapshot folder under the BuffDeck home folder.
pub fn store_dir() -> PathBuf {
    crate::config::buffdeck_home().join("turn_snapshots")
}

fn set_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

fn set_private_dir(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create snapshot folder: {}", e))?;
        set_private_dir(parent);
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
        .map_err(|e| format!("cannot write snapshot file: {}", e))?;
    f.write_all(bytes)
        .map_err(|e| format!("cannot write snapshot file: {}", e))?;
    f.sync_all().ok();
    set_private(path);
    Ok(())
}

pub(super) fn write_blob(store: &Path, id: &str, blob: &str, bytes: &[u8]) -> Result<(), String> {
    if !valid_id(id) || blob.contains('/') || blob.contains('\\') || blob.contains("..") {
        return Err("invalid snapshot blob name".into());
    }
    write_new_file(&store.join(id).join(blob), bytes)
}

fn clean_blob_name(blob: &str) -> Result<(), String> {
    if blob.is_empty()
        || blob.contains('/')
        || blob.contains('\\')
        || blob.contains("..")
        || blob.len() > 64
    {
        return Err("corrupt snapshot blob name".into());
    }
    Ok(())
}

pub(super) fn save_manifest(store: &Path, m: &Manifest) -> Result<(), String> {
    if !valid_id(&m.id) {
        return Err("invalid snapshot id".into());
    }
    let dir = store.join(&m.id);
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create snapshot folder: {}", e))?;
    set_private_dir(&dir);
    let text =
        serde_json::to_string_pretty(m).map_err(|e| format!("cannot encode snapshot: {}", e))?;
    let tmp = dir.join(format!("manifest.json.tmp.{}", std::process::id()));
    write_new_file(&tmp, text.as_bytes())?;
    fs::rename(&tmp, dir.join("manifest.json")).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("cannot save snapshot manifest: {}", e)
    })
}

pub(super) fn load_manifest(store: &Path, id: &str) -> Result<Manifest, String> {
    if !valid_id(id) {
        return Err("snapshot id is not valid".into());
    }
    let path = store.join(id).join("manifest.json");
    let text = fs::read_to_string(&path)
        .map_err(|_| "snapshot manifest is missing or unreadable".to_string())?;
    let m: Manifest =
        serde_json::from_str(&text).map_err(|_| "snapshot manifest is corrupt".to_string())?;
    if m.version != MANIFEST_VERSION || m.id != id || m.root.trim().is_empty() {
        return Err("snapshot manifest is corrupt or from another version".into());
    }
    Ok(m)
}

pub(super) fn read_blob(
    store: &Path,
    id: &str,
    blob: &str,
    hash: &str,
    size: u64,
) -> Result<Vec<u8>, String> {
    clean_blob_name(blob)?;
    let path = store.join(id).join(blob);
    let bytes =
        fs::read(&path).map_err(|_| "snapshot data is missing or unreadable".to_string())?;
    if bytes.len() as u64 != size || hash64(&bytes) != hash {
        return Err("snapshot data is corrupt".into());
    }
    Ok(bytes)
}

pub(super) fn list_manifests(store: &Path) -> Vec<(PathBuf, Manifest)> {
    let Ok(rd) = fs::read_dir(store) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ent in rd.flatten() {
        let path = ent.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Ok(m) = load_manifest(store, name) {
            out.push((path, m));
        }
    }
    out
}

pub(super) fn prune_store_in(store: &Path, max_keep: usize, keep_id: Option<&str>) {
    let max_keep = max_keep.max(1);
    let mut all = list_manifests(store);
    // Newest first; the just-captured snapshot always stays.
    all.sort_by(|a, b| {
        b.1.created_ms
            .cmp(&a.1.created_ms)
            .then_with(|| b.1.id.cmp(&a.1.id))
    });
    let mut kept: Vec<String> = Vec::new();
    if let Some(k) = keep_id
        && all.iter().any(|(_, m)| m.id == k)
    {
        kept.push(k.to_string());
    }
    for (_, m) in &all {
        if kept.len() >= max_keep {
            break;
        }
        if !kept.iter().any(|k| k == &m.id) {
            kept.push(m.id.clone());
        }
    }
    for (dir, m) in all {
        if !kept.iter().any(|k| k == &m.id) {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}
