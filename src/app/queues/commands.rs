//! Prompt queue status publish, brain/app commands and the enable toggle.

use super::super::*;

impl AppView {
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
}
