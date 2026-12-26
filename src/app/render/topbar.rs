//! Top bar: brand, machine and peer chips, toast slot, COMMAND, BRAIN, NIGHT, bell and clock.

use super::super::*;

/// Longest path a toast shows before the middle is folded into `…`.
const TOAST_PATH_CHARS: usize = 30;

impl AppView {
    pub(super) fn render_topbar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = pal();
        let now = now_ms();
        let vw = f32::from(window.viewport_size().width);
        let one_on = self.settings.one_ui;
        let compact = vw < if one_on { 980. } else { 900. };
        let tight = one_on && vw < 650.;
        let corner = px(if one_on {
            crate::views_one::style::CONTROL
        } else {
            8.
        });
        let font = if one_on { FONT_UI } else { FONT_MONO };
        let chrome = if one_on { p.panel } else { p.bg_deep };
        let tiny = vw < 480.0;
        let machine = if self.settings.machine_name.trim().is_empty() {
            config::hostname()
        } else {
            self.settings.machine_name.clone()
        };
        let providers = self.wb_ui.running_count();
        let live = self.live_count() + providers;
        let working = self.working_count();
        let peers_online = self.peer_states.iter().filter(|s| s.ok).count();
        let accent_ok = if working > 0 {
            p.lime
        } else if live > 0 {
            p.cyan
        } else {
            p.muted
        };
        let status_text = if one_on && !self.wb_ui.studio.busy {
            if working > 0 {
                format!("{working} working")
            } else if live > 0 {
                format!("{live} open")
            } else {
                "Ready".into()
            }
        } else if self.wb_ui.studio.busy {
            "AGENT WORKING".to_string()
        } else if working > 0 {
            format!("{} WORKING", working)
        } else if providers > 0 {
            format!("{} LIVE", live)
        } else if live > 0 {
            format!("{} LIVE · IDLE", live)
        } else {
            "READY".to_string()
        };

