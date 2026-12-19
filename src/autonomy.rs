//! Autonomous mode: one switch for the hands-free pipeline (brain, away
//! ticks, auto-dispatch, build step, a2a import) plus the kanban task board.
//!
//! The pure helpers here group tasks into board columns and describe what the
//! mode is doing or waiting for. `AppView` methods in this module own the
//! runtime switch; the app builds the JSON status from these helpers.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::app::AppView;
use crate::autopilot::{MAX_TASK_TRIES, Task};
use crate::build::Build;
use crate::config::MAX_PROFILES;
use crate::log::bd_log;
use crate::theme::pal;
use crate::util::{now_ms, one_line};

/// What the autonomy schedule wants on this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduledAutonomy {
    None,
    Start,
    Stop,
}

/// Decide from the local clock and the schedule. A window that crosses
/// midnight (start > end) is active from `start` through midnight to `end`.
/// `Stop` requires `sched_owned`: an AUTONOMOUS MODE run the user started by
/// hand is never stopped by the schedule.
pub fn scheduled_autonomy_action(
    now_min: u32,
    autonomy_on: bool,
    sched_owned: bool,
    schedule: Option<(u32, u32)>,
) -> ScheduledAutonomy {
    let Some((start, end)) = schedule else {
        return ScheduledAutonomy::None;
    };
    let in_window = if start < end {
        now_min >= start && now_min < end
    } else {
        now_min >= start || now_min < end
    };
    if in_window && !autonomy_on {
        ScheduledAutonomy::Start
    } else if !in_window && autonomy_on && sched_owned {
        ScheduledAutonomy::Stop
    } else {
        ScheduledAutonomy::None
    }
}

/// Summary of the autonomy schedule for status JSON, CLI and the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutonomyScheduleInfo {
    pub on: bool,
    pub start: String,
    pub end: String,
    pub in_window: bool,
    /// Next scheduler action: `"start"`, `"stop"` or `"none"`.
    pub next: &'static str,
    pub next_at: String,
}

impl AutonomyScheduleInfo {
    /// One compact line for the card and CLI status.
    pub fn text(&self) -> String {
        if !self.on {
            return "off".into();
        }
        let state = if self.in_window {
            "in window"
        } else {
            "outside window"
        };
        if self.next == "none" || self.next_at.is_empty() {
            format!("{} → {} · {} · next: none", self.start, self.end, state)
        } else {
            format!(
                "{} → {} · {} · next: {} at {}",
                self.start, self.end, state, self.next, self.next_at
            )
        }
    }
}

/// Build the schedule summary from raw settings strings and runtime state.
/// `suppressed` is true after a manual off inside the current window.
pub fn autonomy_schedule_info(
    now_min: u32,
    autonomy_on: bool,
    sched_owned: bool,
    suppressed: bool,
    start_raw: &str,
    end_raw: &str,
) -> AutonomyScheduleInfo {
    let Some((start, end)) = crate::night::parse_schedule(start_raw, end_raw) else {
        return AutonomyScheduleInfo {
            on: false,
            start: String::new(),
            end: String::new(),
            in_window: false,
            next: "none",
            next_at: String::new(),
        };
    };
    let in_window = if start < end {
        now_min >= start && now_min < end
    } else {
        now_min >= start || now_min < end
    };
    let (next, next_at) = if in_window {
        if suppressed && !autonomy_on {
            ("none", String::new())
        } else if !autonomy_on {
            ("start", crate::night::fmt_hhmm(start))
        } else if sched_owned {
            ("stop", crate::night::fmt_hhmm(end))
        } else {
            ("none", String::new())
        }
    } else if autonomy_on {
        if sched_owned {
            // The window end already passed; the next tick stops the run.
            ("stop", "now".to_string())
        } else {
            ("none", String::new())
        }
    } else {
        ("start", crate::night::fmt_hhmm(start))
    };
    AutonomyScheduleInfo {
        on: true,
        start: crate::night::fmt_hhmm(start),
        end: crate::night::fmt_hhmm(end),
        in_window,
        next,
        next_at,
    }
}

// ------------------------------------------------------------------ autonomy limits (AM6)

/// Durable daily dispatch ledger for AUTONOMOUS MODE limits.
pub const LIMITS_FILE: &str = "autonomy_limits.json";
static LIMITS_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LimitsLedger {
    #[serde(default)]
    pub day: String,
    #[serde(default)]
    pub dispatches: u32,
}

/// Current autonomy limits and counts for status JSON, CLI and the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutonomyLimitsInfo {
    pub max_parallel: u32,
    pub daily_cap: u32,
    pub busy_workers: usize,
    pub dispatches_today: u32,
    pub day: String,
    pub blocked: bool,
    pub reason: String,
}

impl AutonomyLimitsInfo {
    /// One compact line for the card and CLI status.
    pub fn line(&self) -> String {
        format!(
            "{}/{} workers · {}/{} dispatches today ({})",
            self.busy_workers, self.max_parallel, self.dispatches_today, self.daily_cap, self.day
        )
    }

    /// Status JSON object (`limits` key in `autonomy_status_json`).
    pub fn json(&self) -> Value {
        json!({
            "max_parallel": self.max_parallel,
            "daily_cap": self.daily_cap,
            "busy_workers": self.busy_workers,
            "dispatches_today": self.dispatches_today,
            "day": self.day,
            "blocked": self.blocked,
            "reason": self.reason,
        })
    }
}

/// Path of the daily limit ledger: `<buffdeck_home>/autonomy_limits.json`.
pub fn limits_path() -> PathBuf {
    crate::config::buffdeck_home().join(LIMITS_FILE)
}

fn normalize_limits(max_parallel: u32, daily_cap: u32) -> (u32, u32) {
    let mp = if max_parallel == 0 {
        crate::config::DEFAULT_AUTONOMY_MAX_PARALLEL
    } else {
        max_parallel
    };
    let mp = mp.clamp(
        crate::config::MIN_AUTONOMY_PARALLEL,
        crate::config::MAX_AUTONOMY_PARALLEL,
    );
    let dc = if daily_cap == 0 {
        crate::config::DEFAULT_AUTONOMY_DAILY_CAP
    } else {
        daily_cap
    };
    let dc = dc.clamp(
        crate::config::MIN_AUTONOMY_DAILY_CAP,
        crate::config::MAX_AUTONOMY_DAILY_CAP,
    );
    (mp, dc)
}

/// Pure cap check: `Some(reason)` when automatic dispatch must stop.
pub fn limits_block_reason(
    max_parallel: u32,
    daily_cap: u32,
    busy_workers: usize,
    dispatches_today: u32,
) -> Option<String> {
    let (mp, dc) = normalize_limits(max_parallel, daily_cap);
    if dispatches_today >= dc {
        return Some(format!(
            "DAILY CAP {}/{} dispatches today",
            dispatches_today.min(dc),
            dc
        ));
    }
    if busy_workers >= mp as usize {
        return Some(format!(
            "WORKER CAP {}/{} workers busy",
            busy_workers.min(mp as usize),
            mp
        ));
    }
    None
}

fn load_limits_ledger_at(path: &std::path::Path) -> LimitsLedger {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<LimitsLedger>(&raw).ok())
        .unwrap_or_default()
}

fn save_limits_ledger_at(path: &std::path::Path, ledger: &LimitsLedger) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let Ok(body) = serde_json::to_string_pretty(ledger) else {
        return false;
    };
    let tmp = dir.join(format!("{}.tmp.{}", LIMITS_FILE, std::process::id()));
    if std::fs::write(&tmp, body.as_bytes()).is_err() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

/// Today's ledger; a record from another local day reads as zero dispatches.
fn ledger_for_day(ledger: &LimitsLedger, day: &str) -> LimitsLedger {
    if ledger.day == day {
        LimitsLedger {
            day: day.to_string(),
            dispatches: ledger.dispatches,
        }
    } else {
        LimitsLedger {
            day: day.to_string(),
            dispatches: 0,
        }
    }
}

fn limits_status_at(
    max_parallel: u32,
    daily_cap: u32,
    busy_workers: usize,
    now: i64,
    path: &std::path::Path,
) -> AutonomyLimitsInfo {
    let day = crate::util::day_key(now);
    let ledger = ledger_for_day(&load_limits_ledger_at(path), &day);
    let (mp, dc) = normalize_limits(max_parallel, daily_cap);
    let reason = limits_block_reason(mp, dc, busy_workers, ledger.dispatches).unwrap_or_default();
    let blocked = !reason.is_empty();
    AutonomyLimitsInfo {
        max_parallel: mp,
        daily_cap: dc,
        busy_workers,
        dispatches_today: ledger.dispatches,
        day,
        blocked,
        reason,
    }
}

/// Cap state and today's counts from the durable ledger.
pub fn limits_status(
    max_parallel: u32,
    daily_cap: u32,
    busy_workers: usize,
    now: i64,
) -> AutonomyLimitsInfo {
    limits_status_at(max_parallel, daily_cap, busy_workers, now, &limits_path())
}

fn record_dispatch_at(now: i64, path: &std::path::Path) -> u32 {
    let day = crate::util::day_key(now);
    let mut ledger = ledger_for_day(&load_limits_ledger_at(path), &day);
    ledger.dispatches = ledger.dispatches.saturating_add(1);
    let _ = save_limits_ledger_at(path, &ledger);
    ledger.dispatches
}

/// Record one automatic dispatch for today and return today's count.
pub fn record_dispatch(now: i64) -> u32 {
    let _g = LIMITS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    record_dispatch_at(now, &limits_path())
}

