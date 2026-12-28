//! ONE PC STATUS card: one beat per PC from the live shared home, in the
//! same card, row and pill style as TEAM and WORKERS.
//!
//! Read-only. Nothing opens, pops or takes focus.
//!
//! Truth guard, leader crown and heavy-work rainbow live here for display;
//! the shared `pc_status` reader supplies the facts from one flock home.

use super::style::{BODY, CONTROL, MD, MONO, SM, XS, pal};
use super::{help_line, pill, unix_card};
use crate::pc_status::{BeatState, PcRow};
use crate::scale;
use crate::theme::{hx, hxa};
use crate::widgets::{FONT_MONO, dot, icon};
use gpui_kit::assets::IconName;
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

fn hsv_rgb(hue_deg: f32, sat: f32, val: f32) -> u32 {
    let h = hue_deg.rem_euclid(360.0) / 60.0;
    let c = val * sat;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = val - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    (to(r) << 16) | (to(g) << 8) | to(b)
}

/// Rainbow text color: each character gets its own hue. With reduce motion
/// the time value is passed as 0 so the rainbow stays still.
fn rainbow_rgb(phase_ms: i64, index: usize) -> u32 {
    let cycle = phase_ms.rem_euclid(6000) as f32 / 6000.0 * 360.0;
    let hue = (cycle + index as f32 * 38.0).rem_euclid(360.0);
    hsv_rgb(hue, 0.78, 1.0)
}

fn rainbow_text(
    text: &str,
    start_index: usize,
    phase_ms: i64,
    size: f32,
    weight: FontWeight,
) -> Div {
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .flex_wrap()
        .min_w_0()
        .font_family(FONT_MONO)
        .font_weight(weight)
        .text_size(px(size));
    for (i, ch) in text.chars().enumerate() {
        let color = rainbow_rgb(phase_ms, start_index + i);
        row = row.child(
            div()
                .whitespace_nowrap()
                .text_color(hx(color))
                .child(ch.to_string()),
        );
    }
    row
}

fn crown_rgb(phase_ms: i64, reduce_motion: bool) -> u32 {
    if reduce_motion {
        hsv_rgb(45.0, 0.95, 1.0)
    } else {
        let hue = phase_ms.rem_euclid(1600) as f32 / 1600.0 * 360.0;
        hsv_rgb(hue, 0.9, 1.0)
    }
}

fn crown_alpha(phase_ms: i64, reduce_motion: bool) -> f32 {
    if reduce_motion {
        1.0
    } else {
        scale::pulse_alpha(phase_ms, false).clamp(0.35, 1.0)
    }
}

fn row_color(row: &PcRow, p: super::style::Colors) -> u32 {
    match row.state {
        BeatState::Live => {
            if row.working {
                p.ok
            } else {
                p.accent
            }
        }
        BeatState::Stale { .. } => p.warn,
        BeatState::NoBeat => p.dim,
    }
}

fn pc_row(row: &PcRow, now_ms: i64, reduce_motion: bool) -> AnyElement {
    let p = pal();
    let color = row_color(row, p);
    let headline_color = if row.is_live() { p.text } else { color };
    let phase_ms = if reduce_motion { 0 } else { now_ms };
    let rainbow = row.is_live() && row.rainbow;
    let label_size = BODY;
    let status_text = row.status_text();
    let status_full = format!("- {status_text}");
    let status_color = if row.is_live() { p.text } else { color };

    let label_el: AnyElement = if rainbow {
        rainbow_text(&row.label, 0, phase_ms, label_size, FontWeight::BOLD).into_any_element()
    } else {
        div()
            .font_family(FONT_MONO)
            .font_weight(FontWeight::BOLD)
            .text_size(px(label_size))
            .text_color(hx(headline_color))
            .whitespace_nowrap()
            .child(row.label.clone())
            .into_any_element()
    };
    let status_el: AnyElement = if rainbow {
        let offset = row.label.chars().count() + 3;
        rainbow_text(&status_full, offset, phase_ms, label_size, FontWeight::BOLD)
            .into_any_element()
    } else {
        div()
            .font_family(FONT_MONO)
            .font_weight(FontWeight::BOLD)
            .text_size(px(label_size))
            .text_color(hx(status_color))
            .whitespace_normal()
            .child(status_full)
            .into_any_element()
    };

    let mut name_col = div().flex().flex_col().items_center().flex_none().min_w_0();
    if row.leader {
        // Crown sits above the PC name, centered like a crown over a player.
        name_col = name_col.child(
            div()
                .flex()
                .justify_center()
                .pb(px(1.))
                .opacity(crown_alpha(phase_ms, reduce_motion))
                .child(icon(
                    IconName::Crown,
                    crown_rgb(phase_ms, reduce_motion),
                    18.,
                )),
        );
    }
    name_col = name_col.child(label_el);

    let border = if rainbow { p.highlight } else { color };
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
        .border_color(hxa(border, if rainbow { 0.6 } else { 0.3 }))
        .child(
            div()
                .flex()
                .items_end()
                .gap(px(SM))
                .w_full()
                .min_w_0()
                .flex_wrap()
                .child(
                    div()
                        .pb(px(4.))
                        .flex_none()
                        .child(dot(color, row.is_live())),
                )
                .child(name_col)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(120.))
                        .min_w_0()
                        .pb(px(1.))
                        .child(status_el),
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
pub(super) fn pc_status_card(now_ms: i64, reduce_motion: bool) -> AnyElement {
    let p = pal();
    let rows = crate::pc_status::live_hub(now_ms);
    let mut list = div().flex().flex_col().gap(px(SM)).w_full().min_w_0();
    if rows.is_empty() {
        list = list.child(help_line(
            "No PC beats found. Check the live shared home status folder.",
        ));
    } else {
        for row in &rows {
            list = list.child(pc_row(row, now_ms, reduce_motion));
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

#[cfg(test)]
mod tests {
    use super::{crown_alpha, crown_rgb, rainbow_rgb};

    #[test]
    fn rainbow_colors_differ_by_character_and_freeze_with_zero_phase() {
        let a = rainbow_rgb(0, 0);
        let b = rainbow_rgb(0, 1);
        let c = rainbow_rgb(0, 2);
        assert_ne!(a, b);
        assert_ne!(b, c);
        // Same phase gives the same colors: used when reduce_motion is on.
        assert_eq!(rainbow_rgb(0, 0), rainbow_rgb(0, 0));
        // Moving time changes the first character's hue.
        assert_ne!(rainbow_rgb(0, 0), rainbow_rgb(500, 0));
    }

    #[test]
    fn crown_flashes_and_cycles_when_motion_is_on_and_freezes_off() {
        assert_eq!(crown_alpha(0, true), 1.0);
        assert_eq!(crown_alpha(750, true), 1.0);
        assert_eq!(crown_rgb(0, true), crown_rgb(750, true));
        let a = crown_alpha(0, false);
        let b = crown_alpha(800, false);
        assert!((a - b).abs() > 0.1);
        assert_ne!(crown_rgb(0, false), crown_rgb(400, false));
    }
}
