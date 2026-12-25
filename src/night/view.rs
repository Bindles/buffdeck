use super::inhibit::spawn_inhibit;
use super::report::{
    morning_report_path, night_instruction, report_is_fresh, write_morning_fallback,
};
use super::schedule::{
    NightAction, ScheduledNight, local_minutes, next_night_action, parse_schedule,
    scheduled_night_action,
};
use crate::app::AppView;
use crate::log::bd_log;
use crate::theme::pal;
use crate::util::now_ms;
use gpui_kit::Context;

/// The top-bar night chip belongs to the old Studio only when the old
/// Workbench screen is actually showing, not while ONE is the active layout.
pub fn studio_night_surface(one_ui: bool, nav_is_workbench: bool) -> bool {
    !one_ui && nav_is_workbench
}

impl AppView {
    /// Stop the keep-awake helper if it is running. Safe to call more than once.
    pub fn night_stop_inhibit(&mut self) {
        if let Some(mut child) = self.night_inhibit.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Turn night mode on or off. Turning it on requires a signed-in brain
    /// account (it enables the brain and away mode first). Turning it off also
    /// ends away mode and stops the keep-awake helper.
    pub fn night_set(&mut self, on: bool, cx: &mut Context<Self>) -> bool {
        self.night_set_with_reason(on, "", cx)
    }

    /// End night mode with a short reason (shown in NIGHT and `night status`).
    pub fn night_stop(&mut self, reason: &str, cx: &mut Context<Self>) -> bool {
        self.night_set_with_reason(false, reason, cx)
    }

    fn night_set_with_reason(&mut self, on: bool, reason: &str, cx: &mut Context<Self>) -> bool {
        if on == self.night_on {
            return true;
        }
        if on {
            let cur = self.brain_account_index();
            let cur_ok = self.settings.account_on(cur)
                && !self.settings.account_locked(cur)
                && self.profiles.get(cur).is_some_and(|p| p.logged_in);
            let workers_only =
                self.provider_auto_available() && (!self.freebuff_auto_allowed() || !cur_ok);
            if !self.freebuff_auto_allowed() && !self.provider_auto_available() {
                let msg = self.freebuff_auto_block_message().to_string();
                self.brain_last_note = msg.clone();
                self.toast(msg, pal().amber);
                cx.notify();
                return false;
            }
            if workers_only {
                // Provider-only night: no Freebuff brain chat or instruction.
                if !self.brain_set_away(true, cx) {
                    self.toast(
                        "NIGHT MODE could not start. Turn on a provider in CONFIG or check the brain chat.",
                        pal().amber,
                    );
                    cx.notify();
                    return false;
                }
                self.night_on = true;
                self.night_started_ms = now_ms();
                self.night_wake_at = 0;
                self.night_restarts = 0;
                self.morning_dismissed = false;
                if self.night_inhibit.is_none() {
                    self.night_inhibit = spawn_inhibit();
                }
                self.night_end_reason.clear();
                self.brain_last_note = "Night mode on: enabled non-Freebuff workers take tasks (Freebuff automation stays off)".into();
                self.publish_brain_status();
                bd_log!(
                    info,
                    "night",
                    "night mode on (non-Freebuff workers only; Freebuff automation off)"
                );
                self.toast(
                    "NIGHT MODE ON · enabled non-Freebuff workers take tasks. This PC stays awake; click NIGHT MODE to end.",
                    pal().lime,
                );
                cx.notify();
                return true;
            }
            // Night mode is powered by a signed-in agent. Away/night is capped at 6 hours. If the current brain
            // slot cannot run, pick the signed-in slot with the most free usage.
            if !self.settings.brain_enabled || !cur_ok {
                if self.brain_auto_candidate().is_none() {
                    self.toast(
                        "NIGHT MODE needs a signed-in account. Sign in to any slot first.",
                        pal().amber,
                    );
                    cx.notify();
                    return false;
                }
                if !self.brain_enable_auto(cx) {
                    cx.notify();
                    return false;
                }
            }
            if !self.brain_set_away(true, cx) {
                self.toast(
                    "NIGHT MODE could not start the brain. Open BRAIN and pick a signed-in account.",
                    pal().amber,
                );
                cx.notify();
                return false;
            }
            self.night_on = true;
            self.night_started_ms = now_ms();
            self.night_wake_at = 0;
            self.night_restarts = 0;
            self.morning_dismissed = false;
            if self.night_inhibit.is_none() {
                self.night_inhibit = spawn_inhibit();
            }
            let asked = self.brain_ask(&night_instruction(), None, false, cx);
            if !asked {
                // Do not leave night mode on without the lead instruction: roll
                // back so the user sees the failure instead of a silent night.
                let msg = "Night mode did not start: the brain instruction could not be queued. Check the brain chat.";
                self.brain_last_note = msg.into();
                self.night_end_reason = "brain instruction not queued".into();
                bd_log!(
                    info,
                    "night",
                    "night mode rolled back: first instruction not queued"
                );
                self.night_clear(cx);
                self.toast(msg, pal().amber);
                self.publish_brain_status();
                cx.notify();
                return false;
            }
            self.night_end_reason.clear();
            self.publish_brain_status();
            bd_log!(
                info,
                "night",
                "night mode on (brain away, keep-awake {}, first instruction queued)",
                if self.night_inhibit.is_some() {
                    "on"
                } else {
                    "unavailable"
                }
            );
            let brain_name = self
                .profiles
                .get(self.brain_account_index())
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "the brain".into());
            self.toast(
                format!(
                    "NIGHT MODE ON · {} leads. This PC stays awake; click NIGHT MODE to end.",
                    brain_name
                ),
                pal().lime,
            );
        } else {
            self.night_end_reason = if reason.trim().is_empty() {
                "turned off".into()
            } else {
                reason.trim().to_string()
            };
            if self.night_started_ms > 0 {
                write_morning_fallback(self.night_started_ms, now_ms(), &self.night_end_reason);
            }
            let report = morning_report_path();
            let report_ready = report_is_fresh(self.night_started_ms);
            self.night_clear(cx);
            bd_log!(
                info,
                "night",
                "night mode off (morning report {})",
                if report_ready { "ready" } else { "missing" }
            );
            self.toast(
                if report_ready {
                    format!(
                        "Night mode off. Morning report:\n{}",
                        crate::stats::shorten_path(&report.display().to_string())
                    )
                } else {
                    "Night mode off. Away mode is off; the brain keeps its chat.".to_string()
                },
                pal().muted,
            );
        }
        cx.notify();
        true
    }

