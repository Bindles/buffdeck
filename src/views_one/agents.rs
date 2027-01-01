//! ONE AGENTS reads agents.json. The summary and the roster describe the
//! same snapshot. Selecting an agent expands its full detail in place.

use super::style::{
    BODY, CONTROL, HEADING, LG, LINE, MD, MONO, SECTION, SM, SMALL, TITLE, XL, XS, pal,
};
use super::{help_line, one_btn, page_header, pill, section_card};
use crate::agent_view::{AgentRow, AgentView, DESK_PCS};
use crate::app::AppView;
use crate::theme::{hx, hxa};
use crate::widgets::{FONT_MONO, FONT_UI};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Pill colour per agent state from the shared palette tokens.
pub fn state_color(state: &str) -> u32 {
    let p = pal();
    match state {
        "working" => p.ok,
        "waiting" => p.highlight,
        "blocked" | "failed" => p.bad,
        "done" => p.accent,
        _ => p.dim,
    }
}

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

/// PC groups in desk order, borrowing rows to avoid copying long chat histories.
pub fn grouped(view: &AgentView) -> Vec<(String, Vec<&AgentRow>)> {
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
            let mut rows: Vec<&AgentRow> = view.agents.iter().filter(|r| r.pc == pc).collect();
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
        "All sources reported.".to_string()
    } else {
        let names = view
            .unknown_sources
            .iter()
            .map(|s| match s.as_str() {
                "workers/" => "workers",
                "services/state.md" => "service status",
                "jobs/ledger.md" => "job history",
                "answers/" => "answers",
                "notices.md" => "notices",
                "pcs/" => "PC reports",
                other => other,
            })
            .collect::<Vec<_>>();
        format!("Unknown sources · {}", names.join(", "))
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

/// All-unknown placeholders are not observations of zero activity. With a
/// partial feed the totals still describe just the reported rows.
fn has_reports(view: &AgentView) -> bool {
    view.agents.iter().any(|r| r.state != "unknown")
}

fn readable(value: &str) -> &str {
    match value.trim() {
        "" | "-" => "Unknown",
        _ => value,
    }
}

/// Condense repeated sign-in facts in the summary. Detail keeps the full line.
fn brief(detail: &str) -> String {
    detail
        .replace(
            "not signed in · signed in no · needs sign-in",
            "Sign in needed",
        )
        .replace(
            "not signed in · sign-in expired · needs sign-in",
            "Sign-in expired",
        )
        .replace("signed in yes", "signed in")
        .replace(
            "services/state.md not found in the flock home",
            "Service status unavailable",
        )
        .replace("not listed in services/state.md", "No service report")
}

/// One short description for the table. Never shorten the underlying row key.
pub fn meta_line(row: &AgentRow) -> String {
    let detail = readable(&row.detail);
    if row.kind == "cli" {
        format!("Local tool · {}", brief(detail))
    } else {
        format!(
            "{} · {}",
            super::state_label(readable(&row.kind)),
            detail.strip_prefix("turn: ").unwrap_or(detail)
        )
    }
}

fn summary(view: &AgentView, compact: bool, narrow: bool) -> Div {
    let p = pal();
    let known = has_reports(view);
    let [working, waiting, blocked, done] = crate::dashboard::counts(view);
    let mut left = div()
        .flex()
        .flex_col()
        .gap(px(SM))
        .min_w_0()
        .when(compact, |d| d.w_full())
        .when(!compact, |d| d.flex_1());
    if known {
        let metrics = [
            (working, "Working", p.ok),
            (waiting, "Waiting", p.highlight),
            (blocked, "Blocked", p.bad),
            (done, "Done today", p.accent),
        ];
        left = left.child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(SM))
                .w_full()
                .children(metrics.map(|(n, label, color)| {
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(84.))
                        .p(px(SM))
                        .rounded(px(CONTROL))
                        .bg(hxa(color, 0.065))
                        .when(narrow, |d| d.flex_basis(relative(0.42)))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(if n.is_some() { TITLE } else { BODY }))
                                .line_height(px(HEADING))
                                .text_color(hx(if n.unwrap_or_default() == 0 {
                                    p.dim
                                } else {
                                    color
                                }))
                                .child(
                                    n.map(|v| v.to_string()).unwrap_or_else(|| "Unknown".into()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(BODY))
                                .text_color(hx(p.secondary))
                                .child(label),
                        )
                })),
        );
    } else {
        left = left.child(help_line("Activity unknown."));
    }
    if !view.unknown_sources.is_empty() {
        left = left.child(
            div()
                .text_size(px(SMALL))
                .text_color(hx(p.dim))
                .whitespace_normal()
                .child(unknown_line(view)),
        );
    }
    let blocked = view.blocked_list();
    if !blocked.is_empty() {
        left = left.child(
            div()
                .w_full()
                .border_t_1()
                .border_color(hx(p.border))
                .pt(px(SM))
                .text_color(hx(p.bad))
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{} blocked", blocked.len())),
        );
        for line in blocked.iter().take(6) {
            let reason = if let Some((name, rest)) = line.rsplit_once(" (cli · ")
                && let Some((pc, reason)) = rest.split_once("): ")
            {
                format!("{name} · {pc} · {}", brief(reason))
            } else {
                line.clone()
            };
            left = left.child(
                div()
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child(reason),
            );
        }
        if blocked.len() > 6 {
            left = left.child(help_line(&format!(
                "{} more in the list below.",
                blocked.len() - 6
            )));
        }
    }
    let history = crate::dashboard::history_known(view);
    let chart = super::chart::completions("one-agents-chart", history.then_some(&view.chart));
    div()
        .flex()
        .items_start()
        .w_full()
        .gap(px(LG))
        .when(compact, |d| d.flex_col())
        .child(left)
        .child(
            div()
                .flex_none()
                .when(!compact, |d| d.w(px(280.)))
                .when(compact, |d| d.w_full())
                .child(chart),
        )
}

