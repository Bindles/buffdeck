//! PROMPTS right pane: the detail frame, saved queue / recovered batch choice,
//! and the empty state.

use super::*;

impl AppView {
    pub(super) fn prompts_detail_pane(
        &mut self,
        cx: &mut Context<Self>,
        query: &str,
        selected_key: Option<&str>,
        batches: &[RecoveryBatch],
        compact: bool,
    ) -> Stateful<Div> {
        let p = pal();
        // ------------------------------------------------ right detail
        let target_tab = self.active_tab_idx();
        let target_name = self.tab_name(target_tab);
        let right = div()
            .id("prompts-detail")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.card, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(p.amber, 0.22))
            .when(compact, |el| el.w_full().h(relative(0.55)).flex_none());

        let selected_tab = selected_key
            .and_then(|k| k.strip_prefix("tab-"))
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|t| *t < MAX_CHAT_TABS && !self.prompt_queues[*t].items.is_empty());
        let selected_batch = selected_key
            .and_then(|k| k.strip_prefix("batch-"))
            .and_then(|n| n.parse::<u64>().ok())
            .and_then(|b| batches.iter().find(|x| x.batch == b).cloned());
        if let Some(tab) = selected_tab {
            self.prompts_tab_detail(right, tab, target_tab, &target_name, cx)
        } else if let Some(b) = selected_batch {
            self.prompts_batch_detail(right, &b, &target_name, cx)
        } else {
            empty_detail(right, query)
        }
    }
}

fn empty_detail(mut right: Stateful<Div>, query: &str) -> Stateful<Div> {
    let p = pal();
    right = right.child(
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .w_full()
            .py(px(44.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(58.))
                    .rounded(px(999.))
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(hsa(p.cyan, 0.16), 0.),
                        linear_color_stop(hsa(p.amber, 0.16), 1.),
                    ))
                    .border_1()
                    .border_color(hxa(p.cyan, 0.35))
                    .child(icon(IconName::MessageSquare, p.cyan, 24.)),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(13.))
                    .text_color(hx(p.text))
                    .child(if query.is_empty() {
                        "NO SAVED PROMPTS YET"
                    } else {
                        "NOTHING MATCHES THIS SEARCH"
                    }),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .text_center()
                    .max_w(px(460.))
                    .child(if query.is_empty() {
                        "Prompts you queue or remove stay here, even after a tab closes or the app exits. Use the queue panel in DECK, or type in VISUAL → CHAT."
                    } else {
                        "Try another word, or clear the search box to see all saved queues and recovered prompts."
                    }),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.cyan))
                    .child(if query.is_empty() {
                        "Tip: ask Buffy to shape a rough prompt for you."
                    } else {
                        "Tip: search looks in saved queues, recovered prompts, and tab names."
                    }),
            ),
    );
    right
}
