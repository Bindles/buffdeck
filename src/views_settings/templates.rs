//! TEMPLATES card: saved prompt templates list, edit, save, reorder, delete,
//! import and export.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::{hx, hxa, pal};
use crate::util::*;
use crate::views_common::card;
use crate::widgets::*;

use super::msg_row;

impl AppView {
    fn tpl_set_msg(&mut self, msg: impl Into<String>, ok: bool, cx: &mut Context<Self>) {
        self.settings_ui.tpl_msg = Some((msg.into(), ok));
        cx.notify();
    }

    fn tpl_save(&mut self, cx: &mut Context<Self>) {
        let name = self.input_text("tplname").trim().to_string();
        let text = self.input_text("tpltext").to_string();
        if name.is_empty() || text.trim().is_empty() {
            self.tpl_set_msg("A template needs a name and text.", false, cx);
            return;
        }
        let mut list = crate::templates::load();
        let res = match list.iter_mut().find(|t| t.name == name) {
            Some(existing) => {
                existing.text = text;
                crate::templates::save(&list).map(|_| format!("Template '{}' saved.", name))
            }
            None => match crate::templates::add(
                &mut list,
                crate::templates::Template {
                    name: name.clone(),
                    text,
                },
            ) {
                Ok(()) => {
                    crate::templates::save(&list).map(|_| format!("Template '{}' added.", name))
                }
                Err(e) => Err(e),
            },
        };
        match res {
            Ok(m) => {
                self.settings_ui.tpl_sel = Some(name);
                self.tpl_set_msg(m, true, cx);
            }
            Err(e) => self.tpl_set_msg(e, false, cx),
        }
    }

    fn tpl_edit(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(t) = crate::templates::load()
            .into_iter()
            .find(|t| t.name == name)
        {
            self.set_input_text("tplname", t.name.clone());
            self.set_input_text("tpltext", t.text);
            self.settings_ui.tpl_sel = Some(t.name);
            self.settings_ui.tpl_msg = Some((
                "Editing template. Change the name or text, then SAVE.".to_string(),
                true,
            ));
            cx.notify();
        }
    }

    fn tpl_delete(&mut self, name: &str, cx: &mut Context<Self>) {
        let mut list = crate::templates::load();
        if crate::templates::remove(&mut list, name) {
            match crate::templates::save(&list) {
                Ok(()) => {
                    if self.settings_ui.tpl_sel.as_deref() == Some(name) {
                        self.settings_ui.tpl_sel = None;
                    }
                    self.tpl_set_msg(format!("Template '{}' deleted.", name), true, cx);
                }
                Err(e) => self.tpl_set_msg(e, false, cx),
            }
        } else {
            self.tpl_set_msg(format!("Template '{}' not found.", name), false, cx);
        }
    }

    fn tpl_move(&mut self, name: &str, up: bool, cx: &mut Context<Self>) {
        let mut list = crate::templates::load();
        if let Some(idx) = list.iter().position(|t| t.name == name) {
            let moved = if up {
                crate::templates::move_up(&mut list, idx)
            } else {
                crate::templates::move_down(&mut list, idx)
            };
            if moved {
                match crate::templates::save(&list) {
                    Ok(()) => {
                        self.settings_ui.tpl_msg = None;
                        cx.notify();
                    }
                    Err(e) => self.tpl_set_msg(e, false, cx),
                }
            }
        }
    }

    fn tpl_import(&mut self, cx: &mut Context<Self>) {
        let raw = self.input_text("tplimport").to_string();
        let imported = match crate::templates::import_json(&raw) {
            Ok(list) => list,
            Err(e) => {
                self.tpl_set_msg(e, false, cx);
                return;
            }
        };
        let mut list = crate::templates::load();
        let mut added = 0usize;
        let mut skipped = 0usize;
        for t in imported {
            let name = t.name.clone();
            if list.iter().any(|x| x.name == name) {
                if let Some(existing) = list.iter_mut().find(|x| x.name == name) {
                    existing.text = t.text;
                }
                skipped += 1;
            } else if crate::templates::add(&mut list, t).is_ok() {
                added += 1;
            }
        }
        match crate::templates::save(&list) {
            Ok(()) => {
                self.clear_input("tplimport");
                self.tpl_set_msg(
                    format!("Imported {} template(s) ({} replaced).", added, skipped),
                    true,
                    cx,
                );
            }
            Err(e) => self.tpl_set_msg(e, false, cx),
        }
    }