/// Busy workers: active CLI accounts (`cli_busy`) plus unique owners of
/// claimed/verifying tasks (Freebuff slots and non-Freebuff provider aliases).
pub fn busy_worker_count(tasks: &[Task], cli_busy: &[bool; MAX_PROFILES]) -> usize {
    let mut labels: Vec<String> = Vec::new();
    for (slot, busy) in cli_busy.iter().enumerate() {
        if *busy {
            labels.push(format!("a{}", slot + 1));
        }
    }
    for t in tasks {
        if !matches!(t.status.as_str(), "claimed" | "verifying") {
            continue;
        }
        let owner = t.account.trim();
        if owner.is_empty() {
            continue;
        }
        let label = match crate::mail::parse_slot(owner) {
            Some(slot) => format!("a{}", slot + 1),
            None => owner.to_ascii_lowercase(),
        };
        if !labels.iter().any(|l| l.eq_ignore_ascii_case(&label)) {
            labels.push(label);
        }
    }
    labels.len()
}

impl AppView {
    /// True while the hands-free pipeline is active: the explicit switch,
    /// night mode, or away mode with auto-dispatch on.
    pub fn autonomy_active(&self) -> bool {
        self.autonomy_on
            || self.night_on
            || (self.settings.auto_dispatch
                && self.brain_away
                && (self.settings.brain_enabled || self.provider_auto_available()))
    }

