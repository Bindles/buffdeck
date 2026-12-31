//! Brain tick: away ticks, adaptive gaps, prompt delivery and status publish.

use super::*;

impl AppView {
    /// Tick work for the brain: away ticks and prompt delivery. Cheap when the
    /// brain is off (a few bool checks and a small status publish).
    /// Merged board state for adaptive gaps: local tasks plus cached remote
    /// tasks from paired PCs, so the gap matches what the board shows.
    pub(super) fn brain_board_tick_state(&self) -> BrainTickState {
        let local = crate::autopilot::list(None, None);
        let remote = crate::autonomy::remote_tasks();
        board_tick_state_merged(&local, &remote)
    }

    /// AM-B3: adapt the away-tick gap to board activity (quiet 4x, verifying
    /// half, active base). The quota guard and wake paths are unchanged.
    pub(super) fn brain_adaptive_gap(&self, base_ms: i64) -> i64 {
        adaptive_interval_ms(base_ms, self.brain_board_tick_state())
    }

    pub fn tick_brain(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        if !self.brain_away {
            self.brain_quota_hits = 0;
        }
        if !self.settings.brain_enabled {
            // With no brain account, away mode can still run enabled
            // non-Freebuff worker auto-dispatch. Without that, clear it.
            let workers_away =
                self.brain_away && self.settings.auto_dispatch && self.provider_auto_available();
            if !workers_away {
                if self.brain_away || self.brain_sleeping || !self.brain_pending.is_empty() {
                    self.brain_away = false;
                    self.brain_sleeping = false;
                    self.brain_pending.clear();
                    changed = true;
                }
                if self.autonomy_on {
                    self.autonomy_mark_off("Brain turned off");
                    changed = true;
                }
            } else if self.brain_sleeping || !self.brain_pending.is_empty() {
                self.brain_sleeping = false;
                self.brain_pending.clear();
                changed = true;
            }
            return self.finish_brain_tick(now, changed, cx);
        }
        if !self.freebuff_auto_allowed() {
            // Freebuff automation is off: never start or type into the brain
            // chat. Keep workers-only away alive when a provider is enabled.
            let workers_away =
                self.brain_away && self.settings.auto_dispatch && self.provider_auto_available();
            if !workers_away {
                if self.brain_away || self.brain_sleeping || !self.brain_pending.is_empty() {
                    self.brain_away = false;
                    self.brain_sleeping = false;
                    self.brain_pending.clear();
                    changed = true;
                }
                if self.autonomy_on {
                    self.autonomy_mark_off("Freebuff automation is off");
                    changed = true;
                }
            } else if self.brain_sleeping || !self.brain_pending.is_empty() {
                self.brain_sleeping = false;
                self.brain_pending.clear();
                changed = true;
            }
            return self.finish_brain_tick(now, changed, cx);
        }
        let account = self.brain_account_index();
        let tab = brain_tab_for(account);
        let interval = interval_ms(&self.settings);
        let tab_alive = self
            .live
            .get(tab)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.session.alive());
        let tab_has_session = self.sessions.get(tab).and_then(|s| s.as_ref()).is_some();

        // Quota guard: when the brain screen shows a quota or rate-limit error
        // on two ticks in a row, stop away and night ticks instead of retrying
        // in a loop. A user instruction still wakes the brain.
        if self.brain_away && tab_alive {
            let quota = self
                .live
                .get(tab)
                .and_then(|l| l.as_ref())
                .map(|l| l.snapshot.text.as_str())
                .and_then(quota_error_in);
            if let Some(reason) = quota {
                // Keep task dispatch off this account while the quota cools down.
                let slot = self.brain_account_index();
                self.control
                    .set_quota_paused(slot, now_ms() + crate::control::QUOTA_PAUSE_MS);
                self.brain_quota_hits += 1;
                if self.brain_quota_hits >= 2 {
                    // First try another signed-in account; stop only when none
                    // is left (or the failover budget is used). After a
                    // failover the brain tab changed, so stop this tick instead
                    // of delivering to the old, quota-limited tab.
                    if self.brain_failover(reason, cx) {
                        return self.finish_brain_tick(now, true, cx);
                    } else {
                        self.brain_away = false;
                        self.brain_sleeping = false;
                        self.brain_auto_started = false;
                        self.brain_next_tick_ms = 0;
                        self.brain_pending
                            .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
                        self.brain_last_note = format!("Brain paused: {} (quota guard)", reason);
                        bd_log!(info, "brain", "paused away/night ticks: {}", reason);
                        self.toast(
                            format!("Brain paused: {}. Away mode is off.", reason),
                            pal().amber,
                        );
                        if self.night_on {
                            self.night_stop("quota guard", cx);
                        }
                        changed = true;
                    }
                }
            } else {
                self.brain_quota_hits = 0;
            }
        }

