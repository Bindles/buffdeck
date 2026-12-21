//! PROMPTS recovered-batch prompt row: number header, undo pill, text and the
//! copy/restore/dismiss controls for one recovered prompt.

use super::*;
use crate::queue::RemovedPrompt;

/// Build one recovered-prompt row for the batch detail pane. `ordinal` is the
/// position inside the batch (0-based); `index` is the row's index in the
/// recovery list (`RecoveryBatch::indices[ordinal]`).
pub(super) fn prompts_recovered_row(
    entry: &RemovedPrompt,
    index: usize,
    ordinal: usize,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let p = pal();
    let text_for_copy = entry.text.clone();
    let meta = if entry.removed_at > 0 {
        format!(
            "removed {} · {}",
            fmt_datetime(entry.removed_at),
            fmt_ago(entry.removed_at)
        )
    } else {
        "removed".to_string()
    };
    let mut top = div()
        .flex()
        .items_center()
        .gap_1()
        .w_full()
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(10.))
                .text_color(hx(p.amber))
                .child(format!("{}.", ordinal + 1)),
        )
        .when(entry.undo.is_some(), |el| {
            el.child(pill("OLD SPELLING SAVED", p.cyan, 0.1, p.cyan))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.faint))
                .child(meta),
        )
        .child(
            button_base(format!("prompts-copy-rec-{}", index), "COPY", p.cyan, false).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.prompts_copy(text_for_copy.clone(), "prompt", cx);
                }),
            ),
        )
        .child(
            button_base(
                format!("prompts-restore-rec-{}", index),
                "RESTORE",
                p.lime,
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.queue_recovery_restore(index, cx);
            })),
        )
        .child(
            button_base(
                format!("prompts-dismiss-rec-{}", index),
                "DISMISS",
                p.muted,
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.prompts_dismiss_recovery(index, cx);
            })),
        );
    if let Some(undo) = &entry.undo {
        top = top.child(pill("UNDO TEXT KEPT", p.cyan, 0.08, p.cyan));
        let _ = undo;
    }
    div()
        .id(format!("prompts-rec-row-{}", index))
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .p(px(11.))
        .rounded(px(11.))
        .bg(linear_gradient(
            135.,
            linear_color_stop(hsa(p.bg_deep, 1.0), 0.),
            linear_color_stop(hsa(p.panel, 1.0), 1.),
        ))
        .border_1()
        .border_color(hxa(p.amber, 0.25))
        .child(top)
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(hx(p.text))
                .whitespace_normal()
                .child(entry.text.clone()),
        )
}
