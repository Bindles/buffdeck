use gpui_kit::*;

use crate::app::AppView;
use crate::config::tab_account;
use crate::plan::wrap_prompt;
use crate::theme::pal;
use crate::util::now_ms;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatSendPlan {
    /// Hold the prompt in BuffDeck's own per-tab queue.
    BuffDeckQueue,
    /// Type the prompt and press Enter in the CLI (CLI native queue applies).
    CliNormal,
    /// Type the prompt and send ESC CR (Alt+Enter), skipping any queue.
    CliBypass,
}

pub fn chat_send_plan(queue_enabled: bool, bypass: bool) -> ChatSendPlan {
    if bypass {
        ChatSendPlan::CliBypass
    } else if queue_enabled {
        ChatSendPlan::BuffDeckQueue
    } else {
        ChatSendPlan::CliNormal
    }
}

impl AppView {
    /// Composer Enter: send according to the current prompt mode.
    pub fn chat_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chat_send_input(false, Some(window), cx);
    }

    /// Composer Alt+Enter / BYPASS: send now and skip any queue.
    pub fn chat_bypass(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chat_send_input(true, Some(window), cx);
    }

    /// Send the composer text without moving keyboard focus (debug tick hook).
    #[cfg(debug_assertions)]
    pub fn chat_send_deferred(&mut self, bypass: bool, cx: &mut Context<Self>) {
        self.chat_send_input(bypass, None, cx);
    }

    fn chat_send_input(
        &mut self,
        bypass: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let text = self.input_text("chat").trim().to_string();
        if text.is_empty() {
            return;
        }
        let Some(slot) = self.visual_chat_tab() else {
            self.toast(
                "No live chat. Start a session first (DECK or VISUAL → OVERVIEW).",
                pal().amber,
            );
            cx.notify();
            return;
        };
        self.account_last_tab[tab_account(slot)] = slot;
        self.active_tab = Some(slot);
        let alive = self
            .live
            .get(slot)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.session.alive());
        if !alive {
            self.toast(
                "This chat session has ended. Restart it before sending.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let name = self.tab_name(slot);
        // PLAN mode adds the read-only instruction prefix to what is queued
        // or typed into the CLI; the stored queue text carries it too.
        let plan_on = self.plan_ui.is_plan(slot);
        let plan = chat_send_plan(
            self.settings.queue_enabled && !self.is_incognito(slot),
            bypass,
        );
        match plan {
            ChatSendPlan::BuffDeckQueue => {
                self.queue_editor_sync_tab(slot);
                let queued = if plan_on {
                    wrap_prompt(&text)
                } else {
                    text.clone()
                };
                match self.prompt_queues[slot].add(&queued) {
                    Ok(id) => {
                        let n = self.prompt_queues[slot].items.len();
                        let paused = self.prompt_queues[slot].paused;
                        let working = self
                            .live
                            .get(slot)
                            .and_then(|l| l.as_ref())
                            .is_some_and(|l| l.working && l.session.alive());
                        self.clear_input_sent("chat");
                        self.queue_ui.clear_armed = false;
                        self.save_queues();
                        let note = if paused {
                            format!(
                                "Queued prompt #{} in {} · {} waiting · queue is on hold.",
                                id, name, n
                            )
                        } else if working {
                            format!(
                                "Queued prompt #{} in {} · {} waiting · sends after this turn ends.",
                                id, name, n
                            )
                        } else {
                            format!("Queued prompt #{} in {} · {} waiting.", id, name, n)
                        };
                        self.toast(note, pal().cyan);
                    }
                    Err(e) => {
                        self.toast(e, pal().rose);
                    }
                }
            }
            ChatSendPlan::CliNormal | ChatSendPlan::CliBypass => {
                let Some(sess) = self.sessions[slot].clone() else {
                    self.toast("This chat session has ended.", pal().amber);
                    cx.notify();
                    return;
                };
                let now = now_ms();
                let out = if plan_on {
                    wrap_prompt(&text)
                } else {
                    text.clone()
                };
                // DP7: snapshot project files before the prompt reaches the CLI.
                self.snapshot_before_send(slot);
                sess.send_text(&out);
                if plan == ChatSendPlan::CliBypass {
                    // Alt+Enter in a terminal sends ESC then CR: the CLI bypasses
                    // its own prompt queue and runs this prompt now.
                    sess.write_bytes(b"\x1b\r");
                } else {
                    sess.write_bytes(b"\r");
                }
                if let Some(l) = self.live[slot].as_mut() {
                    l.last_activity_at = now;
                    l.last_inject_at = now;
                }
                self.clear_input_sent("chat");
                let note = if plan_on {
                    format!("Sent to {} · PLAN prompt (read-only prefix).", name)
                } else {
                    match plan {
                        ChatSendPlan::CliBypass => {
                            format!("Sent to {} now (bypass · Alt+Enter).", name)
                        }
                        _ => format!("Sent to {}.", name),
                    }
                };
                self.toast(note, pal().cyan);
            }
        }
        if let Some(window) = window {
            self.focus_input("chat", window, cx);
        }
        cx.notify();
    }
}
