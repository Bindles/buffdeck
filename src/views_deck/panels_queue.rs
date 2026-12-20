//! DECK PROMPT QUEUE panel: removed-prompt recovery rows and the opt-in
//! queue editor (edit, reorder, delete, hold/resume, local spell fix).

use super::*;

impl AppView {
    // ------------------------------------------------------------------ panel: agent message

    /// Compose box: ask a logged-in account or online PC and show the reply.
    /// Saved prompts removed without being sent, with one-click restore.
    /// Shown in the PROMPT QUEUE panel whether the queue is on or off.
    pub(super) fn panel_queue_recovery(
        &mut self,
        accent: u32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        if self.queue_recovery.is_empty() {
            return div().into_any_element();
        }
        let total = self.queue_recovery.len();
        let latest_batch = self.queue_recovery[0].batch;
        let latest_count = self
            .queue_recovery
            .iter()
            .filter(|e| e.batch == latest_batch)
            .count();
        let target_name = self.tab_name(self.active_tab_idx());
        let rows: Vec<(usize, crate::queue::RemovedPrompt)> = self
            .queue_recovery
            .iter()
            .take(5)
            .cloned()
            .enumerate()
            .collect();
        let latest_label = if latest_count == 1 {
            "RESTORE".to_string()
        } else {
            format!("RESTORE {}", latest_count)
        };
        let mut col = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .p(px(7.))
            .rounded(px(8.))
            .bg(hxa(p.amber, 0.06))
            .border_1()
            .border_color(hxa(p.amber, 0.3))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.))
                            .text_color(hx(p.amber))
                            .child(format!("RECENTLY REMOVED · {} saved", total)),
                    )
                    .child(
                        queue_btn(
                            "queue-recovery-restore-last".to_string(),
                            latest_label,
                            p.lime,
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.queue_recovery_restore_latest(cx);
                        })),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(format!(
                        "Cleared, deleted, or closed-tab prompts are kept here. RESTORE puts them back in {}.",
                        target_name
                    )),
            );
        for (idx, entry) in rows {
            let mut meta = String::new();
            if !entry.tab.is_empty() {
                meta.push_str(&entry.tab);
            }
            if !entry.reason.is_empty() {
                if !meta.is_empty() {
                    meta.push_str(" · ");
                }
                meta.push_str(&entry.reason);
            }
            if entry.removed_at > 0 {
                if !meta.is_empty() {
                    meta.push_str(" · ");
                }
                meta.push_str(&fmt_ago(entry.removed_at));
            }
            let restore = queue_btn(
                format!("queue-recovery-restore-{}", idx),
                "RESTORE",
                accent,
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.queue_recovery_restore(idx, cx);
            }));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.text))
                                    .child(one_line(&entry.text, 80)),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(8.))
                                    .text_color(hx(p.faint))
                                    .child(meta),
                            ),
                    )
                    .child(restore),
            );
        }
        if total > 5 {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.))
                    .text_color(hx(p.faint))
                    .child(format!("+{} older saved prompt(s)", total - 5)),
            );
        }
        col = col.child(
            div().flex().justify_end().w_full().child(
                queue_btn(
                    "queue-recovery-dismiss".to_string(),
                    "DISMISS",
                    p.muted,
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.queue_recovery_dismiss(cx);
                })),
            ),
        );
        col.into_any_element()
    }

    /// PROMPT QUEUE: opt-in Desktop-style queue for the active chat tab.
    /// Edit, reorder, delete, hold/resume, and local spelling fix with free undo.
    pub(super) fn panel_queue(
        &mut self,
        tab: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        if self.incognito_tabs.is_set(tab) {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(pill("INCOGNITO", p.violet, 0.16, p.violet))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.violet))
                                .child("NO PROMPT QUEUE"),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child("Incognito chats never use BuffDeck's prompt queue. Type directly in the terminal: nothing is queued, saved, or sent after a turn. Closing this tab drops its BuffDeck mark. The CLI's own chat files stay on disk."),
                )
                .into_any_element();
        }
        // The editor is reset to the active tab from the tick and queue
        // actions (`queue_editor_sync_tab`), never during render, so a hidden
        // or collapsed panel cannot keep a stale editor either.
        let enabled = self.settings.queue_enabled;
        let plan_on = self.plan_ui.is_plan(tab);
        let items = self.prompt_queues[tab].items.clone();
        let paused = self.prompt_queues[tab].paused;
        let count = items.len();
        let editing = self
            .queue_ui
            .edit
            .filter(|(t, _)| *t == tab)
            .map(|(_, id)| id);
        let accent = accent_for_slot(tab_account(tab));
        let mut col = div().flex().flex_col().gap_2().w_full().min_w_0();

        if !enabled {
            col = col
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child("Off. Tabs keep normal terminal typing — type in the terminal as usual."),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .whitespace_normal()
                        .child("Opt-in queue: add prompts while a turn runs; each one waits and sends only after the current turn ends. Edit, reorder, delete, and local spell fix with free UNDO."),
                );
            if count > 0 {
                col = col.child(
                    div()
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .bg(hxa(p.amber, 0.08))
                        .border_1()
                        .border_color(hxa(p.amber, 0.35))
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.amber))
                        .child(format!(
                            "{} held prompt{} saved. Turn the queue on to send them.",
                            count,
                            if count == 1 { "" } else { "s" }
                        )),
                );
            }
            let btn = button_base(
                "queue-enable",
                if count > 0 {
                    "ENABLE & SEND"
                } else {
                    "ENABLE QUEUE"
                },
                accent,
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.queue_enable(true, cx);
            }));
            col = col.child(div().flex().w_full().child(btn));
            col = col.child(self.panel_queue_recovery(accent, cx));
            return col.into_any_element();
        }

        // Header row: active tab state + HOLD/RESUME + disable.
        let live = self.live.get(tab).and_then(|l| l.as_ref());
        let alive = live.is_some_and(|l| l.session.alive());
        let working = live.is_some_and(|l| l.working && l.session.alive());
        let signing_in = live.is_some_and(|l| l.login_screen || l.plain_login);
        let state_text = if !alive {
            "NO SESSION · waits for this tab to start".to_string()
        } else if signing_in {
            "SIGN-IN · waits for login".to_string()
        } else if paused {
            "ON HOLD · prompts wait until RESUME".to_string()
        } else if working {
            "WORKING · next prompt waits for this turn".to_string()
        } else {
            "READY · sends the next prompt after a turn ends".to_string()
        };
        let state_color = if paused {
            p.amber
        } else if working {
            p.lime
        } else if alive {
            accent
        } else {
            p.muted
        };
        let pause_label = if paused { "RESUME" } else { "HOLD" };
        let pause_color = if paused { p.lime } else { p.amber };
        let mut hold_btn = queue_btn("queue-pause".to_string(), pause_label, pause_color, true);
        hold_btn = hold_btn.on_click(cx.listener(|this, _, _, cx| {
            this.queue_toggle_pause(cx);
        }));
        let off_btn = queue_btn("queue-disable".to_string(), "OFF", p.muted, true).on_click(
            cx.listener(|this, _, _, cx| {
                this.queue_enable(false, cx);
            }),
        );
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .child(dot(state_color, working && !paused))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.5))
                        .text_color(hx(state_color))
                        .child(format!(
                            "{}/{} · {}",
                            count,
                            crate::queue::MAX_QUEUE_ITEMS,
                            self.tab_name(tab)
                        )),
                )
                .child(hold_btn)
                .child(off_btn),
        );
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(state_text),
        );

        // Editing banner.
        if let Some(eid) = editing {
            let cancel = queue_btn("queue-edit-cancel".to_string(), "CANCEL", p.muted, true)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.queue_cancel_edit(window, cx);
                }));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(px(7.))
                    .bg(hxa(p.cyan, 0.08))
                    .border_1()
                    .border_color(hxa(p.cyan, 0.35))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.cyan))
                            .child(format!("EDITING #{eid} · stays in the same place")),
                    )
                    .child(cancel),
            );
        }

        // Queue rows: edit, reorder, spell fix + free undo, delete.
        if items.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Nothing queued. Type a prompt below and press Enter. While a turn runs, prompts wait here — they never interrupt the current turn."),
            );
        } else {
            let mut list = div()
                .id("queue-list")
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .max_h(px(188.))
                .overflow_y_scroll();
            let total = items.len();
            for (idx, item) in items.iter().enumerate() {
                let id = item.id;
                let is_next = idx == 0 && !paused;
                let is_editing = editing == Some(id);
                let mut row = div()
                    .id(format!("queue-row-{}", id))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(7.))
                    .rounded(px(8.))
                    .bg(if is_editing {
                        hxa(p.cyan, 0.08)
                    } else {
                        hx(p.bg_deep)
                    })
                    .border_1()
                    .border_color(if is_editing {
                        hxa(p.cyan, 0.5)
                    } else {
                        hx(p.border)
                    });
                let mut top = div().flex().items_center().gap_1().w_full().child(
                    div()
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.))
                        .text_color(hx(if is_editing { p.cyan } else { p.muted }))
                        .child(format!("{}.", idx + 1)),
                );
                if is_next {
                    top = top.child(
                        div()
                            .px(px(4.))
                            .rounded(px(4.))
                            .bg(hxa(p.lime, 0.12))
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(8.))
                            .text_color(hx(p.lime))
                            .child("NEXT"),
                    );
                }
                if item.undo.is_some() {
                    top = top.child(
                        div()
                            .px(px(4.))
                            .rounded(px(4.))
                            .bg(hxa(p.cyan, 0.12))
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(8.))
                            .text_color(hx(p.cyan))
                            .child("FIXED"),
                    );
                }
                top = top.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text))
                        .child(one_line(&item.text, 100)),
                );
                row = row.child(top);

                let mut btns = div().flex().items_center().gap_1().w_full();
                let mut up = queue_btn(format!("queue-up-{}", id), "UP", p.cyan, idx > 0);
                if idx > 0 {
                    up = up.on_click(cx.listener(move |this, _, _, cx| {
                        this.queue_move(id, -1, cx);
                    }));
                }
                let mut down = queue_btn(
                    format!("queue-down-{}", id),
                    "DOWN",
                    p.cyan,
                    idx + 1 < total,
                );
                if idx + 1 < total {
                    down = down.on_click(cx.listener(move |this, _, _, cx| {
                        this.queue_move(id, 1, cx);
                    }));
                }
                let fix_btn = queue_btn(format!("queue-fix-{}", id), "FIX", p.cyan, true).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.queue_fix_item(id, cx);
                    }),
                );
                btns = btns.child(up).child(down).child(fix_btn);
                if item.undo.is_some() {
                    let undo_btn = queue_btn(format!("queue-undo-{}", id), "UNDO", p.lime, true)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.queue_undo_item(id, cx);
                        }));
                    btns = btns.child(undo_btn);
                }
                let edit_btn = queue_btn(format!("queue-edit-{}", id), "EDIT", p.violet, true)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.queue_edit(id, window, cx);
                    }));
                let del_btn = queue_btn(format!("queue-del-{}", id), "DELETE", p.rose, true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.queue_delete(id, cx);
                    }));
                row = row.child(btns.child(edit_btn).child(del_btn));
                list = list.child(row);
            }
            col = col.child(list);
        }

        // Composer: Enter adds (or saves an edit). Local spelling fix + free undo.
        let primary_label = if editing.is_some() { "SAVE" } else { "ADD" };
        let submit = button_base("queue-add", primary_label, accent, true).on_click(cx.listener(
            |this, _, window, cx| {
                this.queue_submit(window, cx);
            },
        ));
        let placeholder = if editing.is_some() {
            "Edit prompt text…"
        } else {
            "Type a prompt, press Enter to queue…"
        };
        if plan_on {
            // PLAN mode: keep prompts from skipping the read-only PLAN wrapper
            // in the DECK queue composer; send them from VISUAL CHAT or switch.
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .p(px(8.))
                    .rounded(px(8.))
                    .bg(hxa(p.amber, 0.08))
                    .border_1()
                    .border_color(hxa(p.amber, 0.35))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.amber))
                            .whitespace_normal()
                            .child("PLAN mode is on for this chat. Queue input is paused here so prompts cannot skip the read-only PLAN wrapper; type in VISUAL CHAT or switch to BUILD."),
                    )
                    .child(
                        button_base("deck-plan-mode-build", "SWITCH TO BUILD", p.lime, true)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_plan_mode(tab, crate::plan::PlanMode::Build, cx);
                            })),
                    ),
            );
        } else {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(div().flex_1().min_w(px(70.)).child(self.input_box(
                        "queue",
                        placeholder,
                        window,
                        cx,
                    )))
                    .child(submit),
            );
        }
        let can_undo = if editing.is_some() {
            self.queue_ui.edit_undo.is_some()
        } else {
            self.queue_ui.composer_undo.is_some()
        };
        let fix_draft = queue_btn("queue-fix-draft".to_string(), "FIX SPELLING", p.cyan, true)
            .on_click(cx.listener(|this, _, _, cx| this.queue_fix_composer(cx)));
        let draft_ready = editing.is_none() && !self.input_text("queue").trim().is_empty();
        // AI ASSIST sends the draft to the brain account; it only works when
        // that CLI account is signed in. Say why when the button is off.
        let brain_acct = self.brain_account_index();
        let brain_profile = self.profiles.get(brain_acct);
        let brain_signed = brain_profile.is_some_and(|pr| pr.logged_in);
        let any_signed = self.profiles.iter().any(|pr| pr.logged_in);
        let can_assist = draft_ready && brain_signed;
        let assist_hint: Option<String> = if !brain_signed {
            if !any_signed {
                Some("AI ASSIST is off: no CLI account is signed in.".to_string())
            } else {
                let name = brain_profile
                    .map(|pr| pr.name.clone())
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| format!("Account {}", brain_acct + 1));
                Some(format!(
                    "AI ASSIST is off: {} is not signed in. Sign in to it or pick another brain account.",
                    name
                ))
            }
        } else if editing.is_some() {
            Some("Save or cancel the edit before using AI ASSIST.".to_string())
        } else if !draft_ready {
            Some("Type a rough prompt, then click AI ASSIST.".to_string())
        } else {
            None
        };
        let mut assist_draft = queue_btn(
            "queue-assist".to_string(),
            "AI ASSIST",
            p.violet,
            can_assist,
        );
        if can_assist {
            assist_draft = assist_draft.on_click(cx.listener(|this, _, window, cx| {
                this.queue_assist(window, cx);
            }));
        }
        let mut undo_draft = queue_btn("queue-undo-draft".to_string(), "UNDO", p.lime, can_undo);
        if can_undo {
            undo_draft = undo_draft.on_click(cx.listener(|this, _, _, cx| {
                this.queue_undo_composer(cx);
            }));
        }
        let mut tool_row = div().flex().items_center().gap_1().w_full().flex_wrap();
        tool_row = tool_row
            .child(fix_draft)
            .child(assist_draft)
            .child(undo_draft);
        if let Some(hint) = assist_hint {
            let hint_color = if !brain_signed { p.amber } else { p.muted };
            tool_row = tool_row.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(hint_color))
                    .whitespace_normal()
                    .child(hint),
            );
        }
        if items.len() > 1 {
            let fix_all = queue_btn("queue-fix-all".to_string(), "FIX ALL", p.cyan, true)
                .on_click(cx.listener(|this, _, _, cx| this.queue_fix_all(cx)));
            tool_row = tool_row.child(fix_all);
        }
        if !items.is_empty() {
            let clear_label = if self.queue_ui.clear_armed {
                "CONFIRM CLEAR"
            } else {
                "CLEAR"
            };
            let clear = queue_btn("queue-clear".to_string(), clear_label, p.amber, true)
                .on_click(cx.listener(|this, _, _, cx| this.queue_clear_click(cx)));
            tool_row = tool_row.child(clear);
        }
        col = col.child(tool_row);
        col = col.child(self.panel_queue_recovery(accent, cx));
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(8.5))
                .text_color(hx(p.faint))
                .whitespace_normal()
                .child(
                    "Waits for the current turn to finish, then sends the top prompt. Spell fix is local (no API or model use); UNDO restores the exact earlier text for free. AI ASSIST hands your draft to the brain account: it shapes up to 3 concrete prompts and queues them here.",
                ),
        );
        col.into_any_element()
    }
}
