//! AGENT MESSAGE prompt template fill card and template chips.

use super::super::*;

impl AppView {
    pub(super) fn panel_msg_templates(
        &mut self,
        mut col: Div,
        window: &mut Window,
        cx: &mut Context<Self>,
        has_any: bool,
    ) -> Div {
        // Prompt templates (item 18).
        let p = pal();
        let tpls = templates::load();
        if let Some((name, fields)) = self.panel_ui.tpl_fill.clone() {
            let hints: Vec<String> = fields.iter().map(|f| format!("{{{{{}}}}}", f)).collect();
            let mut fill = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(9.))
                .rounded(px(9.))
                .bg(hxa(p.violet, 0.07))
                .border_1()
                .border_color(hxa(p.violet, 0.35))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.violet))
                        .whitespace_normal()
                        .child(format!(
                            "TEMPLATE {} · fill {} as name=value words (e.g. project=app)",
                            name,
                            hints.join(" ")
                        )),
                )
                .child(self.input_box("tplfill", "project=app branch=main", window, cx));
            let insert = button_base("tpl-insert", "INSERT", p.muted, false)
                .on_click(cx.listener(|this, _, window, cx| this.tpl_finish(false, window, cx)));
            let send = button_base("tpl-send", "SEND", p.cyan, true)
                .on_click(cx.listener(|this, _, window, cx| this.tpl_finish(true, window, cx)));
            let cancel = button_base("tpl-cancel", "CANCEL", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.panel_ui.tpl_fill = None;
                    this.clear_input("tplfill");
                    cx.notify();
                },
            ));
            fill = fill.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(insert)
                    .child(send)
                    .child(cancel),
            );
            col = col.child(fill);
        } else if !tpls.is_empty() && has_any {
            let mut chips = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .w_full()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .child("TEMPLATES"),
                );
            for t in &tpls {
                let name = t.name.clone();
                let has_fields = !templates::fields(&t.text).is_empty();
                let label = if has_fields {
                    format!("{} …", t.name)
                } else {
                    t.name.clone()
                };
                chips =
                    chips.child(
                        div()
                            .id(format!("tpl-chip-{}", t.name))
                            .h(px(22.))
                            .px(px(7.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .border_1()
                            .border_color(hxa(p.violet, 0.3))
                            .bg(hxa(p.violet, 0.06))
                            .hover(|s| s.bg(hxa(p.violet, 0.16)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.tpl_open(&name, window, cx)
                            }))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.violet))
                                    .child(label),
                            ),
                    );
            }
            col = col.child(chips);
        }
        col
    }
}
