//! `AppView` runtime methods for AUTONOMOUS MODE: the switch, schedule tick,
//! limits sync, goal templates, status JSON, and the digest write.

use super::*;

use serde_json::{Value, json};

use crate::app::AppView;
use crate::autopilot::{MAX_TASK_TRIES, Task};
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
        let provider_workers = crate::worker_queue::pick_auto_worker_for(
            self.settings.workflow_preset,
            &self.settings.provider_slots,
            &busy_accounts,
        )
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
        let provider_idle = crate::worker_queue::pick_auto_worker_for(
            self.settings.workflow_preset,
            &self.settings.provider_slots,
            &busy_accounts,
        )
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
