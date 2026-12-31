//! VISUAL OVERVIEW live chat window card.

use super::super::*;

impl AppView {
    pub(in crate::views_overview) fn render_visual_window_card(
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

        let pinned = self.visual_ui.pinned.get(tab).copied().unwrap_or(false);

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
                    .child(div().size(px(6.)).rounded(px(999.)).bg(hxa(p.lime, 0.75)))
                    .child(
                        button_base(
                            format!("visual-pin-{}", tab),
                            if pinned { "UNPIN" } else { "PIN" },
                            p.cyan,
                            pinned,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(slot) = this.visual_ui.pinned.get_mut(tab) {
                                *slot = !*slot;
                            }
                            cx.notify();
                        })),
                    ),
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
}
