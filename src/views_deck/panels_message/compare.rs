//! AGENT MESSAGE compare card: one column per target with state, time and answer.

use super::super::*;

impl AppView {
    pub(super) fn panel_msg_compare(&mut self, mut col: Div, cx: &mut Context<Self>) -> Div {
        // Compare card: one column per target with its state, time, and answer.
        let p = pal();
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
        col
    }
}
