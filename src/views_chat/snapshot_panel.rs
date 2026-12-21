use gpui_kit::*;

use crate::app::AppView;
use crate::snapshots::SnapshotState;
use crate::theme::{hx, hxa, pal};
use crate::widgets::*;

impl AppView {
    pub(super) fn render_turn_snapshot_panel(
        &self,
        tab: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let Some(ui) = self.snapshot_ui.get(tab) else {
            return div().into_any_element();
        };
        let mut col = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .p(px(10.))
            .rounded(px(12.))
            .bg(hxa(p.panel, 0.72))
            .border_1()
            .border_color(hxa(p.cyan, 0.28))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(section_label("TURN SNAPSHOT", p.cyan)),
            );
        if ui.active_id.is_some() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Project files saved before the prompt. Changed files appear when the turn ends."),
            );
        }
        if let Some(last) = &ui.last {
            let head = div().flex().items_center().gap_2().w_full().flex_wrap();
            let head = if last.state == SnapshotState::Undone {
                head.child(pill("UNDONE", p.lime, 0.14, p.lime))
            } else if last.changed.is_empty() {
                head.child(pill("NO FILE CHANGES", p.muted, 0.08, p.muted))
            } else {
                head.child(pill(
                    format!("{} CHANGED", last.changed.len()),
                    p.amber,
                    0.14,
                    p.amber,
                ))
            };
            col = col.child(head);
            for c in last.changed.iter().take(10) {
                let (tag, color) = match c.kind.as_str() {
                    "modified" => ("M", p.amber),
                    "created" => ("A", p.lime),
                    "deleted" => ("D", p.rose),
                    _ => ("?", p.muted),
                };
                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .min_w_0()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(c.path.clone()),
                        )
                        .child(pill(tag, color, 0.12, color)),
                );
            }
            if last.changed.len() > 10 {
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .child(format!("… +{} more", last.changed.len() - 10)),
                );
            }
            if !last.skipped.is_empty() {
                let names = last
                    .skipped
                    .iter()
                    .take(4)
                    .map(|s| format!("{} ({})", s.path, s.reason))
                    .collect::<Vec<_>>()
                    .join(", ");
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.amber))
                        .whitespace_normal()
                        .child(format!("SKIPPED: {}", names)),
                );
            }
            if !last.undo_skipped.is_empty() {
                let names = last
                    .undo_skipped
                    .iter()
                    .take(6)
                    .map(|s| s.path.clone())
                    .collect::<Vec<_>>()
                    .join(", ");
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.amber))
                        .whitespace_normal()
                        .child(format!("LEFT ALONE (changed since the turn): {}", names)),
                );
            }
            if !last.undo_failed.is_empty() {
                let names = last
                    .undo_failed
                    .iter()
                    .take(6)
                    .map(|s| format!("{} ({})", s.path, s.reason))
                    .collect::<Vec<_>>()
                    .join(", ");
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.rose))
                        .whitespace_normal()
                        .child(format!("UNDO FAILED: {}", names)),
                );
            }
            if last.state == SnapshotState::Completed && !last.changed.is_empty() {
                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .flex_wrap()
                        .pt(px(2.))
                        .child(
                            button_base("chat-undo-turn", "UNDO TURN", p.amber, true).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.chat_undo_turn_tab(tab, cx);
                                }),
                            ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(160.))
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .whitespace_normal()
                                .child("Restores files only when they still match the turn's result. Skipped files stay as they are."),
                        ),
                );
            }
        }
        if !ui.note.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.amber))
                    .whitespace_normal()
                    .child(ui.note.clone()),
            );
        }
        col.into_any_element()
    }
}
