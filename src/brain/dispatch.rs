//! Brain idle/wake state, task leases and automatic task dispatch.

use super::*;

impl AppView {
    /// Signed-in accounts with no working chat, as `aN` labels. The enabled
    /// brain account is not a worker and is skipped.
    pub(crate) fn idle_account_labels(&self) -> Vec<String> {
        let brain = self.brain_account_index();
        let mut out = Vec::new();
        for a in 0..MAX_PROFILES {
            if self.settings.brain_enabled && a == brain {
                continue;
            }
            if !self.settings.account_on(a)
                || self.settings.account_locked(a)
                || !self.profiles.get(a).is_some_and(|p| p.logged_in)
            {
                continue;
            }
            let busy = account_tabs(a).any(|t| {
                self.live
                    .get(t)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.session.alive() && l.working)
            });
            if !busy {
                out.push(format!("a{}", a + 1));
            }
        }
        out
    }

    /// True when the local account named by a task owner label (`a1`..`a4`) has
    /// a live working chat. Free-form owners count as not busy.
    pub fn account_busy(&self, owner: &str) -> bool {
        let Some(slot) = crate::mail::parse_slot(owner) else {
            // Non-Freebuff worker tasks stay busy while that provider PTY is alive.
            let owner = owner.trim();
            if let Some((idx, _)) = self
                .settings
                .provider_slots
                .iter()
                .enumerate()
                .find(|(_, s)| s.provider.alias() == owner)
            {
                return self
                    .wb_ui
                    .sessions
                    .get(idx)
                    .and_then(|s| s.as_ref())
                    .is_some_and(|r| r.session.alive());
            }
            return false;
        };
        account_tabs(slot).any(|t| {
            self.live
                .get(t)
                .and_then(|l| l.as_ref())
                .is_some_and(|l| l.session.alive() && l.working)
        })
    }

    /// Reclaim tasks whose claim lease expired and whose owner is not working.
    /// Runs at most every 30 seconds. Returns true when a task changed state.
    pub fn tick_task_lease(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        if self.task_lease_check_ms != 0 && now - self.task_lease_check_ms < 30_000 {
            return false;
        }
        self.task_lease_check_ms = now;
        let changed =
            crate::autopilot::reclaim_stale(now, crate::autopilot::TASK_LEASE_MS, &|who| {
                self.account_busy(who)
            });
        if changed.is_empty() {
            return false;
        }
        // AM7: a task that lost its lease after using all tries gets one capped
        // recovery pass per local day, like a task that exhausted verify.
        let mut reclaimed_recovered = 0usize;
        for t in &changed {
            if t.status == "failed"
                && crate::autonomy::recover_failed_task(t, now, "lease expired after all tries")
                    .is_some()
            {
                reclaimed_recovered += 1;
            }
        }
        let n = changed.len();
        let last = changed
            .last()
            .map(|t| format!("{} ({})", t.id, t.status))
            .unwrap_or_default();
        let msg = if reclaimed_recovered > 0 {
            format!(
                "Reclaimed {} stale task(s): {} · recovered {}",
                n, last, reclaimed_recovered
            )
        } else {
            format!("Reclaimed {} stale task(s): {}", n, last)
        };
        self.brain_last_note = msg.clone();
        bd_log!(info, "brain", "{}", msg);
        self.toast(msg, pal().amber);
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Away/night auto-dispatch: BuffDeck sends the next pending task to an
    /// idle signed-in Freebuff account (only when Freebuff automation is
    /// allowed) or an idle enabled non-Freebuff worker slot. Freebuff
    /// automation stays off unless both acknowledgements are on; provider
    /// tasks go through the durable worker queue. Skips tasks that used all
    /// their tries. Returns true when a task was dispatched.
    pub fn tick_auto_dispatch(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        // Build loop: run pending verify checks and build transitions even when
        // auto-dispatch or away mode is off. Control throttles and allows one
        // background step at a time.
        let _ = self.control.build_step_in_background();
        if !self.settings.auto_dispatch {
            return false;
        }
        let active = self.brain_away || self.night_on;
        if !active {
            return false;
        }
        if self.settings.a2a_auto_import {
            let _ = self.control.a2a_import_in_background();
        }
        let all_tasks = crate::autopilot::list(None, None);
        let blocked_builds: Vec<String> = crate::build::list(None)
            .into_iter()
            .filter(|b| b.status != "active")
            .map(|b| b.id)
            .collect();
        let pending = all_tasks
            .iter()
            .filter(|t| {
                t.tries < crate::autopilot::MAX_TASK_TRIES
                    && crate::autopilot::is_ready(t, &all_tasks)
                    && (t.build_id.is_empty() || !blocked_builds.contains(&t.build_id))
            })
            .count();
        // AM6 limits: stop before dispatch when the worker or daily cap is
        // reached; the blocker and one-shot toast/log live in autonomy.rs.
        if pending > 0 {
            if self.autonomy_limits_check(now, &all_tasks, cx).is_some() {
                self.auto_dispatch_next_ms = now + 2_000;
                return false;
            }
        } else {
            let _ = self.autonomy_limits_sync(now, &all_tasks);
        }
        // Freebuff needs both acks, an enabled brain, and an idle signed-in
        // account. Non-Freebuff providers only need an enabled, idle slot.
        let idle_fb = if self.settings.brain_enabled && self.freebuff_auto_allowed() {
            self.idle_account_labels().len()
        } else {
            0
        };
        let busy: Vec<String> = all_tasks
            .iter()
            .filter(|t| matches!(t.status.as_str(), "claimed" | "verifying"))
            .map(|t| t.account.clone())
            .collect();
        let provider_ready = crate::worker_queue::pick_auto_worker_for(
            self.settings.workflow_preset,
            &self.settings.provider_slots,
            &busy,
        )
        .is_some();
        let idle = idle_fb + usize::from(provider_ready);
        if !crate::autopilot::auto_dispatch_due(
            now,
            self.auto_dispatch_next_ms,
            pending,
            idle,
            active,
        ) {
            return false;
        }
        let out = self.control.handle_task_dispatch(None);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let task = &out["task"];
            if !task.is_null() {
                // Wait the full gap only after a real dispatch.
                self.auto_dispatch_next_ms = now + AUTO_DISPATCH_GAP_MS;
                let id = task.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                let acct = out.get("account").and_then(|x| x.as_str()).unwrap_or("?");
                let title = task.get("title").and_then(|x| x.as_str()).unwrap_or("");
                self.brain_last_note = format!(
                    "Auto-dispatched {} to {}: {}",
                    id,
                    acct,
                    crate::util::one_line(title, 40)
                );
                bd_log!(info, "brain", "auto-dispatched task {} to {}", id, acct);
                self.toast(
                    format!(
                        "Auto-dispatched {} to {}: {}",
                        id,
                        acct,
                        crate::util::one_line(title, 40)
                    ),
                    pal().lime,
                );
                self.autonomy_note_dispatch(now, cx);
                self.publish_brain_status();
                cx.notify();
                return true;
            }
            self.auto_dispatch_next_ms = now + AUTO_DISPATCH_GAP_MS;
        } else {
            // Short backoff after a skip (busy worker, send error), so a
            // transient failure recovers quickly without a tight loop.
            self.auto_dispatch_next_ms = now + 2_000;
            let err = out
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("dispatch failed");
            bd_log!(info, "brain", "auto-dispatch skipped: {}", err);
        }
        false
    }

    /// Brain dialog: turn auto-dispatch on or off.
    pub fn brain_toggle_auto_dispatch(&mut self, cx: &mut Context<Self>) {
        self.settings.auto_dispatch = !self.settings.auto_dispatch;
        self.save_settings();
        let on = self.settings.auto_dispatch;
        if !on {
            self.autonomy_cap_block.clear();
            self.autonomy_cap_notified.clear();
        }
        let msg = if on {
            "Auto-dispatch ON: away and night mode send tasks to idle accounts"
        } else {
            "Auto-dispatch OFF"
        };
        self.brain_last_note = msg.into();
        bd_log!(
            info,
            "brain",
            "auto-dispatch {}",
            if on { "on" } else { "off" }
        );
        self.toast(msg, if on { pal().lime } else { pal().muted });
        self.publish_brain_status();
        cx.notify();
    }

    /// Counters used to wake a sleeping brain when new work arrives:
    /// (pending tasks, unread mail for the brain account, bus head seq, task +
    /// build revision).
    pub(super) fn brain_work_snapshot(&self) -> (usize, usize, u64, u64) {
        let account = self.brain_account_index();
        let tasks = crate::autopilot::list(Some("pending"), None).len();
        let mail = crate::mail::unread_counts()
            .get(account)
            .copied()
            .unwrap_or(0);
        let bus = crate::bus::head_seq();
        let rev = crate::autopilot::revision() ^ crate::build::revision().rotate_left(17);
        (tasks, mail, bus, rev)
    }

    /// Pause away ticks (also called by the brain itself).
    pub fn brain_idle(&mut self, cx: &mut Context<Self>) {
        if !self.settings.brain_enabled {
            return;
        }
        let (tasks, mail, bus, rev) = self.brain_work_snapshot();
        self.brain_seen_tasks = tasks;
        self.brain_seen_mail = mail;
        self.brain_seen_rev = rev;
        self.brain_seen_bus = bus;
        self.brain_sleeping = true;
        self.brain_pending
            .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
        if self.night_on {
            self.night_wake_at = now_ms() + crate::night::NIGHT_RECHECK_MS;
            self.brain_last_note = "Brain idle: night mode checks again later".into();
        } else {
            self.brain_last_note = "Brain idle: away ticks paused until woken".into();
        }
        bd_log!(info, "brain", "sleeping (idle)");
        self.publish_brain_status();
        cx.notify();
    }

    /// Wake the brain and allow away ticks again.
    pub fn brain_wake(&mut self, cx: &mut Context<Self>) {
        if !self.settings.brain_enabled {
            return;
        }
        let was = self.brain_sleeping;
        self.brain_sleeping = false;
        if self.brain_away {
            self.brain_next_tick_ms = now_ms() + 500;
        }
        if was {
            self.brain_last_note = "Brain awake".into();
            bd_log!(info, "brain", "woken");
        }
        self.publish_brain_status();
        cx.notify();
    }

    /// Brain dialog: wake a sleeping brain now.
    pub fn brain_wake_now(&mut self, cx: &mut Context<Self>) {
        if !self.settings.brain_enabled {
            self.toast("Brain is off.", pal().muted);
            return;
        }
        self.brain_sleeping = false;
        if self.brain_away {
            self.brain_next_tick_ms = now_ms() + 500;
        }
        self.brain_last_note = "Brain awake".into();
        bd_log!(info, "brain", "woken from the brain dialog");
        self.publish_brain_status();
        self.toast("Brain awake.", pal().lime);
        cx.notify();
    }

    /// Brain dialog: claim the next pending task and send it to the best idle
    /// signed-in account.
    pub fn brain_dispatch_next(&mut self, cx: &mut Context<Self>) {
        // AM6 limits: manual DISPATCH NEXT and RUN NOW follow the same
        // parallel-worker and daily dispatch caps as automatic dispatch.
        let now = now_ms();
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
                    && t.tries < crate::autopilot::MAX_TASK_TRIES
                    && crate::autopilot::is_ready(t, &tasks)
                    && (t.build_id.is_empty() || !blocked_builds.contains(&t.build_id))
            })
            .count();
        if pending_ready > 0 {
            if self.autonomy_limits_check(now, &tasks, cx).is_some() {
                self.publish_brain_status();
                cx.notify();
                return;
            }
        } else {
            let _ = self.autonomy_limits_sync(now, &tasks);
        }
        let out = self.control.handle_task_dispatch(None);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let task = &out["task"];
            if task.is_null() {
                self.toast("No pending tasks.", pal().muted);
            } else {
                let id = task.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                let acct = out.get("account").and_then(|x| x.as_str()).unwrap_or("?");
                let title = task.get("title").and_then(|x| x.as_str()).unwrap_or("");
                self.toast(
                    format!(
                        "Dispatched {} to {}: {}",
                        id,
                        acct,
                        crate::util::one_line(title, 40)
                    ),
                    pal().lime,
                );
                self.autonomy_note_dispatch(now, cx);
            }
        } else {
            let err = out
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("dispatch failed");
            self.toast(format!("Task dispatch: {}", err), pal().amber);
        }
        self.publish_brain_status();
        cx.notify();
    }
}