        // Auto-wake: a sleeping brain wakes when new work arrives (a pending
        // task, unread mail for its account, or a new bus message).
        if self.brain_away && self.brain_sleeping {
            let (tasks, mail, bus, rev) = self.brain_work_snapshot();
            if let Some(reason) = wake_reason(
                tasks,
                mail,
                bus,
                self.brain_seen_tasks,
                self.brain_seen_mail,
                self.brain_seen_bus,
                rev,
                self.brain_seen_rev,
            ) {
                self.brain_sleeping = false;
                self.brain_next_tick_ms = now + 500;
                self.brain_last_note = format!("Brain woken: {}", reason);
                bd_log!(info, "brain", "woken by {}", reason);
                changed = true;
            }
        }

        // AM-B3: new active work pulls a long quiet gap forward to the active
        // or verifying gap, so a queued task is not left waiting hours.
        if self.brain_away && !self.brain_sleeping && self.brain_pending.is_empty() {
            let state = self.brain_board_tick_state();
            if state != BrainTickState::Quiet {
                let gap = adaptive_interval_ms(interval, state);
                let target = now + gap;
                if self.brain_next_tick_ms > target {
                    self.brain_next_tick_ms = target;
                    bd_log!(
                        info,
                        "brain",
                        "tick gap shortened to {} ms ({})",
                        gap,
                        state.key()
                    );
                    changed = true;
                }
            }
        }

        // A brain chat that ends while away turns away mode off (no restart
        // loop), except in night mode: there BuffDeck restarts it a few times
        // so one crash does not stop the whole night.
        if self.brain_away && !tab_alive && self.brain_auto_started && tab_has_session {
            if self.night_on && self.night_restarts < crate::night::NIGHT_MAX_RESTARTS {
                self.night_restarts += 1;
                let n = self.night_restarts;
                self.brain_clear_dead_tab(tab, cx);
                self.brain_auto_started = false;
                self.brain_sleeping = false;
                self.brain_ticks = 0;
                self.brain_quota_hits = 0;
                self.brain_pending
                    .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
                self.brain_last_note = format!(
                    "Night mode: restarting the brain chat ({}/{})",
                    n,
                    crate::night::NIGHT_MAX_RESTARTS
                );
                bd_log!(
                    info,
                    "brain",
                    "night mode: brain chat ended; restart {}/{}",
                    n,
                    crate::night::NIGHT_MAX_RESTARTS
                );
                changed = true;
            } else {
                self.brain_away = false;
                self.brain_sleeping = false;
                self.brain_auto_started = false;
                self.brain_next_tick_ms = 0;
                self.brain_pending
                    .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
                self.brain_last_note = "Brain chat ended; away mode off".into();
                bd_log!(info, "brain", "away mode off: brain chat ended");
                if self.night_on {
                    self.night_stop("brain chat ended", cx);
                }
                changed = true;
            }
        }

        // Away mode: start (or restart a dead) brain chat quietly once per away
        // session. Never while the brain is sleeping.
        if self.brain_away && !self.brain_sleeping && !tab_alive && !self.brain_auto_started {
            let office = ensure_office();
            let office_s = office.to_string_lossy().to_string();
            if config::cli_installed() {
                if tab_has_session {
                    self.brain_clear_dead_tab(tab, cx);
                }
                self.brain_auto_started = true;
                if self.spawn_session_in(tab, None, Some(&office_s), false, None, cx) {
                    self.brain_last_note = "Brain chat started for away mode".into();
                    bd_log!(
                        info,
                        "brain",
                        "started brain chat {} for away mode",
                        self.tab_name(tab)
                    );
                    changed = true;
                } else {
                    self.brain_last_note = "Could not start the brain chat".into();
                }
            } else {
                self.brain_last_note = "Freebuff CLI not found; cannot start the brain chat".into();
            }
        }

        // Away heartbeat: queue one tick when the brain is alive, idle and ready
        // for a new turn, and no other prompt is waiting.
        if self.brain_away
            && !self.brain_sleeping
            && self.brain_pending.is_empty()
            && now >= self.brain_next_tick_ms
        {
            let office_s = office_dir().to_string_lossy().to_string();
            let ready = self
                .live
                .get(tab)
                .and_then(|l| l.as_ref())
                .is_some_and(|l| {
                    if !l.session.alive() || l.working || l.login_screen {
                        return false;
                    }
                    if !same_folder(&l.cwd, &office_s) {
                        return false;
                    }
                    l.model.is_some()
                        || l.chat_title.is_some()
                        || l.chat.as_ref().map(|c| c.messages > 0).unwrap_or(false)
                });
            if ready {
                self.brain_pending.push_back(BrainQueued {
                    prompt: BrainPrompt::AwayTick,
                    at_ms: now,
                });
                let gap = self.brain_adaptive_gap(interval);
                self.brain_next_tick_ms = now + gap;
                bd_log!(info, "brain", "away tick queued; next gap {} ms", gap);
                // A working brain means the night-restart budget can reset.
                if self.night_on {
                    self.night_restarts = 0;
                }
                changed = true;
            }
        }

        // The tab's own prompt queue has priority over brain prompts. While a
        // queued prompt is in flight, or ready queued prompts have not drained
        // yet, do not type a brain instruction or away tick into the same tab.
        if self.settings.queue_enabled
            && self
                .prompt_queues
                .get(tab)
                .is_some_and(crate::queue::PromptQueue::blocks_brain)
        {
            return self.finish_brain_tick(now, changed, cx);
        }

