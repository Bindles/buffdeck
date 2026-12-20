//! DECK panel actions and state: the onboarding checklist, panel
//! conversation sync, SEND/compare actions, template open/finish, and the
//! prompt queue / agent panel UI state structs.

use super::*;

impl AppView {
    // ---------------------------------------------------------------- onboarding checklist

    pub(super) fn welcome_action(
        &mut self,
        step: onboarding::Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match step {
            onboarding::Step::CliInstalled => self.install_cli(cx),
            onboarding::Step::SignedIn => {
                let slot = self
                    .profiles
                    .iter()
                    .position(|p| self.settings.account_on(p.slot) && !p.logged_in)
                    .unwrap_or(0);
                self.active_tab = Some(slot);
                if self.live[slot].is_none() {
                    self.start_session(slot, None, window, cx);
                } else {
                    self.focus_terminal(slot, window, cx);
                }
            }
            onboarding::Step::FolderSet => {
                self.nav = Nav::Deck;
                self.focus_input("cwd", window, cx);
            }
            onboarding::Step::FirstSession => {
                let slot = self
                    .profiles
                    .iter()
                    .position(|p| {
                        self.settings.account_on(p.slot)
                            && !self.settings.account_locked(p.slot)
                            && p.logged_in
                    })
                    .unwrap_or(0);
                self.active_tab = Some(slot);
                self.start_session(slot, None, window, cx);
            }
        }
    }

