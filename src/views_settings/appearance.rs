//! APPEARANCE card: theme tiles, UI scale pills, reduce-motion toggle and the
//! live preview tile.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::config::THEMES;
use crate::theme::{self, hx, hxa, pal};
use crate::util::*;
use crate::views_common::card;
use crate::widgets::*;

impl AppView {
    /// APPEARANCE card: themes, UI scale and comfort settings.
    pub(super) fn appearance_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let mut theme_row = div().flex().gap_3().w_full().flex_wrap();
        for (id, label) in THEMES {
            let pal_t = match id {
                "neon" => theme::NEON,
                "midnight" => theme::MIDNIGHT,
                "daylight" => theme::DAYLIGHT,
                _ => theme::UNIX,
            };
            let active = self.settings.theme == id;
            let id_s = id.to_string();
            let tile = div()
                .id(format!("theme-{}", id))
                .flex()
                .flex_col()
                .gap_2()
                .flex_1()
                .min_w(px(190.))
                .p(px(12.))
                .rounded(px(11.))
                .cursor_pointer()
                .bg(hx(pal_t.bg))
                .border_1()
                .border_color(if active { hx(pal_t.cyan) } else { hx(p.border) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_theme(&id_s, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(11.5))
                                .text_color(hx(pal_t.text))
                                .child(label.to_string()),
                        )
                        .when(active, |el| {
                            el.child(pill("ACTIVE", pal_t.cyan, 0.16, pal_t.cyan))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .p(px(8.))
                        .rounded(px(8.))
                        .bg(hx(pal_t.panel))
                        .border_1()
                        .border_color(hx(pal_t.border))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .w(px(26.))
                                        .h(px(5.))
                                        .rounded(px(999.))
                                        .bg(hx(pal_t.cyan)),
                                )
                                .child(
                                    div()
                                        .w(px(16.))
                                        .h(px(5.))
                                        .rounded(px(999.))
                                        .bg(hx(pal_t.violet)),
                                )
                                .child(
                                    div()
                                        .w(px(12.))
                                        .h(px(5.))
                                        .rounded(px(999.))
                                        .bg(hx(pal_t.lime)),
                                )
                                .child(
                                    div()
                                        .w(px(10.))
                                        .h(px(5.))
                                        .rounded(px(999.))
                                        .bg(hx(pal_t.pink)),
                                ),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(pal_t.text_soft))
                                .child("$ freebuff  ·  BuffDeck deck"),
                        ),
                );
            theme_row = theme_row.child(tile);
        }
        let mut appearance_body = div().flex().flex_col().gap_3().w_full().child(theme_row);
        let cur_scale = self.settings.ui_scale;
        let mut scale_row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(section_label("UI SCALE", p.muted));
        for s in crate::scale::UiScale::all() {
            let s = *s;
            let active = s == cur_scale;
            scale_row = scale_row.child(
                div()
                    .id(format!("scale-{}", s.percent()))
                    .h(px(crate::scale::hit_height(26.)))
                    .px(px(12.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(active, |el| {
                        el.bg(hxa(p.cyan, 0.16)).border_color(hxa(p.cyan, 0.65))
                    })
                    .when(!active, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|st| st.border_color(hxa(p.cyan, 0.45)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.ui_scale = s;
                        crate::scale::set_current(s);
                        this.save_settings();
                        this.toast(format!("UI scale: {}%", s.percent()), pal().cyan);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(if active { p.cyan } else { p.muted }))
                            .child(format!("{}%", s.percent())),
                    ),
            );
        }
        appearance_body = appearance_body.child(scale_row);
        let reduce = self.settings.reduce_motion;
        let reduce_btn = if reduce {
            button_base("reduce-motion", "ON", p.lime, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.reduce_motion = false;
                    this.save_settings();
                    cx.notify();
                },
            ))
        } else {
            button_base("reduce-motion", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.reduce_motion = true;
                    this.save_settings();
                    cx.notify();
                },
            ))
        };
        appearance_body = appearance_body.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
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
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(p.text))
                                .child("REDUCE MOTION"),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .child("Freezes the sample motion dot below. BuffDeck has no other live animations yet."),
                        ),
                )
                .child(reduce_btn),
        );
        // Live preview tile: shows the chosen scale and motion setting.
        let alpha = crate::scale::pulse_alpha(now_ms(), reduce);
        appearance_body = appearance_body.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .p(px(crate::scale::scale(10.0, cur_scale)))
                .rounded(px(10.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(dot(p.lime, !reduce && alpha > 0.4))
                .child(
                    div()
                        .w(px(crate::scale::scale(120.0, cur_scale)))
                        .h(px(crate::scale::hit_height(8.0)))
                        .rounded(px(999.))
                        .bg(hxa(p.cyan, 0.3))
                        .child(
                            div()
                                .w(px(crate::scale::scale(72.0, cur_scale)))
                                .h_full()
                                .rounded(px(999.))
                                .bg(hx(p.cyan)),
                        ),
                )
                .child(pill(
                    format!("{}% · sample", cur_scale.percent()),
                    p.cyan,
                    0.1,
                    p.cyan,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(crate::scale::font(10.0, cur_scale)))
                        .text_color(hx(p.text_soft))
                        .child("Preview text"),
                ),
        );
        card(
            "APPEARANCE",
            "themes, UI scale, and comfort",
            p.cyan,
            appearance_body.into_any_element(),
        )
        .into_any_element()
    }
}
