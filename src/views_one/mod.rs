//! ONE starts with the live board and keeps project work in its folder.
mod board;
mod chart;
mod companion;
mod exchange;
mod flock;
mod history;
mod pcs;
mod project;
pub(crate) mod queue;
mod review;
mod settings;
mod team;
mod usage;
mod welcome;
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
    (OneScreen::Home, "HOME", IconName::FolderOpen),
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
    assistant_pinned: bool,
    review: history::ReviewState,
    proof: Option<review::Inspection>,
    exchange: exchange::Exchange,
    /// True while the Every PC (flock live) view is open, and where Back goes.
    pub flock_live: bool,
    pub flock_return: OneScreen,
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
            assistant_pinned: false,
            review: Default::default(),
            proof: None,
            exchange: Default::default(),
            flock_live: false,
            flock_return: OneScreen::Home,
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

/// A label always carries the state in words as well as color.
pub(crate) fn pill(text: impl Into<SharedString>, fg: u32, bg_alpha: f32, bg_color: u32) -> Div {
    let text: SharedString = text.into();
    div()
        .flex_none()
        .font_family(FONT_UI)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(SMALL))
        .line_height(px(20.))
        .text_color(hx(fg))
        .whitespace_nowrap()
        .px(px(SM))
        .rounded(px(CONTROL))
        .bg(hxa(bg_color, bg_alpha.min(0.10)))
        .child(text)
}

/// Reserve the same border on focus and hover to keep neighboring actions still.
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
        .min_h(px(30.))
        .px(px(MD))
        .rounded(px(CONTROL))
        .cursor_pointer()
        .map(style::control)
        .font_family(FONT_UI)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(BODY))
        .line_height(px(LINE))
        .border_1()
        .bg(if filled { hx(accent) } else { hx(p.panel) })
        .text_color(hx(if filled { p.panel } else { accent }))
        .border_color(hx(if filled { accent } else { p.border_hi }))
        .hover(move |s| {
            s.bg(if filled {
                hx(mix(accent, p.text, 0.14))
            } else {
                hxa(accent, 0.07)
            })
            .border_color(hx(accent))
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

/// Display casing never changes a command name or a worker ID.
fn state_label(value: &str) -> String {
    let mut text = value.to_ascii_lowercase();
    match text.as_str() {
        "failed" | "stuck" => return "Blocked".into(),
        "not checked" | "missing" | "-" => return "Unknown".into(),
        "idle" | "ready" => return "Waiting".into(),
        _ => {}
    }
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

/// Shared card shell. Keep the surface neutral so only status and actions
/// compete for attention. The short rule takes its color from the section.
fn section_card(title: &str, subtitle: &str, accent: u32, body: AnyElement) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_none()
        .flex_col()
        .w_full()
        .min_w_0()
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
                .py(px(6.))
                .border_b_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .flex_none()
                        .w(px(3.))
                        .h(px(LG))
                        .rounded(px(CONTROL))
                        .bg(hx(accent)),
                )
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(SECTION))
                        .line_height(px(20.))
                        .text_color(hx(p.text))
                        .child(title.to_owned()),
                )
                .when(!subtitle.is_empty(), |el| {
                    el.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_right()
                            .font_family(FONT_UI)
                            .text_size(px(SMALL))
                            .text_color(hx(p.dim))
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
                .p(px(9.))
                .min_w_0()
                .w_full()
                .child(body),
        )
}

