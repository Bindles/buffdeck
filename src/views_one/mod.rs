//! ONE layout: 7 rail buttons (NEEDS YOU, HOME, BOARD, TEAM, AGENTS, WORKERS, SETTINGS), the folder-first
//! BOARD, the start box, the factory list, the Assistant panel and the full
//! TEAM and SETTINGS screens. The old screens stay one click away and are the
//! default layout (v6 correction, 2026-12-22).
//!
//! Project truth lives in the folder's files; the UI keeps only selection state
//! (`OneUi`).

mod board;
mod pcs;
fn supply_reset(reset: Option<i64>) -> String {
    reset
        .map(|t| format!("Resets at {}", crate::util::fmt_clock(t)))
        .unwrap_or_else(|| "Reset unknown".into())
}
pub(crate) mod header;
pub(crate) mod style;
use style::{
    BODY, CARD, CONTROL, HEADING, LG, LINE, MD, MONO, SECTION, SM, SMALL, TITLE, XL, XS, pal,
};
pub mod agents;
pub mod factories;
pub mod fallback;
pub mod needs_you;
pub mod workers;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::board::{Board, COLUMNS, TicketStage};
use crate::folder::{self, WalkTest};
use crate::theme::{hx, hxa, mix};
use crate::uptime::EngineStatus;
use crate::uptime::{EngineAction, EngineState};

use crate::widgets::*;

fn fleet_rows(board: bool) -> Option<Div> {
    let rows = crate::fleet_core::summaries(board, crate::util::now_ms());
    if rows.is_empty() {
        return None;
    }
    let p = pal();
    let mut list = div()
        .id("fleet-list")
        .flex()
        .flex_col()
        .w_full()
        .max_h(px(148.))
        .overflow_y_scroll();
    for (name, line, warning) in rows {
        let color = if warning { p.warn } else { p.ok };
        list = list.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(MD))
                .py(px(SM))
                .px(px(MD))
                .border_t_1()
                .border_color(hx(p.border))
                .child(div().size(px(7.)).rounded(px(4.)).bg(hx(color)).flex_none())
                .child(
                    div()
                        .w(px(186.))
                        .font_family(FONT_MONO)
                        .text_size(px(SMALL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .whitespace_normal()
                        .child(name),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(BODY))
                        .text_color(hx(if warning { p.warn } else { p.secondary }))
                        .whitespace_normal()
                        .child(line),
                ),
        );
    }
    Some(
        div()
            .flex_none()
            .rounded(px(CARD))
            .bg(hx(p.inset))
            .border_1()
            .border_color(hx(p.border))
            .child(
                div()
                    .px(px(MD))
                    .py(px(SM))
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(SECTION))
                    .child(if board { "Fleet jobs" } else { "Computers" }),
            )
            .child(list),
    )
}

/// The 7 destinations of the ONE layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OneScreen {
    NeedsYou,
    Home,
    Board,
    Team,
    Agents,
    Workers,
    Settings,
}

/// Rail items, in order. Exactly 7: NEEDS YOU first, then HOME, BOARD, TEAM,
/// AGENTS, WORKERS and SETTINGS.
pub const ONE_NAV: [(OneScreen, &str, IconName); 7] = [
    (OneScreen::NeedsYou, "NEEDS YOU", IconName::BellDot),
    (OneScreen::Home, "HOME", IconName::Sparkles),
    (OneScreen::Board, "BOARD", IconName::FileText),
    (OneScreen::Team, "TEAM", IconName::Network),
    (OneScreen::Agents, "AGENTS", IconName::Bot),
    (OneScreen::Workers, "WORKERS", IconName::Cpu),
    (OneScreen::Settings, "SETTINGS", IconName::Settings),
];

/// Plain one-line board summary for BOARD and TEAM. The verb agrees with the
/// number, and an empty board says what to do next in plain words.
pub fn board_summary(tickets: usize, needs_you: usize) -> String {
    if tickets == 0 {
        return "No tickets yet. Use ADD AN IDEA to add the first one".to_string();
    }
    let mut s = format!("{} ticket{}", tickets, if tickets == 1 { "" } else { "s" });
    if needs_you > 0 {
        s.push_str(&format!(
            " · {} {} you",
            needs_you,
            if needs_you == 1 { "needs" } else { "need" }
        ));
    }
    s
}

/// The NEEDS YOU attention cue on the live board; empty when nothing waits.
pub fn needs_cue_line(waiting: usize, first_question: Option<&str>) -> String {
    if waiting == 0 {
        return String::new();
    }
    match first_question.map(str::trim).filter(|q| !q.is_empty()) {
        Some(q) => format!("{} waiting · {}", waiting, q),
        None => format!("{} waiting", waiting),
    }
}

/// Heights in px for the 24 finished-today bars (0 = no bar that hour).
pub fn chart_bars(
    chart: &crate::agent_stats::TodayChart,
) -> [f32; crate::agent_stats::CHART_HOURS] {
    const MAX_PX: f32 = 40.;
    let mut out = [0.0f32; crate::agent_stats::CHART_HOURS];
    let max = chart.max();
    if !chart.known || max == 0 {
        return out;
    }
    for (i, &n) in chart.hours.iter().enumerate() {
        if n > 0 {
            out[i] = ((n as f32 / max as f32) * MAX_PX).max(3.);
        }
    }
    out
}

/// Plain pill text for an engine state on ONE TEAM.
pub fn engine_state_text(state: EngineState) -> String {
    match state {
        EngineState::Unknown => "NOT CHECKED".to_string(),
        other => other.label().to_uppercase(),
    }
}

/// Plain detail wording for ONE TEAM engine rows.
pub fn engine_detail_text(detail: &str) -> String {
    if detail == "model list not loaded" {
        "Model list not loaded yet.".to_string()
    } else {
        detail.to_string()
    }
}

struct HomeRowView {
    root: String,
    name: String,
    pinned: bool,
    archived: bool,
    current: bool,
    state: String,
    home_pc: String,
    pc_label: String,
    read_only: bool,
}

/// UI state of the ONE layout. Project truth is never stored here.
pub struct OneUi {
    pub screen: OneScreen,
    pub selected_ticket: Option<String>,
    pub walk_report: Option<WalkTest>,
    /// Directory root the last walk test ran on.
    pub linted_root: String,
    /// Last reply from the Assistant panel on HOME.
    pub assistant_reply: String,
    /// Project root whose `Runs on <PC>` chip menu is open.
    pub factory_menu_root: Option<String>,
}

impl Default for OneUi {
    fn default() -> Self {
        Self {
            screen: OneScreen::Home,
            selected_ticket: None,
            walk_report: None,
            linted_root: String::new(),
            assistant_reply: String::new(),
            factory_menu_root: None,
        }
    }
}

/// What the Assistant panel on HOME does with one plain sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistantIntent {
    Start(String),
    Open(String),
    Digest,
    Explain(String),
    Help,
}

fn strip_any<'a>(text: &'a str, lower: &str, prefixes: &[&str]) -> Option<&'a str> {
    for p in prefixes {
        if lower.starts_with(p) {
            return Some(text[p.len()..].trim());
        }
    }
    None
}

/// Parse one Assistant sentence. Pure and whitelisted: start, open, digest,
/// explain or help. It never edits code or changes a spec.
pub fn assistant_intent(raw: &str) -> AssistantIntent {
    let text = raw.trim();
    if text.is_empty() {
        return AssistantIntent::Help;
    }
    let lower = text.to_ascii_lowercase();
    if lower == "help" || lower == "?" || lower.starts_with("what can you do") {
        return AssistantIntent::Help;
    }
    if let Some(rest) = strip_any(
        text,
        &lower,
        &["start a project for ", "start a project ", "start "],
    ) {
        let cleaned = rest.trim();
        let lower_clean = cleaned.to_ascii_lowercase();
        let idea = strip_any(
            cleaned,
            &lower_clean,
            &[
                "a project for ",
                "a project called ",
                "a project ",
                "project ",
            ],
        )
        .unwrap_or(cleaned)
        .trim();
        if idea.is_empty() {
            return AssistantIntent::Help;
        }
        return AssistantIntent::Start(idea.to_string());
    }
    if let Some(rest) = strip_any(text, &lower, &["new project ", "build "]) {
        if rest.is_empty() {
            return AssistantIntent::Help;
        }
        return AssistantIntent::Start(rest.to_string());
    }
    if let Some(rest) = strip_any(text, &lower, &["open project ", "open "]) {
        if rest.is_empty() {
            return AssistantIntent::Help;
        }
        return AssistantIntent::Open(rest.to_string());
    }
    if lower == "digest"
        || lower == "summary"
        || lower.starts_with("summarize")
        || lower.contains("what happened")
        || lower.contains("while i was away")
    {
        return AssistantIntent::Digest;
    }
    if lower.starts_with("explain")
        || lower.starts_with("what does ")
        || lower.starts_with("what is ")
    {
        return AssistantIntent::Explain(text.to_string());
    }
    AssistantIntent::Help
}

/// Short plain-words explanation of a board step (or the whole flow).
pub fn explain_step(question: &str) -> String {
    let l = question.to_ascii_lowercase();
    let pairs = [
        (
            "grill",
            "GRILLING: Buffy asks 1 to 5 questions and writes your answers into docs/specs.",
        ),
        (
            "spec",
            "SPEC: the destination and how we know it is done. You approve it once.",
        ),
        (
            "ticket",
            "TICKETS: the spec split into small cards. Each card is one fresh agent run.",
        ),
        (
            "build",
            "BUILDING: the crew works one card at a time and leaves evidence in .buffdeck/runs.",
        ),
        (
            "review",
            "REVIEW: a second crew member checks the work against the spec and the standards.",
        ),
        (
            "walk",
            "WALK TEST: checks that a cold reader can start, act and report state from the folder alone.",
        ),
        (
            "done",
            "DONE: the card passed review and its evidence is in the folder.",
        ),
    ];
    for (key, text) in pairs {
        if l.contains(key) {
            return text.to_string();
        }
    }
    "The board moves left to right: Idea, Grilling, Spec, Tickets, Building, Review, Done. Pick a card to see its details, or press the main button for the next step.".to_string()
}

/// Index 0..4 of the lit flow step: Idea, Plan, Build, Review, Done.
pub fn ribbon_step(board: &Board) -> usize {
    if board.tickets.is_empty() {
        return 0;
    }
    if board.tickets.iter().all(|t| t.stage == TicketStage::Done) {
        return 4;
    }
    let has = |st: TicketStage| board.tickets.iter().any(|t| t.stage == st);
    if has(TicketStage::Building) {
        return 2;
    }
    if has(TicketStage::Review) {
        return 3;
    }
    1
}

/// The one main action for the board, and the card it points at (if any).
pub fn next_action(board: &Board) -> (&'static str, Option<String>) {
    let find = |st: TicketStage| {
        board
            .tickets
            .iter()
            .find(|t| t.stage == st)
            .map(|t| t.id.clone())
    };
    if let Some(id) = board
        .needs_you
        .first()
        .and_then(|&i| board.tickets.get(i))
        .map(|t| t.id.clone())
    {
        return ("ANSWER QUESTIONS", Some(id));
    }
    if let Some(id) = find(TicketStage::Grilling).or_else(|| find(TicketStage::Inbox)) {
        return ("ANSWER QUESTIONS", Some(id));
    }
    if let Some(id) = find(TicketStage::Spec) {
        return ("APPROVE SPEC", Some(id));
    }
    if let Some(id) = find(TicketStage::Tickets) {
        return ("START BUILDING", Some(id));
    }
    if let Some(id) = find(TicketStage::Building) {
        return ("WATCH BUILDING", Some(id));
    }
    if let Some(id) = find(TicketStage::Review) {
        return ("REVIEW & FINISH", Some(id));
    }
    if board.tickets.is_empty() {
        return ("ADD AN IDEA", None);
    }
    ("ALL DONE", None)
}

fn state_color(state: EngineState) -> u32 {
    let p = pal();
    match state {
        EngineState::Ready => p.ok,
        EngineState::Working => p.accent,
        EngineState::Cooling => p.warn,
        EngineState::Limit => p.bad,
        EngineState::Unknown => p.dim,
    }
}

/// A short status label with a tinted background.
fn pill(text: impl Into<SharedString>, fg: u32, bg_alpha: f32, bg_color: u32) -> Div {
    let text: SharedString = text.into();
    div()
        .flex()
        .items_center()
        .flex_none()
        .font_family(FONT_MONO)
        .font_weight(FontWeight::BOLD)
        .text_size(px(MONO))
        .text_color(hx(fg))
        .whitespace_nowrap()
        .px(px(SM))
        .py(px(XS))
        .rounded(px(CONTROL))
        .bg(hxa(bg_color, bg_alpha))
        .child(text)
}

