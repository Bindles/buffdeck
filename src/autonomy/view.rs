//! Task board views: merged local and remote board entries, column views,
//! filters, JSON snapshots, blockers, and the next step line.

use super::*;

use serde_json::{Value, json};
use std::collections::HashSet;

use crate::autopilot::{MAX_TASK_TRIES, Task};
use crate::build::Build;

/// One board card with its home PC label. Local tasks always carry this PC
/// as home; remote tasks carry the home PC from their accepted event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardEntry {
    pub task: Task,
    pub home: String,
    pub remote: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoardView {
    pub waiting: Vec<BoardEntry>,
    pub running: Vec<BoardEntry>,
    pub needs_you: Vec<BoardEntry>,
    pub done: Vec<BoardEntry>,
}

impl BoardView {
    pub fn column(&self, col: BoardColumn) -> &[BoardEntry] {
        match col {
            BoardColumn::Waiting => &self.waiting,
            BoardColumn::Running => &self.running,
            BoardColumn::NeedsYou => &self.needs_you,
            BoardColumn::Done => &self.done,
        }
    }
}

/// Board filter: exact project and/or build id, case-insensitive. Empty
/// fields match everything, so the default filter leaves the board unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoardFilter {
    pub project: String,
    pub build: String,
}

impl BoardFilter {
    pub fn is_empty(&self) -> bool {
        self.project.trim().is_empty() && self.build.trim().is_empty()
    }

    pub fn matches(&self, task: &Task) -> bool {
        let project = self.project.trim();
        let build = self.build.trim();
        (project.is_empty() || task.project.trim().eq_ignore_ascii_case(project))
            && (build.is_empty() || task.build_id.trim().eq_ignore_ascii_case(build))
    }

    pub fn matches_report(&self, id: &str, project: &str) -> bool {
        let want_project = self.project.trim();
        let want_build = self.build.trim();
        (want_project.is_empty() || project.trim().eq_ignore_ascii_case(want_project))
            && (want_build.is_empty() || id.trim().eq_ignore_ascii_case(want_build))
    }

    pub fn json(&self) -> Value {
        json!({
            "project": self.project.trim(),
            "build": self.build.trim(),
        })
    }
}

/// Apply a board filter to an existing column view without re-sorting.
pub fn filter_board_view(view: BoardView, filter: &BoardFilter) -> BoardView {
    if filter.is_empty() {
        return view;
    }
    let keep = |list: Vec<BoardEntry>| -> Vec<BoardEntry> {
        list.into_iter()
            .filter(|entry| filter.matches(&entry.task))
            .collect()
    };
    BoardView {
        waiting: keep(view.waiting),
        running: keep(view.running),
        needs_you: keep(view.needs_you),
        done: keep(view.done),
    }
}

/// Merge local tasks and remote cached tasks into the same four board columns.
/// Local tasks win if a remote row uses the same task id (one home per task).
pub fn board_entries(
    local: &[Task],
    local_home: &str,
    remote: &[RemoteTask],
    now: i64,
) -> BoardView {
    let local_home = clean_board_home(local_home);
    let local_ids: HashSet<String> = local.iter().map(|t| t.id.clone()).collect();
    let mut entries: Vec<BoardEntry> = local
        .iter()
        .map(|t| BoardEntry {
            task: t.clone(),
            home: local_home.clone(),
            remote: false,
        })
        .collect();
    for rt in remote {
        if rt.deleted || rt.id.is_empty() || local_ids.contains(&rt.id) {
            continue;
        }
        entries.push(BoardEntry {
            task: rt.as_task(),
            home: rt.home.clone(),
            remote: true,
        });
    }
    let mut out = BoardView::default();
    for e in entries {
        match classify_task(&e.task) {
            BoardColumn::Waiting => out.waiting.push(e),
            BoardColumn::Running => out.running.push(e),
            BoardColumn::NeedsYou => out.needs_you.push(e),
            BoardColumn::Done => {
                if now.saturating_sub(e.task.updated_at) <= BOARD_DONE_WINDOW_MS {
                    out.done.push(e);
                }
            }
        }
    }
    out.waiting.sort_by(|a, b| {
        prio_rank(&a.task.priority)
            .cmp(&prio_rank(&b.task.priority))
            .then(a.task.created_at.cmp(&b.task.created_at))
            .then(a.task.id.cmp(&b.task.id))
    });
    out.running.sort_by(|a, b| {
        a.task
            .updated_at
            .cmp(&b.task.updated_at)
            .then(a.task.id.cmp(&b.task.id))
    });
    out.needs_you.sort_by(|a, b| {
        b.task
            .updated_at
            .cmp(&a.task.updated_at)
            .then(a.task.id.cmp(&b.task.id))
    });
    out.done.sort_by(|a, b| {
        b.task
            .updated_at
            .cmp(&a.task.updated_at)
            .then(a.task.id.cmp(&b.task.id))
    });
    out
}

