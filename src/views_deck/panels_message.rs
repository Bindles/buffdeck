//! DECK AGENT MESSAGE panel: the composer, target/thread rows, compare
//! mode and template picker.

use super::*;

impl AppView {
    pub(super) fn panel_message(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        self.sync_panel();
        self.panel_poll_compare();
        let targets = self.message_targets();
        // In-memory copy kept in step by the tick (once a second); no disk read
        // on each composer redraw.
        let teams_now = self.settings.teams.clone();
        let team_sel = self
            .msg_target
            .as_deref()
            .filter(|t| crate::teams::is_team_token(t))
            .map(|t| t.to_string());
        let has_any = !targets.is_empty() || !teams_now.is_empty();
        let selected = self
            .selected_message_target(&targets)
            .map(|t| t.target.clone());
        let mut col = div().flex().flex_col().gap_2().w_full().min_w_0();

        if !has_any {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("No logged-in account or online PC can receive a message yet. Log in to another account, or turn on SHARE ON LAN on this PC and on the other PC."),
            );
        } else {
            let compare_on = self.panel_ui.compare_mode;
            let mut chips = div().flex().flex_wrap().gap_1().flex_1().min_w_0();
            for t in &targets {
                let accent = if t.remote {
                    p.violet
                } else {
                    accent_for_slot(t.slot)
                };
                let in_compare = self.panel_ui.compare_targets.iter().any(|x| x == &t.target);
                let is_sel = if compare_on {
                    in_compare
                } else {
                    team_sel.is_none() && selected.as_deref() == Some(t.target.as_str())
                };
                let dot_col = if t.working {
                    p.lime
                } else if t.live {
                    accent
                } else {
                    p.faint
                };
                let target = t.target.clone();
                let label = t.label.clone();
                chips = chips.child(
                    div()
                        .id(format!("msg-target-{}", t.target))
                        .h(px(24.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(is_sel, |el| {
                            el.bg(hxa(accent, 0.14)).border_color(hxa(accent, 0.6))
                        })
                        .when(!is_sel, |el| {
                            el.bg(hx(p.bg_deep))
                                .border_color(hx(p.border))
                                .hover(|st| st.bg(hx(p.panel_hi)))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.panel_ui.compare_mode {
                                if let Some(pos) = this
                                    .panel_ui
                                    .compare_targets
                                    .iter()
                                    .position(|x| x == &target)
                                {
                                    this.panel_ui.compare_targets.remove(pos);
                                } else {
                                    this.panel_ui.compare_targets.push(target.clone());
                                }
                                cx.notify();
                            } else {
                                this.msg_target = Some(target.clone());
                                this.panel_ui.followup = None;
                                this.focus_input("msg", window, cx);
                            }
                        }))
                        .child(dot(dot_col, t.working))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
                                .text_color(hx(if is_sel { accent } else { p.text_soft }))
                                .whitespace_nowrap()
                                .child(label),
                        ),
                );
            }
            // Named teams from `buffdeck-msg team add` send one broadcast.
            for team in &teams_now {
                let tok = format!("@{}", team.name);
                let is_sel = !compare_on && team_sel.as_deref() == Some(tok.as_str());
                let accent = p.lime;
                let tok_click = tok.clone();
                let n = team.targets.len();
                chips = chips.child(
                    div()
                        .id(format!("msg-team-{}", team.name))
                        .h(px(24.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(is_sel, |el| {
                            el.bg(hxa(accent, 0.14)).border_color(hxa(accent, 0.6))
                        })
                        .when(!is_sel, |el| {
                            el.bg(hx(p.bg_deep))
                                .border_color(hx(p.border))
                                .hover(|st| st.bg(hx(p.panel_hi)))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.panel_ui.compare_mode {
                                let teams = crate::config::load_settings().teams;
                                match crate::teams::expand_token(&tok_click, &teams) {
                                    Ok(list) => {
                                        for t in list {
                                            if !this.panel_ui.compare_targets.contains(&t) {
                                                this.panel_ui.compare_targets.push(t);
                                            }
                                        }
                                    }
                                    Err(e) => this.toast(e, pal().rose),
                                }
                                cx.notify();
                            } else {
                                this.msg_target = Some(tok_click.clone());
                                this.panel_ui.followup = None;
                                this.focus_input("msg", window, cx);
                            }
                        }))
                        .child(dot(accent, false))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
                                .text_color(hx(if is_sel { accent } else { p.text_soft }))
                                .whitespace_nowrap()
                                .child(tok),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(8.5))
                                .text_color(hx(p.muted))
                                .child(format!("{}", n)),
                        ),
                );
            }
            let cmp_on = self.panel_ui.compare_mode;
            let cmp_btn = div()
                .id("msg-compare-toggle")
                .h(px(24.))
                .px(px(8.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .when(cmp_on, |el| {
                    el.bg(hxa(p.cyan, 0.14)).border_color(hxa(p.cyan, 0.6))
                })
                .when(!cmp_on, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|st| st.bg(hx(p.panel_hi)))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.panel_ui.compare_mode = !this.panel_ui.compare_mode;
                    if this.panel_ui.compare_mode && this.panel_ui.compare_targets.is_empty() {
                        let targets = this.message_targets();
                        if let Some(sel) = this.selected_message_target(&targets) {
                            let t = sel.target.clone();
                            this.panel_ui.compare_targets.push(t);
                        }
                    }
                    cx.notify();
                }))
                .child(icon(
                    IconName::Copy,
                    if cmp_on { p.cyan } else { p.muted },
                    11.,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.))
                        .text_color(hx(if cmp_on { p.cyan } else { p.muted }))
                        .child(if cmp_on {
                            format!("COMPARE · {}", self.panel_ui.compare_targets.len())
                        } else {
                            "COMPARE".to_string()
                        }),
                );
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(chips)
                    .child(cmp_btn),
            );
            if cmp_on {
                let cur = if self.panel_ui.timeout_secs == 0 {
                    compare::DEFAULT_TIMEOUT_SECS
                } else {
                    self.panel_ui.timeout_secs
                };
                let next = match cur {
                    60 => 120,
                    120 => 300,
                    _ => 60,
                };
                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            button_base(
                                "compare-timeout",
                                format!("TIMEOUT {}s", cur),
                                p.muted,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.panel_ui.timeout_secs = next;
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.faint))
                                .whitespace_normal()
                                .child("Pick two or more chips, then SEND asks each target once."),
                        ),
                );
            }
        }

        // Compare card: one column per target with its state, time, and answer.
        if let Some(run) = self.panel_ui.compare.clone() {
            let done = run.all_done();
            let mut head = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(section_label("COMPARE", p.cyan))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(run.summary_line()),
                );
            if !done {
                head = head.child(
                    button_base("compare-stop", "STOP", p.rose, false)
                        .on_click(cx.listener(|this, _, _, cx| this.panel_compare_stop(cx))),
                );
            }
            let md = run.markdown();
            head = head.child(
                button_base("compare-copy-all", "COPY ALL", p.muted, false).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(md.clone()));
                        this.toast("Copied the compare run as Markdown.", pal().cyan);
                        cx.notify();
                    },
                )),
            );
            let mut card = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(9.))
                .rounded(px(9.))
                .bg(hxa(p.cyan, 0.05))
                .border_1()
                .border_color(hxa(p.cyan, 0.3))
                .child(head)
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(format!("> {}", one_line(&run.prompt, 80))),
                );
            let mut row = div().flex().flex_wrap().gap_2().w_full();
            for col_c in &run.columns {
                let (cc, state_txt) = match col_c.state {
                    CompareState::Waiting => (p.amber, col_c.state.label().to_string()),
                    CompareState::Answered => (
                        p.lime,
                        format!(
                            "{} · {}",
                            col_c.state.label(),
                            fmt_elapsed(col_c.elapsed_ms)
                        ),
                    ),
                    CompareState::Failed | CompareState::NotSent => {
                        (p.rose, col_c.state.label().to_string())
                    }
                    CompareState::Cancelled => (p.muted, col_c.state.label().to_string()),
                };
                let target = col_c.target.clone();
                let answer = col_c.body_text();
                let body_col = match col_c.state {
                    CompareState::Answered => p.text,
                    CompareState::Failed | CompareState::NotSent => p.rose,
                    CompareState::Waiting | CompareState::Cancelled => p.muted,
                };
                let tid = self
                    .panel_ui
                    .compare_ids
                    .iter()
                    .find(|(t, _, _)| *t == col_c.target)
                    .map(|(_, _, tid)| tid.clone())
                    .unwrap_or_default();
                let chead = div()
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
                            .text_size(px(9.5))
                            .text_color(hx(p.text))
                            .truncate()
                            .child(one_line(&target, 20)),
                    )
                    .child(pill(state_txt.to_uppercase(), cc, 0.1, cc));
                let mut cbtns = div().flex().items_center().gap_1().w_full();
                let mut has_btns = false;
                if col_c.state == CompareState::Answered {
                    if let Some(txt) = run.copy_text(&target) {
                        let txt = txt.to_string();
                        let t_lbl = target.clone();
                        has_btns = true;
                        cbtns = cbtns.child(
                            button_base(format!("compare-copy-{}", target), "COPY", p.muted, false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(txt.clone()));
                                    this.toast(
                                        format!("Copied the answer from {}.", t_lbl),
                                        pal().cyan,
                                    );
                                    cx.notify();
                                })),
                        );
                    }
                    if !tid.is_empty() {
                        let t2 = target.clone();
                        let tid2 = tid.clone();
                        has_btns = true;
                        cbtns = cbtns.child(
                            button_base(
                                format!("compare-follow-{}", target),
                                "FOLLOW UP",
                                p.cyan,
                                false,
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.panel_ui.followup = Some((t2.clone(), tid2.clone()));
                                this.panel_ui.compare_mode = false;
                                this.msg_target = Some(t2.clone());
                                this.focus_input("msg", window, cx);
                                this.toast(
                                    format!("Follow-up goes in thread {}. Type a reply and press FOLLOW UP.", tid2),
                                    pal().cyan,
                                );
                                cx.notify();
                            })),
                        );
                    }
                }
                let mut ccol = div()
                    .flex_1()
                    .min_w(px(140.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(8.))
                    .rounded(px(8.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hxa(cc, 0.3))
                    .child(chead)
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(hx(body_col))
                            .whitespace_normal()
                            .child(one_line(&answer, 400)),
                    );
                if has_btns {
                    ccol = ccol.child(cbtns);
                }
                row = row.child(ccol);
            }
            card = card.child(row);
            col = col.child(card);
        }

        // Waiting strip, or the compose row.
        if let Some(w) = &self.msg_wait {
            let elapsed = ((now_ms() - w.started_ms).max(0) + 500) / 1000;
            let stop = button_base("msg-cancel", "HIDE", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.cancel_ui_message_wait(cx);
                },
            ));
            let pending_id = self
                .control
                .message_rows()
                .0
                .iter()
                .rev()
                .find(|r| {
                    self.msg_target
                        .as_deref()
                        .map(|t| t == r.target)
                        .unwrap_or(false)
                        || one_line(&r.preview, 56) == w.preview
                })
                .map(|r| r.id.clone());
            let cancel_pending = pending_id.map(|id| {
                button_base("msg-cancel-pending", "CANCEL", p.rose, false).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let r = this.control.handle_cancel(&id);
                        if r.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                            this.toast(format!("Cancelled #{}.", id), pal().amber);
                        } else {
                            let e = r
                                .get("error")
                                .and_then(|v| v.as_str())
                                .unwrap_or("could not cancel")
                                .to_string();
                            this.toast(e, pal().rose);
                        }
                        cx.notify();
                    },
                ))
            });
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hxa(p.amber, 0.08))
                    .border_1()
                    .border_color(hxa(p.amber, 0.35))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(dot(p.amber, true))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(p.amber))
                                    .truncate()
                                    .child(format!("WAITING FOR REPLY · {}s", elapsed)),
                            )
                            .when_some(cancel_pending, |el, b| el.child(b))
                            .child(stop),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .truncate()
                            .child(format!("to {} · \"{}\"", w.label, w.preview)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.faint))
                            .whitespace_normal()
                            .child("HIDE closes this strip only. The message stays pending (cancel it in FLEET → AGENT MESSAGES); a late reply still appears here."),
                    ),
            );
        } else if has_any {
            let send_label = if self.panel_ui.compare_mode {
                "COMPARE"
            } else if self.panel_ui.followup.is_some() {
                "FOLLOW UP"
            } else {
                "SEND"
            };
            let send = button_base("msg-send", send_label, p.cyan, true).on_click(cx.listener(
                |this, _, window, cx| {
                    this.panel_send(window, cx);
                },
            ));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(div().flex_1().min_w(px(80.)).child(self.input_box(
                        "msg",
                        "Ask a question or send a task…",
                        window,
                        cx,
                    )))
                    .child(send),
            );
            if let Some((ft, tid)) = &self.panel_ui.followup
                && (self.msg_target.as_deref() == Some(ft.as_str())
                    || selected.as_deref() == Some(ft.as_str()))
            {
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.cyan))
                        .truncate()
                        .child(format!(
                            "FOLLOW-UP in thread {} to {} · SEND adds to the same thread",
                            tid, ft
                        )),
                );
            }
            if let Some(tok) = team_sel.as_deref() {
                let n = teams_now
                    .iter()
                    .find(|tm| format!("@{}", tm.name) == tok)
                    .map(|tm| tm.targets.len())
                    .unwrap_or(0);
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .truncate()
                        .child(format!(
                            "TO {} · broadcast to {} target{} · Enter sends",
                            tok,
                            n,
                            if n == 1 { "" } else { "s" }
                        )),
                );
            } else if let Some(sel) = self.selected_message_target(&targets) {
                let state = if sel.working {
                    "working"
                } else if sel.live {
                    "live · idle"
                } else if sel.remote {
                    "on LAN · starts its tab if needed"
                } else {
                    "no session · starts its tab"
                };
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .truncate()
                        .child(format!("TO {} · {} · Enter sends", sel.label, state)),
                );
                // Budget warning line (item 20): the send is still allowed.
                if self.settings.budgets.warn_before_send && !sel.remote {
                    let b = &self.settings.budgets;
                    let per_limit = b.daily_limit(sel.slot);
                    if per_limit.is_some() || b.daily_tokens.is_some() {
                        let (daily, per, _) = self.budget_usage();
                        let over = if per_limit.is_some() {
                            crate::budgets::warn_over_budget(
                                per.get(sel.slot).copied().unwrap_or(0),
                                per_limit,
                            )
                        } else {
                            crate::budgets::warn_over_budget(daily, b.daily_tokens)
                        };
                        if over {
                            col = col.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.amber))
                                    .truncate()
                                    .child("DAILY BUDGET REACHED · send is still allowed"),
                            );
                        }
                    }
                }
            }
        }

        // Last reply, drop, or send error.
        if let Some(r) = &self.msg_reply {
            let (accent, title) = match r.outcome {
                MsgOutcome::Reply => (p.lime, if r.auto { "AUTO-REPLY" } else { "REPLY" }),
                MsgOutcome::NoReplyYet => (p.amber, "NO REPLY YET"),
                MsgOutcome::Error => (p.rose, "NOT SENT"),
            };
            let close = panel_btn(
                "msg-result-clear".to_string(),
                hxa(p.text, 0.07),
                true,
                icon(IconName::X, p.muted, 11.),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.msg_reply = None;
                cx.notify();
            }));
            // Replies from this PC show the short label ("Bindles6/a3") instead of
            // "this-pc-name/Bindles6/a3", so the header is not cut off.
            let from_short: &str = if self.settings.machine_name.is_empty() {
                r.from.as_str()
            } else {
                r.from
                    .strip_prefix(&format!("{}/", self.settings.machine_name))
                    .unwrap_or(r.from.as_str())
            };
            let head_text = if r.outcome == MsgOutcome::Reply && !from_short.is_empty() {
                format!("{} · FROM {}", title, one_line(from_short, 36))
            } else if r.outcome == MsgOutcome::Reply {
                format!("{} · FROM {}", title, one_line(&r.target_label, 26))
            } else {
                format!("{} · TO {}", title, one_line(&r.target_label, 26))
            };
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hxa(accent, 0.07))
                    .border_1()
                    .border_color(hxa(accent, 0.32))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(dot(accent, r.outcome == MsgOutcome::Reply))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(9.5))
                                    .text_color(hx(accent))
                                    .truncate()
                                    .child(head_text),
                            )
                            .child(close),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_size(px(11.5))
                            .text_color(hx(if r.outcome == MsgOutcome::Reply {
                                p.text
                            } else {
                                accent
                            }))
                            .whitespace_normal()
                            .child(r.text.clone()),
                    ),
            );
        } else if self.msg_wait.is_none() && has_any {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("Sent messages show in MESSAGES and FLEET → AGENT MESSAGES: waiting (CANCEL), dropped (RETRY), and recent replies saved to messages.json."),
            );
        }

        // Conversation for the selected target (item 16).
        let conv_target = if team_sel.is_none() {
            selected.clone()
        } else {
            None
        };
        if let Some(tgt) = conv_target {
            let rows: Vec<PanelRow> = self
                .panel_ui
                .panel
                .rows_for(&tgt)
                .iter()
                .rev()
                .take(6)
                .rev()
                .map(|r| (*r).clone())
                .collect();
            if !rows.is_empty() {
                let mut conv = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(section_label("CONVERSATION", p.muted));
                for row in rows {
                    let (accent, state_txt) = match row.state {
                        RowState::Waiting => (p.amber, "WAITING".to_string()),
                        RowState::Answered => (
                            p.lime,
                            format!("ANSWERED · {}", fmt_elapsed(row.elapsed_ms)),
                        ),
                        RowState::Dropped => (p.rose, format!("DROPPED · {}", row.error)),
                        RowState::Cancelled => (p.rose, "CANCELLED BY SENDER".to_string()),
                    };
                    let mut head = div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(dot(accent, row.state == RowState::Waiting))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.))
                                .text_color(hx(accent))
                                .truncate()
                                .child(state_txt),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(8.5))
                                .text_color(hx(p.faint))
                                .child(fmt_ago(row.at_ms)),
                        );
                    if row.state == RowState::Waiting {
                        let id = row.id.clone();
                        head = head.child(
                            button_base(
                                format!("panel-cancel-{}", row.id),
                                "CANCEL",
                                p.rose,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    let r = this.control.handle_cancel(&id);
                                    if r.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                                        this.toast(format!("Cancelled #{}.", id), pal().amber);
                                    } else {
                                        let e = r
                                            .get("error")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("could not cancel")
                                            .to_string();
                                        this.toast(e, pal().rose);
                                    }
                                    cx.notify();
                                },
                            )),
                        );
                    } else if row.state == RowState::Answered
                        && let Some(tid) = row.thread_id.clone().filter(|t| !t.is_empty())
                    {
                        let t2 = tgt.clone();
                        head = head.child(
                            button_base(format!("panel-follow-{}", row.id), "FOLLOW UP", p.cyan, false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.panel_ui.followup = Some((t2.clone(), tid.clone()));
                                    this.panel_ui.compare_mode = false;
                                    this.msg_target = Some(t2.clone());
                                    this.focus_input("msg", window, cx);
                                    this.toast(
                                        format!("Follow-up goes in thread {}. Type a reply and press FOLLOW UP.", tid),
                                        pal().cyan,
                                    );
                                    cx.notify();
                                })),
                        );
                    }
                    let mut item = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .p(px(8.))
                        .rounded(px(8.))
                        .bg(hxa(accent, 0.06))
                        .border_1()
                        .border_color(hxa(accent, 0.25))
                        .child(head)
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(format!("> {}", one_line(&row.prompt, 80))),
                        );
                    if !row.answer.is_empty() {
                        item = item.child(
                            div()
                                .text_size(px(11.))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .child(one_line(&row.answer, 260)),
                        );
                    }
                    if matches!(row.state, RowState::Dropped | RowState::Cancelled) {
                        item = item.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.rose))
                                .whitespace_normal()
                                .child(row.error.clone()),
                        );
                    }
                    conv = conv.child(item);
                }
                col = col.child(conv);
            }
        }

        // Prompt templates (item 18).
        let tpls = templates::load();
        if let Some((name, fields)) = self.panel_ui.tpl_fill.clone() {
            let hints: Vec<String> = fields.iter().map(|f| format!("{{{{{}}}}}", f)).collect();
            let mut fill = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(9.))
                .rounded(px(9.))
                .bg(hxa(p.violet, 0.07))
                .border_1()
                .border_color(hxa(p.violet, 0.35))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.violet))
                        .whitespace_normal()
                        .child(format!(
                            "TEMPLATE {} · fill {} as name=value words (e.g. project=app)",
                            name,
                            hints.join(" ")
                        )),
                )
                .child(self.input_box("tplfill", "project=app branch=main", window, cx));
            let insert = button_base("tpl-insert", "INSERT", p.muted, false)
                .on_click(cx.listener(|this, _, window, cx| this.tpl_finish(false, window, cx)));
            let send = button_base("tpl-send", "SEND", p.cyan, true)
                .on_click(cx.listener(|this, _, window, cx| this.tpl_finish(true, window, cx)));
            let cancel = button_base("tpl-cancel", "CANCEL", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.panel_ui.tpl_fill = None;
                    this.clear_input("tplfill");
                    cx.notify();
                },
            ));
            fill = fill.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(insert)
                    .child(send)
                    .child(cancel),
            );
            col = col.child(fill);
        } else if !tpls.is_empty() && has_any {
            let mut chips = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .w_full()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .child("TEMPLATES"),
                );
            for t in &tpls {
                let name = t.name.clone();
                let has_fields = !templates::fields(&t.text).is_empty();
                let label = if has_fields {
                    format!("{} …", t.name)
                } else {
                    t.name.clone()
                };
                chips =
                    chips.child(
                        div()
                            .id(format!("tpl-chip-{}", t.name))
                            .h(px(22.))
                            .px(px(7.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .border_1()
                            .border_color(hxa(p.violet, 0.3))
                            .bg(hxa(p.violet, 0.06))
                            .hover(|s| s.bg(hxa(p.violet, 0.16)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.tpl_open(&name, window, cx)
                            }))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.violet))
                                    .child(label),
                            ),
                    );
            }
            col = col.child(chips);
        }

        col.into_any_element()
    }
}