    pub(super) fn render_welcome_checklist(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let cli_ok = crate::config::cli_installed();
        let any_logged_in = self.profiles.iter().any(|p| p.logged_in);
        let any_session = self.live.iter().flatten().any(|l| l.session.alive());
        if !onboarding::should_show_welcome(self.settings.seen_welcome, any_logged_in, any_session)
        {
            return None;
        }
        let p = pal();
        let accent = p.cyan;
        let cwd_ok =
            !self.settings.last_cwd.trim().is_empty() || !self.input_text("cwd").trim().is_empty();
        let rows = onboarding::checklist(cli_ok, any_logged_in, cwd_ok, any_session);
        let mut card = div()
            .id("welcome-checklist")
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(12.))
            .rounded(px(12.))
            .bg(hxa(accent, 0.06))
            .border_1()
            .border_color(hxa(accent, 0.35))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(icon(IconName::Sparkles, accent, 14.))
                    .child(section_label("GET STARTED", accent))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(onboarding::progress_text(&rows)),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("welcome-dismiss")
                            .cursor_pointer()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .hover(|s| s.text_color(hx(p.text)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings.seen_welcome = true;
                                this.save_settings();
                                this.toast("The GET STARTED checklist is off.", pal().muted);
                                cx.notify();
                            }))
                            .child("Don't show again"),
                    ),
            );
        for row in &rows {
            let done = row.done;
            let next = row.next;
            let step = row.step;
            let mark: AnyElement = if done {
                icon(IconName::Check, p.lime, 13.).into_any_element()
            } else if next {
                icon(IconName::ArrowRight, accent, 13.).into_any_element()
            } else {
                dot(p.faint, false).into_any_element()
            };
            let mut line = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(mark)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(if done { p.muted } else { p.text }))
                                .child(row.step.label()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.faint))
                                .truncate()
                                .child(row.detail.clone()),
                        ),
                );
            if !done {
                let btn = button_base(
                    format!("welcome-step-{}", step.index()),
                    step.action_label(),
                    if next { accent } else { p.muted },
                    next,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.welcome_action(step, window, cx);
                }));
                line = line.child(btn);
            }
            card = card.child(line);
        }
        Some(card.into_any_element())
    }

    // ---------------------------------------------------------------- panel: conversation, compare, templates

    /// Fold control message rows into the panel conversation so each target keeps
    /// its recent exchanges, states, and answers.
    pub(super) fn sync_panel(&mut self) {
        let now = now_ms();
        let (pending, dropped) = self.control.message_rows();
        let answered = self.control.log_rows();
        let panel = &mut self.panel_ui.panel;
        let has = |panel: &Panel, id: &str| panel.all().iter().any(|r| r.id == id);
        for row in answered.iter().rev() {
            if !has(panel, &row.id) {
                panel.add_waiting(
                    &row.id,
                    &row.target,
                    &row.preview,
                    Some(&row.thread_id),
                    None,
                    now - row.age_ms,
                );
            }
            panel.resolve(&row.id, &row.note, now);
        }
        for row in dropped.iter() {
            if !has(panel, &row.id) {
                panel.add_waiting(
                    &row.id,
                    &row.target,
                    &row.preview,
                    Some(&row.thread_id),
                    None,
                    now - row.age_ms,
                );
            }
            if row.note.contains("cancelled by sender") {
                if !panel.cancel(&row.id, now) {
                    panel.drop_row(&row.id, &row.note, now);
                }
            } else {
                panel.drop_row(&row.id, &row.note, now);
            }
        }
        for row in pending.iter() {
            if !has(panel, &row.id) {
                panel.add_waiting(
                    &row.id,
                    &row.target,
                    &row.preview,
                    Some(&row.thread_id),
                    None,
                    now - row.age_ms,
                );
            }
        }
        panel.trim();
    }

    /// SEND in the AGENT MESSAGE panel: template fill, compare, follow-up, or ask.
    pub fn panel_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel_ui.tpl_fill.is_some() {
            self.tpl_finish(true, window, cx);
            return;
        }
        if self.panel_ui.compare_mode {
            self.panel_compare_send(window, cx);
            return;
        }
        if let Some((target, tid)) = self.panel_ui.followup.clone() {
            let text = self.input_text("msg").trim().to_string();
            if text.is_empty() {
                self.toast("Type a reply first.", pal().amber);
                cx.notify();
                return;
            }
            let resp = self.control.handle_followup(
                &tid,
                &text,
                None,
                false,
                0,
                crate::mailbox::DEFAULT_HOLD_MS,
                false,
                true,
            );
            if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let id = resp.get("id").and_then(|v| v.as_str()).unwrap_or("");
                self.clear_input("msg");
                self.panel_ui.followup = None;
                self.msg_target = Some(target);
                self.toast(
                    format!("Sent follow-up #{} in thread {}", id, tid),
                    pal().cyan,
                );
                self.focus_input("msg", window, cx);
            } else {
                let e = resp
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("could not send the follow-up")
                    .to_string();
                self.toast(e, pal().rose);
            }
            cx.notify();
            return;
        }
        self.send_ui_message(window, cx);
    }

    pub(super) fn panel_compare_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input_text("msg").trim().to_string();
        if text.is_empty() {
            self.toast("Type a message first.", pal().amber);
            cx.notify();
            return;
        }
        let targets: Vec<String> = self.panel_ui.compare_targets.clone();
        if targets.len() < 2 {
            self.toast(
                "Compare needs two or more targets. Click the target chips to pick them.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let timeout_secs = if self.panel_ui.timeout_secs == 0 {
            compare::DEFAULT_TIMEOUT_SECS
        } else {
            self.panel_ui.timeout_secs
        };
        let run_id = format!("cmp-{:x}", (now_ms().max(0) as u64) & 0xffff_ffff);
        let mut run = compare::new_run(run_id, text.clone(), &targets, now_ms(), timeout_secs);
        let mut ids: Vec<(String, String, String)> = Vec::new();
        self.msg_reply = None;
        for t in &targets {
            let opts = crate::control::SendOptions {
                ui_origin: true,
                ..Default::default()
            };
            let resp = self.control.handle_send_ext(
                t,
                &text,
                None,
                false,
                0,
                crate::mailbox::DEFAULT_HOLD_MS,
                &opts,
            );
            if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let id = resp
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let tid = resp
                    .get("thread_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                ids.push((t.clone(), id, tid));
            } else {
                let e = resp
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("send failed")
                    .to_string();
                run.set_not_sent(t, &e);
            }
        }
        self.panel_ui.compare_ids = ids;
        self.panel_ui.compare = Some(run);
        self.clear_input("msg");
        self.focus_input("msg", window, cx);
        cx.notify();
    }

    pub(super) fn panel_poll_compare(&mut self) {
        if !matches!(self.panel_ui.compare, Some(ref r) if !r.all_done()) {
            return;
        }
        let now = now_ms();
        let ids = self.panel_ui.compare_ids.clone();
        let (pending, dropped) = self.control.message_rows();
        let answered = self.control.log_rows();
        let mut cancel_ids: Vec<String> = Vec::new();
        if let Some(run) = self.panel_ui.compare.as_mut() {
            for (target, id, _) in &ids {
                let waiting = run
                    .column(target)
                    .map(|c| c.state == CompareState::Waiting)
                    .unwrap_or(false);
                if !waiting {
                    continue;
                }
                if let Some(row) = answered.iter().find(|r| &r.id == id) {
                    run.set_answer(target, &row.note, now);
                } else if let Some(row) = dropped.iter().find(|r| &r.id == id) {
                    run.set_failed(target, &row.note, now);
                } else if run.is_timed_out(now) {
                    let _ = pending.iter().any(|r| &r.id == id);
                    run.set_failed(target, "timed out waiting for a reply", now);
                    cancel_ids.push(id.clone());
                }
            }
        }
        for id in cancel_ids {
            let _ = self.control.handle_cancel(&id);
        }
    }

    pub(super) fn panel_compare_stop(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .panel_ui
            .compare_ids
            .iter()
            .filter(|(t, _, _)| {
                self.panel_ui
                    .compare
                    .as_ref()
                    .and_then(|r| r.column(t))
                    .map(|c| c.state == CompareState::Waiting)
                    .unwrap_or(false)
            })
            .map(|(_, id, _)| id.clone())
            .collect();
        for id in &ids {
            let _ = self.control.handle_cancel(id);
        }
        if let Some(run) = self.panel_ui.compare.as_mut() {
            run.cancel_waiting();
        }
        self.toast(
            format!(
                "Stopped {} waiting compare ask{}.",
                ids.len(),
                if ids.len() == 1 { "" } else { "s" }
            ),
            pal().amber,
        );
        cx.notify();
    }

    pub(super) fn tpl_open(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = templates::load().into_iter().find(|t| t.name == name) else {
            self.toast(format!("Template '{}' is gone.", name), pal().rose);
            cx.notify();
            return;
        };
        let fields = templates::fields(&t.text);
        if fields.is_empty() {
            self.set_input_text("msg", t.text);
            self.panel_ui.followup = None;
            self.focus_input("msg", window, cx);
            self.toast(
                format!("Template '{}' inserted into the message box.", t.name),
                pal().cyan,
            );
        } else {
            self.panel_ui.tpl_fill = Some((t.name, fields));
            self.set_input_text("tplfill", "");
            self.focus_input("tplfill", window, cx);
        }
        cx.notify();
    }

    pub fn tpl_finish(&mut self, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, _fields)) = self.panel_ui.tpl_fill.clone() else {
            return;
        };
        let Some(t) = templates::load().into_iter().find(|t| t.name == name) else {
            self.panel_ui.tpl_fill = None;
            self.toast(format!("Template '{}' is gone.", name), pal().rose);
            cx.notify();
            return;
        };
        let words: Vec<String> = self
            .input_text("tplfill")
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let values = templates::parse_values(&words);
        match templates::fill(&t.text, &values) {
            Ok(text) => {
                self.panel_ui.tpl_fill = None;
                self.clear_input("tplfill");
                self.set_input_text("msg", text);
                if send {
                    self.panel_send(window, cx);
                } else {
                    self.focus_input("msg", window, cx);
                    cx.notify();
                }
            }
            Err(e) => {
                self.toast(
                    format!("{} · use name=value words, e.g. project=app", e),
                    pal().rose,
                );
                self.focus_input("tplfill", window, cx);
                cx.notify();
            }
        }
    }
}

/// PROMPT QUEUE panel editor state. `edit` is `(tab, prompt id)`.
#[derive(Default)]
pub struct QueueUi {
    /// Tab the composer text belongs to. Changing tab clears the editor.
    pub tab: Option<usize>,
    pub edit: Option<(usize, u64)>,
    /// Exact draft text from before the last local spelling fix.
    pub composer_undo: Option<String>,
    /// Exact pre-fix text while editing a queued row.
    pub edit_undo: Option<String>,
    /// First click on CLEAR arms it; second click deletes the tab's queue.
    pub clear_armed: bool,
}

/// AGENT MESSAGE panel conversation, compare, and template picker state (items 16, 18, 19).
#[derive(Default)]
pub struct PanelUi {
    pub panel: Panel,
    /// `(target, thread id)` when the next SEND is a follow-up in that thread.
    pub followup: Option<(String, String)>,
    pub compare_mode: bool,
    pub compare_targets: Vec<String>,
    pub compare: Option<CompareRun>,
    /// `(target, message id, thread id)` for each compare ask.
    pub compare_ids: Vec<(String, String, String)>,
    pub timeout_secs: u64,
    /// Template waiting for field values: `(name, fields)`.
    pub tpl_fill: Option<(String, Vec<String>)>,
}
