use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::style::{kind_color, priority_color, short_date};
use super::types::A2aMode;
use crate::a2a::{ThreadRow, short_id};
use crate::app::AppView;
use crate::theme::{hsa, hx, hxa, pal};
use crate::util::one_line;
use crate::widgets::*;

pub(super) fn thread_row(
    t: &ThreadRow,
    selected: bool,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let p = pal();
    let tid = t.id.clone();
    let kc = kind_color(&t.kind, &p);
    let pc = priority_color(&t.priority, &p);
    let route = if t.last_from.is_empty() {
        format!("{} → {}", t.from, t.to)
    } else {
        format!("{} → {} · last {}", t.from, t.to, t.last_from)
    };
    let preview_text = if t.subject.is_empty() {
        "(no subject)".to_string()
    } else {
        one_line(&t.subject, 84)
    };
    div()
        .id(format!("a2a-thread-{}", t.id))
        .w_full()
        .flex_none()
        .flex()
        .gap_2()
        .p(px(9.))
        .rounded(px(12.))
        .cursor_pointer()
        .when(selected, |el| {
            el.bg(linear_gradient(
                120.,
                linear_color_stop(hsa(p.violet, 0.2), 0.),
                linear_color_stop(hsa(p.cyan, 0.1), 1.),
            ))
            .border_color(hxa(p.violet, 0.62))
        })
        .when(!selected, |el| {
            el.bg(linear_gradient(
                180.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.card, 1.0), 1.),
            ))
            .border_color(hx(p.border))
            .hover(|s| s.bg(hx(p.panel_hi)).border_color(hxa(p.violet, 0.35)))
        })
        .border_1()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.a2a_ui.selected = Some(tid.clone());
            if this.a2a_ui.mode == A2aMode::Notes {
                this.a2a_ui.mode = A2aMode::Threads;
            }
            cx.notify();
        }))
        .child(
            div()
                .w(px(3.))
                .flex_none()
                .rounded(px(999.))
                .bg(if t.unread {
                    hx(p.amber)
                } else if t.open {
                    hx(p.lime)
                } else if selected {
                    hx(p.violet)
                } else {
                    hxa(p.border_hi, 0.8)
                }),
        )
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
                        .items_center()
                        .gap_1()
                        .w_full()
                        .min_w_0()
                        .when(t.unread, |el| el.child(dot(p.amber, false)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(preview_text),
                        )
                        .when(t.kind != "message", |el| {
                            el.child(pill(t.kind.to_uppercase(), kc, 0.12, kc))
                        })
                        .when(t.priority != "normal", |el| {
                            el.child(pill(t.priority.to_uppercase(), pc, 0.12, pc))
                        })
                        .when(t.open, |el| el.child(pill("OPEN", p.lime, 0.1, p.lime))),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(route),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.faint))
                        .child(format!(
                            "{} msg{}",
                            t.messages,
                            if t.messages == 1 { "" } else { "s" }
                        ))
                        .child(format!("#{}", short_id(&t.id)))
                        .child(div().flex_1())
                        .child(short_date(&t.last_date)),
                ),
        )
}
