//! PROMPTS screen frame: search filter, effective selection, header, and the
//! left and right panes.

use super::types::reason_label;
use super::*;

impl AppView {
    pub fn render_prompts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let query = self.input_text("promptsearch").trim().to_string();
        let tab_order: Vec<usize> = prompts::non_empty_tabs(&self.prompt_queues)
            .into_iter()
            .filter(|tab| {
                let title = self.tab_title(*tab);
                let name = self.tab_name(*tab);
                let q = &self.prompt_queues[*tab];
                let fields: Vec<&str> = std::iter::once(name.as_str())
                    .chain(std::iter::once(title.as_str()))
                    .chain(q.items.iter().map(|i| i.text.as_str()))
                    .collect();
                prompts::matches_query(&query, &fields)
            })
            .collect();
        let batches: Vec<RecoveryBatch> = prompts::group_recovery(&self.queue_recovery)
            .into_iter()
            .filter(|b| {
                let reason = reason_label(&b.reason);
                let fields: Vec<&str> = std::iter::once(b.tab.as_str())
                    .chain(std::iter::once(b.reason.as_str()))
                    .chain(std::iter::once(reason.as_str()))
                    .chain(b.items.iter().map(|i| i.text.as_str()))
                    .collect();
                prompts::matches_query(&query, &fields)
            })
            .collect();

        // Effective selection: keep the chosen key while it is visible, else
        // select the first saved queue or recovered batch.
        let mut selected_key: Option<String> = self.prompts_ui.selected.clone().filter(|k| {
            tab_order.iter().any(|t| &prompts::tab_key(*t) == k)
                || batches.iter().any(|b| &b.key == k)
        });
        if selected_key.is_none() {
            selected_key = tab_order
                .first()
                .map(|t| prompts::tab_key(*t))
                .or_else(|| batches.first().map(|b| b.key.clone()));
        }

        let total_queued: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        let header_right = div()
            .flex()
            .items_center()
            .gap_2()
            .child(pill(format!("{} SAVED", total_queued), p.cyan, 0.1, p.cyan))
            .child(pill(
                format!("{} RECOVERED", self.queue_recovery.len()),
                p.amber,
                0.1,
                p.amber,
            ))
            .into_any_element();

        let compact = f32::from(window.viewport_size().width) < 780.0;
        let left = self.prompts_list_pane(
            window,
            cx,
            &query,
            &tab_order,
            &batches,
            selected_key.as_deref(),
        );
        let right =
            self.prompts_detail_pane(cx, &query, selected_key.as_deref(), &batches, compact);

        let body = div()
            .flex()
            .when(compact, |el| el.flex_col())
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_3()
            .child(left)
            .child(right);

        div()
            .id("prompts-page")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(px(PAGE_PAD_X))
            .py(px(PAGE_PAD_Y))
            .child(page_header(
                "PROMPTS",
                "saved queues · recovered prompts · edit, restore, copy, dismiss",
                p.amber,
                Some(header_right),
            ))
            .child(body)
            .into_any_element()
    }
}
