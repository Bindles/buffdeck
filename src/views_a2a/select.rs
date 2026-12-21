//! A2A render selection: visible threads for the active mode and the resolved selected thread id.

use super::types::A2aMode;
use crate::a2a::{Snapshot, ThreadRow};
use crate::app::AppView;

/// Visible threads for the active mode and the selected thread id. Keeps the
/// current selection when it is visible; otherwise selects the first visible
/// thread unless the mode is Notes.
pub(super) fn a2a_select_thread<'a>(
    app: &mut AppView,
    snap: &'a Snapshot,
) -> (Vec<&'a ThreadRow>, Option<String>) {
    let visible_threads: Vec<&ThreadRow> = match app.a2a_ui.mode {
        A2aMode::Open => snap.threads.iter().filter(|t| t.open).collect(),
        _ => snap.threads.iter().collect(),
    };
    let mut selected_id = app
        .a2a_ui
        .selected
        .clone()
        .filter(|id| visible_threads.iter().any(|t| &t.id == id));
    if selected_id.is_none() && app.a2a_ui.mode != A2aMode::Notes {
        selected_id = visible_threads.first().map(|t| t.id.clone());
        app.a2a_ui.selected = selected_id.clone();
    }
    (visible_threads, selected_id)
}
