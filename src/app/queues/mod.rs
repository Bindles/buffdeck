//! Prompt queue persistence, recovery snapshots and queue file paths.

use super::*;

mod commands;
mod edit;
mod inject;

impl AppView {
    // ------------------------------------------------------------------ prompt queue (opt-in)

    pub(super) fn queue_path() -> std::path::PathBuf {
        config::buffdeck_home().join(crate::queue::QUEUE_FILE)
    }

    pub(super) fn queue_recovery_path() -> std::path::PathBuf {
        // The setting may point the recovery file elsewhere; empty means the
        // default under the BuffDeck home.
        config::load_settings().queue_recovery_path()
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
}
