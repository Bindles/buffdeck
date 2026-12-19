//! Autonomous mode: one switch for the hands-free pipeline (brain, away
//! ticks, auto-dispatch, build step, a2a import) plus the kanban task board.
//!
//! The pure helpers here group tasks into board columns and describe what the
//! mode is doing or waiting for. `AppView` methods in this module own the
//! runtime switch; the app builds the JSON status from these helpers.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::app::AppView;
use crate::autopilot::{MAX_TASK_TRIES, Task};
use crate::build::Build;
use crate::config::MAX_PROFILES;
use crate::log::bd_log;
use crate::theme::pal;
use crate::util::{now_ms, one_line};

impl AppView {
    /// True while the hands-free pipeline is active: the explicit switch,
    /// night mode, or away mode with auto-dispatch on.
    pub fn autonomy_active(&self) -> bool {
        self.autonomy_on
            || self.night_on
            || (self.settings.brain_enabled && self.brain_away && self.settings.auto_dispatch)
    }

    /// True when at least one on, unlocked account is signed in.
    pub fn autonomy_ready(&self) -> bool {
        (0..MAX_PROFILES).any(|a| {
            self.settings.account_on(a)
                && !self.settings.account_locked(a)
                && self.profiles.get(a).is_some_and(|p| p.logged_in)
        })
    }

    /// True when `account` can be the brain right now.
    fn autonomy_brain_ok(&self, account: usize) -> bool {
        self.account_block_reason(account).is_none()
            && self.profiles.get(account).is_some_and(|p| p.logged_in)
    }

    /// Snapshot for the card and `buffdeck-msg autonomy status`.
    pub fn autonomy_status_json(&self) -> Value {
        let now = now_ms();
        let tasks = crate::autopilot::list(None, None);
        let builds = crate::build::list(None);
        let columns = board(&tasks, now);
        let idle = self.idle_account_labels();
        let brain_enabled = self.settings.brain_enabled;
        let away = self.brain_away;
        let night = self.night_on;
        let sleeping = self.brain_sleeping;
        let auto_dispatch = self.settings.auto_dispatch;
        let account = self.brain_account_index();
        let account_label = format!("a{}", account + 1);
        let account_name = self.brain_profile_name(account);
        let ready = self.autonomy_ready();
        let a2a_hub = crate::a2a::resolve_hub().is_some();
        let a2a_open = crate::a2a::open_direct_count_cached(now);
        let blocker_lines = blockers(&tasks, &builds, idle.len(), ready);
        let step = next_step(
            &tasks,
            &builds,
            brain_enabled,
            away || night,
            auto_dispatch,
            sleeping,
            idle.len(),
            a2a_open,
        );
        let builds_active = builds.iter().filter(|b| b.status == "active").count();
        let builds_paused = builds.iter().filter(|b| b.status == "paused").count();
        let builds_failed = builds.iter().filter(|b| b.status == "failed").count();
        let last_action = if self.autonomy_last_action.trim().is_empty() {
            "Autonomous mode is off.".to_string()
        } else {
            self.autonomy_last_action.clone()
        };
        let digest_file = digest_path();
        let digest = if digest_file.is_file() {
            digest_file.display().to_string()
        } else {
            String::new()
        };
        json!({
            "ok": true,
            "on": self.autonomy_active(),
            "ready": ready,
            "since_ms": self.autonomy_started_ms,
            "last_action": last_action,
            "runs": self.autonomy_runs,
            "brain": brain_enabled,
            "away": away,
            "night": night,
            "sleeping": sleeping,
            "auto_dispatch": auto_dispatch,
            "a2a_auto_import": self.settings.a2a_auto_import,
            "a2a_hub": a2a_hub,
            "brain_account_label": account_label,
            "brain_account_name": account_name,
            "idle_workers": idle.len(),
            "idle_labels": idle,
            "waiting": columns.waiting.len(),
            "running": columns.running.len(),
            "needs_you": columns.needs_you.len(),
            "done": columns.done.len(),
            "builds_active": builds_active,
            "builds_paused": builds_paused,
            "builds_failed": builds_failed,
            "blockers": blocker_lines,
            "next_step": step,
            "digest": digest,
        })
    }

    /// Publish the autonomy snapshot for `buffdeck-msg autonomy status`.
    pub fn publish_autonomy_status(&self) {
        self.control
            .set_autonomy_status(self.autonomy_status_json());
    }

    /// Clear the mode flag when away/night/brain/close paths end it. Callers
    /// publish the fresh status and redraw.
    pub fn autonomy_mark_off(&mut self, why: &str) {
        let was_on = self.autonomy_on;
        self.autonomy_on = false;
        self.auto_dispatch_next_ms = 0;
        if was_on {
            // Write the digest while the last action and start time are intact.
            self.write_autonomy_digest(why);
        }
        if !why.trim().is_empty() {
            self.autonomy_last_action = why.trim().to_string();
        }
        self.autonomy_started_ms = 0;
    }

