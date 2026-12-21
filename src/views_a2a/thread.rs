use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::style::{kind_color, priority_color, short_date};
use crate::a2a::{Snapshot, ThreadRow, preview, short_id};
use crate::app::AppView;
use crate::theme::{hsa, hx, hxa, pal};
use crate::widgets::*;

impl AppView {
    pub(super) fn render_a2a_thread(
        &self,
        snap: &Snapshot,
        t: &ThreadRow,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let msgs = snap.thread_messages(&t.id);
        let kc = kind_color(&t.kind, &p);
        let pc = priority_color(&t.priority, &p);
        let root_copy = t.id.clone();
        let copy_btn = button_base("a2a-copy-id", "COPY ID", p.muted, false).on_click(cx.listener(
            move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(root_copy.clone()));
                this.toast(format!("Copied message id {}", root_copy), pal().cyan);
                cx.notify();
            },
        ));

        // An open ask/task to me, or the newest message from another agent.
        let action_msg = msgs
            .iter()
            .rev()
            .find(|m| snap.is_open(&m.id))
            .or_else(|| {
                msgs.iter()
                    .rev()
                    .find(|m| m.from != snap.agent && (m.to == snap.agent || m.to == "all"))
            })
            .copied();

        let mut actions = div().flex().items_center().gap_2().flex_wrap();
        if let Some(m) = action_msg {
            let ack_id = m.id.clone();
            let done_id = m.id.clone();
            actions = actions
                .child(
                    button_base("a2a-ack", "ACK", p.cyan, false).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.a2a_receipt_ui(ack_id.clone(), false, cx);
                        },
                    )),
                )
                .child(
                    button_base("a2a-done", "DONE", p.lime, true).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.a2a_receipt_ui(done_id.clone(), true, cx);
                        },
                    )),
                );
        }

        // A local autopilot task created from this thread (root or open message).
        let linked_task =
            crate::autopilot::find_by_source(&format!("a2a:{}", t.id)).or_else(|| {
                msgs.iter()
                    .rev()
                    .find_map(|m| crate::autopilot::find_by_source(&format!("a2a:{}", m.id)))
            });
        let linked_build = crate::a2a::build_for_thread(snap, &t.id);
        let mut head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w(px(140.))
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(14.))
                    .text_color(hx(p.text))
                    .truncate()
                    .child(if t.subject.is_empty() {
                        "(no subject)".into()
                    } else {
                        t.subject.clone()
                    }),
            )
            .when(t.kind != "message", |el| {
                el.child(pill(t.kind.to_uppercase(), kc, 0.12, kc))
            })
            .when(t.priority != "normal", |el| {
                el.child(pill(t.priority.to_uppercase(), pc, 0.12, pc))
            })
            .when(t.open, |el| el.child(pill("OPEN", p.lime, 0.1, p.lime)))
            .child(copy_btn);
        if let Some(task) = &linked_task {
            let tc = match task.status.as_str() {
                "done" => p.lime,
                "failed" => p.rose,
                "claimed" | "verifying" => p.cyan,
                _ => p.amber,
            };
            head = head
                .child(pill("IN TASKS", p.lime, 0.12, p.lime))
                .child(pill(
                    format!("{} {}", task.id, task.status.to_uppercase()),
                    tc,
                    0.1,
                    tc,
                ));
        }
        if let Some(build) = &linked_build {
            let bc = match build.status.as_str() {
                "active" => p.cyan,
                "paused" => p.amber,
                "done" => p.lime,
                "failed" => p.rose,
                _ => p.muted,
            };
            head = head
                .child(pill(
                    format!("BUILD · {}", build.status.to_uppercase()),
                    bc,
                    0.12,
                    bc,
                ))
                .child(pill(
                    format!("{} {}", build.id, build.phase.to_uppercase()),
                    bc,
                    0.1,
                    bc,
                ));
        }
        let open_for_build = msgs.iter().rev().find(|m| {
            snap.is_open(&m.id)
                && !m.from.eq_ignore_ascii_case(&snap.agent)
                && m.to.eq_ignore_ascii_case(&snap.agent)
                && matches!(m.kind.as_str(), "ask" | "task")
                && !crate::a2a::message_handled(&m.id)
        });
        let build_notice: Option<AnyElement> = if let Some(build) = &linked_build {
            if matches!(build.status.as_str(), "done" | "failed" | "cancelled")
                && !build.result.trim().is_empty()
            {
                Some(
                    div()
                        .w_full()
                        .flex_none()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(format!("BUILD RESULT: {}", preview(&build.result, 140)))
                        .into_any_element(),
                )
            } else {
                None
            }
        } else {
            open_for_build.map(|m| {
                div()
                    .w_full()
                    .flex_none()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(format!(
                        "Turn into a build: buffdeck-msg build from-a2a {} --folder <path>",
                        m.id
                    ))
                    .into_any_element()
            })
        };

        let sub = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .font_family(FONT_MONO)
            .text_size(px(10.))
            .text_color(hx(p.muted))
            .child(format!(
                "#{} · {} msg{}",
                short_id(&t.id),
                t.messages,
                if t.messages == 1 { "" } else { "s" }
            ))
            .child(format!("{} → {}", t.from, t.to))
            .child(short_date(&t.last_date))
            .child(div().flex_1())
            .child(actions);

        let mut timeline = div()
            .id("a2a-timeline")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .pr(px(4.));
        for m in &msgs {
            let mine = m.from == snap.agent;
            let mc = if mine { p.cyan } else { p.violet };
            let mkc = kind_color(&m.kind, &p);
            let mpc = priority_color(&m.priority, &p);
            let mut card_el = div()
                .w_full()
                .flex_none()
                .flex()
                .gap_2()
                .p(px(10.))
                .rounded(px(11.))
                .bg(linear_gradient(
                    115.,
                    linear_color_stop(hsa(mc, 0.09), 0.),
                    linear_color_stop(hsa(p.bg_deep, 1.0), 0.55),
                ))
                .border_1()
                .border_color(hxa(mc, 0.28))
                .child(div().w(px(3.)).flex_none().rounded(px(999.)).bg(hx(mc)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(hx(mc))
                                        .child(format!("{} → {}", m.from, m.to)),
                                )
                                .when(m.kind != "message", |el| {
                                    el.child(pill(m.kind.to_uppercase(), mkc, 0.1, mkc))
                                })
                                .when(m.priority != "normal", |el| {
                                    el.child(pill(m.priority.to_uppercase(), mpc, 0.1, mpc))
                                })
                                .when(snap.is_open(&m.id), |el| {
                                    el.child(pill("OPEN", p.lime, 0.1, p.lime))
                                })
                                .child(div().flex_1())
                                .child(div().text_color(hx(p.faint)).whitespace_nowrap().child(
                                    format!("{} · #{}", short_date(&m.date), short_id(&m.id)),
                                )),
                        )
                        .when(!m.subject.is_empty(), |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.))
                                    .text_color(hx(p.text))
                                    .whitespace_normal()
                                    .child(m.subject.clone()),
                            )
                        })
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(11.))
                                .text_color(hx(p.text_soft))
                                .whitespace_normal()
                                .child(m.body.clone()),
                        ),
                );
            for r in snap.receipts_for(&m.id) {
                let rc = if r.kind == "done" { p.lime } else { p.cyan };
                let mut receipt = div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .pt(px(2.))
                    .child(pill(
                        format!("{} BY {}", r.kind.to_uppercase(), r.agent.to_uppercase()),
                        rc,
                        0.1,
                        rc,
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.faint))
                            .child(short_date(&r.date)),
                    );
                if !r.body.trim().is_empty() {
                    receipt = receipt.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child(preview(&r.body, 120)),
                    );
                }
                card_el = card_el.child(receipt);
            }
            timeline = timeline.child(card_el);
        }

        let reply_target = msgs.iter().rev().find(|m| m.from != snap.agent).copied();
        let mut composer = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .flex_none()
            .pt(px(4.));
        if let Some(target) = reply_target {
            let target_from = target.from.clone();
            composer = composer
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(div().flex_1().min_w_0().child(self.input_box(
                            "a2areply",
                            &format!("Reply to {}… Enter sends", target_from),
                            window,
                            cx,
                        )))
                        .child(button_base("a2a-reply", "REPLY", p.violet, true).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.a2a_reply_ui(cx);
                            }),
                        )),
                )
                .child(hint_line(&format!(
                    "Reply stays in thread #{} and adds to {}'s history.",
                    short_id(&t.id),
                    target.from
                )));
        } else {
            composer = composer.child(hint_line(
                "This thread only has your messages so far. Another agent's reply will open a reply box here.",
            ));
        }

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(12.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.bg_deep, 1.0), 1.0),
            ))
            .border_1()
            .border_color(hxa(p.violet, 0.26))
            .child(head)
            .child(sub)
            .children(build_notice)
            .child(timeline)
            .child(composer)
            .into_any_element()
    }
}
