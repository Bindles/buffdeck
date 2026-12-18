use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::charts::{Slice, area_chart, donut_card_body, hbar_rows, vbar_chart};
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, SECTION_GAP, card, page_header};
use crate::widgets::*;

impl AppView {
    pub fn render_stats(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        // The scan worker always builds 14 days of charts. For another range,
        // rebuild from the current chats when the range or the chat list changes.
        if self.stats_days != 14
            && self.stats_ui.synced != Some((self.scan_chats_rev, self.stats_days))
        {
            self.stats = std::sync::Arc::new(crate::stats::compute_stats(
                &self.chats,
                self.stats_days.clamp(1, 90) as usize,
            ));
            self.stats_ui.synced = Some((self.scan_chats_rev, self.stats_days));
        }
        let days = self.stats_days.clamp(7, 30);
        let s = self.stats.clone();
        let profiles = self.profiles.clone();

        let desktop_n = self.chats.iter().filter(|c| c.is_desktop()).count();
        let mut range_row = div()
            .flex()
            .items_center()
            .gap_1()
            .p(px(2.))
            .rounded(px(999.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hx(p.border));
        for d in [7u32, 14, 30] {
            let active = days == d;
            range_row = range_row.child(
                div()
                    .id(format!("stats-range-{}", d))
                    .h(px(22.))
                    .px(px(11.))
                    .rounded(px(999.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .when(active, |el| {
                        el.bg(linear_gradient(
                            135.,
                            linear_color_stop(hsa(p.cyan, 0.32), 0.),
                            linear_color_stop(hsa(p.violet, 0.28), 1.),
                        ))
                        .border_1()
                        .border_color(hxa(p.cyan, 0.7))
                    })
                    .when(!active, |el| el.hover(|s| s.bg(hxa(p.cyan, 0.10))))
                    .on_click(_cx.listener(move |this, _, _, cx| {
                        if this.stats_days != d {
                            this.stats_days = d;
                            this.stats = std::sync::Arc::new(crate::stats::compute_stats(
                                &this.chats,
                                d as usize,
                            ));
                            this.stats_ui.synced = Some((this.scan_chats_rev, d));
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.))
                            .text_color(hx(if active { p.text } else { p.muted }))
                            .whitespace_nowrap()
                            .child(format!("{}D", d)),
                    ),
            );
        }
        let header_right = div()
            .flex()
            .items_center()
            .gap_2()
            .when(self.scanning && self.chats.is_empty(), |el| {
                el.child(pill("SCANNING…", p.amber, 0.1, p.amber))
            })
            .when(desktop_n > 0, |el| {
                el.child(pill(format!("{} DESKTOP", desktop_n), p.blue, 0.1, p.blue))
            })
            .child(range_row)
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

        // Today digest: today's chats plus the message log for the same local day.
        let now = now_ms();
        let today = local_today_key();
        let (pending_rows, dropped_rows) = self.control.message_rows();
        let log_rows = self.control.log_rows();
        let answered_at: Vec<i64> = log_rows.iter().map(|r| now - r.age_ms).collect();
        let dropped_at: Vec<i64> = dropped_rows.iter().map(|r| now - r.age_ms).collect();
        let (answered_today, waiting_n, dropped_today) = crate::stats::digest_message_counts(
            &answered_at,
            &dropped_at,
            pending_rows.len(),
            &today,
        );
        let digest_input = crate::stats::today_digest_input(
            self.chats.as_slice(),
            |slot| stat_account_name(&profiles, slot),
            answered_today,
            waiting_n,
            dropped_today,
        );
        let digest = crate::digest::compute(&digest_input);
        let digest_md = crate::digest::markdown(&digest);

        let digest_cell = |label: &'static str, value: String, color: u32| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .min_w(px(132.))
                .flex_1()
                .p(px(10.))
                .rounded(px(11.))
                .bg(linear_gradient(
                    160.,
                    linear_color_stop(hsa(color, 0.13), 0.),
                    linear_color_stop(hsa(p.card, 0.0), 1.),
                ))
                .border_1()
                .border_color(hxa(color, 0.22))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(dot(color, false))
                        .child(section_label(label, p.muted)),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(13.))
                        .text_color(hx(p.text))
                        .truncate()
                        .child(value),
                )
        };
        let copy_md = digest_md.clone();
        let copy_btn = button_base("stats-copy-digest", "COPY DIGEST", p.cyan, false).on_click(
            _cx.listener(move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy_md.clone()));
                this.toast("Copied the today digest.", pal().cyan);
                cx.notify();
            }),
        );
        let digest_card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap_4()
                    .w_full()
                    .child(digest_cell(
                        "SESSIONS",
                        digest.sessions.to_string(),
                        p.lime,
                    ))
                    .child(digest_cell(
                        "PROMPT TOKENS",
                        format!("{} (estimate)", fmt_k(digest.prompt_tokens)),
                        p.cyan,
                    ))
                    .child(digest_cell(
                        "TOOL CALLS",
                        digest.tool_calls.to_string(),
                        p.violet,
                    ))
                    .child(digest_cell(
                        "TOP PROJECT",
                        one_line(&digest.top_project, 28),
                        p.amber,
                    ))
                    .child(digest_cell(
                        "BUSIEST ACCOUNT",
                        one_line(&digest.busiest_account, 24),
                        p.pink,
                    ))
                    .child(digest_cell(
                        "MESSAGES",
                        format!(
                            "{} answered · {} waiting · {} dropped",
                            digest.answered, digest.waiting, digest.dropped
                        ),
                        p.blue,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(copy_btn)
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.faint))
                            .whitespace_normal()
                            .child(format!(
                                "Local day {} · answered and dropped count today; waiting counts all pending messages.",
                                today
                            )),
                    ),
            )
            .into_any_element();

        // Budget bars when a daily token, per-account, or monthly credit limit is set.
        let budgets = self.settings.budgets.clone();
        let today_by_slot = crate::stats::today_tokens_by_slot(self.chats.as_slice());
        let month_key: String = today.chars().take(7).collect();
        let month_used = crate::stats::month_credits(self.chats.as_slice(), &month_key);
        let mut budget_strip = div().flex().flex_col().gap_2().w_full().flex_none();
        let mut any_budget = false;
        if let Some(limit) = budgets.daily_tokens.filter(|l| *l > 0) {
            any_budget = true;
            let st = crate::budgets::status(s.today_tokens as f64, limit as f64);
            let color = if st.percent >= 100.0 {
                p.rose
            } else if st.percent >= 80.0 {
                p.amber
            } else {
                p.lime
            };
            budget_strip = budget_strip.child(budget_bar(
                "DAILY TOKEN BUDGET · ESTIMATE",
                &crate::budgets::percent_text(&st),
                st.percent as f32 / 100.0,
                color,
            ));
        }
        if let Some(limit) = budgets
            .monthly_credits
            .filter(|l| crate::budgets::has_limit(*l))
        {
            any_budget = true;
            let st = crate::budgets::status(month_used, limit);
            let color = if st.percent >= 100.0 {
                p.rose
            } else if st.percent >= 80.0 {
                p.amber
            } else {
                p.lime
            };
            budget_strip = budget_strip.child(budget_bar(
                "MONTHLY CREDITS BUDGET · ESTIMATE",
                &format!("{} · {}", crate::budgets::percent_text(&st), month_key),
                st.percent as f32 / 100.0,
                color,
            ));
        }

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

        scroll = scroll.child(card(
            "TODAY DIGEST",
            &format!("local day {} · {}-day window", today, days),
            p.lime,
            digest_card,
        ));

        let palette = [p.cyan, p.violet, p.lime, p.pink, p.amber, p.blue, p.rose];

        // Row 1: tokens per day + tools donut.
        let days_vals: Vec<f64> = s.days.iter().map(|d| d.tokens as f64).collect();
        let days_labels: Vec<String> = s.days.iter().map(|d| d.label.clone()).collect();
        // Credits per day when any were spent in the window (the credits trend line).
        let credit_pairs: Vec<(String, f64)> =
            s.days.iter().map(|d| (d.key.clone(), d.credits)).collect();
        let credit_trend = crate::digest::credits_trend(&credit_pairs);
        let credit_total: f64 = credit_trend.iter().map(|(_, v)| v).sum();
        let has_credits = credit_total > 0.0;
        let tokens_chart =
            area_chart(days_vals, days_labels.clone(), p.cyan, 150., true).into_any_element();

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
                .child(div().flex_1().min_w_0().child(card(
                    "TOKENS PER DAY",
                    &format!("prompt tokens over the last {} days · estimate", days),
                    p.cyan,
                    {
                        let mut body = div().flex().flex_col().gap_2().w_full().child(tokens_chart);
                        if has_credits {
                            let vals: Vec<f64> = credit_trend.iter().map(|(_, v)| *v).collect();
                            body = body
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .text_color(hx(p.muted))
                                        .child("CREDITS PER DAY · estimate")
                                        .child(format!("· {:.2} total", credit_total)),
                                )
                                .child(
                                    area_chart(vals, vec![], p.amber, 70., true).into_any_element(),
                                );
                        }
                        body.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .child(format!(
                                    "today {} tokens · {} messages",
                                    fmt_k(s.today_tokens),
                                    s.today_messages
                                ))
                                .child(format!("· peak {}", fmt_k(s.peak_day_tokens))),
                        )
                        .into_any_element()
                    },
                )))
                .child(
                    div()
                        .w(relative(0.36))
                        .min_w(px(250.))
                        .max_w(px(430.))
                        .flex_none()
                        .child(card(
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
            empty_state(
                "NO ACCOUNT DATA",
                "Start a chat in any account to see its tokens and tools here.",
                p.muted,
            )
            .into_any_element()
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
                let row = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(10.))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(hsa(accent, 0.12), 0.),
                        linear_color_stop(hsa(p.bg_deep, 0.0), 1.),
                    ))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(dot(accent, true))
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
                            .child(if is_desktop {
                                "—".to_string()
                            } else {
                                fmt_k(tokens)
                            }),
                    );
                let mut entry = div().flex().flex_col().gap_1().w_full().child(row);
                if !is_desktop && let Some(limit) = budgets.daily_limit(slot).filter(|l| *l > 0) {
                    let used = today_by_slot.get(slot).copied().unwrap_or(0);
                    let st = crate::budgets::status(used as f64, limit as f64);
                    let color = if st.percent >= 100.0 {
                        p.rose
                    } else if st.percent >= 80.0 {
                        p.amber
                    } else {
                        p.lime
                    };
                    entry = entry.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .px(px(10.))
                            .child(div().flex_1().child(progress(
                                st.percent as f32 / 100.0,
                                color,
                                4.,
                            )))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(color))
                                    .whitespace_nowrap()
                                    .child(format!(
                                        "daily budget {} · estimate",
                                        crate::budgets::percent_text(&st)
                                    )),
                            ),
                    );
                }
                col = col.child(entry);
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
            empty_state(
                "NO PROJECTS YET",
                "Run a prompt in a project folder.",
                p.muted,
            )
            .into_any_element()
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
                    div()
                        .w(relative(0.36))
                        .min_w(px(250.))
                        .max_w(px(430.))
                        .flex_none()
                        .child(card(
                            "ACCOUNT SPLIT",
                            "prompt tokens per account",
                            p.cyan,
                            accounts_body,
                        )),
                )
                .child(div().flex_1().min_w_0().child(card(
                    "PROJECTS BY TOKENS",
                    "where the work happens",
                    p.lime,
                    projects_body,
                ))),
        );

        // Today's usage by account: shows which account has the most free usage
        // (Brain AUTO picks the signed-in account with the lowest tokens today).
        let today_rows: Vec<(String, f64, String, u32)> = (0..crate::config::MAX_PROFILES)
            .filter_map(|slot| {
                let tokens = today_by_slot.get(slot).copied().unwrap_or(0);
                let logged = profiles.get(slot).is_some_and(|pr| pr.logged_in);
                // Show signed-in accounts even with 0 tokens: they are the
                // lowest-usage candidates Brain AUTO can pick.
                if tokens == 0 && !logged {
                    return None;
                }
                let name = profiles
                    .get(slot)
                    .map(|pr| pr.name.clone())
                    .unwrap_or_else(|| format!("Account {}", slot + 1));
                Some((
                    format!("a{} {}", slot + 1, crate::util::one_line(&name, 22)),
                    tokens as f64,
                    fmt_k(tokens),
                    accent_for_slot(slot),
                ))
            })
            .collect();
        let today_body: AnyElement = if today_rows.is_empty() {
            empty_state(
                "NO TOKENS USED TODAY",
                "Daily usage per account appears here; Brain AUTO picks the lowest.",
                p.muted,
            )
            .into_any_element()
        } else {
            hbar_rows(today_rows).into_any_element()
        };
        scroll = scroll.child(card(
            "TODAY BY ACCOUNT",
            "prompt tokens used today · Brain AUTO picks the signed-in account with the lowest",
            p.amber,
            today_body,
        ));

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
                        .text_size(px(10.))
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
            empty_state(
                "NO TOOL CALLS YET",
                "Tool usage shows up after a run.",
                p.muted,
            )
            .into_any_element()
        } else {
            hbar_rows(tool_rows).into_any_element()
        };

        scroll = scroll.child(
            div()
                .flex()
                .gap_3()
                .w_full()
                .flex_none()
                .child(div().flex_1().min_w_0().child(card(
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
                )))
                .child(
                    div()
                        .w(relative(0.36))
                        .min_w(px(250.))
                        .max_w(px(430.))
                        .flex_none()
                        .child(card(
                            "TOOL BREAKDOWN",
                            "total calls per tool",
                            p.cyan,
                            tool_rows_body,
                        )),
                ),
        );

        // Compact daily activity strip (one small chart, not three).
        let tools_day: Vec<f64> = s.days.iter().map(|d| d.tool_calls as f64).collect();
        scroll = scroll.child(div().w_full().flex_none().child(card(
            "TOOL CALLS PER DAY",
            "bar height = tool calls",
            p.violet,
            vbar_chart(tools_day, days_labels, p.violet, 84., 5.).into_any_element(),
        )));

        let compact = f32::from(window.viewport_size().width) < 780.0;
        let mut header_right = Some(header_right);
        let mut root = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .child(page_header(
                "STATS",
                "tokens, tools, sessions and context for every account and the Freebuff desktop app",
                p.cyan,
                if compact {
                    None
                } else {
                    header_right.take().map(|r| r.into_any_element())
                },
            ));
        if let Some(r) = header_right {
            root = root.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pt(px(8.))
                    .child(r),
            );
        }
        root = root.child(kpis);
        if any_budget {
            root = root
                .child(div().h(px(SECTION_GAP)).flex_none())
                .child(budget_strip);
        }
        root.child(div().h(px(12.)).flex_none())
            .child(scroll)
            .into_any_element()
    }
}

fn stat_account_name(profiles: &[crate::config::Profile], slot: usize) -> String {
    if slot >= crate::config::MAX_PROFILES {
        crate::desktop::DISPLAY_NAME.to_string()
    } else {
        profiles
            .get(slot)
            .map(|pr| pr.name.clone())
            .unwrap_or_else(|| format!("Account {}", slot + 1))
    }
}

/// One labelled budget progress row (estimate).
fn budget_bar(label: &str, text: &str, frac: f32, color: u32) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .px(px(12.))
        .py(px(9.))
        .rounded(px(11.))
        .bg(linear_gradient(
            120.,
            linear_color_stop(hsa(color, 0.10), 0.),
            linear_color_stop(hsa(p.card, 0.0), 1.),
        ))
        .border_1()
        .border_color(hxa(color, 0.28))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(section_label(label, p.muted))
                .child(div().flex_1())
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(color))
                        .whitespace_nowrap()
                        .child(text.to_string()),
                ),
        )
        .child(progress(frac, color, 5.))
}

/// Stats range and digest state (item 21).
#[derive(Default)]
pub struct StatsUi {
    /// `(chats revision, days)` of the last stats rebuild for a non-14-day range.
    pub synced: Option<(u64, u32)>,
}