    /// Turn AUTONOMOUS MODE on: pick a signed-in brain if needed, enable away
    /// mode, AUTO-DISPATCH, and a2a auto-import when a hub exists.
    pub fn autonomy_enable(&mut self, cx: &mut gpui_kit::Context<Self>) -> bool {
        if !self.freebuff_auto_allowed() {
            let msg = self.freebuff_auto_block_message().to_string();
            self.autonomy_last_action = msg.clone();
            self.toast(msg, pal().amber);
            self.publish_brain_status();
            cx.notify();
            return false;
        }
        let account = self.brain_account_index();
        let cur_ok = self.autonomy_brain_ok(account);
        if (!self.settings.brain_enabled || !cur_ok) && !self.brain_enable_auto(cx) {
            self.autonomy_last_action = if self.brain_last_note.trim().is_empty() {
                "Could not start: sign in to an account first.".into()
            } else {
                format!("Could not start: {}", one_line(&self.brain_last_note, 100))
            };
            bd_log!(info, "autonomy", "on blocked: no usable brain account");
            self.publish_brain_status();
            cx.notify();
            return false;
        }
        if !self.brain_away && !self.brain_set_away(true, cx) {
            self.autonomy_last_action = if self.brain_last_note.trim().is_empty() {
                "Could not start away mode: check the brain chat.".into()
            } else {
                format!(
                    "Could not start away mode: {}",
                    one_line(&self.brain_last_note, 100)
                )
            };
            bd_log!(info, "autonomy", "on blocked: away mode could not start");
            self.publish_brain_status();
            cx.notify();
            return false;
        }
        let mut settings_changed = false;
        if !self.settings.auto_dispatch {
            self.settings.auto_dispatch = true;
            settings_changed = true;
        }
        if !self.settings.a2a_auto_import && crate::a2a::resolve_hub().is_some() {
            self.settings.a2a_auto_import = true;
            settings_changed = true;
        }
        if settings_changed {
            self.save_settings();
        }
        let now = now_ms();
        self.autonomy_on = true;
        self.autonomy_started_ms = now;
        self.auto_dispatch_next_ms = 0;
        self.brain_sleeping = false;
        if self.brain_away {
            self.brain_next_tick_ms = now + 500;
        }
        self.autonomy_last_action =
            "Autonomous mode ON: brain, away ticks, auto-dispatch and a2a import".into();
        bd_log!(info, "autonomy", "autonomous mode on");
        self.toast(
            "Autonomous mode ON. The brain and idle workers take over.",
            pal().lime,
        );
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Turn AUTONOMOUS MODE off: end away or night mode so no ticks, auto
    /// dispatches, or background imports start. The brain chat stays open.
    pub fn autonomy_disable(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let was = self.autonomy_active();
        // Snapshot the running mode before STOP clears night/away and last_action.
        let snap = self.digest_snapshot(self.autonomy_started_ms, &self.autonomy_last_action);
        self.autonomy_on = false;
        self.autonomy_started_ms = 0;
        self.auto_dispatch_next_ms = 0;
        if self.night_on {
            self.night_toggle(cx);
        } else if self.brain_away {
            self.brain_set_away(false, cx);
        }
        self.autonomy_last_action = "Autonomous mode off".into();
        if was {
            // STOP writes the mode summary for the user to read later.
            self.write_autonomy_digest_snapshot("Stopped by user", &snap);
            bd_log!(info, "autonomy", "autonomous mode off");
            self.toast("Autonomous mode OFF.", pal().muted);
        }
        self.publish_brain_status();
        cx.notify();
    }

    /// Mode flags and action captured before STOP clears them, so the digest
    /// describes the mode that was running, not the state after stopping.
    fn digest_snapshot(&self, started_ms: i64, last_action: &str) -> DigestSnapshot {
        DigestSnapshot {
            started_ms,
            last_action: last_action.to_string(),
            brain: self.settings.brain_enabled,
            away: self.brain_away,
            night: self.night_on,
            auto_dispatch: self.settings.auto_dispatch,
            a2a_auto_import: self.settings.a2a_auto_import,
        }
    }

    /// Write the AUTONOMY.md summary in the brain folder when the mode stops
    /// (STOP, `autonomy off`, or an away/night end). Returns the file path.
    pub fn write_autonomy_digest(&self, reason: &str) -> Option<std::path::PathBuf> {
        let snap = self.digest_snapshot(self.autonomy_started_ms, &self.autonomy_last_action);
        self.write_autonomy_digest_snapshot(reason, &snap)
    }

    fn write_autonomy_digest_snapshot(
        &self,
        reason: &str,
        snap: &DigestSnapshot,
    ) -> Option<std::path::PathBuf> {
        let now = now_ms();
        let tasks = crate::autopilot::list(None, None);
        let builds = crate::build::list(None);
        let idle = self.idle_account_labels();
        let input = DigestInput {
            now,
            reason,
            runs: self.autonomy_runs,
            started_ms: snap.started_ms,
            last_action: &snap.last_action,
            brain: snap.brain,
            away: snap.away,
            night: snap.night,
            auto_dispatch: snap.auto_dispatch,
            a2a_auto_import: snap.a2a_auto_import,
            tasks: &tasks,
            builds: &builds,
            idle_workers: idle.len(),
            brain_ready: self.autonomy_ready(),
            a2a_open: crate::a2a::open_direct_count_cached(now),
        };
        write_digest_file(&input)
    }

    /// Toggle AUTONOMOUS MODE from the card, brain dialog, or top bar.
    pub fn autonomy_toggle(&mut self, cx: &mut gpui_kit::Context<Self>) {
        if self.autonomy_active() {
            self.autonomy_disable(cx);
        } else {
            self.autonomy_enable(cx);
        }
    }

    /// Run one manual autonomy cycle now: build step, optional a2a import,
    /// wake the brain tick when away mode is on, and dispatch one ready task.
    pub fn autonomy_run_now(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let now = now_ms();
        let _ = self.control.build_step_in_background();
        if self.settings.a2a_auto_import {
            let _ = self.control.a2a_import_in_background();
        }
        self.autonomy_runs = self.autonomy_runs.saturating_add(1);
        self.auto_dispatch_next_ms = now + 15_000;
        self.brain_sleeping = false;
        if self.brain_away {
            self.brain_next_tick_ms = now + 500;
        }
        if self.settings.brain_enabled {
            self.brain_dispatch_next(cx);
        } else {
            let out = self.control.handle_task_dispatch(None);
            if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                if out["task"].is_null() {
                    self.toast("No pending tasks.", pal().muted);
                } else {
                    let id = out["task"]["id"].as_str().unwrap_or("?");
                    let acct = out["account"].as_str().unwrap_or("a worker");
                    let title = one_line(out["task"]["title"].as_str().unwrap_or(""), 40);
                    self.toast(
                        format!("Dispatched {} to {}: {}", id, acct, title),
                        pal().lime,
                    );
                }
            } else {
                let err = out
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("dispatch failed");
                self.toast(format!("Run now: {}", err), pal().amber);
            }
        }
        self.autonomy_last_action = format!(
            "Manual run #{}: build step, import check, next task",
            self.autonomy_runs
        );
        bd_log!(
            info,
            "autonomy",
            "manual run #{} started",
            self.autonomy_runs
        );
        self.publish_brain_status();
        cx.notify();
    }

