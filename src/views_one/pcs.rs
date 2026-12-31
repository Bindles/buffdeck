//! ONE PC STATUS card: one beat per PC from the live shared home, in the
//! same card, row and pill style as TEAM and WORKERS.
//!
//! Read-only. Nothing opens, pops or takes focus.
//!
//! Truth guard, leader crown and heavy-work rainbow live here for display;
//! the shared `pc_status` reader supplies the facts from one flock home.

use super::section_card;
use super::style::{BODY, MD, MONO, SM, pal};
use crate::pc_status::PcRow;
use crate::scale;
use crate::theme::{hx, hxa};
use crate::widgets::{FONT_MONO, icon};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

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
    hsv_rgb(hue, 0.52, 1.0)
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
        let color = crate::theme::mix(rainbow_rgb(phase_ms, start_index + i), pal().text, 0.38);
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
        hsv_rgb(hue, 0.55, 1.0)
    }
}

fn crown_alpha(phase_ms: i64, reduce_motion: bool) -> f32 {
    if reduce_motion {
        1.0
    } else {
        scale::pulse_alpha(phase_ms, false).clamp(0.55, 1.0)
    }
}

use crate::dashboard::{Snapshot, workload};
fn pc_row(data: &Snapshot, row: &PcRow, now: i64, still: bool, narrow: bool) -> Stateful<Div> {
    use super::style::{age_color, pc_color};
    use crate::theme::{hsa, mix};
    let p = pal();
    let tint = pc_color(&row.key);
    let phase = if still { 0 } else { now };
    let load = workload(row);
    let high = load.is_some_and(|n| n > 50.);
    let limit = data
        .quotas
        .iter()
        .find(|q| q.exhausted && q.pc.as_deref() == Some(row.key.as_str()))
        .map(|q| format!("{} · Out of usage · {}", q.name, q.timing()));
    let usage = limit.as_deref().or_else(|| {
        row.beat
            .as_ref()
            .and_then(|b| b.work.as_deref())
            .filter(|v| row.is_live() && v.to_ascii_lowercase().starts_with("out of usage"))
    });
    let color = if usage.is_some() {
        p.bad
    } else if high {
        p.ok
    } else if load == Some(50.) {
        p.warn
    } else if load.is_some() {
        tint
    } else {
        p.dim
    };
    let label = if row.key == "legion" {
        "Legion"
    } else {
        &row.label
    };
    let name = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .w(px(82.))
        .flex_none()
        .when(row.leader, |d| {
            d.child(
                div()
                    .relative()
                    .bottom(px(if still {
                        0.
                    } else {
                        1.5 * (phase.rem_euclid(2199) as f32 / 350.).sin()
                    }))
                    .opacity(crown_alpha(phase, still))
                    .child(icon(IconName::Crown, crown_rgb(phase, still), 21.)),
            )
        })
        .child(
            div()
                .text_color(hx(tint))
                .font_weight(FontWeight::BOLD)
                .text_size(px(15.))
                .truncate()
                .child(label.to_owned()),
        );
    let percent = load
        .map(|v| format!("{v}%"))
        .unwrap_or_else(|| "Unknown".into());
    let number = if high && usage.is_none() {
        rainbow_text(&percent, 0, phase, 18., FontWeight::BOLD)
    } else {
        div()
            .text_size(px(if load.is_some() { 18. } else { 12. }))
            .font_weight(FontWeight::BOLD)
            .text_color(hx(color))
            .child(percent)
    };
    let meter = div()
        .flex_1()
        .min_w(px(60.))
        .h(px(12.))
        .rounded(px(4.))
        .overflow_hidden()
        .bg(hxa(tint, 0.13))
        .when_some(load, |d, n| {
            d.child(
                div()
                    .h_full()
                    .w(relative(n / 100.))
                    .rounded(px(4.))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(hsa(tint, 1.), 0.),
                        linear_color_stop(hsa(color, 1.), 1.),
                    )),
            )
        });
    let age = row
        .age_ms
        .map(|ms| format!("beat {} s ago", ms.max(0) / 1000))
        .unwrap_or_else(|| "Beat unknown".into());
    let state = if !row.is_live() {
        "Unknown"
    } else if row.working {
        "Working"
    } else {
        "Waiting"
    };
    let note = usage.map(str::to_owned).unwrap_or_else(|| {
        if row.is_live()
            && (row.running_jobs > 0 || row.beat.as_ref().is_some_and(|b| b.jobs_running.is_some()))
        {
            format!("{} running", row.running_jobs)
        } else {
            state.to_owned()
        }
    });
    let details = format!(
        "{} · {}\n{}\n{}\n{}\n{}",
        row.label,
        row.pill_label(),
        row.metrics_line(),
        row.work_line(),
        row.jobs_line(),
        row.last_beat_line()
    );
    div()
        .id(format!("pc-{}", row.key))
        .tooltip(move |_, cx| {
            cx.new(|_| super::header::MachineTip(details.clone()))
                .into()
        })
        .flex()
        .items_center()
        .gap(px(SM))
        .w_full()
        .flex_none()
        .flex_wrap()
        .min_h(px(50.))
        .p(px(SM))
        .rounded(px(8.))
        .bg(linear_gradient(
            105.,
            linear_color_stop(hsa(mix(p.panel, tint, 0.16), 1.), 0.),
            linear_color_stop(hsa(p.panel, 1.), 1.),
        ))
        .border_1()
        .border_color(hxa(tint, 0.23))
        .hover(move |d| d.border_color(hxa(tint, 0.58)))
        .child(name)
        .child(meter)
        .child(div().w(px(66.)).flex().justify_end().child(number))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(MD))
                .justify_between()
                .when(narrow, |d| d.w_full())
                .when(!narrow, |d| d.w(px(222.)))
                .flex_wrap()
                .child(
                    div()
                        .text_size(px(BODY))
                        .whitespace_normal()
                        .text_color(hx(if usage.is_some() { p.bad } else { p.secondary }))
                        .child(note),
                )
                .child(
                    div()
                        .text_size(px(MONO))
                        .font_family(FONT_MONO)
                        .text_color(hx(if row.is_stale() {
                            p.dim
                        } else {
                            row.age_ms.map(age_color).unwrap_or(p.dim)
                        }))
                        .child(age),
                ),
        )
}

