//! PROMPTS recovery actions: restore a removed batch back to the active queue,
//! dismiss one recovered prompt, and two-step dismiss a whole batch.

use super::*;

impl AppView {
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