        // Deliver the oldest queued prompt when the CLI is ready and idle.
        if !self.brain_pending.is_empty() {
            let Some(front) = self.brain_pending.front().cloned() else {
                return self.finish_brain_tick(now, changed, cx);
            };
            let Some(sess) = self.sessions.get(tab).and_then(|s| s.clone()) else {
                if now - front.at_ms > 20_000 {
                    self.brain_pending.pop_front();
                    self.brain_last_note =
                        "Brain prompt dropped: the brain chat did not start".into();
                    bd_log!(info, "brain", "dropped prompt: no brain chat");
                    changed = true;
                }
                return self.finish_brain_tick(now, changed, cx);
            };
            if !sess.alive() {
                if now - sess.started_at > 5000 {
                    self.brain_pending.pop_front();
                    self.brain_last_note = "Brain prompt dropped: the brain chat ended".into();
                    bd_log!(info, "brain", "dropped prompt: brain chat ended");
                    changed = true;
                }
                return self.finish_brain_tick(now, changed, cx);
            }
            let Some(live) = self.live.get(tab).and_then(|l| l.as_ref()) else {
                return self.finish_brain_tick(now, changed, cx);
            };
            if live.working {
                return self.finish_brain_tick(now, changed, cx);
            }
            let office_s = office_dir().to_string_lossy().to_string();
            if !same_folder(&live.cwd, &office_s) {
                // The reserved tab shows another chat: never type into it.
                self.brain_pending.pop_front();
                self.brain_last_note =
                    "Brain prompt dropped: the brain chat tab runs another chat".into();
                bd_log!(info, "brain", "dropped prompt: brain tab has another chat");
                changed = true;
                return self.finish_brain_tick(now, changed, cx);
            }
            let has_ui = live.model.is_some()
                || live.chat_title.is_some()
                || live.chat.as_ref().map(|c| c.messages > 0).unwrap_or(false);
            let phase = crate::control::TabPhase::Live {
                age_ms: now - sess.started_at,
                login_screen: live.login_screen,
                has_ui,
                silent_for_ms: now - live.last_bytes_time,
                since_last_inject_ms: now - live.last_inject_at,
            };
            match crate::control::delivery_action(phase) {
                crate::control::InjectAction::Send => {
                    let ctx = self.brain_context();
                    let tick_no = self.brain_ticks + 1;
                    let text = build_prompt(&front.prompt, &ctx, tick_no);
                    sess.send_text(&text);
                    sess.write_bytes(b"\r");
                    if let Some(l) = self.live.get_mut(tab).and_then(|l| l.as_mut()) {
                        l.last_activity_at = now;
                        l.last_inject_at = now;
                    }
                    self.brain_last_prompt_ms = now;
                    let is_away = matches!(front.prompt, BrainPrompt::AwayTick);
                    if is_away {
                        self.brain_ticks += 1;
                        self.brain_last_note = format!("Away tick #{} sent", self.brain_ticks);
                        bd_log!(
                            info,
                            "brain",
                            "sent away tick #{} to {}",
                            self.brain_ticks,
                            self.tab_name(tab)
                        );
                    } else {
                        // A user instruction always wakes the brain, even if a
                        // stale `brain idle` command landed just after the ask.
                        self.brain_sleeping = false;
                        self.brain_last_note = "Instruction sent to the brain".into();
                        let gap = self.brain_adaptive_gap(interval);
                        self.brain_next_tick_ms = now + gap;
                        bd_log!(
                            info,
                            "brain",
                            "sent user instruction to {}",
                            self.tab_name(tab)
                        );
                    }
                    self.brain_pending.pop_front();
                    changed = true;
                }
                crate::control::InjectAction::Wait => {}
                crate::control::InjectAction::Drop(reason) => {
                    self.brain_pending.pop_front();
                    self.brain_last_note = format!("Brain prompt dropped: {}", reason);
                    bd_log!(info, "brain", "dropped prompt: {}", reason);
                    self.toast(format!("Brain prompt dropped: {}", reason), pal().amber);
                    changed = true;
                }
            }
        }
        self.finish_brain_tick(now, changed, cx)
    }

    /// One status publish per tick at most 4 times a second, plus a redraw
    /// only when something changed.
    pub(super) fn finish_brain_tick(
        &mut self,
        now: i64,
        changed: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        // The status JSON reads the task, build and a2a files behind it. A real
        // change still publishes on this tick. When autonomy is fully off the
        // idle refresh is rare; while active keep it short for the helper.
        let active = self.autonomy_active()
            || self.brain_away
            || self.night_on
            || !self.brain_pending.is_empty();
        let publish_ms: i64 = if active { 5_000 } else { 300_000 };
        if changed || now - self.brain_status_ms >= publish_ms {
            self.publish_brain_status();
            self.brain_status_ms = now;
        }
        if changed {
            cx.notify();
        }
        changed
    }
}
