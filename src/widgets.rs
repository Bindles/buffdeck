use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::*;

use crate::theme::{hx, hxa, pal};

pub const FONT_UI: &str = "Adwaita Sans";
pub const FONT_MONO: &str = "JetBrainsMono Nerd Font";

pub fn pill(text: impl Into<SharedString>, fg: u32, bg_alpha: f32, bg_color: u32) -> Div {
    let sc = crate::scale::current();
    div()
        .flex()
        .items_center()
        .gap_1()
        .h(px(crate::scale::hit_height(crate::scale::scale(20., sc))))
        .px(px(crate::scale::scale(8., sc)))
        .rounded(px(999.))
        .bg(hxa(bg_color, bg_alpha))
        .text_color(hx(fg))
        .font_family(FONT_MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(crate::scale::font(10., sc)))
        .whitespace_nowrap()
        .child(text.into())
        .border_1()
        .border_color(hxa(bg_color, 0.45))
}

pub fn dot(color: u32, glow: bool) -> Div {
    let base = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(if glow { 12. } else { 8. }))
        .rounded(px(999.));
    if glow {
        base.border_1()
            .border_color(hxa(color, 0.9))
            .bg(hxa(color, 0.28))
            .child(div().size(px(5.)).rounded(px(999.)).bg(hx(color)))
    } else {
        base.bg(hx(color))
    }
}

pub fn section_label(text: impl Into<SharedString>, color: u32) -> Div {
    div()
        .font_family(FONT_MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(10.))
        .text_color(hx(color))
        .child(text.into())
}

pub fn icon(name: IconName, color: u32, size: f32) -> Icon {
    Icon::new(name).size(px(size)).text_color(hx(color))
}

pub fn button_base(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    accent: u32,
    filled: bool,
) -> Stateful<Div> {
    let p = pal();
    let sc = crate::scale::current();
    let base = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap_1()
        .h(px(crate::scale::hit_height(crate::scale::scale(28., sc))))
        .px(px(crate::scale::scale(12., sc)))
        .rounded(px(7.))
        .cursor_pointer()
        .font_family(FONT_MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(crate::scale::font(11., sc)))
        .whitespace_nowrap()
        .border_1();
    let label: SharedString = label.into();
    if filled {
        base.bg(hx(accent))
            .text_color(hx(p.bg_deep))
            .border_color(hx(accent))
            .hover(|s| s.bg(hxa(accent, 0.86)))
            .child(label)
    } else {
        base.bg(hxa(accent, 0.09))
            .text_color(hx(accent))
            .border_color(hxa(accent, 0.6))
            .hover(|s| s.bg(hxa(accent, 0.28)))
            .child(label)
    }
}

pub fn icon_btn(id: impl Into<ElementId>, name: IconName, color: u32) -> Stateful<Div> {
    let sc = crate::scale::current();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(crate::scale::hit_height(crate::scale::scale(24., sc))))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|s| s.bg(hxa(color, 0.24)))
        .child(icon(name, color, 13.))
}

/// Thin progress bar.
pub fn progress(frac: f32, color: u32, height: f32) -> Div {
    let p = pal();
    let f = frac.clamp(0.0, 1.0);
    div()
        .w_full()
        .h(px(height))
        .rounded(px(999.))
        .bg(hxa(p.border_hi, 0.45))
        .child(
            div()
                .h(px(height))
                .w(relative(f))
                .rounded(px(999.))
                .bg(hx(color)),
        )
}

pub fn key_value(label: &str, value: impl Into<SharedString>, value_color: u32) -> Div {
    let p = pal();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .child(label.to_string()),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(11.))
                .text_color(hx(value_color))
                .whitespace_nowrap()
                .max_w(px(232.))
                .truncate()
                .child(value.into()),
        )
}

/// KPI tile used in the fleet and stats headers.
pub fn kpi(
    label: &str,
    value: impl Into<SharedString>,
    sub: impl Into<SharedString>,
    accent: u32,
) -> Div {
    let p = pal();
    let sub: SharedString = sub.into();
    let mut el = div()
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_w(px(150.))
        .px(px(16.))
        .py(px(13.))
        .rounded(px(12.))
        .bg(hx(p.card))
        .border_1()
        .border_color(hxa(accent, 0.28))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(3.)).h(px(12.)).rounded(px(999.)).bg(hx(accent)))
                .child(section_label(label.to_uppercase(), p.muted)),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::BOLD)
                .text_size(px(24.))
                .text_color(hx(p.text))
                .child(value.into()),
        );
    if !sub.is_empty() {
        el = el.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .child(sub),
        );
    }
    el
}

pub fn empty_state(title: &str, sub: &str, accent: u32) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .p(px(24.))
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::BOLD)
                .text_size(px(13.))
                .text_color(hx(accent))
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(hx(p.muted))
                .text_center()
                .child(sub.to_string()),
        )
}
