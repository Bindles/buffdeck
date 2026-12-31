//! CHAT ACTIVITY panel: live feed from the buffy-voice speaker log.
//!
//! One line per event: time, project (or `Buffy thread`), chat, what happened.
//! Newest first, at most `chat_activity::MAX_ROWS` rows. Read-only.

use gpui_kit::*;

use crate::app::AppView;
use crate::chat_activity::ActivityFeed;
use crate::theme::{hx, pal};
use crate::views_one::style::{LINE, SM, SMALL, XS};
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

/// Newest first, with a stable time column and wrapping details.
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
                .text_size(px(SMALL))
                .text_color(hx(p.amber))
                .whitespace_normal()
                .child(feed.status.clone()),
        );
    }
    if !feed.empty_line.is_empty() {
        col = col.child(
            div()
                .text_size(px(SMALL))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(feed.empty_line.clone()),
        );
        return col;
    }
    for (i, ev) in feed.events.iter().enumerate() {
        let wc = what_color(&ev.what);
        let detail = row_detail(&ev.detail);
        let label = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(SM))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(ev.project.clone()),
            )
            .child(div().text_color(hx(p.text_soft)).child(ev.chat.clone()))
            .child(div().text_color(hx(wc)).child(ev.what.clone()));
        let mut content = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(XS))
            .child(label);
        if !detail.is_empty() {
            content = content.child(
                div()
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(detail),
            );
        }
        col = col.child(
            div()
                .id(format!("ca-row-{i}"))
                .flex_none()
                .flex()
                .items_start()
                .gap(px(SM))
                .w_full()
                .py(px(SM))
                .border_t_1()
                .border_color(hx(p.border))
                .text_size(px(SMALL))
                .line_height(px(LINE))
                .child(
                    div()
                        .flex_none()
                        .font_family(FONT_MONO)
                        .text_color(hx(p.muted))
                        .child(ev.time.clone()),
                )
                .child(content),
        );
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
