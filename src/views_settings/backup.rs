//! BACKUP & RESET card: export, import with preview, apply, and typed reset.

use gpui_kit::*;

use crate::app::AppView;
use crate::config;
use crate::theme::{hx, hxa, pal};
use crate::util::*;
use crate::views_common::card;
use crate::widgets::*;

use super::SettingsUi;
use super::msg_row;

impl AppView {
    fn backup_note(&mut self, msg: impl Into<String>, ok: bool, cx: &mut Context<Self>) {
        self.settings_ui.backup_msg = Some((msg.into(), ok));
        cx.notify();
    }

    fn backup_export(&mut self, cx: &mut Context<Self>) {
        let include_log = self.settings_ui.backup_include_log;
        let include_key = self.settings_ui.backup_include_key;
        let home = config::buffdeck_home();
        let settings_json = match serde_json::to_string_pretty(&self.settings) {
            Ok(s) => s,
            Err(e) => {
                return self.backup_note(format!("Could not encode settings: {}", e), false, cx);
            }
        };
        let msg_text = if include_log {
            std::fs::read_to_string(home.join("messages.json")).ok()
        } else {
            None
        };
        let text = match crate::backup::export_text(
            &settings_json,
            msg_text.as_deref(),
            include_key,
            now_ms(),
        ) {
            Ok(t) => t,
            Err(e) => return self.backup_note(e, false, cx),
        };
        let typed = self.input_text("backuppath").trim().to_string();
        let path = if typed.is_empty() {
            crate::backup::backup_path(&home.join("backups"), now_ms())
        } else {
            let p = std::path::PathBuf::from(&typed);
            if typed.ends_with('/') || p.is_dir() {
                crate::backup::backup_path(&p, now_ms())
            } else {
                p
            }
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.set_input_text("backuppath", path.display().to_string());
                self.backup_note(
                    format!(
                        "Exported setup to {}{}.",
                        path.display(),
                        if include_log {
                            " (with the message log)"
                        } else {
                            ""
                        }
                    ),
                    true,
                    cx,
                );
            }
            Err(e) => self.backup_note(format!("Could not write backup: {}", e), false, cx),
        }
    }

    fn backup_import(&mut self, cx: &mut Context<Self>) {
        let typed = self.input_text("backuppath").trim().to_string();
        if typed.is_empty() {
            return self.backup_note(
                "Enter the backup file path in the box, or run EXPORT SETUP first.",
                false,
                cx,
            );
        }
        let text = match std::fs::read_to_string(&typed) {
            Ok(t) => t,
            Err(e) => {
                return self.backup_note(format!("Could not read {}: {}", typed, e), false, cx);
            }
        };
        let backup = match crate::backup::parse_import(&text) {
            Ok(b) => b,
            Err(e) => return self.backup_note(e, false, cx),
        };
        let current = serde_json::to_value(&self.settings).unwrap_or(serde_json::Value::Null);
        let lines = crate::backup::diff_summary(&current, &backup.settings);
        self.settings_ui.import_preview = Some((typed, lines));
        self.settings_ui.backup_msg = None;
        cx.notify();
    }

    fn backup_apply(&mut self, cx: &mut Context<Self>) {
        let Some((path, _)) = self.settings_ui.import_preview.clone() else {
            return;
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                return self.backup_note(format!("Could not read {}: {}", path, e), false, cx);
            }
        };
        let backup = match crate::backup::parse_import(&text) {
            Ok(b) => b,
            Err(e) => return self.backup_note(e, false, cx),
        };
        let home = config::buffdeck_home();
        let _ = std::fs::create_dir_all(&home);
        // Timestamped safety backup of the current files first.
        let safety = crate::backup::backup_path(&home.join("backups"), now_ms());
        if let Some(dir) = safety.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let cur_json = serde_json::to_string_pretty(&config::load_settings()).unwrap_or_default();
        let cur_msg = std::fs::read_to_string(home.join("messages.json")).ok();
        if let Ok(safety_text) =
            crate::backup::export_text(&cur_json, cur_msg.as_deref(), true, now_ms())
        {
            let _ = std::fs::write(&safety, safety_text);
        }
        let write = (|| -> Result<(), String> {
            let s = serde_json::to_string_pretty(&backup.settings).map_err(|e| e.to_string())?;
            std::fs::write(home.join("settings.json"), s)
                .map_err(|e| format!("could not write settings.json: {}", e))?;
            if let Some(m) = &backup.messages {
                let m = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
                std::fs::write(home.join("messages.json"), m)
                    .map_err(|e| format!("could not write messages.json: {}", e))?;
            }
            Ok(())
        })();
        if let Err(e) = write {
            return self.backup_note(format!("Import failed: {}", e), false, cx);
        }
        self.reload_settings_after_import();
        // Apply an imported message log to the running router and the panel.
        if backup.messages.is_some() {
            self.control.reload_saved_state();
        }
        self.msg_reply = None;
        self.msg_wait = None;
        self.panel_ui = Default::default();
        self.settings_ui.import_preview = None;
        self.backup_note(
            format!(
                "Imported setup from {}. Previous files are saved in {}.",
                path,
                safety.display()
            ),
            true,
            cx,
        );
        self.last_history_scan_ms = 0;
    }

    fn reload_settings_after_import(&mut self) {
        self.settings = config::load_settings();
        crate::theme::set_theme(&self.settings.theme);
        crate::scale::set_current(self.settings.ui_scale);
        self.notify_prefs = crate::notify::NotifyPrefs {
            reply: self.settings.notify_reply,
            dropped: self.settings.notify_dropped,
            turn_ended: self.settings.notify_turn,
            peer_offline: self.settings.notify_peer,
            desktop: self.settings.notify_desktop,
            autonomy: self.settings.notify_autonomy,
            ..Default::default()
        };
        crate::tray::set_enabled(self.settings.notify_tray);
        self.save_settings();
    }

    fn reset_all(&mut self, cx: &mut Context<Self>) {
        if self.input_text("resetconfirm").trim() != "RESET" {
            self.settings_ui.reset_msg =
                Some(("Type RESET in the box, then click RESET ALL.".into(), false));
            cx.notify();
            return;
        }
        let home = config::buffdeck_home();
        match crate::backup::reset_files(&home) {
            Ok(removed) => {
                self.settings = config::Settings::default();
                crate::theme::set_theme(&self.settings.theme);
                crate::scale::set_current(self.settings.ui_scale);
                self.save_settings();
                // Clear the running router and panel state with the saved files.
                self.control.clear_saved_state();
                self.msg_reply = None;
                self.msg_wait = None;
                self.panel_ui = Default::default();
                self.notify_prefs = crate::notify::NotifyPrefs {
                    reply: self.settings.notify_reply,
                    dropped: self.settings.notify_dropped,
                    turn_ended: self.settings.notify_turn,
                    peer_offline: self.settings.notify_peer,
                    desktop: self.settings.notify_desktop,
                    autonomy: self.settings.notify_autonomy,
                    ..Default::default()
                };
                crate::tray::set_enabled(false);
                self.settings_ui = SettingsUi::default();
                self.settings_ui.reset_msg = Some((
                    format!(
                        "Reset complete. Removed {} file(s) in {}. CLI profiles, the CLI binary, and logs stay.",
                        removed.len(),
                        home.display()
                    ),
                    true,
                ));
                self.set_input_text("machine", self.settings.machine_name.clone());
                self.set_input_text("port", self.settings.fleet_port.to_string());
                self.clear_input("resetconfirm");
                self.last_history_scan_ms = 0;
                self.last_profiles_refresh_ms = 0;
            }
            Err(e) => {
                self.settings_ui.reset_msg = Some((format!("Reset failed: {}", e), false));
            }
        }
        cx.notify();
    }

    /// BACKUP & RESET card (item 25): export, import with preview, typed reset.
    pub(super) fn backup_card(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let include_log = self.settings_ui.backup_include_log;
        let include_key = self.settings_ui.backup_include_key;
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
                    .child("EXPORT SETUP writes one JSON file with settings (theme, PC name, account labels, peers, layout) and, if chosen, the message log. Keys, tokens, CLI credentials, and ctl.env are left out. IMPORT SETUP shows what will change, writes a timestamped backup first, then applies it."),
            );
        let log_btn = if include_log {
            button_base("backup-log", "ON", p.lime, true).on_click(cx.listener(|this, _, _, cx| {
                this.settings_ui.backup_include_log = false;
                cx.notify();
            }))
        } else {
            button_base("backup-log", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings_ui.backup_include_log = true;
                    cx.notify();
                },
            ))
        };
        let key_btn = if include_key {
            button_base("backup-key", "ON", p.amber, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings_ui.backup_include_key = false;
                    cx.notify();
                },
            ))
        } else {
            button_base("backup-key", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings_ui.backup_include_key = true;
                    cx.notify();
                },
            ))
        };
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.text_soft))
                                .child("INCLUDE MESSAGE LOG"),
                        )
                        .child(log_btn),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.text_soft))
                                .child("INCLUDE msg_key (off by default)"),
                        )
                        .child(key_btn),
                ),
        );
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(div().flex_1().min_w(px(220.)).child(self.input_box(
                    "backuppath",
                    "backup file path (empty = <home>/backups)",
                    window,
                    cx,
                )))
                .child(
                    button_base("backup-export", "EXPORT SETUP", p.cyan, true)
                        .on_click(cx.listener(|this, _, _, cx| this.backup_export(cx))),
                )
                .child(
                    button_base("backup-import", "IMPORT SETUP", p.amber, false)
                        .on_click(cx.listener(|this, _, _, cx| this.backup_import(cx))),
                ),
        );
        if let Some((path, lines)) = self.settings_ui.import_preview.clone() {
            let mut preview = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(10.))
                .rounded(px(9.))
                .bg(hxa(p.amber, 0.07))
                .border_1()
                .border_color(hxa(p.amber, 0.4))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.amber))
                        .child(format!("IMPORT PREVIEW · {}", path)),
                );
            if lines.is_empty() {
                preview = preview.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .child("No setup changes detected."),
                );
            }
            for l in &lines {
                preview = preview.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(l.clone()),
                );
            }
            preview = preview.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        button_base("backup-apply", "APPLY IMPORT", p.lime, true)
                            .on_click(cx.listener(|this, _, _, cx| this.backup_apply(cx))),
                    )
                    .child(
                        button_base("backup-cancel", "CANCEL", p.muted, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.settings_ui.import_preview = None;
                                cx.notify();
                            }),
                        ),
                    ),
            );
            body = body.child(preview);
        }
        if let Some((m, ok)) = self.settings_ui.backup_msg.clone() {
            body = body.child(msg_row(m, if ok { p.lime } else { p.rose }));
        }
        body = body
            .child(div().h(px(4.)))
            .child(section_label("RESET", p.rose))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Clears settings, layout, UI state, message log, history pins and notes, rules, and templates in the BuffDeck home folder. CLI profiles (profiles/ and ~/.config/manicode), the CLI binary, inbox files, and logs stay."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .w(px(170.))
                            .child(self.input_box("resetconfirm", "type RESET to confirm", window, cx)),
                    )
                    .child(
                        button_base("reset-all", "RESET ALL", p.rose, false).on_click(
                            cx.listener(|this, _, _, cx| this.reset_all(cx)),
                        ),
                    ),
            );
        if let Some((m, ok)) = self.settings_ui.reset_msg.clone() {
            body = body.child(msg_row(m, if ok { p.lime } else { p.rose }));
        }
        card(
            "BACKUP & RESET",
            "export, import, or reset the BuffDeck setup",
            p.amber,
            body.into_any_element(),
        )
        .into_any_element()
    }
}