    /// AM-B2: notify once when a task newly reaches NEEDS YOU while autonomy
    /// or night mode is active. The first tick of each active spell seeds the
    /// board (so enabling autonomy or night mode never replays old failures);
    /// leaving both modes clears the arming so the next spell seeds again.
    /// Bell event text is generic (no task title).
    pub fn autonomy_needs_you_tick(&mut self) -> bool {
        if !(self.autonomy_on || self.night_on) {
            self.autonomy_needs_armed = false;
            self.autonomy_needs_seen.clear();
            return false;
        }
        let tasks = crate::autopilot::list(None, None);
        if !self.autonomy_needs_armed {
            self.autonomy_needs_seen = needs_you_task_ids(&tasks);
            self.autonomy_needs_armed = true;
            return false;
        }
        let new_count = newly_needs_you(&self.autonomy_needs_seen, &tasks).len();
        self.autonomy_needs_seen = needs_you_task_ids(&tasks);
        if new_count == 0 {
            return false;
        }
        let text = if new_count == 1 {
            "Needs you: 1 task needs you.".to_string()
        } else {
            format!("Needs you: {} tasks need you.", new_count)
        };
        self.autonomy_notice(&text);
        true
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

    /// Busy workers right now: working CLI accounts plus unique claimed or
    /// verifying task owners (Freebuff slots and provider aliases).
    pub fn autonomy_busy_workers(&self, tasks: &[Task]) -> usize {
        let mut cli_busy = [false; MAX_PROFILES];
        for (slot, flag) in cli_busy.iter_mut().enumerate() {
            *flag = self.account_busy(&format!("a{}", slot + 1));
        }
        busy_worker_count(tasks, &cli_busy)
    }

    /// Limits, today's dispatch count and cap state for this instant.
    pub fn autonomy_limits_info(&self, now: i64, tasks: &[Task]) -> AutonomyLimitsInfo {
        let busy = self.autonomy_busy_workers(tasks);
        limits_status(
            self.settings.autonomy_max_parallel,
            self.settings.autonomy_daily_cap,
            busy,
            now,
        )
    }

    /// Sync the visible blocker with the caps and current counts. Clears the
    /// block (and the one-shot note) when there is room again or the day rolls.
    pub fn autonomy_limits_sync(&mut self, now: i64, tasks: &[Task]) -> AutonomyLimitsInfo {
        let info = self.autonomy_limits_info(now, tasks);
        if info.blocked {
            self.autonomy_cap_block = info.reason.clone();
        } else {
            self.autonomy_cap_block.clear();
            self.autonomy_cap_notified.clear();
        }
        info
    }

    /// Check caps before automatic dispatch. Returns the reason when dispatch
    /// must wait. Emits one toast and one log line per distinct stop.
    pub fn autonomy_limits_check(
        &mut self,
        now: i64,
        tasks: &[Task],
        cx: &mut gpui_kit::Context<Self>,
    ) -> Option<String> {
        let limits = self.autonomy_limits_sync(now, tasks);
        if !limits.blocked {
            return None;
        }
        let reason = limits.reason.clone();
        if self.autonomy_cap_notified != reason {
            self.autonomy_cap_notified = reason.clone();
            let msg = format!("Auto-dispatch paused: {}", reason);
            bd_log!(info, "autonomy", "limits stop: {}", reason);
            self.toast(msg.clone(), pal().amber);
            // AM-B2: one generic bell/desktop notice per cap stop (no task text).
            self.autonomy_notice(&msg);
            self.publish_brain_status();
            cx.notify();
        }
        Some(reason)
    }

    /// Record one automatic dispatch and refresh the blocker at once (reaching
    /// a cap on this dispatch sets the visible blocker immediately).
    pub fn autonomy_note_dispatch(&mut self, now: i64, cx: &mut gpui_kit::Context<Self>) {
        let _ = record_dispatch(now);
        let tasks = crate::autopilot::list(None, None);
        let _ = self.autonomy_limits_check(now, &tasks, cx);
    }

    /// SAVE LIMITS on the autonomy card: read `autolimpar` + `autolimdaily`,
    /// validate (1-4, 1-999), save, and resume dispatch when room exists.
    pub fn autonomy_limits_save(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let par_raw = self.input_text("autolimpar").trim().to_string();
        let daily_raw = self.input_text("autolimdaily").trim().to_string();
        if par_raw.is_empty() && daily_raw.is_empty() {
            self.toast(
                "Type a worker limit (1-4) or a daily dispatch cap (1-999).",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let mut par = self
            .settings
            .autonomy_max_parallel
            .clamp(1, crate::config::MAX_AUTONOMY_PARALLEL);
        let mut daily = self
            .settings
            .autonomy_daily_cap
            .clamp(1, crate::config::MAX_AUTONOMY_DAILY_CAP);
        if !par_raw.is_empty() {
            match par_raw.parse::<u32>() {
                Ok(v) if (1..=4).contains(&v) => par = v,
                _ => {
                    self.toast("Worker limit must be 1 to 4.", pal().rose);
                    cx.notify();
                    return;
                }
            }
        }
        if !daily_raw.is_empty() {
            match daily_raw.parse::<u32>() {
                Ok(v) if (1..=999).contains(&v) => daily = v,
                _ => {
                    self.toast("Daily dispatch cap must be 1 to 999.", pal().rose);
                    cx.notify();
                    return;
                }
            }
        }
        let now = now_ms();
        let tasks = crate::autopilot::list(None, None);
        let before = self.autonomy_limits_info(now, &tasks);
        self.settings.autonomy_max_parallel = par;
        self.settings.autonomy_daily_cap = daily;
        self.save_settings();
        let after = self.autonomy_limits_sync(now, &tasks);
        if !after.blocked {
            self.auto_dispatch_next_ms = 0;
        }
        self.clear_input("autolimpar");
        self.clear_input("autolimdaily");
        let msg = format!(
            "Autonomy limits: max {} workers · {} dispatches/day",
            after.max_parallel, after.daily_cap
        );
        self.autonomy_last_action = msg.clone();
        bd_log!(
            info,
            "autonomy",
            "limits saved: parallel {} daily {} (was {} / {})",
            after.max_parallel,
            after.daily_cap,
            before.max_parallel,
            before.daily_cap
        );
        self.toast(
            msg,
            if after.blocked {
                pal().amber
            } else {
                pal().cyan
            },
        );
        self.publish_brain_status();
        cx.notify();
    }

    /// Apply a saved goal template on the autonomy card: fill the goal text
    /// with the template goal and prefill the project name when it is empty or
    /// still holds the previous template id. START FROM GOAL then creates the
    /// folder and build with the template tasks.
    pub fn autonomy_goal_template_use(
        &mut self,
        template_id: &str,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let tpl = match crate::goal_templates::get(template_id) {
            Ok(t) => t,
            Err(e) => {
                self.toast(format!("Goal template: {}", one_line(&e, 120)), pal().rose);
                cx.notify();
                return;
            }
        };
        let prev = self.autonomy_goal_template.trim().to_string();
        let name_now = self.input_text("autonomy-goal-name").trim().to_string();
        if name_now.is_empty() || (!prev.is_empty() && name_now == prev) {
            self.set_input_text("autonomy-goal-name", tpl.id.clone());
        }
        self.set_input_text("autonomy-goal-text", tpl.goal.clone());
        self.autonomy_goal_template = tpl.id.clone();
        self.toast(
            format!(
                "Template {} ready: edit the name or goal, then START FROM GOAL.",
                one_line(&tpl.name, 32)
            ),
            pal().cyan,
        );
        bd_log!(
            info,
            "autonomy",
            "goal template ui: selected id={} tasks={}",
            tpl.id,
            tpl.tasks.len()
        );
        cx.notify();
    }

    /// Drop the goal template selection without clearing the typed goal.
    pub fn autonomy_goal_template_clear(&mut self, cx: &mut gpui_kit::Context<Self>) {
        self.autonomy_goal_template.clear();
        self.toast(
            "Goal template cleared; START FROM GOAL uses the typed goal only.",
            pal().muted,
        );
        bd_log!(info, "autonomy", "goal template ui: cleared");
        cx.notify();
    }

    /// START FROM GOAL on the autonomy card: read the project name and short
    /// goal inputs, create the simple project folder under the chosen projects
    /// root, and start a build with its plan task through the shared control
    /// path. A selected goal template supplies an empty goal and adds its
    /// tasks to the build. Refuses bad names, existing folders, empty goals,
    /// missing templates, and PLAN mode.
    pub fn autonomy_goal_start(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let name = self.input_text("autonomy-goal-name").trim().to_string();
        let goal = self.input_text("autonomy-goal-text").trim().to_string();
        let template = self.autonomy_goal_template.trim().to_string();
        if name.is_empty() {
            self.toast("Type a project name for the goal.", pal().amber);
            cx.notify();
            return;
        }
        if goal.is_empty() && template.is_empty() {
            self.toast("Type a short goal for the build.", pal().amber);
            cx.notify();
            return;
        }
        self.autonomy_goal_apply(&name, &goal, &template, true, cx);
    }

    fn autonomy_goal_apply(
        &mut self,
        name: &str,
        goal: &str,
        template: &str,
        clear_inputs: bool,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let template = template.trim();
        let out = if template.is_empty() {
            self.control.handle_goal_project(name, goal)
        } else {
            self.control
                .handle_goal_project_template(name, goal, template)
        };
        let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
        if ok {
            let pname = out.get("name").and_then(|x| x.as_str()).unwrap_or(name);
            let path = out.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let bid = out
                .get("build")
                .and_then(|b| b.get("id"))
                .and_then(|x| x.as_str())
                .unwrap_or("?");
            let tid = out
                .get("task")
                .and_then(|t| t.get("id"))
                .and_then(|x| x.as_str())
                .unwrap_or("?");
            let tpl_id = out
                .get("template")
                .and_then(|t| t.get("id"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let tpl_tasks = out
                .get("template_tasks")
                .and_then(|x| x.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            if clear_inputs {
                self.clear_input("autonomy-goal-name");
                self.clear_input("autonomy-goal-text");
                self.autonomy_goal_template.clear();
            }
            let tpl_bit = if tpl_id.is_empty() {
                String::new()
            } else {
                format!(" · template {} ({} tasks)", tpl_id, tpl_tasks)
            };
            let msg = format!(
                "Goal project created: {} at {} · build {} · plan task {}{}",
                pname, path, bid, tid, tpl_bit
            );
            self.autonomy_last_action = msg.clone();
            self.toast(
                format!("Created {} and started build {}.", one_line(pname, 40), bid),
                pal().lime,
            );
            self.auto_dispatch_next_ms = 0;
            bd_log!(
                info,
                "autonomy",
                "goal project ui: created {} build={} plan_task={} template={} template_tasks={}",
                pname,
                bid,
                tid,
                if tpl_id.is_empty() { "-" } else { tpl_id },
                tpl_tasks
            );
        } else {
            let err = out
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("goal project failed");
            let msg = format!("Goal project failed: {}", one_line(err, 140));
            self.autonomy_last_action = msg.clone();
            self.toast(format!("Goal project: {}", one_line(err, 120)), pal().rose);
        }
        self.publish_brain_status();
        cx.notify();
    }

    /// Snapshot for the card and `buffdeck-msg autonomy status`.
    pub fn autonomy_status_json(&self) -> Value {
        let now = now_ms();
        let tasks = crate::autopilot::list(None, None);
        let builds = crate::build::list(None);
        let columns = board(&tasks, now);
        let idle = self.idle_account_labels();
        let busy_accounts: Vec<String> = tasks
            .iter()
            .filter(|t| matches!(t.status.as_str(), "claimed" | "verifying"))
            .map(|t| t.account.clone())
            .collect();
        let provider_workers =
            crate::worker_queue::pick_auto_worker(&self.settings.provider_slots, &busy_accounts)
                .is_some();
        let mut idle_labels = idle.clone();
        if provider_workers {
            idle_labels.push("provider-worker".into());
        }
        let idle_workers = idle_labels.len();
        let brain_enabled = self.settings.brain_enabled;
        let away = self.brain_away;
        let night = self.night_on;
        let sleeping = self.brain_sleeping;
        let auto_dispatch = self.settings.auto_dispatch;
        let account = self.brain_account_index();
        let account_label = format!("a{}", account + 1);
        let account_name = self.brain_profile_name(account);
        let ready = self.autonomy_ready() || provider_workers;
        let a2a_hub = crate::a2a::resolve_hub().is_some();
        let a2a_open = crate::a2a::open_direct_count_cached(now);
        let busy_workers = self.autonomy_busy_workers(&tasks);
        let limits = limits_status(
            self.settings.autonomy_max_parallel,
            self.settings.autonomy_daily_cap,
            busy_workers,
            now,
        );
        let mut blocker_lines = blockers(&tasks, &builds, idle_workers, ready);
        if self.autonomy_active() && limits.blocked {
            blocker_lines.push(format!("Auto-dispatch paused: {}", limits.reason));
        }
        let step = next_step(
            &tasks,
            &builds,
            brain_enabled,
            away || night,
            auto_dispatch,
            sleeping,
            idle_workers,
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
        let sched = autonomy_schedule_info(
            crate::night::local_minutes(now),
            self.autonomy_active(),
            self.autonomy_sched_owned,
            self.autonomy_sched_suppressed,
            &self.settings.autonomy_schedule_start,
            &self.settings.autonomy_schedule_end,
        );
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
            "idle_workers": idle_workers,
            "idle_labels": idle_labels,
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
            "limits": limits.json(),
            "schedule_on": sched.on,
            "schedule_start": sched.start,
            "schedule_end": sched.end,
            "schedule_in_window": sched.in_window,
            "schedule_next": sched.next,
            "schedule_next_at": sched.next_at,
            "schedule_owned": self.autonomy_sched_owned,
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
        self.autonomy_sched_owned = false;
        // Any manual off (brain, away, night, close) or STOP suppresses a
        // scheduled restart until the current window ends.
        self.autonomy_sched_suppressed = true;
        self.auto_dispatch_next_ms = 0;
        self.autonomy_cap_block.clear();
        self.autonomy_cap_notified.clear();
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
        let fb_allowed = self.freebuff_auto_allowed();
        if !fb_allowed && !self.provider_auto_available() {
            let msg = self.freebuff_auto_block_message().to_string();
            self.autonomy_last_action = msg.clone();
            self.toast(msg, pal().amber);
            self.publish_brain_status();
            cx.notify();
            return false;
        }
        if fb_allowed {
            let account = self.brain_account_index();
            let cur_ok = self.autonomy_brain_ok(account);
            if (!self.settings.brain_enabled || !cur_ok)
                && !self.brain_enable_auto(cx)
                && !self.provider_auto_available()
            {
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
        if self.settings.brain_enabled {
            self.autonomy_last_action =
                "Autonomous mode ON: brain, away ticks, auto-dispatch and a2a import".into();
            bd_log!(info, "autonomy", "autonomous mode on");
            self.toast(
                "Autonomous mode ON. The brain and idle workers take over.",
                pal().lime,
            );
        } else {
            self.autonomy_last_action =
                "Autonomous mode ON: enabled non-Freebuff worker auto-dispatch (Freebuff automation off)"
                    .into();
            bd_log!(
                info,
                "autonomy",
                "autonomous mode on (non-Freebuff workers only; Freebuff automation off)"
            );
            self.toast(
                "Autonomous mode ON. Enabled non-Freebuff workers take tasks; Freebuff stays manual.",
                pal().lime,
            );
        }
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Turn AUTONOMOUS MODE off: end away or night mode so no ticks, auto
    /// dispatches, or background imports start. The brain chat stays open.
    pub fn autonomy_disable(&mut self, cx: &mut gpui_kit::Context<Self>) {
        // A manual STOP inside a scheduled window suppresses the schedule until
        // the window ends, so the next tick does not turn the mode back on.
        self.autonomy_sched_suppressed = true;
        self.autonomy_disable_why("Stopped by user", cx);
    }

    /// Turn AUTONOMOUS MODE off and record `why` in the mode digest.
    fn autonomy_disable_why(&mut self, why: &str, cx: &mut gpui_kit::Context<Self>) {
        let was = self.autonomy_active();
        // Snapshot the running mode before STOP clears night/away and last_action.
        let snap = self.digest_snapshot(self.autonomy_started_ms, &self.autonomy_last_action);
        self.autonomy_on = false;
        self.autonomy_sched_owned = false;
        self.autonomy_started_ms = 0;
        self.auto_dispatch_next_ms = 0;
        self.autonomy_cap_block.clear();
        self.autonomy_cap_notified.clear();
        if self.night_on {
            self.night_toggle(cx);
        } else if self.brain_away {
            self.brain_set_away(false, cx);
        }
        self.autonomy_last_action = "Autonomous mode off".into();
        if was {
            // STOP writes the mode summary for the user to read later.
            self.write_autonomy_digest_snapshot(why, &snap);
            bd_log!(info, "autonomy", "autonomous mode off ({})", why);
            self.toast("Autonomous mode OFF.", pal().muted);
        }
        self.publish_brain_status();
        cx.notify();
    }

    /// Scheduled AUTONOMOUS MODE: start and stop from the local clock. Tries
    /// at most once a minute so a failed start does not toast every tick.
    pub fn autonomy_schedule_tick(&mut self, now: i64, cx: &mut gpui_kit::Context<Self>) -> bool {
        let Some(schedule) = crate::night::parse_schedule(
            &self.settings.autonomy_schedule_start,
            &self.settings.autonomy_schedule_end,
        ) else {
            // Clearing the schedule drops ownership but never stops a manual run.
            self.autonomy_sched_owned = false;
            self.autonomy_sched_suppressed = false;
            return false;
        };
        let now_min = crate::night::local_minutes(now);
        let auto_on = self.autonomy_active();
        let info = autonomy_schedule_info(
            now_min,
            auto_on,
            self.autonomy_sched_owned,
            self.autonomy_sched_suppressed,
            &self.settings.autonomy_schedule_start,
            &self.settings.autonomy_schedule_end,
        );
        if !info.in_window {
            self.autonomy_sched_suppressed = false;
        }
        if now - self.autonomy_sched_try_ms < 60_000 {
            return false;
        }
        let window = format!(
            "{} → {}",
            crate::night::fmt_hhmm(schedule.0),
            crate::night::fmt_hhmm(schedule.1)
        );
        let mut action =
            scheduled_autonomy_action(now_min, auto_on, self.autonomy_sched_owned, Some(schedule));
        if action == ScheduledAutonomy::Start && self.autonomy_sched_suppressed {
            action = ScheduledAutonomy::None;
        }
        match action {
            ScheduledAutonomy::Start => {
                self.autonomy_sched_try_ms = now;
                let brain_ready = self.autonomy_ready() && self.brain_auto_candidate().is_some();
                if !brain_ready && !self.provider_auto_available() {
                    return false;
                }
                if self.autonomy_enable(cx) {
                    self.autonomy_sched_owned = true;
                    self.autonomy_sched_suppressed = false;
                    self.autonomy_last_action = format!("Scheduled autonomy ON ({})", window);
                    bd_log!(info, "autonomy", "scheduled autonomy started ({})", window);
                    self.toast(format!("Scheduled autonomy ON ({}).", window), pal().lime);
                    self.publish_brain_status();
                    cx.notify();
                    true
                } else {
                    false
                }
            }
            ScheduledAutonomy::Stop => {
                self.autonomy_sched_try_ms = now;
                self.autonomy_sched_owned = false;
                self.autonomy_sched_suppressed = false;
                self.autonomy_disable_why("Schedule window ended", cx);
                self.autonomy_last_action = format!("Scheduled autonomy OFF ({})", window);
                bd_log!(info, "autonomy", "scheduled autonomy ended ({})", window);
                self.toast(
                    format!("Scheduled autonomy ended ({}).", window),
                    pal().muted,
                );
                self.publish_brain_status();
                cx.notify();
                true
            }
            ScheduledAutonomy::None => false,
        }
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
        let busy_accounts: Vec<String> = tasks
            .iter()
            .filter(|t| matches!(t.status.as_str(), "claimed" | "verifying"))
            .map(|t| t.account.clone())
            .collect();
        let provider_idle =
            crate::worker_queue::pick_auto_worker(&self.settings.provider_slots, &busy_accounts)
                .is_some();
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
            idle_workers: idle.len() + usize::from(provider_idle),
            brain_ready: self.autonomy_ready() || provider_idle,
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
    /// Respects the autonomy worker and daily dispatch caps.
    pub fn autonomy_run_now(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let now = now_ms();
        let _ = self.control.build_step_in_background();
        if self.settings.a2a_auto_import {
            let _ = self.control.a2a_import_in_background();
        }
        let tasks = crate::autopilot::list(None, None);
        let blocked_builds: Vec<String> = crate::build::list(None)
            .into_iter()
            .filter(|b| b.status != "active")
            .map(|b| b.id)
            .collect();
        let pending_ready = tasks
            .iter()
            .filter(|t| {
                t.status == "pending"
                    && t.tries < MAX_TASK_TRIES
                    && crate::autopilot::is_ready(t, &tasks)
                    && (t.build_id.is_empty() || !blocked_builds.contains(&t.build_id))
            })
            .count();
        if pending_ready > 0 {
            if let Some(reason) = self.autonomy_limits_check(now, &tasks, cx) {
                self.autonomy_last_action = format!(
                    "Manual run paused at {} (raise the limit or wait for the next day)",
                    reason
                );
                self.publish_brain_status();
                cx.notify();
                return;
            }
        } else {
            let _ = self.autonomy_limits_sync(now, &tasks);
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
                    self.autonomy_note_dispatch(now, cx);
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
                "goal" | "project" => {
                    let name = cmd.get("name").and_then(|x| x.as_str()).unwrap_or("");
                    let goal = cmd
                        .get("goal")
                        .or_else(|| cmd.get("idea"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let template = cmd.get("template").and_then(|x| x.as_str()).unwrap_or("");
                    self.autonomy_goal_apply(name, goal, template, false, cx);
                }
                "limits" => {
                    let mut par = self.settings.autonomy_max_parallel;
                    let mut daily = self.settings.autonomy_daily_cap;
                    let mut bad = String::new();
                    if let Some(raw) = cmd.get("max_parallel").or_else(|| cmd.get("parallel")) {
                        match raw.as_u64() {
                            Some(v) if (1..=4).contains(&v) => par = v as u32,
                            _ => bad = "parallel limit must be 1 to 4".into(),
                        }
                    }
                    if bad.is_empty()
                        && let Some(raw) = cmd.get("daily_cap").or_else(|| cmd.get("daily"))
                    {
                        match raw.as_u64() {
                            Some(v) if (1..=999).contains(&v) => daily = v as u32,
                            _ => bad = "daily dispatch cap must be 1 to 999".into(),
                        }
                    }
                    if !bad.is_empty() {
                        let msg = format!("Autonomy limits not saved: {}", bad);
                        self.autonomy_last_action = msg.clone();
                        bd_log!(info, "autonomy", "{}", msg);
                        self.toast(msg, pal().amber);
                        self.publish_brain_status();
                        cx.notify();
                        continue;
                    }
                    let before_par = self.settings.autonomy_max_parallel;
                    let before_daily = self.settings.autonomy_daily_cap;
                    self.settings.autonomy_max_parallel = par;
                    self.settings.autonomy_daily_cap = daily;
                    self.save_settings();
                    let now = now_ms();
                    let tasks = crate::autopilot::list(None, None);
                    let after = self.autonomy_limits_sync(now, &tasks);
                    if !after.blocked {
                        self.auto_dispatch_next_ms = 0;
                    }
                    let msg = format!(
                        "Autonomy limits: max {} workers · {} dispatches/day",
                        after.max_parallel, after.daily_cap
                    );
                    self.autonomy_last_action = msg.clone();
                    bd_log!(
                        info,
                        "autonomy",
                        "limits set: parallel {} daily {} (was {} / {})",
                        after.max_parallel,
                        after.daily_cap,
                        before_par,
                        before_daily
                    );
                    self.toast(
                        msg,
                        if after.blocked {
                            pal().amber
                        } else {
                            pal().cyan
                        },
                    );
                    self.publish_brain_status();
                    cx.notify();
                }
                "schedule" => {
                    let start = cmd
                        .get("start")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let end = cmd
                        .get("end")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let parsed = if start.is_empty() && end.is_empty() {
                        Some(None)
                    } else {
                        crate::night::parse_schedule(&start, &end).map(Some)
                    };
                    let Some(parsed) = parsed else {
                        let msg = format!(
                            "Autonomy schedule not saved: use two different HH:MM times (got '{}' '{}')",
                            start, end
                        );
                        self.autonomy_last_action = msg.clone();
                        bd_log!(info, "autonomy", "{}", msg);
                        self.toast(msg, pal().amber);
                        self.publish_brain_status();
                        cx.notify();
                        continue;
                    };
                    let (start, end) = match parsed {
                        Some((s, e)) => (crate::night::fmt_hhmm(s), crate::night::fmt_hhmm(e)),
                        None => (String::new(), String::new()),
                    };
                    self.settings.autonomy_schedule_start = start.clone();
                    self.settings.autonomy_schedule_end = end.clone();
                    self.save_settings();
                    // Apply the new window on the next tick without the retry gap.
                    self.autonomy_sched_try_ms = 0;
                    self.autonomy_sched_suppressed = false;
                    if start.is_empty() {
                        self.autonomy_sched_owned = false;
                    }
                    let msg = if start.is_empty() {
                        "Autonomy schedule off".to_string()
                    } else {
                        format!("Autonomy schedule: {} → {} (local time)", start, end)
                    };
                    self.autonomy_last_action = msg.clone();
                    bd_log!(info, "autonomy", "{}", msg);
                    self.toast(msg, pal().cyan);
                    self.publish_brain_status();
                    cx.notify();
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

// ------------------------------------------------------------------ cross-PC task board (AM9)

/// Bus topic for structured task board events from paired PCs.
pub const TASK_BOARD_TOPIC: &str = "task-board";
/// Most remote task rows kept in the local cache (including tombstones).
pub const MAX_REMOTE_TASKS: usize = 200;
/// Most recent remote task event ids remembered for duplicate detection.
pub const MAX_SEEN_TASK_EVENTS: usize = 400;
/// Longest remote result/check lines shown on the board.
pub const REMOTE_RESULT_CHARS: usize = 160;
/// Hard byte cap for one serialized task-board event, below the shared bus
/// text limit (`bus::MAX_BUS_TEXT` = 2000). Fields are byte-capped so a valid
/// event always fits.
pub const MAX_TASK_EVENT_BYTES: usize = 1900;

static REMOTE_TASKS_LOCK: Mutex<()> = Mutex::new(());
static PUBLISHED_BOARD_LOCK: Mutex<()> = Mutex::new(());

/// One compact task state event published by the home PC on bus topic
/// `task-board`. The home PC is the only writer of its tasks' state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskBoardEvent {
    #[serde(default)]
    pub v: u8,
    #[serde(default)]
    pub home: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub tries: u32,
    #[serde(default)]
    pub build_id: String,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub check: String,
    #[serde(default)]
    pub check_state: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub deleted: bool,
}

/// A task row copied from another PC. Home PC stays the only writer; the row
/// is a cache on this PC with the last accepted state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteTask {
    #[serde(default)]
    pub home: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub tries: u32,
    #[serde(default)]
    pub build_id: String,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub check: String,
    #[serde(default)]
    pub check_state: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub seen_at: i64,
}

impl RemoteTask {
    fn from_event(ev: &TaskBoardEvent, now: i64) -> Self {
        Self {
            home: ev.home.clone(),
            id: ev.id.clone(),
            title: ev.title.clone(),
            project: ev.project.clone(),
            status: ev.status.clone(),
            account: ev.account.clone(),
            priority: ev.priority.clone(),
            tries: ev.tries,
            build_id: ev.build_id.clone(),
            stage: ev.stage.clone(),
            result: ev.result.clone(),
            check: ev.check.clone(),
            check_state: ev.check_state.clone(),
            created_at: ev.created_at,
            updated_at: ev.updated_at,
            deleted: ev.deleted,
            seen_at: now,
        }
    }

    /// Convert to a local `Task` shape so the same board rules classify it.
    pub fn as_task(&self) -> Task {
        Task {
            id: self.id.clone(),
            title: self.title.clone(),
            project: self.project.clone(),
            status: self.status.clone(),
            account: self.account.clone(),
            priority: if self.priority.trim().is_empty() {
                "normal".into()
            } else {
                self.priority.clone()
            },
            tries: self.tries,
            created_at: self.created_at,
            updated_at: self.updated_at,
            build_id: self.build_id.clone(),
            stage: self.stage.clone(),
            result: self.result.clone(),
            check: self.check.clone(),
            check_state: self.check_state.clone(),
            ..Task::default()
        }
    }

    fn matches_event(&self, ev: &TaskBoardEvent) -> bool {
        self.home.eq_ignore_ascii_case(&ev.home)
            && self.id == ev.id
            && self.title == ev.title
            && self.project == ev.project
            && self.status == ev.status
            && self.account == ev.account
            && self.priority == ev.priority
            && self.tries == ev.tries
            && self.build_id == ev.build_id
            && self.stage == ev.stage
            && self.result == ev.result
            && self.check == ev.check
            && self.check_state == ev.check_state
            && self.created_at == ev.created_at
            && self.updated_at == ev.updated_at
            && self.deleted == ev.deleted
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct RemoteTaskFile {
    #[serde(default)]
    tasks: Vec<RemoteTask>,
    #[serde(default)]
    seen_events: Vec<String>,
}

/// Result of applying one remote task board event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskApplyOutcome {
    /// Newer state was stored.
    Applied,
    /// Same event id or identical state was already known.
    Duplicate,
    /// An older state than the stored one was ignored.
    Stale,
}

pub fn remote_tasks_path() -> PathBuf {
    crate::config::buffdeck_home().join("remote_tasks.json")
}

pub fn published_board_path() -> PathBuf {
    crate::config::buffdeck_home().join("task_board_published.json")
}

static REMOTE_FILE_CACHE: crate::util::TextCache<RemoteTaskFile> = crate::util::TextCache::new();

/// Read the remote task cache; the file text is re-read so peer events show at
/// once, while the JSON parse is skipped when the bytes are unchanged.
fn load_remote_file() -> RemoteTaskFile {
    REMOTE_FILE_CACHE.get(&remote_tasks_path(), |text| {
        let Some(raw) = text else {
            return RemoteTaskFile::default();
        };
        serde_json::from_str(raw).unwrap_or_default()
    })
}

fn save_remote_file(f: &RemoteTaskFile) -> Result<(), String> {
    let path = remote_tasks_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(f).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    std::fs::write(&tmp, body.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// Local task map sent to peers, so a restart still knows which task ids were
/// published before and can send a tombstone when one is removed.
pub fn load_published_tasks() -> BTreeMap<String, i64> {
    let _guard = PUBLISHED_BOARD_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Ok(text) = std::fs::read_to_string(published_board_path()) else {
        return BTreeMap::new();
    };
    serde_json::from_str::<BTreeMap<String, i64>>(&text).unwrap_or_default()
}

pub fn save_published_tasks(map: &BTreeMap<String, i64>) -> Result<(), String> {
    let _guard = PUBLISHED_BOARD_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let path = published_board_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    std::fs::write(&tmp, body.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// Truncate to at most `max_bytes` UTF-8 bytes, adding an ellipsis when cut.
fn truncate_board_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    if max_bytes <= 1 {
        return String::new();
    }
    let ell = '…';
    let budget = max_bytes.saturating_sub(ell.len_utf8());
    let mut cut = String::new();
    for ch in s.chars() {
        if cut.len() + ch.len_utf8() > budget {
            break;
        }
        cut.push(ch);
    }
    format!("{}…", cut.trim_end())
}

fn clean_board_text(raw: &str, max_bytes: usize) -> String {
    let text = crate::control::redact_secrets(raw);
    let one = crate::control::collapse_text(&text);
    truncate_board_bytes(&one, max_bytes)
}

fn clean_board_home(raw: &str) -> String {
    truncate_board_bytes(raw.trim(), 48)
}

impl TaskBoardEvent {
    /// Redact, collapse, and byte-cap every text field and clamp timestamps.
    /// The home PC runs this before serializing; receivers run it again.
    pub fn normalized(mut self, now: i64) -> Self {
        self.v = 1;
        self.home = clean_board_home(&self.home);
        self.id = truncate_board_bytes(self.id.trim(), 48);
        self.title = clean_board_text(&self.title, 120);
        self.project = clean_board_text(&self.project, 48);
        self.status = self
            .status
            .trim()
            .to_ascii_lowercase()
            .chars()
            .take(24)
            .collect();
        if self.status.is_empty() {
            self.status = "pending".into();
        }
        self.account = clean_board_text(&self.account, 48);
        self.priority = self
            .priority
            .trim()
            .to_ascii_lowercase()
            .chars()
            .take(16)
            .collect();
        if !matches!(self.priority.as_str(), "high" | "normal" | "low") {
            self.priority = "normal".into();
        }
        self.build_id = clean_board_text(&self.build_id, 48);
        self.stage = clean_board_text(&self.stage, 24);
        self.result = clean_board_text(&self.result, REMOTE_RESULT_CHARS);
        self.check = clean_board_text(&self.check, 120);
        self.check_state = self
            .check_state
            .trim()
            .to_ascii_lowercase()
            .chars()
            .take(16)
            .collect();
        let max_ts = now.saturating_add(5 * 60_000);
        self.updated_at = if self.updated_at > 0 {
            self.updated_at.min(max_ts)
        } else {
            now
        };
        self.created_at = if self.created_at > 0 {
            self.created_at.min(max_ts)
        } else {
            self.updated_at
        };
        self
    }
}

/// Compact, normalized event from a local task. `home` is this PC's name.
pub fn local_task_event(task: &Task, home: &str, now: i64) -> TaskBoardEvent {
    let updated_at = if task.updated_at > 0 {
        task.updated_at
    } else {
        task.created_at
    };
    TaskBoardEvent {
        v: 1,
        home: clean_board_home(home),
        id: task.id.clone(),
        title: task.title.clone(),
        project: task.project.clone(),
        status: task.status.clone(),
        account: task.account.clone(),
        priority: task.priority.clone(),
        tries: task.tries,
        build_id: task.build_id.clone(),
        stage: task.stage.clone(),
        result: task.result.clone(),
        check: task.check.clone(),
        check_state: task.check_state.clone(),
        created_at: task.created_at,
        updated_at,
        deleted: false,
    }
    .normalized(now)
}

/// Tombstone event for a task removed on its home PC.
pub fn task_deleted_event(id: &str, home: &str, now: i64) -> TaskBoardEvent {
    TaskBoardEvent {
        v: 1,
        home: clean_board_home(home),
        id: truncate_board_bytes(id.trim(), 48),
        status: "done".into(),
        priority: "normal".into(),
        created_at: now,
        updated_at: now,
        deleted: true,
        ..TaskBoardEvent::default()
    }
    .normalized(now)
}

/// Normalize, redact, and serialize one task-board event as compact JSON that
/// fits inside one shared-bus text line.
pub fn task_board_event_json(ev: TaskBoardEvent, now: i64) -> Result<String, String> {
    let mut ev = ev.normalized(now);
    if ev.home.is_empty() || ev.id.is_empty() {
        return Err("task board event needs home and id".into());
    }
    let mut text = serde_json::to_string(&ev).map_err(|e| e.to_string())?;
    // Byte caps keep normal events well under the limit; this loop is a guard
    // for unexpected escape growth so a valid event is trimmed, never dropped.
    let mut cap = REMOTE_RESULT_CHARS;
    while text.len() > MAX_TASK_EVENT_BYTES && cap > 16 {
        cap /= 2;
        ev.title = truncate_board_bytes(&ev.title, cap.min(120));
        ev.result = truncate_board_bytes(&ev.result, cap);
        ev.check = truncate_board_bytes(&ev.check, cap.min(120));
        text = serde_json::to_string(&ev).map_err(|e| e.to_string())?;
    }
    if text.len() > MAX_TASK_EVENT_BYTES {
        return Err(format!("task board event too long ({} bytes)", text.len()));
    }
    Ok(text)
}

/// Parse and normalize one task-board event text received from a peer so the
/// local bus stores clean, bounded JSON (never free-text redaction over JSON).
pub fn sanitize_task_board_text(text: &str, now: i64) -> Result<String, String> {
    let raw: TaskBoardEvent =
        serde_json::from_str(text).map_err(|_| "bad task board event JSON".to_string())?;
    task_board_event_json(raw, now)
}

fn remember_event(f: &mut RemoteTaskFile, event_id: &str) {
    if event_id.is_empty() {
        return;
    }
    if !f.seen_events.iter().any(|x| x == event_id) {
        f.seen_events.push(event_id.to_string());
    }
    if f.seen_events.len() > MAX_SEEN_TASK_EVENTS {
        let drop = f.seen_events.len() - MAX_SEEN_TASK_EVENTS;
        f.seen_events.drain(0..drop);
    }
}

/// Apply one `task-board` bus event from authenticated peer `peer`.
///
/// Rules:
/// - the event `home` must match the authenticated peer (home PC wins);
/// - a task id belongs to exactly one home PC; another home is refused;
/// - the newest `updated_at` from the home PC wins; older events are `Stale`;
/// - duplicate event ids and identical state are `Duplicate` no-ops;
/// - two different states at the same `updated_at` are refused (conflict);
/// - a deletion is kept as a tombstone so older replays cannot revive it.
pub fn apply_remote_task_event(
    peer: &str,
    event_id: &str,
    text: &str,
    now: i64,
) -> Result<TaskApplyOutcome, String> {
    let peer = clean_board_home(peer);
    if peer.is_empty() {
        return Err("missing peer".into());
    }
    let event_id = event_id.trim().chars().take(64).collect::<String>();
    let _guard = REMOTE_TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_remote_file();
    if !event_id.is_empty() && f.seen_events.iter().any(|x| x == &event_id) {
        return Ok(TaskApplyOutcome::Duplicate);
    }
    let raw: TaskBoardEvent =
        serde_json::from_str(text).map_err(|_| "bad task board event JSON".to_string())?;
    let ev = raw.normalized(now);
    if ev.home.is_empty() || ev.id.is_empty() {
        return Err("task board event needs home and id".into());
    }
    if !ev.home.eq_ignore_ascii_case(&peer) {
        return Err(format!(
            "task home {} does not match peer {}",
            ev.home, peer
        ));
    }
    if let Some(idx) = f.tasks.iter().position(|t| t.id == ev.id) {
        if !f.tasks[idx].home.eq_ignore_ascii_case(&ev.home) {
            return Err(format!(
                "task {} already belongs to home {}",
                ev.id, f.tasks[idx].home
            ));
        }
        let existing = f.tasks[idx].clone();
        if ev.updated_at < existing.updated_at {
            remember_event(&mut f, &event_id);
            save_remote_file(&f)?;
            return Ok(TaskApplyOutcome::Stale);
        }
        if ev.updated_at == existing.updated_at {
            if existing.matches_event(&ev) {
                remember_event(&mut f, &event_id);
                save_remote_file(&f)?;
                return Ok(TaskApplyOutcome::Duplicate);
            }
            return Err(format!(
                "conflicting task event for {} at updated_at {}",
                ev.id, ev.updated_at
            ));
        }
        f.tasks[idx] = RemoteTask::from_event(&ev, now);
    } else {
        f.tasks.push(RemoteTask::from_event(&ev, now));
    }
    remember_event(&mut f, &event_id);
    while f.tasks.len() > MAX_REMOTE_TASKS {
        let Some((idx, _)) = f
            .tasks
            .iter()
            .enumerate()
            .min_by_key(|(_, t)| (t.deleted, t.seen_at, t.updated_at))
        else {
            break;
        };
        f.tasks.remove(idx);
    }
    save_remote_file(&f)?;
    Ok(TaskApplyOutcome::Applied)
}

/// Live remote task rows, newest state on disk (tombstones hidden).
pub fn remote_tasks() -> Vec<RemoteTask> {
    let _guard = REMOTE_TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let f = load_remote_file();
    f.tasks.into_iter().filter(|t| !t.deleted).collect()
}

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

fn board_row_json(e: &BoardEntry) -> Value {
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

fn board_view_json(view: BoardView, local_home: &str, filter: Option<&BoardFilter>) -> Value {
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

    #[test]
    fn autonomy_window_covers_daytime_and_overnight() {
        let night = Some((22 * 60, 7 * 60));
        // Start minute inside the overnight window, autonomy off: start.
        assert_eq!(
            scheduled_autonomy_action(1320, false, false, night),
            ScheduledAutonomy::Start
        );
        // Inside the window, owned and on: keep going.
        assert_eq!(
            scheduled_autonomy_action(1410, true, true, night),
            ScheduledAutonomy::None
        );
        // After midnight is still inside.
        assert_eq!(
            scheduled_autonomy_action(120, false, false, night),
            ScheduledAutonomy::Start
        );
        assert_eq!(
            scheduled_autonomy_action(419, false, false, night),
            ScheduledAutonomy::Start
        );
        // The end minute is exclusive: owned autonomy stops at 07:00.
        assert_eq!(
            scheduled_autonomy_action(420, true, true, night),
            ScheduledAutonomy::Stop
        );
        // Outside the window a manual run (not owned) is never stopped.
        assert_eq!(
            scheduled_autonomy_action(1319, true, false, night),
            ScheduledAutonomy::None
        );
        // Outside the window, autonomy off: nothing.
        assert_eq!(
            scheduled_autonomy_action(720, false, false, night),
            ScheduledAutonomy::None
        );
        // Daytime schedule 09:00-17:00.
        let day = Some((9 * 60, 17 * 60));
        assert_eq!(
            scheduled_autonomy_action(8 * 60 + 59, false, false, day),
            ScheduledAutonomy::None
        );
        assert_eq!(
            scheduled_autonomy_action(9 * 60, false, false, day),
            ScheduledAutonomy::Start
        );
        assert_eq!(
            scheduled_autonomy_action(17 * 60, true, true, day),
            ScheduledAutonomy::Stop
        );
        assert_eq!(
            scheduled_autonomy_action(17 * 60, true, false, day),
            ScheduledAutonomy::None
        );
        // No schedule: never acts.
        assert_eq!(
            scheduled_autonomy_action(600, false, false, None),
            ScheduledAutonomy::None
        );
        assert_eq!(
            scheduled_autonomy_action(600, true, true, None),
            ScheduledAutonomy::None
        );
    }

    #[test]
    fn autonomy_schedule_info_reports_window_and_next_action() {
        let off = autonomy_schedule_info(600, false, false, false, "", "");
        assert!(!off.on);
        assert_eq!(off.next, "none");
        assert_eq!(off.text(), "off");
        let equal = autonomy_schedule_info(600, false, false, false, "10:00", "10:00");
        assert!(!equal.on);
        // Overnight window, 21:00 outside, autonomy off: next start at 22:00.
        let before = autonomy_schedule_info(21 * 60, false, false, false, "22:00", "7:00");
        assert!(before.on);
        assert_eq!(before.start, "22:00");
        assert_eq!(before.end, "07:00");
        assert!(!before.in_window);
        assert_eq!(before.next, "start");
        assert_eq!(before.next_at, "22:00");
        assert_eq!(
            before.text(),
            "22:00 → 07:00 · outside window · next: start at 22:00"
        );
        // 23:00 inside, autonomy off: next start at 22:00.
        let due = autonomy_schedule_info(23 * 60, false, false, false, "22:00", "07:00");
        assert!(due.in_window);
        assert_eq!(due.next, "start");
        assert_eq!(due.next_at, "22:00");
        // 23:00 inside, owned and on: next stop at 07:00.
        let owned = autonomy_schedule_info(23 * 60, true, true, false, "22:00", "07:00");
        assert!(owned.in_window);
        assert_eq!(owned.next, "stop");
        assert_eq!(owned.next_at, "07:00");
        // 23:00 inside, manual autonomy on (not owned): the schedule idles.
        let manual = autonomy_schedule_info(23 * 60, true, false, false, "22:00", "07:00");
        assert_eq!(manual.next, "none");
        assert!(manual.text().ends_with("next: none"));
        // Manual STOP at 23:00 suppresses a restart until the window ends.
        let stopped = autonomy_schedule_info(23 * 60, false, false, true, "22:00", "07:00");
        assert!(stopped.in_window);
        assert_eq!(stopped.next, "none");
        assert!(stopped.text().ends_with("next: none"));
        // 08:00 outside, owned and on: the next tick stops the overdue run now.
        let closing = autonomy_schedule_info(8 * 60, true, true, false, "22:00", "07:00");
        assert!(!closing.in_window);
        assert_eq!(closing.next, "stop");
        assert_eq!(closing.next_at, "now");
    }

    #[test]
    fn limits_block_reason_covers_worker_and_daily_caps() {
        assert_eq!(limits_block_reason(4, 100, 0, 0), None);
        assert_eq!(limits_block_reason(4, 100, 3, 99), None);
        let worker = limits_block_reason(2, 100, 2, 3).unwrap();
        assert!(worker.contains("WORKER CAP 2/2"), "{}", worker);
        let over = limits_block_reason(2, 100, 4, 3).unwrap();
        assert!(over.contains("WORKER CAP 2/2"), "{}", over);
        let daily = limits_block_reason(4, 2, 0, 2).unwrap();
        assert!(daily.contains("DAILY CAP 2/2"), "{}", daily);
        let daily_over = limits_block_reason(4, 2, 0, 5).unwrap();
        assert!(daily_over.contains("DAILY CAP 2/2"), "{}", daily_over);
        // Zero values normalize to the defaults instead of blocking.
        assert_eq!(limits_block_reason(0, 0, 0, 0), None);
        // Daily cap wins when both caps are reached.
        assert!(
            limits_block_reason(1, 1, 1, 1)
                .unwrap()
                .contains("DAILY CAP")
        );
        let info = AutonomyLimitsInfo {
            max_parallel: 2,
            daily_cap: 5,
            busy_workers: 1,
            dispatches_today: 3,
            day: "2026-12-19".into(),
            blocked: false,
            reason: String::new(),
        };
        assert!(info.line().contains("1/2 workers · 3/5 dispatches today"));
        assert!(!info.line().contains("BLOCKED"));
        assert_eq!(info.json()["max_parallel"], 2);
        assert_eq!(info.json()["dispatches_today"], 3);
        assert_eq!(info.json()["blocked"], false);
    }

    #[test]
    fn limits_ledger_records_resets_by_day_and_tolerates_corrupt_file() {
        let dir = std::env::temp_dir().join(format!(
            "bd_autonomy_limits_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("autonomy_limits.json");
        let now = 1_800_000_000_000i64;
        let first = limits_status_at(2, 2, 0, now, &path);
        assert_eq!(first.dispatches_today, 0);
        assert!(!first.blocked);
        assert_eq!(record_dispatch_at(now, &path), 1);
        assert_eq!(record_dispatch_at(now, &path), 2);
        let capped = limits_status_at(2, 2, 0, now, &path);
        assert_eq!(capped.dispatches_today, 2);
        assert!(capped.blocked);
        assert!(capped.reason.contains("DAILY CAP 2/2"), "{}", capped.reason);
        // Raising the cap (or a new day) clears the block.
        let raised = limits_status_at(2, 3, 0, now, &path);
        assert!(!raised.blocked);
        assert_eq!(raised.dispatches_today, 2);
        let next = now + 2 * 24 * 60 * 60 * 1000;
        let rolled = limits_status_at(2, 2, 0, next, &path);
        assert_eq!(
            rolled.dispatches_today, 0,
            "a new local day resets the count"
        );
        assert!(!rolled.blocked);
        assert_eq!(record_dispatch_at(next, &path), 1, "new day starts at 1");
        // Worker cap uses the busy count; busy stays blocked for cap 1.
        assert!(limits_status_at(1, 50, 1, next, &path).blocked);
        assert!(!limits_status_at(2, 50, 1, next, &path).blocked);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "ledger must be owner-only");
        }
        // A corrupt file reads as zero and never blocks.
        std::fs::write(&path, "{not json").unwrap();
        let corrupt = limits_status_at(1, 1, 0, next, &path);
        assert_eq!(corrupt.dispatches_today, 0);
        assert!(!corrupt.blocked);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn busy_worker_count_dedups_slots_and_provider_owners() {
        let mut tasks = vec![
            task("t1", "claimed", 1, "normal", 1),
            task("t2", "verifying", 1, "normal", 2),
            task("t3", "claimed", 1, "normal", 3),
            task("t4", "done", 1, "normal", 4),
            task("t5", "pending", 0, "normal", 5),
            task("t6", "claimed", 1, "normal", 6),
        ];
        tasks[0].account = "a1".into();
        tasks[1].account = "a2".into();
        tasks[2].account = "kilo".into();
        tasks[3].account = "kilo".into();
        tasks[5].account = "KILO".into();
        // a1, a2 from claimed/verifying tasks plus one provider alias (KILO dedup).
        assert_eq!(busy_worker_count(&tasks, &[false; 4]), 3);
        // Working CLI flags dedup with task owners.
        assert_eq!(busy_worker_count(&tasks, &[true, true, false, false]), 3);
        assert_eq!(busy_worker_count(&tasks, &[false, false, false, true]), 4);
        assert_eq!(busy_worker_count(&tasks, &[true; 4]), 5);
        assert_eq!(busy_worker_count(&[], &[false; 4]), 0);
    }

    fn remote_event(home: &str, id: &str, status: &str, updated_at: i64) -> String {
        json!({
            "v": 1,
            "home": home,
            "id": id,
            "title": format!("Task {}", id),
            "status": status,
            "account": if status == "claimed" { "a1" } else { "" },
            "priority": "normal",
            "tries": if status == "pending" { 0 } else { 1 },
            "created_at": 1_000,
            "updated_at": updated_at,
            "deleted": false,
        })
        .to_string()
    }

    #[test]
    fn remote_task_events_dedupe_stale_and_conflict_rules() {
        with_home("remote_board", || {
            let now = 10_000_000i64;
            // First event from the home PC lands in the cache.
            let first = remote_event("PC-B", "b1", "pending", 2_000);
            assert_eq!(
                apply_remote_task_event("PC-B", "ev-1", &first, now),
                Ok(TaskApplyOutcome::Applied)
            );
            let rows = remote_tasks();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].home, "PC-B");
            assert_eq!(rows[0].status, "pending");

            // Duplicate event id is a no-op even if the text differs.
            let changed = remote_event("PC-B", "b1", "done", 9_000);
            assert_eq!(
                apply_remote_task_event("PC-B", "ev-1", &changed, now),
                Ok(TaskApplyOutcome::Duplicate)
            );
            // Same state with a new event id is a duplicate, not a second row.
            assert_eq!(
                apply_remote_task_event("PC-B", "ev-2", &first, now),
                Ok(TaskApplyOutcome::Duplicate)
            );
            assert_eq!(remote_tasks().len(), 1);
            assert_eq!(remote_tasks()[0].status, "pending");

            // Older state from the same home is stale (home PC is authoritative).
            let older = remote_event("PC-B", "b1", "done", 1_000);
            assert_eq!(
                apply_remote_task_event("PC-B", "ev-3", &older, now),
                Ok(TaskApplyOutcome::Stale)
            );
            assert_eq!(remote_tasks()[0].status, "pending");

            // Same timestamp with a different state is a conflict and keeps the stored row.
            let conflict = remote_event("PC-B", "b1", "failed", 2_000);
            let err = apply_remote_task_event("PC-B", "ev-4", &conflict, now).unwrap_err();
            assert!(err.contains("conflicting task event"), "{}", err);
            assert_eq!(remote_tasks()[0].status, "pending");

            // An event whose home does not match the signed peer is refused.
            let forged = remote_event("PC-C", "b1", "done", 9_000);
            let err = apply_remote_task_event("PC-B", "ev-5", &forged, now).unwrap_err();
            assert!(err.contains("does not match peer"), "{}", err);
            assert_eq!(remote_tasks()[0].status, "pending");

            // A task id already owned by another home is refused (one home per task).
            let other_home = remote_event("PC-C", "b1", "done", 9_000);
            let err = apply_remote_task_event("PC-C", "ev-6", &other_home, now).unwrap_err();
            assert!(err.contains("already belongs to home PC-B"), "{}", err);

            // Newer state from the home PC wins and updates the single row.
            let claimed = remote_event("PC-B", "b1", "claimed", 3_000);
            assert_eq!(
                apply_remote_task_event("PC-B", "ev-7", &claimed, now),
                Ok(TaskApplyOutcome::Applied)
            );
            let rows = remote_tasks();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].status, "claimed");
            assert_eq!(rows[0].account, "a1");

            // A tombstone hides the task; an older replay cannot bring it back.
            let removed = json!({
                "v": 1,
                "home": "PC-B",
                "id": "b1",
                "status": "done",
                "priority": "normal",
                "created_at": 1_000,
                "updated_at": 4_000,
                "deleted": true,
            })
            .to_string();
            assert_eq!(
                apply_remote_task_event("PC-B", "ev-8", &removed, now),
                Ok(TaskApplyOutcome::Applied)
            );
            assert!(remote_tasks().is_empty());
            let replay = remote_event("PC-B", "b1", "done", 3_500);
            assert_eq!(
                apply_remote_task_event("PC-B", "ev-9", &replay, now),
                Ok(TaskApplyOutcome::Stale)
            );
            assert!(remote_tasks().is_empty());
        });
    }

    #[test]
    fn board_entries_merge_homes_keep_one_home_for_local_ids_and_use_columns() {
        let now = 10_000_000i64;
        let mut local = task("l1", "pending", 0, "high", now - 5_000);
        local.project = "local-proj".into();
        let mut remote = vec![
            RemoteTask {
                home: "PC-B".into(),
                id: "b-wait".into(),
                title: "Remote wait".into(),
                status: "pending".into(),
                priority: "normal".into(),
                created_at: now - 4_000,
                updated_at: now - 4_000,
                ..RemoteTask::default()
            },
            RemoteTask {
                home: "PC-B".into(),
                id: "b-run".into(),
                title: "Remote run".into(),
                status: "claimed".into(),
                account: "a2".into(),
                priority: "normal".into(),
                created_at: now - 3_000,
                updated_at: now - 2_000,
                ..RemoteTask::default()
            },
            RemoteTask {
                home: "PC-B".into(),
                id: "b-fail".into(),
                title: "Remote fail".into(),
                status: "failed".into(),
                priority: "normal".into(),
                created_at: now - 3_000,
                updated_at: now - 1_000,
                ..RemoteTask::default()
            },
            RemoteTask {
                home: "PC-B".into(),
                id: "b-done".into(),
                title: "Remote done".into(),
                status: "done".into(),
                priority: "normal".into(),
                created_at: now - 3_000,
                updated_at: now - 500,
                ..RemoteTask::default()
            },
            RemoteTask {
                home: "PC-B".into(),
                id: "b-old-done".into(),
                title: "Old done".into(),
                status: "done".into(),
                priority: "normal".into(),
                created_at: now - 90_000_000,
                updated_at: now - BOARD_DONE_WINDOW_MS - 1,
                ..RemoteTask::default()
            },
            // Collides with the local task id: the local home PC wins.
            RemoteTask {
                home: "PC-B".into(),
                id: "l1".into(),
                title: "Shadow".into(),
                status: "done".into(),
                priority: "normal".into(),
                created_at: now - 1_000,
                updated_at: now - 1_000,
                ..RemoteTask::default()
            },
        ];
        let view = board_entries(std::slice::from_ref(&local), "PC-A", &remote, now);
        let ids = |list: &[BoardEntry]| {
            list.iter()
                .map(|e| e.task.id.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        assert_eq!(ids(&view.waiting), "l1,b-wait");
        assert_eq!(ids(&view.running), "b-run");
        assert_eq!(ids(&view.needs_you), "b-fail");
        assert_eq!(ids(&view.done), "b-done");
        assert!(!view.waiting[0].remote);
        assert_eq!(view.waiting[0].home, "PC-A");
        assert!(view.waiting[1].remote);
        assert_eq!(view.waiting[1].home, "PC-B");
        assert_eq!(view.running[0].task.account, "a2");

        let snap = board_snapshot_json(std::slice::from_ref(&local), "PC-A", &remote, now);
        assert_eq!(snap["home"], "PC-A");
        assert_eq!(snap["columns"]["waiting"].as_array().unwrap().len(), 2);
        assert_eq!(snap["columns"]["waiting"][1]["home"], "PC-B");
        assert_eq!(snap["columns"]["waiting"][1]["remote"], true);
        assert_eq!(snap["columns"]["running"][0]["worker"], "PC-B/a2");
        assert_eq!(snap["columns"]["waiting"][0]["home"], "PC-A");
        assert_eq!(snap["counts"]["done"], 1);

        // A local task using a remote id hides the remote row on the local board.
        let mut shadow = task("b-run", "pending", 0, "normal", now - 100);
        shadow.title = "Local run".into();
        let view2 = board_entries(&[shadow], "PC-A", &remote, now);
        assert_eq!(ids(&view2.running), "");
        assert_eq!(ids(&view2.waiting), "b-wait,b-run");
        assert!(
            view2
                .waiting
                .iter()
                .all(|e| !e.remote || e.task.id != "b-run")
        );
        remote.clear();
    }

    #[test]
    fn needs_you_helpers_track_new_failures_without_replays() {
        let now = 10_000_000i64;
        let wait = task("w1", "pending", 0, "normal", now - 5_000);
        let fail = task("f1", "failed", 2, "normal", now - 5_000);
        let exhausted = task("x1", "pending", 3, "normal", now - 5_000);
        let done = task("d1", "done", 1, "normal", now - 5_000);
        let rows = vec![wait.clone(), fail.clone(), exhausted.clone(), done.clone()];
        let ids = needs_you_task_ids(&rows);
        assert!(ids.contains("f1"));
        assert!(ids.contains("x1"));
        assert!(!ids.contains("w1"));
        assert!(!ids.contains("d1"));

        // First look from an empty set reports both needs-you tasks, sorted.
        let fresh = newly_needs_you(&HashSet::new(), &rows);
        assert_eq!(fresh, vec!["f1".to_string(), "x1".to_string()]);
        // Seeded set suppresses old failures, then one new failure is reported.
        let mut seen = ids;
        assert!(newly_needs_you(&seen, &rows).is_empty());
        let mut fail2 = task("f2", "failed", 1, "normal", now - 1_000);
        fail2.tries = 1;
        let rows2 = vec![wait, fail, exhausted, done, fail2];
        assert_eq!(newly_needs_you(&seen, &rows2), vec!["f2".to_string()]);
        // Re-ticking with the updated set stays quiet (no repeat notice).
        seen = needs_you_task_ids(&rows2);
        assert!(newly_needs_you(&seen, &rows2).is_empty());
    }

    #[test]
    fn board_filter_matches_project_build_reports_and_snapshot() {
        let now = 10_000_000i64;
        let mut a = task("a1", "pending", 0, "normal", now - 5_000);
        a.project = "Alpha".into();
        a.build_id = "b-one".into();
        let mut b = task("b1", "failed", 2, "normal", now - 5_000);
        b.project = "beta".into();
        let mut c = task("c1", "done", 1, "normal", now - 5_000);
        c.project = "alpha".into();
        c.build_id = "b-two".into();
        let remote = vec![RemoteTask {
            home: "PC-B".into(),
            id: "r1".into(),
            title: "Remote alpha".into(),
            status: "pending".into(),
            priority: "normal".into(),
            created_at: now - 4_000,
            updated_at: now - 4_000,
            ..RemoteTask::default()
        }];
        let rows = vec![a, b, c];
        let view = board_entries(&rows, "PC-A", &remote, now);
        assert!(BoardFilter::default().is_empty());
        assert!(BoardFilter::default().matches(&rows[0]));

        let by_project = BoardFilter {
            project: "alpha".into(),
            build: String::new(),
        };
        let filtered = filter_board_view(view.clone(), &by_project);
        let ids = |list: &[BoardEntry]| {
            list.iter()
                .map(|e| e.task.id.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        assert_eq!(ids(&filtered.waiting), "a1");
        assert!(filtered.needs_you.is_empty());
        assert_eq!(ids(&filtered.done), "c1");

        let by_build = BoardFilter {
            project: "alpha".into(),
            build: "b-one".into(),
        };
        let both = filter_board_view(view.clone(), &by_build);
        assert_eq!(ids(&both.waiting), "a1");
        assert!(both.done.is_empty());
        assert_eq!(both.needs_you.len(), 0);

        let snap = board_snapshot_json_filtered(&rows, "PC-A", &remote, now, &by_project);
        assert_eq!(snap["filter"]["project"], "alpha");
        assert_eq!(snap["filter"]["build"], "");
        assert_eq!(snap["counts"]["waiting"], 1);
        assert_eq!(snap["counts"]["done"], 1);
        assert_eq!(snap["counts"]["needs_you"], 0);
        // Default filter snapshot keeps the old shape (no filter echo).
        let plain =
            board_snapshot_json_filtered(&rows, "PC-A", &remote, now, &BoardFilter::default());
        assert!(plain.get("filter").is_none());
        assert_eq!(plain["counts"]["waiting"], 2);

        // Report matching uses build id + project.
        assert!(by_build.matches_report("B-ONE", "ALPHA"));
        assert!(!by_build.matches_report("b-one", "beta"));
        assert!(!by_build.matches_report("b-two", "alpha"));
        assert!(by_project.matches_report("old-1", "Alpha"));
    }

    #[test]
    fn task_board_event_json_fits_bus_limit_and_redacts_fields() {
        with_home("remote_board_fit", || {
            let now = 10_000_000i64;
            let mut t = task("l-fit", "failed", 2, "normal", now - 5_000);
            t.updated_at = now - 1_000;
            t.title = format!("reset password: hunter2 {}", "Título ".repeat(40));
            t.project = "proj/with a long name ".repeat(10);
            t.result = format!(
                "password: hunter2 {} \"quotes\" {}",
                "résultat ".repeat(300),
                "x".repeat(1_500)
            );
            t.check = "é".repeat(400);
            let ev = local_task_event(&t, "PC-A", now);
            let text = task_board_event_json(ev.clone(), now).unwrap();
            assert!(text.len() <= MAX_TASK_EVENT_BYTES, "len {}", text.len());
            assert!(text.len() < crate::bus::MAX_BUS_TEXT, "len {}", text.len());
            let parsed: TaskBoardEvent = serde_json::from_str(&text).unwrap();
            assert_eq!(parsed.home, "PC-A");
            assert_eq!(parsed.id, "l-fit");
            assert!(!parsed.title.contains("hunter2"), "{}", parsed.title);
            assert!(parsed.title.contains("[redacted]"), "{}", parsed.title);
            assert!(parsed.result.len() <= REMOTE_RESULT_CHARS);
            assert!(!parsed.result.contains("hunter2"), "{}", parsed.result);
            assert!(parsed.check.len() <= 120);
            assert_eq!(
                apply_remote_task_event("PC-A", "fit-1", &text, now),
                Ok(TaskApplyOutcome::Applied)
            );
            let rows = remote_tasks();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].id, "l-fit");
            assert!(rows[0].result.len() <= REMOTE_RESULT_CHARS);
            // Raw peer JSON with a long result and secret title is sanitized.
            let raw = serde_json::to_string(&ev).unwrap();
            let clean = sanitize_task_board_text(&raw, now).unwrap();
            assert!(clean.len() <= MAX_TASK_EVENT_BYTES);
            let reparsed: TaskBoardEvent = serde_json::from_str(&clean).unwrap();
            assert!(!reparsed.title.contains("hunter2"), "{}", reparsed.title);
            assert!(!reparsed.result.contains("hunter2"), "{}", reparsed.result);
            assert!(sanitize_task_board_text("not json", now).is_err());
        });
    }
}
