//! UNDO TURN: restore completed snapshot files with per-file atomic writes.

use super::store::{load_manifest, read_blob, save_manifest, store_dir};
use super::types::{SkippedFile, SnapshotReport, SnapshotState, UndoReport};
use super::util::{has_symlink_component, path_skip_reason};
use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// UNDO TURN for the completed snapshot `id`.
pub fn undo_snapshot(id: &str) -> Result<UndoReport, String> {
    undo_in(&store_dir(), id)
}

fn atomic_restore_write(
    target: &Path,
    bytes: &[u8],
    perms: Option<fs::Permissions>,
) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "file has no parent folder".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("cannot create folder: {}", e))?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = parent.join(format!(
        ".{}.bd-snapshot-{}-{}.tmp",
        name,
        std::process::id(),
        stamp
    ));
    let res = (|| -> io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Some(p) = perms {
            fs::set_permissions(&tmp, p)?;
        }
        fs::rename(&tmp, target)?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot restore {}: {}", name, e));
    }
    Ok(())
}

pub(super) fn undo_in(store: &Path, id: &str) -> Result<UndoReport, String> {
    let mut m = load_manifest(store, id)?;
    match m.state {
        SnapshotState::Active => return Err("the turn is still running".into()),
        SnapshotState::Undone => return Err("this turn was already undone".into()),
        SnapshotState::Completed => {}
    }
    let root = fs::canonicalize(&m.root).map_err(|_| "project folder not found".to_string())?;
    if !root.is_dir() {
        return Err("project folder not found".into());
    }
    let mut restored: Vec<String> = Vec::new();
    let mut skipped: Vec<SkippedFile> = Vec::new();
    let mut failed: Vec<SkippedFile> = Vec::new();

    for c in &m.changed {
        let skip = |v: &mut Vec<SkippedFile>, reason: &str| {
            v.push(SkippedFile {
                path: c.path.clone(),
                reason: reason.to_string(),
            });
        };
        if path_skip_reason(&c.path).is_some() || has_symlink_component(&root, &c.path) {
            skip(&mut skipped, "unsafe or symlinked path");
            continue;
        }
        let target = root.join(&c.path);
        match c.kind.as_str() {
            "modified" | "created" => {
                let Some(blob) = c.result_blob.as_deref() else {
                    skip(&mut failed, "snapshot result data is missing");
                    continue;
                };
                let Some(hash) = c.result_hash.as_deref() else {
                    skip(&mut failed, "snapshot result hash is missing");
                    continue;
                };
                let result_bytes = match read_blob(store, &m.id, blob, hash, c.result_size) {
                    Ok(b) => b,
                    Err(e) => {
                        skip(&mut failed, &e);
                        continue;
                    }
                };
                let current = match fs::symlink_metadata(&target) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        skip(&mut skipped, "symbolic link");
                        continue;
                    }
                    Ok(meta) if !meta.is_file() => {
                        skip(&mut skipped, "changed since the turn");
                        continue;
                    }
                    Ok(meta) if meta.len() != c.result_size => {
                        skip(&mut skipped, "changed since the turn");
                        continue;
                    }
                    Ok(_) => match fs::read(&target) {
                        Ok(b) => b,
                        Err(_) => {
                            skip(&mut skipped, "changed since the turn");
                            continue;
                        }
                    },
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        skip(&mut skipped, "changed since the turn");
                        continue;
                    }
                    Err(_) => {
                        skip(&mut failed, "cannot read current file");
                        continue;
                    }
                };
                if current != result_bytes {
                    skip(&mut skipped, "changed since the turn");
                    continue;
                }
                if c.kind == "created" {
                    match fs::remove_file(&target) {
                        Ok(()) => restored.push(c.path.clone()),
                        Err(e) => skip(&mut failed, &format!("cannot remove: {}", e)),
                    }
                } else {
                    let Some(blob) = c.baseline_blob.as_deref() else {
                        skip(&mut failed, "snapshot baseline data is missing");
                        continue;
                    };
                    let Some(hash) = c.baseline_hash.as_deref() else {
                        skip(&mut failed, "snapshot baseline hash is missing");
                        continue;
                    };
                    let base_bytes = match read_blob(store, &m.id, blob, hash, c.baseline_size) {
                        Ok(b) => b,
                        Err(e) => {
                            skip(&mut failed, &e);
                            continue;
                        }
                    };
                    let perms = fs::metadata(&target).ok().map(|mt| mt.permissions());
                    match atomic_restore_write(&target, &base_bytes, perms) {
                        Ok(()) => restored.push(c.path.clone()),
                        Err(e) => skip(&mut failed, &e),
                    }
                }
            }
            "deleted" => {
                match fs::symlink_metadata(&target) {
                    Ok(_) => {
                        skip(&mut skipped, "changed since the turn");
                        continue;
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(_) => {
                        skip(&mut failed, "cannot check current file");
                        continue;
                    }
                }
                let Some(blob) = c.baseline_blob.as_deref() else {
                    skip(&mut failed, "snapshot baseline data is missing");
                    continue;
                };
                let Some(hash) = c.baseline_hash.as_deref() else {
                    skip(&mut failed, "snapshot baseline hash is missing");
                    continue;
                };
                let base_bytes = match read_blob(store, &m.id, blob, hash, c.baseline_size) {
                    Ok(b) => b,
                    Err(e) => {
                        skip(&mut failed, &e);
                        continue;
                    }
                };
                match atomic_restore_write(&target, &base_bytes, None) {
                    Ok(()) => restored.push(c.path.clone()),
                    Err(e) => skip(&mut failed, &e),
                }
            }
            other => skip(&mut failed, &format!("unknown change kind {}", other)),
        }
    }
    restored.sort();
    skipped.sort_by(|a, b| a.path.cmp(&b.path));
    failed.sort_by(|a, b| a.path.cmp(&b.path));
    m.undo_restored = restored.clone();
    m.undo_skipped = skipped.clone();
    m.undo_failed = failed.clone();
    if failed.is_empty() {
        m.state = SnapshotState::Undone;
    }
    save_manifest(store, &m)?;
    Ok(UndoReport {
        id: m.id.clone(),
        restored,
        skipped,
        failed,
        report: SnapshotReport::from_manifest(&m),
    })
}
