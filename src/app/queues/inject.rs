//! Prompt queue delivery: queued control injections and opt-in prompt queues.

use super::super::*;

impl AppView {
    /// Type queued agent messages into their target terminals. Messages for tabs that
    /// are still starting stay in the queue until the CLI is ready for input.
    pub fn deliver_injections(&mut self, now: i64) -> bool {
        let injs = self.control.take_injections();
        if injs.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut requeue: Vec<control::Injection> = Vec::new();
        for inj in injs {
            // No automatic or remote prompt may be typed into a Freebuff tab
            // unless the user explicitly enabled Freebuff automation.
            if !self.freebuff_auto_allowed() {
                self.control
                    .drop_injection(&inj, self.freebuff_auto_block_message());
                changed = true;
                continue;
            }
            let slot = inj.slot;
            let target_tab = inj.tab;
            if target_tab.is_none() && slot >= MAX_PROFILES {
                self.control
                    .drop_injection(&inj, "the target slot does not exist");
                continue;
            }
            if target_tab.is_some_and(|t| t >= MAX_CHAT_TABS) {
                self.control
                    .drop_injection(&inj, "the target tab does not exist");
                continue;
            }
            // The delivery decision (settle time, readiness, the 0.5 s gap, and
            // grace times) lives next to the queue in control.rs; the app only
            // describes the tab and applies the returned action.
            // Prefer the account's primary chat. If only an extra chat is live,
            // deliver there so a running account can always take the message.
            let primary_alive = self.sessions[slot].is_some()
                && !self.incognito_tabs.is_set(slot)
                && self
                    .live
                    .get(slot)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.session.alive());
            let tab = match target_tab {
                Some(t) if self.incognito_tabs.is_set(t) => {
                    self.control
                        .drop_injection(&inj, "the target tab is an incognito chat");
                    changed = true;
                    continue;
                }
                Some(t) => Some(t),
                None if primary_alive => Some(slot),
                None => self.account_tab_live_exposed(slot),
            };
            let Some(tab) = tab else {
                // No normal live tab: never type into an incognito chat and do
                // not start one in its place. Wait and drop like a missing tab.
                match control::delivery_action(control::TabPhase::Missing {
                    wait_ms: now - inj.created_at,
                }) {
                    control::InjectAction::Drop(reason) => {
                        self.control.drop_injection(&inj, reason);
                        bd_log!(
                            info,
                            "delivery",
                            "dropped a queued message for a{} ({})",
                            slot + 1,
                            reason
                        );
                    }
                    _ => requeue.push(inj),
                }
                continue;
            };
            let Some(sess) = self.sessions[tab].clone() else {
                // No session yet: the tick loop starts queued tabs. If none starts,
                // the prompt drops after a short wait so the failure is visible.
                match control::delivery_action(control::TabPhase::Missing {
                    wait_ms: now - inj.created_at,
                }) {
                    control::InjectAction::Drop(reason) => {
                        self.control.drop_injection(&inj, reason);
                        bd_log!(
                            info,
                            "delivery",
                            "dropped a queued message for a{} ({})",
                            slot + 1,
                            reason
                        );
                    }
                    _ => requeue.push(inj),
                }
                continue;
            };
            if !sess.alive() {
                // The tab died before the message could be typed; it drops after a short wait.
                match control::delivery_action(control::TabPhase::Dead {
                    age_ms: now - sess.started_at,
                }) {
                    control::InjectAction::Drop(reason) => {
                        self.control.drop_injection(&inj, reason);
                        bd_log!(
                            info,
                            "delivery",
                            "dropped a queued message for a{} ({})",
                            slot + 1,
                            reason
                        );
                    }
                    _ => requeue.push(inj),
                }
                continue;
            }
            let phase = match self.live[tab].as_ref() {
                Some(l) => {
                    // A chat folder can exist before the TUI is ready for input (a
                    // resumed crashed session writes only a log at first), so wait for
                    // real UI: the model or title line, or a chat with messages.
                    let has_ui = l.model.is_some()
                        || l.chat_title.is_some()
                        || l.chat.as_ref().map(|c| c.messages > 0).unwrap_or(false);
                    control::TabPhase::Live {
                        age_ms: now - sess.started_at,
                        login_screen: l.login_screen,
                        has_ui,
                        silent_for_ms: now - l.last_bytes_time,
                        since_last_inject_ms: now - l.last_inject_at,
                    }
                }
                None => control::TabPhase::Unknown,
            };
            match control::delivery_action(phase) {
                control::InjectAction::Send => {}
                control::InjectAction::Wait => {
                    requeue.push(inj);
                    continue;
                }
                control::InjectAction::Drop(reason) => {
                    self.control.drop_injection(&inj, reason);
                    bd_log!(
                        info,
                        "delivery",
                        "dropped a queued message for a{} ({})",
                        slot + 1,
                        reason
                    );
                    continue;
                }
            }
            sess.send_text(&inj.text);
            sess.write_bytes(b"\r");
            bd_log!(
                info,
                "delivery",
                "typed message #{} into a{} ({} ms after the tab started)",
                inj.id,
                slot + 1,
                (now - sess.started_at).max(0)
            );
            if let Some(live) = self.live[tab].as_mut() {
                live.last_activity_at = now;
                live.last_inject_at = now;
            }
            changed = true;
        }
        for inj in requeue.into_iter().rev() {
            self.control.requeue_injection(inj);
        }
        changed
    }

    /// Type queued user prompts one at a time, only after the current turn ends.
    pub fn deliver_prompt_queues(&mut self, now: i64) -> bool {
        if !self.settings.queue_enabled {
            return false;
        }
        // Prompt queues type into Freebuff terminals automatically. Hold them
        // unless Freebuff automation is explicitly enabled.
        if !self.freebuff_auto_allowed() {
            return false;
        }
        let editing = self.queue_ui.edit;
        let mut changed = false;
        for tab in 0..MAX_CHAT_TABS {
            if self.incognito_tabs.is_set(tab) {
                // Incognito tabs never use the queue. Clear any stray row a
                // caller added (for example the VISUAL CHAT composer) without
                // saving, typing, or archiving it.
                let name = self.tab_name(tab);
                let q = &mut self.prompt_queues[tab];
                if !q.is_empty() || q.inflight.is_some() || q.paused {
                    let n = q.items.len();
                    q.clear();
                    q.paused = false;
                    q.inflight = None;
                    if n > 0 {
                        bd_log!(
                            info,
                            "queue",
                            "dropped {} prompt(s) from incognito tab {}",
                            n,
                            name
                        );
                    }
                    changed = true;
                }
                continue;
            }
            if self.prompt_queues[tab].is_empty() && self.prompt_queues[tab].inflight.is_none() {
                continue;
            }
            let Some(sess) = self.sessions[tab].clone() else {
                self.prompt_queues[tab].inflight = None;
                continue;
            };
            if !sess.alive() {
                self.prompt_queues[tab].inflight = None;
                continue;
            }
            let Some(live) = self.live[tab].as_ref() else {
                continue;
            };
            // A sign-in screen is never a prompt target. Hold the queue, do not drop it.
            if live.login_screen || live.plain_login {
                continue;
            }
            let working = live.working;
            let phase = control::TabPhase::Live {
                age_ms: now - sess.started_at,
                login_screen: false,
                has_ui: live.model.is_some()
                    || live.chat_title.is_some()
                    || live.chat.as_ref().map(|c| c.messages > 0).unwrap_or(false),
                silent_for_ms: now - live.last_bytes_time,
                since_last_inject_ms: now - live.last_inject_at,
            };
            let q = &mut self.prompt_queues[tab];
            // Always advance the in-flight marker, even while held: a paused
            // queue must notice when the current turn has finished.
            let turn_ready = q.turn_ready(working, now);
            if q.paused || !turn_ready || q.is_empty() {
                continue;
            }
            // Never send the row the user has open for editing; wait for SAVE
            // or CANCEL. Other rows can still move while a later row is edited.
            if editing.is_some_and(|(et, eid)| {
                et == tab && q.items.first().is_some_and(|item| item.id == eid)
            }) {
                continue;
            }
            // `Wait` includes the tab settle time, the UI-ready check, and the
            // 0.5 s gap after another prompt. `Drop` only means this prompt is
            // not ready now; user prompts stay queued until the tab is ready.
            if control::delivery_action(phase) != control::InjectAction::Send {
                continue;
            }
            let Some(item) = q.take_head(now) else {
                continue;
            };
            let left = q.items.len();
            // Persist the popped queue BEFORE typing, so a crash right after
            // typing cannot send the same prompt again on restart.
            self.save_queues();
            // DP7: snapshot the project before the queued prompt is typed.
            self.snapshot_before_send(tab);
            // Wrap at send time with the chat's current mode, so a prompt
            // queued in BUILD still gets the read-only prefix when the chat
            // is in PLAN now (wrap_prompt leaves an existing prefix alone).
            let out = if self.plan_ui.is_plan(tab) {
                crate::plan::wrap_prompt(&item.text)
            } else {
                item.text.clone()
            };
            sess.send_text(&out);
            sess.write_bytes(b"\r");
            if let Some(l) = self.live[tab].as_mut() {
                l.last_activity_at = now;
                l.last_inject_at = now;
            }
            let who = self.tab_name(tab);
            bd_log!(
                info,
                "queue",
                "typed queued prompt #{} into {} ({} waiting)",
                item.id,
                who,
                left
            );
            changed = true;
        }
        changed
    }
}