/// The full values live in the selected row, even in a list of hundreds.
fn detail(row: &AgentRow, now_ms: i64, narrow: bool) -> Div {
    let p = pal();
    let d = crate::agent_view::detail_for(row, now_ms);
    let fields = [
        ("Name", row.name.as_str()),
        ("Detail", row.detail.as_str()),
        ("Since", row.since.as_str()),
        ("State file", d.state_file.as_str()),
        ("Last line", d.last_line.as_str()),
        ("Job or file", d.job_or_file.as_str()),
    ];
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(XS))
        .p(px(MD))
        .bg(hx(p.hover))
        .child(
            div()
                .text_size(px(SECTION))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hx(p.accent))
                .child(format!("Agent detail · {} · {}", row.pc, row.kind)),
        )
        .children(fields.map(|(label, value)| {
            div()
                .flex()
                .w_full()
                .gap(px(XS))
                .when(narrow, |d| d.flex_col())
                .child(
                    div()
                        .w(px(92.))
                        .flex_none()
                        .text_size(px(SMALL))
                        .text_color(hx(p.dim))
                        .child(label),
                )
                .child(
                    div()
                        .min_w_0()
                        .when(narrow, |d| d.w_full())
                        .when(!narrow, |d| d.flex_1())
                        .text_color(hx(p.text))
                        .whitespace_normal()
                        .child(readable(value).to_string()),
                )
        }))
}

const STATE_W: f32 = 84.;
const AGE_W: f32 = 66.;

fn group_heading(pc: &str, count: usize, narrow: bool) -> Div {
    let p = pal();
    div()
        .flex()
        .items_center()
        .gap(px(SM))
        .w_full()
        .px(px(SM))
        .py(px(SM))
        .bg(hxa(super::style::pc_color(pc), 0.11))
        .rounded(px(CONTROL))
        .text_color(hx(p.dim))
        .text_size(px(SMALL))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(BODY))
                .text_color(hx(p.text))
                .child(format!("{}  ·  {count} listed", readable(pc))),
        )
        .when(!narrow, |d| {
            d.child(div().w(px(STATE_W)).child("State"))
                .child(div().w(px(AGE_W)).text_right().child("Age"))
        })
}

impl AppView {
    pub fn select_agent_row(&mut self, key: String, cx: &mut Context<Self>) {
        self.agents_selected = Some(key);
        cx.notify();
    }

