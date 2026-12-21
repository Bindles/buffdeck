//! AGENT MESSAGE conversation for the selected target (recent panel rows).

use super::super::*;
use super::PanelMsgCtx;

impl AppView {
    pub(super) fn panel_msg_conversation(
        &mut self,
        mut col: Div,
        ctx: &PanelMsgCtx<'_>,
        cx: &mut Context<Self>,
    ) -> Div {
        // Conversation for the selected target (item 16).
        let p = pal();
        let team_sel = ctx.team_sel.clone();
        let selected = ctx.selected.clone();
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
        col
    }
}
