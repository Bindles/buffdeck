use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::{hsa, hx, hxa, pal};
use crate::widgets::*;

/// Shared layout scale for every screen. Keep these values in one place so
/// page padding, section gaps, cards, tiles and control heights match.
pub const PAGE_PAD_X: f32 = 18.0;
pub const PAGE_PAD_Y: f32 = 14.0;
pub const SECTION_GAP: f32 = 12.0;
pub const CARD_PAD: f32 = 16.0;
pub const CARD_RADIUS: f32 = 12.0;
pub const TILE_RADIUS: f32 = 12.0;

pub fn page_header(title: &str, subtitle: &str, accent: u32, right: Option<AnyElement>) -> Div {
    let p = pal();
    let sc = crate::scale::current();
    let mut row = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_3()
        .w_full()
        .min_h(px(64.))
        .px(px(16.))
        .py(px(12.))
        .rounded(px(CARD_RADIUS))
        .bg(linear_gradient(
            125.,
            linear_color_stop(hsa(accent, 0.08), 0.),
            linear_color_stop(hsa(p.panel, 0.96), 1.0),
        ))
        .border_1()
        .border_color(hxa(accent, 0.16))
        .child(
            div()
                .w(px(4.))
                .h(px(crate::scale::scale(38., sc)))
                .flex_none()
                .rounded(px(999.))
                .bg(accent_gradient(accent)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(crate::scale::font(22., sc)))
                        .text_color(hx(p.text))
                        .whitespace_nowrap()
                        .truncate()
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(crate::scale::font(10., sc)))
                        .text_color(hx(p.text_soft))
                        .whitespace_nowrap()
                        .truncate()
                        .child(subtitle.to_string()),
                ),
        );
    if let Some(r) = right {
        row = row.child(div().flex().items_center().gap_2().flex_none().child(r));
    }
    row
}

pub fn card(title: &str, subtitle: &str, accent: u32, body: AnyElement) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_none()
        .flex_col()
        .w_full()
        .rounded(px(CARD_RADIUS))
        .bg(linear_gradient(
            165.,
            linear_color_stop(hsa(p.card, 1.0), 0.),
            linear_color_stop(hsa(p.panel, 1.0), 1.0),
        ))
        .border_1()
        .border_color(hxa(accent, 0.24))
        .overflow_hidden()
        .child(div().w_full().h(px(2.)).flex_none().bg(linear_gradient(
            90.,
            linear_color_stop(hsa(accent, 0.95), 0.),
            linear_color_stop(hsa(accent, 0.0), 0.7),
        )))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p(px(CARD_PAD))
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .h(px(16.))
                        .child(
                            div()
                                .w(px(3.))
                                .h(px(13.))
                                .flex_none()
                                .rounded(px(999.))
                                .bg(accent_gradient(accent)),
                        )
                        .child(section_label(title.to_uppercase(), p.text_soft))
                        .when(!subtitle.is_empty(), |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.muted))
                                    .truncate()
                                    .child(subtitle.to_string()),
                            )
                        }),
                )
                .child(body),
        )
}

impl AppView {
    /// Small single-line text input rendered with the deck's own focus + key handling.
    pub fn input_box(
        &self,
        id: &'static str,
        placeholder: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = pal();
        let (text, focus) = match self.inputs.get(id) {
            Some(s) => (s.text.clone(), s.focus.clone()),
            None => (String::new(), self.focus_root.clone()),
        };
        let focused = focus.is_focused(window);
        // Single-line box: show one flattened line clipped to the box, so long
        // drafts and pasted prompts never overflow over the rest of the screen.
        let text_for_value = text.replace(['\n', '\r'], " ");
        let sc = crate::scale::current();
        div()
            .id(format!("input-{}", id))
            .track_focus(&focus)
            .h(px(crate::scale::hit_height(crate::scale::scale(30., sc))))
            .overflow_hidden()
            .px(px(crate::scale::scale(10., sc)))
            .rounded(px(9.))
            .flex()
            .items_center()
            .bg(if focused {
                hx(p.panel_hi)
            } else {
                hx(p.bg_deep)
            })
            .border_1()
            .border_color(if focused {
                hxa(p.cyan, 0.85)
            } else {
                hx(p.border)
            })
            .when(self.settings.one_ui, |v| {
                v.rounded(px(crate::views_one::style::CONTROL))
                    .bg(hx(p.panel))
                    .tab_stop(true)
                    .hover(|s| s.border_color(hx(p.cyan)))
                    .focus_visible(|s| s.border_color(hx(p.amber)))
            })
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    this.focus_input(id, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                this.input_key(id, ev, window, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .font_family(FONT_MONO)
                    .text_size(px(crate::scale::font(11.5, sc)))
                    .when(self.settings.one_ui, |s| {
                        s.font_family(FONT_UI)
                            .text_size(px(crate::scale::font(crate::views_one::style::BODY, sc)))
                    })
                    .when(text.is_empty(), |el| {
                        el.text_color(hx(p.faint)).child(placeholder.to_string())
                    })
                    .when(!text.is_empty(), |el| {
                        el.text_color(hx(p.text)).child(text_for_value)
                    })
                    .when(focused, |el| {
                        el.child(
                            div()
                                .w(px(2.))
                                .h(px(14.))
                                .ml(px(1.))
                                .flex_none()
                                .bg(accent_gradient(p.cyan)),
                        )
                    }),
            )
    }

    /// Multi-line text input for the CODE editor. Uses the same InputState,
    /// focus, and key handling as `input_box` (Enter inserts a newline for
    /// `codeedit` in app.rs); newlines are shown and the box scrolls.
    pub fn multi_input_box(
        &self,
        id: &'static str,
        placeholder: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = pal();
        let (text, focus) = match self.inputs.get(id) {
            Some(s) => (s.text.clone(), s.focus.clone()),
            None => (String::new(), self.focus_root.clone()),
        };
        let focused = focus.is_focused(window);
        let text_for_value = text.clone();
        let sc = crate::scale::current();
        div()
            .id(format!("multinput-{}", id))
            .track_focus(&focus)
            .flex()
            .flex_col()
            .w_full()
            .h(px(crate::scale::scale(210., sc)))
            .px(px(crate::scale::scale(10., sc)))
            .py(px(crate::scale::scale(8., sc)))
            .rounded(px(9.))
            .overflow_y_scroll()
            .bg(if focused {
                hx(p.panel_hi)
            } else {
                hx(p.bg_deep)
            })
            .border_1()
            .border_color(if focused {
                hxa(p.cyan, 0.85)
            } else {
                hx(p.border)
            })
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    this.focus_input(id, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                this.input_key(id, ev, window, cx);
            }))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(crate::scale::font(11.5, sc)))
                    .line_height(px(crate::scale::font(16., sc)))
                    .when(text.is_empty(), |el| {
                        el.text_color(hx(p.faint)).child(placeholder.to_string())
                    })
                    .when(!text.is_empty(), |el| {
                        el.text_color(hx(p.text))
                            .whitespace_normal()
                            .child(text_for_value)
                    }),
            )
    }
}
