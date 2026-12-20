//! ABOUT & SHORTCUTS card: version and paths, COPY DIAGNOSTICS, the shortcut
//! remap rows (advanced only) and the quick help line.

use gpui_kit::*;

use crate::actions;
use crate::app::AppView;
use crate::config;
use crate::theme::{hx, hxa, pal};
use crate::views_common::card;
use crate::widgets::*;

impl AppView {
    /// ABOUT & SHORTCUTS card: paths, diagnostics and shortcut remapping.
    pub(super) fn about_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let copy_diag = button_base("copy-diagnostics", "COPY DIAGNOSTICS", p.cyan, false)
            .on_click(cx.listener(|this, _, _, cx| {
                let rows = crate::checks::run_checks();
                let text = crate::checks::diagnostics_text(&rows);
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                this.toast(
                    "Diagnostics copied to clipboard (no keys or tokens)",
                    pal().lime,
                );
            }));
        let mut about_body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(key_value(
                "BUFFDECK VERSION",
                format!("v{}", config::VERSION),
                p.text,
            ))
            .child(key_value(
                "CONFIG HOME",
                config::buffdeck_home().to_string_lossy().to_string(),
                p.text_soft,
            ))
            .child(key_value(
                "LOG FILE",
                crate::log::log_path().to_string_lossy().to_string(),
                p.text_soft,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(copy_diag)
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(
                                "buffdeck --doctor prints the same health checks in a terminal.",
                            ),
                    ),
            );
        if self.settings_advanced {
            about_body = about_body.child(section_label("SHORTCUTS", p.muted));
            let capture = self.shortcut_capture.clone();
            let override_count = crate::keymap::override_count();
            if let Some(cap_id) = capture.as_deref() {
                let title = actions::actions()
                    .iter()
                    .find(|a| a.id == cap_id)
                    .map(|a| a.title)
                    .unwrap_or("this action");
                about_body = about_body.child(
                    div()
                        .w_full()
                        .px(px(8.))
                        .py(px(5.))
                        .rounded(px(7.))
                        .bg(hxa(p.amber, 0.12))
                        .border_1()
                        .border_color(hxa(p.amber, 0.4))
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.amber))
                        .whitespace_normal()
                        .child(format!("Press a new key for {}… Esc cancels.", title)),
                );
            }
            for a in actions::actions() {
                let Some(key) = actions::effective_key(a) else {
                    continue;
                };
                let id: &'static str = a.id;
                let is_over = crate::keymap::has_override(id);
                let capturing = capture.as_deref() == Some(id);
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .min_w_0()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.text_soft))
                            .truncate()
                            .child(a.title),
                    )
                    .child(pill(actions::pretty_key(&key), p.cyan, 0.10, p.cyan))
                    .child(
                        button_base(
                            format!("shortcut-remap-{}", id),
                            if capturing { "PRESS KEY…" } else { "REMAP" },
                            if capturing { p.amber } else { p.cyan },
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.shortcut_remap_start(id, cx);
                        })),
                    );
                if is_over {
                    row = row.child(
                        button_base(format!("shortcut-clear-{}", id), "RESET", p.muted, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.shortcut_clear(id, cx);
                            })),
                    );
                }
                about_body = about_body.child(row);
            }
            let mut foot = div()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .w_full()
                .pt(px(2.))
                .child(hint_line(
                    "Click REMAP, then press a new key with Ctrl or Alt (or F1–F12). Conflicts are refused. Esc cancels. Saved in keymap.json.",
                ));
            if override_count > 0 {
                foot = foot.child(
                    button_base("shortcut-reset-all", "RESET ALL", p.muted, false)
                        .on_click(cx.listener(|this, _, _, cx| this.shortcut_reset_all(cx))),
                );
            }
            about_body = about_body.child(foot);
        }
        about_body = about_body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child("Click a terminal to type · right-click pastes · Ctrl+Shift+V pastes to the terminal · Esc leaves an input box · F1 or Ctrl+K work from any screen. Use the pencil in the right sidebar to edit panels."),
        );
        card(
            "ABOUT & SHORTCUTS",
            "paths and quick help",
            p.muted,
            about_body.into_any_element(),
        )
        .into_any_element()
    }
}
