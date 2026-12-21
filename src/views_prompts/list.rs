//! PROMPTS left pane: the search box, saved queue rows and recovered batch
//! rows.

use super::types::{reason_label, tab_state};
use super::*;

impl AppView {
    pub(super) fn prompts_list_pane(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        query: &str,
        tab_order: &[usize],
        batches: &[RecoveryBatch],
        selected_key: Option<&str>,
    ) -> Div {
        let p = pal();
        let compact = f32::from(window.viewport_size().width) < 780.0;
        let mut left = div()
            .w(relative(0.42))
            .min_w(px(240.))
            .max_w(px(390.))
            .flex_none()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .when(compact, |el| el.w_full().max_w(px(9999.)).h(relative(0.42)));
        left = left.child(self.input_box(
            "promptsearch",
            "Search saved queues and recovered prompts…",
            window,
            cx,
        ));
        let mut list = div()
            .id("prompts-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .pb(px(4.));

        // ------------------------------------------------ saved queues
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px(px(2.))
                .pt(px(2.))
                .child(section_label(
                    format!("SAVED QUEUES · {}", tab_order.len()),
                    p.cyan,
                ))
                .child(div().flex_1()),
        );
        if tab_order.is_empty() {
            list = list.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .pb(px(6.))
                    .child(if query.is_empty() {
                        "No queued prompts. Turn the queue on in DECK or type in VISUAL → CHAT; saved prompts appear here."
                    } else {
                        "No saved queues match this search."
                    }),
            );
        }
        for tab in tab_order {
            let tab = *tab;
            let key = prompts::tab_key(tab);
            let is_sel = selected_key == Some(key.as_str());
            let accent = accent_for_slot(tab_account(tab));
            let q = &self.prompt_queues[tab];
            let count = q.items.len();
            let paused = q.paused;
            let (state_text, state_color, working) = tab_state(self, tab);
            let title = self.tab_title(tab);
            let name = self.tab_name(tab);
            let preview = q
                .items
                .first()
                .map(|i| one_line(&i.text, 86))
                .unwrap_or_default();
            let key_click = key.clone();
            let mut meta = div()
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .child(dot(
                    if paused { p.amber } else { state_color },
                    working && !paused,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.text))
                        .truncate()
                        .child(format!("{} · {}", name, title)),
                )
                .child(div().flex_1())
                .child(pill(
                    format!("{} Q", count),
                    if paused { p.amber } else { p.cyan },
                    0.12,
                    if paused { p.amber } else { p.cyan },
                ));
            if paused {
                meta = meta.child(pill("ON HOLD", p.amber, 0.12, p.amber));
            }
            list = list.child(
                div()
                    .id(format!("prompts-tab-{}", tab))
                    .w_full()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(10.))
                    .rounded(px(12.))
                    .cursor_pointer()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(hsa(if is_sel { p.cyan } else { p.panel }, 0.18), 0.),
                        linear_color_stop(hsa(if is_sel { p.panel_hi } else { p.panel }, 1.0), 1.),
                    ))
                    .when(is_sel, |el| el.opacity(1.0))
                    .border_1()
                    .border_color(if is_sel {
                        hxa(accent, 0.75)
                    } else {
                        hx(p.border)
                    })
                    .when(!is_sel, |el| el.hover(|s| s.bg(hx(p.panel_hi))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.prompts_select(key_click.clone(), cx);
                    }))
                    .child(meta)
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.text_soft))
                            .truncate()
                            .child(preview),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .child(format!(
                                "{} · {} prompt{}",
                                state_text,
                                count,
                                if count == 1 { "" } else { "s" }
                            )),
                    ),
            );
        }

        // ------------------------------------------------ recovered prompts
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px(px(2.))
                .pt(px(8.))
                .child(section_label(
                    format!("RECOVERED PROMPTS · {}", self.queue_recovery.len()),
                    p.amber,
                ))
                .child(div().flex_1()),
        );
        if batches.is_empty() {
            list = list.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .pb(px(6.))
                    .child(if query.is_empty() {
                        "Nothing removed yet. Cleared, deleted, or closed-tab prompts are kept here so they can be restored."
                    } else {
                        "No recovered prompts match this search."
                    }),
            );
        }
        for b in batches {
            let is_sel = selected_key == Some(b.key.as_str());
            let key_click = b.key.clone();
            let tab_label = if b.tab.trim().is_empty() {
                "unknown tab".to_string()
            } else {
                b.tab.clone()
            };
            let meta = div()
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .child(dot(p.amber, false))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.text))
                        .truncate()
                        .child(format!("{} · {}", reason_label(&b.reason), tab_label)),
                )
                .child(div().flex_1())
                .child(pill(format!("{}", b.items.len()), p.amber, 0.12, p.amber));
            let ago = if b.removed_at > 0 {
                fmt_ago(b.removed_at)
            } else {
                "saved".into()
            };
            list = list.child(
                div()
                    .id(format!("prompts-batch-{}", b.batch))
                    .w_full()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(10.))
                    .rounded(px(12.))
                    .cursor_pointer()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(hsa(if is_sel { p.amber } else { p.panel }, 0.18), 0.),
                        linear_color_stop(hsa(if is_sel { p.panel_hi } else { p.panel }, 1.0), 1.),
                    ))
                    .border_1()
                    .border_color(if is_sel {
                        hxa(p.amber, 0.75)
                    } else {
                        hx(p.border)
                    })
                    .when(!is_sel, |el| el.hover(|s| s.bg(hx(p.panel_hi))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.prompts_select(key_click.clone(), cx);
                    }))
                    .child(meta)
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.text_soft))
                            .truncate()
                            .child(
                                b.items
                                    .first()
                                    .map(|i| one_line(&i.text, 86))
                                    .unwrap_or_default(),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .child(format!(
                                "{} prompt{} · {}",
                                b.items.len(),
                                if b.items.len() == 1 { "" } else { "s" },
                                ago
                            )),
                    ),
            );
        }
        left = left.child(list);
        left
    }
}