pub(crate) fn board_row_json(e: &BoardEntry) -> Value {
    let t = &e.task;
    let worker = if t.account.trim().is_empty() {
        String::new()
    } else if t.account.contains('/') {
        t.account.clone()
    } else {
        format!("{}/{}", e.home, t.account.trim())
    };
    json!({
        "id": t.id,
        "home": e.home,
        "remote": e.remote,
        "title": t.title,
        "project": t.project,
        "status": t.status,
        "account": t.account,
        "worker": worker,
        "priority": t.priority,
        "tries": t.tries,
        "build_id": t.build_id,
        "stage": t.stage,
        "result": t.result,
        "check": t.check,
        "check_state": t.check_state,
        "created_at": t.created_at,
        "updated_at": t.updated_at,
    })
}

/// Snapshot for `buffdeck-msg task board --json` and `/ctl/task-board`.
pub fn board_snapshot_json(
    local: &[Task],
    local_home: &str,
    remote: &[RemoteTask],
    now: i64,
) -> Value {
    let view = board_entries(local, local_home, remote, now);
    board_view_json(view, local_home, None)
}

/// Filtered snapshot with an optional echo of the active filter.
pub fn board_snapshot_json_filtered(
    local: &[Task],
    local_home: &str,
    remote: &[RemoteTask],
    now: i64,
    filter: &BoardFilter,
) -> Value {
    let view = filter_board_view(board_entries(local, local_home, remote, now), filter);
    let echo = if filter.is_empty() {
        None
    } else {
        Some(filter)
    };
    board_view_json(view, local_home, echo)
}

pub(crate) fn board_view_json(
    view: BoardView,
    local_home: &str,
    filter: Option<&BoardFilter>,
) -> Value {
    let rows = |list: &[BoardEntry]| -> Vec<Value> { list.iter().map(board_row_json).collect() };
    let mut out = json!({
        "ok": true,
        "home": clean_board_home(local_home),
        "columns": {
            "waiting": rows(&view.waiting),
            "running": rows(&view.running),
            "needs_you": rows(&view.needs_you),
            "done": rows(&view.done),
        },
        "counts": {
            "waiting": view.waiting.len(),
            "running": view.running.len(),
            "needs_you": view.needs_you.len(),
            "done": view.done.len(),
        },
    });
    if let Some(f) = filter {
        out["filter"] = f.json();
    }
    out
}

pub(crate) fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        word.to_string()
    } else {
        format!("{}s", word)
    }
}

