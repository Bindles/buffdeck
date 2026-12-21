//! PROMPTS actions: selection, opening, queue edits, copy, restore and
//! dismissal handlers.

use super::*;

impl AppView {
    pub fn prompts_select(&mut self, key: String, cx: &mut Context<Self>) {
        self.prompts_ui.selected = Some(key);
        self.prompts_ui.clear_armed_tab = None;
        self.prompts_ui.confirm_dismiss_batch = None;
        cx.notify();
    }

    pub fn prompts_open_tab(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        self.account_last_tab[tab_account(tab)] = tab;
        self.active_tab = Some(tab);
        self.nav = Nav::Deck;
        self.bell_open = false;
        window.focus(&self.focus_root, cx);
        cx.notify();
    }

    /// Open a queued prompt in the Deck queue editor: switch to its tab, turn
    /// the queue on when needed, and show the PROMPT QUEUE panel in edit mode.
    pub fn prompts_open_edit(
        &mut self,
        tab: usize,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        self.account_last_tab[tab_account(tab)] = tab;
        self.active_tab = Some(tab);
        self.nav = Nav::Deck;
        self.bell_open = false;
        if !self.settings.queue_enabled {
            self.queue_enable(true, cx);
        }
        self.queue_edit(id, window, cx);
        cx.notify();
    }

    pub fn prompts_move_item(&mut self, tab: usize, id: u64, delta: isize, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        if tab == self.active_tab_idx() {
            self.queue_move(id, delta, cx);
            return;
        }
        if self.prompt_queues[tab].move_by(id, delta) {
            self.save_queues();
            cx.notify();
        }
    }

    pub fn prompts_delete_item(&mut self, tab: usize, id: u64, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        let Some(item) = self.prompt_queues[tab].get(id).cloned() else {
            return;
        };
        if !self.prompt_queues[tab].remove(id) {
            return;
        }
        self.archive_queue_removed(tab, vec![item], "deleted");
        if self.queue_ui.edit == Some((tab, id)) {
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.clear_input("queue");
        }
        self.queue_ui.clear_armed = false;
        self.save_queues();
        self.toast(
            format!(
                "Deleted prompt #{} from {}. It is saved in RECOVERED.",
                id,
                self.tab_name(tab)
            ),
            pal().amber,
        );
        cx.notify();
    }

    pub fn prompts_clear_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        let n = self.prompt_queues[tab].items.len();
        if n == 0 {
            return;
        }
        if self.prompts_ui.clear_armed_tab != Some(tab) {
            self.prompts_ui.clear_armed_tab = Some(tab);
            self.toast(
                format!(
                    "Click CLEAR QUEUE again to move {} prompt{} to RECOVERED.",
                    n,
                    if n == 1 { "" } else { "s" }
                ),
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.prompts_ui.clear_armed_tab = None;
        if tab == self.active_tab_idx() {
            self.queue_editor_sync_tab(tab);
        }
        let dropped = self.prompt_queues[tab].clear();
        if dropped.is_empty() {
            return;
        }
        let n = dropped.len();
        self.archive_queue_removed(tab, dropped, "cleared");
        if self.queue_ui.edit.is_some_and(|(t, _)| t == tab) {
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.clear_input("queue");
        }
        self.queue_ui.clear_armed = false;
        self.save_queues();
        self.toast(
            format!(
                "Cleared {} prompt{} from {}. They are saved in RECOVERED.",
                n,
                if n == 1 { "" } else { "s" },
                self.tab_name(tab)
            ),
            pal().amber,
        );
        cx.notify();
    }

    pub fn prompts_copy(&mut self, text: String, what: &str, cx: &mut Context<Self>) {
        if text.trim().is_empty() {
            self.toast("Nothing to copy.", pal().muted);
            cx.notify();
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.toast(format!("Copied {}.", what), pal().lime);
        cx.notify();
    }

    /// Put every prompt of one recovered batch back in the active tab queue.
    pub fn prompts_restore_batch(&mut self, batch: u64, cx: &mut Context<Self>) {
        let indices: Vec<usize> = self
            .queue_recovery
            .iter()
            .enumerate()
            .filter(|(_, e)| e.batch == batch)
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            return;
        }
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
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
            self.prompts_ui.confirm_dismiss_batch = None;
            self.save_queue_recovery();
            self.save_queues();
            let name = self.tab_name(tab);
            let held = if self.settings.queue_enabled {
                ""
            } else {
                " The queue is off, so they wait."
            };
            match err {
                Some(e) => self.toast(
                    format!("Restored {} prompt(s) to {}. {}{}", restored, name, e, held),
                    pal().amber,
                ),
                None => self.toast(
                    format!("Restored {} prompt(s) to {}.{}", restored, name, held),
                    pal().cyan,
                ),
            }
        } else if let Some(e) = err {
            self.toast(e, pal().rose);
        } else {
            self.toast("The active queue is full. Clear space first.", pal().rose);
        }
        cx.notify();
    }

    pub fn prompts_dismiss_recovery(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.queue_recovery.len() {
            return;
        }
        self.queue_recovery.remove(index);
        self.save_queue_recovery();
        self.prompts_ui.confirm_dismiss_batch = None;
        self.toast("Dismissed one recovered prompt.", pal().muted);
        cx.notify();
    }

    /// Two-step dismiss of one recovery batch. First click arms; second deletes.
    pub fn prompts_dismiss_batch(&mut self, batch: u64, cx: &mut Context<Self>) {
        let n = self
            .queue_recovery
            .iter()
            .filter(|e| e.batch == batch)
            .count();
        if n == 0 {
            return;
        }
        if self.prompts_ui.confirm_dismiss_batch != Some(batch) {
            self.prompts_ui.confirm_dismiss_batch = Some(batch);
            self.toast(
                format!(
                    "Click DISMISS again to forget {} recovered prompt{} for good.",
                    n,
                    if n == 1 { "" } else { "s" }
                ),
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.prompts_ui.confirm_dismiss_batch = None;
        self.queue_recovery.retain(|e| e.batch != batch);
        self.save_queue_recovery();
        self.toast(
            format!(
                "Dismissed {} recovered prompt{}.",
                n,
                if n == 1 { "" } else { "s" }
            ),
            pal().muted,
        );
        cx.notify();
    }
}
