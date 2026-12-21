use super::super::*;

use crate::app::AppView;
use crate::autopilot::Task;
use crate::config::MAX_PROFILES;
use crate::log::bd_log;
use crate::theme::pal;
use crate::util::now_ms;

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
    pub(super) fn autonomy_brain_ok(&self, account: usize) -> bool {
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
}
