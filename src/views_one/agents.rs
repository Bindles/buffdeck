//! ONE AGENTS view (P4): every worker BuffDeck knows about, every tick, from
//! the `agents.json` state file: counts top line, rows grouped by PC in desk
//! order, one small finished-today chart, unknown sources named, and a click
//! on a row opens its detail (state file, last line, job or file it runs).
//!
//! The final layout, hierarchy and any new chart shape are left for Astra;
//! this view keeps the ONE style tokens and the current look.

use super::style::{BODY, CONTROL, LG, MD, MONO, SECTION, SM, SMALL, TITLE, XL, XS, pal};
use super::{help_line, pill, unix_card, unix_header};
use crate::agent_view::{AgentRow, AgentView, CHART_HOURS, DESK_PCS, plain_line, summary_line};
use crate::app::AppView;
use crate::theme::{hx, hxa};
use crate::widgets::{FONT_MONO, section_label};
use gpui_kit::*;

/// Pill colour per agent state from the shared palette tokens.
pub fn state_color(state: &str) -> u32 {
    let p = pal();
    match state {
        "working" => p.accent,
        "waiting" => p.warn,
        "blocked" | "failed" => p.bad,
        "done" => p.ok,
        _ => p.dim,
    }
}

/// Rows grouped by PC in desk order: ASUS, AW, Legion, then any other PC in
/// the order it shows up.
/// Order of the states inside one PC group: what is up now comes first, then
/// what is stuck, then the quiet rows, and finished work last.
fn state_rank(state: &str) -> u8 {
    match state {
        "working" => 0,
        "blocked" => 1,
        "waiting" => 2,
        "unknown" => 3,
        "failed" => 4,
        "done" => 5,
        _ => 6,
    }
}

pub fn grouped(view: &AgentView) -> Vec<(String, Vec<AgentRow>)> {
    let mut pcs: Vec<String> = Vec::new();
    for d in DESK_PCS {
        if view.agents.iter().any(|r| r.pc == d) {
            pcs.push(d.to_string());
        }
    }
    for r in &view.agents {
        if !pcs.iter().any(|p| p == &r.pc) {
            pcs.push(r.pc.clone());
        }
    }
    pcs.into_iter()
        .map(|pc| {
            let mut rows: Vec<AgentRow> =
                view.agents.iter().filter(|r| r.pc == pc).cloned().collect();
            // Stable: working rows (a side agent that is up, a lane that runs)
            // sit at the top of the group, done rows at the bottom.
            rows.sort_by_key(|r| state_rank(&r.state));
            (pc, rows)
        })
        .collect()
}

/// Plain line about the sources that could not be read this tick.
pub fn unknown_line(view: &AgentView) -> String {
    if view.unknown_sources.is_empty() {
        "All sources read this tick.".to_string()
    } else {
        format!(
            "Unknown sources: {} · their rows read unknown, never zero.",
            view.unknown_sources.join(", ")
        )
    }
}

/// The calm empty line of the agent view, when there are no rows at all.
pub fn empty_line(view: &AgentView) -> Option<&'static str> {
    view.agents.is_empty().then_some("No agents yet.")
}

/// Stable element id for one row.
pub fn row_element_id(row: &AgentRow) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect()
    };
    format!(
        "{}-{}-{}",
        clean(&row.kind),
        clean(&row.pc),
        clean(&row.name)
    )
}

/// Heights in px for the 24 finished-today bars (0 = no bar that hour).
pub fn agent_chart_bars(chart: &[u32; CHART_HOURS]) -> [f32; CHART_HOURS] {
    const MAX_PX: f32 = 40.;
    let mut out = [0.0f32; CHART_HOURS];
    let max = chart.iter().copied().max().unwrap_or(0);
    if max == 0 {
        return out;
    }
    for (i, &n) in chart.iter().enumerate() {
        if n > 0 {
            out[i] = ((n as f32 / max as f32) * MAX_PX).max(3.);
        }
    }
    out
}

/// `chat · turn: working` meta line under one row.
#[allow(dead_code)]
pub fn meta_line(row: &AgentRow) -> String {
    format!("{} · {}", row.kind, row.detail)
}

impl AppView {
    /// Select one AGENTS row to show its detail card.
    pub fn select_agent_row(&mut self, key: String, cx: &mut Context<Self>) {
        self.agents_selected = Some(key);
        cx.notify();
    }

