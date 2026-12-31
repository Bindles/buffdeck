//! Prompt input boxes, drafts, queue editor sync, input keys and submits.

use super::*;

impl AppView {
    pub fn input_text(&self, id: &str) -> &str {
        self.inputs.get(id).map(|s| s.text.as_str()).unwrap_or("")
    }

    pub fn set_input_text(&mut self, id: &'static str, text: impl Into<String>) {
        if let Some(s) = self.inputs.get_mut(id) {
            s.text = text.into();
        }
        self.autosave_draft(id);
    }

    /// Clear the visible input. Prompt drafts are kept until a send succeeds.
    pub fn clear_input(&mut self, id: &'static str) {
        if let Some(s) = self.inputs.get_mut(id) {
            s.text.clear();
        }
    }

    /// Clear an input after its prompt was accepted or queued successfully.
    pub fn clear_input_sent(&mut self, id: &'static str) {
        self.clear_input(id);
        if is_draft_input(id) {
            self.cancel_pending_draft(id);
            let _ = crate::drafts::clear_draft(id);
        }
    }

    /// Drop a pending draft save for an input that was just cleared on send.
    pub fn cancel_pending_draft(&mut self, id: &'static str) {
        self.draft_pending.retain(|p| *p != id);
        if self.draft_pending.is_empty() {
            self.draft_flush_at = None;
        }
    }

    /// Autosave one prompt/notes input. Saves are coalesced for 250 ms so a
    /// 1000+ word prompt never fsyncs on every keystroke; the tick loop and
    /// shutdown flush pending text, and clear_input_sent removes it first.
    pub fn autosave_draft(&mut self, id: &'static str) {
        if !is_draft_input(id) {
            return;
        }
        if !self.draft_pending.contains(&id) {
            self.draft_pending.push(id);
        }
        self.draft_flush_at =
            Some(std::time::Instant::now() + std::time::Duration::from_millis(250));
    }

    /// Flush pending draft saves. `force` ignores the debounce timer.
    pub fn flush_drafts(&mut self, force: bool) {
        if self.draft_pending.is_empty() {
            self.draft_flush_at = None;
            return;
        }
        if !force
            && self
                .draft_flush_at
                .is_some_and(|t| std::time::Instant::now() < t)
        {
            return;
        }
        let ids: Vec<&'static str> = std::mem::take(&mut self.draft_pending);
        self.draft_flush_at = None;
        let now = now_ms();
        for id in ids {
            let Some(text) = self.inputs.get(id).map(|s| s.text.clone()) else {
                continue;
            };
            let res = if text.is_empty() {
                crate::drafts::clear_draft(id)
            } else {
                crate::drafts::save_draft(id, &text, now)
            };
            if let Err(e) = res {
                if self.draft_last_error != e {
                    self.draft_last_error = e.clone();
                    self.toast(format!("Draft save failed: {}", e), pal().rose);
                }
            } else {
                self.draft_last_error.clear();
            }
        }
    }

    /// Freebuff automatic sends (away, night, queue, auto-dispatch, remote/agent
    /// prompt injection) are OFF unless the fair-use ack and explicit automation
    /// opt-in are both on, and never while 2 Desktop accounts are detected.
    pub fn freebuff_auto_allowed(&self) -> bool {
        self.settings.freebuff_ack
            && self.settings.freebuff_automation_ack
            && crate::account_limits::desktop_signed_in() <= crate::providers::MAX_FREEBUFF_DESKTOP
    }

    /// True when at least one enabled non-Freebuff worker slot can take
    /// automatic away/night tasks. Freebuff slots never count.
    pub fn provider_auto_available(&self) -> bool {
        crate::worker_queue::pick_auto_worker_for(
            self.settings.workflow_preset,
            &self.settings.provider_slots,
            &[],
        )
        .is_some()
    }

