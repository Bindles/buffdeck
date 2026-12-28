//! ONE PC STATUS card: one beat per PC from the live shared home, in the
//! same card, row and pill style as TEAM and WORKERS.
//!
//! Read-only. Nothing opens, pops or takes focus.

use super::style::{BODY, CONTROL, MD, MONO, SM, XS, pal};
use super::{help_line, pill, unix_card};
use crate::pc_status::{BeatState, PcRow};
use crate::theme::{hx, hxa};
use crate::widgets::{FONT_MONO, dot};
use gpui_kit::*;

fn detail_line(text: &str, color: u32) -> Div {
    div()
        .w_full()
        .min_w_0()
        .font_family(FONT_MONO)
        .text_size(px(MONO))
        .text_color(hx(color))
        .whitespace_normal()
        .child(text.to_string())
}

fn row_color(row: &PcRow, p: super::style::Colors) -> u32 {
    match row.state {
        BeatState::Live => {
            let up = row
                .beat
                .as_ref()
                .and_then(|b| b.up.as_deref())
                .unwrap_or("")
                .to_ascii_lowercase();
            if up.contains("idle") {
                p.accent
            } else if up.contains("off") || up.contains("down") {
                p.warn
            } else {
                p.ok
            }
        }
        BeatState::Stale { .. } => p.warn,
        BeatState::NoBeat => p.dim,
    }
}

fn pc_row(row: &PcRow) -> AnyElement {
    let p = pal();
    let color = row_color(row, p);
    let headline_color = if row.is_live() { p.text } else { color };
    div()
        .flex()
        .flex_col()
        .gap(px(XS))
        .w_full()
        .min_w_0()
        .px(px(MD))
        .py(px(SM))
        .rounded(px(CONTROL))
        .bg(hx(p.inset))
        .border_1()
        .border_color(hxa(color, 0.3))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SM))
                .w_full()
                .min_w_0()
                .flex_wrap()
                .child(dot(color, row.is_live()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(BODY))
                        .text_color(hx(headline_color))
                        .whitespace_normal()
                        .child(row.headline()),
                )
                .child(pill(row.pill_label(), color, 0.12, color)),
        )
        .child(detail_line(&row.metrics_line(), p.secondary))
        .child(detail_line(&row.work_line(), p.secondary))
        .child(detail_line(&row.jobs_line(), p.secondary))
        .child(detail_line(
            &row.last_beat_line(),
            if row.is_stale() { p.warn } else { p.dim },
        ))
        .into_any_element()
}

/// The PC STATUS card for the TEAM screen.
pub(super) fn pc_status_card(now_ms: i64) -> AnyElement {
    let p = pal();
    let rows = crate::pc_status::live_hub(now_ms);
    let mut list = div().flex().flex_col().gap(px(SM)).w_full().min_w_0();
    if rows.is_empty() {
        list = list.child(help_line(
            "No PC beats found. Check the live shared home status folder.",
        ));
    } else {
        for row in &rows {
            list = list.child(pc_row(row));
        }
    }
    unix_card(
        "PC STATUS",
        "one beat per PC · live shared home only",
        p.highlight,
        list.into_any_element(),
    )
    .into_any_element()
}