        let mut bar = div()
            .h(px(TOPBAR_H))
            .flex_none()
            .flex()
            .items_center()
            .when(one_on, |d| d.whitespace_nowrap())
            .gap(if tight {
                px(4.)
            } else if compact || one_on {
                px(8.)
            } else {
                px(12.)
            })
            .px(if compact { px(10.) } else { px(16.) })
            .bg(hx(chrome))
            .border_b_1()
            .border_color(hx(p.border))
            // brand mark
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .size(px(30.))
                            .rounded(px(9.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(linear_gradient(
                                135.,
                                linear_color_stop(hsa(p.cyan, 1.0), 0.),
                                linear_color_stop(
                                    hsa(if one_on { p.cyan } else { p.violet }, 1.0),
                                    1.,
                                ),
                            ))
                            .child(
                                div()
                                    .font_family(font)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(16.))
                                    .text_color(hx(p.bg_deep))
                                    .child("B"),
                            ),
                    )
                    .when(!tiny && !tight, |el| {
                        el.child(
                            div()
                                .font_family(font)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(17.))
                                .text_color(hx(p.text))
                                .child(if one_on { "BuffDeck" } else { "BUFFDECK" }),
                        )
                    }),
            );

        // ONE layout button: always visible, one click from any old screen to
        // the new HOME, BOARD, TEAM and SETTINGS (v6: new core features up front).
        bar = bar.child(
            div()
                .id("top-one")
                .flex_none()
                .h(px(30.))
                .px(px(10.))
                .rounded(corner)
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .when(one_on, crate::views_one::style::control)
                .border_1()
                .font_family(font)
                .font_weight(FontWeight::BOLD)
                .text_size(px(if one_on { 12. } else { 10.5 }))
                .text_color(hx(p.lime))
                .when(!one_on, |el| {
                    el.bg(hxa(p.lime, 0.08))
                        .border_color(hxa(p.lime, 0.45))
                        .hover(|s| s.bg(hxa(p.lime, 0.22)).border_color(hxa(p.lime, 0.85)))
                        .child(icon(IconName::Sparkles, p.lime, 13.))
                })
                .when(one_on, |el| {
                    el.bg(hxa(p.cyan, 0.08))
                        .border_color(hxa(p.cyan, 0.24))
                        .text_color(hx(p.cyan))
                        .hover(|s| s.bg(hxa(p.cyan, 0.12)).border_color(hx(p.cyan)))
                })
                .child("ONE")
                .when(!compact && !one_on, |el| {
                    el.child(pill("EASY PATH", p.lime, 0.10, p.lime))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.one_ui = true;
                    this.one.screen = crate::views_one::OneScreen::Home;
                    this.save_settings();
                    cx.notify();
                })),
        );

        // One click back to the old screens from the ONE layout, so both ways
        // stay in the top bar (old is the default; ONE is the easy path).
        if one_on {
            bar = bar.child(
                div()
                    .id("top-old")
                    .flex_none()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(corner)
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .when(one_on, crate::views_one::style::control)
                    .border_1()
                    .bg(hx(chrome))
                    .border_color(hx(p.border))
                    .hover(|s| s.bg(hx(p.panel_hi)).border_color(hx(p.cyan)))
                    .font_family(font)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(12.))
                    .text_color(hx(p.text_soft))
                    .child("Classic")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.one_ui = false;
                        this.nav = Nav::Workbench;
                        this.save_settings();
                        this.toast(
                            "Old screens are on. The ONE button stays in the top bar.",
                            pal().cyan,
                        );
                        cx.notify();
                    })),
            );
        }

        // PC, live status and peer chips stay on wide windows only, so the
        // top bar keeps one quiet row on a narrow window.
        if !compact {
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(corner)
                    .bg(hxa(p.panel_hi, 0.8))
                    .border_1()
                    .border_color(hx(p.border))
                    .when(one_on, |el| el.bg(hx(chrome)).border_color(hx(chrome)))
                    .child(icon(IconName::Monitor, p.cyan, 14.))
                    .child(
                        div()
                            .font_family(font)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(11.5))
                            .text_color(hx(p.text))
                            .child(if one_on {
                                crate::views_one::header::machine_label(&machine)
                            } else {
                                machine.clone()
                            })
                            .id("machine-name")
                            .tooltip(move |_, cx| {
                                cx.new(|_| crate::views_one::header::MachineTip(machine.clone()))
                                    .into()
                            }),
                    ),
            );
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(corner)
                    .bg(hxa(accent_ok, 0.08))
                    .border_1()
                    .border_color(hxa(accent_ok, 0.35))
                    .when(one_on, |el| el.bg(hx(chrome)).border_color(hx(chrome)))
                    .child(dot(accent_ok, working > 0))
                    .child(
                        div()
                            .font_family(font)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(if one_on { 12. } else { 10.5 }))
                            .text_color(hx(accent_ok))
                            .child(status_text),
                    ),
            );
        }

        if peers_online > 0 && !compact && (!one_on || vw >= 1220.) {
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(corner)
                    .bg(hxa(p.violet, 0.08))
                    .border_1()
                    .border_color(hxa(p.violet, 0.3))
                    .child(icon(IconName::Network, p.violet, 13.))
                    .child(
                        div()
                            .font_family(font)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(if one_on { 12. } else { 10.5 }))
                            .text_color(hx(p.violet))
                            .child(format!(
                                "{} PC{} online",
                                peers_online,
                                if peers_online == 1 { "" } else { "s" }
                            )),
                    ),
            );
        }

        // Flexible middle slot: the toast lives here and shrinks or clips so
        // it never pushes COMMAND, NIGHT, bell, or the clock off the bar.
        // A new NEEDS YOU item wins the slot: source name, one line of the
        // question, and an OPEN button that jumps to that item.
        let needs_toast = self
            .needs_toasts
            .front()
            .filter(|(_, shown)| now - *shown < 7000)
            .map(|(t, _)| t.clone());
        let toast_el: Option<Div> = if let Some(t) = needs_toast {
            let item_id = t.item_id.clone();
            Some(
                div()
                    .max_w(px(if tiny {
                        160.
                    } else if compact {
                        280.
                    } else {
                        820.
                    }))
                    .min_w_0()
                    .min_h(px(30.))
                    .px(px(10.))
                    .py(px(4.))
                    .rounded(corner)
                    .flex()
                    .items_center()
                    .gap_1()
                    .bg(hxa(p.rose, 0.14))
                    .border_1()
                    .border_color(hxa(p.rose, 0.7))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .overflow_hidden()
                            .font_family(font)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(if one_on { 12. } else { 10.5 }))
                            .line_height(px(18.))
                            .text_color(hx(p.rose))
                            .when(one_on, |el| el.truncate())
                            .when(!one_on, |el| el.whitespace_normal().line_clamp(2))
                            .child(t.text())
                            .id("top-needs-question")
                            .tooltip({
                                let question = t.text();
                                move |_, cx| {
                                    cx.new(|_| {
                                        crate::views_one::header::MachineTip(question.clone())
                                    })
                                    .into()
                                }
                            }),
                    )
                    .child(
                        div()
                            .id("needs-toast-open")
                            .flex_none()
                            .h(px(22.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .bg(hx(p.rose))
                            .border_1()
                            .border_color(hxa(p.rose, 0.8))
                            .font_family(font)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(11.))
                            .text_color(hx(p.panel))
                            .hover(|s| s.bg(hx(crate::theme::mix(p.rose, p.text, 0.16))))
                            .child("Open")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.open_needs_you_item(&item_id, window, cx);
                            })),
                    ),
            )
        } else {
            match &self.toast {
                Some((msg, color, ts)) if now - ts < 7000 => Some(
                    div()
                        .max_w(px(if tiny {
                            120.
                        } else if compact {
                            200.
                        } else {
                            460.
                        }))
                        .min_w_0()
                        .overflow_hidden()
                        .min_h(px(30.))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(corner)
                        .flex()
                        .items_center()
                        .bg(hxa(*color, 0.1))
                        .border_1()
                        .border_color(hxa(*color, 0.4))
                        .child(
                            div()
                                .min_w_0()
                                .font_family(font)
                                .text_size(px(if one_on { 12. } else { 10.5 }))
                                .line_height(px(18.))
                                .text_color(hx(*color))
                                .when(one_on, |el| el.truncate())
                                .when(!one_on, |el| el.whitespace_normal().line_clamp(2))
                                .child(crate::util::shorten_paths(msg, TOAST_PATH_CHARS))
                                .id("top-toast-text")
                                .tooltip({
                                    let msg = msg.clone();
                                    move |_, cx| {
                                        cx.new(|_| {
                                            crate::views_one::header::MachineTip(msg.clone())
                                        })
                                        .into()
                                    }
                                }),
                        ),
                ),
                _ => None,
            }
        };
        let mut toast_slot = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_end();
        if let Some(el) = toast_el {
            toast_slot = toast_slot.child(el);
        }
        bar = bar.child(toast_slot);

        // Command palette chip: a visible way to find every screen and action.
        bar = bar.child(
            div()
                .id("top-palette")
                .flex_none()
                .h(px(if one_on { 30. } else { 28. }))
                .px(if compact { px(8.) } else { px(10.) })
                .rounded(corner)
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .when(one_on, crate::views_one::style::control)
                .border_1()
                .border_color(hx(p.border))
                .bg(hx(chrome))
                .hover(|s| s.bg(hx(p.panel_hi)).border_color(hxa(p.cyan, 0.4)))
                .font_family(font)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(if one_on { 12. } else { 9.5 }))
                .text_color(hx(p.muted))
                .child(icon(IconName::Search, p.cyan, 13.))
                .when(!compact, |el| {
                    el.child(if one_on { "Commands" } else { "COMMAND" })
                        .when(one_on, |d| {
                            d.child(
                                div()
                                    .ml(px(4.))
                                    .font_family(FONT_MONO)
                                    .text_size(px(11.))
                                    .child("Ctrl+K"),
                            )
                        })
                        .when(!one_on, |d| {
                            d.child(pill("Ctrl+K", p.muted, 0.08, p.border_hi))
                        })
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_palette(window, cx);
                })),
        );

        // Brain chip: one quiet status light for the autonomous brain, shown on
        // every screen while the brain is on or night mode is active. Click
        // opens the brain dialog.
        let bs = self.control.brain_status();
        let brain_enabled = bs.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
        if brain_enabled || self.night_on {
            let away = bs.get("away").and_then(|x| x.as_bool()).unwrap_or(false);
            let sleeping = bs
                .get("sleeping")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let working = bs.get("working").and_then(|x| x.as_bool()).unwrap_or(false);
            let alive = bs.get("alive").and_then(|x| x.as_bool()).unwrap_or(false);
            let acct = bs
                .get("account_label")
                .and_then(|x| x.as_str())
                .unwrap_or("a1")
                .to_ascii_uppercase();
            let tasks = bs
                .get("tasks_pending")
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
            let mail = bs.get("mail_unread").and_then(|x| x.as_u64()).unwrap_or(0);
            let (chip_color, off, state_word) = if self.autonomy_on {
                (
                    if working || alive { p.lime } else { p.amber },
                    false,
                    "AUTO",
                )
            } else if self.night_on {
                (p.amber, false, "NIGHT")
            } else if self.autonomy_active() {
                (
                    if working || alive { p.lime } else { p.amber },
                    false,
                    "AUTO",
                )
            } else if away {
                (p.amber, false, if sleeping { "IDLE" } else { "AWAY" })
            } else if working {
                (p.lime, false, "WORKING")
            } else if alive {
                (p.cyan, false, "READY")
            } else {
                (p.muted, true, "STANDBY")
            };
            let mut chip = div()
                .id("brain-chip")
                .flex_none()
                .h(px(if one_on { 30. } else { 28. }))
                .px(px(10.))
                .rounded(corner)
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .when(one_on, crate::views_one::style::control)
                .border_1()
                .bg(if off {
                    hx(p.bg_deep)
                } else {
                    hxa(chip_color, 0.10)
                })
                .border_color(if off {
                    hx(p.border)
                } else {
                    hxa(chip_color, 0.45)
                })
                .hover(|s| s.bg(hxa(chip_color, 0.16)))
                .font_family(font)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(if one_on { 12. } else { 9.5 }))
                .text_color(hx(if off { p.muted } else { chip_color }))
                .child(icon(IconName::Sparkles, chip_color, 13.))
                .when(!tight, |el| {
                    el.child(if compact {
                        if one_on {
                            "Brain".to_string()
                        } else {
                            "BRAIN".to_string()
                        }
                    } else if one_on {
                        format!("Brain {acct} · {}", state_word.to_lowercase())
                    } else {
                        format!("BRAIN {} · {}", acct, state_word)
                    })
                })
                .on_click(cx.listener(|this, _, window, cx| this.open_brain_dialog(window, cx)));
            if !compact && (!one_on || vw >= 1400.) {
                if tasks > 0 {
                    chip = chip.child(pill(
                        format!("{} TASK{}", tasks, if tasks == 1 { "" } else { "S" }),
                        chip_color,
                        0.12,
                        chip_color,
                    ));
                }
                if mail > 0 {
                    chip = chip.child(pill(format!("{} MAIL", mail), p.violet, 0.12, p.violet));
                }
            }
            bar = bar.child(chip);
        }

        let studio =
            crate::night::studio_night_surface(self.settings.one_ui, self.nav == Nav::Workbench);
        let night_on = if studio {
            self.wb_ui.studio.night
        } else {
            self.night_on
        };
        let night_label = if one_on {
            if night_on {
                "Night on".to_string()
            } else {
                "Night mode".to_string()
            }
        } else if studio && night_on {
            "STOP NIGHT".to_string()
        } else if night_on {
            if compact {
                format!("NIGHT · A{}", self.brain_account_index() + 1)
            } else {
                "NIGHT MODE · ON".to_string()
            }
        } else if compact {
            "NIGHT".to_string()
        } else {
            "NIGHT MODE".to_string()
        };
        bar = bar.child(
            div()
                .id("night-chip")
                .flex_none()
                .h(px(if one_on { 30. } else { 28. }))
                .px(px(10.))
                .rounded(corner)
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .when(one_on, crate::views_one::style::control)
                .border_1()
                .when(night_on, |el| {
                    el.bg(hxa(p.amber, 0.16)).border_color(hxa(p.amber, 0.55))
                })
                .when(!night_on, |el| {
                    el.bg(hx(chrome))
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel_hi)))
                })
                .font_family(font)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(if one_on { 12. } else { 9.5 }))
                .text_color(hx(if night_on { p.amber } else { p.muted }))
                .child(icon(
                    IconName::Bed,
                    if night_on { p.amber } else { p.muted },
                    13.,
                ))
                .when(!tight, |el| el.child(night_label))
                .on_click(cx.listener(|this, _, _, cx| this.night_toggle(cx))),
        );
        bar = bar.child(self.render_bell_button(cx));
        if !compact {
            bar = bar.child(
                div().flex().items_center().gap_2().child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(15.))
                                .text_color(hx(p.text))
                                .child(fmt_clock(now)),
                        )
                        .when(!one_on, |el| {
                            el.child(
                                div()
                                    .font_family(font)
                                    .text_size(px(9.))
                                    .text_color(hx(p.muted))
                                    .child(short_date(now)),
                            )
                        }),
                ),
            );
        }
        bar
    }
}