    pub fn freebuff_auto_block_message(&self) -> &'static str {
        if crate::account_limits::desktop_signed_in() > crate::providers::MAX_FREEBUFF_DESKTOP {
            crate::providers::TWO_DESKTOP_WARNING
        } else if !self.settings.freebuff_ack || !self.settings.freebuff_automation_ack {
            "Freebuff automatic sends are off. Freebuff is manual-only by default. Use non-Freebuff providers for away/night work, or turn on Freebuff automation in CONFIG → ACCOUNTS only if you accept the ban risk."
        } else {
            ""
        }
    }

    pub fn focus_input(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.inputs.get(id) {
            window.focus(&s.focus, cx);
            self.focused_term = None;
            cx.notify();
        }
    }

    pub fn paste_into_input(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let pasted = cx
            .read_from_clipboard()
            .and_then(|item| item.text().map(|t| t.to_string()));
        if let Some(text) = pasted {
            // Prompt inputs keep newlines (a 1000-word prompt can be many
            // paragraphs). Single-line config inputs stay flat.
            let clean: String = if is_draft_input(id) || id == "codeedit" {
                text.replace("\r\n", "\n").replace('\r', "\n")
            } else {
                text.chars().filter(|c| *c != '\n' && *c != '\r').collect()
            };
            if let Some(s) = self.inputs.get_mut(id) {
                s.text.push_str(&clean);
            }
            if id == "queue" {
                self.queue_draft_edited();
            }
            self.autosave_draft(id);
            cx.notify();
        }
    }

    /// Manual typing or pasting in the queue box invalidates a spelling-fix
    /// undo snapshot, so UNDO can never silently discard the user's edits.
    pub(super) fn queue_draft_edited(&mut self) {
        if self.queue_ui.edit.is_some() {
            self.queue_ui.edit_undo = None;
        } else {
            self.queue_ui.composer_undo = None;
        }
    }

    /// Keep an open queue editor in step when a helper command changes that
    /// tab's rows (fix, undo, edit). If the row is gone, close the editor.
    pub(super) fn queue_sync_editor_from_item(&mut self, tab: usize) {
        let Some((edit_tab, edit_id)) = self.queue_ui.edit else {
            return;
        };
        if edit_tab != tab {
            return;
        }
        let Some(item) = self.prompt_queues[tab].get(edit_id) else {
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.clear_input("queue");
            return;
        };
        let text = item.text.clone();
        let undo = item.undo.clone();
        self.set_input_text("queue", text);
        self.queue_ui.edit_undo = undo;
        self.queue_ui.composer_undo = None;
    }

    /// Point the queue editor at the active tab. Called from the tick and from
    /// every queue action, so a hidden or collapsed panel cannot leave a stale
    /// editor blocking another tab. The first call only records the tab, so a
    /// launch draft placed by a dev hook survives until the user switches.
    pub fn queue_editor_sync_tab(&mut self, tab: usize) {
        if self.queue_ui.tab == Some(tab) {
            return;
        }
        let switched = self.queue_ui.tab.is_some();
        self.queue_ui.tab = Some(tab);
        self.queue_ui.clear_armed = false;
        if switched {
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.queue_ui.composer_undo = None;
            self.clear_input("queue");
        }
    }

    /// Snapshot the row open in the editor before a fix/undo mutation.
    pub(super) fn queue_editor_snapshot(&self, tab: usize) -> Option<QueueEditorSnapshot> {
        let (edit_tab, id) = self.queue_ui.edit?;
        if edit_tab != tab {
            return None;
        }
        let row = self
            .prompt_queues
            .get(tab)
            .and_then(|q| q.get(id))
            .map(|i| QueueRowState {
                text: i.text.clone(),
                undo: i.undo.clone(),
            });
        Some(QueueEditorSnapshot { id, row })
    }

    /// Refresh the open editor only when its row actually changed, so a bulk
    /// fix/undo keeps an untouched unsaved draft.
    pub(super) fn queue_editor_refresh_if_changed(
        &mut self,
        tab: usize,
        before: Option<QueueEditorSnapshot>,
    ) {
        let Some(QueueEditorSnapshot { id, row: old }) = before else {
            return;
        };
        if self.queue_ui.edit != Some((tab, id)) {
            return;
        }
        let now = self
            .prompt_queues
            .get(tab)
            .and_then(|q| q.get(id))
            .map(|i| QueueRowState {
                text: i.text.clone(),
                undo: i.undo.clone(),
            });
        if now != old {
            self.queue_sync_editor_from_item(tab);
        }
    }

    pub fn input_key(
        &mut self,
        id: &'static str,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        if self.shortcut_capture.is_some() {
            self.shortcut_capture_key(ks, cx);
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let alt = ks.modifiers.alt;
        match ks.key.as_str() {
            "enter" => {
                // CODE file editing keeps line breaks: Enter inserts a newline
                // and the SAVE button writes the buffer.
                if id == "codeedit" {
                    if let Some(s) = self.inputs.get_mut(id) {
                        s.text.push('\n');
                    }
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                if id == "chat" && alt {
                    self.chat_bypass(window, cx);
                } else {
                    self.input_submit(id, window, cx);
                }
                cx.stop_propagation();
                return;
            }
            "escape" => {
                if self.brain_open && id == "braintell" {
                    self.close_brain_dialog(window, cx);
                } else if self.newproj_open && (id == "newprojname" || id == "newprojidea") {
                    self.close_newproj_dialog(window, cx);
                } else {
                    window.focus(&self.focus_root, cx);
                    cx.notify();
                }
                cx.stop_propagation();
                return;
            }
            "backspace" => {
                if let Some(s) = self.inputs.get_mut(id) {
                    if ctrl {
                        let t = s.text.trim_end();
                        let cut = t.rfind(char::is_whitespace).map(|i| i + 1).unwrap_or(0);
                        s.text.truncate(cut);
                    } else {
                        s.text.pop();
                    }
                }
                if id == "queue" {
                    self.queue_draft_edited();
                }
                self.autosave_draft(id);
                cx.notify();
                cx.stop_propagation();
                return;
            }
            "v" if ctrl => {
                self.paste_into_input(id, cx);
                cx.stop_propagation();
                return;
            }
            _ => {}
        }
        if ctrl || alt {
            cx.stop_propagation();
            return;
        }
        let mut changed = false;
        if let Some(ch) = ks.key_char.as_deref() {
            if !ch.is_empty()
                && !ch.chars().any(|c| c.is_control())
                && let Some(s) = self.inputs.get_mut(id)
            {
                s.text.push_str(ch);
                changed = true;
            }
        } else if ks.key == "space"
            && let Some(s) = self.inputs.get_mut(id)
        {
            s.text.push(' ');
            changed = true;
        }
        if changed {
            if id == "queue" {
                self.queue_draft_edited();
            }
            self.autosave_draft(id);
            cx.notify();
        }
        cx.stop_propagation();
    }

    pub fn input_submit(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "cwd" => {
                // Enter in the project path starts the next free account, or a
                // new chat in the active account when all 4 accounts are live.
                let next = (0..MAX_PROFILES)
                    .find(|s| {
                        self.live[*s].is_none()
                            && self.profiles.get(*s).map(|p| p.logged_in).unwrap_or(false)
                    })
                    .or_else(|| (0..MAX_PROFILES).find(|s| self.live[*s].is_none()));
                if let Some(slot) = next {
                    self.start_session(slot, None, window, cx);
                } else {
                    let typed = self.input_text("cwd").to_string();
                    self.new_chat_in_active_account(Some(&typed), window, cx);
                }
            }
            "newprojname" | "newprojidea" => self.newproj_create_clicked(window, cx),
            "oneidea" => self.one_start_project(cx),
            "onedir" => self.one_open_dir_from_input(cx),
            "onefind" => self.one_find_submit(cx),
            "oneask" => self.one_assistant_submit(cx),
            "onecompose" => self.one_note_submit(cx),
            "studio" => self.studio_send(cx),
            "pctask" => self.pc_start(cx),
            "wbprompt" => self.wb_prompt_submit(window, cx),
            id if id.starts_with("slot") => {
                let idx = id[4..].parse::<usize>().ok();
                if let Some(idx) = idx
                    && let Some(slot) = self.settings.provider_slots.get_mut(idx)
                {
                    let val = self
                        .inputs
                        .get(id)
                        .map(|s| s.text.trim().chars().take(200).collect::<String>())
                        .unwrap_or_default();
                    if slot.provider == crate::providers::ProviderId::LocalByok {
                        slot.command_override = val;
                    } else if !val.is_empty() {
                        slot.model_preference = val.chars().take(96).collect();
                    }
                    self.save_settings();
                    self.toast("Provider slot saved.", pal().cyan);
                }
                cx.notify();
            }
            "braintell" => self.brain_tell_submit(window, cx),
            "chat" => self.chat_submit(window, cx),
            "fleetprompt" => self.fleet_prompt_send(window, cx),
            "fleetwake" => self.fleet_wake_typed(cx),
            "taskadd" => self.task_add_from_input(cx),
            "a2ato" | "a2asubject" | "a2atext" => self.a2a_send_ui(cx),
            "a2areply" => self.a2a_reply_ui(cx),
            "search" | "promptsearch" => {}
            "codesearch" => self.code_search_run(cx),
            "peer" => {
                let raw = self.input_text("peer").to_string();
                if let Some(addr) = config::normalize_peer_addr(&raw, self.settings.fleet_port) {
                    // Adding a PC by address also undoes an earlier manual removal.
                    self.settings.removed_peers.retain(|p| p != &addr);
                    if !self.settings.peers.contains(&addr) {
                        self.settings.peers.push(addr.clone());
                        self.peers.set_peers(self.settings.peers.clone());
                        self.save_settings();
                    }
                    self.clear_input("peer");
                    self.toast(format!("Peer added: {}", addr), pal().cyan);
                } else if !raw.trim().is_empty() {
                    self.toast("Enter a peer as host or host:port.", pal().rose);
                }
                cx.notify();
            }
            "nudge" => {
                let text = self.input_text("nudge").trim().to_string();
                if text.is_empty() {
                    return;
                }
                if let Some(slot) = self.active_tab {
                    if let Some(sess) = &self.sessions[slot] {
                        if sess.alive() {
                            // DECK MESSAGE follows the active chat's PLAN mode,
                            // like the VISUAL CHAT composer.
                            let plan_on = self.plan_ui.is_plan(slot);
                            let out = if plan_on {
                                crate::plan::wrap_prompt(&text)
                            } else {
                                text.clone()
                            };
                            sess.send_text(&out);
                            sess.write_bytes(b"\r");
                            self.clear_input("nudge");
                            self.focus_terminal(slot, window, cx);
                            self.toast(
                                if plan_on {
                                    "Sent to the CLI terminal · PLAN prompt (read-only prefix)."
                                } else {
                                    "Sent to the CLI terminal."
                                },
                                pal().cyan,
                            );
                        } else {
                            self.toast("This session has ended. Start a new one.", pal().rose);
                        }
                    }
                } else {
                    self.toast("Start a session first.", pal().amber);
                }
                cx.notify();
            }
            "machine" => {
                let name = self.input_text("machine").trim().to_string();
                if !name.is_empty() {
                    self.settings.machine_name = name.clone();
                    self.save_settings();
                    self.set_input_text("machine", name);
                    self.update_share_beacon();
                    self.last_snapshot_ms = 0;
                    self.toast("PC name saved.", pal().cyan);
                }
                cx.notify();
            }
            "recoverypath" => {
                let raw = self.input_text("recoverypath").trim().to_string();
                // Empty resets to the default path under the BuffDeck home.
                self.settings.queue_recovery_path = raw;
                self.save_settings();
                self.set_input_text("recoverypath", self.settings.queue_recovery_path.clone());
                if self.settings.queue_recovery_path.is_empty() {
                    self.toast("Queue recovery path reset to the default.", pal().cyan);
                } else {
                    self.toast("Queue recovery path saved.", pal().cyan);
                }
                cx.notify();
            }
            "pairpc" | "paircode" => {
                let pc = self.input_text("pairpc").trim().to_string();
                let code = self.input_text("paircode").trim().to_string();
                if pc.is_empty() {
                    self.toast(
                        "Enter the other PC's name, then its pairing code.",
                        pal().amber,
                    );
                } else if code.is_empty() {
                    self.toast(
                        "Enter the 6-digit pairing code shown on the other PC.",
                        pal().amber,
                    );
                } else if !pair_code_valid(&pc, &code) {
                    self.toast("The pairing code must be 6 digits.", pal().amber);
                } else {
                    self.pair_with_pc(&pc, &code, cx);
                }
                cx.notify();
            }
            "msg" => self.panel_send(window, cx),
            "queue" => self.queue_submit(window, cx),
            "tplfill" => self.tpl_finish(true, window, cx),
            "msgreply" => self.send_thread_reply(window, cx),
            "msgnewtext" | "msgnewto" => self.send_compose_message(window, cx),
            _ if id.starts_with("profile") => {
                if let Some(slot) = PROFILE_INPUT_IDS.iter().position(|p| *p == id) {
                    let name = self.input_text(id).trim().to_string();
                    while self.settings.profile_names.len() < MAX_PROFILES {
                        self.settings.profile_names.push(String::new());
                    }
                    self.settings.profile_names[slot] = name;
                    self.save_settings();
                    self.refresh_profiles(cx);
                    self.last_snapshot_ms = 0;
                }
                cx.notify();
            }
            "port" => {
                let raw = self.input_text("port").trim().to_string();
                if let Ok(p) = raw.parse::<u16>() {
                    if p > 0 {
                        self.settings.fleet_port = p;
                        if let Some(s) = self.inputs.get_mut("port") {
                            s.text = p.to_string();
                        }
                        self.save_settings();
                        self.sync_fleet_server();
                        self.last_snapshot_ms = 0;
                        self.toast(format!("Fleet port set to {}.", p), pal().cyan);
                    }
                } else {
                    self.toast("Port must be a number between 1 and 65535.", pal().rose);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ agent message box

    /// Targets the INSPECT message box can send to, from the router's own routes.
    pub fn message_targets(&self) -> Vec<MsgTarget> {
        message_targets_from_routes(&self.routes)
    }

    /// The chosen target if it still exists, else a sensible default.
    pub fn selected_message_target<'a>(&self, targets: &'a [MsgTarget]) -> Option<&'a MsgTarget> {
        pick_message_target(targets, self.msg_target.as_deref(), self.active_tab)
    }

    /// Last auto-pair status line for the FLEET sharing strip.
    pub fn auto_pair_line(&self) -> Option<String> {
        self.auto_pair_msg.lock().ok().and_then(|g| g.last.clone())
    }

    /// Clear the auto-pair status line (share off, auto-pair off, unpair).
    pub fn clear_auto_pair(&mut self) {
        if let Ok(mut g) = self.auto_pair_msg.lock() {
            *g = AutoPairState::default();
        }
    }

    /// Keep `msg_target` on an offered target when the chosen chat goes away.
    /// Runs from the tick so render never changes model state.
    pub(super) fn sync_msg_target(&mut self) {
        // Routes only change through `update_routes`; rebuilding the target
        // labels every tick is wasted work once a valid target is chosen.
        let key = (self.routes_rev, self.active_tab);
        if self.msg_target.is_some() && self.msg_target_synced == key {
            return;
        }
        self.msg_target_synced = key;
        let targets = self.message_targets();
        if let Some(sel) = self.selected_message_target(&targets) {
            let target = sel.target.clone();
            if self.msg_target.as_deref() != Some(target.as_str()) {
                self.msg_target = Some(target);
            }
        }
    }

    /// Add a task from the VISUAL OVERVIEW task box.
    pub fn task_add_from_input(&mut self, cx: &mut Context<Self>) {
        let title = self.input_text("taskadd").trim().to_string();
        if title.is_empty() {
            self.toast("Type a task first.", pal().amber);
            cx.notify();
            return;
        }
        match crate::autopilot::add(&title, "", "", "user", now_ms()) {
            Ok(t) => {
                self.clear_input("taskadd");
                bd_log!(info, "autopilot", "task added from UI: {}", t.id);
                self.toast(format!("Task added: {}", t.title), pal().lime);
            }
            Err(e) => self.toast(format!("Could not add task: {}", e), pal().rose),
        }
        cx.notify();
    }
}
