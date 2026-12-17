use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::{hx, hxa, pal};
use crate::widgets::*;

pub fn page_header(title: &str, subtitle: &str, accent: u32, right: Option<AnyElement>) -> Div {
    let p = pal();
    let mut row = div()
        .flex()
        .items_center()
        .gap_3()
        .w_full()
        .pb(px(14.))
        .child(div().w(px(4.)).h(px(36.)).rounded(px(999.)).bg(hx(accent)))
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
                        .text_size(px(21.))
                        .text_color(hx(p.text))
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child(subtitle.to_string()),
                ),
        );
    if let Some(r) = right {
        row = row.child(r);
    }
    row
}

pub fn card(title: &str, subtitle: &str, accent: u32, body: AnyElement) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p(px(16.))
        .rounded(px(14.))
        .bg(hx(p.panel))
        .border_1()
        .border_color(hx(p.border))
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(3.)).h(px(13.)).rounded(px(999.)).bg(hx(accent)))
                .child(section_label(title.to_uppercase(), p.text_soft))
                .when(!subtitle.is_empty(), |el| {
                    el.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(subtitle.to_string()),
                    )
                }),
        )
        .child(body)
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
        let text_for_value = text.clone();
        div()
            .id(format!("input-{}", id))
            .track_focus(&focus)
            .h(px(30.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .bg(if focused { hx(p.panel_hi) } else { hx(p.bg_deep) })
            .border_1()
            .border_color(if focused { hxa(p.cyan, 0.7) } else { hx(p.border) })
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
                    .font_family(FONT_MONO)
                    .text_size(px(11.5))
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
                                .bg(hx(p.cyan)),
                        )
                    }),
            )
    }
}
