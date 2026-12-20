//! Render helpers for the bell, palette, overlays, top bar and rail, and the Render impl.

use super::*;

impl AppView {
    pub(super) fn render_bell_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = pal();
        let unread = self.notifications.unread();
        let color = if self.bell_open || unread > 0 {
            p.cyan
        } else {
            p.muted
        };
        div()
            .id("bell-toggle")
            .flex()
            .items_center()
            .justify_center()
            .gap_1()
            .h(px(30.))
            .px(px(9.))
            .rounded(px(8.))
            .cursor_pointer()
            .bg(if self.bell_open {
                hxa(p.cyan, 0.16)
            } else {
                hxa(p.panel_hi, 0.6)
            })
            .border_1()
            .border_color(if self.bell_open {
                hxa(p.cyan, 0.55)
            } else {
                hx(p.border)
            })
            .hover(|s| s.bg(hxa(p.cyan, 0.16)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_bell(cx);
            }))
            .child(icon(IconName::Bell, color, 14.))
            .when(unread > 0, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px(16.))
                        .min_w(px(16.))
                        .px(px(4.))
                        .rounded(px(999.))
                        .bg(hx(p.cyan))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(9.))
                        .text_color(hx(p.bg_deep))
                        .child(if unread > 99 {
                            "99+".to_string()
                        } else {
                            unread.to_string()
                        }),
                )
            })
    }

    pub(super) fn render_bell_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let entries = self.notifications.entries();
        let mut list = div()
            .id("bell-list")
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(360.))
            .overflow_y_scroll();
        if entries.is_empty() {
            list = list.child(
                div()
                    .p(px(12.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(p.muted))
                    .child("No notifications yet."),
            );
        }
        for (i, e) in entries.iter().enumerate() {
            let ev = e.clone();
            let color = match e.kind {
                EventKind::Reply => p.lime,
                EventKind::Dropped => p.rose,
                EventKind::TurnEnded => p.cyan,
                EventKind::PeerOffline => p.amber,
                EventKind::Desktop => p.blue,
                EventKind::Rule => p.violet,
                EventKind::Budget => p.pink,
                EventKind::Autonomy => p.lime,
                EventKind::Info => p.muted,
            };
            list = list.child(
                div()
                    .id(format!("bell-item-{}", i))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .w_full()
                    .p(px(8.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(hxa(p.cyan, 0.08)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.activate_window();
                        this.bell_open = false;
                        this.open_event_target(&ev.target, window, cx);
                    }))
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
                                    .text_size(px(10.))
                                    .text_color(hx(color))
                                    .child(one_line(&e.source, 24)),
                            )
                            .child(pill(
                                event_kind_label(e.kind).to_uppercase(),
                                color,
                                0.10,
                                color,
                            ))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.muted))
                                    .child(fmt_clock(e.at)),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(one_line(&e.text, 120)),
                    ),
            );
        }
        let panel = div()
            .id("bell-panel")
            .w(relative(0.9))
            .max_w(px(410.))
            .flex()
            .flex_col()
            .gap_2()
            .p(px(10.))
            .rounded(px(12.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.cyan, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(4.))
                    .child(section_label("NOTIFICATIONS", p.text_soft))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(format!("{} events · last 50 kept", entries.len())),
                    ),
            )
            .child(list);
        div()
            .id("bell-backdrop")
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
                    this.bell_open = false;
                    cx.notify();
                }),
            )
            .child(panel)
            .into_any_element()
    }

    pub(super) fn render_palette(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let results = actions::search(&self.palette_query);
        let sel = if results.is_empty() {
            0
        } else {
            self.palette_sel.min(results.len() - 1)
        };
        let focused = self.palette_focus.is_focused(window);
        let mut list = div()
            .id("palette-list")
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(360.))
            .overflow_y_scroll();
        if results.is_empty() {
            list = list.child(
                div()
                    .px(px(10.))
                    .py(px(12.))
                    .font_family(FONT_MONO)
                    .text_size(px(11.))
                    .text_color(hx(p.muted))
                    .child("No matching actions."),
            );
        }
        for (i, a) in results.iter().enumerate() {
            let selected = i == sel;
            let id = a.id.to_string();
            let mut row = div()
                .id(format!("palette-item-{}", a.id))
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .h(px(28.))
                .px(px(10.))
                .rounded(px(7.))
                .cursor_pointer()
                .bg(if selected {
                    hxa(p.cyan, 0.16)
                } else {
                    hxa(p.panel, 0.0)
                })
                .when(selected, |el| el.border_1().border_color(hxa(p.cyan, 0.5)))
                .hover(|s| s.bg(hxa(p.cyan, 0.1)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_palette(window, cx);
                    this.run_action(&id, window, cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(180.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(11.))
                        .text_color(hx(if selected { p.text } else { p.text_soft }))
                        .truncate()
                        .child(a.title),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(a.group),
                );
            if let Some(k) = actions::effective_key(a) {
                row = row.child(pill(actions::pretty_key(&k), p.cyan, 0.10, p.cyan));
            }
            list = list.child(row);
        }
        let query_el = if self.palette_query.is_empty() {
            div()
                .font_family(FONT_MONO)
                .text_size(px(12.))
                .text_color(hx(p.faint))
                .child("Type a command…")
        } else {
            div()
                .font_family(FONT_MONO)
                .text_size(px(12.))
                .text_color(hx(p.text))
                .child(self.palette_query.clone())
        };
        let input_el = div()
            .id("palette-input")
            .track_focus(&self.palette_focus)
            .h(px(34.))
            .px(px(12.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_2()
            .bg(hx(p.panel_hi))
            .border_1()
            .border_color(if focused {
                hxa(p.cyan, 0.85)
            } else {
                hx(p.border)
            })
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.palette_focus, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.palette_key(ev, window, cx);
            }))
            .child(icon(IconName::Search, p.cyan, 13.))
            .child(div().flex_1().min_w_0().truncate().child(query_el))
            .when(focused, |el| {
                el.child(div().w(px(2.)).h(px(15.)).flex_none().bg(hx(p.cyan)))
            });
        let panel = div()
            .id("palette-panel")
            .w(relative(0.92))
            .max_w(px(560.))
            .flex()
            .flex_col()
            .gap_2()
            .p(px(10.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.cyan, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(input_el)
            .child(list);
        div()
            .id("palette-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(88.))
            .bg(hxa(0x000000, 0.5))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_palette(window, cx);
                }),
            )
            .child(panel)
            .into_any_element()
    }

    pub(super) fn render_shortcuts_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let mut body = div()
            .id("shortcuts-body")
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(470.))
            .overflow_y_scroll();
        let mut last_group = "";
        for a in actions::actions() {
            let Some(k) = actions::effective_key(a) else {
                continue;
            };
            if a.group != last_group {
                last_group = a.group;
                body = body.child(
                    div()
                        .pt(px(4.))
                        .child(section_label(a.group.to_uppercase(), p.cyan)),
                );
            }
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .h(px(24.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .text_color(hx(p.text_soft))
                            .child(a.title),
                    )
                    .child(pill(actions::pretty_key(&k), p.cyan, 0.10, p.cyan)),
            );
        }
        // One-page agent message reference (item 13): commands, targets, states.
        body = body.child(
            div()
                .pt(px(4.))
                .child(section_label("AGENT MESSAGES", p.cyan)),
        );
        for (k, v) in crate::onboarding::help_message_reference() {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .h(px(22.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(p.text_soft))
                            .child(k),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(v),
                    ),
            );
        }
        let close = button_base("shortcuts-close", "CLOSE", p.cyan, false).on_click(cx.listener(
            |this, _, window, cx| {
                this.close_shortcuts(window, cx);
            },
        ));
        let panel = div()
            .id("shortcuts-panel")
            .w(relative(0.92))
            .max_w(px(430.))
            .flex()
            .flex_col()
            .gap_3()
            .p(px(16.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.cyan, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(section_label("SHORTCUTS", p.text_soft))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child("Esc or F1 closes · Ctrl+K opens the command palette"),
                            ),
                    )
                    .child(close),
            )
            .child(body);
        div()
            .id("shortcuts-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .bg(hxa(0x000000, 0.5))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_shortcuts(window, cx);
                }),
            )
            .child(panel)
            .into_any_element()
    }

    pub(super) fn render_topbar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = pal();
        let now = now_ms();
        let vw = f32::from(window.viewport_size().width);
        let compact = vw < 900.0;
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
        let status_text = if self.wb_ui.studio.busy {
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
            .gap(if compact { px(8.) } else { px(12.) })
            .px(if compact { px(10.) } else { px(16.) })
            .bg(hx(p.bg_deep))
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
                            .size(px(30.))
                            .rounded(px(9.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(linear_gradient(
                                135.,
                                linear_color_stop(hsa(p.cyan, 1.0), 0.),
                                linear_color_stop(hsa(p.violet, 1.0), 1.),
                            ))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(16.))
                                    .text_color(hx(p.bg_deep))
                                    .child("B"),
                            ),
                    )
                    .when(!tiny, |el| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(17.))
                                .text_color(hx(p.text))
                                .child("BUFFDECK"),
                        )
                    }),
            );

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
                    .rounded(px(8.))
                    .bg(hxa(p.panel_hi, 0.8))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(icon(IconName::Monitor, p.cyan, 14.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(11.5))
                            .text_color(hx(p.text))
                            .child(machine),
                    ),
            );
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .bg(hxa(accent_ok, 0.08))
                    .border_1()
                    .border_color(hxa(accent_ok, 0.35))
                    .child(dot(accent_ok, working > 0))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(accent_ok))
                            .child(status_text),
                    ),
            );
        }

        if peers_online > 0 && !compact {
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .bg(hxa(p.violet, 0.08))
                    .border_1()
                    .border_color(hxa(p.violet, 0.3))
                    .child(icon(IconName::Network, p.violet, 13.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.violet))
                            .child(format!(
                                "{} PEER{} ONLINE",
                                peers_online,
                                if peers_online == 1 { "" } else { "S" }
                            )),
                    ),
            );
        }

        // Flexible middle slot: the toast lives here and shrinks or clips so
        // it never pushes COMMAND, NIGHT, bell, or the clock off the bar.
        let toast_el: Option<Div> = match &self.toast {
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
                    .h(px(30.))
                    .px(px(12.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .bg(hxa(*color, 0.1))
                    .border_1()
                    .border_color(hxa(*color, 0.4))
                    .child(
                        div()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(*color))
                            .truncate()
                            .child(msg.clone()),
                    ),
            ),
            _ => None,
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
                .h(px(28.))
                .px(if compact { px(8.) } else { px(10.) })
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .border_color(hx(p.border))
                .bg(hx(p.bg_deep))
                .hover(|s| s.bg(hx(p.panel_hi)).border_color(hxa(p.cyan, 0.4)))
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .child(icon(IconName::Search, p.cyan, 13.))
                .when(!compact, |el| {
                    el.child("COMMAND")
                        .child(pill("Ctrl+K", p.muted, 0.08, p.border_hi))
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
                .h(px(28.))
                .px(px(10.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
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
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(9.5))
                .text_color(hx(if off { p.muted } else { chip_color }))
                .child(icon(IconName::Sparkles, chip_color, 13.))
                .child(if compact {
                    "BRAIN".to_string()
                } else {
                    format!("BRAIN {} · {}", acct, state_word)
                })
                .on_click(cx.listener(|this, _, window, cx| this.open_brain_dialog(window, cx)));
            if !compact {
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

        let studio = self.nav == Nav::Workbench;
        let night_on = if studio {
            self.wb_ui.studio.night
        } else {
            self.night_on
        };
        let night_label = if studio && night_on {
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
                .h(px(28.))
                .px(px(10.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .when(night_on, |el| {
                    el.bg(hxa(p.amber, 0.16)).border_color(hxa(p.amber, 0.55))
                })
                .when(!night_on, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel_hi)))
                })
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(9.5))
                .text_color(hx(if night_on { p.amber } else { p.muted }))
                .child(icon(
                    IconName::Bed,
                    if night_on { p.amber } else { p.muted },
                    13.,
                ))
                .child(night_label)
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
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .child(short_date(now)),
                        ),
                ),
            );
        }
        bar
    }

    pub(super) fn rail_item(&self, nav: Nav, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = pal();
        let active = self.nav == nav;
        let accent = p.cyan;
        // Small count badge on FLEET while messages wait or were dropped, or
        // while a remote action request waits for approval.
        let msg_badge = if nav == Nav::A2a {
            let n = self.a2a.unread_ids.len() + self.a2a.open_count;
            if n > 0 {
                Some((
                    n,
                    if !self.a2a.unread_ids.is_empty() {
                        p.amber
                    } else {
                        p.violet
                    },
                ))
            } else {
                None
            }
        } else if nav == Nav::Fleet {
            let (pending, dropped) = self.control.message_rows();
            let reqs = self.control.pending_remote_requests().len();
            let n = pending.len() + dropped.len() + reqs;
            if n > 0 {
                Some((n, if pending.is_empty() { p.rose } else { p.amber }))
            } else {
                None
            }
        } else if nav == Nav::Prompts {
            let queued: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
            let n = queued + self.queue_recovery.len();
            if n > 0 {
                Some((n, if queued == 0 { p.amber } else { p.cyan }))
            } else {
                None
            }
        } else {
            None
        };
        div()
            .id(format!("rail-{}", nav.idx()))
            .relative()
            .w(px(48.))
            .h(px(50.))
            .rounded(px(12.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_0p5()
            .cursor_pointer()
            .when(active, |el| {
                el.bg(hxa(accent, 0.13))
                    .border_1()
                    .border_color(hxa(accent, 0.4))
            })
            .when(!active, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.nav = nav;
                cx.notify();
            }))
            .child(icon(nav.icon(), if active { accent } else { p.muted }, 18.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(8.5))
                    .text_color(hx(if active { accent } else { p.muted }))
                    .child(if nav == Nav::Workbench {
                        "WORK"
                    } else {
                        nav.label()
                    }),
            )
            .when_some(msg_badge, |el, (n, col)| {
                el.child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .right(px(2.))
                        .min_w(px(13.))
                        .h(px(13.))
                        .px(px(3.))
                        .rounded(px(999.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(hx(col))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(7.5))
                        .text_color(hx(p.bg_deep))
                        .child(format!("{}", n.min(99))),
                )
            })
    }

    pub(super) fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        div()
            .w(px(RAIL_W))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .py(px(12.))
            .gap(px(5.))
            .bg(hx(p.bg_deep))
            .border_r_1()
            .border_color(hx(p.border))
            .children(Nav::PRIMARY.iter().map(|n| self.rail_item(*n, cx)))
            .child({
                let expanded = self.nav_more_open;
                let queued: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
                let extra_badge = queued + self.queue_recovery.len();
                let mut more = div()
                    .id("rail-more")
                    .relative()
                    .w(px(48.))
                    .h(px(38.))
                    .rounded(px(9.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_0p5()
                    .cursor_pointer()
                    .hover(|s| s.bg(hxa(p.text, 0.06)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.nav_more_open = !this.nav_more_open;
                        cx.notify();
                    }))
                    .child(icon(
                        if expanded {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        },
                        p.muted,
                        13.,
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(7.5))
                            .text_color(hx(p.muted))
                            .child(if expanded { "LESS" } else { "MORE" }),
                    );
                if !expanded && extra_badge > 0 {
                    more = more.child(
                        div()
                            .absolute()
                            .top(px(1.))
                            .right(px(2.))
                            .min_w(px(13.))
                            .h(px(13.))
                            .px(px(3.))
                            .rounded(px(999.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(hx(p.cyan))
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(7.5))
                            .text_color(hx(p.bg_deep))
                            .child(format!("{}", extra_badge.min(99))),
                    );
                }
                more
            })
            .when(self.nav_more_open, |el| {
                el.children(Nav::MORE.iter().map(|n| self.rail_item(*n, cx)))
            })
            .when(!self.nav_more_open && !self.nav.is_primary(), |el| {
                el.child(self.rail_item(self.nav, cx))
            })
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .size(px(8.))
                            .rounded(px(999.))
                            .bg(if self.any_working() {
                                hx(p.lime)
                            } else if self.live_count() > 0 {
                                hx(p.cyan)
                            } else {
                                hxa(p.faint, 1.0)
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.))
                            .text_color(hx(p.muted))
                            .child(format!("v{}", config::VERSION)),
                    ),
            )
    }
}

