//! DECK NOW panel: live status, context and last prompt.

use super::super::*;

impl AppView {
    // ------------------------------------------------------------------ panel: now

    pub(in crate::views_deck) fn panel_now(
        &self,
        slot: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let account = tab_account(slot);
        let accent = accent_for_slot(account);
        let profile = self.profiles[account].clone();
        let mut col = div().flex().flex_col().gap_3().w_full();

        if let Some(l) = self.live[slot].as_ref() {
            let alive = l.session.alive();
            let working = l.working && alive;
            let status_color = if !alive {
                p.rose
            } else if working {
                p.lime
            } else {
                accent
            };
            let status_text = if !alive {
                "ENDED"
            } else if working {
                "WORKING"
            } else {
                "IDLE"
            };
            let status_sub = if !alive {
                "Session closed. Restart to continue.".to_string()
            } else if working {
                format!("running for {}", fmt_elapsed(l.work_elapsed_ms() as i64))
            } else {
                format!("last activity {}", fmt_ago(l.last_activity_at))
            };
            if self.incognito_tabs.is_set(slot) {
                col = col.child(pill(
                    "INCOGNITO · NOT IN HISTORY, STATS, QUEUE, FLEET OR RESTORE",
                    p.violet,
                    0.12,
                    p.violet,
                ));
            }
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(hxa(status_color, 0.08))
                    .border_1()
                    .border_color(hxa(status_color, 0.32))
                    .child(dot(status_color, working))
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
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(12.5))
                                    .text_color(hx(status_color))
                                    .child(status_text),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child(status_sub),
                            ),
                    ),
            );

            let mut info = div().flex().flex_col().gap_2().w_full().child(key_value(
                "ACCOUNT",
                profile.name.clone(),
                p.text,
            ));
            if let Some(e) = profile.email.clone() {
                info = info.child(key_value("LOGIN", e, p.text_soft));
            }
            let model_txt = match (&l.model, &l.effort) {
                (Some(m), Some(e)) => format!("{} · {}", m, e),
                (Some(m), None) => m.clone(),
                _ => "—".to_string(),
            };
            info = info.child(key_value("MODEL", model_txt, p.text_soft));
            info = info.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(crate::effort::live_hint(l.effort.as_deref())),
            );
            info = info.child(key_value("FOLDER", shorten_path(&l.session.cwd), p.cyan));
            col = col.child(info);

            // Context window.
            let ctx_tokens = l
                .context_tokens
                .or_else(|| l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0));
            let ctx_pct = l
                .context_percent
                .or_else(|| ctx_tokens.map(|t| (t as f32 / 128_000.0 * 100.0).clamp(0.0, 100.0)));
            let mut ctx = div().flex().flex_col().gap_2().w_full().child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(section_label("CONTEXT WINDOW", p.muted))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.cyan))
                            .child(match (ctx_tokens, ctx_pct) {
                                (Some(t), Some(pc)) => format!("{} · {:.0}%", fmt_k(t), pc),
                                (Some(t), None) => fmt_k(t),
                                _ => "—".to_string(),
                            }),
                    ),
            );
            if let Some(pc) = ctx_pct {
                let color = if pc < 50.0 {
                    p.lime
                } else if pc < 78.0 {
                    p.amber
                } else {
                    p.rose
                };
                ctx = ctx.child(progress(pc / 100.0, color, 6.));
            } else {
                ctx = ctx.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.faint))
                        .child("Context fills after the first reply."),
                );
            }
            col = col.child(ctx);

            // Last prompt.
            let last_prompt = l
                .chat
                .as_ref()
                .map(|c| c.last_prompt.clone())
                .filter(|s| !s.is_empty());
            let prompt_time = l
                .chat
                .as_ref()
                .map(|c| {
                    if c.updated_at > 0 {
                        c.updated_at
                    } else {
                        c.created_at
                    }
                })
                .filter(|t| *t > 0);
            let mut lp = div().flex().flex_col().gap_1().w_full().child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(section_label("LAST PROMPT", p.muted))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.faint))
                            .child(prompt_time.map(fmt_ago).unwrap_or_default()),
                    ),
            );
            let prompt_box = match &last_prompt {
                Some(t) => div()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .line_clamp(6)
                            .child(t.clone()),
                    ),
                None => div()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .italic()
                            .text_color(hx(p.muted))
                            .child("No prompt in this session yet. Type in the terminal to start."),
                    ),
            };
            lp = lp.child(prompt_box);
            col = col.child(lp);

            // Actions.
            let msg_btn = button_base("now-msg", "MESSAGE", accent, false).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.nudge_open = !this.nudge_open;
                    if this.nudge_open {
                        this.focus_input("nudge", window, cx);
                    } else {
                        window.focus(&this.focus_root, cx);
                    }
                    cx.notify();
                },
            ));
            let hist_btn = button_base("now-hist", "HISTORY", p.muted, false).on_click(
                cx.listener(move |this, _, _, cx| {
                    if let Some(chat) = this.live[slot].as_ref().and_then(|l| l.chat.as_ref()) {
                        this.history_selected = Some(chat.dir.to_string_lossy().to_string());
                    }
                    this.nav = Nav::History;
                    cx.notify();
                }),
            );
            let end_btn = button_base("now-end", "END", p.rose, false).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.close_session(slot, cx);
                },
            ));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(msg_btn)
                    .child(hist_btn)
                    .child(div().flex_1())
                    .child(end_btn),
            );

            if self.nudge_open {
                let send = button_base("now-send", "SEND", accent, true).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.input_submit("nudge", window, cx);
                    },
                ));
                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(div().flex_1().min_w_0().child(self.input_box(
                            "nudge",
                            "Message the CLI terminal…",
                            window,
                            cx,
                        )))
                        .child(send),
                );
                // Field-free prompt templates insert straight into the line box.
                let tpls: Vec<_> = templates::load()
                    .into_iter()
                    .filter(|t| templates::fields(&t.text).is_empty())
                    .collect();
                if !tpls.is_empty() {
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
                    for t in tpls {
                        let text = t.text.clone();
                        chips = chips.child(
                            div()
                                .id(format!("nudge-tpl-{}", t.name))
                                .h(px(22.))
                                .px(px(7.))
                                .rounded(px(6.))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .border_1()
                                .border_color(hxa(accent, 0.3))
                                .bg(hxa(accent, 0.06))
                                .hover(|s| s.bg(hxa(accent, 0.16)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_input_text("nudge", text.clone());
                                    this.focus_input("nudge", window, cx);
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.))
                                        .text_color(hx(accent))
                                        .child(t.name.clone()),
                                ),
                        );
                    }
                    col = col.child(chips);
                }
            }
        } else {
            // Offline: show what the account did last from history.
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(hxa(p.muted, 0.07))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(dot(if profile.logged_in { accent } else { p.amber }, false))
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
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(12.5))
                                    .text_color(hx(p.text_soft))
                                    .child("OFFLINE · NO LIVE SESSION"),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child(if profile.logged_in {
                                        "Start this account to run the CLI here.".to_string()
                                    } else {
                                        "Start and log in once for this account.".to_string()
                                    }),
                            ),
                    ),
            );
            let mut info = div().flex().flex_col().gap_2().w_full().child(key_value(
                "ACCOUNT",
                profile.name.clone(),
                p.text,
            ));
            if let Some(e) = profile.email.clone() {
                info = info.child(key_value("LOGIN", e, p.text_soft));
            }
            if let Some(last) = self.chats.iter().find(|c| c.slot == account) {
                info = info.child(key_value(
                    "LAST PROJECT",
                    shorten_path(if last.project_root.is_empty() {
                        &last.project
                    } else {
                        &last.project_root
                    }),
                    p.cyan,
                ));
                info = info.child(key_value(
                    "LAST ACTIVE",
                    fmt_ago(last.updated_at),
                    p.text_soft,
                ));
            }
            col = col.child(info);
            if let Some(last) = self.chats.iter().find(|c| c.slot == account)
                && !last.last_prompt.is_empty()
            {
                col = col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .child(section_label("LAST PROMPT", p.muted))
                        .child(
                            div()
                                .w_full()
                                .p(px(10.))
                                .rounded(px(9.))
                                .bg(hx(p.bg_deep))
                                .border_1()
                                .border_color(hx(p.border))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(hx(p.text_soft))
                                        .whitespace_normal()
                                        .line_clamp(4)
                                        .child(last.last_prompt.clone()),
                                ),
                        ),
                );
            }
            let start = button_base(
                "now-start",
                format!("START {}", profile.name.to_uppercase()),
                accent,
                true,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.active_tab = Some(slot);
                this.start_session(slot, None, window, cx);
            }));
            col = col.child(div().flex().w_full().child(start));
        }

        col.into_any_element()
    }
}
