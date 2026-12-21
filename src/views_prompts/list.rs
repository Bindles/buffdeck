//! PROMPTS left pane: the search box, saved queue rows and recovered batch
//! rows (the rows themselves live in `list_rows`).

use super::list_rows::{prompts_batch_row, prompts_queue_row};
use super::types::tab_state;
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
            let (count, paused, preview) = {
                let q = &self.prompt_queues[tab];
                (
                    q.items.len(),
                    q.paused,
                    q.items
                        .first()
                        .map(|i| one_line(&i.text, 86))
                        .unwrap_or_default(),
                )
            };
            let (state_text, state_color, working) = tab_state(self, tab);
            let title = self.tab_title(tab);
            let name = self.tab_name(tab);
            list = list.child(prompts_queue_row(
                tab,
                &name,
                &title,
                count,
                paused,
                &state_text,
                state_color,
                working,
                &preview,
                is_sel,
                accent,
                cx,
            ));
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
            list = list.child(prompts_batch_row(b, is_sel, cx));
        }
        left = left.child(list);
        left
    }
}
