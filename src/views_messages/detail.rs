use super::rows::{entry_color, stamp_ms, state_pill};
use super::*;

impl AppView {
    pub(super) fn render_thread_detail(
        &self,
        t: &ThreadRow,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let tid = t.id.clone();
        let people = if t.participants.is_empty() {
            "-".to_string()
        } else {
            t.participants.join(", ")
        };
        let copy_tid = tid.clone();
        let copy_btn = button_base("msg-copy-tid", "COPY ID", p.muted, false).on_click(
            cx.listener(move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy_tid.clone()));
                this.toast(format!("Copied thread id {}", copy_tid), pal().cyan);
                cx.notify();
            }),
        );
        let export_tid = tid.clone();
        let export_btn = button_base("msg-export", "EXPORT MD", p.cyan, false).on_click(
            cx.listener(move |this, _, _, cx| {
                this.export_thread_markdown(&export_tid, cx);
            }),
        );
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .min_w_0()
            .child(
                div()
                    .flex_1()
                    .min_w(px(120.))
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(14.))
                    .text_color(hx(p.text))
                    .truncate()
                    .child(format!("#{}", tid)),
            )
            .child(state_pill(t.state))
            .child(copy_btn)
            .child(export_btn);
        let mut sub = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .font_family(FONT_MONO)
            .text_size(px(10.))
            .text_color(hx(p.muted))
            .child(div().flex_1().min_w_0().truncate().child(format!(
                "{} · {} · {} entries · {}",
                people,
                t.state.label(),
                t.entries.len(),
                fmt_ago(t.last_ms)
            )));
        if !t.broadcast_id.is_empty() {
            let bid = t.broadcast_id.clone();
            sub = sub.child(
                button_base(
                    "msg-show-broadcast",
                    format!("BROADCAST {}", one_line(&t.broadcast_id, 18)),
                    p.violet,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.messages_broadcast = Some(bid.clone());
                    this.messages_selected = None;
                    cx.notify();
                })),
            );
        }

        let mut timeline = div()
            .id("messages-timeline")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .pr(px(4.));
        if t.entries.is_empty() {
            timeline = timeline.child(empty_state(
                "EMPTY THREAD",
                "No entries yet. Send a message or follow-up from the compose box on the left to add the first entry.",
                p.muted,
            ));
        }
        for e in &t.entries {
            let ec = entry_color(e.kind);
            let route = if e.from.is_empty() && e.to.is_empty() {
                String::new()
            } else {
                format!(
                    "{} → {}",
                    if e.from.is_empty() { "?" } else { &e.from },
                    if e.to.is_empty() { "?" } else { &e.to }
                )
            };
            timeline = timeline.child(
                div()
                    .w_full()
                    .flex_none()
                    .flex()
                    .gap_2()
                    .p(px(10.))
                    .rounded(px(11.))
                    .bg(linear_gradient(
                        115.,
                        linear_color_stop(hsa(ec, 0.12), 0.),
                        linear_color_stop(hsa(p.bg_deep, 1.0), 0.55),
                    ))
                    .border_1()
                    .border_color(hxa(ec, 0.3))
                    .child(
                        div()
                            .w(px(3.))
                            .flex_none()
                            .rounded(px(999.))
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(hsa(ec, 1.0), 0.),
                                linear_color_stop(hsa(ec, 0.35), 1.),
                            )),
                    )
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
                                    .items_center()
                                    .gap_2()
                                    .w_full()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .child(section_label(e.kind.label().to_uppercase(), ec))
                                    .when(!route.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_color(hx(p.text_soft))
                                                .child(route),
                                        )
                                    })
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .whitespace_nowrap()
                                            .text_color(hx(p.faint))
                                            .child(stamp_ms(e.at_ms)),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(hx(p.text))
                                    .whitespace_normal()
                                    .child(e.text.clone()),
                            ),
                    ),
            );
        }

        // Attached files (item 28): name, size, inbox path, and COPY PATH.
        let mut files_block: Option<Div> = None;
        if !t.files.is_empty() {
            let last_copied = self.msg_ui.last_copied.clone();
            let mut b = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .flex_none()
                .p(px(9.))
                .rounded(px(9.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hxa(p.cyan, 0.25))
                .child(section_label(format!("FILES ({})", t.files.len()), p.cyan))
                .when_some(last_copied, |el, lc| {
                    el.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.cyan))
                            .truncate()
                            .child(format!("Copied: {}", lc)),
                    )
                });
            for f in &t.files {
                let path = f.path.clone();
                b = b.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .min_w_0()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(f.name.clone()),
                        )
                        .child(pill(
                            crate::attachments::human_size(f.size),
                            p.cyan,
                            0.1,
                            p.cyan,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .truncate()
                                .child(path.clone()),
                        )
                        .child(
                            button_base(
                                format!("msg-copy-path-{}-{}", t.id, f.name),
                                "COPY PATH",
                                p.cyan,
                                false,
                            )
                            .on_click(cx.listener({
                                let path = f.path.clone();
                                move |this, _, _, cx| {
                                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                        path.clone(),
                                    ));
                                    this.toast(format!("Copied path {}", path), pal().cyan);
                                    cx.notify();
                                }
                            })),
                        ),
                );
            }
            files_block = Some(b);
        }

        let reply_send =
            button_base("msg-reply-send", "SEND", p.cyan, true).on_click(cx.listener({
                let tid = tid.clone();
                move |this, _, window, cx| {
                    this.messages_selected = Some(tid.clone());
                    this.messages_broadcast = None;
                    this.send_thread_reply(window, cx);
                }
            }));
        let reply_row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .pt(px(2.))
            .child(
                div().flex_1().min_w_0().w_full().overflow_hidden().child(
                    self.input_box(
                        "msgreply",
                        "Reply or follow up in this thread… Enter sends",
                        window,
                        cx,
                    )
                    .w_full()
                    .min_w_0(),
                ),
            )
            .child(reply_send);

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.bg_deep, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(p.cyan, 0.22))
            .child(head)
            .child(sub)
            .child(timeline)
            .when_some(files_block, |el, fb| el.child(fb))
            .child(reply_row)
            .child(hint_line("Enter sends. SEND replies to the same target."))
            .into_any_element()
    }

    pub(super) fn render_broadcast_detail(
        &self,
        bid: &str,
        all: &[ThreadRow],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let members: Vec<&ThreadRow> = all.iter().filter(|t| t.broadcast_id == bid).collect();
        let answered = members
            .iter()
            .filter(|t| t.state == ThreadState::Answered)
            .count();
        let waiting = members
            .iter()
            .filter(|t| t.state == ThreadState::Waiting)
            .count();
        let dropped = members
            .iter()
            .filter(|t| t.state == ThreadState::Dropped)
            .count();
        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .min_w_0()
            .child(icon(IconName::MessageSquare, p.violet, 14.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(14.))
                    .text_color(hx(p.text))
                    .truncate()
                    .child(format!("BROADCAST {}", bid)),
            )
            .child(pill(format!("{} ANSWERED", answered), p.lime, 0.1, p.lime))
            .child(pill(format!("{} PENDING", waiting), p.amber, 0.1, p.amber))
            .child(pill(format!("{} FAILED", dropped), p.rose, 0.1, p.rose));
        let col = |label: &'static str| {
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(10.))
                .text_color(hx(p.faint))
                .child(label)
        };
        let table_head = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .px(px(9.))
            .pb(px(4.))
            .border_b_1()
            .border_color(hx(p.border))
            .child(div().flex_1().min_w_0().child(col("TARGET")))
            .child(div().w(px(86.)).flex_none().child(col("STATE")))
            .child(div().flex_1().min_w_0().child(col("ANSWER")))
            .child(div().w(px(104.)).flex_none().child(col("THREAD")));
        let mut list = div()
            .id("messages-broadcast-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .pr(px(4.))
            .child(table_head);
        if members.is_empty() {
            list = list.child(empty_state(
                "NO BROADCAST TARGETS",
                "This broadcast has no thread rows. Send a new @team message to start another broadcast.",
                p.muted,
            ));
        }
        for m in &members {
            let tid = m.id.clone();
            let target = if m.target.is_empty() {
                m.participants
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "-".into())
            } else {
                m.target.clone()
            };
            let answer = m
                .entries
                .iter()
                .rev()
                .find(|e| e.kind == EntryKind::Answer)
                .map(|e| one_line(&e.text, 120))
                .unwrap_or_else(|| {
                    m.entries
                        .iter()
                        .rev()
                        .find(|e| !e.text.trim().is_empty())
                        .map(|e| format!("{}: {}", e.kind.label(), one_line(&e.text, 100)))
                        .unwrap_or_else(|| "—".into())
                });
            let answer_color = if m.state == ThreadState::Answered {
                p.text
            } else {
                p.muted
            };
            list = list.child(
                div()
                    .id(format!("msg-bcol-{}", m.id))
                    .w_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(9.))
                    .py(px(7.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .bg(hx(p.panel_hi))
                    .hover(|s| s.bg(hx(p.border)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.messages_selected = Some(tid.clone());
                        this.messages_broadcast = None;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .truncate()
                            .child(target),
                    )
                    .child(div().w(px(86.)).flex_none().child(state_pill(m.state)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(answer_color))
                            .truncate()
                            .child(answer),
                    )
                    .child(
                        div()
                            .w(px(104.))
                            .flex_none()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.cyan))
                            .truncate()
                            .child(format!("#{}", one_line(&m.id, 18))),
                    ),
            );
        }
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.bg_deep, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(p.violet, 0.28))
            .child(head)
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("One request went to each target, with one thread per target. The table shows each target's state, latest answer, and thread id. Open a row to see its timeline, follow up, or export it."),
            )
            .child(list)
            .into_any_element()
    }
}
