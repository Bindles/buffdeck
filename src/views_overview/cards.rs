//! VISUAL OVERVIEW cards: live chat windows, account launchers, and recent chats.

use super::*;

impl AppView {
    pub(super) fn render_visual_window_card(
        &self,
        tab: usize,
        now: i64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let account = tab_account(tab).min(MAX_PROFILES - 1);
        let accent = accent_for_slot(account);
        let live = self.live.get(tab).and_then(|l| l.as_ref());
        let has_live = live.is_some();
        let alive = live.is_some_and(|l| l.session.alive());
        let working = live.is_some_and(|l| l.working && l.session.alive());
        let working_since = live.map(|l| l.working_since).unwrap_or(now);
        let signing_in = live.is_some_and(|l| l.login_screen || l.plain_login);
        let name = self.tab_name(tab);
        let title = self.tab_title(tab);
        let cwd = live.map(|l| l.cwd.clone()).unwrap_or_default();
        let model_txt = live.and_then(|l| match (&l.model, &l.effort) {
            (Some(m), Some(e)) => Some(format!("{} · {}", m, e)),
            (Some(m), None) => Some(m.clone()),
            _ => None,
        });
        let chat = live.and_then(|l| l.chat.as_ref());
        let chat_title = live
            .and_then(|l| {
                l.chat_title
                    .clone()
                    .or_else(|| l.chat.as_ref().map(|c| c.title.clone()))
            })
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != "New chat")
            .unwrap_or_else(|| title.clone());
        let last_prompt = chat
            .map(|c| c.last_prompt.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                chat.and_then(|c| {
                    c.transcript
                        .iter()
                        .rev()
                        .find(|e| e.role == TranscriptRole::User && !e.text.trim().is_empty())
                        .map(|e| e.text.clone())
                })
            })
            .unwrap_or_default();
        let last_answer = chat
            .and_then(|c| {
                c.transcript
                    .iter()
                    .rev()
                    .find(|e| e.role == TranscriptRole::Assistant && !e.text.trim().is_empty())
                    .map(|e| e.text.clone())
            })
            .or_else(|| {
                chat.map(|c| c.last_ai.clone())
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_default();
        let ctx_tokens = live.and_then(|l| {
            l.context_tokens
                .or_else(|| l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0))
        });
        let ctx_pct = live.and_then(|l| {
            l.context_percent.or_else(|| {
                l.context_tokens
                    .or_else(|| l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0))
                    .map(|t| (t as f32 / 128_000.0 * 100.0).clamp(0.0, 100.0))
            })
        });
        let tool_calls = chat.map(|c| c.tool_calls).unwrap_or(0);
        let credits = chat.map(|c| c.credits).unwrap_or(0.0);
        let active_tool = chat.and_then(|c| c.active_tool.clone());
        let updated_at = chat.map(|c| c.updated_at).unwrap_or(0);
        let (q_count, q_paused) = self
            .prompt_queues
            .get(tab)
            .map(|q| (q.items.len(), q.paused))
            .unwrap_or((0, false));

        let (status_text, status_color, glow) = if !has_live {
            ("NOT RUNNING".to_string(), p.muted, false)
        } else if signing_in {
            ("SIGN-IN NEEDED".to_string(), p.amber, true)
        } else if !alive {
            ("ENDED · RESTART".to_string(), p.rose, false)
        } else if working {
            (
                format!("WORKING · {}", fmt_elapsed((now - working_since).max(0))),
                p.lime,
                true,
            )
        } else {
            ("IDLE · READY".to_string(), accent, false)
        };

        // Desktop-style title bar.
        let title_bar = div()
            .flex()
            .items_center()
            .gap_2()
            .px(px(11.))
            .py(px(8.))
            .w_full()
            .bg(linear_gradient(
                90.,
                linear_color_stop(hsa(accent, 0.24), 0.),
                linear_color_stop(hsa(accent, 0.03), 1.),
            ))
            .border_b_1()
            .border_color(hxa(accent, 0.28))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_none()
                    .child(div().size(px(6.)).rounded(px(999.)).bg(hxa(p.rose, 0.75)))
                    .child(div().size(px(6.)).rounded(px(999.)).bg(hxa(p.amber, 0.75)))
                    .child(div().size(px(6.)).rounded(px(999.)).bg(hxa(p.lime, 0.75))),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .text_color(hx(accent))
                    .flex_none()
                    .child(format!("A{} · {}", account + 1, name)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .text_color(hx(p.text))
                    .truncate()
                    .child(chat_title),
            )
            .child(dot(status_color, glow));

        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(11.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.5))
                            .text_color(hx(status_color))
                            .child(status_text),
                    )
                    .when_some((updated_at > 0).then_some(updated_at), |el, t| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .child(format!("active {}", fmt_ago(t))),
                        )
                    })
                    .child(div().flex_1())
                    .when_some(model_txt.clone(), |el, m| {
                        el.child(pill(one_line(&m, 26), p.cyan, 0.08, p.cyan))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(icon(IconName::FolderOpen, p.muted, 11.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .truncate()
                            .child(if cwd.trim().is_empty() {
                                "no working folder yet".to_string()
                            } else {
                                shorten_path(&cwd)
                            }),
                    )
                    .when_some(active_tool.clone(), |el, t| {
                        el.child(pill(
                            format!("TOOL {}", one_line(&t, 18)),
                            p.violet,
                            0.1,
                            p.violet,
                        ))
                    }),
            );

        // Last prompt + last answer previews.
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(9.))
                .rounded(px(10.))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(hsa(p.bg_deep, 0.92), 0.),
                    linear_color_stop(hsa(p.panel, 0.92), 1.),
                ))
                .border_1()
                .border_color(hxa(accent, 0.16))
                .child(section_label("LAST PROMPT", p.muted))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .text_color(hx(if last_prompt.trim().is_empty() {
                            p.faint
                        } else {
                            p.text
                        }))
                        .when(!last_prompt.trim().is_empty(), |el| el.whitespace_normal())
                        .child(if last_prompt.trim().is_empty() {
                            if has_live {
                                "No prompt yet. Open CHAT to send the first one.".to_string()
                            } else {
                                "No live session for this tab.".to_string()
                            }
                        } else {
                            one_line(&last_prompt, 170)
                        }),
                )
                .child(section_label("LAST ANSWER", p.muted))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .text_color(hx(if last_answer.trim().is_empty() {
                            p.faint
                        } else {
                            p.text_soft
                        }))
                        .when(!last_answer.trim().is_empty(), |el| el.whitespace_normal())
                        .child(if last_answer.trim().is_empty() {
                            if working {
                                "Working on it…".to_string()
                            } else {
                                "No reply yet.".to_string()
                            }
                        } else {
                            one_line(&last_answer, 230)
                        }),
                ),
        );

        // Context bar.
        let ctx_color = match ctx_pct {
            Some(pc) if pc >= 78.0 => p.rose,
            Some(pc) if pc >= 50.0 => p.amber,
            _ => p.lime,
        };
        let mut ctx = div().flex().flex_col().gap_1().w_full().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(section_label("CONTEXT", p.muted))
                .child(div().flex_1())
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(if ctx_tokens.is_some() {
                            ctx_color
                        } else {
                            p.faint
                        }))
                        .child(match (ctx_tokens, ctx_pct) {
                            (Some(t), Some(pc)) => format!("{} · {:.0}%", fmt_k(t), pc),
                            (Some(t), None) => fmt_k(t),
                            _ => "—".to_string(),
                        }),
                ),
        );
        if let Some(pc) = ctx_pct {
            ctx = ctx.child(progress(pc / 100.0, ctx_color, 5.));
        }
        body = body.child(ctx);

        // Metrics row.
        let mut metrics = div().flex().items_center().gap_1().w_full().flex_wrap();
        if tool_calls > 0 {
            metrics = metrics.child(pill(
                format!("{} TOOLS", tool_calls),
                p.violet,
                0.08,
                p.violet,
            ));
        }
        if credits > 0.0 {
            metrics = metrics.child(pill(format!("{:.2} CR", credits), p.amber, 0.08, p.amber));
        }
        if q_count > 0 {
            metrics = metrics.child(pill(
                format!("Q{}", q_count),
                if q_paused { p.amber } else { p.lime },
                0.12,
                if q_paused { p.amber } else { p.lime },
            ));
        }
        if q_paused {
            metrics = metrics.child(pill("QUEUE ON HOLD", p.amber, 0.1, p.amber));
        }
        if status_color != p.muted {
            metrics = metrics.child(pill(
                if self.settings.queue_enabled {
                    "QUEUE ON"
                } else {
                    "QUEUE OFF"
                },
                if self.settings.queue_enabled {
                    p.lime
                } else {
                    p.muted
                },
                0.08,
                if self.settings.queue_enabled {
                    p.lime
                } else {
                    p.muted
                },
            ));
        }
        body = body.child(metrics);

        // Footer actions.
        let mut actions = div().flex().items_center().gap_1().w_full().flex_wrap();
        actions = actions.child(
            button_base(
                format!("visual-open-{}", tab),
                if has_live { "OPEN DECK" } else { "OPEN TAB" },
                accent,
                false,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.activate_tab(tab, window, cx);
            })),
        );
        if has_live {
            actions = actions.child(
                button_base(format!("visual-chat-{}", tab), "CHAT", p.cyan, true).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.open_chat_view(tab, window, cx);
                    }),
                ),
            );
        }
        if has_live && !alive {
            actions = actions.child(
                button_base(format!("visual-restart-{}", tab), "RESTART", p.lime, false).on_click(
                    cx.listener(move |this, _, window, cx| {
                        if this.sessions[tab].is_some() || this.live[tab].is_some() {
                            this.close_session_keep_queue(tab, cx);
                        }
                        this.active_tab = Some(tab);
                        this.account_last_tab[account] = tab;
                        this.start_session(tab, None, window, cx);
                        this.nav = Nav::Visual;
                        window.focus(&this.focus_root, cx);
                        cx.notify();
                    }),
                ),
            );
        }
        if q_count > 0 || q_paused {
            let count_label = if q_count > 0 {
                format!("PROMPTS · {}", q_count)
            } else {
                "PROMPTS".to_string()
            };
            actions = actions.child(
                button_base(
                    format!("visual-prompts-{}", tab),
                    count_label,
                    p.amber,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.prompts_ui.selected = Some(crate::prompts::tab_key(tab));
                    this.nav = Nav::Prompts;
                    cx.notify();
                })),
            );
        }
        body = body.child(actions);

        div()
            .id(format!("visual-window-{}", tab))
            .flex_1()
            .min_w(px(260.))
            .flex()
            .flex_col()
            .rounded(px(16.))
            .overflow_hidden()
            .bg(linear_gradient(
                180.,
                linear_color_stop(hsa(p.panel_hi, 0.98), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(if working {
                hxa(p.lime, 0.65)
            } else if has_live && alive {
                hxa(accent, 0.45)
            } else {
                hx(p.border)
            })
            .child(title_bar)
            .child(body)
            .into_any_element()
    }

    pub(super) fn render_visual_account_card(
        &self,
        account: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let accent = accent_for_slot(account);
        let (profile_name, profile_email, profile_logged_in, profile_held) = self
            .profiles
            .get(account)
            .map(|p| (p.name.clone(), p.email.clone(), p.logged_in, p.held))
            .unwrap_or_else(|| (format!("Account {}", account + 1), None, false, false));
        let login_blocked =
            !profile_logged_in && crate::account_limits::cli_cap_reached(&self.settings);
        let tabs: Vec<usize> = account_tabs(account).collect();
        let live_n = tabs
            .iter()
            .filter(|t| {
                self.live
                    .get(**t)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.session.alive())
            })
            .count();
        let working_n = tabs
            .iter()
            .filter(|t| {
                self.live
                    .get(**t)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.working && l.session.alive())
            })
            .count();
        let q_n: usize = tabs
            .iter()
            .map(|t| {
                self.prompt_queues
                    .get(*t)
                    .map(|q| q.items.len())
                    .unwrap_or(0)
            })
            .sum();
        let primary_has = self.sessions.get(account).is_some_and(|s| s.is_some())
            || self.live.get(account).and_then(|l| l.as_ref()).is_some();
        let primary_alive = self
            .live
            .get(account)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.session.alive());
        let has_brain = self.is_brain_tab(account);

        let mut card = div()
            .id(format!("visual-account-{}", account))
            .flex()
            .flex_col()
            .gap_1()
            .p(px(11.))
            .rounded(px(14.))
            .flex_1()
            .min_w(px(160.))
            .bg(linear_gradient(
                165.,
                linear_color_stop(hsa(accent, if live_n > 0 { 0.14 } else { 0.07 }), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, if live_n > 0 { 0.48 } else { 0.22 }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(dot(
                        if working_n > 0 {
                            p.lime
                        } else if live_n > 0 {
                            accent
                        } else {
                            p.faint
                        },
                        working_n > 0,
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.))
                            .text_color(hx(accent))
                            .flex_none()
                            .child(format!("A{}", account + 1)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(p.text))
                            .truncate()
                            .flex_1()
                            .child(if has_brain {
                                "BRAIN".to_string()
                            } else {
                                profile_name.clone()
                            }),
                    )
                    .when(working_n > 0, |el| {
                        el.child(pill(format!("{} WORK", working_n), p.lime, 0.12, p.lime))
                    }),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .truncate()
                    .child(profile_email.clone().unwrap_or_else(|| {
                        if profile_logged_in {
                            "signed in".to_string()
                        } else if profile_held {
                            "held · signed out".to_string()
                        } else if login_blocked {
                            "login limit reached".to_string()
                        } else {
                            "login needed".to_string()
                        }
                    })),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.text_soft))
                    .child(format!(
                        "{} live · {} queued{}",
                        live_n,
                        q_n,
                        if primary_has && !primary_alive {
                            " · ended"
                        } else {
                            ""
                        }
                    )),
            );
        let mut btns = div().flex().items_center().gap_1().w_full().flex_wrap();
        if primary_has && primary_alive {
            btns = btns.child(
                button_base(
                    format!("visual-acc-open-{}", account),
                    "OPEN TERMINAL",
                    accent,
                    true,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_tab(account, window, cx);
                })),
            );
            btns = btns.child(
                button_base(
                    format!("visual-acc-chat-{}", account),
                    "CHAT",
                    p.cyan,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_chat_view(account, window, cx);
                })),
            );
        } else if primary_has {
            btns = btns.child(
                button_base(
                    format!("visual-acc-restart-{}", account),
                    "RESTART",
                    p.lime,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_session_keep_queue(account, cx);
                    this.active_tab = Some(account);
                    this.account_last_tab[account] = account;
                    this.start_session(account, None, window, cx);
                    this.nav = Nav::Visual;
                    window.focus(&this.focus_root, cx);
                    cx.notify();
                })),
            );
        } else {
            btns = btns.child(
                button_base(
                    format!("visual-acc-start-{}", account),
                    "START",
                    accent,
                    true,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_tab = Some(account);
                    this.account_last_tab[account] = account;
                    this.start_session(account, None, window, cx);
                    this.nav = Nav::Visual;
                    window.focus(&this.focus_root, cx);
                    cx.notify();
                })),
            );
        }
        card = card.child(btns);
        card.into_any_element()
    }

    pub(super) fn render_visual_recent_card(
        &self,
        c: &ChatSummary,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let desktop = c.is_desktop();
        let accent = if desktop {
            p.blue
        } else {
            accent_for_slot(c.slot.min(MAX_PROFILES - 1))
        };
        let source = if desktop {
            "DESKTOP".to_string()
        } else {
            format!("A{}", c.slot.min(MAX_PROFILES - 1) + 1)
        };
        let key = c.key();
        let chat_id = c.chat_id.clone();
        let slot = c.slot.min(MAX_PROFILES - 1);
        let title = if !c.title.trim().is_empty() {
            c.title.clone()
        } else if !c.first_prompt.trim().is_empty() {
            c.first_prompt.clone()
        } else {
            c.chat_id.clone()
        };
        let project = if !c.project_root.trim().is_empty() {
            shorten_path(&c.project_root)
        } else if !c.project.trim().is_empty() {
            c.project.clone()
        } else {
            shorten_path(&c.dir.to_string_lossy())
        };
        let prompt = if !c.last_prompt.trim().is_empty() {
            c.last_prompt.clone()
        } else {
            c.first_prompt.clone()
        };
        let answer = if !c.last_ai.trim().is_empty() {
            c.last_ai.clone()
        } else {
            c.turn_answers
                .last()
                .map(|(_, a)| a.clone())
                .unwrap_or_default()
        };
        let when = if c.updated_at > 0 {
            fmt_ago(c.updated_at)
        } else {
            String::new()
        };
        let can_resume = !desktop && self.live.get(slot).and_then(|l| l.as_ref()).is_none();
        let key_click = key.clone();
        let code_folder = crate::workbench::chat_project_folder(&c.project_root, &c.project);

        let mut meta = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .child(pill(source, accent, 0.12, accent))
            .when(!when.is_empty(), |el| {
                el.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child(when),
                )
            })
            .child(div().flex_1());
        if c.prompt_tokens > 0 {
            meta = meta.child(pill(
                format!("{} tok", fmt_k(c.prompt_tokens)),
                p.cyan,
                0.08,
                p.cyan,
            ));
        }
        if c.tool_calls > 0 {
            meta = meta.child(pill(
                format!("{} tools", c.tool_calls),
                p.violet,
                0.08,
                p.violet,
            ));
        }
        if c.credits > 0.0 {
            meta = meta.child(pill(format!("{:.2} cr", c.credits), p.amber, 0.08, p.amber));
        }

        let mut actions = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_wrap()
            .child(
                button_base(
                    format!("visual-recent-open-{}", c.key()),
                    "HISTORY",
                    accent,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.history_selected = Some(key_click.clone());
                    this.nav = Nav::History;
                    window.focus(&this.focus_root, cx);
                    cx.notify();
                })),
            );
        if let Some(folder) = code_folder {
            actions = actions.child(
                button_base(format!("visual-code-{}", c.key()), "CODE", p.cyan, false).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.open_folder_in_code(&folder, cx);
                    }),
                ),
            );
        }
        if can_resume {
            actions = actions.child(
                button_base(
                    format!("visual-recent-resume-{}", c.key()),
                    "RESUME",
                    p.lime,
                    true,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_tab = Some(slot);
                    this.account_last_tab[slot] = slot;
                    this.start_session(slot, Some(&chat_id), window, cx);
                    cx.notify();
                })),
            );
        }

        div()
            .id(format!("visual-recent-{}", c.key()))
            .flex_1()
            .min_w(px(260.))
            .flex()
            .flex_col()
            .gap_2()
            .p(px(12.))
            .rounded(px(14.))
            .bg(linear_gradient(
                165.,
                linear_color_stop(hsa(accent, 0.10), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.26))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .truncate()
                            .flex_1()
                            .child(one_line(&title, 52)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .truncate()
                            .max_w(px(150.))
                            .child(project),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(9.))
                    .rounded(px(10.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(hsa(p.bg_deep, 0.92), 0.),
                        linear_color_stop(hsa(p.panel, 0.92), 1.),
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(if prompt.trim().is_empty() {
                                p.faint
                            } else {
                                p.text
                            }))
                            .truncate()
                            .child(if prompt.trim().is_empty() {
                                "no prompt".to_string()
                            } else {
                                one_line(&prompt, 130)
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(if answer.trim().is_empty() {
                                p.faint
                            } else {
                                p.text_soft
                            }))
                            .truncate()
                            .child(if answer.trim().is_empty() {
                                "no answer yet".to_string()
                            } else {
                                one_line(&answer, 160)
                            }),
                    ),
            )
            .child(meta)
            .child(actions)
            .into_any_element()
    }
}