    /// Handle commands from `buffdeck-msg autonomy on|off|run` in the app tick.
    pub fn handle_autonomy_commands(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let commands = self.control.take_autonomy_commands();
        if commands.is_empty() {
            return;
        }
        for cmd in commands {
            let action = cmd
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            match action.as_str() {
                "on" | "enable" | "start" => {
                    self.autonomy_enable(cx);
                }
                "off" | "disable" | "stop" => {
                    self.autonomy_disable(cx);
                }
                "run" | "now" => {
                    self.autonomy_run_now(cx);
                }
                other => {
                    bd_log!(info, "autonomy", "unknown command '{}'", other);
                }
            }
        }
        self.publish_brain_status();
    }
}

/// Columns of the kanban task board, in display order.
pub const BOARD_COLUMNS: [BoardColumn; 4] = [
    BoardColumn::Waiting,
    BoardColumn::Running,
    BoardColumn::NeedsYou,
    BoardColumn::Done,
];

/// Most cards shown in one board column. Extra work is shown as a count.
pub const BOARD_COLUMN_LIMIT: usize = 2;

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
    /// Cards in one column.
    pub fn column(&self, col: BoardColumn) -> &[Task] {
        match col {
            BoardColumn::Waiting => &self.waiting,
            BoardColumn::Running => &self.running,
            BoardColumn::NeedsYou => &self.needs_you,
            BoardColumn::Done => &self.done,
        }
    }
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

