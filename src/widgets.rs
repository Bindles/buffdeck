use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::*;

use crate::theme::{hsa, hx, hxa, mix, pal};

/// UI font family. Windows ships Segoe UI; Linux uses Adwaita Sans.
#[cfg(windows)]
pub const FONT_UI: &str = "Segoe UI";
#[cfg(not(windows))]
pub const FONT_UI: &str = "Adwaita Sans";

/// Monospace font family. Windows ships Cascadia Mono (GPUI falls back to
/// Consolas when it is missing); Linux uses JetBrainsMono Nerd Font.
#[cfg(windows)]
pub const FONT_MONO: &str = "Cascadia Mono";
#[cfg(not(windows))]
pub const FONT_MONO: &str = "JetBrainsMono Nerd Font";

/// Two-stop accent gradient helper (slightly lighter to slightly deeper accent).
pub fn accent_gradient(accent: u32) -> Background {
    let light = mix(accent, 0xFFFFFF, 0.16);
    let deep = mix(accent, 0x000000, 0.14);
    linear_gradient(
        135.,
        linear_color_stop(hsa(light, 1.0), 0.),
        linear_color_stop(hsa(deep, 1.0), 1.),
    )
}

/// Soft two-stop tint gradient for surfaces and pills.
pub fn tint_gradient(color: u32, from: f32, to: f32) -> Background {
    linear_gradient(
        135.,
        linear_color_stop(hsa(color, from), 0.),
        linear_color_stop(hsa(color, to), 1.),
    )
}

pub fn pill(text: impl Into<SharedString>, fg: u32, bg_alpha: f32, bg_color: u32) -> Div {
    let sc = crate::scale::current();
    div()
        .flex()
        .items_center()
        .gap_1()
        .h(px(crate::scale::hit_height(crate::scale::scale(20., sc))))
        .px(px(crate::scale::scale(9., sc)))
        .rounded(px(999.))
        .bg(tint_gradient(
            bg_color,
            (bg_alpha * 1.15).min(1.0),
            (bg_alpha * 0.45).min(1.0),
        ))
        .text_color(hx(fg))
        .font_family(FONT_MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(crate::scale::font(10., sc)))
        .whitespace_nowrap()
        .child(text.into())
        .border_1()
        .border_color(hxa(bg_color, 0.55))
}

pub fn dot(color: u32, glow: bool) -> Div {
    if glow {
        div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(14.))
            .rounded(px(999.))
            .border_1()
            .border_color(hxa(color, 0.85))
            .bg(hxa(color, 0.22))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(8.))
                    .rounded(px(999.))
                    .bg(hxa(color, 0.3))
                    .child(div().size(px(5.)).rounded(px(999.)).bg(hx(color))),
            )
    } else {
        div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(14.))
            .rounded(px(999.))
            .child(
                div()
                    .size(px(8.))
                    .rounded(px(999.))
                    .bg(hx(color))
                    .border_1()
                    .border_color(hxa(color, 0.35)),
            )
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
        .h(px(crate::scale::hit_height(crate::scale::scale(30., sc))))
        .px(px(crate::scale::scale(13., sc)))
        .rounded(px(9.))
        .cursor_pointer()
        .font_family(FONT_MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(crate::scale::font(11., sc)))
        .whitespace_nowrap()
        .border_1();
    let label: SharedString = label.into();
    if filled {
        let hover_accent = mix(accent, 0xFFFFFF, 0.10);
        base.bg(accent_gradient(accent))
            .text_color(hx(p.bg_deep))
            .border_color(hx(mix(accent, 0xFFFFFF, 0.25)))
            .hover(move |s| {
                s.bg(accent_gradient(hover_accent)).border_color(hx(mix(
                    hover_accent,
                    0xFFFFFF,
                    0.35,
                )))
            })
            .child(label)
    } else {
        base.bg(tint_gradient(accent, 0.16, 0.05))
            .text_color(hx(accent))
            .border_color(hxa(accent, 0.55))
            .hover(move |s| {
                s.bg(tint_gradient(accent, 0.34, 0.16))
                    .border_color(hxa(accent, 0.85))
            })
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
        .rounded(px(7.))
        .cursor_pointer()
        .hover(|s| s.bg(hxa(color, 0.26)))
        .child(icon(name, color, 13.))
}

/// Thin progress bar with a gradient fill.
pub fn progress(frac: f32, color: u32, height: f32) -> Div {
    let p = pal();
    let f = frac.clamp(0.0, 1.0);
    let light = mix(color, 0xFFFFFF, 0.22);
    div()
        .w_full()
        .h(px(height))
        .rounded(px(999.))
        .bg(hxa(p.border_hi, 0.35))
        .child(
            div()
                .h(px(height))
                .w(relative(f))
                .rounded(px(999.))
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(hsa(light, 1.0), 0.),
                    linear_color_stop(hsa(color, 1.0), 1.),
                )),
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
        .min_w(px(160.))
        .px(px(16.))
        .py(px(14.))
        .rounded(px(16.))
        .bg(linear_gradient(
            160.,
            linear_color_stop(hsa(mix(accent, p.card, 0.82), 1.0), 0.),
            linear_color_stop(hsa(p.card, 1.0), 1.0),
        ))
        .border_1()
        .border_color(hxa(accent, 0.32))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(3.))
                        .h(px(12.))
                        .rounded(px(999.))
                        .bg(accent_gradient(accent)),
                )
                .child(section_label(label.to_uppercase(), p.muted)),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::BOLD)
                .text_size(px(27.))
                .text_color(hx(p.text))
                .child(value.into()),
        );
    if !sub.is_empty() {
        el = el.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.text_soft))
                .child(sub),
        );
    }
    el
}

/// Small muted hint line under a control or empty state. Wraps on narrow windows.
pub fn hint_line(text: &str) -> Div {
    let p = pal();
    div()
        .font_family(FONT_MONO)
        .text_size(px(10.))
        .text_color(hx(p.muted))
        .whitespace_normal()
        .min_w_0()
        .child(text.to_string())
}

pub fn empty_state(title: &str, sub: &str, accent: u32) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .p(px(24.))
        .w_full()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .size(px(40.))
                .rounded(px(999.))
                .border_1()
                .border_color(hxa(accent, 0.55))
                .bg(hxa(accent, 0.10))
                .child(
                    div()
                        .w(px(4.))
                        .h(px(16.))
                        .rounded(px(999.))
                        .bg(accent_gradient(accent)),
                ),
        )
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
                .w_full()
                .max_w(px(340.))
                .min_w_0()
                .text_size(px(12.))
                .text_color(hx(p.text_soft))
                .text_center()
                .whitespace_normal()
                .child(sub.to_string()),
        )
}

#[cfg(test)]
mod tests {
    use super::{FONT_MONO, FONT_UI};

    #[test]
    fn font_families_match_platform() {
        assert!(!FONT_UI.is_empty());
        assert!(!FONT_MONO.is_empty());
        #[cfg(windows)]
        {
            assert_eq!(FONT_UI, "Segoe UI");
            assert_eq!(FONT_MONO, "Cascadia Mono");
        }
        #[cfg(not(windows))]
        {
            assert_eq!(FONT_UI, "Adwaita Sans");
            assert_eq!(FONT_MONO, "JetBrainsMono Nerd Font");
        }
    }
}
