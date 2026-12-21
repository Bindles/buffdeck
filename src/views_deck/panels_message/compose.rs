//! AGENT MESSAGE waiting strip and compose row.

use super::super::*;
use super::PanelMsgCtx;

impl AppView {
    pub(super) fn panel_msg_compose(
        &mut self,
        mut col: Div,
        ctx: &PanelMsgCtx<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        // Waiting strip, or the compose row.
        let p = pal();
        let targets = ctx.targets;
        let teams_now = ctx.teams_now;
        let team_sel = ctx.team_sel.clone();
        let selected = ctx.selected.clone();
        let has_any = ctx.has_any;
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
            } else if let Some(sel) = self.selected_message_target(targets) {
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
        col
    }
}
