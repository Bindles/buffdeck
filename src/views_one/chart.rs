//! Shared completion chart. An empty day and missing history are different.
use super::*;
use crate::agent_stats::TodayChart;

pub(super) fn completions(id: &'static str, hours: Option<&[u32; 24]>) -> Div {
    let p = pal();
    let panel = div()
        .flex()
        .flex_col()
        .min_w(px(225.))
        .w_full()
        .gap(px(XS))
        .font_family(FONT_UI)
        .text_size(px(SMALL))
        .text_color(hx(p.dim));
    let Some(hours) = hours else {
        return panel.child(help_line("Done today unknown. No finish times available."));
    };
    let chart = TodayChart {
        hours: *hours,
        total: hours.iter().sum(),
        known: true,
        ..Default::default()
    };
    let heights = chart_bars(&chart);
    let max = chart.max();
    let bars = hours.iter().enumerate().map(|(i, &n)| {
        let color = if n == 0 {
            p.border
        } else if n == max {
            p.accent
        } else {
            mix(p.accent, p.panel, 0.23)
        };
        div()
            .id((id, i))
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .h_full()
            .when(n > 0 && n < 10, |el| {
                el.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .line_height(px(LG))
                        .text_color(hx(p.secondary))
                        .child(n.to_string()),
                )
            })
            .child(
                div()
                    .w_full()
                    .h(px(if n == 0 { 1. } else { heights[i] }))
                    .rounded_t(px(4.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(crate::theme::hsa(color, 1.), 0.),
                        linear_color_stop(crate::theme::hsa(color, 0.38), 1.),
                    )),
            )
            .tooltip(move |_, cx| {
                cx.new(|_| header::MachineTip(format!("{i:02}:00  ·  {n} done")))
                    .into()
            })
    });
    panel
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(BODY))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hx(p.text))
                        .child("Finished by hour"),
                )
                .child(format!("{} today", chart.total)),
        )
        .child(
            div()
                .id(id)
                .flex()
                .gap(px(2.))
                .items_end()
                .h(px(60.))
                .w_full()
                .children(bars),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .font_family(FONT_MONO)
                .text_size(px(MONO))
                .children(["00", "06", "12", "18", "23"].map(|s| div().child(s))),
        )
        .when(max >= 10, |el| {
            el.child(
                div()
                    .line_height(px(LINE))
                    .whitespace_normal()
                    .child(chart.hours_text()),
            )
        })
}
