//! WORKBENCH Freebuff center actions: hosted helper toggle, handoffs and Flowkit workflow.

use super::*;

impl AppView {
    /// Open the hosted helper pane (ASK). Text-only, no computer use.
    pub fn wb_open_hosted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wb_ui.hosted_open = true;
        self.wb_ui.pc_open = false;
        self.wb_ui.active_slot = None;
        self.wb_set_view(WbView::Chat, window, cx);
        self.focus_input("studio", window, cx);
    }

    /// Return from the hosted helper to the Freebuff center.
    pub fn wb_close_hosted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wb_ui.hosted_open = false;
        self.wb_ui.active_slot = None;
        self.wb_set_view(WbView::Chat, window, cx);
    }

    /// Reload open handoffs for Freebuff into the cached list. Returns true
    /// when the list changed; `force` skips the 700 ms throttle.
    pub fn wb_refresh_handoffs(&mut self, force: bool) -> bool {
        let now = crate::util::now_ms();
        if !force && now.saturating_sub(self.wb_ui.handoffs_checked_ms) < 5000 {
            return false;
        }
        self.wb_ui.handoffs_checked_ms = now;
        let open = crate::handoff::open_items();
        if open != self.wb_ui.handoffs {
            self.wb_ui.handoffs = open;
            return true;
        }
        false
    }

    /// Save a computer-use handoff for Freebuff (from ASK or another caller).
    /// The text lands in the Freebuff chat composer when the human presses
    /// **Use in Freebuff**; nothing is typed into a terminal here.
    pub fn wb_handoff_new(&mut self, from: &str, text: &str, cx: &mut Context<Self>) {
        match crate::handoff::enqueue(from, text, crate::util::now_ms()) {
            Ok(h) => {
                self.wb_refresh_handoffs(true);
                self.toast(
                    format!(
                        "Handoff {} saved for Freebuff. Open the Freebuff center to use it.",
                        h.id
                    ),
                    pal().lime,
                );
            }
            Err(e) => self.toast(e, pal().amber),
        }
        cx.notify();
    }

    /// Load a handoff into the Freebuff chat composer (VISUAL → CHAT) for the
    /// active Freebuff tab. When no Freebuff tab is alive, the normal Freebuff
    /// gate (slot on, fair-use ack, Desktop limit) runs first; the human still
    /// presses Enter to send.
    pub fn wb_handoff_use(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = crate::handoff::open_items()
            .into_iter()
            .find(|h| h.id == id)
        else {
            self.wb_refresh_handoffs(true);
            self.toast("That handoff is no longer waiting.", pal().muted);
            cx.notify();
            return;
        };
        // Incognito tabs are never handoff targets.
        let tab_alive =
            |this: &Self, t: usize| this.exposed_live_tab(t).is_some_and(|l| l.session.alive());
        // A loaded handoff remembers its tab; prefer that tab while it is alive.
        let preferred = item.tab.filter(|t| tab_alive(self, *t));
        let mut tab = preferred
            .or_else(|| self.visual_chat_tab().filter(|t| tab_alive(self, *t)))
            .or_else(|| (0..crate::config::MAX_CHAT_TABS).find(|t| tab_alive(self, *t)));
        if tab.is_none() {
            let slot_on = self
                .settings
                .provider_slots
                .first()
                .is_some_and(|s| s.enabled);
            if !slot_on {
                self.toast(
                    "Freebuff CLI slot is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.",
                    pal().amber,
                );
                cx.notify();
                return;
            }
            let desktop = crate::account_limits::desktop_signed_in();
            if let Err(e) = crate::workbench::freebuff_gate(self.settings.freebuff_ack, desktop) {
                self.toast(e, pal().rose);
                cx.notify();
                return;
            }
            // Never reuse an incognito tab: start a normal chat in a free tab.
            let free = (0..crate::config::MAX_CHAT_TABS).find(|t| {
                self.sessions.get(*t).is_none_or(|s| s.is_none()) && !self.is_incognito(*t)
            });
            let Some(free) = free else {
                self.toast(
                    "No normal Freebuff tab is free. Close an incognito tab or start a chat in DECK.",
                    pal().amber,
                );
                cx.notify();
                return;
            };
            if self.start_session(free, None, window, cx) {
                tab = self
                    .active_tab
                    .filter(|t| tab_alive(self, *t))
                    .or_else(|| (0..crate::config::MAX_CHAT_TABS).find(|t| tab_alive(self, *t)));
            }
            if tab.is_none() {
                // spawn_session_in already showed the reason (gate, CLI not
                // found, login limit); do not overwrite that toast.
                cx.notify();
                return;
            }
        }
        let Some(tab) = tab else {
            return;
        };
        // The chat composer (input "chat") lives in VISUAL → CHAT mode, not on
        // the DECK terminal: open that view for the Freebuff tab so the loaded
        // text is visible and focused.
        self.open_chat_view(tab, window, cx);
        let current = self.input_text("chat").trim().to_string();
        let text = item.text.clone();
        // Re-pressing Use in Freebuff only adds the text when the composer no
        // longer holds it, so a loaded handoff can always be put back.
        if current != text && !current.contains(&text) {
            let next = if current.is_empty() {
                text.clone()
            } else {
                format!("{current}\n\n{text}")
            };
            self.set_input_text("chat", next);
        }
        self.focus_input("chat", window, cx);
        if let Err(e) = crate::handoff::mark_loaded(id, Some(tab), crate::util::now_ms()) {
            self.toast(e, pal().amber);
        }
        self.wb_refresh_handoffs(true);
        self.toast(
            format!(
                "Handoff {} is in the Freebuff composer. Check it, then press Enter to send.",
                id
            ),
            pal().lime,
        );
        cx.notify();
    }

    /// Load a handoff into the freecode interactive CLI terminal tab (CORE-9):
    /// start the real freecode CLI when it is not running, then type the
    /// handoff text into the terminal WITHOUT Enter once the TUI has drawn its
    /// prompt. The human checks the text in the freecode terminal and presses
    /// Enter to send.
    pub fn wb_handoff_use_freecode(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = crate::handoff::open_items()
            .into_iter()
            .find(|h| h.id == id)
        else {
            self.wb_refresh_handoffs(true);
            self.toast("That handoff is no longer waiting.", pal().muted);
            cx.notify();
            return;
        };
        let alive = self
            .wb_ui
            .sessions
            .get(WB_FREECODE_SLOT)
            .and_then(|s| s.as_ref())
            .is_some_and(|r| r.session.alive());
        if !alive && let Err((e, amber)) = self.wb_spawn_freecode_pty() {
            self.toast(e, if amber { pal().amber } else { pal().rose });
            cx.notify();
            return;
        }
        self.wb_ui.handoff_typein = Some(HandoffTypeIn {
            id: item.id.clone(),
            text: item.text.clone(),
        });
        self.wb_ui.active_slot = Some(WB_FREECODE_SLOT);
        self.wb_ui.hosted_open = false;
        self.wb_ui.pc_open = false;
        if self.wb_ui.view == WbView::Code {
            self.wb_ui.view = WbView::Chat;
        }
        window.focus(&self.wb_ui.focus, cx);
        self.focused_term = None;
        self.toast(
            format!(
                "Handoff {} is going into the freecode terminal. Check it, then press Enter to send.",
                item.id
            ),
            pal().cyan,
        );
        cx.notify();
    }

    pub(super) fn wb_handoff_done(&mut self, id: &str, cx: &mut Context<Self>) {
        let ok = crate::handoff::done(id, crate::util::now_ms());
        self.wb_refresh_handoffs(true);
        self.toast(
            if ok {
                format!("Handoff {} marked done.", id)
            } else {
                "That handoff is no longer waiting.".to_string()
            },
            pal().muted,
        );
        cx.notify();
    }

    pub(super) fn wb_handoff_cancel(&mut self, id: &str, cx: &mut Context<Self>) {
        let ok = crate::handoff::cancel(id, crate::util::now_ms());
        self.wb_refresh_handoffs(true);
        self.toast(
            if ok {
                format!("Handoff {} cancelled.", id)
            } else {
                "That handoff is no longer waiting.".to_string()
            },
            pal().amber,
        );
        cx.notify();
    }

    /// Open a fresh Freebuff chat in `cwd`, load `prompt` into its composer, and
    /// open VISUAL → CHAT. Never sends: the human checks the prompt and presses
    /// Enter (the same rule as computer-use handoffs).
    pub(super) fn wb_flow_open_session(
        &mut self,
        cwd: &str,
        prompt: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<usize, String> {
        let slot_on = self
            .settings
            .provider_slots
            .first()
            .is_some_and(|s| s.enabled);
        if !slot_on {
            return Err(
                "Freebuff CLI slot is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.".into(),
            );
        }
        let desktop = crate::account_limits::desktop_signed_in();
        crate::workbench::freebuff_gate(self.settings.freebuff_ack, desktop)?;
        // Never reuse an incognito tab: start a normal chat in a free tab.
        let free = (0..crate::config::MAX_CHAT_TABS)
            .find(|t| self.sessions.get(*t).is_none_or(|s| s.is_none()) && !self.is_incognito(*t));
        if free.is_none() {
            return Err(
                "No normal Freebuff tab is free. Close a tab or start a chat in DECK.".into(),
            );
        }
        if !self.new_chat_in_active_account(Some(cwd), window, cx) {
            return Err("Could not open a fresh Freebuff chat.".into());
        }
        let Some(tab) = self
            .active_tab
            .filter(|t| self.exposed_live_tab(*t).is_some())
        else {
            return Err("Could not open a fresh Freebuff chat.".into());
        };
        self.open_chat_view(tab, window, cx);
        let current = self.input_text("chat").trim().to_string();
        if current.is_empty() {
            self.set_input_text("chat", prompt.to_string());
        } else if !current.contains(prompt) {
            self.set_input_text("chat", format!("{current}\n\n{prompt}"));
        }
        self.focus_input("chat", window, cx);
        Ok(tab)
    }

    /// Run one Flowkit workflow step in the current WORKBENCH project folder.
    /// `init` creates docs and installs skills; every other step first makes sure
    /// the project docs exist, then loads the step prompt into a fresh Freebuff
    /// chat in the project (or in the new ticket worktree for `implement`).
    pub fn wb_flow_action(&mut self, step: &str, window: &mut Window, cx: &mut Context<Self>) {
        let p = pal();
        let step = step.trim().to_ascii_lowercase();
        if !crate::flowkit::FLOW_STEPS.contains(&step.as_str()) {
            self.toast(
                format!("Unknown workflow step: {}", one_line(&step, 32)),
                p.amber,
            );
            cx.notify();
            return;
        }
        let project = self.wb_current_path().trim().to_string();
        if project.is_empty() || !Path::new(&project).is_dir() {
            self.toast("Pick a project folder first.", p.amber);
            cx.notify();
            return;
        }
        let raw = self.input_text("wbflow").trim().to_string();
        let args = match flow_action_args(&step, &raw) {
            Ok(a) => a,
            Err(e) => {
                self.toast(e, p.amber);
                cx.notify();
                return;
            }
        };
        let root = Path::new(&project);
        if step != "init"
            && let Err(e) = crate::flowkit::run_flow(root, &["init", "--install"])
        {
            crate::log::log_line(
                crate::log::Level::Error,
                "workflow",
                &format!(
                    "flow action failed: step=init project={} err={}",
                    one_line(&project, 120),
                    one_line(&e, 160)
                ),
            );
            self.toast(one_line(&e, 180), p.rose);
            cx.notify();
            return;
        }
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let out = match crate::flowkit::run_flow(root, &arg_refs) {
            Ok(o) => o,
            Err(e) => {
                crate::log::log_line(
                    crate::log::Level::Error,
                    "workflow",
                    &format!(
                        "flow action failed: step={} project={} err={}",
                        step,
                        one_line(&project, 120),
                        one_line(&e, 160)
                    ),
                );
                self.toast(one_line(&e, 180), p.rose);
                cx.notify();
                return;
            }
        };
        if step == "init" {
            let summary = if out.summary.trim().is_empty() {
                "Flowkit docs ready.".to_string()
            } else {
                out.summary.clone()
            };
            crate::log::log_line(
                crate::log::Level::Info,
                "workflow",
                &format!(
                    "flow action: step=init project={} summary={}",
                    one_line(&project, 120),
                    one_line(&summary, 160)
                ),
            );
            self.toast(one_line(&summary, 180), p.lime);
            cx.notify();
            return;
        }
        let prompt = out.prompt.clone();
        if prompt.trim().is_empty() {
            self.toast("Flowkit returned no prompt for this step.", p.amber);
            cx.notify();
            return;
        }
        let cwd = if step == "implement" {
            out.worktree
                .clone()
                .filter(|w| Path::new(w).is_dir())
                .unwrap_or_else(|| project.clone())
        } else {
            project.clone()
        };
        let ticket = out.ticket.clone().unwrap_or_default();
        let summary = if out.summary.trim().is_empty() {
            format!("Flowkit {} ready.", step)
        } else {
            out.summary.clone()
        };
        match self.wb_flow_open_session(&cwd, &prompt, window, cx) {
            Ok(tab) => {
                // The chat composer is one line high, so keep a readable copy of
                // the full prompt for the human to check before pressing Enter.
                let copy = crate::flowkit::save_prompt_copy(Path::new(&project), &step, &prompt);
                crate::log::log_line(
                    crate::log::Level::Info,
                    "workflow",
                    &format!(
                        "flow action: step={} project={} ticket={} worktree={} tab={} composer_chars={} prompt_file={}",
                        step,
                        one_line(&project, 120),
                        if ticket.is_empty() {
                            "-"
                        } else {
                            ticket.as_str()
                        },
                        one_line(&cwd, 120),
                        tab,
                        prompt.chars().count(),
                        copy.as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default()
                    ),
                );
                let msg = if step == "implement" && !ticket.is_empty() {
                    format!(
                        "Worktree ready for {}. Check the composer, then press Enter.",
                        ticket
                    )
                } else if step == "implement" {
                    format!(
                        "Worktree ready in {}. Check the composer, then press Enter.",
                        folder_name(&cwd)
                    )
                } else {
                    format!(
                        "{}. Check the composer, then press Enter.",
                        one_line(summary.trim_end_matches(['.', ' ']), 90)
                    )
                };
                self.toast(msg, p.lime);
            }
            Err(e) => {
                cx.write_to_clipboard(ClipboardItem::new_string(prompt.clone()));
                crate::log::log_line(
                    crate::log::Level::Error,
                    "workflow",
                    &format!(
                        "flow action failed: step={} project={} err={} (prompt copied)",
                        step,
                        one_line(&project, 120),
                        one_line(&e, 160)
                    ),
                );
                self.toast(
                    format!("{} Prompt copied to clipboard.", one_line(&e, 140)),
                    p.amber,
                );
            }
        }
        cx.notify();
    }
}

