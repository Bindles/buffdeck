use super::super::*;

use crate::app::AppView;
use crate::util::now_ms;
use serde_json::{Value, json};

impl AppView {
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
}