    pub fn render_one_agents(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let width = f32::from(window.viewport_size().width);
        // Allow for the rail, page and card insets, fixed state and age columns.
        let compact = width < 860.;
        let narrow = width < 560.;
        let name_chars = if narrow {
            ((width - 170.) / 8.) as usize
        } else if compact {
            ((width - 340.) / 8.) as usize
        } else {
            ((width - 340.) / 16.) as usize
        }
        .max(12);
        let now_ms = crate::util::now_ms();
        let view = &self.dashboard.agents;
        let mut rows_body = div().flex().flex_col().w_full();
        if let Some(line) = empty_line(view) {
            rows_body = rows_body.child(help_line(line));
        }
        let mut selected = self.agents_selected.as_deref();
        for (pc, rows) in grouped(view) {
            rows_body = rows_body.child(group_heading(&pc, rows.len(), narrow));
            for r in rows {
                let key = crate::agent_view::row_key(r);
                let color = state_color(&r.state);
                let is_sel = selected == Some(key.as_str());
                let elapsed =
                    crate::agent_view::parse_stamp_ms(&r.since).map(|at| (now_ms - at).max(0));
                let age = elapsed
                    .map(crate::workers::fmt_age)
                    .unwrap_or_else(|| crate::agent_view::age_text(r, now_ms));
                let freshness = elapsed.or(match age.as_str() {
                    "under 1m" => Some(0),
                    "1m" => Some(60_000),
                    "2m" => Some(120_000),
                    _ => None,
                });
                let state = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(SM))
                    .when(narrow, |d| d.w_full().justify_between())
                    .child(div().w(px(STATE_W)).flex().child(pill(
                        super::state_label(&r.pill()),
                        color,
                        0.10,
                        color,
                    )))
                    .child(
                        div()
                            .w(px(AGE_W))
                            .text_right()
                            .font_family(FONT_MONO)
                            .text_size(px(MONO))
                            .text_color(hx(freshness.map(super::style::age_color).unwrap_or(p.dim)))
                            .child(if age == "-" {
                                "Unknown".to_string()
                            } else {
                                age
                            }),
                    );
                let text = div()
                    .flex()
                    .min_w_0()
                    .when(!narrow, |d| d.flex_1())
                    .when(narrow, |d| d.w_full())
                    .when(compact, |d| d.flex_col())
                    .when(!compact, |d| d.items_center().gap(px(MD)))
                    .child(
                        div()
                            .min_w_0()
                            .when(!compact, |d| d.flex_1())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hx(p.text))
                            .truncate()
                            .child(super::workers::middle_title(readable(&r.name), name_chars)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .when(!compact, |d| d.flex_1())
                            .text_size(px(SMALL))
                            .text_color(hx(p.secondary))
                            .truncate()
                            .child(meta_line(r)),
                    );
                rows_body = rows_body.child(
                    div()
                        .id(format!("one-agent-row-{}", row_element_id(r)))
                        .map(super::style::control)
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .when(narrow, |d| d.flex_col())
                        .gap(px(SM))
                        .px(px(SM))
                        .py(px(SM))
                        .border_b_1()
                        .border_color(hx(p.border))
                        .when(is_sel, |d| {
                            d.bg(hxa(p.accent, 0.10)).border_color(hx(p.accent))
                        })
                        .cursor_pointer()
                        .hover(move |s| s.bg(hx(p.hover)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_agent_row(key.clone(), cx);
                        }))
                        .child(text)
                        .child(state),
                );
                if is_sel {
                    rows_body = rows_body.child(detail(r, now_ms, narrow));
                    selected = None;
                }
            }
        }

        div()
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
            .font_family(FONT_UI)
            .text_size(px(BODY))
            .line_height(px(LINE))
            .child(page_header(
                "Agents",
                &format!("Updated {}", readable(&view.at_clock())),
                Some(
                    one_btn("agents-flock-live", "Every PC", p.accent, false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.one.flock_return = crate::views_one::OneScreen::Agents;
                            this.one.flock_live = true;
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
            ))
            .child(section_card(
                "Activity",
                "Reported states only",
                p.accent,
                summary(view, compact, narrow).into_any_element(),
            ))
            .when(
                self.one.exchange.snapshot.is_some()
                    || crate::workers::flock_dir().join("inbox/astra").is_dir(),
                |d| {
                    d.child(section_card(
                        "Assignments",
                        "Local snapshot",
                        p.highlight,
                        self.exchange_panel(cx).into_any_element(),
                    ))
                },
            )
            .child(section_card(
                "Agents by PC",
                "Select an agent for details",
                p.accent,
                rows_body.into_any_element(),
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        brief, empty_line, grouped, has_reports, meta_line, row_element_id, state_color,
        unknown_line,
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
        assert_eq!(unknown_line(&v), "All sources reported.");
        v.unknown_sources = vec!["services/state.md".into(), "workers/".into()];
        let line = unknown_line(&v);
        assert!(line.contains("service status"), "{line}");
        assert!(line.contains("workers"), "{line}");
        assert!(!has_reports(&v));
    }

    #[test]
    fn partial_reports_keep_known_rows_without_counting_placeholder_rows() {
        let mut v = view(vec![]);
        assert!(!has_reports(&v));
        v.unknown_sources.push("services/state.md".to_string());
        v.agents.push(row("Kiro", "cli", "ASUS", "unknown", "-"));
        assert!(!has_reports(&v));
        v.agents
            .push(row("j-22", "lane", "ASUS", "working", "hello"));
        assert!(has_reports(&v));
        assert_eq!(unknown_line(&v), "Unknown sources · service status");
    }

    #[test]
    fn repeated_sign_in_details_are_condensed_for_the_summary() {
        assert_eq!(
            brief("not signed in · signed in no · needs sign-in · 1 lane"),
            "Sign in needed · 1 lane"
        );
        assert_eq!(
            brief("not signed in · sign-in expired · needs sign-in"),
            "Sign-in expired"
        );
        assert_eq!(brief("signed in unknown"), "signed in unknown");
    }

    #[test]
    fn row_ids_meta_and_state_colors_are_plain() {
        let r = row("BuffDeck P2", "chat", "ASUS", "working", "turn: working");
        assert_eq!(row_element_id(&r), "chat-asus-buffdeck_p2");
        assert_eq!(meta_line(&r), "Chat · working");
        assert_eq!(r.pill(), "WORKING");
        let p = super::pal();
        assert_eq!(state_color("working"), p.ok);
        assert_eq!(state_color("waiting"), p.highlight);
        assert_eq!(state_color("blocked"), p.bad);
        assert_eq!(state_color("failed"), p.bad);
        assert_eq!(state_color("done"), p.accent);
        assert_eq!(state_color("unknown"), p.dim);
        assert_eq!(state_color("other"), p.dim);
    }
}
