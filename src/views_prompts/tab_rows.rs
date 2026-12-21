//! PROMPTS saved-queue prompt row: number header, status pills, text and the
//! copy/edit/delete plus move controls for one queued prompt.

use super::*;
use crate::queue::QueuedPrompt;

/// Build one queued-prompt row for the saved-queue detail pane.
pub(super) fn prompts_tab_row(
    tab: usize,
    idx: usize,
    item: &QueuedPrompt,
    total: usize,
    paused: bool,
    queue_enabled: bool,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let p = pal();
    let id = item.id;
    let is_next = idx == 0 && !paused && queue_enabled;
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
            .on_click(cx.listener(move |this, _, window, cx| {
                this.prompts_open_edit(tab, id, window, cx);
            })),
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
    row
}
