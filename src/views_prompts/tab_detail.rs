//! PROMPTS detail for one saved queue: header, actions, queue-off banner and
//! prompt rows.

use super::types::tab_state;
use super::*;

impl AppView {
    pub(super) fn prompts_tab_detail(
        &mut self,
        mut right: Stateful<Div>,
        tab: usize,
        target_tab: usize,
        target_name: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = pal();
        let accent = accent_for_slot(tab_account(tab));
        let items = self.prompt_queues[tab].items.clone();
        let paused = self.prompt_queues[tab].paused;
        let count = items.len();
        let (state_text, state_color, working) = tab_state(self, tab);
        let name = self.tab_name(tab);
        let title = self.tab_title(tab);
        let armed = self.prompts_ui.clear_armed_tab == Some(tab);
        let open_chat = self.live.get(tab).and_then(|l| l.as_ref()).is_some();

        let mut head_pills = div()
            .flex()
            .items_center()
            .gap_1()
            .flex_wrap()
            .child(pill(
                if self.settings.queue_enabled {
                    "QUEUE ON"
                } else {
                    "QUEUE OFF"
                },
                if self.settings.queue_enabled {
                    p.lime
                } else {
                    p.muted
                },
                0.1,
                if self.settings.queue_enabled {
                    p.lime
                } else {
                    p.muted
                },
            ))
            .child(pill(state_text, state_color, 0.1, state_color))
            .when(paused, |el| {
                el.child(pill("ON HOLD", p.amber, 0.12, p.amber))
            });
        if tab != target_tab {
            head_pills = head_pills.child(pill(
                format!("RESTORES TO {}", target_name.to_uppercase()),
                p.amber,
                0.08,
                p.amber,
            ));
        }

        right = right
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(icon(IconName::MessageSquare, accent, 16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(14.))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(format!("{} · {}", name, title)),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.muted))
                                    .child(format!(
                                        "Saved queue · {} prompt{}",
                                        count,
                                        if count == 1 { "" } else { "s" }
                                    )),
                            ),
                    )
                    .when(working, |el| el.child(dot(state_color, true))),
            )
            .child(head_pills);

        let mut actions = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .w_full()
            .child(
                button_base(
                    format!("prompts-open-tab-{}", tab),
                    if tab == target_tab {
                        "OPEN IN DECK"
                    } else {
                        "SWITCH TO TAB"
                    },
                    accent,
                    true,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.prompts_open_tab(tab, window, cx);
                })),
            );
        if open_chat {
            actions = actions.child(
                button_base(
                    format!("prompts-open-chat-{}", tab),
                    "OPEN CHAT",
                    p.cyan,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_chat_view(tab, window, cx);
                })),
            );
        }
        actions = actions
            .child(
                button_base(
                    format!("prompts-copy-tab-{}", tab),
                    "COPY ALL",
                    p.cyan,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let text = prompts::copy_queue_text(&this.prompt_queues[tab].items);
                    this.prompts_copy(text, "all saved prompts", cx);
                })),
            )
            .child(
                button_base(
                    format!("prompts-clear-tab-{}", tab),
                    if armed {
                        "CLICK AGAIN TO CLEAR"
                    } else {
                        "CLEAR QUEUE"
                    },
                    if armed { p.rose } else { p.amber },
                    armed,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.prompts_clear_tab(tab, cx);
                })),
            );
        right = right.child(actions);

        if !self.settings.queue_enabled {
            right = right.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(9.))
                    .bg(hxa(p.amber, 0.07))
                    .border_1()
                    .border_color(hxa(p.amber, 0.3))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.amber))
                            .whitespace_normal()
                            .child("The prompt queue is off. Saved prompts wait here and do not send; edit or add prompts in DECK after you turn the queue on."),
                    )
                    .child(
                        button_base("prompts-enable-queue", "ENABLE QUEUE", p.amber, true)
                            .on_click(cx.listener(|this, _, _, cx| this.queue_enable(true, cx))),
                    ),
            );
        }

        if items.is_empty() {
            right = right.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .child("This queue is now empty."),
            );
        } else {
            for (idx, item) in items.iter().enumerate() {
                let id = item.id;
                let total = items.len();
                let is_next = idx == 0 && !paused && self.settings.queue_enabled;
                let mut top = div().flex().items_center().gap_1().w_full().child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.cyan))
                        .child(format!("{}.", idx + 1)),
                );
                if is_next {
                    top = top.child(pill("NEXT", p.lime, 0.12, p.lime));
                }
                if item.undo.is_some() {
                    top = top.child(pill("FIXED · UNDO SAVED", p.cyan, 0.12, p.cyan));
                }
                top = top
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.faint))
                            .child(if is_next {
                                "next to send".to_string()
                            } else {
                                format!("{} words", item.text.split_whitespace().count().max(1))
                            }),
                    )
                    .child(
                        button_base(
                            format!("prompts-copy-{}-{}", tab, id),
                            "COPY",
                            p.cyan,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let text = this
                                .prompt_queues
                                .get(tab)
                                .and_then(|q| q.get(id))
                                .map(|i| i.text.clone())
                                .unwrap_or_default();
                            this.prompts_copy(text, "prompt", cx);
                        })),
                    )
                    .child(
                        button_base(
                            format!("prompts-edit-{}-{}", tab, id),
                            "EDIT",
                            p.cyan,
                            false,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.prompts_open_edit(tab, id, window, cx);
                            },
                        )),
                    )
                    .child(
                        button_base(
                            format!("prompts-delete-{}-{}", tab, id),
                            "DELETE",
                            p.rose,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.prompts_delete_item(tab, id, cx);
                        })),
                    );
                let buttons = div().flex().items_center().gap_1().flex_none().child(top);
                // Move / delete row lives below the header for narrow widths.
                let mut row = div()
                    .id(format!("prompts-item-{}-{}", tab, id))
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p(px(10.))
                    .rounded(px(11.))
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(hsa(p.bg_deep, 1.0), 0.),
                        linear_color_stop(hsa(p.panel, 1.0), 1.),
                    ))
                    .border_1()
                    .border_color(hxa(if is_next { p.lime } else { p.cyan }, 0.22))
                    .child(buttons)
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .child(item.text.clone()),
                    );
                let mut controls = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(
                        button_base(format!("prompts-up-{}-{}", tab, id), "UP", p.cyan, idx > 0)
                            .when(idx == 0, |el| el.opacity(0.4))
                            .when(idx > 0, |el| {
                                el.on_click(cx.listener(move |this, _, _, cx| {
                                    this.prompts_move_item(tab, id, -1, cx);
                                }))
                            }),
                    )
                    .child(
                        button_base(
                            format!("prompts-down-{}-{}", tab, id),
                            "DOWN",
                            p.cyan,
                            idx + 1 < total,
                        )
                        .when(idx + 1 >= total, |el| el.opacity(0.4))
                        .when(idx + 1 < total, |el| {
                            el.on_click(cx.listener(move |this, _, _, cx| {
                                this.prompts_move_item(tab, id, 1, cx);
                            }))
                        }),
                    );
                controls = controls.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child(if idx == 0 {
                            "NEXT TO SEND".to_string()
                        } else {
                            format!("SENDS #{}", idx + 1)
                        }),
                );
                row = row.child(controls);
                right = right.child(row);
            }
        }
        right
    }
}
