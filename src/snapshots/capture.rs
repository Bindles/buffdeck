//! Baseline capture: save git-listed files of a project before a prompt.

use super::git::{git_conflicts, git_files, git_worktree};
use super::limits::{Limits, MAX_SNAPSHOT_PATHS};
use super::manifest::{BaselineFile, MANIFEST_VERSION, Manifest};
use super::store::{prune_store_in, save_manifest, store_dir, write_blob};
use super::types::{SkippedFile, SnapshotReport, SnapshotState};
use super::util::{has_symlink_component, hash64, is_text, path_skip_reason, push_skip};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Capture the project folder at `root` before a prompt is typed. Returns
/// `Ok(None)` when the folder is missing or is not inside a git work tree;
/// project snapshots are git-based, read-only helpers.
pub fn capture(root: &str) -> Result<Option<SnapshotReport>, String> {
    capture_in_limits(Path::new(root.trim()), &store_dir(), Limits::default())
}

fn new_snapshot_id() -> String {
    let ms = crate::util::now_ms().max(0);
    let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    format!("turn-{:013}-{}-{:04}", ms, std::process::id(), n % 10000)
}

pub(super) fn capture_in_limits(
    root: &Path,
    store: &Path,
    limits: Limits,
) -> Result<Option<SnapshotReport>, String> {
    if root.as_os_str().is_empty() {
        return Ok(None);
    }
    let root_canon = match fs::canonicalize(root) {
        Ok(p) => p,
        Err(_) => return Ok(None),
    };
    if !root_canon.is_dir() || !git_worktree(&root_canon) {
        return Ok(None);
    }
    let paths = git_files(&root_canon)?;
    let conflicted = git_conflicts(&root_canon);
    let mut seen_paths: BTreeSet<String> = BTreeSet::new();
    let mut baseline_paths: Vec<String> = Vec::new();
    for path in paths {
        if seen_paths.insert(path.clone()) {
            baseline_paths.push(path);
            if baseline_paths.len() > MAX_SNAPSHOT_PATHS {
                return Err(format!(
                    "project lists more than {} files; turn snapshot skipped",
                    MAX_SNAPSHOT_PATHS
                ));
            }
        }
    }
    let id = new_snapshot_id();
    let result: Result<Manifest, String> = (|| {
        let mut baseline: Vec<BaselineFile> = Vec::new();
        let mut skipped: Vec<SkippedFile> = Vec::new();
        let mut total: u64 = 0;
        for path in baseline_paths.iter().cloned() {
            let mut skip = |reason: &str| {
                push_skip(&mut skipped, &path, reason);
            };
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
            if baseline.len() >= limits.max_files {
                skip("file count cap");
                continue;
            }
            if meta.len() > limits.max_file_bytes {
                skip("over size cap");
                continue;
            }
            if total.saturating_add(meta.len()) > limits.max_total_bytes {
                skip("total size cap");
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
            let blob = format!("blob-{}.bin", baseline.len());
            write_blob(store, &id, &blob, &bytes)?;
            let size = bytes.len() as u64;
            total = total.saturating_add(size);
            baseline.push(BaselineFile {
                path,
                blob,
                hash: hash64(&bytes),
                size,
            });
        }
        skipped.sort_by(|a, b| a.path.cmp(&b.path));
        skipped.dedup_by(|a, b| a.path == b.path);
        let manifest = Manifest {
            version: MANIFEST_VERSION,
            id: id.clone(),
            root: root_canon.to_string_lossy().to_string(),
            created_ms: crate::util::now_ms().max(0),
            finished_ms: 0,
            state: SnapshotState::Active,
            baseline,
            baseline_paths,
            baseline_bytes: total,
            changed: Vec::new(),
            skipped,
            undo_restored: Vec::new(),
            undo_skipped: Vec::new(),
            undo_failed: Vec::new(),
            note: String::new(),
            max_files: limits.max_files,
            max_file_bytes: limits.max_file_bytes,
            max_total_bytes: limits.max_total_bytes,
            max_snapshots: limits.max_snapshots,
        };
        save_manifest(store, &manifest)?;
        Ok(manifest)
    })();
    match result {
        Ok(m) => {
            prune_store_in(store, limits.max_snapshots, Some(&id));
            Ok(Some(SnapshotReport::from_manifest(&m)))
        }
        Err(e) => {
            let _ = fs::remove_dir_all(store.join(&id));
            Err(e)
        }
    }
}
