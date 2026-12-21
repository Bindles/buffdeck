//! DECK AGENT TREE panel: best-effort controls.

use super::super::*;

impl AppView {
    // ------------------------------------------------------------------ panel: agents

    pub(in crate::views_deck) fn panel_agents(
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
}
