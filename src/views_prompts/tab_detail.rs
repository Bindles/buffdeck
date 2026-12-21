//! PROMPTS detail for one saved queue: header, actions, queue-off banner and
//! prompt rows (the rows themselves live in `tab_rows`).

use super::tab_rows::prompts_tab_row;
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
            let total = items.len();
            let queue_enabled = self.settings.queue_enabled;
            for (idx, item) in items.iter().enumerate() {
                right = right.child(prompts_tab_row(
                    tab,
                    idx,
                    item,
                    total,
                    paused,
                    queue_enabled,
                    cx,
                ));
            }
        }
        right
    }
}
