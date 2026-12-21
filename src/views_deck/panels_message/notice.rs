//! AGENT MESSAGE last reply, drop or send error card and the empty hint.

use super::super::*;
use super::PanelMsgCtx;

impl AppView {
    pub(super) fn panel_msg_notice(
        &mut self,
        mut col: Div,
        ctx: &PanelMsgCtx<'_>,
        cx: &mut Context<Self>,
    ) -> Div {
        // Last reply, drop, or send error.
        let p = pal();
        let has_any = ctx.has_any;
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
        col
    }
}
