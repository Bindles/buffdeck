//! WIRE top bar button and live host-only wire panel (reads all PCs' wire.log).

use super::super::*;

impl AppView {
    pub(super) fn render_wire_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = pal();
        let on = self.settings.wire_view;
        let color = if on { p.lime } else { p.muted };
        div()
            .id("wire-toggle")
            .flex()
            .items_center()
            .justify_center()
            .gap_1()
            .h(px(30.))
            .px(px(9.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(self.settings.one_ui, crate::views_one::style::control)
            .bg(if on {
                hxa(p.lime, 0.16)
            } else {
                hxa(p.panel_hi, 0.6)
            })
            .border_1()
            .border_color(if on { hxa(p.lime, 0.55) } else { hx(p.border) })
            .hover(|s| s.bg(hxa(p.lime, 0.16)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.wire_view = !this.settings.wire_view;
                this.wire_refresh_ms = 0;
                if !this.settings.wire_view {
                    this.wire_lines.clear();
                }
                this.save_settings();
                cx.notify();
            }))
            .child(icon(IconName::Monitor, color, 14.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.5))
                    .text_color(hx(color))
                    .child("WIRE"),
            )
    }

    pub(super) fn render_wire_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let on = self.settings.wire_view;
        let mut list = div()
            .id("wire-list")
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(460.))
            .overflow_y_scroll();
        if self.wire_lines.is_empty() {
            list = list.child(
                div()
                    .p(px(12.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(p.muted))
                    .child("No wire lines yet. Waiting for asus, legion and aw logs."),
            );
        }
        for (i, line) in self.wire_lines.iter().rev().take(180).enumerate() {
            let (color, label) = match line.kind {
                crate::wire_view::WireKind::Injection => (p.cyan, "INJECT"),
                crate::wire_view::WireKind::Answer => (p.lime, "ANSWER"),
                crate::wire_view::WireKind::Status => (p.amber, "STATUS"),
                crate::wire_view::WireKind::Toast => (p.violet, "TOAST"),
                crate::wire_view::WireKind::Info => (p.muted, "INFO"),
            };
            list = list.child(
                div()
                    .id(format!("wire-item-{}", i))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .w_full()
                    .p(px(7.))
                    .rounded(px(8.))
                    .bg(hxa(p.bg_deep, 0.55))
                    .border_1()
                    .border_color(hxa(p.border, 0.6))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(dot(color, false))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(9.5))
                                    .text_color(hx(color))
                                    .child(label),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.text_soft))
                                    .child(line.pc.to_uppercase()),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.muted))
                                    .child(line.time.clone()),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(line.body.clone()),
                    ),
            );
        }
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .px(px(4.))
            .child(section_label("WIRE · HOST", p.text_soft))
            .child(div().flex_1())
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.muted))
                    .child(format!("{} lines · live", self.wire_lines.len())),
            )
            .child(
                div()
                    .id("wire-switch")
                    .h(px(24.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .bg(if on { hxa(p.lime, 0.16) } else { hx(p.bg_deep) })
                    .border_color(if on { hxa(p.lime, 0.6) } else { hx(p.border) })
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.5))
                    .text_color(hx(if on { p.lime } else { p.muted }))
                    .child(if on { "SWITCH: ON" } else { "SWITCH: OFF" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.wire_view = !this.settings.wire_view;
                        this.wire_refresh_ms = 0;
                        if !this.settings.wire_view {
                            this.wire_lines.clear();
                        }
                        this.save_settings();
                        cx.notify();
                    })),
            );
        let panel = div()
            .id("wire-panel")
            .w(relative(0.96))
            .max_w(px(640.))
            .flex()
            .flex_col()
            .gap_2()
            .p(px(10.))
            .rounded(px(12.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.lime, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(header)
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.muted))
                    .px(px(4.))
                    .child("Host only: reads wires/<pc>/out/wire.log for ASUS, LEGION and AW."),
            )
            .child(list);
        div()
            .id("wire-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_end()
            .items_start()
            .pt(px(TOPBAR_H + 6.0))
            .pr(px(16.))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.settings.wire_view = false;
                    this.wire_lines.clear();
                    this.save_settings();
                    cx.notify();
                }),
            )
            .child(panel)
            .into_any_element()
    }
}
