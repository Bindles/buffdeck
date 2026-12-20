//! DECK top bar: the account tab bar with the window controls and the
//! per-account chat strip (primary chat, extra chat tabs, new chat).

use super::*;

impl AppView {
    // ------------------------------------------------------------------ tab bar

    pub(super) fn render_tabbar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let now = now_ms();
        // On a narrow window the account tabs are the priority: drop the
        // secondary buttons and the status sub-line so all slots stay visible.
        let compact = f32::from(window.viewport_size().width) < 780.0;
        let cli_blocked = self.cli_login_block_reason().is_some();
        let mut tabs: Vec<AnyElement> = Vec::new();
        for account in 0..MAX_PROFILES {
            let view_tab = self.account_focus_tab(account);
            let profile = self.profiles[account].clone();
            let on = self.settings.account_on(account);
            let locked = self.settings.account_locked(account);
            let has_session = account_tabs(account).any(|t| self.sessions[t].is_some());
            let extra_live = account_tabs(account)
                .skip(1)
                .filter(|t| self.live[*t].is_some() || self.sessions[*t].is_some())
                .count();
            // Account status covers all its chats: working when any chat works,
            // alive when any chat is alive. Details come from the working chat,
            // else a live chat, else the tab the account would show.
            let working_tab = account_tabs(account).find(|t| {
                self.live[*t]
                    .as_ref()
                    .is_some_and(|l| l.working && l.session.alive())
            });
            let alive_tab = account_tabs(account)
                .find(|t| self.live[*t].as_ref().is_some_and(|l| l.session.alive()));
            let working = working_tab.is_some();
            let alive = alive_tab.is_some();
            let shown_tab = working_tab.or(alive_tab).unwrap_or(view_tab);
            let live = self.live[shown_tab].as_ref();
            let live_alive = live.map(|l| l.session.alive()).unwrap_or(false);
            let active = tab_account(self.active_tab_idx()) == account;
            let accent = accent_for_slot(account);
            let status_color = if !on {
                p.faint
            } else if locked {
                p.amber
            } else if !has_session {
                p.faint
            } else if !alive {
                p.rose
            } else if working {
                p.lime
            } else {
                accent
            };
            let sub_text = if !on {
                "off · opt-in".to_string()
            } else if locked {
                "locked".to_string()
            } else {
                match live {
                    Some(_) if !live_alive => "ended · restart".to_string(),
                    Some(l) if working => {
                        format!("working · {}", fmt_elapsed((now - l.working_since).max(0)))
                    }
                    Some(l) => {
                        let mut s = "idle".to_string();
                        if let Some(m) = &l.model {
                            s.push_str(" · ");
                            s.push_str(&one_line(m, 22));
                        }
                        s
                    }
                    None => {
                        if has_session {
                            "ended · restart".to_string()
                        } else if profile.logged_in {
                            "not running".to_string()
                        } else if profile.held {
                            "signed out · held".to_string()
                        } else if cli_blocked {
                            "login blocked · limit".to_string()
                        } else {
                            "not logged in".to_string()
                        }
                    }
                }
            };

            let mut tab = div()
                .id(format!("tab-{}", account))
                .h(px(38.))
                .flex_1()
                .min_w(if compact { px(0.) } else { px(96.) })
                .max_w(px(226.))
                .px(if compact { px(6.) } else { px(10.) })
                .rounded(px(10.))
                .flex()
                .items_center()
                .gap(if compact { px(4.) } else { px(8.) })
                .cursor_pointer()
                .when(active && on, |el| {
                    el.bg(hx(p.panel)).border_1().border_color(hxa(accent, 0.6))
                })
                .when(!active && on, |el| {
                    el.bg(hxa(p.panel, 0.45))
                        .border_1()
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel)))
                })
                .when(!on, |el| {
                    el.bg(hxa(p.bg_deep, 0.6))
                        .border_1()
                        .border_color(hx(p.border))
                })
                .when(locked, |el| el.border_color(hxa(p.amber, 0.5)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if !this.settings.account_on(account) {
                        this.toast(
                            format!(
                                "Account {} is off (opt-in). Turn it on in CONFIG → CLI ACCOUNTS.",
                                account + 1
                            ),
                            pal().amber,
                        );
                        cx.notify();
                    } else {
                        this.select_account(account, window, cx);
                    }
                }))
                .child(dot(status_color, working))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(if compact { 10.5 } else { 12. }))
                                .text_color(hx(if !on {
                                    p.faint
                                } else if active {
                                    p.text
                                } else {
                                    p.text_soft
                                }))
                                .truncate()
                                .child(if compact {
                                    format!("A{}", account + 1)
                                } else {
                                    profile.name.clone()
                                }),
                        )
                        .when(!compact, |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(if working && on {
                                        p.lime
                                    } else if locked {
                                        p.amber
                                    } else if !on {
                                        p.faint
                                    } else {
                                        p.muted
                                    }))
                                    .truncate()
                                    .child(sub_text),
                            )
                        }),
                );
            if extra_live > 0 && !compact {
                tab = tab.child(
                    div()
                        .flex_none()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(5.))
                        .bg(hxa(accent, 0.14))
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(accent))
                        .child(format!("+{}", extra_live)),
                );
            }
            if locked {
                tab = tab.child(
                    div()
                        .flex_none()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(5.))
                        .bg(hxa(p.amber, 0.14))
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.amber))
                        .child("LOCK"),
                );
            }
            tabs.push(tab.into_any_element());
        }

        // Start button: starts the active account's primary tab, or the next free account.
        let active_account = self.active_account();
        let can_start = |s: usize| self.settings.account_on(s) && !self.settings.account_locked(s);
        let free_slot = if self.sessions[active_account].is_none() && can_start(active_account) {
            Some(active_account)
        } else {
            (0..MAX_PROFILES).find(|s| can_start(*s) && self.sessions[*s].is_none())
        };
        if let Some(account) = free_slot.filter(|_| !compact) {
            let name = self.profiles[account].name.clone();
            let accent = accent_for_slot(account);
            let b = button_base(
                "tab-start",
                format!("START {}", name.to_uppercase()),
                accent,
                true,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.active_tab = Some(account);
                this.start_session(account, None, window, cx);
            }));
            tabs.push(
                div()
                    .ml(px(4.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(b.child(icon(IconName::Play, pal().bg_deep, 12.)))
                    .into_any_element(),
            );
        }

        let panels_on = self.settings.layout.right_open;

        let toggle_panels = div()
            .id("toggle-panels")
            .h(px(28.))
            .px(if compact { px(7.) } else { px(10.) })
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .when(panels_on, |el| {
                el.bg(hxa(p.cyan, 0.1))
                    .border_color(hxa(p.cyan, 0.4))
                    .text_color(hx(p.cyan))
            })
            .when(!panels_on, |el| {
                el.bg(hx(p.bg_deep))
                    .border_color(hx(p.border))
                    .text_color(hx(p.muted))
                    .hover(|s| s.border_color(hxa(p.cyan, 0.4)))
            })
            .on_click(cx.listener(|this, _, _window, cx| {
                this.settings.layout.right_open = !this.settings.layout.right_open;
                if !this.settings.layout.right_open {
                    this.edit_layout = false;
                }
                this.save_settings();
                cx.notify();
            }))
            .child(icon(
                IconName::PanelRight,
                if panels_on { p.cyan } else { p.muted },
                13.,
            ))
            .when(!compact, |el| {
                el.child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .child("PANELS"),
                )
            });

        let new_btn = div()
            .id("deck-newproj")
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .text_color(hx(p.muted))
            .hover(|s| s.border_color(hxa(p.cyan, 0.45)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_newproj_dialog(window, cx);
            }))
            .child(icon(IconName::Plus, p.cyan, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("NEW"),
            );

        let projmap_btn = div()
            .id("deck-projmap")
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .text_color(hx(p.muted))
            .hover(|s| s.border_color(hxa(p.cyan, 0.45)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_action("open-projmap", window, cx);
            }))
            .child(icon(IconName::FolderOpen, p.cyan, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("PROJMAP"),
            );

        let send_btn = div()
            .id("deck-sendpc")
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .text_color(hx(p.muted))
            .hover(|s| s.border_color(hxa(p.amber, 0.45)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_action("send-to-pc", window, cx);
            }))
            .child(icon(IconName::ArrowRight, p.amber, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("SEND PC"),
            );

        let desk_btn = div()
            .id("deck-desk")
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .text_color(hx(p.muted))
            .hover(|s| s.border_color(hxa(p.lime, 0.45)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_action("desk-open", window, cx);
            }))
            .child(icon(IconName::Monitor, p.lime, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("DESK"),
            );

        // Opt-in: a second Freebuff Desktop window with its own profile folder.
        let desk2_btn = div()
            .id("deck-desk2")
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .text_color(hx(p.muted))
            .hover(|s| s.border_color(hxa(p.amber, 0.45)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_action("desk-two-open", window, cx);
            }))
            .child(icon(IconName::Monitor, p.amber, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("DESK 2"),
            );

        div()
            .h(px(TABBAR_H))
            .flex_none()
            .w_full()
            .px(px(OUTER_PAD))
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .children(tabs),
            )
            .when(!compact, |el| el.child(new_btn))
            .when(!compact, |el| el.child(projmap_btn))
            .when(!compact, |el| el.child(send_btn))
            .when(!compact, |el| el.child(desk_btn))
            .when(!compact, |el| el.child(desk2_btn))
            .child(toggle_panels)
            .into_any_element()
    }

    /// Chat strip for the active account: the primary chat, its extra chat
    /// tabs, and `+ NEW CHAT`. Switching chats is instant: each chat keeps its
    /// own live terminal until it is closed.
    pub(super) fn render_chatbar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let compact = f32::from(window.viewport_size().width) < 780.0;
        let account = self.active_account();
        let active_tab = self.active_tab_idx();
        // The composer's PLAN mode is the BuffDeck build gate while DECK is on
        // screen; sync the atomic flag as the active chat changes.
        let active_plan = self.plan_ui.is_plan(active_tab);
        self.control.set_plan_block(active_plan);
        let accent = accent_for_slot(account);
        let mut chips: Vec<AnyElement> = Vec::new();
        for tab in account_tabs(account) {
            let has = self.sessions[tab].is_some() || self.live[tab].is_some();
            if !is_primary_tab(tab) && !has && active_tab != tab {
                continue;
            }
            let active = active_tab == tab;
            let live = self.live[tab].as_ref();
            let alive = live.map(|l| l.session.alive()).unwrap_or(false);
            let working = live.map(|l| l.working && alive).unwrap_or(false);
            let status = if !has {
                p.faint
            } else if !alive {
                p.rose
            } else if working {
                p.lime
            } else {
                accent
            };
            let title = self.tab_title(tab);
            let queue_count = self
                .prompt_queues
                .get(tab)
                .map(|q| q.items.len())
                .unwrap_or(0);
            let mut chip = div()
                .id(format!("chat-tab-{}", tab))
                .h(px(24.))
                .px(px(8.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .gap_1()
                .flex_none()
                .cursor_pointer()
                .border_1()
                .when(active, |el| {
                    el.bg(hxa(accent, 0.14)).border_color(hxa(accent, 0.55))
                })
                .when(!active, |el| {
                    el.bg(hx(p.panel))
                        .border_color(hx(p.border))
                        .hover(|s| s.border_color(hxa(accent, 0.4)))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_tab(tab, window, cx);
                    this.sync_plan_gate(tab);
                }))
                .child(dot(status, working))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(if active { p.text } else { p.text_soft }))
                        .when(active, |el| el.font_weight(FontWeight::SEMIBOLD))
                        .child(title),
                );
            if self.incognito_tabs.is_set(tab) {
                chip = chip.child(pill("INCOGNITO", p.violet, 0.16, p.violet));
            }
            if active && active_plan {
                chip = chip.child(pill("PLAN", p.amber, 0.16, p.amber));
            }
            if queue_count > 0 && !self.incognito_tabs.is_set(tab) {
                chip = chip.child(
                    div()
                        .px(px(4.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .bg(hxa(p.amber, 0.16))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(8.))
                        .text_color(hx(p.amber))
                        .child(format!("Q{}", queue_count)),
                );
            }
            if has {
                chip = chip.child(
                    div()
                        .id(format!("chat-close-{}", tab))
                        .size(px(16.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(hxa(p.rose, 0.2)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, _, _, cx| cx.stop_propagation()),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.close_session(tab, cx);
                        }))
                        .child(icon(IconName::X, p.muted, 10.)),
                );
            }
            chips.push(chip.into_any_element());
        }
        let full = self.free_account_tab(account).is_none();
        // Brain chip: opens the Brain dialog; shows the live brain state.
        let brain_on = self.settings.brain_enabled;
        let brain_tab = brain::brain_tab_for(self.brain_account_index());
        let brain_live = self.live.get(brain_tab).and_then(|l| l.as_ref());
        let brain_alive = brain_live.is_some_and(|l| l.session.alive());
        let brain_working = brain_live.is_some_and(|l| l.working && l.session.alive());
        let brain_accent = accent_for_slot(self.brain_account_index());
        let brain_dot = if !brain_on {
            p.faint
        } else if self.brain_away {
            p.amber
        } else if !brain_alive {
            p.muted
        } else if brain_working {
            p.lime
        } else {
            brain_accent
        };
        let mut brain_btn = div()
            .id("deck-brain")
            .h(px(24.))
            .px(px(8.))
            .rounded(px(7.))
            .flex()
            .items_center()
            .gap_1()
            .flex_none()
            .cursor_pointer()
            .border_1()
            .bg(if brain_on {
                hxa(brain_accent, 0.1)
            } else {
                hx(p.bg_deep)
            })
            .border_color(if brain_on {
                hxa(brain_accent, 0.45)
            } else {
                hx(p.border)
            })
            .hover(|s| s.border_color(hxa(brain_accent, 0.7)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_brain_dialog(window, cx);
            }))
            .child(dot(brain_dot, brain_working && brain_on))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.))
                    .text_color(hx(if brain_on { p.text } else { p.text_soft }))
                    .child("BRAIN"),
            );
        if brain_on && self.brain_away {
            brain_btn = brain_btn.child(
                div()
                    .px(px(4.))
                    .rounded(px(4.))
                    .bg(hxa(p.amber, 0.16))
                    .font_family(FONT_MONO)
                    .text_size(px(8.))
                    .text_color(hx(if self.brain_sleeping {
                        p.muted
                    } else {
                        p.amber
                    }))
                    .child(if self.brain_sleeping { "IDLE" } else { "AWAY" }),
            );
        }
        let new_chat = div()
            .id("deck-newchat")
            .h(px(24.))
            .px(px(8.))
            .rounded(px(7.))
            .flex()
            .items_center()
            .gap_1()
            .flex_none()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .when(full, |el| el.opacity(0.5))
            .when(!full, |el| el.hover(|s| s.border_color(hxa(p.lime, 0.5))))
            .on_click(cx.listener(|this, _, window, cx| {
                this.new_chat_in_active_account(None, window, cx);
            }))
            .child(icon(IconName::Plus, p.lime, 11.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.))
                    .text_color(hx(p.text_soft))
                    .child("NEW CHAT"),
            );
        let new_incognito = div()
            .id("deck-newincognito")
            .h(px(24.))
            .px(px(8.))
            .rounded(px(7.))
            .flex()
            .items_center()
            .gap_1()
            .flex_none()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .when(full, |el| el.opacity(0.5))
            .when(!full, |el| {
                el.hover(|s| s.border_color(hxa(p.violet, 0.55)))
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.new_incognito_chat(window, cx);
            }))
            .child(dot(p.violet, false))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.))
                    .text_color(hx(p.violet))
                    .child("NEW INCOGNITO"),
            );
        div()
            .flex_none()
            .w_full()
            .px(px(OUTER_PAD))
            .pb(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .when(!compact, |el| {
                el.child(
                    div()
                        .flex_none()
                        .mr(px(2.))
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.faint))
                        .child("CHATS"),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .flex_1()
                    .min_w_0()
                    .when(!compact, |el| el.overflow_hidden())
                    .children(chips),
            )
            .child(brain_btn)
            .child(new_chat)
            .child(new_incognito)
            .into_any_element()
    }
}