/// Flat mono controls use inverse video for primary actions.
fn one_btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    accent: u32,
    filled: bool,
) -> Stateful<Div> {
    let p = pal();
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(XS))
        .h(px(HEADING))
        .px(px(MD))
        .rounded(px(CONTROL))
        .cursor_pointer()
        .map(style::control)
        .font_family(FONT_MONO)
        .font_weight(FontWeight::BOLD)
        .text_size(px(SMALL))
        .whitespace_nowrap()
        .border_1()
        .bg(if filled { hx(accent) } else { hx(p.inset) })
        .text_color(hx(if filled { p.inset } else { accent }))
        .border_color(hx(accent))
        .hover(move |s| {
            s.bg(if filled {
                hx(mix(accent, p.inset, 0.18))
            } else {
                hxa(accent, 0.18)
            })
            .text_color(hx(if filled { p.inset } else { accent }))
        })
        .child(label)
}

/// The `Runs on <PC>` chip menu: this PC, paired PCs with online state, then
/// `Open on <PC>`, `Stop`, `Take over here` (ONE-SPEC §5.11).
fn factory_menu_view(
    root: &str,
    home_pc: &str,
    this_pc: &str,
    pcs: &[factories::PcOption],
    cx: &mut Context<AppView>,
) -> Div {
    let p = pal();
    let lines = factories::chip_menu(this_pc, home_pc, pcs);
    let slug: u32 = root.bytes().map(|b| b as u32).sum();
    let mut menu = div()
        .flex()
        .flex_col()
        .gap(px(XS))
        .w_full()
        .p(px(SM))
        .rounded(px(CONTROL))
        .bg(hx(p.inset))
        .border_1()
        .border_color(hx(p.border_hi));
    for (i, line) in lines.into_iter().enumerate() {
        let r = root.to_string();
        let action = line.action.clone();
        menu = menu.child(
            one_btn(
                format!("one-pc-menu-{}-{}", slug, i),
                line.text,
                p.accent,
                false,
            )
            .w_full()
            .on_click(cx.listener(move |this, _, _, cx| {
                let root = r.clone();
                let action = action.clone();
                this.one_factory_menu_action(&root, action, cx);
            })),
        );
    }
    menu
}

/// 1970s Unix panel: square, flat, one border, a `-- TITLE --` mono bar.
fn unix_card(title: &str, subtitle: &str, accent: u32, body: AnyElement) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_none()
        .flex_col()
        .w_full()
        .rounded(px(CARD))
        .bg(hx(p.panel))
        .border_1()
        .border_color(hx(p.border))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SM))
                .w_full()
                .px(px(MD))
                .py(px(XS))
                .bg(hxa(accent, 0.055))
                .child(
                    div()
                        .w(px(XS))
                        .h(px(LINE))
                        .rounded(px(CONTROL))
                        .bg(hx(accent)),
                )
                .border_b_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(SECTION))
                        .text_color(hx(accent))
                        .child(title.to_owned()),
                )
                .child(div().flex_1())
                .when(!subtitle.is_empty(), |el| {
                    el.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(MONO))
                            .text_color(hx(p.dim))
                            .whitespace_nowrap()
                            .truncate()
                            .child(subtitle.to_string()),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(SM))
                .p(px(MD))
                .min_w_0()
                .w_full()
                .child(body),
        )
}

/// A page heading with optional project controls.
fn unix_header(title: &str, subtitle: &str, accent: u32, right: Option<AnyElement>) -> Div {
    let p = pal();
    let mut row = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(MD))
        .w_full()
        .min_h(px(52.))
        .bg(hx(p.background))
        .py(px(XS))
        .border_b_1()
        .border_color(hx(p.border))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(XS))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(TITLE))
                        .line_height(px(HEADING))
                        .text_color(hx(p.text))
                        .whitespace_nowrap()
                        .truncate()
                        .text_color(hx(accent))
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(p.dim))
                        .whitespace_nowrap()
                        .truncate()
                        .child(subtitle.to_string()),
                ),
        );
    if let Some(r) = right {
        row = row.child(div().flex().items_center().gap(px(SM)).flex_none().child(r));
    }
    row
}

/// How the workers team up right now from real engine states: Buffy leads,
/// one engine builds, another reviews and backs up, the rest are fallbacks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TeamPlan {
    pub manager: String,
    pub manager_builtin: bool,
    pub lead: String,
    pub companion: String,
    pub fallbacks: Vec<String>,
    pub working: Vec<String>,
}

impl TeamPlan {
    /// One plain line for BOARD: who leads, who builds, who reviews.
    pub fn line(&self) -> String {
        let boss = if self.manager_builtin {
            "Buffy (built-in rules)"
        } else {
            "Buffy"
        };
        let mut s = format!("TEAM  {} leads", boss);
        if self.lead.is_empty() {
            s.push_str(" · no free engine ready · the loop still works");
        } else {
            s.push_str(&format!(" · {} builds", self.lead));
            if !self.companion.is_empty() {
                s.push_str(&format!(" · {} reviews and backs up", self.companion));
            }
            if !self.fallbacks.is_empty() {
                s.push_str(&format!(
                    " · {} more fallback{} ready",
                    self.fallbacks.len(),
                    if self.fallbacks.len() == 1 { "" } else { "s" }
                ));
            }
        }
        if !self.working.is_empty() {
            s.push_str(&format!(" · working now: {}", self.working.join(", ")));
        }
        s
    }
}

/// Build the team plan from real engine rows. Read-only Desktop never joins;
/// every ready engine with a start action fills lead, companion, fallbacks.
pub fn team_plan(statuses: &[EngineStatus], manager_builtin: bool) -> TeamPlan {
    let ready: Vec<String> = statuses
        .iter()
        .filter(|s| s.state == EngineState::Ready && s.action != EngineAction::None)
        .map(|s| s.label.to_string())
        .collect();
    let working: Vec<String> = statuses
        .iter()
        .filter(|s| s.state == EngineState::Working && s.action != EngineAction::None)
        .map(|s| s.label.to_string())
        .collect();
    let lead = ready.first().cloned().unwrap_or_default();
    let companion = ready.get(1).cloned().unwrap_or_default();
    let fallbacks = ready.iter().skip(2).cloned().collect::<Vec<_>>();
    TeamPlan {
        manager: if manager_builtin {
            "Built-in rules".into()
        } else {
            "Auto — free first".into()
        },
        manager_builtin,
        lead,
        companion,
        fallbacks,
        working,
    }
}

fn help_line(text: &str) -> Div {
    let p = pal();
    div()
        .line_height(px(LINE))
        .font_family(FONT_MONO)
        .text_size(px(BODY))
        .text_color(hx(p.secondary))
        .whitespace_normal()
        .child(text.to_string())
}

fn walk_report_view(w: &WalkTest) -> Div {
    let p = pal();
    let passed = w.checks.iter().filter(|c| c.1).count();
    let color = if w.ok { p.ok } else { p.warn };
    let mut col = div().flex().flex_col().gap(px(XS)).w_full().child(pill(
        format!("{} of {} checks passed", passed, w.checks.len()),
        color,
        0.12,
        color,
    ));
    for (label, ok) in &w.checks {
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(MONO))
                .text_color(hx(if *ok { p.secondary } else { p.warn }))
                .whitespace_normal()
                .child(format!("{} {}", if *ok { "[ok]" } else { "[--]" }, label)),
        );
    }
    col
}

impl AppView {
    /// The directory the ONE screens read: `Settings.last_cwd`.
    fn one_dir(&self) -> Option<std::path::PathBuf> {
        let raw = self.settings.last_cwd.trim();
        if raw.is_empty() {
            None
        } else {
            Some(std::path::PathBuf::from(raw))
        }
    }

    fn one_reset_selection(&mut self) {
        self.one.selected_ticket = None;
        self.one.walk_report = None;
        self.one.linted_root.clear();
    }

    /// Open a project folder from HOME or BOARD: add missing brain files,
    /// remember it in `Settings.known_dirs`, make it `last_cwd` and show BOARD.
    pub(crate) fn one_open_dir(&mut self, raw: &str, cx: &mut Context<Self>) {
        let raw = raw.trim();
        if raw.is_empty() {
            self.toast("Type a project folder first", pal().warn);
            cx.notify();
            return;
        }
        let dir = std::path::PathBuf::from(raw);
        if !dir.is_dir() {
            self.toast("Folder not found", pal().warn);
            cx.notify();
            return;
        }
        let _ = crate::folder::ensure_layout(&dir);
        let root = crate::config::clean_cwd(raw);
        self.settings.last_cwd = root.clone();
        crate::folder::touch_known_dir(
            &mut self.settings.known_dirs,
            &root,
            crate::folder::known_now(),
            crate::folder::KNOWN_DIRS_CAP,
        );
        self.save_settings();
        self.one_reset_selection();
        self.one.screen = OneScreen::Board;
        cx.notify();
    }

    pub(crate) fn one_open_dir_from_input(&mut self, cx: &mut Context<Self>) {
        let raw = self.input_text("onedir").trim().to_string();
        let path = if raw.is_empty() {
            self.settings.last_cwd.trim().to_string()
        } else {
            raw
        };
        self.one_open_dir(&path, cx);
    }

    /// Shared Start: one sentence -> folder, brain files, first card in
    /// GRILLING (the first step). No provider, model or engine question.
    pub(crate) fn one_start_idea(
        &mut self,
        idea: &str,
        cx: &mut Context<Self>,
    ) -> Result<folder::StartedProject, String> {
        let projects_dir = crate::config::home_dir().join("Projects");
        let started = crate::folder::start_project(&projects_dir, idea)?;
        let root = started.root.to_string_lossy().to_string();
        self.settings.last_cwd = root.clone();
        crate::folder::touch_known_dir(
            &mut self.settings.known_dirs,
            &root,
            crate::folder::known_now(),
            crate::folder::KNOWN_DIRS_CAP,
        );
        self.save_settings();
        self.one_reset_selection();
        self.one.screen = OneScreen::Board;
        cx.notify();
        Ok(started)
    }

    /// START on HOME.
    pub(crate) fn one_start_project(&mut self, cx: &mut Context<Self>) {
        let idea = self.input_text("oneidea").trim().to_string();
        if idea.is_empty() {
            self.toast("Type what you want to build first.", pal().warn);
            cx.notify();
            return;
        }
        match self.one_start_idea(&idea, cx) {
            Ok(started) => {
                self.clear_input("oneidea");
                self.toast(
                    format!(
                        "{} is started · card 001 is in {} (the first step)",
                        started.name,
                        started.ticket.stage.label()
                    ),
                    pal().ok,
                );
            }
            Err(e) => self.toast(e, pal().bad),
        }
        cx.notify();
    }

    /// Enter in the search line opens the first match.
    pub(crate) fn one_find_submit(&mut self, cx: &mut Context<Self>) {
        let find = self.input_text("onefind").trim().to_string();
        if find.is_empty() {
            return;
        }
        let rows = crate::folder::home_known(&self.settings.known_dirs, &find, 1).0;
        let first = rows.first().map(|k| k.root.clone());
        if let Some(root) = first {
            self.one_open_dir(&root, cx);
        } else {
            self.toast("No project matches that name.", pal().warn);
            cx.notify();
        }
    }

    /// Pin or unpin a factory on HOME (up to 4 pins).
    fn one_toggle_pin(&mut self, root: &str, cx: &mut Context<Self>) {
        match crate::folder::toggle_pin(&mut self.settings.factory_pins, root) {
            Ok(true) => {
                self.save_settings();
                self.toast("Factory pinned.", pal().ok);
            }
            Ok(false) => {
                self.save_settings();
                self.toast("Factory unpinned.", pal().accent);
            }
            Err(e) => self.toast(e, pal().warn),
        }
        cx.notify();
    }

    /// Archive or unarchive the open project. Archive never deletes the folder.
    fn one_archive_toggle(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.one_dir() else {
            self.toast("Open a project folder first.", pal().warn);
            cx.notify();
            return;
        };
        let raw = root.to_string_lossy().to_string();
        let archived = self
            .settings
            .known_dirs
            .iter()
            .find(|k| crate::folder::same_root(&k.root, &raw))
            .map(|k| k.archived)
            .unwrap_or(false);
        let next = !archived;
        crate::folder::touch_known_dir(
            &mut self.settings.known_dirs,
            &raw,
            crate::folder::known_now(),
            crate::folder::KNOWN_DIRS_CAP,
        );
        crate::folder::set_known_archived(&mut self.settings.known_dirs, &raw, next);
        self.save_settings();
        self.toast(
            if next {
                "Archived — the folder and its files stay."
            } else {
                "Unarchived — the project is back in the lists."
            },
            pal().accent,
        );
        cx.notify();
    }

