//! CHAT ACTIVITY panel: live feed from the buffy-voice speaker log.
//!
//! One line per event: time, project (or `Buffy thread`), chat, what happened.
//! Newest first, at most `chat_activity::MAX_ROWS` rows. Read-only.

use gpui_kit::*;

use crate::app::AppView;
use crate::chat_activity::ActivityFeed;
use crate::theme::{hx, hxa, pal};
use crate::widgets::*;

fn what_color(what: &str) -> u32 {
    let p = pal();
    match what {
        "reply read aloud" => p.lime,
        "line read aloud" => p.cyan,
        "chat opened" => p.violet,
        "speaker started" => p.amber,
        _ => p.muted,
    }
}

/// One plain detail line: flatten line breaks and keep the full text. The row
/// wraps instead of cutting words off with an ellipsis.
pub fn row_detail(detail: &str) -> String {
    detail.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Panel body: status line plus one mono row per event, newest first.
pub fn activity_body(feed: &ActivityFeed) -> Stateful<Div> {
    let p = pal();
    let mut col = div()
        .id("chat-activity-body")
        .flex()
        .flex_col()
        .gap_1()
        .w_full();
    if !feed.status.is_empty() {
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.amber))
                .whitespace_normal()
                .child(feed.status.clone()),
        );
    }
    if !feed.empty_line.is_empty() {
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(feed.empty_line.clone()),
        );
        return col;
    }
    for (i, ev) in feed.events.iter().enumerate() {
        let wc = what_color(&ev.what);
        let detail = row_detail(&ev.detail);
        let mut row = div()
            .id(format!("ca-row-{}", i))
            .flex()
            .items_start()
            .gap_2()
            .w_full()
            .min_w_0()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(0.))
            .border_1()
            .border_color(hxa(p.border, 0.6))
            .bg(if i % 2 == 0 {
                hx(p.bg_deep)
            } else {
                hx(p.panel)
            })
            .font_family(FONT_MONO)
            .text_size(px(9.5))
            .child(
                div()
                    .flex_none()
                    .text_color(hx(p.muted))
                    .child(ev.time.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(150.))
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hx(p.text))
                    .child(ev.project.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(140.))
                    .truncate()
                    .text_color(hx(p.text_soft))
                    .child(format!("· {}", ev.chat)),
            )
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::BOLD)
                    .text_color(hx(wc))
                    .child(format!("-> {}", ev.what)),
            );
        if !detail.is_empty() {
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(detail),
            );
        }
        col = col.child(row);
    }
    col
}

impl AppView {
    /// WORKBENCH card: CHAT ACTIVITY in the Freebuff center column.
    pub(crate) fn wb_render_chat_activity(&self) -> Stateful<Div> {
        let p = pal();
        let feed = &self.wb_ui.activity;
        let count = if feed.events.is_empty() {
            "NO EVENTS".to_string()
        } else {
            format!("{} EVENTS", feed.events.len())
        };
        div()
            .id("chat-activity")
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p_3()
            .rounded(px(12.))
            .border_1()
            .border_color(hx(p.border))
            .bg(hx(p.panel))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .w_full()
                    .child(section_label("CHAT ACTIVITY", p.muted))
                    .child(pill(count, p.lime, 0.10, p.lime)),
            )
            .child(activity_body(feed))
    }
}

#[cfg(test)]
mod tests {
    use super::row_detail;

    #[test]
    fn row_detail_keeps_full_text_and_flattens_line_breaks() {
        let long = format!("{} tail", "word ".repeat(20));
        let got = row_detail(&format!("line one\n\tline two {}", long));
        assert!(got.starts_with("line one line two word"), "{got}");
        assert!(!got.contains('\n'));
        assert!(!got.contains('\t'));
        assert!(got.ends_with("tail"));
        assert!(!got.contains('…'));
        assert!(got.chars().count() > 60, "long text must stay whole: {got}");
    }

    #[test]
    fn row_detail_is_empty_for_blank_text() {
        assert_eq!(row_detail("  \n\t "), "");
    }
}
