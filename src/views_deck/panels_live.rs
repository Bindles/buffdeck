//! DECK live status panels: NOW (status, context, last prompt), AGENT TREE
//! (best-effort controls) and PULSE (run numbers and tools).

use super::*;

impl AppView {
    // ------------------------------------------------------------------ panel: now

    pub(super) fn panel_now(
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

    // ------------------------------------------------------------------ panel: agents

    pub(super) fn panel_agents(
        &self,
        slot: usize,
        _window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let accent = accent_for_slot(tab_account(slot));
        let Some(l) = self.live[slot].as_ref() else {
            return empty_state(
                "NO LIVE AGENT TREE",
                "Start a session for this account to watch its agents.",
                p.muted,
            )
            .into_any_element();
        };
        let agents: &[AgentNode] = l.agents();
        if agents.is_empty() {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(empty_state(
                    "WAITING FOR AGENTS",
                    "The tree fills in as soon as a run starts.",
                    p.muted,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.faint))
                        .child("The CLI mostly runs one main agent. Subagents appear under it when spawned."),
                )
                .into_any_element();
        }
        let selected_key = l
            .selected_agent
            .clone()
            .filter(|k| agents.iter().any(|a| &a.key == k))
            .unwrap_or_else(|| agents[0].key.clone());
        let working = l.working && l.session.alive();

        let mut col = div().flex().flex_col().gap_2().w_full();
        for (i, a) in agents.iter().enumerate() {
            let is_sel = a.key == selected_key;
            let running = a.running || (!a.is_sub && working && agents.len() == 1);
            let color = if running {
                p.lime
            } else if a.is_sub {
                p.violet
            } else {
                accent
            };
            let state_text = if running {
                "WORKING"
            } else if a.is_sub {
                "DONE"
            } else {
                "IDLE"
            };
            let step_label = if a.steps_started > 0 && running {
                format!("step {}/{}", a.steps_done, a.steps_started)
            } else {
                format!("{} steps", a.steps_done)
            };
            let task = if !a.task.is_empty() {
                a.task.clone()
            } else if !a.prompt.is_empty() {
                a.prompt.clone()
            } else {
                String::new()
            };
            let key = a.key.clone();
            let tool_count: u32 = a.tools.iter().map(|(_, c)| *c).sum();
            let mut row = div()
                .id(format!("agent-row-{}", i))
                .w_full()
                .flex()
                .flex_col()
                .gap_1()
                .p(px(9.))
                .rounded(px(9.))
                .cursor_pointer()
                .bg(if is_sel {
                    hxa(accent, 0.1)
                } else {
                    hx(p.bg_deep)
                })
                .border_1()
                .border_color(if is_sel {
                    hxa(accent, 0.5)
                } else {
                    hx(p.border)
                })
                .when(a.is_sub, |el| el.ml(px(14.)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(l) = this.live[slot].as_mut() {
                        l.selected_agent = Some(key.clone());
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .when(a.is_sub, |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.faint))
                                    .child("└─"),
                            )
                        })
                        .child(dot(color, running))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(11.5))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(one_line(&a.name, 26)),
                        )
                        .child(div().flex_1())
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.))
                                .text_color(hx(color))
                                .child(format!("{} · {}", state_text, step_label)),
                        ),
                );
            if !task.is_empty() {
                row = row.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.text_soft))
                        .truncate()
                        .child(one_line(&task, 120)),
                );
            }
            row = row.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(format!(
                                "{} tools{}",
                                tool_count,
                                if a.context_tokens > 0 {
                                    format!(" · {} ctx", fmt_k(a.context_tokens))
                                } else {
                                    String::new()
                                }
                            )),
                    )
                    .when_some(a.last_tool.clone(), |el, t| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.cyan))
                                .truncate()
                                .child(one_line(&t, 28)),
                        )
                    }),
            );
            col = col.child(row);
        }

        // Selected agent details + best-effort controls.
        if let Some(sel) = agents.iter().find(|a| a.key == selected_key) {
            let tools_total: u32 = sel.tools.iter().map(|(_, c)| *c).sum();
            let mut details = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .mt(px(2.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(hx(p.panel_hi))
                .border_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(section_label("SELECTED AGENT", p.muted))
                        .child(div().flex_1())
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.text))
                                .child(one_line(&sel.name, 30)),
                        ),
                )
                .child(key_value("STEPS DONE", sel.steps_done.to_string(), p.text))
                .child(key_value(
                    "CONTEXT",
                    if sel.context_tokens > 0 {
                        fmt_k(sel.context_tokens)
                    } else {
                        "—".into()
                    },
                    p.cyan,
                ))
                .child(key_value("TOOL CALLS", tools_total.to_string(), p.text))
                .child(key_value(
                    "DURATION",
                    fmt_elapsed(sel.duration_ms as i64),
                    p.text_soft,
                ));
            if !sel.tools.is_empty() {
                let mut chips = div().flex().flex_wrap().gap_1().w_full();
                for (name, count) in sel.tools.iter().take(8) {
                    chips = chips.child(pill(
                        format!("{} ×{}", one_line(name, 20), count),
                        p.text_soft,
                        0.06,
                        p.border_hi,
                    ));
                }
                details = details.child(chips);
            }
            let sel_name = sel.name.clone();
            let focus = button_base("agent-focus", "FOCUS", accent, false).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.active_tab = Some(slot);
                    this.focus_terminal(slot, window, cx);
                },
            ));
            let msg = button_base("agent-msg", "MESSAGE", accent, false).on_click(cx.listener({
                let name = sel_name.clone();
                move |this, _, window, cx| {
                    this.nudge_open = true;
                    this.set_input_text("nudge", format!("@{} ", name));
                    this.focus_input("nudge", window, cx);
                    cx.notify();
                }
            }));
            let esc = button_base("agent-esc", "SEND ESC", p.amber, false).on_click(cx.listener(
                move |this, _, _window, cx| {
                    this.send_key_bytes(slot, b"\x1b", cx);
                    this.toast(
                        "Sent Esc to the CLI terminal (best-effort interrupt).",
                        pal().amber,
                    );
                    cx.notify();
                },
            ));
            details = details
                .child(div().flex().items_center().gap_2().w_full().child(focus).child(msg).child(esc))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.faint))
                        .whitespace_normal()
                        .child("Best-effort: the CLI owns its agents. MESSAGE types into its terminal; ESC asks the current turn to stop."),
                );
            col = col.child(details);
        }
        col.into_any_element()
    }

    // ------------------------------------------------------------------ panel: pulse

    pub(super) fn panel_pulse(
        &self,
        slot: usize,
        _window: &Window,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let account = tab_account(slot);
        let accent = accent_for_slot(account);
        let live = self.live[slot].as_ref();
        let chat_owned = live
            .and_then(|l| l.chat.clone())
            .or_else(|| self.chats.iter().find(|c| c.slot == account).cloned());
        let Some(chat) = chat_owned else {
            return empty_state(
                "NO PULSE DATA YET",
                "Session numbers appear after the first run.",
                p.muted,
            )
            .into_any_element();
        };
        let working = live
            .map(|l| l.working && l.session.alive())
            .unwrap_or(false);
        let elapsed_ms = if working {
            live.map(|l| l.work_elapsed_ms() as i64).unwrap_or(0)
        } else {
            0
        };
        let big = if working {
            fmt_elapsed(elapsed_ms)
        } else {
            fmt_elapsed(chat.duration_ms as i64)
        };
        let big_label = if working {
            "CURRENT RUN"
        } else {
            "LAST RUN DURATION"
        };
        let live_now = if working { p.lime } else { accent };

        let mut col = div().flex().flex_col().gap_3().w_full();
        col = col.child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .w_full()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(section_label(big_label, p.muted))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(22.))
                                .text_color(hx(if working { live_now } else { p.text }))
                                .child(big),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .child(format!("updated {}", fmt_ago(chat.updated_at))),
                ),
        );

        let tile = |label: &str, value: String, color: u32| -> Div {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w_0()
                .p(px(9.))
                .rounded(px(9.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(label, p.muted))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(15.))
                        .text_color(hx(color))
                        .child(value),
                )
        };
        col = col.child(
            div()
                .flex()
                .items_stretch()
                .gap_2()
                .w_full()
                .child(tile("STEPS", chat.steps.len().to_string(), p.text))
                .child(tile("TOOLS", chat.tool_calls.to_string(), p.text))
                .child(tile("PROMPT TOKENS", fmt_k(chat.prompt_tokens), p.cyan))
                .child(tile("CREDITS", format!("{:.1}", chat.credits), p.violet)),
        );

        if chat.context_series.len() >= 2 {
            let series: Vec<f64> = chat
                .context_series
                .iter()
                .rev()
                .take(28)
                .rev()
                .map(|v| *v as f64)
                .collect();
            let first = series.first().cloned().unwrap_or(0.0);
            let last = series.last().cloned().unwrap_or(0.0);
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(section_label("CONTEXT GROWTH", p.muted))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.cyan))
                                    .child(format!(
                                        "{} → {}",
                                        fmt_k(first as u64),
                                        fmt_k(last as u64)
                                    )),
                            ),
                    )
                    .child(sparkline(series, p.cyan, 44.)),
            );
        }

        if !chat.tools.is_empty() {
            let palette = [p.cyan, p.violet, p.lime, p.pink, p.amber, p.blue];
            let rows: Vec<(String, f64, String, u32)> = chat
                .tools
                .iter()
                .take(6)
                .enumerate()
                .map(|(i, (name, count))| {
                    (
                        one_line(name, 22),
                        *count as f64,
                        count.to_string(),
                        palette[i % palette.len()],
                    )
                })
                .collect();
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .child(section_label("TOOLS USED", p.muted))
                    .child(hbar_rows(rows)),
            );
        }

        col.into_any_element()
    }
}
