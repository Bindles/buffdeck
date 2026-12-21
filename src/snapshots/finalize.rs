//! Turn-end finalize: list changed files against the captured baseline.

use super::git::{git_conflicts, git_files};
use super::store::{load_manifest, prune_store_in, save_manifest, store_dir, write_blob};
use super::types::{ChangedFile, SnapshotReport, SnapshotState};
use super::util::{has_symlink_component, hash64, is_text, path_skip_reason, push_skip};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Finalize the active snapshot `id` after its turn ends.
pub fn finalize_snapshot(id: &str) -> Result<SnapshotReport, String> {
    finalize_in(&store_dir(), id)
}

pub(super) fn finalize_in(store: &Path, id: &str) -> Result<SnapshotReport, String> {
    let mut m = load_manifest(store, id)?;
    if m.state != SnapshotState::Active {
        return Ok(SnapshotReport::from_manifest(&m));
    }
    let root = PathBuf::from(&m.root);
    if !root.is_dir() {
        return Err("project folder not found".into());
    }
    let root_canon = fs::canonicalize(&root).unwrap_or(root);
    let conflicted = git_conflicts(&root_canon);
    let after = match git_files(&root_canon) {
        Ok(v) => v,
        Err(e) => {
            if m.note.is_empty() {
                m.note = format!(
                    "Turn files changed; new-file scan skipped ({}).",
                    crate::util::one_line(&e, 80)
                );
            }
            Vec::new()
        }
    };
    let mut baseline_paths: BTreeSet<String> = m.baseline_paths.iter().cloned().collect();
    baseline_paths.extend(m.baseline.iter().map(|b| b.path.clone()));
    baseline_paths.extend(m.skipped.iter().map(|s| s.path.clone()));
    let mut changed: Vec<ChangedFile> = Vec::new();
    let mut skipped = m.skipped.clone();
    let mut result_total: u64 = 0;
    let mut result_index: usize = 0;
    let stored = |results: u64, size: u64| {
        m.baseline_bytes
            .saturating_add(results)
            .saturating_add(size)
    };

    for b in &m.baseline {
        if let Some(reason) = path_skip_reason(&b.path) {
            push_skip(&mut skipped, &b.path, reason);
            continue;
        }
        if conflicted.contains(&b.path) {
            push_skip(&mut skipped, &b.path, "conflicted");
            continue;
        }
        if has_symlink_component(&root_canon, &b.path) {
            push_skip(&mut skipped, &b.path, "symbolic link");
            continue;
        }
        let target = root_canon.join(&b.path);
        match fs::symlink_metadata(&target) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                changed.push(ChangedFile {
                    path: b.path.clone(),
                    kind: "deleted".into(),
                    baseline_blob: Some(b.blob.clone()),
                    baseline_hash: Some(b.hash.clone()),
                    baseline_size: b.size,
                    result_blob: None,
                    result_hash: None,
                    result_size: 0,
                });
                continue;
            }
            Err(_) => {
                push_skip(&mut skipped, &b.path, "unreadable");
                continue;
            }
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    push_skip(&mut skipped, &b.path, "symbolic link");
                    continue;
                }
                if !meta.is_file() {
                    push_skip(&mut skipped, &b.path, "not a regular file");
                    continue;
                }
            }
        }
        let bytes = match fs::read(&target) {
            Ok(b) => b,
            Err(_) => {
                push_skip(&mut skipped, &b.path, "unreadable");
                continue;
            }
        };
        if !is_text(&bytes) {
            push_skip(&mut skipped, &b.path, "binary");
            continue;
        }
        let size = bytes.len() as u64;
        if size > m.max_file_bytes {
            push_skip(&mut skipped, &b.path, "over size cap");
            continue;
        }
        let hash = hash64(&bytes);
        if size == b.size && hash == b.hash {
            continue;
        }
        if stored(result_total, size) > m.max_total_bytes {
            push_skip(&mut skipped, &b.path, "total size cap");
            continue;
        }
        if changed.len() >= m.max_files {
            push_skip(&mut skipped, &b.path, "changed file cap");
            continue;
        }
        let blob = format!("result-{}.bin", result_index);
        result_index += 1;
        write_blob(store, &m.id, &blob, &bytes)?;
        result_total = result_total.saturating_add(size);
        changed.push(ChangedFile {
            path: b.path.clone(),
            kind: "modified".into(),
            baseline_blob: Some(b.blob.clone()),
            baseline_hash: Some(b.hash.clone()),
            baseline_size: b.size,
            result_blob: Some(blob),
            result_hash: Some(hash),
            result_size: size,
        });
    }

    // New files created during the turn (git-listed, never seen at capture).
    for path in after {
        if baseline_paths.contains(&path) {
            continue;
        }
        let mut skip = |reason: &str| {
            push_skip(&mut skipped, &path, reason);
        };
        if changed.len() >= m.max_files {
            skip("changed file cap");
            continue;
        }
        if let Some(reason) = path_skip_reason(&path) {
            skip(reason);
            continue;
        }
        if conflicted.contains(&path) {
            skip("conflicted");
            continue;
        }
        if has_symlink_component(&root_canon, &path) {
            skip("symbolic link");
            continue;
        }
        let target = root_canon.join(&path);
        let meta = match fs::symlink_metadata(&target) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            skip("symbolic link");
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        if meta.len() > m.max_file_bytes {
            skip("over size cap");
            continue;
        }
        let bytes = match fs::read(&target) {
            Ok(b) => b,
            Err(_) => {
                skip("unreadable");
                continue;
            }
        };
        if !is_text(&bytes) {
            skip("binary");
            continue;
        }
        let size = bytes.len() as u64;
        if stored(result_total, size) > m.max_total_bytes {
            skip("total size cap");
            continue;
        }
        let blob = format!("result-{}.bin", result_index);
        result_index += 1;
        write_blob(store, &m.id, &blob, &bytes)?;
        result_total = result_total.saturating_add(size);
        changed.push(ChangedFile {
            path,
            kind: "created".into(),
            baseline_blob: None,
            baseline_hash: None,
            baseline_size: 0,
            result_blob: Some(blob),
            result_hash: Some(hash64(&bytes)),
            result_size: size,
        });
    }

    changed.sort_by(|a, b| a.path.cmp(&b.path));
    skipped.sort_by(|a, b| a.path.cmp(&b.path));
    skipped.dedup_by(|a, b| a.path == b.path && a.reason == b.reason);
    m.changed = changed;
    m.skipped = skipped;
    m.state = SnapshotState::Completed;
    m.finished_ms = crate::util::now_ms().max(0);
    save_manifest(store, &m)?;
    prune_store_in(store, m.max_snapshots, Some(&m.id));
    Ok(SnapshotReport::from_manifest(&m))
}