/// Reserve a readable title before putting the actions on a second line.
fn page_header(title: &str, subtitle: &str, right: Option<AnyElement>) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(SM))
        .w_full()
        .min_w_0()
        .font_family(FONT_UI)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .flex_basis(px(204.))
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(TITLE))
                        .line_height(px(HEADING))
                        .text_color(hx(p.text))
                        .truncate()
                        .child(title.to_owned()),
                )
                .when(!subtitle.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(BODY))
                            .line_height(px(LINE))
                            .text_color(hx(p.dim))
                            .truncate()
                            .child(subtitle.to_owned()),
                    )
                }),
        )
        .when_some(right, |row, r| {
            row.child(div().flex().items_center().max_w_full().min_w_0().child(r))
        })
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
        let mut s = format!("{} leads", boss);
        if self.lead.is_empty() {
            s.push_str(" · no free worker confirmed ready");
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
            s.push_str(&format!(" · working now · {}", self.working.join(", ")));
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
        .font_family(FONT_UI)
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
        self.one.proof = None;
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
        if let Err(reason) = crate::folder::ensure_layout(&dir) {
            self.toast(
                format!("Could not prepare this folder. Check write access and retry. {reason}"),
                pal().bad,
            );
            cx.notify();
            return;
        }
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

    /// The seven destinations for the ONE layout, with a count badge on NEEDS YOU.
    pub fn render_one_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let cur = self.one.screen;
        let waiting = self.dashboard.decisions.len();
        div()
            .id("one-nav")
            .overflow_y_scroll()
            .w(px(84.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .py(px(MD))
            .gap(px(XS))
            .bg(hx(p.panel))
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
                    .flex_none()
                    .h(px(60.))
                    .border_1()
                    .border_color(hx(p.panel))
                    .rounded(px(CARD))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(XS))
                    .cursor_pointer()
                    .map(style::control)
                    .when(active, |el| {
                        el.bg(hxa(accent, 0.16))
                            .border_1()
                            .border_color(hxa(accent, 0.44))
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
                            .font_family(FONT_UI)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(SMALL))
                            .whitespace_nowrap()
                            .text_color(hx(if active { accent } else { p.dim }))
                            .child(header::rail_label(screen)),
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
        if self.one.flock_live {
            return self.render_one_flock(window, cx);
        }
        if self.one.screen != OneScreen::Workers {
            self.workers_send_to = None;
            self.workers_draft.clear();
        }
        if matches!(self.one.screen, OneScreen::Home | OneScreen::Team)
            && !self.settings.reduce_motion
            && self.dashboard.pcs.iter().any(|r| r.leader || r.rainbow)
        {
            window.request_animation_frame();
        }
        match self.one.screen {
            OneScreen::NeedsYou => self.render_one_needs_you(window, cx),
            OneScreen::Home => self.render_one_home(window, cx),
            OneScreen::Board => self.render_one_board(window, cx),
            OneScreen::Team => self.render_one_team(window, cx),
            OneScreen::Agents => self.render_one_agents(window, cx),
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
        let pc_label = if row.read_only {
            row.pc_label.clone()
        } else {
            "This PC".to_owned()
        };
        let read_only = row.read_only;
        let pin_el = div()
            .flex()
            .items_center()
            .justify_center()
            .min_h(px(30.))
            .id(format!("one-pin-{}", name))
            .flex_none()
            .px(px(SM))
            .py(px(XS))
            .rounded(px(CONTROL))
            .cursor_pointer()
            .map(style::control)
            .border_1()
            .border_color(hxa(if pinned { p.ok } else { p.border_hi }, 0.6))
            .bg(hxa(if pinned { p.ok } else { p.dim }, 0.07))
            .font_family(FONT_UI)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(SMALL))
            .text_color(hx(if pinned { p.ok } else { p.dim }))
            .hover(|s| s.border_color(hxa(p.ok, 0.8)))
            .child(if pinned { "Unpin" } else { "Pin" })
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
                hxa(p.accent, 0.055)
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
                    .font_family(FONT_UI)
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

        let start_body =
            div()
                .flex()
                .flex_col()
                .gap(px(SM))
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SM))
                        .w_full()
                        .child(div().flex_1().min_w_0().child(self.input_box(
                            "oneidea",
                            "What do you want to build?",
                            window,
                            cx,
                        )))
                        .child(one_btn("one-start", "Start", p.accent, true).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.one_start_project(cx);
                            }),
                        )),
                )
                .child(help_line("Create a folder and its first ticket."))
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
        let searches = div()
            .flex()
            .gap(px(MD))
            .w_full()
            .when(width < 840., |el| el.flex_col())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SM))
                    .min_w_0()
                    .when(width >= 840., |el| el.flex_1())
                    .child(div().flex_1().min_w_0().child(self.input_box(
                        "onefind",
                        "Find a project",
                        window,
                        cx,
                    )))
                    .when(!count_line.is_empty(), |el| {
                        el.child(
                            div()
                                .font_family(FONT_UI)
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
                    .min_w_0()
                    .when(width >= 840., |el| el.flex_1())
                    .child(div().flex_1().min_w_0().child(self.input_box(
                        "onedir",
                        "Folder path",
                        window,
                        cx,
                    )))
                    .child(
                        one_btn("one-open-folder", "Open folder", p.accent, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.one_open_dir_from_input(cx);
                            }),
                        ),
                    ),
            );

        let projects_body = list.child(searches);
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
        assistant_body =
            assistant_body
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
                        .child(one_btn("one-assistant", "Ask", p.accent, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.one_assistant_submit(cx);
                            }),
                        )),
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
        let waiting = self.dashboard.decisions.len();
        let issues = self.dashboard.quotas.iter().filter(|q| q.exhausted).count();
        let mut links = Some(
            div()
                .flex()
                .flex_wrap()
                .gap(px(SM))
                .child(
                    one_btn("live-agents", "Agents", p.accent, false).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.one.screen = OneScreen::Agents;
                            cx.notify();
                        },
                    )),
                )
                .child(
                    one_btn("live-flock", "Every PC", p.accent, false).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.one.flock_return = this.one.screen;
                            this.one.flock_live = true;
                            cx.notify();
                        },
                    )),
                )
                .child(
                    one_btn(
                        "live-usage",
                        if issues > 0 {
                            format!("Usage · {issues} at limit")
                        } else {
                            "Usage".into()
                        },
                        if issues > 0 { p.bad } else { p.highlight },
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.one.screen = OneScreen::Team;
                        cx.notify();
                    })),
                )
                .child(
                    one_btn(
                        "live-needs",
                        if waiting > 0 {
                            format!("Needs you · {waiting}")
                        } else {
                            "Needs you".into()
                        },
                        if waiting > 0 { p.warn } else { p.secondary },
                        waiting > 0,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.open_needs_you(window, cx))),
                ),
        );
        let pinned = self.one.assistant_pinned;
        let buffy = companion::button(&self.dashboard, self.settings.reduce_motion, pinned)
            .on_click(cx.listener(|this, _, _, cx| {
                this.one.assistant_pinned = !this.one.assistant_pinned;
                cx.notify();
            }));
        let mut assistant = Some(section_card(
            "Ask Buffy",
            "",
            p.highlight,
            assistant_body.into_any_element(),
        ));
        let body = div()
            .id("one-home-scroll")
            .bg(hx(p.background))
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(SM))
            .p(px(MD))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(SM))
                    .child(buffy)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(TITLE))
                                    .line_height(px(HEADING))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hx(p.text))
                                    .child("Live board"),
                            )
                            .child(
                                div()
                                    .text_size(px(BODY))
                                    .line_height(px(LINE))
                                    .text_color(hx(p.dim))
                                    .whitespace_normal()
                                    .child(self.dashboard.caption()),
                            ),
                    )
                    .when(width >= 830., |d| d.child(links.take().unwrap())),
            )
            .children(links)
            .when(!self.settings.seen_welcome, |d| {
                d.child(self.welcome_panel(cx))
            })
            .when(pinned, |d| d.child(assistant.take().unwrap()))
            .when(self.settings.review_history, |d| {
                d.child(self.history_panel(cx))
            })
            .child(pcs::overview(
                &self.dashboard,
                width,
                self.settings.reduce_motion,
            ))
            .children(fleet_rows(false))
            .child(projects_body.id("one-factories").flex_none())
            .child({
                let start = section_card("Start a project", "", p.ok, start_body);
                match assistant {
                    Some(ask) => pair(start, ask),
                    None => start,
                }
            })
            .child(pair(
                section_card(
                    "Freebuff chats",
                    "",
                    p.accent,
                    crate::views_freebuff::freebuff_panel(&self.dashboard.freebuff)
                        .into_any_element(),
                ),
                section_card(
                    "Freecode queue",
                    "",
                    p.accent,
                    crate::views_freecode::freecode_panel(&self.dashboard.freecode)
                        .into_any_element(),
                ),
            ))
            .child(section_card(
                "Chat activity",
                "Newest first",
                p.ok,
                crate::views_chat_activity::activity_body(&self.wb_ui.activity).into_any_element(),
            ));

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(body)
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
        assert_eq!(crate::views_one::needs_you::rail_badge(99), "99");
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
        assert!(line.contains("working now · Freebuff CLI"), "{line}");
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
        assert!(line.contains("no free worker confirmed ready"), "{line}");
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
