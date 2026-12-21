//! PROMPTS detail for one recovered batch: header, restore/copy/dismiss
//! actions and recovered prompt rows.

use super::types::reason_label;
use super::*;

impl AppView {
    pub(super) fn prompts_batch_detail(
        &mut self,
        mut right: Stateful<Div>,
        b: &RecoveryBatch,
        target_name: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = pal();
        let count = b.items.len();
        let tab_label = if b.tab.trim().is_empty() {
            "unknown tab".to_string()
        } else {
            b.tab.clone()
        };
        let when = if b.removed_at > 0 {
            format!("{} · {}", fmt_datetime(b.removed_at), fmt_ago(b.removed_at))
        } else {
            "saved".into()
        };
        let armed = self.prompts_ui.confirm_dismiss_batch == Some(b.batch);
        let batch_id = b.batch;

        right = right
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(icon(IconName::RotateCcw, p.amber, 16.))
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
                                    .child(format!(
                                        "{} · {}",
                                        reason_label(&b.reason),
                                        tab_label
                                    )),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.muted))
                                    .child(format!(
                                        "{} prompt{} · {}",
                                        count,
                                        if count == 1 { "" } else { "s" },
                                        when
                                    )),
                            ),
                    )
                    .child(pill(
                        "RECOVERED",
                        p.amber,
                        0.12,
                        p.amber,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .w_full()
                    .child(
                        button_base(
                            format!("prompts-restore-batch-{}", batch_id),
                            format!("RESTORE ALL → {}", target_name.to_uppercase()),
                            p.lime,
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.prompts_restore_batch(batch_id, cx);
                        })),
                    )
                    .child(
                        button_base(
                            format!("prompts-copy-batch-{}", batch_id),
                            "COPY ALL",
                            p.cyan,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let texts: Vec<String> = this
                                .queue_recovery
                                .iter()
                                .filter(|e| e.batch == batch_id)
                                .map(|e| e.text.trim().to_string())
                                .filter(|t| !t.is_empty())
                                .collect();
                            this.prompts_copy(texts.join("\n\n"), "recovered prompts", cx);
                        })),
                    )
                    .child(
                        button_base(
                            format!("prompts-dismiss-batch-{}", batch_id),
                            if armed {
                                "CLICK AGAIN TO DISMISS"
                            } else {
                                "DISMISS BATCH"
                            },
                            if armed { p.rose } else { p.muted },
                            armed,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.prompts_dismiss_batch(batch_id, cx);
                        })),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(format!(
                        "RESTORE puts prompts back in the active chat queue: {}. The queue is {}; restored prompts wait until it is on.",
                        target_name,
                        if self.settings.queue_enabled { "on" } else { "off" }
                    )),
            );

        for (local_idx, entry) in b.items.iter().enumerate() {
            let index = b.indices[local_idx];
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
                        .child(format!("{}.", local_idx + 1)),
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
                    button_base(format!("prompts-copy-rec-{}", index), "COPY", p.cyan, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.prompts_copy(text_for_copy.clone(), "prompt", cx);
                        })),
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
            right = right.child(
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
                    ),
            );
        }
        right
    }
}
