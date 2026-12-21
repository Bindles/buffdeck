use super::super::*;

use crate::app::AppView;
use crate::autopilot::MAX_TASK_TRIES;
use crate::log::bd_log;
use crate::theme::pal;
use crate::util::{now_ms, one_line};

impl AppView {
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
}
