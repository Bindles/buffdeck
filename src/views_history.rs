use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav, OUTER_PAD};
use crate::charts::{hbar_rows, sparkline};
use crate::config::MAX_PROFILES;
use crate::history::ChatSummary;
use crate::stats::shorten_path;
use crate::theme::{accent_for_slot, hx, hxa, pal};
use crate::util::*;
use crate::views_common::page_header;
use crate::widgets::*;

impl AppView {
    /// Chat dirs that belong to a live session which is working right now.
    fn live_running_dirs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for slot in 0..MAX_PROFILES {
            if let Some(l) = &self.live[slot] {
                if l.working {
                    if let Some(c) = &l.chat {
                        out.push(c.dir.to_string_lossy().to_string());
                    }
                }
            }
        }
        out
    }

    pub fn render_history(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let live_running = self.live_running_dirs();
        let query = self.input_text("search").trim().to_lowercase().to_string();
        let tools_only = self.history_selected_tools_only;

        let matches_query = |c: &ChatSummary| -> bool {
            if tools_only && c.tool_calls == 0 {
                return false;
            }
            if query.is_empty() {
                return true;
            }
            if let Some(d) = &c.desktop {
                if d.model.to_lowercase().contains(&query)
                    || d.effort.to_lowercase().contains(&query)
                    || d.location.to_lowercase().contains(&query)
                    || d.outcome.to_lowercase().contains(&query)
                    || d.project.to_lowercase().contains(&query)
                {
                    return true;
                }
            }
            if c.title.to_lowercase().contains(&query)
                || c.project.to_lowercase().contains(&query)
                || c.project_root.to_lowercase().contains(&query)
                || c.last_prompt.to_lowercase().contains(&query)
                || c.first_prompt.to_lowercase().contains(&query)
                || c.prompts.iter().any(|x| x.to_lowercase().contains(&query))
                || c.tools.iter().any(|(t, _)| t.to_lowercase().contains(&query))
            {
                return true;
            }
            c.prompts.iter().any(|x| x.to_lowercase().contains(&query))
        };

        let desktop_chats = self.chats.iter().filter(|c| c.is_desktop()).count();
        let filtered: Vec<ChatSummary> = self.chats.iter().filter(|c| matches_query(c)).cloned().collect();
        let selected_key = self
            .history_selected
            .clone()
            .filter(|k| filtered.iter().any(|c| &c.key() == k))
            .or_else(|| filtered.first().map(|c| c.key()));
        let selected: Option<ChatSummary> = selected_key
            .as_ref()
            .and_then(|k| filtered.iter().find(|c| &c.key() == k).cloned());

        let mut left = div()
            .w(px(410.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_2();

        // Search + filter row.
        left = left.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(self.input_box("search", "Search prompts, titles, folders, tools…", window, cx)),
                )
                .child(
                    div()
                        .id("history-tools-only")
                        .h(px(30.))
                        .px(px(9.))
                        .rounded(px(8.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(tools_only, |el| {
                            el.bg(hxa(p.violet, 0.16)).border_color(hxa(p.violet, 0.55)).text_color(hx(p.violet))
                        })
                        .when(!tools_only, |el| {
                            el.bg(hx(p.bg_deep))
                                .border_color(hx(p.border))
                                .text_color(hx(p.muted))
                                .hover(|s| s.border_color(hxa(p.violet, 0.45)))
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.history_selected_tools_only = !this.history_selected_tools_only;
                            cx.notify();
                        }))
                        .child(icon(IconName::Wrench, if tools_only { p.violet } else { p.muted }, 12.))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
                                .child("TOOLS"),
                        ),
                ),
        );

        left = left.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(section_label(
                    format!("{} OF {} CHATS", filtered.len(), self.chats.len()),
                    p.muted,
                ))
                .when(!query.is_empty(), |el| el.child(pill(format!("SEARCH: {}", one_line(&query, 22)), p.cyan, 0.1, p.cyan))),
        );

        let mut list = div()
            .id("history-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .pb(px(4.));

        if filtered.is_empty() {
            list = list.child(empty_state(
                "NO CHATS MATCH",
                "Try a different search or clear the TOOLS filter.",
                p.muted,
            ));
        }

        for c in &filtered {
            let key_s = c.key();
            let is_sel = selected_key.as_deref() == Some(key_s.as_str());
            let accent = accent_for_slot(c.slot);
            let is_desktop = c.is_desktop();
            let profile_name = if let Some(d) = &c.desktop {
                format!("{} · {}", crate::desktop::DISPLAY_NAME, d.location)
            } else {
                self.profiles
                    .get(c.slot)
                    .map(|pr| pr.name.clone())
                    .unwrap_or_else(|| format!("Account {}", c.slot + 1))
            };
            let running = if let Some(d) = &c.desktop {
                d.working()
            } else {
                live_running.contains(&key_s)
            };
            let title = if let Some(d) = &c.desktop {
                d.display_title()
            } else if !c.title.is_empty() && c.title != "New chat" {
                c.title.clone()
            } else if !c.last_prompt.is_empty() {
                one_line(&c.last_prompt, 64)
            } else {
                format!("Chat {}", &c.chat_id.chars().take(8).collect::<String>())
            };
            let prompt_preview = if let Some(d) = &c.desktop {
                let mut bits: Vec<String> = Vec::new();
                if !d.model.is_empty() {
                    bits.push(format!("model {}", crate::desktop::short_model(&d.model)));
                }
                if !d.effort.is_empty() {
                    bits.push(format!("effort {}", d.effort));
                }
                if !d.outcome.is_empty() {
                    bits.push(d.outcome.clone());
                }
                if bits.is_empty() {
                    "Freebuff desktop app thread".into()
                } else {
                    bits.join(" · ")
                }
            } else if !c.last_prompt.is_empty() {
                one_line(&c.last_prompt, 110)
            } else {
                one_line(&c.last_ai, 110)
            };
            let project = shorten_path(if c.project_root.is_empty() {
                &c.project
            } else {
                &c.project_root
            });
            let row = div()
                .id(format!("history-row-{}", c.chat_id))
                .w_full()
                .flex_none()
                .flex()
                .gap_2()
                .p(px(10.))
                .rounded(px(11.))
                .cursor_pointer()
                .bg(if is_sel { hxa(accent, 0.1) } else { hx(p.panel) })
                .border_1()
                .border_color(if is_sel { hxa(accent, 0.55) } else { hx(p.border) })
                .when(!is_sel, |el| el.hover(|s| s.bg(hx(p.panel_hi))))
                .on_click(cx.listener({
                    let key_s = key_s.clone();
                    move |this, _, _, cx| {
                        this.history_selected = Some(key_s.clone());
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .w(px(3.))
                        .flex_none()
                        .rounded(px(999.))
                        .bg(hx(if is_sel { accent } else { p.border })),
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
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(12.5))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(title),
                                )
                                .when(is_desktop, |el| el.child(pill("DESKTOP", p.blue, 0.1, p.blue)))
                                .when(running, |el| el.child(pill("RUNNING", p.lime, 0.1, p.lime))),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(prompt_preview),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .child(dot(accent, false))
                                .child(format!("{} · {}", profile_name, project))
                                .child(div().flex_1())
                                .child(if is_desktop {
                                    format!("thread · {}", fmt_ago(c.updated_at))
                                } else {
                                    format!("{} steps · {} tools · {}", c.steps.len(), c.tool_calls, fmt_ago(c.updated_at))
                                }),
                        ),
                );
            list = list.child(row);
        }
        left = left.child(list);

        // Right: chat detail.
        let detail: AnyElement = match selected {
            Some(c) if c.is_desktop() => self.render_desktop_detail(&c, cx),
            Some(c) => self.render_chat_detail(&c, window, cx),
            None => div()
                .flex_1()
                .min_w_0()
                .h_full()
                .rounded(px(14.))
                .bg(hx(p.panel))
                .border_1()
                .border_color(hx(p.border))
                .flex()
                .items_center()
                .justify_center()
                .child(empty_state(
                    "PICK A CHAT",
                    "Select a chat on the left to see its prompts, steps, agents and tools.",
                    p.muted,
                ))
                .into_any_element(),
        };

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .px(px(OUTER_PAD + 4.))
            .pt(px(14.))
            .child(page_header(
                "HISTORY",
                "every chat from every account and the Freebuff desktop app · full text search · open details",
                p.amber,
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(desktop_chats > 0, |el| {
                            el.child(pill(format!("{} DESKTOP", desktop_chats), p.blue, 0.1, p.blue))
                        })
                        .child(pill(format!("{} CHATS", self.chats.len()), p.amber, 0.1, p.amber))
                        .into_any_element(),
                ),
            ))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .pb(px(OUTER_PAD))
                    .child(left)
                    .child(detail),
            )
            .into_any_element()
    }

    fn render_chat_detail(&self, c: &ChatSummary, _window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let accent = accent_for_slot(c.slot);
        let profile = self.profiles.get(c.slot).cloned();
        let profile_name = profile
            .as_ref()
            .map(|pr| pr.name.clone())
            .unwrap_or_else(|| format!("Account {}", c.slot + 1));
        let slot_busy = self.sessions.get(c.slot).and_then(|s| s.as_ref()).is_some();
        let is_running = self.live_running_dirs().contains(&c.key());
        let title = if !c.title.is_empty() && c.title != "New chat" {
            c.title.clone()
        } else if !c.last_prompt.is_empty() {
            one_line(&c.last_prompt, 80)
        } else {
            format!("Chat {}", &c.chat_id.chars().take(8).collect::<String>())
        };
        let project_path = if c.project_root.is_empty() {
            c.project.clone()
        } else {
            c.project_root.clone()
        };

        let mut col = div().flex().flex_col().gap_3().w_full();

        // Title + actions.
        let resume_btn = button_base("hist-resume", "RESUME IN TERMINAL", accent, !slot_busy)
            .on_click(cx.listener({
                let chat_id = c.chat_id.clone();
                let slot = c.slot;
                move |this, _, window, cx| {
                    if this.sessions[slot].is_some() {
                        let name = this
                            .profiles
                            .get(slot)
                            .map(|pr| pr.name.clone())
                            .unwrap_or_default();
                        this.toast(
                            format!("{} already has a live session. Close it first, then resume this chat.", name),
                            pal().amber,
                        );
                        cx.notify();
                    } else {
                        this.nav = Nav::Deck;
                        this.active_tab = Some(slot);
                        this.start_session(slot, Some(&chat_id), window, cx);
                    }
                }
            }));
        let copy_btn = button_base("hist-copy", "COPY CHAT ID", p.muted, false).on_click(cx.listener({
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
                                                .child(format!("· {}", fmt_datetime(c.created_at.max(c.updated_at)))),
                                        )
                                        .when(is_running, |el| {
                                            el.child(pill("RUNNING NOW", p.lime, 0.1, p.lime))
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
                                .text_size(px(9.5))
                                .text_color(hx(p.faint))
                                .child(format!(
                                    "id {} · {}{}",
                                    &c.chat_id.chars().take(14).collect::<String>(),
                                    if slot_busy {
                                        "session running for this account — close it to resume"
                                    } else {
                                        "resumes with --continue"
                                    },
                                    ""
                                )),
                        ),
                ),
        );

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
                .child(stat("DURATION", fmt_elapsed(c.duration_ms as i64), p.text_soft)),
        );

        if c.context_series.len() >= 2 {
            let vals: Vec<f64> = c.context_series.iter().rev().take(60).rev().map(|v| *v as f64).collect();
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
                                    .text_size(px(9.5))
                                    .text_color(hx(p.cyan))
                                    .child(format!("{} → {} · peak {}", fmt_k(first), fmt_k(last), fmt_k(peak))),
                            ),
                    )
                    .child(sparkline(vals, p.cyan, 52.)),
            );
        }

        // Prompts.
        if !c.prompts.is_empty() {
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
                .child(section_label(format!("PROMPTS · {}", c.prompts.len()), p.muted));
            for (i, prompt) in c.prompts.iter().enumerate() {
                let when = c.prompt_times.get(i).cloned().unwrap_or_default();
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
                                .gap_0p5()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(hx(p.text))
                                        .whitespace_normal()
                                        .child(prompt.clone()),
                                )
                                .when(!when.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(9.))
                                            .text_color(hx(p.faint))
                                            .child(when),
                                    )
                                }),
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
                .child(section_label(format!("AGENTS · {}", c.agents.len()), p.muted));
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
                                            .text_size(px(9.5))
                                            .text_color(hx(p.muted))
                                            .truncate()
                                            .child(one_line(
                                                if !a.task.is_empty() { &a.task } else { &a.prompt },
                                                110,
                                            )),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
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
                        if c.steps.len() > 40 { " · SHOWING FIRST 40" } else { "" }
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
                                .text_size(px(9.5))
                                .text_color(hx(p.faint))
                                .child(format!("#{}", i + 1)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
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
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .truncate()
                                .child(tools_s),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(row_color))
                                .child(format!(
                                    "{} · {}",
                                    if st.context_tokens > 0 { fmt_k(st.context_tokens) } else { "—".into() },
                                    fmt_elapsed(st.duration_ms as i64)
                                )),
                        )
                        .when(st.running, |el| el.child(pill("RUNNING", p.lime, 0.1, p.lime))),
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
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(accent, 0.35))
            .child(col)
            .into_any_element()
    }

    /// Detail pane for a thread of the Freebuff desktop app.
    fn render_desktop_detail(&self, c: &ChatSummary, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let Some(d) = c.desktop.as_ref() else {
            return div().into_any_element();
        };
        let accent = p.blue;
        let status = d.status();
        let status_color = match status {
            "working" => p.lime,
            "failed" => p.rose,
            "finished" => p.cyan,
            _ => p.muted,
        };
        let title = d.display_title();
        let copy_btn = button_base("hist-copy", "COPY THREAD ID", p.muted, false).on_click(cx.listener({
            let thread_id = d.thread_id.clone();
            move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(thread_id.clone()));
                this.toast("Thread id copied.", pal().cyan);
                cx.notify();
            }
        }));

        let mut col = div().flex().flex_col().gap_3().w_full();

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
                                        .child(dot(accent, status == "working"))
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(10.5))
                                                .text_color(hx(accent))
                                                .child(crate::desktop::DISPLAY_NAME),
                                        )
                                        .child(pill("DESKTOP APP", accent, 0.1, accent))
                                        .child(pill(d.status_label(), status_color, 0.1, status_color))
                                        .when(!self.desktop.email.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.))
                                                    .text_color(hx(p.muted))
                                                    .child(format!("· {}", self.desktop.email)),
                                            )
                                        })
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.))
                                                .text_color(hx(p.muted))
                                                .child(format!(
                                                    "· {}",
                                                    fmt_datetime(c.created_at.max(c.updated_at))
                                                )),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_none()
                                .child(copy_btn),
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
                                .child(format!("{} · {} project", d.project, d.location)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.faint))
                                .truncate()
                                .child(if d.project_path.is_empty() {
                                    String::new()
                                } else {
                                    shorten_path(&d.project_path)
                                }),
                        ),
                ),
        );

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
                .child(stat(
                    "OUTCOME",
                    if d.outcome.is_empty() { "—".into() } else { d.outcome.clone() },
                    status_color,
                ))
                .child(stat(
                    "MODEL",
                    if d.model.is_empty() { "—".into() } else { crate::desktop::short_model(&d.model) },
                    p.violet,
                ))
                .child(stat(
                    "EFFORT",
                    if d.effort.is_empty() { "—".into() } else { d.effort.clone() },
                    p.text,
                ))
                .child(stat(
                    "LOCATION",
                    if d.location.is_empty() { "—".into() } else { format!("{} project", d.location) },
                    p.text_soft,
                )),
        );

        // Thread info.
        let mut info = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(12.))
            .rounded(px(11.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hx(p.border))
            .child(section_label("THREAD INFO", p.muted))
            .child(key_value(
                "MODEL",
                if d.model.is_empty() { "—".into() } else { d.model.clone() },
                p.violet,
            ))
            .child(key_value("PROJECT", d.project.clone(), p.text))
            .child(key_value(
                "PROJECT FOLDER",
                if d.project_path.is_empty() {
                    "—".into()
                } else {
                    shorten_path(&d.project_path)
                },
                p.text_soft,
            ))
            .child(key_value("THREAD ID", d.thread_id.clone(), p.text_soft))
            .child(key_value("CREATED", fmt_datetime(c.created_at), p.text_soft))
            .child(key_value("UPDATED", fmt_datetime(c.updated_at), p.text_soft));
        if d.last_prompt_at > 0 {
            info = info.child(key_value("LAST PROMPT", fmt_datetime(d.last_prompt_at), p.text_soft));
        }
        if !d.branch.is_empty() {
            info = info.child(key_value("BRANCH", d.branch.clone(), p.text_soft));
        }
        col = col.child(info);

        // Note about the source.
        let home = crate::desktop::desktop_home();
        let home_s = home.to_string_lossy();
        col = col.child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .w_full()
                .p(px(12.))
                .rounded(px(11.))
                .bg(hxa(accent, 0.06))
                .border_1()
                .border_color(hxa(accent, 0.3))
                .child(icon(IconName::Monitor, accent, 14.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(format!(
                            "This thread belongs to the Freebuff desktop app (data folder {}). The desktop app keeps full conversations in the cloud, so BuffDeck shows its projects and thread info here, not the message text. Open the Freebuff desktop app to read or continue it.",
                            shorten_path(&home_s)
                        )),
                ),
        );

        div()
            .id("history-detail-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .p(px(16.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(accent, 0.35))
            .child(col)
            .into_any_element()
    }
}
