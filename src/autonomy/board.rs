//! Kanban task board model: columns, task classification, and grouping.
use std::collections::HashSet;

use crate::autopilot::{MAX_TASK_TRIES, Task};

/// Columns of the kanban task board, in display order.
pub const BOARD_COLUMNS: [BoardColumn; 4] = [
    BoardColumn::Waiting,
    BoardColumn::Running,
    BoardColumn::NeedsYou,
    BoardColumn::Done,
];

/// Most cards shown in one board column. Extra work is shown as a count.
pub const BOARD_COLUMN_LIMIT: usize = 2;
/// Most old saved-report cards shown in the board history row.
pub const BOARD_HISTORY_LIMIT: usize = 6;
/// Most project/build filter buttons shown per kind on the card.
pub const BOARD_FILTER_CHIP_LIMIT: usize = 4;

/// Finished cards leave the DONE lane after this window.
pub const BOARD_DONE_WINDOW_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardColumn {
    Waiting,
    Running,
    NeedsYou,
    Done,
}

impl BoardColumn {
    /// Short column heading.
    pub fn title(self) -> &'static str {
        match self {
            BoardColumn::Waiting => "WAITING",
            BoardColumn::Running => "RUNNING",
            BoardColumn::NeedsYou => "NEEDS YOU",
            BoardColumn::Done => "DONE",
        }
    }

    /// One-line empty state for the column.
    pub fn empty_hint(self) -> &'static str {
        match self {
            BoardColumn::Waiting => "No tasks wait for a worker.",
            BoardColumn::Running => "No task is in hand right now.",
            BoardColumn::NeedsYou => "Nothing needs you. Good.",
            BoardColumn::Done => "Finished work appears here.",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoardColumns {
    pub waiting: Vec<Task>,
    pub running: Vec<Task>,
    pub needs_you: Vec<Task>,
    pub done: Vec<Task>,
}

impl BoardColumns {
    /// Cards in one column (kept for the local-only board and tests).
    #[allow(dead_code)]
    pub fn column(&self, col: BoardColumn) -> &[Task] {
        match col {
            BoardColumn::Waiting => &self.waiting,
            BoardColumn::Running => &self.running,
            BoardColumn::NeedsYou => &self.needs_you,
            BoardColumn::Done => &self.done,
        }
    }
}

/// Local task ids that need a person: failed or pending with all tries used.
pub fn needs_you_task_ids(tasks: &[Task]) -> HashSet<String> {
    tasks
        .iter()
        .filter(|t| classify_task(t) == BoardColumn::NeedsYou)
        .map(|t| t.id.clone())
        .collect()
}

/// Ids that just entered NEEDS YOU since `seen`, sorted for stable tests.
pub fn newly_needs_you(seen: &HashSet<String>, tasks: &[Task]) -> Vec<String> {
    let mut out: Vec<String> = needs_you_task_ids(tasks)
        .into_iter()
        .filter(|id| !seen.contains(id))
        .collect();
    out.sort();
    out
}

/// Which board column a task belongs to. Failed tasks and pending tasks that
/// used all tries need a human; pending tasks wait; claimed/verifying run.
pub fn classify_task(t: &Task) -> BoardColumn {
    if t.status == "failed" || (t.status == "pending" && t.tries >= MAX_TASK_TRIES) {
        BoardColumn::NeedsYou
    } else if t.status == "pending" {
        BoardColumn::Waiting
    } else if matches!(t.status.as_str(), "claimed" | "verifying") {
        BoardColumn::Running
    } else if t.status == "done" {
        BoardColumn::Done
    } else {
        BoardColumn::Waiting
    }
}

pub(crate) fn prio_rank(p: &str) -> u8 {
    match p {
        "high" => 0,
        "low" => 2,
        _ => 1,
    }
}

/// Group tasks into kanban columns. WAITING is high priority first then
/// oldest; RUNNING is oldest update first; NEEDS YOU and DONE are newest
/// first. DONE keeps only tasks updated inside `BOARD_DONE_WINDOW_MS`.
pub fn board(tasks: &[Task], now: i64) -> BoardColumns {
    let mut out = BoardColumns::default();
    for t in tasks {
        match classify_task(t) {
            BoardColumn::Waiting => out.waiting.push(t.clone()),
            BoardColumn::Running => out.running.push(t.clone()),
            BoardColumn::NeedsYou => out.needs_you.push(t.clone()),
            BoardColumn::Done => {
                if now.saturating_sub(t.updated_at) <= BOARD_DONE_WINDOW_MS {
                    out.done.push(t.clone());
                }
            }
        }
    }
    out.waiting.sort_by(|a, b| {
        prio_rank(&a.priority)
            .cmp(&prio_rank(&b.priority))
            .then(a.created_at.cmp(&b.created_at))
            .then(a.id.cmp(&b.id))
    });
    out.running
        .sort_by(|a, b| a.updated_at.cmp(&b.updated_at).then(a.id.cmp(&b.id)));
    out.needs_you
        .sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
    out.done
        .sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
    out
}
