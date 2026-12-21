//! A2A left column below the compose card: the THREADS/OPEN/NOTES mode chips
//! and the scrollable thread or notes list.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::rows::thread_row;
use super::style::short_date;
use super::types::A2aMode;
use crate::a2a::{Snapshot, ThreadRow, preview};
use crate::app::AppView;
use crate::theme::{hx, hxa, pal};
use crate::widgets::*;

pub(super) fn a2a_mode_chips(view: &AppView, snap: &Snapshot, cx: &mut Context<AppView>) -> Div {
    let p = pal();
    let threads_n = snap.threads.len();
    let notes_n = snap.notes.len();
    let open_threads = snap.threads.iter().filter(|t| t.open).count();
    let mut chips = div().flex().items_center().gap_1().w_full().flex_none();
    for (mode, label, count, color) in [
        (A2aMode::Threads, "THREADS", threads_n, p.violet),
        (A2aMode::Open, "OPEN", open_threads, p.lime),
        (A2aMode::Notes, "NOTES", notes_n, p.cyan),
    ] {
        let active = view.a2a_ui.mode == mode;
        chips = chips.child(
            div()
                .id(format!("a2a-mode-{:?}", mode))
                .h(px(24.))
                .px(px(8.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .cursor_pointer()
                .border_1()
                .when(active, |el| {
                    el.bg(hxa(color, 0.14)).border_color(hxa(color, 0.6))
                })
                .when(!active, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|s| s.border_color(hxa(color, 0.45)))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.a2a_ui.mode = mode;
                    cx.notify();
                }))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(if active { color } else { p.muted }))
                        .whitespace_nowrap()
                        .child(format!("{} {}", label, count)),
                ),
        );
    }
    chips
}

pub(super) fn a2a_list(
    view: &mut AppView,
    snap: &Snapshot,
    visible_threads: &[&ThreadRow],
    selected_id: Option<&str>,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let p = pal();
    let mut list = div()
        .id("a2a-thread-list")
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1()
        .pb(px(4.));

    if view.a2a_ui.mode == A2aMode::Notes {
        let mut selected_note = view
            .a2a_ui
            .note
            .clone()
            .filter(|k| snap.notes.iter().any(|n| &n.key == k));
        if selected_note.is_none() {
            selected_note = snap.notes.first().map(|n| n.key.clone());
            view.a2a_ui.note = selected_note.clone();
        }
        if snap.notes.is_empty() {
            list = list.child(empty_state(
                "NO NOTES YET",
                "Shared facts that last go in notes. Agents set them with a2a note set <key> \"text\".",
                p.cyan,
            ));
        }
        for n in &snap.notes {
            let key = n.key.clone();
            let is_sel = selected_note.as_deref() == Some(n.key.as_str());
            list = list.child(
                div()
                    .id(format!("a2a-note-{}", n.key))
                    .w_full()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(9.))
                    .rounded(px(11.))
                    .cursor_pointer()
                    .border_1()
                    .when(is_sel, |el| {
                        el.bg(hxa(p.cyan, 0.12)).border_color(hxa(p.cyan, 0.6))
                    })
                    .when(!is_sel, |el| {
                        el.bg(hx(p.panel))
                            .border_color(hx(p.border))
                            .hover(|s| s.bg(hx(p.panel_hi)).border_color(hxa(p.cyan, 0.35)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.a2a_ui.note = Some(key.clone());
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.5))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(n.key.clone()),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.faint))
                                    .child(short_date(&n.updated)),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .truncate()
                            .child(format!("{} · {}", n.author, preview(&n.body, 72))),
                    ),
            );
        }
        view.a2a_ui.note = selected_note.clone();
    } else {
        if visible_threads.is_empty() {
            list = list.child(empty_state(
                if view.a2a_ui.mode == A2aMode::Open {
                    "NOTHING OPEN FOR YOU"
                } else {
                    "NO MESSAGES YET"
                },
                if view.a2a_ui.mode == A2aMode::Open {
                    "Open asks and tasks sent to you stay here until you reply or add a done receipt."
                } else {
                    "Send a message, ask, or task above, or use a2a from another agent. Threads appear here as soon as their files sync."
                },
                p.violet,
            ));
        }
        for t in visible_threads {
            list = list.child(thread_row(t, selected_id == Some(t.id.as_str()), cx));
        }
    }
    list
}