pub(super) fn overview(data: &Snapshot, width: f32, still: bool) -> Div {
    let now = crate::util::now_ms();
    let p = pal();
    let view = &data.agents;
    let [working, waiting, blocked, done] = crate::dashboard::counts(view);
    // Finished today is a historical count and cannot be a slice of the current load.
    let current = [
        (working, "Working", p.ok),
        (waiting, "Waiting", p.highlight),
        (blocked, "Blocked", p.bad),
    ];
    let slices: Vec<_> = current
        .iter()
        .filter_map(|&(value, label, color)| {
            value.filter(|v| *v > 0).map(|v| crate::charts::Slice {
                label: label.into(),
                color,
                value: f64::from(v),
            })
        })
        .collect();
    let total: u64 = current.iter().filter_map(|x| x.0.map(u64::from)).sum();
    let number = |v: Option<u32>| v.map_or_else(|| "Unknown".into(), |n| n.to_string());
    let legend = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(SM))
        .children(current.map(|(v, label, color)| {
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(div().size(px(7.)).rounded(px(3.)).bg(hx(color)))
                .child(
                    div()
                        .flex_1()
                        .text_color(hx(p.secondary))
                        .text_size(px(BODY))
                        .child(label),
                )
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_color(hx(color))
                        .text_size(px(BODY))
                        .child(number(v)),
                )
        }));
    let missing = view.unknown_sources.len();
    let coverage = match missing {
        0 if current.iter().any(|v| v.0.is_none()) => "Waiting for agent reports".to_string(),
        0 => "All sources reporting".to_string(),
        1 => "1 source unavailable".to_string(),
        n => format!("{n} sources unavailable"),
    };
    let stats = div()
        .flex()
        .flex_col()
        .gap(px(SM))
        .child(
            div()
                .flex()
                .gap(px(MD))
                .items_center()
                .min_h(px(if width >= 970. { 126. } else { 110. }))
                .when(total > 0, |d| {
                    d.child(crate::charts::donut(
                        slices,
                        if width >= 970. { 120. } else { 96. },
                        12.,
                        total.to_string(),
                        "REPORTED".into(),
                    ))
                })
                .child(legend),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .rounded(px(5.))
                .px(px(SM))
                .py(px(6.))
                .bg(hxa(p.highlight, 0.07))
                .text_size(px(BODY))
                .text_color(hx(p.secondary))
                .child("Done today")
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_color(hx(p.highlight))
                        .child(number(done)),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SM))
                .min_h(px(23.))
                .text_size(px(12.))
                .text_color(hx(p.dim))
                .child(div().size(px(6.)).rounded(px(3.)).bg(hx(
                    if missing > 0 || current.iter().any(|v| v.0.is_none()) {
                        p.warn
                    } else {
                        p.ok
                    },
                )))
                .child(coverage),
        );
    div()
        .flex()
        .flex_none()
        .w_full()
        .gap(px(MD))
        .when(width < 970., |d| d.flex_col())
        .child(
            div()
                .flex()
                .min_w_0()
                .when(width >= 970., |d| d.flex_1())
                .child(board(data, now, still, width < 710.)),
        )
        .child(
            div()
                .when(width >= 970., |d| d.w(px(318.)))
                .child(section_card(
                    "Agents",
                    if view.unknown_sources.is_empty() && current.iter().all(|v| v.0.is_some()) {
                        "Current activity"
                    } else {
                        "Reported only"
                    },
                    p.ok,
                    stats.into_any_element(),
                )),
        )
}

fn board(data: &Snapshot, now: i64, still: bool, narrow: bool) -> Div {
    let p = pal();
    let rows = &data.pcs;
    let mut list = div().flex().flex_col().gap(px(SM)).w_full();
    let known = ["asus", "aw", "legion"];
    for key in known {
        if let Some(row) = rows.iter().find(|r| r.key == key) {
            list = list.child(pc_row(data, row, now, still, narrow));
        } else {
            list = list.child(div().p(px(MD)).text_color(hx(p.dim)).child(format!(
                "{}   ·   Unknown",
                if key == "legion" {
                    "Legion".into()
                } else {
                    crate::pc_status::display_label(key)
                }
            )));
        }
    }
    for row in rows.iter().filter(|r| !known.contains(&r.key.as_str())) {
        list = list.child(pc_row(data, row, now, still, narrow));
    }
    section_card(
        "PC workload",
        "CPU · latest beat",
        p.accent,
        list.into_any_element(),
    )
}
pub(super) fn pc_status_card(data: &Snapshot, now: i64, still: bool, narrow: bool) -> AnyElement {
    board(data, now, still, narrow).into_any_element()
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