    /// Save a note from BOARD's composer into the folder's `context.md`.
    pub(crate) fn one_note_submit(&mut self, cx: &mut Context<Self>) {
        let text = self.input_text("onecompose").trim().to_string();
        if text.is_empty() {
            self.toast("Type a note or change first.", pal().warn);
            cx.notify();
            return;
        }
        let Some(root) = self.one_dir() else {
            self.toast("Open a project folder first.", pal().warn);
            cx.notify();
            return;
        };
        match crate::folder::add_note(&root, &text) {
            Ok(()) => {
                self.clear_input("onecompose");
                self.toast("Note saved to context.md", pal().ok);
            }
            Err(e) => self.toast(e, pal().bad),
        }
        cx.notify();
    }

    /// Cycle the theme from SETTINGS.
    fn one_theme_next(&mut self, cx: &mut Context<Self>) {
        let themes = crate::config::THEMES;
        let idx = themes
            .iter()
            .position(|(id, _)| *id == self.settings.theme)
            .unwrap_or(0);
        let (id, label) = themes[(idx + 1) % themes.len()];
        self.apply_theme(id, cx);
        self.toast(format!("Theme: {}", label), pal().accent);
    }

    /// Leave the ONE layout for an old screen.
    fn one_open_old(&mut self, nav: Nav, cx: &mut Context<Self>) {
        self.settings.one_ui = false;
        self.save_settings();
        self.nav = nav;
        cx.notify();
    }