/// Short, concrete items that need a human: failed or exhausted tasks, failed
/// or paused builds, no worker account, or no signed-in brain account.
pub fn blockers(
    tasks: &[Task],
    builds: &[Build],
    idle_workers: usize,
    brain_ready: bool,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if !brain_ready {
        out.push("No signed-in account can be the brain. Sign in first.".into());
    }
    let failed = tasks.iter().filter(|t| t.status == "failed").count();
    if failed > 0 {
        out.push(format!(
            "{} failed {}. Open the task board and press RETRY.",
            failed,
            plural(failed, "task")
        ));
    }
    let exhausted = tasks
        .iter()
        .filter(|t| t.status == "pending" && t.tries >= MAX_TASK_TRIES)
        .count();
    if exhausted > 0 {
        out.push(format!(
            "{} {} used all {} tries. Open the task board and press RETRY.",
            exhausted,
            if exhausted == 1 { "task" } else { "tasks" },
            MAX_TASK_TRIES
        ));
    }
    let failed_b = builds.iter().filter(|b| b.status == "failed").count();
    if failed_b > 0 {
        out.push(format!(
            "{} failed {}. Read the report, fix it, then start a new build or reopen tasks.",
            failed_b,
            plural(failed_b, "build")
        ));
    }
    let paused_b = builds.iter().filter(|b| b.status == "paused").count();
    if paused_b > 0 {
        out.push(format!(
            "{} paused {}. Press RESUME in BUILD LOOP to continue.",
            paused_b,
            plural(paused_b, "build")
        ));
    }
    let waiting = tasks
        .iter()
        .filter(|t| classify_task(t) == BoardColumn::Waiting)
        .count();
    let running = tasks
        .iter()
        .filter(|t| classify_task(t) == BoardColumn::Running)
        .count();
    if waiting > 0 && idle_workers == 0 && running == 0 && brain_ready {
        out.push("No idle worker account. Sign in another account or free a chat.".into());
    }
    out
}

/// One-line next step or live state for the autonomy card and CLI status.
#[allow(clippy::too_many_arguments)]
pub fn next_step(
    tasks: &[Task],
    builds: &[Build],
    brain_enabled: bool,
    away: bool,
    auto_dispatch: bool,
    sleeping: bool,
    idle_workers: usize,
    a2a_open: usize,
) -> String {
    let waiting = tasks
        .iter()
        .filter(|t| classify_task(t) == BoardColumn::Waiting)
        .count();
    let running = tasks
        .iter()
        .filter(|t| classify_task(t) == BoardColumn::Running)
        .count();
    let needs_you = tasks
        .iter()
        .filter(|t| classify_task(t) == BoardColumn::NeedsYou)
        .count();
    let active_builds = builds.iter().filter(|b| b.status == "active").count();
    if !brain_enabled && !(away && auto_dispatch) {
        return "Turn on AUTONOMOUS MODE to start the brain and workers.".into();
    }
    if !auto_dispatch {
        return "Turn on AUTO-DISPATCH so idle accounts can take ready tasks.".into();
    }
    if !away {
        return "Turn on AUTONOMOUS MODE (away mode) to work without you.".into();
    }
    if needs_you > 0 {
        return format!(
            "Needs you: fix {} {} in the NEEDS YOU column.",
            needs_you,
            plural(needs_you, "item")
        );
    }
    if sleeping {
        if a2a_open > 0 {
            return format!(
                "Brain is idle. {} unhandled a2a {} wait; RUN NOW wakes and imports.",
                a2a_open,
                if a2a_open == 1 { "ask" } else { "asks" }
            );
        }
        return "Brain is idle. New work wakes it; RUN NOW runs a step now.".into();
    }
    if waiting > 0 && idle_workers > 0 {
        return format!(
            "Ready: dispatch {} waiting {} to {} idle {}.",
            waiting,
            plural(waiting, "task"),
            idle_workers,
            plural(idle_workers, "worker")
        );
    }
    if waiting > 0 && running == 0 {
        return "No idle worker account. Sign in another account or free a chat.".into();
    }
    if running > 0 {
        return format!(
            "Running: {} {} in hand; next waiting task starts when a worker is free.",
            running,
            plural(running, "task")
        );
    }
    if a2a_open > 0 {
        return format!(
            "Import {} unhandled a2a {} (AUTO-IMPORT).",
            a2a_open,
            if a2a_open == 1 { "ask" } else { "asks" }
        );
    }
    if active_builds > 0 {
        return format!(
            "Build loop is advancing {} active {}.",
            active_builds,
            plural(active_builds, "build")
        );
    }
    "All quiet. Add a task or start a build.".into()
}
