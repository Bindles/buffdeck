use gpui_kit::*;
use std::sync::Arc;

use crate::app::AppView;
use crate::theme::pal;

impl AppView {
    /// Tick hook: apply background results and start a fast file-only refresh.
    pub fn a2a_tick(&mut self, _cx: &mut Context<Self>, now: i64, dirty: &mut bool) {
        if let Some(done) = self.a2a_result.lock().ok().and_then(|mut g| g.take()) {
            self.a2a_busy = false;
            match done.result {
                Ok(msg) => {
                    for id in done.clear {
                        self.clear_input(id);
                    }
                    self.toast(msg, pal().lime);
                }
                Err(e) => self.toast(format!("a2a: {}", e), pal().rose),
            }
            *dirty = true;
            // Pull the new message/receipt in as soon as possible.
            self.a2a_next_refresh_ms = 0;
        }
        if let Some(snap) = self.a2a_refresh.lock().ok().and_then(|mut g| g.take()) {
            self.a2a = snap;
            self.a2a_inflight = false;
            *dirty = true;
        }
        if !self.a2a_inflight && now >= self.a2a_next_refresh_ms {
            self.a2a_inflight = true;
            // Fast refresh while the screen is open; a calm background poll
            // keeps the rail badge current on other screens.
            let gap = if self.nav == crate::app::Nav::A2a {
                5000
            } else {
                30_000
            };
            self.a2a_next_refresh_ms = now + gap;
            let slot = self.a2a_refresh.clone();
            std::thread::spawn(move || {
                let snap = Arc::new(crate::a2a::load());
                if let Ok(mut g) = slot.lock() {
                    *g = Some(snap);
                }
            });
        }
    }

    pub fn a2a_refresh_ui(&mut self, cx: &mut Context<Self>) {
        self.a2a_next_refresh_ms = 0;
        self.toast("Checking the a2a mailbox…", pal().cyan);
        cx.notify();
    }

    fn a2a_run<F>(&mut self, cx: &mut Context<Self>, clear: Vec<&'static str>, job: F)
    where
        F: FnOnce(&std::path::Path, &str) -> Result<String, String> + Send + 'static,
    {
        if self.a2a_busy {
            self.toast("An a2a action is still running.", pal().amber);
            cx.notify();
            return;
        }
        let Some(hub) = self.a2a.hub.clone() else {
            self.toast(self.a2a.error.clone(), pal().amber);
            cx.notify();
            return;
        };
        let agent = self.a2a.agent.clone();
        self.a2a_busy = true;
        let slot = self.a2a_result.clone();
        std::thread::spawn(move || {
            let result = job(&hub, &agent);
            if let Ok(mut g) = slot.lock() {
                *g = Some(crate::app::A2aDone { result, clear });
            }
        });
        cx.notify();
    }

    pub fn a2a_send_ui(&mut self, cx: &mut Context<Self>) {
        if self.a2a.hub.is_none() {
            self.toast(self.a2a.error.clone(), pal().amber);
            cx.notify();
            return;
        }
        let to = self.input_text("a2ato").trim().to_ascii_lowercase();
        if to.is_empty() {
            self.toast("Add a target agent, or 'all'.", pal().amber);
            cx.notify();
            return;
        }
        let kind = self.a2a_ui.kind.to_string();
        if kind == "task" && matches!(to.as_str(), "all" | "*" | "everyone") {
            self.toast("A task needs one agent, not 'all'.", pal().amber);
            cx.notify();
            return;
        }
        let text = self.input_text("a2atext").trim().to_string();
        if text.is_empty() {
            self.toast("Type a message first.", pal().amber);
            cx.notify();
            return;
        }
        let subject = self.input_text("a2asubject").trim().to_string();
        let priority = self.a2a_ui.priority.to_string();
        self.a2a_run(cx, vec!["a2asubject", "a2atext"], move |hub, agent| {
            crate::a2a::send(hub, agent, &to, &kind, &priority, &subject, &text)
        });
    }

    pub fn a2a_reply_ui(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.a2a_ui.selected.clone() else {
            self.toast("Open a thread first.", pal().amber);
            cx.notify();
            return;
        };
        let snap = self.a2a.clone();
        let target = snap
            .thread_messages(&root)
            .iter()
            .rev()
            .find(|m| m.from != snap.agent)
            .map(|m| m.id.clone());
        let Some(target) = target else {
            self.toast(
                "No message from another agent is in this thread yet.",
                pal().amber,
            );
            cx.notify();
            return;
        };
        let text = self.input_text("a2areply").trim().to_string();
        if text.is_empty() {
            self.toast("Type a reply first.", pal().amber);
            cx.notify();
            return;
        }
        let priority = self.a2a_ui.priority.to_string();
        self.a2a_run(cx, vec!["a2areply"], move |hub, agent| {
            crate::a2a::reply(hub, agent, &target, &priority, &text)
        });
    }

    pub fn a2a_receipt_ui(&mut self, message_id: String, done: bool, cx: &mut Context<Self>) {
        self.a2a_run(cx, Vec::new(), move |hub, agent| {
            crate::a2a::receipt(hub, agent, &message_id, done, "")
        });
    }

    pub fn a2a_sync_ui(&mut self, cx: &mut Context<Self>) {
        self.a2a_run(cx, Vec::new(), crate::a2a::sync);
    }

    /// Turn open a2a asks/tasks for this agent into autopilot tasks.
    pub fn a2a_import_tasks_ui(&mut self, cx: &mut Context<Self>) {
        let snap = self.a2a.clone();
        match crate::a2a::import_open_work_from(&snap, crate::util::now_ms()) {
            Ok(tasks) if tasks.is_empty() => {
                self.toast("No new open a2a work to import.", pal().amber);
            }
            Ok(tasks) => {
                let n = tasks.len();
                self.toast(
                    format!(
                        "Imported {} a2a task{} into AUTOPILOT.",
                        n,
                        if n == 1 { "" } else { "s" }
                    ),
                    pal().lime,
                );
                // Reload the snapshot so the IN TASKS pills show at once, but
                // keep the import toast visible (a2a_refresh_ui replaces it).
                self.a2a = Arc::new(crate::a2a::load());
                self.a2a_next_refresh_ms = 0;
            }
            Err(e) => self.toast(format!("a2a: {}", e), pal().amber),
        }
        cx.notify();
    }

    pub fn a2a_mark_read_ui(&mut self, cx: &mut Context<Self>) {
        self.a2a_run(cx, Vec::new(), crate::a2a::mark_inbox_read);
    }
}
