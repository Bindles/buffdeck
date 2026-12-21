//! Thread message cards with their receipt pills for the a2a thread detail.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::style::{kind_color, priority_color, short_date};
use crate::a2a::{Message, Snapshot, preview, short_id};
use crate::theme::{hsa, hx, hxa, pal};
use crate::widgets::*;

pub(super) fn message_card(snap: &Snapshot, m: &Message) -> Div {
    let p = pal();
    let mine = m.from == snap.agent;
    let mc = if mine { p.cyan } else { p.violet };
    let mkc = kind_color(&m.kind, &p);
    let mpc = priority_color(&m.priority, &p);
    let mut card_el = div()
        .w_full()
        .flex_none()
        .flex()
        .gap_2()
        .p(px(10.))
        .rounded(px(11.))
        .bg(linear_gradient(
            115.,
            linear_color_stop(hsa(mc, 0.09), 0.),
            linear_color_stop(hsa(p.bg_deep, 1.0), 0.55),
        ))
        .border_1()
        .border_color(hxa(mc, 0.28))
        .child(div().w(px(3.)).flex_none().rounded(px(999.)).bg(hx(mc)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hx(mc))
                                .child(format!("{} → {}", m.from, m.to)),
                        )
                        .when(m.kind != "message", |el| {
                            el.child(pill(m.kind.to_uppercase(), mkc, 0.1, mkc))
                        })
                        .when(m.priority != "normal", |el| {
                            el.child(pill(m.priority.to_uppercase(), mpc, 0.1, mpc))
                        })
                        .when(snap.is_open(&m.id), |el| {
                            el.child(pill("OPEN", p.lime, 0.1, p.lime))
                        })
                        .child(div().flex_1())
                        .child(
                            div()
                                .text_color(hx(p.faint))
                                .whitespace_nowrap()
                                .child(format!("{} · #{}", short_date(&m.date), short_id(&m.id))),
                        ),
                )
                .when(!m.subject.is_empty(), |el| {
                    el.child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(11.))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .child(m.subject.clone()),
                    )
                })
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(11.))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(m.body.clone()),
                ),
        );
    for r in snap.receipts_for(&m.id) {
        let rc = if r.kind == "done" { p.lime } else { p.cyan };
        let mut receipt = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_2()
            .pt(px(2.))
            .child(pill(
                format!("{} BY {}", r.kind.to_uppercase(), r.agent.to_uppercase()),
                rc,
                0.1,
                rc,
            ))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child(short_date(&r.date)),
            );
        if !r.body.trim().is_empty() {
            receipt = receipt.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(preview(&r.body, 120)),
            );
        }
        card_el = card_el.child(receipt);
    }
    card_el
}