/// Map a WORKFLOW step and the WORKFLOW box text to Flowkit CLI arguments.
/// `run_flow` appends `--project <dir> --json`.
pub(super) fn flow_action_args(step: &str, raw: &str) -> Result<Vec<String>, String> {
    let step = step.trim().to_ascii_lowercase();
    let raw = raw.trim();
    let mut out: Vec<String> = Vec::new();
    match step.as_str() {
        "init" => {
            out.push("init".into());
            out.push("--install".into());
        }
        "grill" | "glossary" | "adr" | "arch" => {
            out.push("prompt".into());
            out.push(step.clone());
            if !raw.is_empty() {
                out.push("--idea".into());
                out.push(raw.to_string());
            }
        }
        "spec" => {
            if raw.is_empty() {
                return Err("Type the spec idea or feature slug in the WORKFLOW box first.".into());
            }
            out.push("prompt".into());
            out.push("spec".into());
            out.push("--idea".into());
            out.push(raw.to_string());
        }
        "tickets" => {
            out.push("prompt".into());
            out.push("tickets".into());
            if !raw.is_empty() {
                out.push("--feature".into());
                out.push(raw.to_string());
            }
        }
        "implement" => {
            out.push("implement".into());
            if !raw.is_empty() {
                out.push(raw.to_string());
            }
        }
        "review" | "retro" => {
            out.push("prompt".into());
            out.push(step.clone());
            if !raw.is_empty() {
                out.push(raw.to_string());
            }
        }
        other => return Err(format!("Unknown workflow step: {}", other)),
    }
    Ok(out)
}