    /// Enter in the Assistant box on HOME. Whitelisted intents only.
    pub(crate) fn one_assistant_submit(&mut self, cx: &mut Context<Self>) {
        let raw = self.input_text("oneask").trim().to_string();
        if raw.is_empty() {
            self.toast("Type a question for the Assistant.", pal().warn);
            cx.notify();
            return;
        }
        if crate::fleet_core::enabled()
            && let Some(result) = crate::fleet_core::command(&raw, |name| {
                let (local, _, peers) = self.one_peer_ui();
                let mut roots = self.settings.known_dirs.iter().filter(|d| {
                    !d.archived
                        && std::path::Path::new(&d.root)
                            .file_name()
                            .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(name))
                });
                if let Some(dir) = roots.next() {
                    if roots.next().is_none() {
                        self.one_factory_home(&dir.root, &peers, &local)
                    } else {
                        String::new()
                    }
                } else if raw.to_ascii_lowercase().starts_with("create ") {
                    local
                } else {
                    String::new()
                }
            })
        {
            let (message, color) = match result {
                Ok(msg) => {
                    self.clear_input("oneask");
                    (msg, pal().ok)
                }
                Err(e) => (e, pal().bad),
            };
            self.one.assistant_reply = message.clone();
            self.toast(message, color);
            cx.notify();
            return;
        }
        let intent = assistant_intent(&raw);
        let (reply, color) = match intent {
            AssistantIntent::Start(idea) => match self.one_start_idea(&idea, cx) {
                Ok(started) => (
                    format!(
                        "Started {} — card 001 is in {} (the first step). I opened BOARD.",
                        started.name,
                        started.ticket.stage.label()
                    ),
                    pal().ok,
                ),
                Err(e) => (e, pal().bad),
            },
            AssistantIntent::Open(name) => {
                let rows = crate::folder::home_known(&self.settings.known_dirs, &name, 1).0;
                if let Some(root) = rows.first().map(|k| k.root.clone()) {
                    let label = crate::folder::directory_of(std::path::Path::new(&root))
                        .map(|d| d.name)
                        .unwrap_or_else(|_| root.clone());
                    self.one_open_dir(&root, cx);
                    (format!("Opened {}.", label), pal().ok)
                } else {
                    (
                        format!("I found no project matching {}.", name),
                        pal().warn,
                    )
                }
            }
            AssistantIntent::Digest => match self.one_dir() {
                Some(root) => {
                    let board = crate::board::board_from_folder(&root);
                    let (act, _) = next_action(&board);
                    let mut line = format!(
                        "{}. Next step: {}.",
                        board_summary(board.tickets.len(), board.needs_you.len()),
                        act
                    );
                    let takeover = root.join(".buffdeck/takeover.md");
                    if let Ok(text) = std::fs::read_to_string(takeover)
                        && let Some(first) = text.lines().map(str::trim).find(|l| !l.is_empty())
                    {
                        line.push_str(&format!(" Digest: {}", first));
                    }
                    (line, pal().ok)
                }
                None => (
                    "No project is open yet. Type an idea in the Start box above.".to_string(),
                    pal().warn,
                ),
            },
            AssistantIntent::Explain(q) => (explain_step(&q), pal().accent),
            AssistantIntent::Help => (
                "I can start a project (start a todo app), open one (open my app), explain a step (explain grilling), or tell you what happened (digest).".to_string(),
                pal().accent,
            ),
        };
        self.clear_input("oneask");
        self.one.assistant_reply = reply.clone();
        self.toast(reply, color);
        cx.notify();
    }

    /// The 5-button rail for the ONE layout, with a count badge on NEEDS YOU.
    pub fn render_one_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let cur = self.one.screen;
        let waiting = self.needs.items.len();
        div()
            .w(px(84.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .py(px(MD))
            .gap(px(XS))
            .bg(hx(p.inset))
            .border_r_1()
            .border_color(hx(p.border))
            .children(ONE_NAV.iter().map(|(screen, label, icon_name)| {
                let screen = *screen;
                let active = header::active(cur, screen);
                let accent = if screen == OneScreen::NeedsYou && waiting > 0 {
                    p.bad
                } else {
                    p.accent
                };
                let badge = if screen == OneScreen::NeedsYou {
                    needs_you::rail_badge(waiting)
                } else {
                    String::new()
                };
                div()
                    .id(format!(
                        "one-rail-{}",
                        label.to_ascii_lowercase().replace(' ', "-")
                    ))
                    .relative()
                    .w(px(72.))
                    .h(px(54.))
                    .border_1()
                    .border_color(hx(p.inset))
                    .rounded(px(CARD))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(XS))
                    .cursor_pointer()
                    .map(style::control)
                    .when(active, |el| {
                        el.bg(hxa(accent, 0.13))
                            .border_1()
                            .border_color(hxa(accent, 0.65))
                    })
                    .when(!active, |el| el.hover(|s| s.bg(hx(p.hover))))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.one.screen = screen;
                        if screen == OneScreen::NeedsYou {
                            this.needs.mark_read();
                            window.focus(&this.focus_root, cx);
                        }
                        cx.notify();
                    }))
                    .child(icon(*icon_name, if active { accent } else { p.dim }, 20.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(MONO))
                            .whitespace_nowrap()
                            .text_color(hx(if active { accent } else { p.dim }))
                            .child(*label),
                    )
                    .when(!badge.is_empty(), |el| {
                        el.child(
                            div()
                                .absolute()
                                .top(px(2.))
                                .right(px(2.))
                                .min_w(px(15.))
                                .h(px(15.))
                                .px(px(3.))
                                .rounded(px(999.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(hx(p.bad))
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.inset))
                                .child(badge),
                        )
                    })
            }))
            .into_any_element()
    }

    /// ONE slice content: dispatch to the 7 screens.
    pub fn render_one(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.one.screen != OneScreen::Workers {
            self.workers_send_to = None;
            self.workers_draft.clear();
        }
        match self.one.screen {
            OneScreen::NeedsYou => self.render_one_needs_you(cx),
            OneScreen::Home => self.render_one_home(window, cx),
            OneScreen::Board => self.render_one_board(window, cx),
            OneScreen::Team => self.render_one_team(window, cx),
            OneScreen::Agents => self.render_one_agents(cx),
            OneScreen::Workers => self.render_one_workers(cx),
            OneScreen::Settings => self.render_one_settings(cx),
        }
    }

    /// This PC name, paired PC options with online state, and coarse peer use.
    fn one_peer_ui(&self) -> (String, Vec<factories::PcOption>, Vec<crate::factory::PcUse>) {
        let this_pc = crate::control::remote::factories::this_pc(&self.settings);
        let mut pcs: Vec<factories::PcOption> = Vec::new();
        let mut input: Vec<(String, Option<crate::fleet::MachineSnapshot>)> = Vec::new();
        for p in &self.peer_states {
            let name = p
                .snapshot
                .as_ref()
                .map(|s| s.machine_name.trim().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| p.addr.trim().to_string());
            if name.is_empty() {
                continue;
            }
            if !pcs.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
                pcs.push(factories::PcOption {
                    name: name.clone(),
                    online: p.ok && p.snapshot.is_some(),
                });
            }
            input.push((name, p.snapshot.clone()));
        }
        let peer_uses = crate::app::tick::factories::peer_uses_from_snapshots(&input);
        (this_pc, pcs, peer_uses)
    }

    fn one_factory_home(
        &self,
        root: &str,
        peer_uses: &[crate::factory::PcUse],
        this_pc: &str,
    ) -> String {
        let key = folder::root_key(root);
        let over = self
            .settings
            .factory_home_pc
            .iter()
            .find(|(k, _)| folder::root_key(k) == key)
            .map(|(_, v)| v.as_str());
        crate::factory::home_pc_for(root, this_pc, &self.factory_tick.uses, peer_uses, over)
    }

    fn one_home_factory_row(
        &self,
        list: Div,
        row: HomeRowView,
        this_pc: &str,
        pcs: &[factories::PcOption],
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pal();
        let name = row.name.clone();
        let root_click = row.root.clone();
        let root_pin = row.root.clone();
        let root_chip = row.root.clone();
        let tip = row.root.clone();
        let pinned = row.pinned;
        let chip_root = row.root.clone();
        let pc_label = row.pc_label.clone();
        let read_only = row.read_only;
        let pin_el = div()
            .id(format!("one-pin-{}", name))
            .flex_none()
            .px(px(SM))
            .py(px(XS))
            .rounded(px(CONTROL))
            .cursor_pointer()
            .map(style::control)
            .border_1()
            .border_color(hxa(if pinned { p.ok } else { p.border_hi }, 0.6))
            .bg(hxa(if pinned { p.ok } else { p.text }, 0.08))
            .font_family(FONT_MONO)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(MONO))
            .text_color(hx(if pinned { p.ok } else { p.dim }))
            .hover(|s| s.border_color(hxa(p.ok, 0.8)))
            .child(if pinned { "UNPIN" } else { "PIN" })
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let root = root_pin.clone();
                this.one_toggle_pin(&root, cx);
            }));
        let chip_el = one_btn(
            format!("one-home-pc-{}", name),
            pc_label,
            if read_only { p.warn } else { p.accent },
            false,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            let root = root_chip.clone();
            let open = this
                .one
                .factory_menu_root
                .as_deref()
                .map(|r| folder::same_root(r, &root))
                .unwrap_or(false);
            this.one.factory_menu_root = if open { None } else { Some(root) };
            cx.notify();
        }));
        let accent = if row.current {
            p.accent
        } else if pinned {
            p.warn
        } else {
            p.dim
        };
        let row_el = div()
            .id(format!("one-proj-{}", row.root))
            .flex()
            .flex_col()
            .gap(px(SM))
            .w_full()
            .min_w_0()
            .p(px(MD))
            .rounded(px(CARD))
            .cursor_pointer()
            .map(style::control)
            .bg(if row.current {
                hxa(p.accent, 0.10)
            } else {
                hx(p.panel)
            })
            .border_1()
            .border_color(hx(if row.current { p.accent } else { p.border }))
            .hover(|s| s.border_color(hx(p.accent)).bg(hx(p.hover)))
            .on_click(cx.listener(move |this, _, _, cx| this.one_open_dir(&root_click, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SM))
                    .child(
                        div()
                            .size(px(HEADING))
                            .rounded(px(CARD))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(hxa(accent, 0.12))
                            .child(icon(
                                if pinned {
                                    IconName::Pin
                                } else {
                                    IconName::FolderOpen
                                },
                                accent,
                                17.,
                            )),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(SECTION))
                            .child(factories::short_title(&name)),
                    ),
            )
            .child(
                div()
                    .truncate()
                    .font_family(FONT_MONO)
                    .text_size(px(SMALL))
                    .text_color(hx(accent))
                    .child(if row.archived {
                        "Archived".into()
                    } else {
                        row.state
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(XS))
                    .child(div().min_w_0().flex_1().overflow_hidden().child(chip_el))
                    .child(pin_el),
            )
            .tooltip(move |_, cx| cx.new(|_| header::MachineTip(tip.clone())).into());
        let menu_open = self
            .one
            .factory_menu_root
            .as_deref()
            .map(|r| folder::same_root(r, &chip_root))
            .unwrap_or(false);
        if menu_open {
            list.child(row_el)
                .child(factory_menu_view(&row.root, &row.home_pc, this_pc, pcs, cx))
        } else {
            list.child(row_el)
        }
    }

    fn one_factory_move_home(&mut self, root: &str, target: &str, cx: &mut Context<Self>) {
        let (this_pc, _pcs, _peer_uses) = self.one_peer_ui();
        match crate::control::remote::factories::move_home_pc(
            &mut self.settings,
            root,
            target,
            &this_pc,
        ) {
            Ok(canon) => {
                self.save_settings();
                if target.eq_ignore_ascii_case(&this_pc) {
                    self.toast("Factory runs on this PC.", pal().ok);
                } else {
                    let reply = self.control.send_factory_action(target, &canon, "lease");
                    let ok = reply.get("ok").and_then(|v| v.as_bool()) == Some(true);
                    if ok {
                        self.toast(format!("Runs on {}.", target), pal().ok);
                    } else {
                        let err = reply.get("error").and_then(|v| v.as_str()).unwrap_or(
                            "That PC is offline; the factory waits there, no silent move.",
                        );
                        self.toast(err.to_string(), pal().warn);
                    }
                }
            }
            Err(e) => self.toast(e, pal().warn),
        }
        cx.notify();
    }

    fn one_factory_menu_action(
        &mut self,
        root: &str,
        action: factories::ChipAction,
        cx: &mut Context<Self>,
    ) {
        self.one.factory_menu_root = None;
        let (this_pc, _pcs, peer_uses) = self.one_peer_ui();
        let home = self.one_factory_home(root, &peer_uses, &this_pc);
        match action {
            factories::ChipAction::PickPc(pc) => {
                self.one_factory_move_home(root, &pc, cx);
                return;
            }
            factories::ChipAction::OpenOn(pc) => {
                if pc.is_empty() || pc.eq_ignore_ascii_case(&this_pc) {
                    self.one_open_dir(root, cx);
                    return;
                }
                let reply = self.control.send_factory_action(&pc, root, "open");
                if reply.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                    self.toast(format!("Opening on {}.", pc), pal().ok);
                } else {
                    let err = reply
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Could not open on that PC.");
                    self.toast(err.to_string(), pal().warn);
                }
            }
            factories::ChipAction::Stop => {
                if home.eq_ignore_ascii_case(&this_pc) {
                    crate::control::remote::factories::release_lease(std::path::Path::new(root));
                    self.factory_tick
                        .running
                        .retain(|r| !folder::same_root(&r.root, root));
                    self.factory_tick
                        .leased
                        .retain(|r| !folder::same_root(r, root));
                    self.toast("Factory stopped.", pal().accent);
                } else {
                    let reply = self.control.send_factory_action(&home, root, "stop");
                    if reply.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                        self.toast(format!("Factory stopped on {}.", home), pal().accent);
                    } else {
                        let err = reply
                            .get("error")
                            .and_then(|v| v.as_str())
                            .unwrap_or("That PC is offline; the factory waits there.");
                        self.toast(err.to_string(), pal().warn);
                    }
                }
            }
            factories::ChipAction::TakeOverHere => {
                let old = home;
                match crate::control::remote::factories::move_home_pc(
                    &mut self.settings,
                    root,
                    &this_pc,
                    &this_pc,
                ) {
                    Ok(canon) => {
                        self.save_settings();
                        if !old.is_empty() && !old.eq_ignore_ascii_case(&this_pc) {
                            let _ = self.control.send_factory_action(&old, &canon, "stop");
                        }
                        self.toast("Factory runs on this PC.", pal().ok);
                    }
                    Err(e) => self.toast(e, pal().warn),
                }
            }
        }
        cx.notify();
    }

    fn render_one_home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();

        // Block 1: one box, one button. No provider, model or engine question.
        let start_body = div()
            .flex()
            .flex_col()
            .gap(px(SM))
            .w_full()
            .child(self.input_box("oneidea", "What do you want to build?", window, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(MD))
                    .w_full()
                    .child(
                        one_btn("one-start", "START", p.ok, true).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.one_start_project(cx);
                            },
                        )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(help_line("Create the folder and first ticket.")),
                    ),
            )
            .into_any_element();

        // Block 2: at most 4 factories (pinned first, hottest, then recent),
        // each with pin, state, and the `this PC` / `Runs on <PC>` chip menu.
        let find = self.input_text("onefind").trim().to_string();
        let searching = !find.is_empty();
        let cur = self.settings.last_cwd.trim().to_string();
        let pins = self.settings.factory_pins.clone();
        let (this_pc, pcs, peer_uses) = self.one_peer_ui();
        let mut count_line = String::new();
        let width = f32::from(window.viewport_size().width);
        let mut tiles = Vec::new();
        let mut list = div().flex().flex_col().gap(px(MD)).w_full();
        if searching {
            let (rows, total) = crate::folder::home_factories(
                &self.settings.known_dirs,
                &pins,
                &find,
                crate::folder::SEARCH_PROJECTS,
            );
            count_line = format!("{} match{}", total, if total == 1 { "" } else { "es" });
            if rows.is_empty() {
                list = list.child(help_line("No project matches that name."));
            }
            for kd in rows {
                let name = crate::folder::directory_of(std::path::Path::new(&kd.root))
                    .map(|d| d.name)
                    .unwrap_or_else(|_| kd.root.clone());
                let home = self.one_factory_home(&kd.root, &peer_uses, &this_pc);
                let online = home.eq_ignore_ascii_case(&this_pc)
                    || pcs
                        .iter()
                        .find(|p| p.name.eq_ignore_ascii_case(&home))
                        .map(|p| p.online)
                        .unwrap_or(false);
                let row = HomeRowView {
                    state: if kd.archived {
                        "Archived".to_string()
                    } else {
                        factories::factory_state_line(std::path::Path::new(&kd.root))
                    },
                    pc_label: factories::chip_label(&this_pc, &home, online),
                    read_only: !home.eq_ignore_ascii_case(&this_pc),
                    home_pc: home,
                    pinned: crate::folder::is_pinned(&pins, &kd.root),
                    archived: kd.archived,
                    current: !kd.archived && crate::folder::same_root(&kd.root, &cur),
                    root: kd.root.clone(),
                    name,
                };
                tiles.push(self.one_home_factory_row(
                    div().flex().flex_col().flex_1().min_w_0(),
                    row,
                    &this_pc,
                    &pcs,
                    cx,
                ));
            }
        } else {
            let strip = factories::home_strip(
                &self.settings.known_dirs,
                &pins,
                &self.factory_tick.uses,
                &peer_uses,
                &self.settings.factory_home_pc,
                &this_pc,
                &pcs,
                crate::util::now_ms().max(0) as u64,
                &cur,
            );
            if !strip.line.is_empty() {
                count_line = strip.line;
            }
            if strip.rows.is_empty() {
                list = list.child(help_line(factories::EMPTY));
            }
            for r in strip.rows {
                let row = HomeRowView {
                    root: r.root,
                    name: r.name,
                    pinned: r.pinned,
                    archived: r.archived,
                    current: r.current,
                    state: r.state,
                    home_pc: r.home_pc,
                    pc_label: r.pc_label,
                    read_only: r.read_only,
                };
                tiles.push(self.one_home_factory_row(
                    div().flex().flex_col().flex_1().min_w_0(),
                    row,
                    &this_pc,
                    &pcs,
                    cx,
                ));
            }
        }
        let cols = factories::grid_columns(width);
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            let mut row = div().flex().gap(px(SM)).w_full().flex_none();
            for _ in 0..cols {
                row = row.child(tiles.next().unwrap_or_else(|| div().flex_1().min_w_0()));
            }
            list = list.child(row);
        }
        let projects_body = list
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SM))
                    .w_full()
                    .child(div().flex_1().min_w_0().child(self.input_box(
                        "onefind",
                        "Find a project",
                        window,
                        cx,
                    )))
                    .when(!count_line.is_empty(), |el| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(MONO))
                                .text_color(hx(p.dim))
                                .flex_none()
                                .child(count_line),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SM))
                    .w_full()
                    .pt(px(XS))
                    .child(div().flex_1().min_w_0().child(self.input_box(
                        "onedir",
                        "Folder path",
                        window,
                        cx,
                    )))
                    .child(
                        one_btn("one-open-folder", "OPEN FOLDER", p.accent, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.one_open_dir_from_input(cx);
                            }),
                        ),
                    ),
            );

        // Block 3: the Assistant panel — plain words, whitelisted actions.
        let mut assistant_body = div().flex().flex_col().gap(px(SM)).w_full();
        if !self.one.assistant_reply.is_empty() {
            assistant_body = assistant_body.child(
                div()
                    .w_full()
                    .p(px(SM))
                    .rounded(px(CONTROL))
                    .bg(hx(p.inset))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(MONO))
                            .text_color(hx(p.secondary))
                            .whitespace_normal()
                            .child(self.one.assistant_reply.clone()),
                    ),
            );
        }
        assistant_body = assistant_body
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SM))
                    .w_full()
                    .child(div().flex_1().min_w_0().child(self.input_box(
                        "oneask",
                        "Ask about a project or a step",
                        window,
                        cx,
                    )))
                    .child(
                        one_btn("one-assistant", "ASK", p.highlight, false).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.one_assistant_submit(cx);
                            },
                        )),
                    ),
            )
            .child(help_line(if crate::fleet_core::enabled() {
                "Work on <project> · pc <name> job <task> · answer <ID> <reply>"
            } else {
                "Start or open a project, explain a step, or catch up."
            }));

        let pair = |left: Div, right: Div| {
            let wrap = |v| {
                div()
                    .flex()
                    .min_w_0()
                    .when(width >= 840., |e| e.flex_1())
                    .child(v)
            };
            div()
                .flex()
                .flex_none()
                .w_full()
                .gap(px(MD))
                .when(width < 840., |e| e.flex_col())
                .child(wrap(left))
                .child(wrap(right))
        };
        let running = self.wb_ui.running_count() + self.live_count();
        let wide = width >= 1000.;
        let mut assistant_card = Some(unix_card(
            "Assistant",
            "Brief · pinned",
            p.highlight,
            assistant_body.into_any_element(),
        ));
        let mut left = div()
            .id("one-home-scroll")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(LG))
            .p(px(LG))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(MD))
                    .child(
                        div()
                            .text_size(px(TITLE))
                            .font_weight(FontWeight::BOLD)
                            .child("Projects"),
                    )
                    .child(div().flex_1().h(px(1.)).bg(hx(p.border)))
                    .child(pill(format!("{running} running"), p.accent, 0.1, p.accent)),
            )
            .children(fleet_rows(false))
            .child(projects_body.id("one-factories").flex_none());
        if wide {
            left = left.child(unix_card("Start a project", "", p.ok, start_body));
        } else {
            left = left.child(pair(
                unix_card("Start a project", "", p.ok, start_body),
                assistant_card.take().unwrap(),
            ));
        }
        left = left
            .child(pair(
                unix_card(
                    "Freebuff",
                    "Chats",
                    p.warn,
                    {
                        let fb = crate::freebuff_queue::scan_shared();
                        if crate::freebuff_queue::ready() {
                            crate::views_freebuff::freebuff_panel(fb.as_ref()).into_any_element()
                        } else {
                            help_line("Loading Freebuff chats...").into_any_element()
                        }
                    },
                ),
                unix_card(
                    "Freecode",
                    "Workers",
                    p.accent,
                    {
                        let fc = crate::freecode_queue::scan_shared();
                        if crate::freecode_queue::ready() {
                            crate::views_freecode::freecode_panel(fc.as_ref()).into_any_element()
                        } else {
                            help_line("Loading Freecode workers...").into_any_element()
                        }
                    },
                ),
            ))
            .child(unix_card(
                "Chat activity",
                "Newest first",
                p.ok,
                crate::views_chat_activity::activity_body(&self.wb_ui.activity).into_any_element(),
            ));

        let mut shell = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .child(left);
        if wide {
            shell = shell.child(
                div()
                    .id("one-home-brief")
                    .w(px(360.))
                    .flex_none()
                    .h_full()
                    .overflow_y_scroll()
                    .border_l_1()
                    .border_color(hx(p.border))
                    .p(px(LG))
                    .child(assistant_card.take().unwrap()),
            );
        }
        shell.into_any_element()
    }

    fn render_one_empty_board(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let body = div().children(fleet_rows(true))
            .flex()
            .flex_col()
            .gap(px(SM))
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(SMALL))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child(
                        "No project folder is open yet. Type what you want to build on HOME and press START.",
                    ),
            )
            .child(
                one_btn("one-go-home", "GO TO HOME", p.accent, true).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.one.screen = OneScreen::Home;
                        cx.notify();
                    },
                )),
            );
        div()
            .flex_1()
            .w_full()
            .px(px(LG))
            .pt(px(MD))
            .child(unix_card(
                "BOARD",
                "the folder is the source of truth",
                p.accent,
                body.into_any_element(),
            ))
            .into_any_element()
    }

    fn render_one_board(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let Some(root) = self.one_dir() else {
            return self.render_one_empty_board(cx);
        };
        let name = folder::directory_of(&root)
            .map(|d| d.name)
            .unwrap_or_else(|_| root.display().to_string());

        let (tickets, ages): (Vec<_>, Vec<_>) = folder::ticket_files(&root)
            .map(|(path, ticket)| {
                let age = path
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.elapsed().ok())
                    .map(|d| d.as_secs());
                (ticket, board::edited(age))
            })
            .unzip();
        let board = crate::board::from_tickets(tickets);
        let root_key = root.display().to_string();
        let archived = self
            .settings
            .known_dirs
            .iter()
            .find(|k| folder::same_root(&k.root, &root_key))
            .map(|k| k.archived)
            .unwrap_or(false);
        let walk = if self.one.linted_root == root_key {
            self.one.walk_report.clone()
        } else {
            None
        };

        // PROJECT header: pin toggle + the `Runs on <PC>` chip menu (§5.2, §5.11).
        let (hdr_this_pc, hdr_pcs, hdr_peer_uses) = self.one_peer_ui();
        let hdr_home = self.one_factory_home(&root_key, &hdr_peer_uses, &hdr_this_pc);
        let hdr_online = hdr_home.eq_ignore_ascii_case(&hdr_this_pc)
            || hdr_pcs
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(&hdr_home))
                .map(|p| p.online)
                .unwrap_or(false);
        let hdr_chip = factories::chip_label(&hdr_this_pc, &hdr_home, hdr_online);
        let hdr_pinned = folder::is_pinned(&self.settings.factory_pins, &root_key);
        let hdr_root_pin = root_key.clone();
        let hdr_root_chip = root_key.clone();
        let header_right = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .child(
                one_btn(
                    "one-board-pin",
                    if hdr_pinned { "UNPIN" } else { "PIN" },
                    p.ok,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let root = hdr_root_pin.clone();
                    this.one_toggle_pin(&root, cx);
                })),
            )
            .child(
                one_btn(
                    "one-board-pc",
                    hdr_chip,
                    if hdr_home.eq_ignore_ascii_case(&hdr_this_pc) {
                        p.accent
                    } else {
                        p.warn
                    },
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let root = hdr_root_chip.clone();
                    let open = this
                        .one
                        .factory_menu_root
                        .as_deref()
                        .map(|r| folder::same_root(r, &root))
                        .unwrap_or(false);
                    this.one.factory_menu_root = if open { None } else { Some(root) };
                    cx.notify();
                })),
            )
            .child(
                one_btn(
                    "one-archive",
                    if archived { "UNARCHIVE" } else { "ARCHIVE" },
                    p.warn,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.one_archive_toggle(cx);
                })),
            )
            .child(
                one_btn("one-old-board", "OPEN OLD WORKBENCH", p.highlight, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.one_open_old(Nav::Workbench, cx);
                    }),
                ),
            )
            .child(
                one_btn("one-lint", "LINT FOLDER", p.accent, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        let raw = this.settings.last_cwd.trim().to_string();
                        let root = std::path::PathBuf::from(raw);
                        let report = crate::folder::walktest(&root);
                        this.one.linted_root = root.display().to_string();
                        this.one.walk_report = Some(report);
                        cx.notify();
                    },
                )),
            )
            .into_any_element();

        let summary = board_summary(board.tickets.len(), board.needs_you.len());
        let mut top = div().flex().flex_col().gap(px(SM)).w_full().child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(SMALL))
                .text_color(hx(p.secondary))
                .child(summary),
        );
        if let Some(w) = &walk {
            top = top.child(walk_report_view(w));
        }

        // The one simple loop: one ribbon, one main action (1970s Unix style:
        // bracketed steps, `->` arrows, inverse video on the current step).
        let step = ribbon_step(&board);
        let ribbon_labels = ["1 IDEA", "2 PLAN", "3 BUILD", "4 REVIEW", "DONE"];
        let mut ribbon = div().flex().items_center().gap(px(XS)).flex_wrap();
        for (i, label) in ribbon_labels.iter().enumerate() {
            let lit = i == step;
            if i > 0 {
                ribbon = ribbon.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(p.dim))
                        .child("->"),
                );
            }
            ribbon = ribbon.child(
                div()
                    .px(px(SM))
                    .py(px(XS))
                    .rounded(px(CONTROL))
                    .border_1()
                    .border_color(if lit { hx(p.accent) } else { hx(p.border) })
                    .bg(if lit { hx(p.accent) } else { hx(p.inset) })
                    .font_family(FONT_MONO)
                    .font_weight(if lit {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_size(px(MONO))
                    .text_color(hx(if lit { p.inset } else { p.dim }))
                    .child(format!("[{}]", label)),
            );
        }
        let now_ms = crate::util::now_ms();
        let agent_stats = crate::agent_stats::state_or_scan(&crate::buffy_ctl::loop_dir(), now_ms);
        let (action_label, action_ticket) = crate::agent_stats::next_action(&board, &agent_stats);
        let action_ticket_click = action_ticket.clone();
        let ribbon_row = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .w_full()
            .flex_wrap()
            .child(ribbon)
            .child(div().flex_1())
            .child(
                one_btn("one-next", action_label, p.ok, true).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let id = action_ticket_click.clone();
                        match id {
                            Some(tid) => {
                                this.one.selected_ticket = Some(tid.clone());
                                this.toast(format!("Selected card #{}.", tid), pal().accent);
                            }
                            None => {
                                if action_label == "ALL DONE" {
                                    this.toast("All cards are done.", pal().ok);
                                } else {
                                    this.toast(
                                        "No cards yet. Type a note below to add one, or start with the Start box on HOME.",
                                        pal().warn,
                                    );
                                }
                            }
                        }
                        cx.notify();
                    },
                )),
            );
        let statuses = self.wb_ui.up_statuses.clone();
        let plan = team_plan(&statuses, self.settings.team_manager_model == "builtin");
        let flow_body = div()
            .flex()
            .flex_col()
            .gap(px(SM))
            .w_full()
            .children(fleet_rows(true))
            .child(ribbon_row)
            .child(help_line(&plan.line()))
            .when(
                self.one
                    .factory_menu_root
                    .as_deref()
                    .map(|r| folder::same_root(r, &root_key))
                    .unwrap_or(false),
                |el| {
                    el.child(factory_menu_view(
                        &root_key,
                        &hdr_home,
                        &hdr_this_pc,
                        &hdr_pcs,
                        cx,
                    ))
                },
            );

        // Live agents card: plain counts, who works now, what is stuck, the
        // finished-today chart and the NEEDS YOU cue when items wait. Every
        // number comes from the state file the tick writes from real sources.
        let waiting = self.needs.items.len();
        let cue_text = needs_cue_line(
            waiting,
            self.needs.items.first().map(|i| i.question.as_str()),
        );
        let mut live_body = div().flex().flex_col().gap(px(MD)).w_full();
        if waiting > 0 {
            live_body = live_body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SM))
                    .w_full()
                    .px(px(SM))
                    .py(px(SM))
                    .rounded(px(CONTROL))
                    .bg(hxa(p.bad, 0.12))
                    .border_1()
                    .border_color(hxa(p.bad, 0.55))
                    .child(pill(format!("NEEDS YOU · {}", waiting), p.bad, 0.2, p.bad))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.))
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(SMALL))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .child(cue_text),
                    )
                    .child(
                        one_btn("one-needs-cue-open", "OPEN NEEDS YOU", p.bad, true).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.one.screen = OneScreen::NeedsYou;
                                this.needs.mark_read();
                                window.focus(&this.focus_root, cx);
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
        live_body = live_body
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SM))
                    .w_full()
                    .flex_wrap()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(BODY))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .child(agent_stats.totals_line()),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(MONO))
                            .text_color(hx(p.dim))
                            .child("buffdeck ctl agents"),
                    ),
            )
            .child(help_line(&agent_stats.lanes_line()));

        let working_col = {
            let mut col = div().flex().flex_col().gap(px(XS)).flex_1().min_w(px(180.));
            col = col.child(section_label(
                format!("WORKING NOW · {}", agent_stats.working.len()),
                p.dim,
            ));
            if agent_stats.running.is_none() {
                col = col.child(help_line("Working now unknown: one source is missing."));
            } else if agent_stats.working.is_empty() {
                col = col.child(help_line("Nobody is working right now."));
            } else {
                for w in &agent_stats.working {
                    col = col.child(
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
                                    .bg(hx(p.accent)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .text_size(px(SMALL))
                                    .text_color(hx(p.text))
                                    .whitespace_normal()
                                    .child(format!("{} · {}", w.who, w.what)),
                            ),
                    );
                }
            }
            col
        };

        let stuck_col = {
            let mut col = div().flex().flex_col().gap(px(XS)).flex_1().min_w(px(200.));
            col = col.child(section_label(
                format!("STUCK OR BLOCKED · {}", agent_stats.stuck.len()),
                p.dim,
            ));
            const SHOWN: usize = 5;
            if agent_stats.blocked.is_none() && agent_stats.stuck.is_empty() {
                col = col.child(help_line(
                    "Blocked count unknown: flock ledger not seen on this PC.",
                ));
            } else if agent_stats.stuck.is_empty() {
                col = col.child(help_line("Nothing is stuck."));
            } else {
                for s in agent_stats.stuck.iter().take(SHOWN) {
                    col = col.child(
                        div()
                            .flex()
                            .flex_col()
                            .w_full()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(SMALL))
                                    .text_color(hx(p.warn))
                                    .whitespace_normal()
                                    .child(format!("{} · {}", s.source, s.what)),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(MONO))
                                    .text_color(hx(p.dim))
                                    .whitespace_normal()
                                    .child(s.reason.clone()),
                            ),
                    );
                }
                if agent_stats.stuck.len() > SHOWN {
                    col = col.child(help_line(&format!(
                        "+{} more stuck · buffdeck ctl agents",
                        agent_stats.stuck.len() - SHOWN
                    )));
                }
                if agent_stats.blocked.is_none() {
                    col = col.child(help_line(
                        "Blocked count unknown: flock ledger not seen on this PC.",
                    ));
                }
            }
            col
        };

        let chart_col = {
            let chart = &agent_stats.chart;
            let mut col = div().flex().flex_col().gap(px(XS)).w(px(280.)).flex_none();
            col = col.child(section_label("DONE TODAY", p.dim));
            if !chart.known {
                col = col.child(help_line("Chart unknown: no source with completion times."));
            } else {
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(BODY))
                        .text_color(hx(p.ok))
                        .child(format!("{} done today", chart.total)),
                );
                let heights = chart_bars(chart);
                let bars = (0..crate::agent_stats::CHART_HOURS).map(|h| {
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
                col = col
                    .child(
                        div()
                            .id("one-done-chart")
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
                let hours = chart.hours_text();
                if hours.is_empty() {
                    col = col.child(help_line("No completions yet today."));
                } else {
                    col = col.child(help_line(&format!("Finished at: {}", hours)));
                }
                if !chart.unknown.is_empty() {
                    col = col.child(help_line(&format!(
                        "No finish times from: {}.",
                        chart.unknown.join(", ")
                    )));
                }
            }
            col
        };

        live_body = live_body.child(
            div()
                .flex()
                .items_start()
                .gap(px(LG))
                .w_full()
                .flex_wrap()
                .child(working_col)
                .child(stuck_col)
                .child(chart_col),
        );

        let mut page = div()
            .id("one-board-scroll")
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
                &name.to_uppercase(),
                &root.display().to_string(),
                p.accent,
                Some(header_right),
            ))
            .child(unix_card(
                "Workflow",
                "Project steps",
                p.accent,
                flow_body.into_any_element(),
            ))
            .child(unix_card(
                "Live agents",
                "real sources · refreshed every tick",
                p.accent,
                live_body.into_any_element(),
            ))
            .child(unix_card(
                "Project check",
                "Folder and tickets",
                p.ok,
                top.into_any_element(),
            ));

        // 7 columns read straight from the folder; no drag, no editing in the slice.
        let (_, width) = board::layout(window.viewport_size().width.into());
        let mut cols = div()
            .flex_none()
            .flex()
            .gap(px(SM))
            .w_full()
            .items_start()
            .flex_wrap()
            .pb(px(SM));
        for (ci, stage) in COLUMNS.iter().enumerate() {
            let column = div()
                .id(format!("one-col-{}", ci))
                .w(px(width))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(SM))
                .p(px(SM))
                .rounded(px(CONTROL))
                .bg(hx(p.inset))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(
                    format!("{} · {}", stage.label(), board.columns[ci].len()),
                    p.dim,
                ));
            let mut cards = div()
                .id(format!("tickets-{ci}"))
                .max_h(px(256.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(SM));
            for &ti in &board.columns[ci] {
                if let Some(t) = board.tickets.get(ti) {
                    let selected = self.one.selected_ticket.as_deref() == Some(t.id.as_str());
                    let tid = t.id.clone();
                    let needs = board.needs_you.contains(&ti);
                    let (title, state, age, meta) =
                        board::parts(&t.title, *stage, &ages[ti], &t.id);
                    let tone = match stage {
                        TicketStage::Done => p.ok,
                        TicketStage::Review => p.warn,
                        TicketStage::Building => p.accent,
                        _ => p.dim,
                    };
                    let mut ticket = div()
                        .flex_none()
                        .min_w_0()
                        .id(format!("one-ticket-{}", t.id))
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(XS))
                        .p(px(SM))
                        .rounded(px(CONTROL))
                        .cursor_pointer()
                        .map(style::control)
                        .bg(if selected {
                            hxa(p.accent, 0.16)
                        } else {
                            hx(p.panel)
                        })
                        .border_1()
                        .border_color(if selected {
                            hxa(p.accent, 0.7)
                        } else {
                            hx(p.border)
                        })
                        .hover(|s| s.border_color(hxa(p.accent, 0.5)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.one.selected_ticket = Some(tid.clone());
                            cx.notify();
                        }))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(SMALL))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .child(title.to_owned()),
                        )
                        .child(div().flex().child(pill(state, tone, 0.1, tone)))
                        .child(
                            div()
                                .flex()
                                .gap(px(XS))
                                .text_size(px(MONO))
                                .text_color(hx(p.dim))
                                .child(age.to_owned())
                                .child(div().flex_1().min_w_0().truncate().child(meta)),
                        );
                    if needs {
                        ticket = ticket.child(pill("NEEDS YOU", p.warn, 0.12, p.warn));
                    }
                    if let Some(lane) = agent_stats.lane_for(t) {
                        let agent_tone = if lane.state == "running" {
                            p.accent
                        } else {
                            p.warn
                        };
                        // Full badge text wraps inside the narrow ticket card so
                        // the lane and state stay readable at every column width.
                        ticket = ticket.child(
                            div()
                                .w_full()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(MONO))
                                .text_color(hx(agent_tone))
                                .whitespace_normal()
                                .px(px(SM))
                                .py(px(XS))
                                .rounded(px(CONTROL))
                                .bg(hxa(agent_tone, 0.1))
                                .child(board::agent_badge(lane.name, lane.pill())),
                        );
                    }
                    cards = cards.child(ticket);
                }
            }
            if board.columns[ci].is_empty() {
                cards = cards.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(p.dim))
                        .child(board::EMPTY),
                );
            }
            cols = cols.child(column.child(cards));
        }

        if let Some(sel) = self.one.selected_ticket.clone()
            && let Some(t) = board.tickets.iter().find(|t| t.id == sel)
        {
            let detail = div()
                .flex()
                .flex_col()
                .gap(px(XS))
                .w_full()
                .child(key_value(
                    "TICKET",
                    format!("#{} {}", t.id, t.title),
                    p.secondary,
                ))
                .child(
                    div()
                        .flex()
                        .child(pill(t.stage.label(), p.accent, 0.1, p.accent)),
                )
                .child(key_value(
                    "SPEC",
                    t.spec.clone().unwrap_or_else(|| "—".into()),
                    p.secondary,
                ))
                .child(key_value(
                    "ENGINE",
                    t.engine
                        .clone()
                        .unwrap_or_else(|| "Buffy picks one on TEAM".into()),
                    p.secondary,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SM))
                        .w_full()
                        .pt(px(XS))
                        .child(div().flex_1().min_w_0().child(self.input_box(
                            "onecompose",
                            "$ what do you want to change? (saved to context.md)",
                            window,
                            cx,
                        )))
                        .child(one_btn("one-note", "SAVE NOTE", p.accent, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.one_note_submit(cx);
                            }),
                        )),
                );
            page = page.child(unix_card(
                "SELECTED TICKET",
                "read from the folder · notes go into context.md",
                p.highlight,
                detail.into_any_element(),
            ));
        }

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(page.child(cols))
            .into_any_element()
    }

    fn render_one_team(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let statuses = self.wb_ui.up_statuses.clone();
        let agent_stats =
            crate::agent_stats::state_or_scan(&crate::buffy_ctl::loop_dir(), crate::util::now_ms());
        let pool = crate::engine::pool_from_statuses(&statuses, &self.settings);
        let ready = crate::engine::free_pool(&pool).len();
        let engines = crate::engine::distinct_engines(&pool);
        let picked = crate::uptime::pick_next_engine(&statuses).cloned();

        // One live line: what Buffy sees right now.
        let live_line = match self.one_dir() {
            Some(root) if root.is_dir() => {
                let board = crate::board::board_from_folder(&root);
                let (act, _) = crate::agent_stats::next_action(&board, &agent_stats);
                let state = if board.tickets.is_empty() {
                    "no tickets yet".to_string()
                } else {
                    board_summary(board.tickets.len(), board.needs_you.len())
                };
                format!(
                    "Buffy: {}, next step: {}. Agents: {}. Free sources ready: {}.",
                    state,
                    act,
                    agent_stats.totals_line(),
                    ready
                )
            }
            _ => format!(
                "Buffy: no project open yet. Agents: {}. Free sources ready: {}.",
                agent_stats.totals_line(),
                ready
            ),
        };

        let model_row = |name: &str, role: &str, active: &str, options: Vec<AnyElement>| -> Div {
            let mut row = div()
                .flex()
                .items_center()
                .gap(px(MD))
                .w_full()
                .flex_wrap()
                .py(px(XS))
                .child(
                    div()
                        .w(px(90.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(SMALL))
                        .text_color(hx(p.text))
                        .child(name.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.))
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(p.secondary))
                        .whitespace_normal()
                        .child(role.to_string()),
                )
                .child(pill(active, p.accent, 0.1, p.accent));
            for opt in options {
                row = row.child(opt);
            }
            row
        };

        let mgr_builtin = self.settings.team_manager_model == "builtin";
        let buffy_opts = vec![
            one_btn("one-buffy-auto", "AUTO — FREE FIRST", p.ok, !mgr_builtin)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.team_manager_model = "auto".into();
                    this.save_settings();
                    this.toast("Buffy uses Auto — free first.", pal().ok);
                    cx.notify();
                }))
                .into_any_element(),
            one_btn("one-buffy-rules", "BUILT-IN RULES", p.accent, mgr_builtin)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.team_manager_model = "builtin".into();
                    this.save_settings();
                    this.toast("Buffy uses built-in rules (no model).", pal().accent);
                    cx.notify();
                }))
                .into_any_element(),
        ];
        let assistant_model = if self.settings.team_assistant_model == "auto" {
            "Auto — free first".to_string()
        } else {
            self.settings.team_assistant_model.clone()
        };
        let assistant_opts = vec![
            one_btn("one-assistant-auto", "AUTO — FREE FIRST", p.ok, true)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.team_assistant_model = "auto".into();
                    this.save_settings();
                    this.toast("The Assistant uses Auto — free first.", pal().ok);
                    cx.notify();
                }))
                .into_any_element(),
        ];
        let team_body = div()
            .flex()
            .flex_col()
            .gap(px(SM))
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child(live_line),
            )
            .child(model_row(
                "Buffy",
                "Manager. Runs the board, picks the next step and moves to the next free source.",
                if mgr_builtin {
                    "Built-in rules"
                } else {
                    "Auto — free first"
                },
                buffy_opts,
            ))
            .child(model_row(
                "Assistant",
                "Your helper. Answers you on HOME and uses a different model from Buffy when one is ready.",
                &assistant_model,
                assistant_opts,
            ));

        // One team: every worker gets a clear job in the same loop.
        let plan = team_plan(&statuses, mgr_builtin);
        let plan_row = |worker: &str, role: &str, state: &str, color: u32| -> Div {
            div()
                .flex()
                .items_center()
                .gap(px(SM))
                .w_full()
                .py(px(XS))
                .child(
                    div()
                        .w(px(150.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(SMALL))
                        .text_color(hx(p.text))
                        .truncate()
                        .child(worker.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(p.dim))
                        .whitespace_normal()
                        .child(role.to_string()),
                )
                .child(pill(state, color, 0.1, color))
        };
        let next_job = match self.one_dir() {
            Some(root) if root.is_dir() => {
                let (act, _) = crate::agent_stats::next_action(
                    &crate::board::board_from_folder(&root),
                    &agent_stats,
                );
                format!("next: {}", act)
            }
            _ => "start a project on HOME".to_string(),
        };
        let mut plan_col = div()
            .flex()
            .flex_col()
            .gap(px(XS))
            .w_full()
            .child(plan_row(
                "Buffy · manager",
                &format!("runs the board · {}", next_job),
                if mgr_builtin {
                    "Built-in rules"
                } else {
                    "Auto — free first"
                },
                p.highlight,
            ))
            .child(plan_row(
                "Assistant · helper",
                "answers on HOME · starts and opens projects · explains steps",
                &assistant_model,
                p.highlight,
            ));
        for lane in &agent_stats.lanes {
            let color = match lane.state {
                "running" => p.accent,
                "waiting" => p.warn,
                "blocked" => p.bad,
                "idle" => p.ok,
                _ => p.dim,
            };
            plan_col = plan_col.child(plan_row(
                lane.name,
                &lane.counts_line(crate::util::now_ms()),
                lane.pill(),
                color,
            ));
        }
        if plan.lead.is_empty() {
            plan_col = plan_col.child(plan_row(
                "Crew",
                "no free engine ready right now · Buffy keeps the loop with built-in rules",
                "Waiting",
                p.warn,
            ));
        } else {
            plan_col = plan_col.child(plan_row(
                &format!("{} · lead", plan.lead),
                "builds the next ready card",
                "Ready",
                p.ok,
            ));
            if !plan.companion.is_empty() {
                plan_col = plan_col.child(plan_row(
                    &format!("{} · companion", plan.companion),
                    "reviews the work and takes over the moment the lead stalls",
                    "Ready",
                    p.ok,
                ));
            }
            for fb in &plan.fallbacks {
                plan_col = plan_col.child(plan_row(
                    &format!("{} · fallback", fb),
                    "next free source when the lead and companion are out",
                    "Ready",
                    p.ok,
                ));
            }
        }
        for w in &plan.working {
            plan_col = plan_col.child(plan_row(
                &format!("{} · working", w),
                "busy on a card right now",
                "Working",
                p.accent,
            ));
        }

        // Crew rows from real local uptime facts.
        let mut crew = div().flex().flex_col().gap(px(SM)).w_full();
        let supply_color = if ready >= 3 {
            p.ok
        } else if ready > 0 {
            p.accent
        } else {
            p.warn
        };
        crew = crew.child(
            div()
                .flex()
                .items_center()
                .gap(px(SM))
                .w_full()
                .flex_wrap()
                .child(pill(
                    format!(
                        "{} ready source{}",
                        ready,
                        if ready == 1 { "" } else { "S" }
                    ),
                    supply_color,
                    0.12,
                    supply_color,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(p.dim))
                        .child(format!(
                            "on {} engine{} · never picks a paid plan",
                            engines,
                            if engines == 1 { "" } else { "s" }
                        )),
                )
                .child(div().flex_1())
                .child(
                    one_btn("one-up-refresh", "REFRESH", p.accent, false).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.wb_uptime_refresh_now(cx);
                        },
                    )),
                )
                .child(
                    one_btn(
                        "one-start-next",
                        match &picked {
                            Some(e) => format!("START NEXT · {}", e.label.to_uppercase()),
                            None => "NO READY ENGINE".to_string(),
                        },
                        if picked.is_some() { p.ok } else { p.dim },
                        picked.is_some(),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.wb_uptime_next(window, cx);
                    })),
                ),
        );
        if statuses.is_empty() {
            crew = crew.child(help_line("Checking engines…"));
        }
        for s in &statuses {
            let color = state_color(s.state);
            let mut row = div()
                .flex()
                .items_center()
                .gap(px(MD))
                .w_full()
                .px(px(MD))
                .py(px(SM))
                .rounded(px(CONTROL))
                .bg(hx(p.inset))
                .border_1()
                .border_color(hxa(color, 0.3))
                .child(
                    div()
                        .w(px(120.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(SMALL))
                        .text_color(hx(p.text))
                        .child(s.label),
                )
                .child(pill(engine_state_text(s.state), color, 0.1, color))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(p.dim))
                        .whitespace_normal()
                        .child(engine_detail_text(&s.detail)),
                );
            if s.id == "freebuff-cli" {
                let on = self
                    .settings
                    .provider_slots
                    .first()
                    .is_some_and(|sl| sl.enabled);
                row = row.child(
                    one_btn(
                        "one-fb-toggle",
                        if on { "ON" } else { "OFF" },
                        if on { p.ok } else { p.dim },
                        on,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(slot) = this.settings.provider_slots.first_mut() {
                            slot.enabled = !slot.enabled;
                            let on = slot.enabled;
                            this.save_settings();
                            this.last_snapshot_ms = 0;
                            this.toast(
                                if on {
                                    "Freebuff CLI slot is on (you still start each tab)."
                                } else {
                                    "Freebuff CLI slot is off."
                                },
                                if on { pal().ok } else { pal().accent },
                            );
                        }
                        cx.notify();
                    })),
                );
            } else {
                row = row.child(pill("AUTO", p.dim, 0.08, p.dim));
            }
            crew = crew.child(row);
        }

        // Switches: factories in motion, Freebuff key fallback, training consent.
        let motion_on = self.settings.factories_in_motion;
        let fallback_on = self.settings.auto_model_fallback;
        let training_on = self.settings.allow_training_free_models;
        let motion_line = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child("Keep 4 factories in motion. Projects used recently or pinned stay active; gates and acks never change."),
            )
            .child(
                one_btn(
                    "one-motion-toggle",
                    if motion_on { "ON" } else { "OFF" },
                    if motion_on { p.ok } else { p.dim },
                    motion_on,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.factories_in_motion = !this.settings.factories_in_motion;
                    let on = this.settings.factories_in_motion;
                    this.save_settings();
                    this.toast(
                        if on {
                            "Factories in motion: ON"
                        } else {
                            "Factories in motion: OFF (board only)"
                        },
                        pal().accent,
                    );
                    cx.notify();
                })),
            );
        let fallback_line = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child("Auto model fallback: let Buffy pick the next free row on a limit. Freebuff keys still need both fair-use acks and the slot switch; a Paid plan row is never picked."),
            )
            .child(
                one_btn(
                    "one-auto-fallback",
                    if fallback_on { "ON" } else { "OFF" },
                    if fallback_on { p.ok } else { p.dim },
                    fallback_on,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.settings.auto_model_fallback
                        && !(this.settings.freebuff_ack && this.settings.freebuff_automation_ack)
                    {
                        this.toast(
                            "Turn on both Freebuff fair-use acks in CONFIG → ACCOUNTS first.",
                            pal().warn,
                        );
                        cx.notify();
                        return;
                    }
                    this.settings.auto_model_fallback = !this.settings.auto_model_fallback;
                    let on = this.settings.auto_model_fallback;
                    this.save_settings();
                    this.toast(
                        if on {
                            "Auto model fallback: ON"
                        } else {
                            "Auto model fallback: OFF"
                        },
                        pal().accent,
                    );
                    cx.notify();
                })),
            );
        let training_line = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child("Allow free models that show a training notice when no clean free row is left. Consent is saved once and can be turned off here."),
            )
            .child(
                one_btn(
                    "one-training-toggle",
                    if training_on { "ON" } else { "OFF" },
                    if training_on { p.ok } else { p.dim },
                    training_on,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.allow_training_free_models =
                        !this.settings.allow_training_free_models;
                    let on = this.settings.allow_training_free_models;
                    this.save_settings();
                    this.toast(
                        if on {
                            "Training-notice free models: allowed"
                        } else {
                            "Training-notice free models: need consent again"
                        },
                        pal().accent,
                    );
                    cx.notify();
                })),
            );

        // Takeover when I'm away (D1, default OFF; away after 10 min).
        let takeover_on = self.settings.takeover_when_away;
        let away_mins = self.settings.away_after_mins;
        let takeover_line = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child("Takeover when I'm away. OFF: motion stops starting new runs while you are away. ON: Buffy keeps the same 4 slots moving while away."),
            )
            .child(
                one_btn(
                    "one-away-after",
                    format!("AWAY AFTER {} MIN", away_mins),
                    p.accent,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let next = match this.settings.away_after_mins {
                        10 => 30,
                        30 => 60,
                        _ => 10,
                    };
                    this.settings.away_after_mins = next;
                    this.save_settings();
                    this.toast(format!("Away after {} min", next), pal().accent);
                    cx.notify();
                })),
            )
            .child(
                one_btn(
                    "one-takeover-toggle",
                    if takeover_on { "ON" } else { "OFF" },
                    if takeover_on { p.ok } else { p.dim },
                    takeover_on,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.takeover_when_away = !this.settings.takeover_when_away;
                    let on = this.settings.takeover_when_away;
                    this.save_settings();
                    this.toast(
                        if on {
                            "Takeover when I'm away: ON"
                        } else {
                            "Takeover when I'm away: OFF"
                        },
                        pal().accent,
                    );
                    cx.notify();
                })),
            );

        // Home PCs: this PC plus paired PCs with their online state.
        let own = if self.settings.machine_name.trim().is_empty() {
            crate::config::hostname()
        } else {
            self.settings.machine_name.clone()
        };
        let online = self
            .peer_states
            .iter()
            .filter(|s| s.ok)
            .filter_map(|s| s.snapshot.as_ref())
            .map(|m| {
                if m.machine_name.trim().is_empty() {
                    m.hostname.clone()
                } else {
                    m.machine_name.clone()
                }
            })
            .collect::<Vec<_>>();
        let offline = self
            .peer_states
            .len()
            .saturating_sub(self.peer_states.iter().filter(|s| s.ok).count());
        let pcs_line = if online.is_empty() && offline == 0 {
            format!("Home PCs: {} (this PC) · no paired PCs yet", own)
        } else {
            format!(
                "Home PCs: {} (this PC) · online: {} · offline: {} · paired-PC lending comes next",
                own,
                if online.is_empty() {
                    "none".to_string()
                } else {
                    online.join(", ")
                },
                offline
            )
        };

        let mut sources = div().flex().flex_col().gap(px(SM));
        for source in &pool {
            let color = match source.state {
                crate::engine::SupplyState::Ready => p.ok,
                crate::engine::SupplyState::Working => p.accent,
                crate::engine::SupplyState::Limit | crate::engine::SupplyState::Cooling => p.warn,
                _ => p.dim,
            };
            sources = sources.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(MD))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(source.name.clone()),
                    )
                    .child(pill(source.state.label(), color, 0.1, color))
                    .child(help_line(&supply_reset(source.reset_at))),
            );
        }
        if pool.is_empty() {
            sources = sources.child(help_line("No free sources available."));
        }
        let crew_body = div()
            .flex()
            .flex_col()
            .gap(px(SM))
            .w_full()
            .child(motion_line)
            .child(takeover_line)
            .child(fallback_line)
            .child(training_line)
            .child(help_line(&pcs_line))
            .child(help_line(
                "Start next opens a ready engine. You start Freebuff tabs yourself.",
            ));

        div()
            .id("one-team-scroll")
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
                "TEAM",
                "PCs, workers, models and availability",
                p.highlight,
                None,
            ))
            .child(pcs::pc_status_card(
                crate::util::now_ms(),
                self.settings.reduce_motion,
            ))
            .child(unix_card(
                "Crew",
                "Live engines",
                p.accent,
                crew.into_any_element(),
            ))
            .child(unix_card(
                "Freecode",
                "Workers and queue",
                p.accent,
                {
                    let fc = crate::freecode_queue::scan_shared();
                    if crate::freecode_queue::ready() {
                        crate::views_freecode::freecode_panel(fc.as_ref()).into_any_element()
                    } else {
                        help_line("Loading Freecode workers...").into_any_element()
                    }
                },
            ))
            .child(unix_card(
                "Free sources",
                "Local time",
                p.ok,
                sources.into_any_element(),
            ))
            .child(unix_card(
                "Roles",
                "Current assignments",
                p.highlight,
                plan_col.into_any_element(),
            ))
            .child(unix_card(
                "Models",
                "Buffy and Assistant",
                p.highlight,
                team_body.into_any_element(),
            ))
            .child(unix_card(
                "Project settings",
                "Automation and consent",
                p.accent,
                crew_body.into_any_element(),
            ))
            .into_any_element()
    }

    fn render_one_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let row = |title: &str, line: &str| -> AnyElement {
            div()
                .flex()
                .flex_col()
                .gap(px(XS))
                .w_full()
                .py(px(XS))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(SMALL))
                        .text_color(hx(p.text))
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(p.dim))
                        .whitespace_normal()
                        .child(line.to_string()),
                )
                .into_any_element()
        };

        // Accounts: real slots from this PC.
        let accounts = self.profiles.iter().filter(|x| x.logged_in).count();
        let mut account_rows = div().flex().flex_col().gap(px(XS)).w_full();
        for prof in &self.profiles {
            let name = if prof.name.trim().is_empty() {
                format!("Account {}", prof.slot + 1)
            } else {
                prof.name.clone()
            };
            let state = if prof.logged_in {
                "Active"
            } else if prof.held {
                "Held"
            } else {
                "Off"
            };
            let color = if prof.logged_in {
                p.ok
            } else if prof.held {
                p.warn
            } else {
                p.dim
            };
            account_rows = account_rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SM))
                    .w_full()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(MONO))
                            .text_color(hx(p.secondary))
                            .child(name),
                    )
                    .child(div().flex_1())
                    .child(pill(state.to_uppercase(), color, 0.1, color)),
            );
        }
        let accounts_body = div()
            .flex()
            .flex_col()
            .gap(px(SM))
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.secondary))
                    .child(format!(
                        "{accounts} signed in · 1–2 accounts per PC; switch on CLI + Desktop at once"
                    )),
            )
            .child(account_rows)
            .child(
                one_btn("one-open-accounts", "OPEN ACCOUNTS IN CONFIG", p.accent, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.one_open_old(Nav::Settings, cx);
                    }),
                ),
            )
            .into_any_element();

        let privacy_body = div()
            .flex()
            .flex_col()
            .gap(px(SM))
            .w_full()
            .child(row(
                "Freebuff fair-use acknowledgement",
                if self.settings.freebuff_ack {
                    "On. Freebuff sign-in and launch are allowed; you still start each tab."
                } else {
                    "Off. Freebuff stays manual and gated; set it in CONFIG → ACCOUNTS."
                },
            ))
            .child(row(
                "Freebuff automatic sends",
                if self.settings.freebuff_automation_ack {
                    "On (opt-in). Automatic sends can break Freebuff terms. Freebuff still needs a person present; no local unattended trigger or exception. A free Buffy schedule runs at most once every 15 minutes; a free scheduled OpenCode worker answered job 0009 (answer 64) with nobody logged in on 2026-12-27."
                } else {
                    "Off. Automatic sends to Freebuff stay blocked."
                },
            ))
            .child(row(
                "Training-notice free models",
                if self.settings.allow_training_free_models {
                    "Allowed after consent. Auto-pick may choose a free model that may train on data."
                } else {
                    "Consent off. A training-notice model is never auto-picked."
                },
            ))
            .child(
                one_btn("one-open-privacy", "OPEN PRIVACY IN CONFIG", p.accent, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.one_open_old(Nav::Settings, cx);
                    }),
                ),
            )
            .into_any_element();

        let theme_label = crate::config::THEMES
            .iter()
            .find(|(id, _)| *id == self.settings.theme)
            .map(|(_, l)| *l)
            .unwrap_or("NEON");
        let motion_off = self.settings.reduce_motion;
        let appearance_body = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .w_full()
            .flex_wrap()
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.))
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.dim))
                    .whitespace_normal()
                    .child(format!(
                        "Theme: {}. Reduce motion: {}.",
                        theme_label,
                        if motion_off { "on" } else { "off" }
                    )),
            )
            .child(
                one_btn(
                    "one-theme",
                    format!("THEME: {}", theme_label),
                    p.accent,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.one_theme_next(cx);
                })),
            )
            .child(
                one_btn(
                    "one-reduce-motion",
                    if motion_off {
                        "MOTION: LOW"
                    } else {
                        "MOTION: FULL"
                    },
                    if motion_off { p.ok } else { p.dim },
                    motion_off,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.reduce_motion = !this.settings.reduce_motion;
                    let on = this.settings.reduce_motion;
                    this.save_settings();
                    this.toast(
                        if on {
                            "Reduce motion: ON"
                        } else {
                            "Reduce motion: OFF"
                        },
                        pal().accent,
                    );
                    cx.notify();
                })),
            )
            .into_any_element();

        let advanced_body = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.dim))
                    .whitespace_normal()
                    .flex_1()
                    .min_w_0()
                    .child("The old screens stay here: WORKBENCH, DECK, CODE, FLEET, HISTORY, CONFIG and MORE. The ONE layout is one click away from the top bar."),
            )
            .child(
                one_btn("one-old-layout", "OPEN OLD SCREENS", p.warn, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.one_open_old(Nav::Workbench, cx);
                    }),
                ),
            )
            .into_any_element();

        let models = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(SMALL))
                    .text_color(hx(p.secondary))
                    .child("Model and agent choices live on TEAM only."),
            )
            .child(
                one_btn(
                    "one-open-team-from-settings",
                    "OPEN TEAM",
                    p.highlight,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.one.screen = OneScreen::Team;
                    cx.notify();
                })),
            )
            .into_any_element();

        div()
            .id("one-settings-scroll")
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
                "SETTINGS",
                "accounts and the few things you own",
                p.ok,
                None,
            ))
            .child(unix_card(
                "ACCOUNTS",
                "1–2 accounts per PC · active on both platforms or held",
                p.ok,
                accounts_body,
            ))
            .child(unix_card(
                "PRIVACY & CONSENT",
                "what is allowed, and what stays manual",
                p.highlight,
                privacy_body,
            ))
            .child(unix_card(
                "APPEARANCE",
                "theme and motion",
                p.accent,
                appearance_body,
            ))
            .child(unix_card(
                "ADVANCED",
                "old screens, for a while",
                p.warn,
                advanced_body,
            ))
            .child(unix_card("MODELS", "one place", p.highlight, models))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AssistantIntent, ONE_NAV, OneScreen, OneUi, assistant_intent, board_summary,
        engine_detail_text, engine_state_text, explain_step, next_action, ribbon_step, team_plan,
    };
    use crate::board::{Board, TicketStage};
    use crate::folder::TicketFile;
    use crate::uptime::{EngineAction, EngineState, EngineStatus};

    fn ticket(id: &str, stage: TicketStage) -> TicketFile {
        TicketFile {
            id: id.into(),
            title: format!("Card {}", id),
            stage,
            spec: None,
            depends_on: Vec::new(),
            engine: None,
            run: None,
            attempts: 0,
            needs_human: false,
        }
    }

    fn board_with(stages: &[TicketStage]) -> Board {
        let tickets: Vec<TicketFile> = stages
            .iter()
            .enumerate()
            .map(|(i, st)| ticket(&format!("{:03}", i + 1), *st))
            .collect();
        let mut columns: [Vec<usize>; 7] = Default::default();
        for (i, t) in tickets.iter().enumerate() {
            if let Some(ci) = crate::board::COLUMNS.iter().position(|s| *s == t.stage) {
                columns[ci].push(i);
            }
        }
        Board {
            tickets,
            columns,
            needs_you: Vec::new(),
        }
    }

    #[test]
    fn one_nav_has_exactly_seven_destinations_with_needs_you_first() {
        assert_eq!(ONE_NAV.len(), 7);
        let labels: Vec<&str> = ONE_NAV.iter().map(|(_, l, _)| *l).collect();
        assert_eq!(
            labels,
            [
                "NEEDS YOU",
                "HOME",
                "BOARD",
                "TEAM",
                "AGENTS",
                "WORKERS",
                "SETTINGS"
            ]
        );
        assert_eq!(ONE_NAV[4].0, OneScreen::Agents);
        assert_eq!(ONE_NAV[5].0, OneScreen::Workers);
        assert_eq!(ONE_NAV[0].0, OneScreen::NeedsYou);
        assert_eq!(crate::views_one::needs_you::rail_badge(0), "");
        assert_eq!(crate::views_one::needs_you::rail_badge(1), "1");
        assert_eq!(crate::views_one::needs_you::rail_badge(120), "99");
    }

    #[test]
    fn one_ui_starts_on_home_with_no_selection() {
        let ui = OneUi::default();
        assert_eq!(ui.screen, OneScreen::Home);
        assert!(ui.selected_ticket.is_none());
        assert!(ui.walk_report.is_none());
        assert!(ui.assistant_reply.is_empty());
    }

    #[test]
    fn home_shows_four_projects_and_one_search_of_eight() {
        assert_eq!(crate::folder::HOME_PROJECTS, 4);
        assert_eq!(crate::folder::SEARCH_PROJECTS, 8);
        assert_eq!(crate::folder::FACTORY_PINS_MAX, 4);
    }

    #[test]
    fn assistant_intent_parses_start_open_digest_explain_and_help() {
        assert_eq!(
            assistant_intent("start a todo app for my team"),
            AssistantIntent::Start("a todo app for my team".into())
        );
        assert_eq!(
            assistant_intent("start a project for dark mode"),
            AssistantIntent::Start("dark mode".into())
        );
        assert_eq!(
            assistant_intent("new project budget tracker"),
            AssistantIntent::Start("budget tracker".into())
        );
        assert_eq!(
            assistant_intent("open my app"),
            AssistantIntent::Open("my app".into())
        );
        assert_eq!(
            assistant_intent("open project demo-app"),
            AssistantIntent::Open("demo-app".into())
        );
        assert_eq!(
            assistant_intent("what happened while I was away?"),
            AssistantIntent::Digest
        );
        assert_eq!(assistant_intent("digest"), AssistantIntent::Digest);
        assert_eq!(
            assistant_intent("explain grilling"),
            AssistantIntent::Explain("explain grilling".into())
        );
        assert_eq!(assistant_intent("help"), AssistantIntent::Help);
        assert_eq!(assistant_intent("   "), AssistantIntent::Help);
        // Unknown sentences never start work by accident.
        assert_eq!(assistant_intent("make it prettier"), AssistantIntent::Help);
        assert!(explain_step("explain grilling").contains("GRILLING"));
        assert!(explain_step("what is a ticket").contains("TICKETS"));
    }

    #[test]
    fn ribbon_and_next_action_follow_the_board() {
        let empty = board_with(&[]);
        assert_eq!(ribbon_step(&empty), 0);
        assert_eq!(next_action(&empty).0, "ADD AN IDEA");

        let plan = board_with(&[TicketStage::Grilling]);
        assert_eq!(ribbon_step(&plan), 1);
        assert_eq!(next_action(&plan), ("ANSWER QUESTIONS", Some("001".into())));

        let spec = board_with(&[TicketStage::Spec]);
        assert_eq!(next_action(&spec).0, "APPROVE SPEC");

        let build = board_with(&[TicketStage::Tickets, TicketStage::Building]);
        assert_eq!(ribbon_step(&build), 2);
        assert_eq!(next_action(&build).0, "START BUILDING");

        let review = board_with(&[TicketStage::Review]);
        assert_eq!(ribbon_step(&review), 3);
        assert_eq!(next_action(&review).0, "REVIEW & FINISH");

        let done = board_with(&[TicketStage::Done, TicketStage::Done]);
        assert_eq!(ribbon_step(&done), 4);
        assert_eq!(next_action(&done), ("ALL DONE", None));

        // NEEDS YOU outranks other cards and points at that card.
        let mut needs = board_with(&[TicketStage::Building, TicketStage::Done]);
        needs.needs_you = vec![0];
        assert_eq!(
            next_action(&needs),
            ("ANSWER QUESTIONS", Some("001".into()))
        );
    }

    fn engine(
        id: &'static str,
        label: &'static str,
        state: EngineState,
        action: EngineAction,
    ) -> EngineStatus {
        EngineStatus {
            id,
            label,
            state,
            detail: String::new(),
            action,
        }
    }

    #[test]
    fn team_plan_puts_ready_engines_together_lead_companion_fallbacks() {
        let statuses = vec![
            engine(
                "freebuff-cli",
                "Freebuff CLI",
                EngineState::Working,
                EngineAction::FreebuffCli,
            ),
            engine(
                "freecode",
                "freecode",
                EngineState::Ready,
                EngineAction::Freecode,
            ),
            engine(
                "use-pc",
                "Use this PC",
                EngineState::Ready,
                EngineAction::UsePc,
            ),
            engine(
                "freebuff-desktop",
                "Freebuff Desktop",
                EngineState::Ready,
                EngineAction::None,
            ),
        ];
        let plan = team_plan(&statuses, false);
        assert_eq!(plan.lead, "freecode");
        assert_eq!(plan.companion, "Use this PC");
        assert!(plan.fallbacks.is_empty(), "Desktop never joins the crew");
        assert_eq!(plan.working, vec!["Freebuff CLI".to_string()]);
        let line = plan.line();
        assert!(line.contains("Buffy leads"), "{line}");
        assert!(line.contains("freecode builds"), "{line}");
        assert!(line.contains("Use this PC reviews and backs up"), "{line}");
        assert!(line.contains("working now: Freebuff CLI"), "{line}");
    }

    #[test]
    fn team_plan_with_no_ready_engine_and_builtin_manager() {
        let statuses = vec![engine(
            "freecode",
            "freecode",
            EngineState::Limit,
            EngineAction::Freecode,
        )];
        let plan = team_plan(&statuses, true);
        assert!(plan.lead.is_empty());
        assert!(plan.manager_builtin);
        let line = plan.line();
        assert!(line.contains("Buffy (built-in rules) leads"), "{line}");
        assert!(line.contains("no free engine ready"), "{line}");
        // Three ready engines: lead, companion, and one fallback left over.
        let three = vec![
            engine("a", "freecode", EngineState::Ready, EngineAction::Freecode),
            engine(
                "b",
                "Freebuff CLI",
                EngineState::Ready,
                EngineAction::FreebuffCli,
            ),
            engine("c", "Use this PC", EngineState::Ready, EngineAction::UsePc),
        ];
        let plan = team_plan(&three, false);
        assert_eq!(plan.lead, "freecode");
        assert_eq!(plan.companion, "Freebuff CLI");
        assert_eq!(plan.fallbacks, vec!["Use this PC".to_string()]);
        assert!(plan.line().contains("1 more fallback ready"));
    }

    #[test]
    fn board_summary_uses_plain_words_and_agrees_with_the_number() {
        assert_eq!(
            board_summary(0, 0),
            "No tickets yet. Use ADD AN IDEA to add the first one"
        );
        assert_eq!(board_summary(1, 0), "1 ticket");
        assert_eq!(board_summary(4, 0), "4 tickets");
        assert_eq!(board_summary(4, 1), "4 tickets · 1 needs you");
        assert_eq!(board_summary(4, 2), "4 tickets · 2 need you");
    }

    #[test]
    fn needs_cue_shows_only_when_items_wait() {
        assert_eq!(super::needs_cue_line(0, None), "");
        assert_eq!(
            super::needs_cue_line(0, Some("buffy-1 asks: Can I ship it?")),
            ""
        );
        assert_eq!(
            super::needs_cue_line(1, Some("buffy-1 asks: Can I ship it?")),
            "1 waiting · buffy-1 asks: Can I ship it?"
        );
        assert_eq!(super::needs_cue_line(2, None), "2 waiting");
        assert_eq!(super::needs_cue_line(3, Some("  ")), "3 waiting");
    }

    #[test]
    fn chart_bars_scale_today_completions() {
        let mut hours = [0u32; crate::agent_stats::CHART_HOURS];
        hours[9] = 3;
        hours[14] = 1;
        let chart = crate::agent_stats::TodayChart {
            hours,
            total: 4,
            known: true,
            unknown: vec!["Local CLIs"],
        };
        let bars = super::chart_bars(&chart);
        assert_eq!(bars[9], 40.0);
        assert!(bars[14] > 13.0 && bars[14] < 14.0, "{}", bars[14]);
        assert_eq!(bars[0], 0.0);
        assert_eq!(bars.iter().filter(|h| **h > 0.0).count(), 2);
        let unknown = crate::agent_stats::TodayChart::default();
        assert!(super::chart_bars(&unknown).iter().all(|h| *h == 0.0));
    }

    #[test]
    fn supply_time() {
        assert_eq!(super::supply_reset(None), "Reset unknown");
        assert_eq!(
            super::supply_reset(Some(65000)),
            format!("Resets at {}", crate::util::fmt_clock(65000))
        );
    }
    #[test]
    fn engine_texts_use_plain_words() {
        assert_eq!(engine_state_text(EngineState::Unknown), "NOT CHECKED");
        assert_eq!(engine_state_text(EngineState::Ready), "READY");
        assert_eq!(
            engine_detail_text("model list not loaded"),
            "Model list not loaded yet."
        );
        assert_eq!(
            engine_detail_text("signed in · you start each tab"),
            "signed in · you start each tab"
        );
    }
}