impl Focusable for AppView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_root.clone()
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.record_window_bounds(window);
        let p = pal();
        let vp = window.viewport_size();
        let vw = f32::from(vp.width);

        let content = match self.nav {
            Nav::Workbench => self.render_workbench(window, cx).into_any_element(),
            Nav::Deck => self.render_deck(window, cx).into_any_element(),
            Nav::Code => self.render_code(window, cx).into_any_element(),
            Nav::Fleet => self.render_fleet(window, cx).into_any_element(),
            Nav::A2a => self.render_a2a(window, cx).into_any_element(),
            Nav::Stats => self.render_stats(window, cx).into_any_element(),
            Nav::History => self.render_history(window, cx).into_any_element(),
            Nav::Settings => self.render_settings(window, cx).into_any_element(),
            Nav::Messages => self.render_messages(window, cx).into_any_element(),
            Nav::Prompts => self.render_prompts(window, cx).into_any_element(),
            Nav::Visual => self.render_visual(window, cx).into_any_element(),
        };

        let bell_open = self.bell_open;
        let shortcuts_open = self.shortcuts_open;
        let palette_open = self.palette_open;
        let base = div()
            .id("buffdeck-root")
            .track_focus(&self.focus_root)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.on_root_key(ev, window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            // Soft vertical wash: a little lighter at the top, calm at the base.
            .bg(linear_gradient(
                180.,
                linear_color_stop(hsa(theme::mix(p.bg, p.panel, 0.55), 1.0), 0.0),
                linear_color_stop(hsa(p.bg, 1.0), 0.55),
            ))
            .text_color(hx(p.text))
            .font_family(FONT_UI)
            .text_size(px(13.))
            .overflow_hidden()
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _window, cx| {
                if this.dragging_divider {
                    let x = f32::from(ev.position.x);
                    let w = (vw - x).clamp(300.0, 620.0);
                    if (w - this.settings.layout.right_width).abs() > 0.5 {
                        this.settings.layout.right_width = w;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| {
                    if this.dragging_divider {
                        this.dragging_divider = false;
                        this.save_settings();
                        cx.notify();
                    }
                }),
            )
            .child(self.render_topbar(window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_rail(cx))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(content),
                    ),
            );
        let mut root = div().relative().size_full().child(base);
        if bell_open {
            root = root.child(self.render_bell_panel(cx));
        }
        if shortcuts_open {
            root = root.child(self.render_shortcuts_overlay(cx));
        }
        if palette_open {
            root = root.child(self.render_palette(window, cx));
        }
        if self.newproj_open {
            root = root.child(self.render_newproj_dialog(window, cx));
        }
        if self.brain_open {
            root = root.child(self.render_brain_dialog(window, cx));
        }
        root
    }
}
