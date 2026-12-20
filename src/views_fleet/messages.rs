//! FLEET agent messages card and its row helper.

use super::*;

impl AppView {
    /// One row in the AGENT MESSAGES card: waiting (CANCEL), dropped (RETRY), or answered.
    pub(super) fn msg_row(
        &self,
        r: &crate::control::MsgRow,
        accent: u32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let state = r.state;
        // On this PC's card, show "Bindles6/a3" instead of "<pc-name>/Bindles6/a3".
        let from_show: &str = if self.settings.machine_name.is_empty() {
            r.from.as_str()
        } else {
            r.from
                .strip_prefix(&format!("{}/", self.settings.machine_name))
                .unwrap_or(r.from.as_str())
        };
        let waiting = state == crate::control::MsgState::Waiting;
        let dropped = state == crate::control::MsgState::Dropped;
        let answered = state == crate::control::MsgState::Answered;
        let queued = r.queued;
        let state_txt = if waiting {
            if queued {
                format!("QUEUED {}", age_short(r.age_ms))
            } else {
                format!("WAITING {}", age_short(r.age_ms))
            }
        } else if dropped {
            format!("DROPPED {}", age_short(r.age_ms))
        } else {
            format!("ANSWERED {}", age_short(r.age_ms))
        };
        let action: Option<AnyElement> = if waiting {
            let id = r.id.clone();
            let cancel = row_action(format!("msg-cancel-{}", r.id), "CANCEL", p.muted).on_click(
                cx.listener(move |this, _, _, cx| {
                    let res = this.control.handle_cancel(&id);
                    if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        this.toast(format!("Cancelled #{}", id), pal().amber);
                    } else {
                        let e = res
                            .get("error")
                            .and_then(|e| e.as_str())
                            .unwrap_or("could not cancel the message")
                            .to_string();
                        this.toast(e, pal().rose);
                    }
                    cx.notify();
                }),
            );
            let mut wrap = div().flex().items_center().gap_1().child(cancel);
            if queued {
                let sid = r.id.clone();
                wrap = wrap.child(
                    row_action(format!("msg-send-now-{}", r.id), "SEND NOW", p.cyan).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let res = this.control.handle_send_now(&sid);
                            if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                                this.toast(format!("Sending #{} now", sid), pal().cyan);
                            } else {
                                let e = res
                                    .get("error")
                                    .and_then(|e| e.as_str())
                                    .unwrap_or("could not send the message now")
                                    .to_string();
                                this.toast(e, pal().rose);
                            }
                            cx.notify();
                        }),
                    ),
                );
            }
            Some(wrap.into_any_element())
        } else if dropped && r.retryable {
            let id = r.id.clone();
            Some(
                row_action(format!("msg-retry-{}", r.id), "RETRY", p.cyan)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let res = this.control.handle_retry(&id);
                        if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                            let new_id = res
                                .get("id")
                                .and_then(|s| s.as_str())
                                .unwrap_or("")
                                .to_string();
                            this.toast(format!("Retrying #{} as #{}", id, new_id), pal().cyan);
                        } else {
                            let e = res
                                .get("error")
                                .and_then(|e| e.as_str())
                                .unwrap_or("could not retry the message")
                                .to_string();
                            this.toast(e, pal().rose);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            )
        } else {
            None
        };
        let note = match state {
            crate::control::MsgState::Waiting => {
                format!("{} · \"{}\"", r.note, one_line(&r.preview, 88))
            }
            crate::control::MsgState::Dropped => {
                format!("{} · \"{}\"", r.note, one_line(&r.preview, 88))
            }
            crate::control::MsgState::Answered => {
                format!(
                    "{} · {}",
                    if r.auto { "auto-reply" } else { "reply" },
                    r.note
                )
            }
        };
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .w_full()
            .min_w_0()
            .py(px(5.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .min_w_0()
                    .child(if waiting {
                        dot(accent, true)
                    } else {
                        dot(accent, false)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .truncate()
                            .child(format!("{} → {}", from_show, r.target)),
                    )
                    .child(pill(state_txt, accent, 0.1, accent))
                    .when(r.files > 0, |el| {
                        el.child(pill(
                            format!("{} FILE{}", r.files, if r.files == 1 { "" } else { "S" }),
                            p.cyan,
                            0.1,
                            p.cyan,
                        ))
                    })
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.faint))
                            .child(format!("#{}", r.id)),
                    )
                    .when_some(action, |el, a| el.child(a)),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(10.5))
                    .text_color(hx(if waiting { p.text_soft } else { accent }))
                    .whitespace_normal()
                    .child(note),
            )
            .when(answered, |el| {
                el.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(format!("was: \"{}\"", one_line(&r.preview, 88))),
                )
            })
            .into_any_element()
    }

    /// Small card: agent messages waiting for a reply, dropped ones, and recent replies.
    pub(super) fn messages_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let (pending, dropped) = self.control.message_rows();
        let answered = self.control.log_rows();
        let waiting_col = if pending.is_empty() { p.muted } else { p.amber };
        let dropped_col = if dropped.is_empty() { p.muted } else { p.rose };
        let answered_col = if answered.is_empty() { p.muted } else { p.lime };

        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .min_w_0()
            .child(icon(IconName::MessageSquare, p.cyan, 14.))
            .child(section_label("AGENT MESSAGES", p.text_soft))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .truncate()
                    .child("waiting for a reply, dropped messages, and recent replies saved to messages.json"),
            )
            .child(pill(
                format!("{} WAITING", pending.len()),
                waiting_col,
                0.1,
                waiting_col,
            ))
            .child(pill(
                format!("{} DROPPED", dropped.len()),
                dropped_col,
                0.1,
                dropped_col,
            ))
            .child(pill(
                format!("{} REPLIES", answered.len()),
                answered_col,
                0.1,
                answered_col,
            ));

        let mut body = div().flex().flex_col().gap_1().w_full().min_w_0();

        if pending.is_empty() && dropped.is_empty() && answered.is_empty() {
            body = body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(p.muted))
                    .child("No agent messages yet. Send one from DECK → AGENT MESSAGE, or let Buffy talk to other accounts."),
            );
        }

        const SHOW: usize = 5;
        if !pending.is_empty() {
            body = body.child(div().pt(px(4.)).child(section_label(
                "WAITING FOR A REPLY · CANCEL TO STOP",
                p.amber,
            )));
            for r in pending.iter().take(SHOW) {
                body = body.child(self.msg_row(r, p.amber, cx));
            }
            if pending.len() > SHOW {
                body = body.child(more_messages(pending.len() - SHOW, "waiting", cx));
            }
        }
        if !dropped.is_empty() {
            body = body.child(
                div()
                    .pt(px(4.))
                    .child(section_label("DROPPED · RETRY TO SEND AGAIN", p.rose)),
            );
            for r in dropped.iter().take(SHOW) {
                body = body.child(self.msg_row(r, p.rose, cx));
            }
            if dropped.len() > SHOW {
                body = body.child(more_messages(dropped.len() - SHOW, "dropped", cx));
            }
        }
        if !answered.is_empty() {
            body = body.child(div().pt(px(4.)).child(section_label(
                "RECENT REPLIES · SAVED IN messages.json",
                p.lime,
            )));
            for r in answered.iter().take(SHOW) {
                body = body.child(self.msg_row(r, p.lime, cx));
            }
            if answered.len() > SHOW {
                body = body.child(more_messages(
                    answered.len() - SHOW,
                    "replies in the log",
                    cx,
                ));
            }
        }

        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                165.,
                linear_color_stop(hsa(p.panel, 0.96), 0.),
                linear_color_stop(
                    hsa(
                        if !dropped.is_empty() {
                            p.rose
                        } else if !pending.is_empty() {
                            p.amber
                        } else {
                            p.cyan
                        },
                        0.08,
                    ),
                    1.,
                ),
            ))
            .border_1()
            .border_color(if !dropped.is_empty() {
                hxa(p.rose, 0.42)
            } else if !pending.is_empty() {
                hxa(p.amber, 0.42)
            } else {
                hxa(p.cyan, 0.26)
            })
            .child(header)
            .child(body)
            .into_any_element()
    }
}
