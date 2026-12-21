//! Turn-end finalize: list changed files against the captured baseline.

use super::diff::DiffScan;
use super::git::{git_conflicts, git_files};
use super::store::{load_manifest, prune_store_in, save_manifest, store_dir};
use super::types::{SnapshotReport, SnapshotState};
use std::collections::BTreeSet;
use std::fs;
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
    let mut scan = DiffScan {
        store,
        id: &m.id,
        root: &root_canon,
        conflicted: &conflicted,
        max_files: m.max_files,
        max_file_bytes: m.max_file_bytes,
        max_total_bytes: m.max_total_bytes,
        baseline_bytes: m.baseline_bytes,
        changed: Vec::new(),
        skipped: m.skipped.clone(),
        result_total: 0,
        result_index: 0,
    };
    scan.baseline_changes(&m.baseline)?;
    scan.new_files(after, &baseline_paths)?;
    let DiffScan {
        mut changed,
        mut skipped,
        ..
    } = scan;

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
