//! HISTORY chat detail pane: summary, transcript preview, prompts, answers and notes.

use super::*;

impl AppView {
    pub(super) fn render_chat_detail(
        &mut self,
        c: &ChatSummary,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let accent = accent_for_slot(c.slot);
        let profile = self.profiles.get(c.slot).cloned();
        let profile_name = profile
            .as_ref()
            .map(|pr| pr.name.clone())
            .unwrap_or_else(|| format!("Account {}", c.slot + 1));
        let slot_busy = self.sessions.get(c.slot).and_then(|s| s.as_ref()).is_some();
        let slot_working = self.slot_busy_now(c.slot);
        let extra_free = account_tabs(c.slot)
            .skip(1)
            .any(|t| self.sessions[t].is_none() && self.live[t].is_none());
        let can_import = !slot_working || extra_free;
        let is_running = self.live_running_dirs().contains(&c.key());
        let external_pid = self.external_live_pid(c);
        let is_external = external_pid.is_some();
        let title = if !c.title.is_empty() && c.title != "New chat" {
            c.title.clone()
        } else if !c.last_prompt.is_empty() {
            one_line(&c.last_prompt, 80)
        } else {
            format!("Chat {}", c.chat_id.chars().take(8).collect::<String>())
        };
        let project_path = if c.project_root.is_empty() {
            c.project.clone()
        } else {
            c.project_root.clone()
        };

        let mut col = div().flex().flex_col().gap_3().w_full();

        // Title + actions.
        // One-click import: a free account starts the chat at once; an idle or
        // ended primary tab is replaced; a working primary opens a free extra
        // chat tab instead, so running work is never stopped.
        let resume_label = if is_external {
            "TAKE OVER CHAT"
        } else if slot_busy {
            "IMPORT & RESUME"
        } else {
            "RESUME IN TERMINAL"
        };
        let resume_btn =
            button_base("hist-resume", resume_label, accent, can_import).on_click(cx.listener({
                let chat_id = c.chat_id.clone();
                let slot = c.slot;
                move |this, _, window, cx| {
                    this.import_chat(slot, &chat_id, window, cx);
                }
            }));
        let copy_btn =
            button_base("hist-copy", "COPY CHAT ID", p.muted, false).on_click(cx.listener({
                let chat_id = c.chat_id.clone();
                move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(chat_id.clone()));
                    this.toast("Chat id copied.", pal().cyan);
                    cx.notify();
                }
            }));

        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_3()
                        .w_full()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(18.))
                                        .text_color(hx(p.text))
                                        .whitespace_normal()
                                        .child(title.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .flex_wrap()
                                        .child(dot(accent, is_running))
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(10.5))
                                                .text_color(hx(accent))
                                                .child(profile_name),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.))
                                                .text_color(hx(p.muted))
                                                .child(format!(
                                                    "· {}",
                                                    fmt_datetime(c.created_at.max(c.updated_at))
                                                )),
                                        )
                                        .when(is_running, |el| {
                                            el.child(pill("RUNNING NOW", p.lime, 0.1, p.lime))
                                        })
                                        .when(is_external, |el| {
                                            el.child(pill(
                                                "IN ANOTHER TERMINAL",
                                                p.amber,
                                                0.1,
                                                p.amber,
                                            ))
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_none()
                                .child(copy_btn)
                                .child(resume_btn),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(icon(IconName::FolderOpen, p.cyan, 12.))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(hx(p.cyan))
                                .truncate()
                                .child(project_path.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.faint))
                                .child(format!(
                                    "id {} · {}",
                                    c.chat_id.chars().take(14).collect::<String>(),
                                    if is_external {
                                        "running in another terminal — TAKE OVER closes it and resumes here with --continue"
                                    } else if slot_working && extra_free {
                                        "account is working — opens in a free chat tab; work continues"
                                    } else if slot_working {
                                        "all 3 chat tabs are busy — close one chat tab first"
                                    } else if slot_busy {
                                        "replaces the idle session in this account; resumes with --continue"
                                    } else {
                                        "resumes with --continue"
                                    }
                                )),
                        ),
                ),
        );
        col = col.child(self.render_meta_card(c, window, cx));

        // Mini KPIs.
        let stat = |label: &str, value: String, color: u32| -> Div {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w(px(92.))
                .p(px(10.))
                .rounded(px(10.))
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
                .flex_wrap()
                .gap_2()
                .w_full()
                .child(stat("PROMPT TOKENS", fmt_k(c.prompt_tokens), p.cyan))
                .child(stat("TOOL CALLS", c.tool_calls.to_string(), p.text))
                .child(stat("STEPS", c.steps.len().to_string(), p.text))
                .child(stat(
                    "DURATION",
                    fmt_elapsed(c.duration_ms as i64),
                    p.text_soft,
                )),
        );
        if !c.steps.is_empty() {
            let steps = c.steps.len() as u64;
            let tokens_per = c.prompt_tokens / steps;
            let tools_per = c.tool_calls as f64 / steps as f64;
            let secs_per = c.duration_ms as f64 / steps as f64 / 1000.0;
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(section_label("EFFICIENCY · AVERAGE PER STEP", p.muted))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .w_full()
                            .child(stat("TOKENS / STEP", fmt_k(tokens_per), p.cyan))
                            .child(stat("TOOLS / STEP", format!("{:.1}", tools_per), p.violet))
                            .child(stat(
                                "TIME / STEP",
                                format!("{:.1}s", secs_per),
                                p.text_soft,
                            )),
                    ),
            );
        }

        if c.context_series.len() >= 2 {
            let vals: Vec<f64> = c
                .context_series
                .iter()
                .rev()
                .take(60)
                .rev()
                .map(|v| *v as f64)
                .collect();
            let first = vals.first().cloned().unwrap_or(0.0) as u64;
            let last = vals.last().cloned().unwrap_or(0.0) as u64;
            let peak = vals.iter().cloned().fold(0.0, f64::max) as u64;
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(11.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(section_label("CONTEXT GROWTH PER STEP", p.muted))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.cyan))
                                    .child(format!(
                                        "{} → {} · peak {}",
                                        fmt_k(first),
                                        fmt_k(last),
                                        fmt_k(peak)
                                    )),
                            ),
                    )
                    .child(sparkline(vals, p.cyan, 52.)),
            );
        }

        // Prompts.
        if !c.prompts.is_empty() {
            let copy_all = button_base("hist-copy-prompts", "COPY ALL", p.cyan, false).on_click(
                cx.listener({
                    let prompts = c.prompts.clone();
                    move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(prompts.join("\n\n")));
                        this.toast(format!("{} prompts copied.", prompts.len()), pal().lime);
                        cx.notify();
                    }
                }),
            );
            let mut pl = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(12.))
                .rounded(px(11.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(div().flex_1().child(section_label(
                            format!("PROMPTS · {}", c.prompts.len()),
                            p.muted,
                        )))
                        .child(copy_all),
                );
            for (i, prompt) in c.prompts.iter().enumerate() {
                let when = c.prompt_times.get(i).cloned().unwrap_or_default();
                let copy_btn = button_base(("hist-copy-prompt", i), "COPY", p.muted, false)
                    .on_click(cx.listener({
                        let prompt = prompt.clone();
                        move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(prompt.clone()));
                            this.toast("Prompt copied.", pal().cyan);
                            cx.notify();
                        }
                    }));
                let use_btn = button_base(("hist-use-prompt", i), "USE", accent, false).on_click(
                    cx.listener({
                        let prompt = prompt.clone();
                        let slot = c.slot;
                        move |this, _, window, cx| {
                            this.set_input_text("msg", prompt.clone());
                            this.msg_target = Some(format!("a{}", slot + 1));
                            this.active_tab = Some(slot);
                            this.nav = crate::app::Nav::Deck;
                            this.focus_input("msg", window, cx);
                            this.toast(
                                "Prompt loaded in the Deck message box. Edit it, then press SEND.",
                                pal().cyan,
                            );
                            cx.notify();
                        }
                    }),
                );
                pl = pl.child(
                    div()
                        .flex()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(10.5))
                                .text_color(hx(accent))
                                .child(format!("{:02}", i + 1)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(hx(p.text))
                                        .whitespace_normal()
                                        .child(prompt.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .w_full()
                                        .when(!when.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.))
                                                    .text_color(hx(p.faint))
                                                    .child(when),
                                            )
                                        })
                                        .child(div().flex_1())
                                        .child(copy_btn)
                                        .child(use_btn),
                                ),
                        ),
                );
            }
            col = col.child(pl);
        }

        // Last reply.
        if !c.last_ai.is_empty() {
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(11.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(section_label("LAST REPLY", p.muted))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .line_clamp(8)
                            .child(one_line(&c.last_ai, 1400)),
                    ),
            );
        }

        // Agents.
        if !c.agents.is_empty() {
            let mut ag = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(12.))
                .rounded(px(11.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(
                    format!("AGENTS · {}", c.agents.len()),
                    p.muted,
                ));
            for a in &c.agents {
                let color = if a.is_sub { p.violet } else { accent };
                let tools_total: u32 = a.tools.iter().map(|(_, n)| *n).sum();
                ag = ag.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .when(a.is_sub, |el| el.ml(px(12.)))
                        .child(dot(color, a.running || (!a.is_sub && is_running)))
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
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(11.))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(format!(
                                            "{}{}",
                                            if a.is_sub { "└ " } else { "" },
                                            a.name
                                        )),
                                )
                                .when(!a.task.is_empty() || !a.prompt.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .text_color(hx(p.muted))
                                            .truncate()
                                            .child(one_line(
                                                if !a.task.is_empty() {
                                                    &a.task
                                                } else {
                                                    &a.prompt
                                                },
                                                110,
                                            )),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .child(format!(
                                    "{} steps · {} tools · {} · {}",
                                    a.steps_done,
                                    tools_total,
                                    fmt_elapsed(a.duration_ms as i64),
                                    if a.context_tokens > 0 {
                                        format!("{} ctx", fmt_k(a.context_tokens))
                                    } else {
                                        "—".into()
                                    }
                                )),
                        ),
                );
            }
            col = col.child(ag);
        }

        // Tools used bars.
        if !c.tools.is_empty() {
            let palette = [p.cyan, p.violet, p.lime, p.pink, p.amber, p.blue, p.rose];
            let rows: Vec<(String, f64, String, u32)> = c
                .tools
                .iter()
                .take(10)
                .enumerate()
                .map(|(i, (name, count))| {
                    (
                        one_line(name, 24),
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
                    .p(px(12.))
                    .rounded(px(11.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(section_label("TOOLS USED", p.muted))
                    .child(hbar_rows(rows)),
            );
        }

        // Steps log.
        if !c.steps.is_empty() {
            let mut sl = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(12.))
                .rounded(px(11.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(
                    format!(
                        "STEPS · {}{}",
                        c.steps.len(),
                        if c.steps.len() > 40 {
                            " · SHOWING FIRST 40"
                        } else {
                            ""
                        }
                    ),
                    p.muted,
                ));
            for (i, st) in c.steps.iter().take(40).enumerate() {
                let mut tools_s = st.tools.join(", ");
                if tools_s.is_empty() {
                    tools_s = "no tools".into();
                }
                let row_color = if st.running { p.lime } else { p.text_soft };
                sl = sl.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .py(px(2.))
                        .child(
                            div()
                                .w(px(26.))
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.faint))
                                .child(format!("#{}", i + 1)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(if st.running { p.lime } else { p.cyan }))
                                .child(if st.template.is_empty() {
                                    "agent".to_string()
                                } else {
                                    one_line(&st.template, 22)
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .truncate()
                                .child(tools_s),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(row_color))
                                .child(format!(
                                    "{} · {}",
                                    if st.context_tokens > 0 {
                                        fmt_k(st.context_tokens)
                                    } else {
                                        "—".into()
                                    },
                                    fmt_elapsed(st.duration_ms as i64)
                                )),
                        )
                        .when(st.running, |el| {
                            el.child(pill("RUNNING", p.lime, 0.1, p.lime))
                        }),
                );
            }
            col = col.child(sl);
        }

        div()
            .id("history-detail-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .p(px(16.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.card, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.35))
            .child(col)
            .into_any_element()
    }
}