    /// Turn night mode off without a toast. Shared by the off switch and the
    /// automatic stops so each stop shows exactly one toast.
    fn night_clear(&mut self, cx: &mut Context<Self>) {
        self.night_on = false;
        self.night_started_ms = 0;
        self.night_wake_at = 0;
        self.night_restarts = 0;
        self.brain_failover_count = 0;
        self.night_stop_inhibit();
        if self.brain_away {
            self.brain_set_away(false, cx);
        }
        self.autonomy_mark_off("Night mode off");
        self.publish_brain_status();
    }

    /// Header chip / palette action: toggle night mode.
    pub fn night_toggle(&mut self, cx: &mut Context<Self>) {
        if studio_night_surface(self.settings.one_ui, self.nav == crate::app::Nav::Workbench) {
            if let Err(e) = self.wb_ui.studio.start_builds(None) {
                self.toast(e, crate::theme::pal().amber);
            }
            cx.notify();
            return;
        }
        let on = !self.night_on;
        self.night_set(on, cx);
    }

    /// Cheap tick work for night mode: the 6-hour safety stop, turning off
    /// when the brain is disabled, and the periodic recheck after `brain idle`.
    pub fn night_tick(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        // Scheduled AUTONOMOUS MODE shares this clock tick.
        if self.autonomy_schedule_tick(now, cx) {
            return true;
        }
        // Scheduled night mode: start and stop from the local clock. Try at
        // most once a minute so a failed start does not toast every tick.
        let schedule = parse_schedule(
            &self.settings.night_schedule_start,
            &self.settings.night_schedule_end,
        );
        if schedule.is_some() && now - self.night_sched_try_ms >= 60_000 {
            match scheduled_night_action(local_minutes(now), self.night_on, schedule) {
                ScheduledNight::Start => {
                    self.night_sched_try_ms = now;
                    if (self.brain_auto_candidate().is_some() || self.provider_auto_available())
                        && self.night_set(true, cx)
                    {
                        bd_log!(info, "night", "scheduled night mode started");
                        return true;
                    }
                }
                ScheduledNight::Stop => {
                    self.night_sched_try_ms = now;
                    self.night_stop("schedule", cx);
                    bd_log!(info, "night", "scheduled night mode ended");
                    return true;
                }
                ScheduledNight::None => {}
            }
        }
        match next_night_action(
            now,
            self.night_on,
            self.night_started_ms,
            self.settings.brain_enabled || self.provider_auto_available(),
            self.brain_sleeping,
            self.night_wake_at,
        ) {
            NightAction::KeepGoing => false,
            NightAction::StopExpired => {
                self.night_end_reason = "6h limit".into();
                if self.night_started_ms > 0 {
                    write_morning_fallback(self.night_started_ms, now, &self.night_end_reason);
                }
                let report = morning_report_path();
                let report_ready = report_is_fresh(self.night_started_ms);
                bd_log!(info, "night", "night mode ended after 6 hours");
                self.night_clear(cx);
                self.toast(
                    if report_ready {
                        format!(
                            "Night mode ended (6h limit). Report: {}",
                            crate::stats::shorten_path(&report.display().to_string())
                        )
                    } else {
                        "Night mode ended after 6 hours.".to_string()
                    },
                    pal().amber,
                );
                cx.notify();
                true
            }
            NightAction::StopBrainOff => {
                self.night_end_reason = "brain off".into();
                self.night_clear(cx);
                cx.notify();
                true
            }
            NightAction::WakeBrain => {
                self.brain_sleeping = false;
                self.night_wake_at = 0;
                self.brain_next_tick_ms = now + 400;
                // Queue a tick right away so a dead or slow brain tab cannot
                // stall the night with no further recheck.
                if self.brain_pending.is_empty() {
                    self.brain_pending.push_back(crate::brain::BrainQueued {
                        prompt: crate::brain::BrainPrompt::AwayTick,
                        at_ms: now,
                    });
                }
                self.brain_last_note = "Night mode recheck: waking the brain".into();
                self.publish_brain_status();
                bd_log!(info, "night", "recheck: waking the brain");
                cx.notify();
                true
            }
        }
    }
}
