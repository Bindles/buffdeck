use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, OUTER_PAD};
use crate::charts::{area_chart, donut_card_body, hbar_rows, vbar_chart, Slice};
use crate::theme::{accent_for_slot, hx, pal};
use crate::util::*;
use crate::views_common::{card, page_header};
use crate::widgets::*;

impl AppView {
    pub fn render_stats(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let s = self.stats.clone();
        let profiles = self.profiles.clone();

        let desktop_n = self.chats.iter().filter(|c| c.is_desktop()).count();
        let header_right = div()
            .flex()
            .items_center()
            .gap_2()
            .when(desktop_n > 0, |el| {
                el.child(pill(format!("{} DESKTOP", desktop_n), p.blue, 0.1, p.blue))
            })
            .child(pill("14-DAY CHARTS", p.cyan, 0.1, p.cyan))
            .child(pill(format!("{} CHATS", s.chats), p.violet, 0.1, p.violet));

        // KPI strip: four calm numbers.
        let peak_day = s
            .days
            .iter()
            .max_by_key(|d| d.tokens)
            .map(|d| d.label.clone())
            .unwrap_or_default();
        let kpis = div()
            .flex()
            .flex_wrap()
            .gap_3()
            .w_full()
            .flex_none()
            .child(kpi(
                "PROMPT TOKENS",
                fmt_k(s.prompt_tokens),
                format!("peak day {} · {} today", peak_day, fmt_k(s.today_tokens)),
                p.cyan,
            ))
            .child(kpi(
                "TOOL CALLS",
                s.tool_calls.to_string(),
                format!("{} different tools", s.tools.len()),
                p.violet,
            ))
            .child(kpi(
                "SESSIONS",
                s.chats.to_string(),
                format!("{} active days · {} msgs", s.active_days, s.messages),
                p.lime,
            ))
            .child(kpi(
                "STEPS",
                s.steps.to_string(),
                format!("{:.1} steps per chat on average", s.avg_steps),
                p.pink,
            ));

        let mut scroll = div()
            .id("stats-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .pb(px(20.));

        let palette = [p.cyan, p.violet, p.lime, p.pink, p.amber, p.blue, p.rose];

        // Row 1: tokens per day + tools donut.
        let days_vals: Vec<f64> = s.days.iter().map(|d| d.tokens as f64).collect();
        let days_labels: Vec<String> = s.days.iter().map(|d| d.label.clone()).collect();
        let tokens_chart = area_chart(days_vals, days_labels.clone(), p.cyan, 150., true).into_any_element();

        let mut tool_slices: Vec<Slice> = s
            .tools
            .iter()
            .take(6)
            .enumerate()
            .map(|(i, (name, count))| Slice {
                label: name.clone(),
                value: *count as f64,
                color: palette[i % palette.len()],
            })
            .collect();
        let shown: u32 = s.tools.iter().take(6).map(|(_, c)| *c).sum();
        let rest: u32 = s.tool_calls.saturating_sub(shown);
        if rest > 0 {
            tool_slices.push(Slice {
                label: "other tools".into(),
                value: rest as f64,
                color: p.faint,
            });
        }
        let tools_donut = donut_card_body(
            tool_slices,
            150.,
            26.,
            s.tool_calls.to_string(),
            "CALLS".into(),
            |sl| format!("{}", sl.value.round() as u64),
        )
        .into_any_element();

        scroll = scroll.child(
            div()
                .flex()
                .gap_3()
                .w_full()
                .flex_none()
                .items_stretch()
                .child(
                    div().flex_1().min_w_0().child(card(
                        "TOKENS PER DAY",
                        "prompt tokens over the last 14 days",
                        p.cyan,
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .w_full()
                            .child(tokens_chart)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child(format!(
                                        "today {} tokens · {} messages",
                                        fmt_k(s.today_tokens),
                                        s.today_messages
                                    ))
                                    .child(format!("· peak {}", fmt_k(s.peak_day_tokens))),
                            )
                            .into_any_element(),
                    )),
                )
                .child(
                    div().w(px(430.)).flex_none().child(card(
                        "TOOLS MIX",
                        "which tools do the most work",
                        p.violet,
                        tools_donut,
                    )),
                ),
        );

        // Row 2: account split + projects.
        let mut account_slices: Vec<Slice> = Vec::new();
        let mut account_rows: Vec<(usize, u32, u64, u32)> = Vec::new();
        for (slot, chats_n, tokens) in &s.accounts {
            let is_desktop = *slot >= crate::config::MAX_PROFILES;
            let name = if is_desktop {
                crate::desktop::DISPLAY_NAME.to_string()
            } else {
                profiles
                    .get(*slot)
                    .map(|pr| pr.name.clone())
                    .unwrap_or_else(|| format!("Account {}", slot + 1))
            };
            let tool_sum: u32 = self
                .chats
                .iter()
                .filter(|c| c.slot == *slot)
                .map(|c| c.tool_calls)
                .sum();
            // The token donut shows CLI accounts only: desktop threads carry no local tokens.
            if !is_desktop {
                account_slices.push(Slice {
                    label: name,
                    value: *tokens as f64,
                    color: accent_for_slot(*slot),
                });
            }
            account_rows.push((*slot, *chats_n, *tokens, tool_sum));
        }
        let accounts_body: AnyElement = if account_rows.is_empty() {
            empty_state("NO ACCOUNT DATA", "Chats from every account show up here.", p.muted).into_any_element()
        } else {
            let total_tokens: f64 = account_slices.iter().map(|x| x.value).sum();
            let donut = donut_card_body(
                account_slices,
                136.,
                24.,
                fmt_k(total_tokens.max(0.0) as u64),
                "TOKENS".into(),
                |sl| fmt_k(sl.value.max(0.0) as u64),
            )
            .into_any_element();
            let mut col = div().flex().flex_col().gap_3().w_full().child(donut);
            for (slot, chats_n, tokens, tools) in account_rows {
                let is_desktop = slot >= crate::config::MAX_PROFILES;
                let name = if is_desktop {
                    crate::desktop::DISPLAY_NAME.to_string()
                } else {
                    profiles
                        .get(slot)
                        .map(|pr| pr.name.clone())
                        .unwrap_or_else(|| format!("Account {}", slot + 1))
                };
                let accent = accent_for_slot(slot);
                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .px(px(10.))
                        .py(px(7.))
                        .rounded(px(9.))
                        .bg(hx(p.bg_deep))
                        .border_1()
                        .border_color(hx(p.border))
                        .child(dot(accent, false))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(11.5))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(name),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .child(format!("{} chats · {} tools", chats_n, tools)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(accent))
                                .child(if is_desktop { "—".to_string() } else { fmt_k(tokens) }),
                        ),
                );
            }
            col.into_any_element()
        };

        // Top CLI projects by tokens, plus room for desktop projects (which have no local tokens).
        let cli_projects: Vec<&(String, u32, u64, bool)> =
            s.projects_rank.iter().filter(|p| !p.3).collect();
        let desk_projects: Vec<&(String, u32, u64, bool)> =
            s.projects_rank.iter().filter(|p| p.3).collect();
        let reserve = if desk_projects.is_empty() { 0 } else { 2 };
        let cli_take = cli_projects.len().min(7 - reserve);
        let desk_take = (7 - cli_take).min(desk_projects.len());
        let picked: Vec<(String, u32, u64, bool)> = cli_projects
            .iter()
            .take(cli_take)
            .chain(desk_projects.iter().take(desk_take))
            .map(|p| (*p).clone())
            .collect();
        let projects: Vec<(String, f64, String, u32)> = picked
            .iter()
            .enumerate()
            .map(|(i, (name, chats_n, tokens, _desk))| {
                let (value, label) = if *tokens > 0 {
                    (*tokens as f64, fmt_k(*tokens))
                } else {
                    (
                        *chats_n as f64,
                        format!("{} chat{}", chats_n, if *chats_n == 1 { "" } else { "s" }),
                    )
                };
                (
                    crate::stats::shorten_path(name),
                    value,
                    label,
                    palette[i % palette.len()],
                )
            })
            .collect();
        let projects_body: AnyElement = if projects.is_empty() {
            empty_state("NO PROJECTS YET", "Run a prompt in a project folder.", p.muted).into_any_element()
        } else {
            hbar_rows(projects).into_any_element()
        };

        scroll = scroll.child(
            div()
                .flex()
                .gap_3()
                .w_full()
                .flex_none()
                .child(
                    div().w(px(430.)).flex_none().child(card(
                        "ACCOUNT SPLIT",
                        "prompt tokens per account",
                        p.cyan,
                        accounts_body,
                    )),
                )
                .child(
                    div().flex_1().min_w_0().child(card(
                        "PROJECTS BY TOKENS",
                        "where the work happens",
                        p.lime,
                        projects_body,
                    )),
                ),
        );

        // Row 3: context growth + tool breakdown.
        let ctx_vals: Vec<f64> = s.context_curve.iter().map(|v| *v as f64).collect();
        let ctx_body: AnyElement = if ctx_vals.len() >= 2 {
            let first = *s.context_curve.first().unwrap_or(&0);
            let last = *s.context_curve.last().unwrap_or(&0);
            let peak = *s.context_curve.iter().max().unwrap_or(&0);
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(area_chart(ctx_vals, vec![], p.pink, 128., true))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .child(format!("{} → {}", fmt_k(first), fmt_k(last)))
                        .child(format!("· peak {}", fmt_k(peak)))
                        .child(format!("· {} steps", s.context_curve.len())),
                )
                .into_any_element()
        } else {
            empty_state(
                "NOT ENOUGH CONTEXT DATA",
                "The curve appears after a chat with multiple steps.",
                p.muted,
            )
            .into_any_element()
        };

        let tool_rows: Vec<(String, f64, String, u32)> = s
            .tools
            .iter()
            .take(8)
            .enumerate()
            .map(|(i, (name, count))| {
                (
                    name.clone(),
                    *count as f64,
                    count.to_string(),
                    palette[i % palette.len()],
                )
            })
            .collect();
        let tool_rows_body: AnyElement = if tool_rows.is_empty() {
            empty_state("NO TOOL CALLS YET", "Tool usage shows up after a run.", p.muted).into_any_element()
        } else {
            hbar_rows(tool_rows).into_any_element()
        };

        scroll = scroll.child(
            div()
                .flex()
                .gap_3()
                .w_full()
                .flex_none()
                .child(
                    div().flex_1().min_w_0().child(card(
                        "CONTEXT GROWTH",
                        &format!(
                            "{} · {}",
                            one_line(&s.context_curve_title, 44),
                            profiles
                                .get(s.context_curve_account)
                                .map(|pr| pr.name.clone())
                                .unwrap_or_default()
                        ),
                        p.pink,
                        ctx_body,
                    )),
                )
                .child(
                    div().w(px(430.)).flex_none().child(card(
                        "TOOL BREAKDOWN",
                        "total calls per tool",
                        p.cyan,
                        tool_rows_body,
                    )),
                ),
        );

        // Compact daily activity strip (one small chart, not three).
        let tools_day: Vec<f64> = s.days.iter().map(|d| d.tool_calls as f64).collect();
        scroll = scroll.child(
            div().w_full().flex_none().child(card(
                "TOOL CALLS PER DAY",
                "bar height = tool calls",
                p.violet,
                vbar_chart(tools_day, days_labels, p.violet, 84., 5.).into_any_element(),
            )),
        );

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .px(px(OUTER_PAD + 4.))
            .pt(px(14.))
            .child(page_header(
                "STATS",
                "tokens, tools, sessions and context for every account and the Freebuff desktop app",
                p.cyan,
                Some(header_right.into_any_element()),
            ))
            .child(kpis)
            .child(div().h(px(12.)).flex_none())
            .child(scroll)
            .into_any_element()
    }
}
