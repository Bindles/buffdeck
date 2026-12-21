use gpui_kit::*;

use crate::app::AppView;
use crate::config::MAX_CHAT_TABS;
use crate::log::bd_log;
use crate::snapshots::SnapshotState;
use crate::theme::pal;
use crate::util::one_line;

impl AppView {
    /// Capture a capped project snapshot for the chat tab before a prompt is
    /// typed into its CLI. Never blocks or fails the send.
    pub fn snapshot_before_send(&mut self, tab: usize) {
        if tab >= MAX_CHAT_TABS || self.is_incognito(tab) {
            return;
        }
        let has_active = self
            .snapshot_ui
            .get(tab)
            .and_then(|u| u.active_id.as_ref())
            .is_some();
        let working = self
            .live
            .get(tab)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.working && l.session.alive());
        match crate::snapshots::send_snapshot_action(has_active, working) {
            // A follow-up prompt typed while the turn is still running joins
            // the active turn; keep its baseline so UNDO TURN covers it all.
            crate::snapshots::SendSnapshotAction::KeepActive => return,
            // If a previous turn ended without an observed working→idle edge,
            // finalize its snapshot before starting a new one.
            crate::snapshots::SendSnapshotAction::FinalizeThenCapture => {
                let prev = self
                    .snapshot_ui
                    .get_mut(tab)
                    .and_then(|u| u.active_id.take());
                if let Some(prev) = prev {
                    self.finish_turn_snapshot(tab, &prev);
                }
            }
            crate::snapshots::SendSnapshotAction::Capture => {}
        }
        let cwd = self
            .live
            .get(tab)
            .and_then(|l| l.as_ref())
            .map(|l| l.cwd.trim().to_string())
            .unwrap_or_default();
        if cwd.is_empty() {
            return;
        }
        match crate::snapshots::capture(&cwd) {
            Ok(Some(rep)) => {
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot active: id={} baseline={} bytes={} tab={}",
                    rep.id,
                    rep.baseline_count,
                    rep.baseline_bytes,
                    tab
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.active_id = Some(rep.id);
                    ui.last = None;
                    ui.note.clear();
                }
            }
            Ok(None) => {}
            Err(e) => {
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot skipped: tab={} err={}",
                    tab,
                    one_line(&e, 100)
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.note = format!("Snapshot skipped: {}", one_line(&e, 90));
                }
            }
        }
    }

    /// Finalize the active turn snapshot for a tab once its turn ends.
    pub fn finalize_turn_snapshot(&mut self, tab: usize) {
        let id = self
            .snapshot_ui
            .get_mut(tab)
            .and_then(|u| u.active_id.take());
        if let Some(id) = id {
            self.finish_turn_snapshot(tab, &id);
        }
    }

    fn finish_turn_snapshot(&mut self, tab: usize, id: &str) {
        match crate::snapshots::finalize_snapshot(id) {
            Ok(rep) => {
                let files = rep
                    .changed
                    .iter()
                    .take(12)
                    .map(|c| format!("{}:{}", c.kind, c.path))
                    .collect::<Vec<_>>()
                    .join(",");
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot finalized: id={} changed={} skipped={} files={} tab={}",
                    rep.id,
                    rep.changed.len(),
                    rep.skipped.len(),
                    files,
                    tab
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.last = Some(rep);
                    ui.note.clear();
                }
            }
            Err(e) => {
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot finalize failed: id={} err={} tab={}",
                    id,
                    one_line(&e, 100),
                    tab
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.note = format!("Snapshot finalize failed: {}", one_line(&e, 90));
                }
            }
        }
    }

    /// UNDO TURN for one tab: restore files only when they still match the
    /// turn's result; skipped/failed files are reported, never forced.
    pub fn chat_undo_turn_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        let Some(last) = self.snapshot_ui.get(tab).and_then(|u| u.last.clone()) else {
            self.toast("No turn snapshot to undo.", pal().muted);
            cx.notify();
            return;
        };
        if last.state == SnapshotState::Undone {
            self.toast("This turn was already undone.", pal().muted);
            cx.notify();
            return;
        }
        if last.state != SnapshotState::Completed {
            self.toast(
                "The turn snapshot is still active. Wait for the turn to end.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        if last.changed.is_empty() {
            self.toast("The last turn changed no project files.", pal().muted);
            cx.notify();
            return;
        }
        match crate::snapshots::undo_snapshot(&last.id) {
            Ok(rep) => {
                let restored = rep.restored.len();
                let skipped = rep.skipped.len();
                let failed = rep.failed.len();
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot undone: id={} restored={} skipped={} failed={} restored_files={} skipped_files={} failed_files={} tab={}",
                    rep.id,
                    restored,
                    skipped,
                    failed,
                    rep.restored
                        .iter()
                        .take(12)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(","),
                    rep.skipped
                        .iter()
                        .take(8)
                        .map(|s| format!("{}:{}", s.path, s.reason))
                        .collect::<Vec<_>>()
                        .join(","),
                    rep.failed
                        .iter()
                        .take(8)
                        .map(|s| format!("{}:{}", s.path, s.reason))
                        .collect::<Vec<_>>()
                        .join(","),
                    tab
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.last = Some(rep.report.clone());
                    ui.note = if failed > 0 {
                        format!(
                            "Undo incomplete: {} restored, {} skipped, {} failed.",
                            restored, skipped, failed
                        )
                    } else if skipped > 0 {
                        format!(
                            "Restored {} file(s). {} file(s) changed since the turn and stayed as they are.",
                            restored, skipped
                        )
                    } else {
                        format!("Restored {} file(s) from the turn snapshot.", restored)
                    };
                }
                let msg = if failed > 0 {
                    format!(
                        "Undo incomplete: {} restored, {} skipped, {} failed.",
                        restored, skipped, failed
                    )
                } else if skipped > 0 {
                    format!(
                        "Undid {} file(s); {} skipped because they changed since the turn.",
                        restored, skipped
                    )
                } else {
                    format!("Undid the turn: restored {} file(s).", restored)
                };
                self.toast(msg, if failed > 0 { pal().rose } else { pal().lime });
            }
            Err(e) => {
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot undo failed: id={} err={} tab={}",
                    last.id,
                    one_line(&e, 100),
                    tab
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.note = format!("Undo failed: {}", one_line(&e, 90));
                }
                self.toast(format!("Undo failed: {}", one_line(&e, 90)), pal().rose);
            }
        }
        cx.notify();
    }
}
