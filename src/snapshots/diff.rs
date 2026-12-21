//! Turn-end diff scan: baseline comparison and new-file detection helpers for
//! `finalize`.

use super::manifest::BaselineFile;
use super::store::write_blob;
use super::types::{ChangedFile, SkippedFile};
use super::util::{has_symlink_component, hash64, is_text, path_skip_reason, push_skip};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

/// Working state of one finalize scan: the changed and skipped rows collected
/// so far, the blob counters and the caps copied from the manifest.
pub(super) struct DiffScan<'a> {
    pub(super) store: &'a Path,
    pub(super) id: &'a str,
    pub(super) root: &'a Path,
    pub(super) conflicted: &'a BTreeSet<String>,
    pub(super) max_files: usize,
    pub(super) max_file_bytes: u64,
    pub(super) max_total_bytes: u64,
    pub(super) baseline_bytes: u64,
    pub(super) changed: Vec<ChangedFile>,
    pub(super) skipped: Vec<SkippedFile>,
    pub(super) result_total: u64,
    pub(super) result_index: usize,
}

fn stored(baseline_bytes: u64, results: u64, size: u64) -> u64 {
    baseline_bytes.saturating_add(results).saturating_add(size)
}

impl DiffScan<'_> {
    /// Compare every baseline file with the file on disk: deleted files and
    /// changed text files become `changed` rows; changed data is stored as a
    /// result blob. Skipped, binary, capped and unchanged files are left out
    /// the same way capture leaves them out.
    pub(super) fn baseline_changes(&mut self, baseline: &[BaselineFile]) -> Result<(), String> {
        for b in baseline {
            if let Some(reason) = path_skip_reason(&b.path) {
                push_skip(&mut self.skipped, &b.path, reason);
                continue;
            }
            if self.conflicted.contains(&b.path) {
                push_skip(&mut self.skipped, &b.path, "conflicted");
                continue;
            }
            if has_symlink_component(self.root, &b.path) {
                push_skip(&mut self.skipped, &b.path, "symbolic link");
                continue;
            }
            let target = self.root.join(&b.path);
            match fs::symlink_metadata(&target) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    self.changed.push(ChangedFile {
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
                    push_skip(&mut self.skipped, &b.path, "unreadable");
                    continue;
                }
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        push_skip(&mut self.skipped, &b.path, "symbolic link");
                        continue;
                    }
                    if !meta.is_file() {
                        push_skip(&mut self.skipped, &b.path, "not a regular file");
                        continue;
                    }
                }
            }
            let bytes = match fs::read(&target) {
                Ok(b) => b,
                Err(_) => {
                    push_skip(&mut self.skipped, &b.path, "unreadable");
                    continue;
                }
            };
            if !is_text(&bytes) {
                push_skip(&mut self.skipped, &b.path, "binary");
                continue;
            }
            let size = bytes.len() as u64;
            if size > self.max_file_bytes {
                push_skip(&mut self.skipped, &b.path, "over size cap");
                continue;
            }
            let hash = hash64(&bytes);
            if size == b.size && hash == b.hash {
                continue;
            }
            if stored(self.baseline_bytes, self.result_total, size) > self.max_total_bytes {
                push_skip(&mut self.skipped, &b.path, "total size cap");
                continue;
            }
            if self.changed.len() >= self.max_files {
                push_skip(&mut self.skipped, &b.path, "changed file cap");
                continue;
            }
            let blob = format!("result-{}.bin", self.result_index);
            self.result_index += 1;
            write_blob(self.store, self.id, &blob, &bytes)?;
            self.result_total = self.result_total.saturating_add(size);
            self.changed.push(ChangedFile {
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
        Ok(())
    }

    /// New files created during the turn (git-listed, never seen at capture).
    pub(super) fn new_files(
        &mut self,
        after: Vec<String>,
        baseline_paths: &BTreeSet<String>,
    ) -> Result<(), String> {
        for path in after {
            if baseline_paths.contains(&path) {
                continue;
            }
            if self.changed.len() >= self.max_files {
                push_skip(&mut self.skipped, &path, "changed file cap");
                continue;
            }
            if let Some(reason) = path_skip_reason(&path) {
                push_skip(&mut self.skipped, &path, reason);
                continue;
            }
            if self.conflicted.contains(&path) {
                push_skip(&mut self.skipped, &path, "conflicted");
                continue;
            }
            if has_symlink_component(self.root, &path) {
                push_skip(&mut self.skipped, &path, "symbolic link");
                continue;
            }
            let target = self.root.join(&path);
            let meta = match fs::symlink_metadata(&target) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if meta.file_type().is_symlink() {
                push_skip(&mut self.skipped, &path, "symbolic link");
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            if meta.len() > self.max_file_bytes {
                push_skip(&mut self.skipped, &path, "over size cap");
                continue;
            }
            let bytes = match fs::read(&target) {
                Ok(b) => b,
                Err(_) => {
                    push_skip(&mut self.skipped, &path, "unreadable");
                    continue;
                }
            };
            if !is_text(&bytes) {
                push_skip(&mut self.skipped, &path, "binary");
                continue;
            }
            let size = bytes.len() as u64;
            if stored(self.baseline_bytes, self.result_total, size) > self.max_total_bytes {
                push_skip(&mut self.skipped, &path, "total size cap");
                continue;
            }
            let blob = format!("result-{}.bin", self.result_index);
            self.result_index += 1;
            write_blob(self.store, self.id, &blob, &bytes)?;
            self.result_total = self.result_total.saturating_add(size);
            self.changed.push(ChangedFile {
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
        Ok(())
    }
}