    fn tpl_export(&mut self, cx: &mut Context<Self>) {
        let list = crate::templates::load();
        let text = crate::templates::export_json(&list);
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
        self.tpl_set_msg(
            format!(
                "Exported {} template(s) to the clipboard as JSON.",
                list.len()
            ),
            true,
            cx,
        );
    }

    /// TEMPLATES card (item 18): list, add/edit, reorder, delete, import, export.
    pub(super) fn templates_card(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let list = crate::templates::load();
        let sel = self.settings_ui.tpl_sel.clone();
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Saved prompts live in templates.json. Write {{fields}} in the text; the DECK message box and `buffdeck-msg ask --template <name> key=value` fill them in."),
            );
        if list.is_empty() {
            body = body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child("No templates yet. Add one below."),
            );
        }
        for t in &list {
            let name = t.name.clone();
            let is_sel = sel.as_deref() == Some(name.as_str());
            let fields = crate::templates::fields(&t.text);
            let n_edit = name.clone();
            let n_up = name.clone();
            let n_down = name.clone();
            let n_del = name.clone();
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .px(px(10.))
                .py(px(8.))
                .rounded(px(9.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(if is_sel {
                    hxa(p.violet, 0.6)
                } else {
                    hx(p.border)
                })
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
                                .text_size(px(11.))
                                .text_color(hx(p.text))
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .truncate()
                                .child(one_line(&t.text, 90)),
                        )
                        .when(!fields.is_empty(), |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.cyan))
                                    .child(format!("fields: {}", fields.join(", "))),
                            )
                        }),
                )
                .child(
                    button_base(format!("tpl-edit-{}", name), "EDIT", p.cyan, false)
                        .on_click(cx.listener(move |this, _, _, cx| this.tpl_edit(&n_edit, cx))),
                )
                .child(
                    button_base(format!("tpl-up-{}", name), "↑", p.muted, false).on_click(
                        cx.listener(move |this, _, _, cx| this.tpl_move(&n_up, true, cx)),
                    ),
                )
                .child(
                    button_base(format!("tpl-down-{}", name), "↓", p.muted, false).on_click(
                        cx.listener(move |this, _, _, cx| this.tpl_move(&n_down, false, cx)),
                    ),
                )
                .child(
                    button_base(format!("tpl-del-{}", name), "DELETE", p.rose, false)
                        .on_click(cx.listener(move |this, _, _, cx| this.tpl_delete(&n_del, cx))),
                );
            row = row.child(div().flex_none());
            body = body.child(row);
        }
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(div().w(px(170.)).child(self.input_box(
                    "tplname",
                    "template name",
                    window,
                    cx,
                )))
                .child(div().flex_1().min_w(px(220.)).child(self.input_box(
                    "tpltext",
                    "prompt text with {{fields}}",
                    window,
                    cx,
                )))
                .child(
                    button_base("tpl-save", "SAVE TEMPLATE", p.violet, true)
                        .on_click(cx.listener(|this, _, _, cx| this.tpl_save(cx))),
                ),
        );
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(div().flex_1().min_w(px(220.)).child(self.input_box(
                    "tplimport",
                    "paste exported template JSON here",
                    window,
                    cx,
                )))
                .child(
                    button_base("tpl-import", "IMPORT", p.lime, false)
                        .on_click(cx.listener(|this, _, _, cx| this.tpl_import(cx))),
                )
                .child(
                    button_base("tpl-export", "EXPORT", p.muted, false)
                        .on_click(cx.listener(|this, _, _, cx| this.tpl_export(cx))),
                ),
        );
        if let Some((m, ok)) = self.settings_ui.tpl_msg.clone() {
            body = body.child(msg_row(m, if ok { p.lime } else { p.rose }));
        }
        card(
            "TEMPLATES",
            "saved prompts with fill-in fields",
            p.violet,
            body.into_any_element(),
        )
        .into_any_element()
    }
}
