//! Public snapshot records, reports, UI state and the send action.

use serde::{Deserialize, Serialize};

use super::manifest::Manifest;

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
