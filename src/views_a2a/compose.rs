//! A2A compose card: target box, type/priority toggles, recipient chips and
//! the message inputs.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::style::priority_color;
use crate::a2a::Snapshot;
use crate::app::AppView;
use crate::theme::{hsa, hx, hxa, pal};
use crate::widgets::*;

pub(super) fn a2a_compose_card(
    view: &AppView,
    snap: &Snapshot,
    window: &mut Window,
    cx: &mut Context<AppView>,
) -> Div {
    let p = pal();
    let kind = view.a2a_ui.kind;
    let priority = view.a2a_ui.priority;
    let mut type_row = div().flex().items_center().gap_1();
    for (k, label) in [("message", "MSG"), ("ask", "ASK"), ("task", "TASK")] {
        let active = kind == k;
        let color = if active { p.violet } else { p.muted };
        type_row = type_row.child(
            div()
                .id(format!("a2a-type-{}", k))
                .h(px(26.))
                .px(px(8.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .cursor_pointer()
                .border_1()
                .when(active, |el| {
                    el.bg(hxa(p.violet, 0.16)).border_color(hxa(p.violet, 0.65))
                })
                .when(!active, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|s| s.border_color(hxa(p.violet, 0.45)))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.a2a_ui.kind = k;
                    cx.notify();
                }))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.5))
                        .text_color(hx(color))
                        .child(label),
                ),
        );
    }
    let prio_color = priority_color(priority, &p);
    let prio_btn = div()
        .id("a2a-prio")
        .h(px(26.))
        .px(px(8.))
        .rounded(px(7.))
        .flex()
        .items_center()
        .cursor_pointer()
        .border_1()
        .bg(hxa(prio_color, 0.12))
        .border_color(hxa(prio_color, 0.5))
        .hover(|s| s.bg(hxa(prio_color, 0.22)))
        .on_click(cx.listener(|this, _, _, cx| {
            this.a2a_ui.priority = match this.a2a_ui.priority {
                "normal" => "high",
                "high" => "urgent",
                "urgent" => "low",
                _ => "normal",
            };
            cx.notify();
        }))
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(9.5))
                .text_color(hx(prio_color))
                .child(format!("PRIO {}", priority.to_uppercase())),
        );

    let current_to = view.input_text("a2ato").trim().to_ascii_lowercase();
    let mut to_targets: Vec<String> = Vec::new();
    for a in &snap.agents {
        let name = a.name.trim();
        if name.is_empty()
            || name.eq_ignore_ascii_case(&snap.agent)
            || name.eq_ignore_ascii_case("all")
            || to_targets.iter().any(|n| n.eq_ignore_ascii_case(name))
        {
            continue;
        }
        to_targets.push(name.to_string());
        if to_targets.len() >= 8 {
            break;
        }
    }
    let all_active = matches!(current_to.as_str(), "all" | "*" | "everyone");
    let mut to_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1()
        .w_full()
        .child(section_label("TO", p.muted))
        .child(
            div()
                .id("a2a-to-all")
                .h(px(22.))
                .px(px(7.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .cursor_pointer()
                .border_1()
                .when(all_active, |el| {
                    el.bg(hxa(p.violet, 0.16)).border_color(hxa(p.violet, 0.65))
                })
                .when(!all_active, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|s| s.border_color(hxa(p.violet, 0.45)))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_input_text("a2ato", "all");
                    cx.notify();
                }))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.5))
                        .text_color(hx(if all_active { p.violet } else { p.muted }))
                        .child("ALL"),
                ),
        );
    for name in &to_targets {
        let active = current_to == name.to_ascii_lowercase();
        let value = name.clone();
        let label = name.clone();
        to_row = to_row.child(
            div()
                .id(format!("a2a-to-{}", name))
                .h(px(22.))
                .px(px(7.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .cursor_pointer()
                .border_1()
                .when(active, |el| {
                    el.bg(hxa(p.violet, 0.16)).border_color(hxa(p.violet, 0.65))
                })
                .when(!active, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|s| s.border_color(hxa(p.violet, 0.45)))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_input_text("a2ato", value.clone());
                    cx.notify();
                }))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.5))
                        .text_color(hx(if active { p.violet } else { p.muted }))
                        .child(label),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .flex_none()
        .p(px(12.))
        .rounded(px(14.))
        .bg(linear_gradient(
            135.,
            linear_color_stop(hsa(p.panel, 1.0), 0.),
            linear_color_stop(hsa(p.panel_hi, 1.0), 1.),
        ))
        .border_1()
        .border_color(hxa(p.violet, 0.25))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(130.))
                        .child(view.input_box("a2ato", "to: agent or all", window, cx)),
                )
                .child(type_row)
                .child(prio_btn)
                .child(
                    button_base(
                        "a2a-send",
                        if view.a2a_busy { "SENDING…" } else { "SEND" },
                        p.violet,
                        true,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.a2a_send_ui(cx);
                    })),
                ),
        )
        .child(to_row)
        .child(view.input_box("a2asubject", "subject (optional)", window, cx))
        .child(view.input_box("a2atext", "message… Enter sends", window, cx))
        .child(hint_line(
            "Pick a target chip or type an agent name. ALL broadcasts (tasks need one agent). Ask and task stay open until a reply or done receipt.",
        ))
}
