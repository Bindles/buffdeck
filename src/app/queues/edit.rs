//! Prompt queue editor actions: assist, submit, edit, fix, move, delete and clear.

use super::super::*;

impl AppView {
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