    /// AGENTS: counts top line, blocked list, chart, rows by PC, detail card.
    pub fn render_one_agents(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let now_ms = crate::util::now_ms();
        let view = crate::agent_view::state_or_scan(&crate::buffy_ctl::loop_dir(), now_ms);

        let head_right = div()
            .font_family(FONT_MONO)
            .text_size(px(MONO))
            .text_color(hx(p.dim))
            .child("buffdeck-msg ctl agents list")
            .into_any_element();

        // Top: counts in plain words, unknown sources, blocked list; chart right.
        let mut left = div().flex().flex_col().gap(px(SM)).flex_1().min_w(px(260.));
        left = left.child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::BOLD)
                .text_size(px(TITLE))
                .text_color(hx(p.text))
                .whitespace_normal()
                .child(summary_line(&view)),
        );
        left = left.child(help_line(&unknown_line(&view)));
        let blocked = view.blocked_list();
        left = left.child(section_label(
            format!("BLOCKED OR FAILED · {}", blocked.len()),
            p.dim,
        ));
        if blocked.is_empty() {
            left = left.child(help_line("Nothing blocked or failed."));
        } else {
            for line in blocked.iter().take(6) {
                left = left.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(XS))
                        .w_full()
                        .child(
                            div()
                                .w(px(6.))
                                .h(px(6.))
                                .mt(px(6.))
                                .flex_none()
                                .rounded(px(999.))
                                .bg(hx(p.bad)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(SMALL))
                                .text_color(hx(p.warn))
                                .whitespace_normal()
                                .child(line.clone()),
                        ),
                );
            }
            if blocked.len() > 6 {
                left = left.child(help_line(&format!(
                    "+{} more · buffdeck-msg ctl agents list",
                    blocked.len() - 6
                )));
            }
        }

        let chart = &view.chart;
        let total: u32 = chart.iter().sum();
        let mut chart_col = div().flex().flex_col().gap(px(XS)).w(px(280.)).flex_none();
        chart_col = chart_col.child(section_label("DONE TODAY", p.dim));
        chart_col = chart_col.child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::BOLD)
                .text_size(px(BODY))
                .text_color(hx(p.ok))
                .child(format!("{} done today", total)),
        );
        let heights = agent_chart_bars(chart);
        let bars = (0..CHART_HOURS).map(|h| {
            let bar_h = heights[h];
            let color = if bar_h > 0.0 { p.accent } else { p.border };
            div().flex_1().h(px(42.)).flex().items_end().child(
                div()
                    .w_full()
                    .h(px(if bar_h > 0.0 { bar_h } else { 2. }))
                    .rounded(px(2.))
                    .bg(hx(color)),
            )
        });
        chart_col = chart_col
            .child(
                div()
                    .id("one-agents-chart")
                    .flex()
                    .items_end()
                    .gap(px(2.))
                    .h(px(42.))
                    .w_full()
                    .children(bars),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .w_full()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.dim))
                    .child("00")
                    .child("06")
                    .child("12")
                    .child("18")
                    .child("23"),
            );
        let hours: Vec<String> = chart
            .iter()
            .enumerate()
            .filter(|&(_, &n)| n > 0)
            .map(|(h, n)| format!("{:02}:00 {}", h, n))
            .collect();
        if hours.is_empty() {
            chart_col = chart_col.child(help_line("No completions yet today."));
        } else {
            chart_col = chart_col.child(help_line(&format!("Finished at: {}", hours.join(" · "))));
        }

        let summary = div()
            .flex()
            .items_start()
            .gap(px(LG))
            .w_full()
            .flex_wrap()
            .child(left)
            .child(chart_col)
            .into_any_element();

        // Rows grouped by PC in desk order.
        let selected = self.agents_selected.clone();
        let mut rows_body = div().flex().flex_col().gap(px(SM)).w_full();
        if let Some(line) = empty_line(&view) {
            rows_body = rows_body.child(help_line(line));
        }
        for (pc, rows) in grouped(&view) {
            rows_body = rows_body.child(section_label(
                format!("{} · {}", pc.to_uppercase(), rows.len()),
                p.accent,
            ));
            for r in &rows {
                let key = crate::agent_view::row_key(r);
                let color = state_color(&r.state);
                let is_sel = selected.as_deref() == Some(key.as_str());
                let click_key = key.clone();
                let age = crate::agent_view::age_text(r, now_ms);
                rows_body = rows_body.child(
                    div()
                        .id(format!("one-agent-row-{}", row_element_id(r)))
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .px(px(MD))
                        .py(px(SM))
                        .rounded(px(CONTROL))
                        .bg(if is_sel {
                            hxa(p.accent, 0.14)
                        } else {
                            hx(p.inset)
                        })
                        .border_1()
                        .border_color(if is_sel {
                            hxa(p.accent, 0.7)
                        } else {
                            hxa(color, 0.28)
                        })
                        .cursor_pointer()
                        .hover(move |s| s.bg(hx(p.hover)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_agent_row(click_key.clone(), cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SM))
                                .w_full()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family(FONT_MONO)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(SMALL))
                                        .text_color(hx(p.text))
                                        .whitespace_nowrap()
                                        .truncate()
                                        .child(r.name.clone()),
                                )
                                .child(pill(r.pill(), color, 0.12, color))
                                .child(
                                    div()
                                        .flex_none()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .text_color(hx(p.dim))
                                        .child(age),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(MONO))
                                .text_color(hx(p.secondary))
                                .whitespace_nowrap()
                                .truncate()
                                .child(plain_line(r)),
                        ),
                );
            }
        }

        let mut page = div()
            .id("one-agents-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(MD))
            .px(px(LG))
            .pt(px(MD))
            .pb(px(XL))
            .child(unix_header(
                "AGENTS",
                &format!(
                    "every worker BuffDeck knows about · real sources only · updated {}",
                    view.at_clock()
                ),
                p.accent,
                Some(head_right),
            ))
            .child(unix_card(
                "Agent view",
                "counts, blocked, chart and unknown sources from agents.json",
                p.accent,
                summary,
            ))
            .child(unix_card(
                "Agents",
                "grouped by PC · click a row for its detail",
                p.accent,
                rows_body.into_any_element(),
            ));

        // Detail of the selected row: state file, last line, job or file.
        let selected_row = selected.as_ref().and_then(|sel| {
            view.agents
                .iter()
                .find(|r| &crate::agent_view::row_key(r) == sel)
                .cloned()
        });
        if let Some(row) = selected_row {
            let d = crate::agent_view::detail_for(&row, now_ms);
            let color = state_color(&row.state);
            let field = |label: &str, value: &str, c: u32| -> Div {
                div()
                    .flex()
                    .items_start()
                    .gap(px(SM))
                    .w_full()
                    .min_w_0()
                    .child(
                        div()
                            .w(px(96.))
                            .flex_none()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.dim))
                            .child(label.to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(SMALL))
                            .text_color(hx(c))
                            .whitespace_normal()
                            .child(value.to_string()),
                    )
            };
            let body = div()
                .flex()
                .flex_col()
                .gap(px(XS))
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SM))
                        .w_full()
                        .min_w_0()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(SECTION))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .child(row.name.clone()),
                        )
                        .child(pill(row.pill(), color, 0.12, color))
                        .child(
                            div()
                                .flex_none()
                                .font_family(FONT_MONO)
                                .text_size(px(SMALL))
                                .text_color(hx(p.dim))
                                .child(format!(
                                    "{} · {} · age {}",
                                    row.kind,
                                    row.pc,
                                    crate::agent_view::age_text(&row, now_ms)
                                )),
                        ),
                )
                .child(field("DETAIL", &row.detail, p.text))
                .child(field("SINCE", &row.since, p.secondary))
                .child(field("STATE FILE", &d.state_file, p.secondary))
                .child(field("LAST LINE", &d.last_line, p.secondary))
                .child(field("JOB OR FILE", &d.job_or_file, p.secondary));
            page = page.child(unix_card(
                "Agent detail",
                "state file · last line · job or file it runs",
                p.highlight,
                body.into_any_element(),
            ));
        }

        page.child(help_line(
            "Click a row to see its state file, last line and job or file. From a shell: `buffdeck-msg ctl agents list`, `agents json`, `agents refresh`; open this screen with `buffdeck-msg ctl \"show agents\"`. Unknown sources stay unknown, never zero.",
        ))
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        agent_chart_bars, empty_line, grouped, meta_line, row_element_id, state_color, unknown_line,
    };
    use crate::agent_view::{AgentCounts, AgentRow, AgentView, CHART_HOURS};

    fn row(name: &str, kind: &str, pc: &str, state: &str, detail: &str) -> AgentRow {
        AgentRow {
            name: name.into(),
            kind: kind.into(),
            pc: pc.into(),
            state: state.into(),
            since: "17:26".into(),
            detail: detail.into(),
            job: String::new(),
            project: "unknown".into(),
        }
    }

    fn view(rows: Vec<AgentRow>) -> AgentView {
        AgentView {
            at: "2026-12-25T18:10:00-05:00".into(),
            counts: AgentCounts::default(),
            agents: rows,
            chart: [0u32; CHART_HOURS],
            unknown_sources: Vec::new(),
        }
    }

    #[test]
    fn rows_group_by_pc_in_desk_order() {
        let v = view(vec![
            row("legion-1", "worker", "Legion", "unknown", "no file yet"),
            row("j-21", "lane", "ASUS", "working", "Fix login"),
            row("chicken", "worker", "AW", "waiting", "idle"),
            row("j-22", "lane", "ASUS", "done", "last run done"),
            row("other", "worker", "Pi", "unknown", "-"),
        ]);
        let g = grouped(&v);
        let pcs: Vec<&str> = g.iter().map(|(pc, _)| pc.as_str()).collect();
        assert_eq!(pcs, ["ASUS", "AW", "Legion", "Pi"]);
        assert_eq!(g[0].1.len(), 2);
        // Working rows come before done rows inside a PC group.
        assert_eq!(g[0].1[0].name, "j-21");
        assert_eq!(g[0].1[1].name, "j-22");
        assert_eq!(g[1].1[0].pc, "AW");
        assert_eq!(g[3].1[0].pc, "Pi");
        // Empty view: no groups and the calm empty line.
        let empty = view(Vec::new());
        assert!(grouped(&empty).is_empty());
        assert_eq!(empty_line(&empty), Some("No agents yet."));
        assert_eq!(empty_line(&v), None);
    }

    #[test]
    fn working_rows_come_first_inside_a_pc_group() {
        let v = view(vec![
            row("done-chat", "chat", "ASUS", "done", "finished"),
            row("Copilot", "cli", "ASUS", "blocked", "not signed in"),
            row(
                "kilo-1",
                "cli",
                "ASUS",
                "working",
                "side agent on Kilo · Reply pong",
            ),
            row("waiting-chat", "chat", "ASUS", "waiting", "idle"),
            row("gone", "cli", "ASUS", "failed", "exit 2"),
            row("Kiro", "cli", "ASUS", "unknown", "not listed"),
        ]);
        let g = grouped(&v);
        let names: Vec<&str> = g[0].1.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "kilo-1",
                "Copilot",
                "waiting-chat",
                "Kiro",
                "gone",
                "done-chat"
            ]
        );
    }

    #[test]
    fn unknown_sources_are_named_on_screen() {
        let mut v = view(vec![row("Kiro", "cli", "ASUS", "unknown", "not listed")]);
        assert_eq!(unknown_line(&v), "All sources read this tick.");
        v.unknown_sources = vec!["services/state.md".into(), "workers/".into()];
        let line = unknown_line(&v);
        assert!(line.contains("services/state.md"), "{line}");
        assert!(line.contains("workers/"), "{line}");
        assert!(line.contains("never zero"), "{line}");
    }

    #[test]
    fn chart_bars_scale_today_completions() {
        let mut chart = [0u32; CHART_HOURS];
        assert_eq!(agent_chart_bars(&chart), [0.0f32; CHART_HOURS]);
        chart[9] = 1;
        chart[17] = 4;
        let bars = agent_chart_bars(&chart);
        assert_eq!(bars[17], 40.0);
        assert_eq!(bars[9], 10.0);
        assert_eq!(bars[0], 0.0);
        assert_eq!(bars.iter().filter(|b| **b > 0.0).count(), 2);
    }

    #[test]
    fn row_ids_meta_and_state_colors_are_plain() {
        let r = row("BuffDeck P2", "chat", "ASUS", "working", "turn: working");
        assert_eq!(row_element_id(&r), "chat-asus-buffdeck_p2");
        assert_eq!(meta_line(&r), "chat · turn: working");
        assert_eq!(r.pill(), "WORKING");
        let p = super::pal();
        assert_eq!(state_color("working"), p.accent);
        assert_eq!(state_color("waiting"), p.warn);
        assert_eq!(state_color("blocked"), p.bad);
        assert_eq!(state_color("failed"), p.bad);
        assert_eq!(state_color("done"), p.ok);
        assert_eq!(state_color("unknown"), p.dim);
        assert_eq!(state_color("other"), p.dim);
    }
}
