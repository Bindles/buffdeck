//! Prompt queue delivery, persistence, recovery, commands and editor actions.

use super::*;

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

    // ------------------------------------------------------------------ prompt queue (opt-in)

    pub(super) fn queue_path() -> std::path::PathBuf {
        config::buffdeck_home().join(crate::queue::QUEUE_FILE)
    }

    pub(super) fn queue_recovery_path() -> std::path::PathBuf {
        config::buffdeck_home().join(crate::queue::RECOVERY_FILE)
    }

    pub fn save_queues(&self) {
        let queues = sanitized_queues(&self.prompt_queues, &self.incognito_tabs);
        if let Err(e) = crate::queue::save(&Self::queue_path(), &queues) {
            bd_log!(error, "queue", "could not save prompt queues: {}", e);
        }
        self.publish_queue_status();
    }

    pub fn save_queue_recovery(&self) {
        if let Err(e) =
            crate::queue::save_recovery(&Self::queue_recovery_path(), &self.queue_recovery)
        {
            bd_log!(error, "queue", "could not save prompt recovery list: {}", e);
        }
    }

    /// Keep prompts that leave a queue without being sent, newest first.
    pub fn archive_queue_removed(
        &mut self,
        tab: usize,
        removed: Vec<crate::queue::QueuedPrompt>,
        reason: &str,
    ) {
        if removed.is_empty() {
            return;
        }
        let n = removed.len();
        let now = now_ms();
        let batch = self.next_recovery_batch.max(1);
        self.next_recovery_batch = batch.saturating_add(1);
        let name = self.tab_name(tab);
        let entries = crate::queue::recovery_entries(&removed, &name, reason, now, batch);
        // Insert in reverse so one batch stays in original queue order at the top.
        for entry in entries.into_iter().rev() {
            self.queue_recovery.insert(0, entry);
        }
        self.queue_recovery
            .truncate(crate::queue::MAX_RECOVERY_ITEMS);
        self.save_queue_recovery();
        bd_log!(
            info,
            "queue",
            "saved {} removed prompt(s) from {} for recovery ({})",
            n,
            name,
            reason
        );
    }

    /// Put one saved removed prompt back at the end of the active tab's queue.
    pub fn queue_recovery_restore(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.queue_recovery.get(index).cloned() else {
            return;
        };
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if let Some(err) = incognito_queue_error(self.is_incognito(tab)) {
            self.toast(err, pal().amber);
            cx.notify();
            return;
        }
        match self.prompt_queues[tab].add(&entry.text) {
            Ok(id) => {
                self.queue_recovery.remove(index);
                self.save_queue_recovery();
                self.save_queues();
                self.queue_ui.clear_armed = false;
                let name = self.tab_name(tab);
                let note = if self.settings.queue_enabled {
                    format!("Restored prompt #{} to {}.", id, name)
                } else {
                    format!(
                        "Restored prompt #{} to {} (held until the queue is on).",
                        id, name
                    )
                };
                self.toast(note, pal().cyan);
            }
            Err(e) => self.toast(e, pal().rose),
        }
        cx.notify();
    }

    /// Put every prompt from the newest removal back into the active tab's queue.
    pub fn queue_recovery_restore_latest(&mut self, cx: &mut Context<Self>) {
        let Some(batch) = self.queue_recovery.first().map(|e| e.batch) else {
            return;
        };
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if let Some(err) = incognito_queue_error(self.is_incognito(tab)) {
            self.toast(err, pal().amber);
            cx.notify();
            return;
        }
        let indices: Vec<usize> = self
            .queue_recovery
            .iter()
            .enumerate()
            .filter(|(_, e)| e.batch == batch)
            .map(|(i, _)| i)
            .collect();
        let mut restored = 0usize;
        let mut remove_idx: Vec<usize> = Vec::new();
        let mut err: Option<String> = None;
        for i in indices {
            let text = self.queue_recovery[i].text.clone();
            match self.prompt_queues[tab].add(&text) {
                Ok(_) => {
                    remove_idx.push(i);
                    restored += 1;
                }
                Err(e) => {
                    err = Some(e);
                    break;
                }
            }
        }
        for i in remove_idx.into_iter().rev() {
            self.queue_recovery.remove(i);
        }
        if restored > 0 {
            self.queue_ui.clear_armed = false;
            self.save_queue_recovery();
            self.save_queues();
            let name = self.tab_name(tab);
            let held = if self.settings.queue_enabled {
                ""
            } else {
                " Queue is off, so they wait."
            };
            match err {
                Some(e) => self.toast(
                    format!("Restored {} prompt(s) to {}. {}{}", restored, name, e, held),
                    pal().amber,
                ),
                None => self.toast(
                    format!("Restored {} lost prompt(s) to {}.{}", restored, name, held),
                    pal().cyan,
                ),
            }
        } else if let Some(e) = err {
            self.toast(e, pal().rose);
        }
        cx.notify();
    }

    /// Forget the saved removed-prompt list.
    pub fn queue_recovery_dismiss(&mut self, cx: &mut Context<Self>) {
        if self.queue_recovery.is_empty() {
            return;
        }
        let n = self.queue_recovery.len();
        self.queue_recovery.clear();
        self.save_queue_recovery();
        self.toast(
            format!("Cleared {} saved prompt(s) from recovery.", n),
            pal().muted,
        );
        cx.notify();
    }

    /// Publish the queue snapshot for `buffdeck-msg queue list` and the brain.
    /// Incognito tabs are marked and never publish queue items.
    pub fn publish_queue_status(&self) {
        let tabs: Vec<serde_json::Value> = (0..MAX_CHAT_TABS)
            .map(|tab| {
                let q = &self.prompt_queues[tab];
                let incognito = self.incognito_tabs.is_set(tab);
                let live = self.live.get(tab).and_then(|l| l.as_ref());
                let items: Vec<serde_json::Value> = if incognito {
                    Vec::new()
                } else {
                    q.items
                        .iter()
                        .map(|i| {
                            serde_json::json!({
                                "id": i.id,
                                "text": i.text,
                                "can_undo": i.undo.is_some(),
                            })
                        })
                        .collect()
                };
                serde_json::json!({
                    "tab": tab,
                    "account": tab_account(tab) + 1,
                    "name": self.tab_name(tab),
                    "paused": if incognito { false } else { q.paused },
                    "inflight": if incognito { false } else { q.inflight.is_some() },
                    "alive": live.map(|l| l.session.alive()).unwrap_or(false),
                    "working": live.map(|l| l.working && l.session.alive()).unwrap_or(false),
                    "items": items,
                    "incognito": incognito,
                })
            })
            .collect();
        let total: usize = (0..MAX_CHAT_TABS)
            .filter(|tab| !self.incognito_tabs.is_set(*tab))
            .map(|tab| self.prompt_queues[tab].items.len())
            .sum();
        self.control.set_queue_status(serde_json::json!({
            "enabled": self.settings.queue_enabled,
            "active_tab": self.active_tab_idx(),
            "total": total,
            "tabs": tabs,
        }));
    }

    /// Apply `buffdeck-msg queue ...` commands on the UI thread.
    pub fn handle_queue_commands(&mut self, cx: &mut Context<Self>) {
        let cmds = self.control.take_queue_commands();
        if cmds.is_empty() {
            return;
        }
        let mut changed = false;
        for cmd in cmds {
            let action = cmd
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if action == "enable" {
                let on = cmd.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
                self.queue_enable(on, cx);
                continue;
            }
            let tab = cmd
                .get("tab")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize)
                .unwrap_or_else(|| self.active_tab_idx())
                .min(MAX_CHAT_TABS - 1);
            if self.is_incognito(tab)
                && matches!(
                    action.as_str(),
                    "add"
                        | "assist"
                        | "ai"
                        | "edit"
                        | "fix"
                        | "undo"
                        | "move"
                        | "delete"
                        | "clear"
                        | "pause"
                )
            {
                if let Some(err) = incognito_queue_error(true) {
                    self.toast(err, pal().amber);
                }
                continue;
            }
            match action.as_str() {
                "assist" | "ai" => {
                    let text = cmd.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    self.prompt_assist_for(tab, text, cx);
                }
                "add" => {
                    let text = cmd.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    match self.prompt_queues[tab].add(text) {
                        Ok(id) => {
                            bd_log!(
                                info,
                                "queue",
                                "added prompt #{} to {} (cli)",
                                id,
                                self.tab_name(tab)
                            );
                            changed = true;
                        }
                        Err(e) => {
                            self.toast(e, pal().rose);
                        }
                    }
                }
                "edit" => {
                    let id = cmd.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                    let text = cmd.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    if self.prompt_queues[tab]
                        .edit_with_undo(id, text, None)
                        .is_ok()
                    {
                        if self.queue_ui.edit == Some((tab, id)) {
                            self.queue_sync_editor_from_item(tab);
                        }
                        changed = true;
                    } else {
                        self.toast(
                            format!(
                                "Could not edit queued prompt #{} (missing or empty text).",
                                id
                            ),
                            pal().rose,
                        );
                    }
                }
                "fix" => {
                    let target = cmd.get("id").and_then(|v| v.as_u64());
                    let before = self.queue_editor_snapshot(tab);
                    let n = match target {
                        Some(id) => self.prompt_queues[tab].fix_item(id).unwrap_or(0),
                        None => self.prompt_queues[tab].fix_all(),
                    };
                    if n > 0 {
                        self.queue_editor_refresh_if_changed(tab, before);
                        changed = true;
                    }
                }
                "undo" => {
                    let target = cmd.get("id").and_then(|v| v.as_u64());
                    let before = self.queue_editor_snapshot(tab);
                    let n = match target {
                        Some(id) => usize::from(self.prompt_queues[tab].undo_item(id)),
                        None => self.prompt_queues[tab].undo_all(),
                    };
                    if n > 0 {
                        self.queue_editor_refresh_if_changed(tab, before);
                        changed = true;
                    }
                }
                "move" => {
                    let id = cmd.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                    let moved = if let Some(to) = cmd.get("to").and_then(|v| v.as_u64()) {
                        self.prompt_queues[tab].move_to(id, to as usize)
                    } else {
                        let by = cmd.get("by").and_then(|v| v.as_i64()).unwrap_or(0);
                        self.prompt_queues[tab].move_by(id, by as isize)
                    };
                    if moved {
                        changed = true;
                    }
                }
                "delete" => {
                    let id = cmd.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                    let removed = self.prompt_queues[tab].get(id).cloned();
                    if self.prompt_queues[tab].remove(id) {
                        if let Some(item) = removed {
                            self.archive_queue_removed(tab, vec![item], "deleted");
                        }
                        if self.queue_ui.edit == Some((tab, id)) {
                            self.queue_ui.edit = None;
                            self.queue_ui.edit_undo = None;
                            self.clear_input("queue");
                        }
                        changed = true;
                    }
                }
                "clear" => {
                    let dropped = self.prompt_queues[tab].clear();
                    if !dropped.is_empty() {
                        self.archive_queue_removed(tab, dropped, "cleared");
                        if self.queue_ui.edit.is_some_and(|(t, _)| t == tab) {
                            self.queue_ui.edit = None;
                            self.queue_ui.edit_undo = None;
                            self.clear_input("queue");
                        }
                        changed = true;
                    }
                }
                "pause" => {
                    let on = cmd.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
                    if self.prompt_queues[tab].paused != on {
                        self.prompt_queues[tab].paused = on;
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        if changed {
            self.queue_ui.clear_armed = false;
            self.save_queues();
        }
        self.publish_queue_status();
        cx.notify();
    }

    /// Show the queue panel and switch it on/off. Off keeps normal terminal typing.
    pub fn queue_enable(&mut self, on: bool, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let waiting: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        self.settings.queue_enabled = on;
        self.queue_ui.clear_armed = false;
        if on {
            self.settings.layout.right_open = true;
            self.settings.layout.hidden_panels.retain(|p| p != "queue");
            self.settings.layout.collapsed.retain(|c| c != "queue");
        } else {
            let was_editing = self.queue_ui.edit.is_some();
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.queue_ui.composer_undo = None;
            if was_editing {
                self.clear_input("queue");
            }
        }
        self.save_settings();
        self.publish_queue_status();
        if on {
            self.toast(
                "Prompt queue on. Prompts wait for each current turn to finish; the terminal still works as usual.",
                pal().cyan,
            );
        } else if waiting > 0 {
            self.toast(
                format!(
                    "Prompt queue off. {} queued prompt(s) are held until you turn it on.",
                    waiting
                ),
                pal().amber,
            );
        } else {
            self.toast(
                "Prompt queue off. Normal terminal typing is back.",
                pal().muted,
            );
        }
        cx.notify();
    }

    /// Restore the queue panel to view (used by edit/action clicks).
    pub fn show_queue_panel(&mut self) {
        self.settings.layout.right_open = true;
        self.settings.layout.hidden_panels.retain(|p| p != "queue");
        self.settings.layout.collapsed.retain(|c| c != "queue");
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

    pub fn queue_toggle(&mut self, cx: &mut Context<Self>) {
        let on = !self.settings.queue_enabled;
        self.queue_enable(on, cx);
    }

    pub fn queue_toggle_pause(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let paused = self.prompt_queues[tab].toggle_paused();
        self.queue_ui.clear_armed = false;
        self.save_queues();
        if paused {
            let n = self.prompt_queues[tab].items.len();
            self.toast(
                format!(
                    "Queue on hold{}. Add prompts now; RESUME sends them one at a time.",
                    if n > 0 {
                        format!(" · {} waiting", n)
                    } else {
                        String::new()
                    }
                ),
                pal().amber,
            );
        } else {
            self.toast(
                "Queue resumed. The next prompt runs after the current turn ends.",
                pal().cyan,
            );
        }
        cx.notify();
    }

    /// Queue panel AI ASSIST: hand the composer draft to the brain account,
    /// which shapes it into concrete queued prompts for the active tab.
    pub fn queue_assist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if let Some(err) = incognito_queue_error(self.is_incognito(tab)) {
            self.toast(err, pal().amber);
            cx.notify();
            return;
        }
        if !self.settings.queue_enabled {
            self.toast(
                "Turn on the prompt queue first (ENABLE QUEUE in the panel).",
                pal().amber,
            );
            cx.notify();
            return;
        }
        if self.queue_ui.edit.is_some() {
            self.toast(
                "Save or cancel the edit before using AI ASSIST.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let text = self.input_text("queue").trim().to_string();
        if self.prompt_assist_for(tab, &text, cx) {
            self.clear_input("queue");
            self.queue_ui.composer_undo = None;
            self.queue_ui.clear_armed = false;
            self.focus_input("queue", window, cx);
        }
    }

    pub fn queue_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if let Some(err) = incognito_queue_error(self.is_incognito(tab)) {
            self.toast(err, pal().amber);
            cx.notify();
            return;
        }
        if !self.settings.queue_enabled {
            self.toast(
                "Turn on the prompt queue first (ENABLE QUEUE in the panel).",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let text = self.input_text("queue").trim().to_string();
        // Editing an earlier row keeps its place in the queue.
        if let Some((_, id)) = self.queue_ui.edit {
            let undo = self.queue_ui.edit_undo.clone();
            match self.prompt_queues[tab].edit_with_undo(id, &text, undo) {
                Ok(()) => {
                    self.clear_input("queue");
                    self.queue_ui.edit = None;
                    self.queue_ui.edit_undo = None;
                    self.queue_ui.composer_undo = None;
                    self.queue_ui.clear_armed = false;
                    self.save_queues();
                    self.toast(format!("Updated queued prompt #{}.", id), pal().cyan);
                    self.focus_input("queue", window, cx);
                }
                Err(e) => {
                    self.toast(e, pal().rose);
                }
            }
            cx.notify();
            return;
        }
        match self.prompt_queues[tab].add(&text) {
            Ok(id) => {
                self.clear_input("queue");
                self.queue_ui.composer_undo = None;
                self.queue_ui.clear_armed = false;
                let n = self.prompt_queues[tab].items.len();
                let paused = self.prompt_queues[tab].paused;
                let working = self
                    .live
                    .get(tab)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.working && l.session.alive());
                let note = if paused {
                    format!("Queued prompt #{} · {} waiting · queue is on hold.", id, n)
                } else if working {
                    format!(
                        "Queued prompt #{} · {} waiting · sends after this turn ends.",
                        id, n
                    )
                } else {
                    format!("Queued prompt #{} · {} waiting.", id, n)
                };
                self.save_queues();
                self.toast(note, pal().cyan);
                self.focus_input("queue", window, cx);
            }
            Err(e) => {
                self.toast(e, pal().rose);
            }
        }
        cx.notify();
    }

    pub fn queue_edit(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let Some(item) = self.prompt_queues[tab].get(id) else {
            self.toast("That queued prompt already left the queue.", pal().amber);
            cx.notify();
            return;
        };
        let text = item.text.clone();
        let undo = item.undo.clone();
        self.queue_ui.edit = Some((tab, id));
        self.queue_ui.edit_undo = undo;
        self.queue_ui.composer_undo = None;
        self.queue_ui.clear_armed = false;
        self.show_queue_panel();
        self.set_input_text("queue", text);
        self.focus_input("queue", window, cx);
        cx.notify();
    }

    pub fn queue_cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.queue_ui.edit = None;
        self.queue_ui.edit_undo = None;
        self.clear_input("queue");
        self.focus_input("queue", window, cx);
        cx.notify();
    }

    pub fn queue_fix_composer(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let text = self.input_text("queue").to_string();
        if text.trim().is_empty() {
            self.toast("Type a prompt to fix first.", pal().amber);
            cx.notify();
            return;
        }
        let fix = crate::spellfix::fix(&text);
        if fix.changes == 0 {
            self.toast("No spelling issues found.", pal().muted);
            cx.notify();
            return;
        }
        if self.queue_ui.edit.is_some() {
            self.queue_ui.edit_undo = Some(text);
        } else {
            self.queue_ui.composer_undo = Some(text);
        }
        self.set_input_text("queue", fix.text);
        self.toast(
            format!(
                "Fixed {} spelling issue{} locally. UNDO restores the exact text — no API use.",
                fix.changes,
                if fix.changes == 1 { "" } else { "s" }
            ),
            pal().cyan,
        );
        cx.notify();
    }

    pub fn queue_undo_composer(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let snap = if self.queue_ui.edit.is_some() {
            self.queue_ui.edit_undo.take()
        } else {
            self.queue_ui.composer_undo.take()
        };
        match snap {
            Some(prev) => {
                self.set_input_text("queue", prev);
                self.toast(
                    "Restored the exact earlier text (free local undo).",
                    pal().cyan,
                );
            }
            None => {
                self.toast("Nothing to undo in the prompt box.", pal().muted);
            }
        }
        cx.notify();
    }

    pub fn queue_fix_item(&mut self, id: u64, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let before = self.queue_editor_snapshot(tab);
        match self.prompt_queues[tab].fix_item(id) {
            Some(n) => {
                self.queue_editor_refresh_if_changed(tab, before);
                self.queue_ui.clear_armed = false;
                self.save_queues();
                self.toast(
                    format!(
                        "Fixed {} spelling issue{} in queued prompt #{}. UNDO is free.",
                        n,
                        if n == 1 { "" } else { "s" },
                        id
                    ),
                    pal().cyan,
                );
            }
            None => {
                self.toast(
                    format!("No spelling issues found in queued prompt #{}.", id),
                    pal().muted,
                );
            }
        }
        cx.notify();
    }

    pub fn queue_undo_item(&mut self, id: u64, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let before = self.queue_editor_snapshot(tab);
        if self.prompt_queues[tab].undo_item(id) {
            self.queue_editor_refresh_if_changed(tab, before);
            self.queue_ui.clear_armed = false;
            self.save_queues();
            self.toast(
                format!(
                    "Restored the exact earlier text of prompt #{} (free undo).",
                    id
                ),
                pal().cyan,
            );
        } else {
            self.toast("No spelling fix to undo for that prompt.", pal().muted);
        }
        cx.notify();
    }

    pub fn queue_fix_all(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let before = self.queue_editor_snapshot(tab);
        let n = self.prompt_queues[tab].fix_all();
        if n == 0 {
            self.toast("No spelling issues found in queued prompts.", pal().muted);
            cx.notify();
            return;
        }
        self.queue_editor_refresh_if_changed(tab, before);
        self.queue_ui.clear_armed = false;
        self.save_queues();
        self.toast(
            format!(
                "Fixed {} spelling issue{} in queued prompts. Each row keeps its own free UNDO.",
                n,
                if n == 1 { "" } else { "s" }
            ),
            pal().cyan,
        );
        cx.notify();
    }

    pub fn queue_move(&mut self, id: u64, delta: isize, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if self.prompt_queues[tab].move_by(id, delta) {
            self.queue_ui.clear_armed = false;
            self.save_queues();
            cx.notify();
        }
    }

    pub fn queue_delete(&mut self, id: u64, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let removed = self.prompt_queues[tab].get(id).cloned();
        if self.prompt_queues[tab].remove(id) {
            if let Some(item) = removed {
                self.archive_queue_removed(tab, vec![item], "deleted");
            }
            if self
                .queue_ui
                .edit
                .is_some_and(|(t, eid)| t == tab && eid == id)
            {
                self.queue_ui.edit = None;
                self.queue_ui.edit_undo = None;
                self.clear_input("queue");
            }
            self.queue_ui.clear_armed = false;
            self.save_queues();
            self.toast(
                format!("Deleted queued prompt #{} (saved in RECENTLY REMOVED).", id),
                pal().amber,
            );
            cx.notify();
        }
    }

    pub fn queue_clear_click(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if !self.queue_ui.clear_armed {
            self.queue_ui.clear_armed = true;
            self.toast(
                "Click CLEAR again to delete all queued prompts in this tab.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.queue_ui.clear_armed = false;
        let dropped = self.prompt_queues[tab].clear();
        if dropped.is_empty() {
            cx.notify();
            return;
        }
        let n = dropped.len();
        self.archive_queue_removed(tab, dropped, "cleared");
        if self.queue_ui.edit.is_some_and(|(t, _)| t == tab) {
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.clear_input("queue");
        }
        self.save_queues();
        self.toast(
            format!(
                "Cleared {} queued prompt{} in this tab. RESTORE is in RECENTLY REMOVED.",
                n,
                if n == 1 { "" } else { "s" }
            ),
            pal().amber,
        );
        cx.notify();
    }
}
