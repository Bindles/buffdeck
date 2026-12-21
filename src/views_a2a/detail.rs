//! A2A right pane: note detail, the selected thread detail, or an empty
//! placeholder.

use gpui_kit::*;

use super::style::short_date;
use super::types::A2aMode;
use crate::a2a::Snapshot;
use crate::app::AppView;
use crate::theme::{hsa, hx, hxa, pal};
use crate::widgets::*;

pub(super) fn a2a_detail(
    view: &AppView,
    snap: &Snapshot,
    selected_id: Option<&str>,
    window: &mut Window,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let p = pal();
    if view.a2a_ui.mode == A2aMode::Notes {
        if let Some(note) = view.a2a_ui.note.as_deref().and_then(|k| snap.note(k)) {
            let note_key = note.key.clone();
            let copy_key = note_key.clone();
            let copy_btn = button_base("a2a-copy-note", "COPY", p.muted, false).on_click(
                cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy_key.clone()));
                    this.toast(format!("Copied note {}", copy_key), pal().cyan);
                    cx.notify();
                }),
            );
            let head = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(120.))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(14.))
                        .text_color(hx(p.text))
                        .truncate()
                        .child(note.key.clone()),
                )
                .child(pill(
                    format!("BY {}", note.author.to_uppercase()),
                    p.cyan,
                    0.1,
                    p.cyan,
                ))
                .child(pill(short_date(&note.updated), p.muted, 0.08, p.muted))
                .child(copy_btn);
            let body = div()
                .id("a2a-note-body")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_2()
                .p(px(12.))
                .rounded(px(12.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(11.5))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(note.body.clone()),
                )
                .child(hint_line(
                    "Notes are shared files in the a2a clone. Update them with a2a note set <key> \"text\".",
                ));
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .p(px(12.))
                .rounded(px(16.))
                .bg(linear_gradient(
                    160.,
                    linear_color_stop(hsa(p.panel, 1.0), 0.),
                    linear_color_stop(hsa(p.bg_deep, 1.0), 1.0),
                ))
                .border_1()
                .border_color(hxa(p.cyan, 0.25))
                .child(head)
                .child(body)
                .into_any_element()
        } else {
            empty_detail(
                "PICK A NOTE",
                "Shared decisions, specs, and handoff facts live in notes.",
                p.cyan,
            )
        }
    } else if let Some(t) = selected_id.and_then(|id| snap.thread_row(id)).cloned() {
        view.render_a2a_thread(snap, &t, window, cx)
    } else {
        empty_detail(
            if view.a2a_ui.mode == A2aMode::Open {
                "NOTHING OPEN FOR YOU"
            } else {
                "PICK A THREAD"
            },
            "Select a thread on the left to read the full history and reply.",
            p.violet,
        )
    }
}

fn empty_detail(title: &str, sub: &str, accent: u32) -> AnyElement {
    let p = pal();
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .w_full()
        .rounded(px(16.))
        .bg(linear_gradient(
            160.,
            linear_color_stop(hsa(p.panel, 1.0), 0.),
            linear_color_stop(hsa(p.bg_deep, 1.0), 1.0),
        ))
        .border_1()
        .border_color(hx(p.border))
        .flex()
        .items_center()
        .justify_center()
        .child(empty_state(title, sub, accent))
        .into_any_element()
}
