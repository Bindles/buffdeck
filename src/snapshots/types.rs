//! Snapshot limits, records, reports, UI state and the send action.

use serde::{Deserialize, Serialize};

/// Largest number of files saved in one turn snapshot.
pub const MAX_SNAPSHOT_FILES: usize = 200;
/// Largest single file saved in a turn snapshot (2 MiB).
pub const MAX_SNAPSHOT_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Largest total bytes saved in one turn snapshot (20 MiB).
pub const MAX_SNAPSHOT_BYTES: u64 = 20 * 1024 * 1024;
/// Oldest snapshots are pruned above this count.
pub const MAX_SNAPSHOT_COUNT: usize = 20;
pub(super) const MANIFEST_VERSION: u32 = 1;
/// Largest number of git-listed paths a snapshot will consider (keeps the
/// manifest bounded; larger projects skip turn snapshots with a clear note).
pub(super) const MAX_SNAPSHOT_PATHS: usize = 10_000;
/// Largest number of skipped-file rows kept in one snapshot manifest.
pub(super) const MAX_SKIPPED_ENTRIES: usize = 400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotState {
    #[default]
    Active,
    Completed,
    Undone,
}

/// One file that was left out of a snapshot or an undo for safety.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedFile {
    pub path: String,
    pub reason: String,
}

/// One changed file between the snapshot baseline and the end of a turn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    /// `modified`, `created`, or `deleted`.
    pub kind: String,
    #[serde(default)]
    pub baseline_blob: Option<String>,
    #[serde(default)]
    pub baseline_hash: Option<String>,
    #[serde(default)]
    pub baseline_size: u64,
    #[serde(default)]
    pub result_blob: Option<String>,
    #[serde(default)]
    pub result_hash: Option<String>,
    #[serde(default)]
    pub result_size: u64,
}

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

/// Render-friendly summary of one turn snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotReport {
    pub id: String,
    pub state: SnapshotState,
    pub changed: Vec<ChangedFile>,
    pub skipped: Vec<SkippedFile>,
    pub undo_restored: Vec<String>,
    pub undo_skipped: Vec<SkippedFile>,
    pub undo_failed: Vec<SkippedFile>,
    pub baseline_count: usize,
    pub baseline_bytes: u64,
    pub note: String,
}

impl SnapshotReport {
    pub(super) fn from_manifest(m: &Manifest) -> Self {
        Self {
            id: m.id.clone(),
            state: m.state,
            changed: m.changed.clone(),
            skipped: m.skipped.clone(),
            undo_restored: m.undo_restored.clone(),
            undo_skipped: m.undo_skipped.clone(),
            undo_failed: m.undo_failed.clone(),
            baseline_count: m.baseline.len(),
            baseline_bytes: m.baseline_bytes,
            note: m.note.clone(),
        }
    }
}

/// Result of UNDO TURN for one snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoReport {
    pub id: String,
    pub restored: Vec<String>,
    pub skipped: Vec<SkippedFile>,
    pub failed: Vec<SkippedFile>,
    pub report: SnapshotReport,
}

/// Per-chat-tab snapshot state shown in the CHAT view.
#[derive(Clone, Debug, Default)]
pub struct SnapshotUi {
    /// Snapshot captured for the turn that is still running.
    pub active_id: Option<String>,
    /// Last finalized or undone turn snapshot for this tab.
    pub last: Option<SnapshotReport>,
    /// Short status/error line for the panel.
    pub note: String,
}

/// What a send should do with the tab's turn snapshot. A follow-up prompt
/// typed while the CLI is still working keeps the active baseline, so the
/// whole running turn can still be undone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendSnapshotAction {
    Capture,
    FinalizeThenCapture,
    KeepActive,
}

pub fn send_snapshot_action(has_active: bool, working: bool) -> SendSnapshotAction {
    match (has_active, working) {
        (true, true) => SendSnapshotAction::KeepActive,
        (true, false) => SendSnapshotAction::FinalizeThenCapture,
        (false, _) => SendSnapshotAction::Capture,
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Limits {
    pub(super) max_files: usize,
    pub(super) max_file_bytes: u64,
    pub(super) max_total_bytes: u64,
    pub(super) max_snapshots: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_files: MAX_SNAPSHOT_FILES,
            max_file_bytes: MAX_SNAPSHOT_FILE_BYTES,
            max_total_bytes: MAX_SNAPSHOT_BYTES,
            max_snapshots: MAX_SNAPSHOT_COUNT,
        }
    }
}
