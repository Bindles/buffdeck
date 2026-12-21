//! Internal turn-snapshot manifest records: baseline rows, the manifest
//! layout and serde defaults.

use super::limits::{
    MAX_SNAPSHOT_BYTES, MAX_SNAPSHOT_COUNT, MAX_SNAPSHOT_FILE_BYTES, MAX_SNAPSHOT_FILES,
};
use super::types::{ChangedFile, SkippedFile, SnapshotState};
use serde::{Deserialize, Serialize};

pub(super) const MANIFEST_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct BaselineFile {
    pub(super) path: String,
    pub(super) blob: String,
    pub(super) hash: String,
    pub(super) size: u64,
}

fn default_max_files() -> usize {
    MAX_SNAPSHOT_FILES
}
fn default_max_file_bytes() -> u64 {
    MAX_SNAPSHOT_FILE_BYTES
}
fn default_max_total_bytes() -> u64 {
    MAX_SNAPSHOT_BYTES
}
fn default_max_snapshots() -> usize {
    MAX_SNAPSHOT_COUNT
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Manifest {
    #[serde(default = "manifest_version")]
    pub(super) version: u32,
    pub(super) id: String,
    pub(super) root: String,
    pub(super) created_ms: i64,
    #[serde(default)]
    pub(super) finished_ms: i64,
    #[serde(default)]
    pub(super) state: SnapshotState,
    #[serde(default)]
    pub(super) baseline: Vec<BaselineFile>,
    /// Every git-listed path seen at capture, including skipped ones, so a
    /// skipped baseline file is never later mistaken for a new created file.
    #[serde(default)]
    pub(super) baseline_paths: Vec<String>,
    #[serde(default)]
    pub(super) baseline_bytes: u64,
    #[serde(default)]
    pub(super) changed: Vec<ChangedFile>,
    #[serde(default)]
    pub(super) skipped: Vec<SkippedFile>,
    #[serde(default)]
    pub(super) undo_restored: Vec<String>,
    #[serde(default)]
    pub(super) undo_skipped: Vec<SkippedFile>,
    #[serde(default)]
    pub(super) undo_failed: Vec<SkippedFile>,
    #[serde(default)]
    pub(super) note: String,
    #[serde(default = "default_max_files")]
    pub(super) max_files: usize,
    #[serde(default = "default_max_file_bytes")]
    pub(super) max_file_bytes: u64,
    #[serde(default = "default_max_total_bytes")]
    pub(super) max_total_bytes: u64,
    #[serde(default = "default_max_snapshots")]
    pub(super) max_snapshots: usize,
}

fn manifest_version() -> u32 {
    MANIFEST_VERSION
}
