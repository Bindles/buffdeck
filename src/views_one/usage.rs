//! Quota is independent of whether an application is installed or busy.
use super::*;
use crate::dashboard::{Quota, Snapshot};

fn time(raw: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(raw)
        .map(|stamp| {
            stamp
                .with_timezone(&chrono::Local)
                .format("%b %-d · %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| raw.into())
}

fn row(q: &Quota, compact: bool) -> Div {
    let p = pal();
    let color = if q.exhausted {
        p.bad
    } else if q.remaining_pct.is_some_and(|n| n <= 20) {
        p.warn
    } else if q.remaining_pct.is_some() || q.hours_left.is_some() {
        p.ok
    } else {
        p.dim
    };
    let source =
        q.pc.as_deref()
            .map(crate::pc_status::display_label)
            .unwrap_or_else(|| {
                if q.source == "local" {
                    "This PC".into()
                } else {
                    "Shared".into()
                }
            });
    let mut display = q.clone();
    display.reset = q.reset.as_deref().map(time);
    display.retry = q.retry.as_deref().map(time);
    let mut tile = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(XS))
        .min_w_0()
        .p(px(SM))
        .rounded(px(CARD))
        .border_1()
        .border_color(hxa(color, if q.exhausted { 0.4 } else { 0.17 }))
        .bg(hxa(color, if q.exhausted { 0.09 } else { 0.045 }))
        .hover(move |d| d.border_color(hxa(color, 0.48)));
    tile = if compact {
        tile.w_full()
    } else {
        tile.flex_1().flex_basis(px(208.)).min_w(px(182.))
    };
    tile.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(XS))
            .flex_wrap()
            .child(
                div()
                    .text_size(px(BODY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hx(p.text))
                    .whitespace_normal()
                    .child(q.name.clone()),
            )
            .child(
                div()
                    .text_size(px(SMALL))
                    .text_color(hx(p.dim))
                    .child(source),
            ),
    )
    .child(
        div()
            .text_size(px(if compact { BODY } else { SECTION }))
            .font_weight(FontWeight::BOLD)
            .text_color(hx(color))
            .child(q.amount()),
    )
    .when_some(q.remaining_pct, |d, n| {
        d.child(
            div()
                .w_full()
                .h(px(4.))
                .rounded(px(CONTROL))
                .bg(hxa(color, 0.16))
                .child(
                    div()
                        .w(relative(n as f32 / 100.))
                        .h_full()
                        .rounded(px(CONTROL))
                        .bg(hx(color)),
                ),
        )
    })
    .when(
        q.reset.is_some() || q.retry.is_some() || q.exhausted || q.remaining_pct.is_some(),
        |d| {
            d.child(
                div()
                    .text_size(px(SMALL))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child(display.timing()),
            )
        },
    )
}

pub(super) fn panel(data: &Snapshot, compact: bool) -> Div {
    let p = pal();
    let mut list = div()
        .flex()
        .w_full()
        .min_w_0()
        .gap(px(SM))
        .when(compact, |d| d.flex_col())
        .when(!compact, |d| d.flex_wrap());
    let mut unknown = Vec::new();
    for q in &data.quotas {
        if q.remaining_pct.is_none()
            && !q.exhausted
            && q.hours_left.is_none()
            && q.retry.is_none()
            && q.reset.is_none()
        {
            let name = if let Some(pc) = &q.pc {
                format!("{} · {}", q.name, crate::pc_status::display_label(pc))
            } else {
                q.name.clone()
            };
            unknown.push(name);
        } else {
            list = list.child(row(q, compact));
        }
    }
    if !unknown.is_empty() || data.quotas.is_empty() {
        let line = if unknown.is_empty() {
            "Unknown · No usage reports yet".into()
        } else {
            format!("Unknown · {}", unknown.join(", "))
        };
        list = list.child(
            div()
                .w_full()
                .text_size(px(SMALL))
                .text_color(hx(p.dim))
                .whitespace_normal()
                .child(line),
        );
    }
    section_card(
        "Usage",
        if compact {
            ""
        } else {
            "Remaining allowance · local time"
        },
        p.highlight,
        list.into_any_element(),
    )
}