fn prio_rank(p: &str) -> u8 {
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

fn plural(n: usize, word: &str) -> String {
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
    if !brain_enabled {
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

/// File name of the autonomy digest in the brain folder.
pub const DIGEST_FILE: &str = "AUTONOMY.md";
/// Longest autonomy digest kept.
pub const DIGEST_MAX_LINES: usize = 60;
pub const DIGEST_MAX_CHARS: usize = 8_000;

/// Where the autonomy digest lives: `<buffdeck_home>/brain/AUTONOMY.md`.
pub fn digest_path() -> std::path::PathBuf {
    crate::brain::office_dir().join(DIGEST_FILE)
}

struct DigestSnapshot {
    started_ms: i64,
    last_action: String,
    brain: bool,
    away: bool,
    night: bool,
    auto_dispatch: bool,
    a2a_auto_import: bool,
}

/// Plain inputs for the AUTONOMY.md digest (pure and easy to test).
pub struct DigestInput<'a> {
    pub now: i64,
    pub reason: &'a str,
    pub runs: u32,
    pub started_ms: i64,
    pub last_action: &'a str,
    pub brain: bool,
    pub away: bool,
    pub night: bool,
    pub auto_dispatch: bool,
    pub a2a_auto_import: bool,
    pub tasks: &'a [Task],
    pub builds: &'a [Build],
    pub idle_workers: usize,
    pub brain_ready: bool,
    pub a2a_open: usize,
}

fn word_on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Build the plain-text AUTONOMY.md summary: what ran, board counts,
/// blockers, and the next step. It never includes prompt text or secrets.
pub fn digest_text(input: &DigestInput<'_>) -> String {
    let now = input.now;
    let columns = board(input.tasks, now);
    let builds_active = input.builds.iter().filter(|b| b.status == "active").count();
    let builds_paused = input.builds.iter().filter(|b| b.status == "paused").count();
    let builds_failed = input.builds.iter().filter(|b| b.status == "failed").count();
    let step = next_step(
        input.tasks,
        input.builds,
        input.brain,
        input.away || input.night,
        input.auto_dispatch,
        false,
        input.idle_workers,
        input.a2a_open,
    );
    let lines = blockers(
        input.tasks,
        input.builds,
        input.idle_workers,
        input.brain_ready,
    );
    let reason = one_line(input.reason, 120);
    let reason = if reason.is_empty() {
        "unknown".to_string()
    } else {
        reason
    };
    let action = one_line(input.last_action, 160);
    let started = if input.started_ms > 0 {
        crate::util::fmt_datetime(input.started_ms)
    } else {
        "not recorded".to_string()
    };
    let ran = if input.runs == 0 {
        "no runs".to_string()
    } else {
        format!("{} {}", input.runs, plural(input.runs as usize, "run"))
    };
    let mut out = String::new();
    out.push_str("# Autonomy digest\n\n");
    out.push_str(&format!("When: {}\n", crate::util::fmt_datetime(now)));
    out.push_str(&format!("Reason: {}\n", reason));
    out.push_str(&format!(
        "Mode: brain {} · away {} · night {} · auto-dispatch {} · a2a import {}\n",
        word_on_off(input.brain),
        word_on_off(input.away),
        word_on_off(input.night),
        word_on_off(input.auto_dispatch),
        word_on_off(input.a2a_auto_import),
    ));
    out.push_str(&format!(
        "Ran: {} · idle workers {} · started {}\n",
        ran, input.idle_workers, started
    ));
    if !action.is_empty() {
        out.push_str(&format!("Last action: {}\n", action));
    }
    out.push_str("\n## Board\n");
    out.push_str(&format!(
        "Waiting: {} · Running: {} · Needs you: {} · Done: {}\n",
        columns.waiting.len(),
        columns.running.len(),
        columns.needs_you.len(),
        columns.done.len()
    ));
    out.push_str(&format!(
        "Builds: active {} · paused {} · failed {}\n\n",
        builds_active, builds_paused, builds_failed
    ));
    out.push_str("## Blockers\n");
    if lines.is_empty() {
        out.push_str("- none\n");
    } else {
        for line in lines.iter().take(12) {
            out.push_str(&format!("- {}\n", one_line(line, 200)));
        }
    }
    out.push_str("\n## Next step\n");
    out.push_str(&one_line(&step, 240));
    out.push('\n');
    let mut capped: String = String::new();
    for (i, line) in out.lines().take(DIGEST_MAX_LINES).enumerate() {
        if i > 0 {
            capped.push('\n');
        }
        capped.push_str(line);
    }
    capped.push('\n');
    if capped.chars().count() > DIGEST_MAX_CHARS {
        capped = capped.chars().take(DIGEST_MAX_CHARS).collect();
    }
    capped
}

/// Write AUTONOMY.md in the brain folder. Returns the path on success.
pub fn write_digest_file(input: &DigestInput<'_>) -> Option<std::path::PathBuf> {
    let path = digest_path();
    let dir = path.parent()?.to_path_buf();
    std::fs::create_dir_all(&dir).ok()?;
    let text = digest_text(input);
    let tmp = dir.join(format!("{}.tmp.{}", DIGEST_FILE, std::process::id()));
    if std::fs::write(&tmp, text.as_bytes()).is_err() {
        return None;
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    Some(path)
}

// ------------------------------------------------------ capped recovery (AM7)

/// File in the BuffDeck home folder that stores daily recovery attempts.
pub const RECOVERY_FILE: &str = "recovery.json";
/// Most recovery records kept; the oldest records are dropped first.
pub const RECOVERY_MAX_RECORDS: usize = 400;

/// One recorded recovery pass: the local day and when it ran.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryRecord {
    #[serde(default)]
    pub day: String,
    #[serde(default)]
    pub at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct RecoveryFile {
    #[serde(default)]
    attempts: BTreeMap<String, RecoveryRecord>,
}

/// Process-wide lock for `recovery.json` read-modify-write.
static RECOVERY_LOCK: Mutex<()> = Mutex::new(());

/// Path of the recovery cap state: `<buffdeck_home>/recovery.json`.
pub fn recovery_path() -> PathBuf {
    crate::config::buffdeck_home().join(RECOVERY_FILE)
}

/// Load `recovery.json`. A corrupt file is renamed aside
/// (`recovery.json.corrupt-<ms>`) and an empty cap state is used, like the
/// worker queue quarantine.
fn load_recovery_file() -> RecoveryFile {
    let path = recovery_path();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return RecoveryFile::default();
    };
    match serde_json::from_str::<RecoveryFile>(&text) {
        Ok(f) => f,
        Err(_) => {
            let ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let q = path.with_file_name(format!("{}.corrupt-{}", RECOVERY_FILE, ms));
            let _ = std::fs::rename(&path, q);
            RecoveryFile::default()
        }
    }
}

fn save_recovery_file(f: &RecoveryFile) -> bool {
    let path = recovery_path();
    let Some(dir) = path.parent() else {
        return false;
    };
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let Ok(body) = serde_json::to_string_pretty(f) else {
        return false;
    };
    let tmp = dir.join(format!("{}.tmp.{}", RECOVERY_FILE, std::process::id()));
    if std::fs::write(&tmp, body.as_bytes()).is_err() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

/// Pure daily cap check: true when `key` (for example `task:t1` or `build:b1`)
/// has not used its recovery pass on `day` (`YYYY-MM-DD`, local time).
pub fn recovery_allowed(key: &str, day: &str, attempts: &BTreeMap<String, RecoveryRecord>) -> bool {
    !attempts.get(key).is_some_and(|r| r.day == day)
}

/// Reserve today's recovery pass for every key in `keys` (all or nothing).
/// Returns false when any key already used a pass today or the state cannot be
/// saved, so the cap still holds.
pub fn reserve_recovery(keys: &[String], now: i64) -> bool {
    if keys.is_empty() {
        return false;
    }
    let day = crate::util::day_key(now);
    let _guard = RECOVERY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_recovery_file();
    if keys.iter().any(|k| !recovery_allowed(k, &day, &f.attempts)) {
        return false;
    }
    for k in keys {
        f.attempts.insert(
            k.clone(),
            RecoveryRecord {
                day: day.clone(),
                at: now,
            },
        );
    }
    while f.attempts.len() > RECOVERY_MAX_RECORDS {
        let Some(oldest) = f
            .attempts
            .iter()
            .min_by_key(|(_, r)| r.at)
            .map(|(k, _)| k.clone())
        else {
            break;
        };
        f.attempts.remove(&oldest);
    }
    save_recovery_file(&f)
}

/// Drop reserved keys again when the reopen that follows a reservation fails,
/// so a failed reopen does not burn the day's recovery pass.
pub fn release_recovery(keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    let _guard = RECOVERY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_recovery_file();
    let mut changed = false;
    for k in keys {
        changed |= f.attempts.remove(k).is_some();
    }
    if changed {
        let _ = save_recovery_file(&f);
    }
}

/// One task-level recovery pass: when `task` is failed and its daily pass is
/// free, reopen it with fresh tries, keep its last verify failure for context,
/// write a memory note, and return the reopened task. Returns None when the
/// cap holds or the task is not failed.
pub fn recover_failed_task(task: &Task, now: i64, reason: &str) -> Option<Task> {
    if task.status != "failed" {
        return None;
    }
    let key = format!("task:{}", task.id);
    if !reserve_recovery(std::slice::from_ref(&key), now) {
        return None;
    }
    let reopened = match crate::autopilot::reopen_recovered(&task.id, now) {
        Ok(t) => t,
        Err(_) => {
            release_recovery(std::slice::from_ref(&key));
            return None;
        }
    };
    let text = format!(
        "task {} recovered ({}) with fresh tries: {}",
        reopened.id,
        one_line(reason, 80),
        one_line(&reopened.title, 120)
    );
    let _ = crate::memory::add("recovery", &reopened.project, "buffdeck", &text, now);
    Some(reopened)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autopilot::Task;

    fn task(id: &str, status: &str, tries: u32, priority: &str, created: i64) -> Task {
        Task {
            id: id.into(),
            title: format!("Task {}", id),
            status: status.into(),
            tries,
            priority: priority.into(),
            created_at: created,
            updated_at: created,
            ..Task::default()
        }
    }

    fn build(status: &str) -> Build {
        Build {
            id: format!("b-{}", status),
            title: format!("Build {}", status),
            status: status.into(),
            ..Build::default()
        }
    }

    #[test]
    fn classify_task_covers_every_status_and_retry_limit() {
        assert_eq!(
            classify_task(&task("w", "pending", 0, "normal", 1)),
            BoardColumn::Waiting
        );
        assert_eq!(
            classify_task(&task("w2", "pending", MAX_TASK_TRIES - 1, "normal", 1)),
            BoardColumn::Waiting
        );
        assert_eq!(
            classify_task(&task("n", "pending", MAX_TASK_TRIES, "normal", 1)),
            BoardColumn::NeedsYou
        );
        assert_eq!(
            classify_task(&task("c", "claimed", 1, "normal", 1)),
            BoardColumn::Running
        );
        assert_eq!(
            classify_task(&task("v", "verifying", 1, "normal", 1)),
            BoardColumn::Running
        );
        assert_eq!(
            classify_task(&task("f", "failed", 2, "normal", 1)),
            BoardColumn::NeedsYou
        );
        assert_eq!(
            classify_task(&task("d", "done", 1, "normal", 1)),
            BoardColumn::Done
        );
    }

    #[test]
    fn board_groups_and_sorts_columns_and_drops_old_done() {
        let now = 10_000_000i64;
        let mut tasks = vec![
            task("low", "pending", 0, "low", 1),
            task("high", "pending", 0, "high", 2),
            task("normal", "pending", 0, "normal", 1),
            task("run2", "claimed", 1, "normal", 5),
            task("run1", "verifying", 1, "normal", 4),
            task("fail", "failed", 3, "normal", 8),
            task("newer-done", "done", 1, "normal", now - 1_000),
            task(
                "old-done",
                "done",
                1,
                "normal",
                now - BOARD_DONE_WINDOW_MS - 1,
            ),
        ];
        tasks[3].updated_at = 500;
        tasks[4].updated_at = 400;
        let b = board(&tasks, now);
        let ids = |list: &[Task]| {
            list.iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        assert_eq!(ids(&b.waiting), "high,normal,low");
        assert_eq!(ids(&b.running), "run1,run2");
        assert_eq!(ids(&b.needs_you), "fail");
        assert_eq!(ids(&b.done), "newer-done");
        assert_eq!(
            b.waiting.len() + b.running.len() + b.needs_you.len() + b.done.len(),
            7
        );
        assert_eq!(b.column(BoardColumn::Waiting).len(), 3);
        assert_eq!(b.column(BoardColumn::NeedsYou)[0].id, "fail");
        assert_eq!(BoardColumn::Waiting.title(), "WAITING");
        assert!(BoardColumn::Done.empty_hint().contains("Finished"));
    }

    #[test]
    fn blockers_report_tasks_builds_and_missing_workers() {
        let tasks = vec![
            task("done", "done", 1, "normal", 1),
            task("bad", "failed", 2, "normal", 2),
            task("stuck", "pending", MAX_TASK_TRIES, "normal", 3),
            task("wait", "pending", 0, "normal", 4),
        ];
        let builds = vec![build("failed"), build("paused"), build("active")];
        let all = blockers(&tasks, &builds, 0, true);
        assert!(all.iter().any(|s| s.contains("1 failed task")));
        assert!(all.iter().any(|s| s.contains("used all 3 tries")));
        assert!(all.iter().any(|s| s.contains("1 failed build")));
        assert!(all.iter().any(|s| s.contains("1 paused build")));
        assert!(all.iter().any(|s| s.contains("No idle worker account")));

        let ready = blockers(&[task("wait", "pending", 0, "normal", 1)], &[], 1, true);
        assert!(ready.is_empty(), "{:?}", ready);
        let no_brain = blockers(&[], &[], 0, false);
        assert_eq!(no_brain.len(), 1);
        assert!(no_brain[0].contains("brain"));
        // A running task means a worker is already busy, so no worker blocker.
        let busy = blockers(&[task("run", "claimed", 1, "normal", 1)], &[], 0, true);
        assert!(busy.is_empty(), "{:?}", busy);
    }

    #[test]
    fn next_step_moves_from_offline_to_working_and_quiet() {
        let none: &[Task] = &[];
        let no_builds: &[Build] = &[];
        assert!(
            next_step(none, no_builds, false, false, true, false, 0, 0)
                .contains("Turn on AUTONOMOUS MODE")
        );
        assert!(
            next_step(none, no_builds, true, true, false, false, 0, 0).contains("AUTO-DISPATCH")
        );
        assert!(next_step(none, no_builds, true, false, true, false, 0, 0).contains("away mode"));

        let waiting = vec![
            task("w1", "pending", 0, "normal", 1),
            task("w2", "pending", 0, "normal", 2),
        ];
        assert!(
            next_step(&waiting, no_builds, true, true, true, false, 2, 0)
                .contains("dispatch 2 waiting tasks to 2 idle workers")
        );
        assert!(
            next_step(&waiting, no_builds, true, true, true, false, 0, 0)
                .contains("No idle worker account")
        );
        let running = vec![task("r", "claimed", 1, "normal", 1)];
        assert!(
            next_step(&running, no_builds, true, true, true, false, 0, 0)
                .contains("Running: 1 task")
        );
        assert!(next_step(none, no_builds, true, true, true, true, 0, 2).contains("RUN NOW"));
        assert!(
            next_step(none, no_builds, true, true, true, false, 0, 3)
                .contains("Import 3 unhandled")
        );
        let active = vec![build("active")];
        assert!(
            next_step(none, &active, true, true, true, false, 0, 0)
                .contains("advancing 1 active build")
        );
        assert!(next_step(none, no_builds, true, true, true, false, 0, 0).contains("All quiet"));

        let needs = vec![task("bad", "failed", 2, "normal", 1)];
        assert!(next_step(&needs, no_builds, true, true, true, false, 1, 0).contains("Needs you"));
    }

    #[test]
    fn digest_text_lists_run_board_blockers_next_step_and_reason() {
        let now = 10_000_000i64;
        let tasks = vec![
            task("wait", "pending", 0, "normal", 1),
            task("run", "claimed", 1, "normal", 2),
            task("bad", "failed", 2, "normal", 3),
            task("done", "done", 1, "normal", now - 1_000),
        ];
        let builds = vec![build("active"), build("failed"), build("paused")];
        let input = DigestInput {
            now,
            reason: "Stopped by user",
            runs: 2,
            started_ms: now - 60_000,
            last_action: "Manual run #2: build step, import check, next task",
            brain: true,
            away: false,
            night: false,
            auto_dispatch: true,
            a2a_auto_import: false,
            tasks: &tasks,
            builds: &builds,
            idle_workers: 1,
            brain_ready: true,
            a2a_open: 0,
        };
        let text = digest_text(&input);
        assert!(text.starts_with("# Autonomy digest\n"), "{}", text);
        assert!(text.contains("Reason: Stopped by user"));
        assert!(
            text.contains(
                "Mode: brain on · away off · night off · auto-dispatch on · a2a import off"
            )
        );
        assert!(text.contains("Ran: 2 runs · idle workers 1 · started "));
        assert!(text.contains("Last action: Manual run #2"));
        assert!(text.contains("Waiting: 1 · Running: 1 · Needs you: 1 · Done: 1"));
        assert!(text.contains("Builds: active 1 · paused 1 · failed 1"));
        assert!(text.contains("- 1 failed task"));
        assert!(text.contains("- 1 failed build"));
        assert!(text.contains("## Next step\n"));
        assert!(text.ends_with('\n'));
        // Task titles never enter the digest.
        assert!(!text.contains("Task bad"));
    }

    #[test]
    fn digest_text_handles_quiet_state_and_respects_caps() {
        let now = 10_000_000i64;
        let input = DigestInput {
            now,
            reason: "   ",
            runs: 0,
            started_ms: 0,
            last_action: "",
            brain: false,
            away: false,
            night: false,
            auto_dispatch: false,
            a2a_auto_import: false,
            tasks: &[],
            builds: &[],
            idle_workers: 0,
            brain_ready: true,
            a2a_open: 0,
        };
        let text = digest_text(&input);
        assert!(text.contains("Reason: unknown"));
        assert!(text.contains("Ran: no runs · idle workers 0 · started not recorded"));
        assert!(text.contains("Waiting: 0 · Running: 0 · Needs you: 0 · Done: 0"));
        assert!(text.contains("## Blockers\n- none\n"));
        assert!(!text.contains("Last action:"));
        assert!(text.lines().count() <= DIGEST_MAX_LINES);
        assert!(text.chars().count() <= DIGEST_MAX_CHARS);

        // A pile of failed tasks stays one blocker line and the text is capped.
        let many: Vec<Task> = (0..80)
            .map(|i| task(&format!("f{}", i), "failed", 2, "normal", i))
            .collect();
        let long_action = "x".repeat(4_000);
        let big = DigestInput {
            runs: 500,
            last_action: &long_action,
            tasks: &many,
            brain_ready: false,
            ..input
        };
        let big_text = digest_text(&big);
        assert_eq!(big_text.matches("- ").count(), 2);
        assert!(big_text.lines().count() <= DIGEST_MAX_LINES);
        assert!(big_text.chars().count() <= DIGEST_MAX_CHARS);
        assert!(!big_text.contains(&long_action));
    }

    fn with_home<T>(tag: &str, f: impl FnOnce() -> T) -> T {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!(
            "bd_autonomy_test_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let prev = std::env::var_os("BUFFDECK_HOME");
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let out = f();
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = std::fs::remove_dir_all(&home);
        out
    }

    #[test]
    fn recovery_cap_allows_one_pass_per_task_or_build_per_day() {
        with_home("recoverycap", || {
            let now = now_ms();
            let day = crate::util::day_key(now);
            let next = now + 24 * 60 * 60 * 1000;
            let next_day = crate::util::day_key(next);
            let mut attempts: BTreeMap<String, RecoveryRecord> = BTreeMap::new();
            assert!(recovery_allowed("task:t1", &day, &attempts));
            attempts.insert(
                "task:t1".into(),
                RecoveryRecord {
                    day: day.clone(),
                    at: now,
                },
            );
            assert!(!recovery_allowed("task:t1", &day, &attempts));
            assert!(recovery_allowed("task:t1", &next_day, &attempts));
            // File-backed reserve is all-or-nothing and resets on the next day.
            assert!(reserve_recovery(&["build:b1".into()], now));
            assert!(!reserve_recovery(&["build:b1".into()], now));
            // A released reservation frees the pass again (failed reopen).
            release_recovery(&["build:b1".into()]);
            assert!(reserve_recovery(&["build:b1".into()], now));
            assert!(!reserve_recovery(&["build:b1".into()], now));
            // A build-keyed reservation also records each task it reopened.
            assert!(reserve_recovery(
                &["build:b2".into(), "task:t2".into()],
                now
            ));
            assert!(!reserve_recovery(&["task:t2".into()], now));
            // One used key blocks the whole reservation (no partial state).
            assert!(!reserve_recovery(
                &["build:b3".into(), "task:t2".into()],
                now
            ));
            assert!(reserve_recovery(&["task:t2".into()], next));
            assert!(reserve_recovery(&["build:b1".into()], next));
            // A corrupt file is quarantined and treated as an empty cap state.
            std::fs::write(recovery_path(), b"not json").unwrap();
            assert!(load_recovery_file().attempts.is_empty());
            let dir = recovery_path().parent().unwrap().to_path_buf();
            let quarantined = std::fs::read_dir(dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .any(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("recovery.json.corrupt-")
                });
            assert!(quarantined, "corrupt recovery.json was not quarantined");
        });
    }

    #[test]
    fn recover_failed_task_reopens_once_per_day_with_memory_note() {
        with_home("recovertask", || {
            let now = now_ms();
            let next = now + 24 * 60 * 60 * 1000;
            let t = crate::autopilot::add("flaky task", "", "proj-r", "pc/a1", now).unwrap();
            crate::autopilot::claim(&t.id, "a1", now + 1).unwrap();
            let failed = crate::autopilot::finish(&t.id, "broke", false, now + 2).unwrap();
            assert_eq!(failed.status, "failed");
            let rec = recover_failed_task(&failed, now + 3, "verify failed after all tries")
                .expect("first recovery pass");
            assert_eq!(rec.status, "pending");
            assert_eq!(rec.tries, 0);
            assert_eq!(rec.recoveries, 1);
            assert_eq!(rec.recovered_at, now + 3);
            assert!(rec.account.is_empty());
            let notes = crate::memory::notes(Some("proj-r"), Some("recovery"), 5);
            assert!(
                notes
                    .iter()
                    .any(|n| n.text.contains(&format!("task {} recovered", t.id)))
            );
            // It fails again the same day: the cap holds and it stays failed.
            crate::autopilot::claim(&t.id, "a1", now + 4).unwrap();
            let failed2 = crate::autopilot::finish(&t.id, "broke again", false, now + 5).unwrap();
            assert!(
                recover_failed_task(&failed2, now + 6, "verify failed after all tries").is_none()
            );
            let still = crate::autopilot::list(None, None).pop().unwrap();
            assert_eq!(still.status, "failed");
            assert_eq!(still.recoveries, 1);
            // Another attempt later the same local day still holds the cap.
            assert!(
                recover_failed_task(&still, now + 7, "verify failed after all tries").is_none()
            );
            // The next local day opens a new pass.
            let rec2 = recover_failed_task(&still, next, "verify failed after all tries")
                .expect("next day recovery pass");
            assert_eq!(rec2.status, "pending");
            assert_eq!(rec2.tries, 0);
            assert_eq!(rec2.recoveries, 2);
            assert_eq!(rec2.recovered_at, next);
        });
    }
}
