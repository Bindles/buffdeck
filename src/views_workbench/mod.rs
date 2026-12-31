//! WORKBENCH: the default multi-provider desk. A compact grouped project
//! sidebar, a Chat/Code switch, and the 8 provider slots. The Chat view is the
//! Freebuff center (the lead agent on this PC); the hosted Studio opens only on
//! request under ASK as a text-only helper (no computer use). Provider slots
//! open in a fast built-in provider terminal. Provider notes travel over the
//! zero-token agent mesh (`buffdeck-msg mesh`), never by waking Freebuff.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::app::{AppView, Nav};
use crate::providers::{self, LaunchContext, LaunchDecision, LaunchKind, ProviderId, ProviderSlot};
use crate::pty_session::{PtySession, ScreenSnapshot};
use crate::theme::{hx, hxa, pal};
use crate::util::{now_ms, one_line};
use crate::views_common::page_header;
use crate::views_settings::msg_row;
use crate::widgets::*;
use crate::workbench::{HoverCard, WbGroup, WbView, group_projects};

const WB_SIDEBAR_W: f32 = 232.0;
const WB_ROWS: u16 = 34;
const WB_COLS: u16 = 112;
/// Alias whose unread agent-mesh notes the WORKBENCH shows (the lead agent).
const WB_MESH_ALIAS: &str = "freebuff";
/// How often the WORKBENCH refreshes the mesh unread count (milliseconds).
const WB_MESH_CHECK_MS: i64 = 2_000;
/// Project details (branch, age, computer) refresh cadence for the sidebar.
const WB_DETAILS_CHECK_MS: i64 = 2_000;
/// Virtual WORKBENCH terminal index for the freecode interactive CLI (CORE-9).
/// It sits outside the fixed 8-slot provider map and reuses the provider
/// terminal view and PTY arrays.
pub const WB_FREECODE_SLOT: usize = providers::MAX_SLOTS;
/// Terminal slots kept in WORKBENCH: the 8 provider slots plus freecode.
pub const WB_TERM_SLOTS: usize = providers::MAX_SLOTS + 1;

/// One handoff waiting to be typed into the freecode terminal (no Enter).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffTypeIn {
    pub id: String,
    pub text: String,
}

/// One running provider (or freecode) PTY in WORKBENCH.
pub struct WbSession {
    pub session: Arc<PtySession>,
    pub snapshot: Arc<ScreenSnapshot>,
    pub last_bytes: u64,
    pub was_alive: bool,
    pub cwd: String,
    pub started_at_ms: i64,
}

pub struct WorkbenchUi {
    pub studio: crate::studio::Studio,
    pub view: WbView,
    pub sessions: Vec<Option<WbSession>>,
    pub active_slot: Option<usize>,
    pub errors: Vec<Option<String>>,
    pub warnings: Vec<Option<String>>,
    /// Effort policy and model hint shown in a running provider's header.
    pub hints: Vec<Option<String>>,
    pub focus: FocusHandle,
    pub selected_path: String,
    pub projects_loaded_ms: i64,
    pub project_cache: Arc<Vec<WbGroup>>,
    /// Project paths whose session lists are collapsed in the sidebar.
    pub collapsed: Vec<String>,
    /// Last time a worker job was typed into each terminal slot (provider
    /// slots plus freecode at [`WB_FREECODE_SLOT`]).
    pub worker_last_sent: [i64; WB_TERM_SLOTS],
    /// Pending handoff type-in for the freecode terminal (CORE-9): typed
    /// without Enter once the freecode TUI has drawn its prompt.
    pub handoff_typein: Option<HandoffTypeIn>,
    /// Pending worker queue count shown in the PROVIDERS header.
    pub worker_pending: usize,
    /// Last time the worker queue file was checked (throttles disk reads).
    pub workers_checked_ms: i64,
    /// True while the hosted helper panel (ASK) replaces the Freebuff center.
    pub hosted_open: bool,
    /// True while the in-app computer-use agent panel replaces the center.
    pub pc_open: bool,
    /// In-app opt-in computer-use agent ("Use this PC").
    pub use_pc: crate::use_pc::PcAgent,
    /// Open handoffs for Freebuff (computer-use requests from other agents).
    pub handoffs: Vec<crate::handoff::Handoff>,
    /// Last time the handoff queue file was checked (throttles disk reads).
    pub handoffs_checked_ms: i64,
    /// Unread agent-mesh notes for the Freebuff center alias (peek count).
    pub mesh_unread: usize,
    /// Last time the mesh unread count was checked (throttles bus reads).
    pub mesh_checked_ms: i64,
    /// Cached sidebar details for the selected project (computed in `wb_poll`).
    pub details: Option<crate::workbench::ProjectDetails>,
    /// Project path the cached details belong to.
    pub details_path: String,
    /// Last time the project details were refreshed (throttles disk reads).
    pub details_checked_ms: i64,
    /// Hover card content for the sidebar row under the pointer.
    pub hover_card: Option<HoverCard>,
    /// Stable key of the hovered row (`project:...`, `working:...`, `settled:...`).
    pub hover_key: String,
    /// Cached unified ALL ENGINES index (local engines + cached paired PCs).
    pub ae_index: Option<crate::project_index::WorkspaceIndex>,
    /// Last time the ALL ENGINES index was rebuilt (throttles the 8 s poll).
    pub ae_checked_ms: i64,
    /// True when the ALL ENGINES card lists every project (not just six).
    pub ae_show_all: bool,
    /// Cached uptime strip rows (CORE-7) and last refresh time.
    pub fc_usage: Option<crate::freecode::FreecodeUsage>,
    pub up_statuses: Vec<crate::uptime::EngineStatus>,
    pub up_checked_ms: i64,
    /// Cached chat activity feed from the buffy-voice speaker log.
    pub activity: crate::chat_activity::ActivityFeed,
    /// Last time the chat activity feed was read (throttles disk reads).
    pub activity_checked_ms: i64,
}

impl WorkbenchUi {
    pub fn new(focus: FocusHandle) -> Self {
        Self {
            studio: Default::default(),
            view: WbView::Chat,
            sessions: (0..WB_TERM_SLOTS).map(|_| None).collect(),
            active_slot: None,
            errors: (0..WB_TERM_SLOTS).map(|_| None).collect(),
            warnings: (0..WB_TERM_SLOTS).map(|_| None).collect(),
            hints: (0..WB_TERM_SLOTS).map(|_| None).collect(),
            focus,
            selected_path: String::new(),
            projects_loaded_ms: 0,
            project_cache: Arc::new(Vec::new()),
            collapsed: Vec::new(),
            worker_last_sent: [0; WB_TERM_SLOTS],
            handoff_typein: None,
            worker_pending: 0,
            workers_checked_ms: 0,
            hosted_open: false,
            pc_open: false,
            use_pc: Default::default(),
            handoffs: Vec::new(),
            handoffs_checked_ms: 0,
            mesh_unread: 0,
            mesh_checked_ms: 0,
            details: None,
            details_path: String::new(),
            details_checked_ms: 0,
            hover_card: None,
            hover_key: String::new(),
            ae_index: None,
            ae_checked_ms: 0,
            ae_show_all: false,
            fc_usage: None,
            up_statuses: Vec::new(),
            up_checked_ms: 0,
            activity: Default::default(),
            activity_checked_ms: 0,
        }
    }

    pub fn running_count(&self) -> usize {
        self.sessions
            .iter()
            .filter(|s| s.as_ref().is_some_and(|r| r.session.alive()))
            .count()
    }
}

fn folder_name(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches(['/', '\\']);
    let name = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).trim();
    if name.is_empty() {
        "Unfiled".to_string()
    } else {
        name.to_string()
    }
}

fn dir_mtime(path: &Path) -> SystemTime {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// One provider row or chip in WORKBENCH: the live slot, its display label,
/// running/showing state, and the hover-card state string.
struct WbProviderRow {
    pub(super) slot: ProviderSlot,
    pub(super) label: String,
    pub(super) running: bool,
    pub(super) active: bool,
    pub(super) state: &'static str,
}

mod all_engines;
mod flow;
mod narrow;
mod panel;
mod pc_agent;
mod pty;
mod sidebar;
mod state;
mod terminal;
mod uptime;

impl AppView {
    pub fn studio_send(&mut self, cx: &mut Context<Self>) {
        let text = self.input_text("studio").to_string();
        match self.wb_ui.studio.submit(text) {
            Ok(()) => self.clear_input_sent("studio"),
            Err(e) => self.toast(e, pal().amber),
        };
        cx.notify();
    }

    /// Render the default WORKBENCH screen.
    pub fn render_workbench(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // Refresh snapshots in place so a redraw triggered by the tick never
        // shows an older frame than what was polled.
        self.wb_poll();
        let p = pal();
        let vw = f32::from(window.viewport_size().width);
        let narrow = vw < 980.0;
        let view = self.wb_ui.view;
        let chat_active = view == WbView::Chat;
        let chat_btn = div()
            .id("wb-view-chat")
            .h(px(30.))
            .px(px(12.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .when(chat_active, |el| {
                el.bg(hxa(p.cyan, 0.18)).border_color(hxa(p.cyan, 0.6))
            })
            .when(!chat_active, |el| {
                el.bg(hx(p.panel))
                    .border_color(hx(p.border))
                    .hover(|s| s.bg(hx(p.panel_hi)))
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.wb_set_view(WbView::Chat, window, cx);
            }))
            .child(icon(
                IconName::MessageSquare,
                if chat_active { p.cyan } else { p.muted },
                14.,
            ))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .text_color(hx(if chat_active { p.cyan } else { p.muted }))
                    .child(WbView::Chat.label()),
            );
        let code_btn = div()
            .id("wb-view-code")
            .h(px(30.))
            .px(px(12.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .when(!chat_active, |el| {
                el.bg(hxa(p.cyan, 0.18)).border_color(hxa(p.cyan, 0.6))
            })
            .when(chat_active, |el| {
                el.bg(hx(p.panel))
                    .border_color(hx(p.border))
                    .hover(|s| s.bg(hx(p.panel_hi)))
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.wb_set_view(WbView::Code, window, cx);
            }))
            .child(icon(
                IconName::FileText,
                if chat_active { p.muted } else { p.cyan },
                14.,
            ))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .text_color(hx(if chat_active { p.muted } else { p.cyan }))
                    .child(WbView::Code.label()),
            );
        let header_right = div()
            .flex()
            .items_center()
            .gap_2()
            .child(chat_btn)
            .child(code_btn)
            .into_any_element();
        let summary = self.wb_provider_cwd();
        if self.wb_ui.studio.project != summary {
            self.wb_ui.studio.select(summary.clone());
        }
        let header = page_header(
            if vw < 480.0 { "WORK" } else { "WORKBENCH" },
            &format!(
                "{}  ·  Freebuff center",
                one_line(&folder_name(&summary), 48)
            ),
            p.cyan,
            Some(header_right),
        );

        let live_slot = self.wb_ui.active_slot.filter(|slot| {
            self.wb_ui
                .sessions
                .get(*slot)
                .and_then(|s| s.as_ref())
                .is_some()
        });
        let main: AnyElement = if view == WbView::Code {
            self.render_code(window, cx)
        } else if let Some(slot) = live_slot {
            self.wb_terminal_view(slot, window, cx)
        } else if self.wb_ui.hosted_open {
            self.studio_panel(window, cx)
        } else if self.wb_ui.pc_open {
            self.pc_agent_panel(window, cx)
        } else {
            self.wb_freebuff_panel(window, cx)
        };

        let mut body = div().flex().flex_1().min_h_0().w_full().gap_2();
        if !narrow {
            body = body.child(self.wb_project_sidebar(window, cx));
        }
        let mut main_col = div()
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_2();
        if narrow {
            main_col = main_col.child(self.wb_narrow_projects(window, cx));
            if view == WbView::Chat {
                main_col = main_col.child(self.wb_narrow_modes(cx));
                if self.wb_ui.hosted_open {
                    main_col = main_col.child(self.studio_roster(true, cx));
                }
            }
        }
        if let Some(sel) = self.wb_ui.active_slot
            && let Some(Some(err)) = self.wb_ui.errors.get(sel)
        {
            let e = err.clone();
            main_col = main_col.child(msg_row(one_line(&e, 220), p.rose));
        }
        main_col = main_col.child(
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .w_full()
                .flex()
                .flex_col()
                .child(main),
        );
        if narrow && let Some(card) = self.wb_ui.hover_card.clone() {
            // Project chips sit in the top strip: place the card just below it
            // so it never covers the hovered chip. Provider chips sit in the
            // modes row below the strip, so their card is anchored to the
            // bottom of the column instead.
            main_col = if card.kind == "provider" {
                main_col.child(self.wb_hover_card_bottom(card, 8., 8.))
            } else {
                main_col.child(self.wb_hover_card_el(card, 96., 8., 8.))
            };
        }
        body = body.child(main_col);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap(px(10.))
            .px(px(crate::app::OUTER_PAD))
            .py(px(crate::app::OUTER_PAD))
            .child(header)
            .child(body)
            .into_any_element()
    }
}

/// Keep unused imports meaningful for tests and future UI work.
#[allow(dead_code)]
fn _wb_helpers(slot: &ProviderSlot) -> String {
    format!(
        "{} {} {:?}",
        slot.provider.alias(),
        slot.model_preference,
        slot.role
    )
}

#[cfg(test)]
mod flow_action_tests {
    use super::flow::flow_action_args;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flow_action_args_maps_every_step() {
        assert_eq!(
            flow_action_args("init", "").unwrap(),
            args(&["init", "--install"])
        );
        assert_eq!(
            flow_action_args("grill", " improve teleprompter ").unwrap(),
            args(&["prompt", "grill", "--idea", "improve teleprompter"])
        );
        assert_eq!(
            flow_action_args("grill", "").unwrap(),
            args(&["prompt", "grill"])
        );
        assert_eq!(
            flow_action_args("glossary", "prompt").unwrap(),
            args(&["prompt", "glossary", "--idea", "prompt"])
        );
        assert_eq!(
            flow_action_args("adr", "use sqlite").unwrap(),
            args(&["prompt", "adr", "--idea", "use sqlite"])
        );
        assert_eq!(
            flow_action_args("spec", "teleprompter").unwrap(),
            args(&["prompt", "spec", "--idea", "teleprompter"])
        );
        assert_eq!(
            flow_action_args("tickets", "teleprompter").unwrap(),
            args(&["prompt", "tickets", "--feature", "teleprompter"])
        );
        assert_eq!(
            flow_action_args("tickets", "").unwrap(),
            args(&["prompt", "tickets"])
        );
        assert_eq!(
            flow_action_args("implement", "teleprompter/01").unwrap(),
            args(&["implement", "teleprompter/01"])
        );
        assert_eq!(
            flow_action_args("implement", "").unwrap(),
            args(&["implement"])
        );
        assert_eq!(
            flow_action_args("review", "teleprompter/01").unwrap(),
            args(&["prompt", "review", "teleprompter/01"])
        );
        assert_eq!(
            flow_action_args("retro", "teleprompter").unwrap(),
            args(&["prompt", "retro", "teleprompter"])
        );
        assert_eq!(
            flow_action_args("retro", "").unwrap(),
            args(&["prompt", "retro"])
        );
        assert_eq!(
            flow_action_args("arch", " workbench module ").unwrap(),
            args(&["prompt", "arch", "--idea", "workbench module"])
        );
        assert_eq!(
            flow_action_args("arch", "").unwrap(),
            args(&["prompt", "arch"])
        );
    }

    #[test]
    fn flow_action_args_rejects_missing_spec_input_and_unknown_steps() {
        let e = flow_action_args("spec", "  ").unwrap_err();
        assert!(e.contains("WORKFLOW box"), "{e}");
        let e = flow_action_args("bogus", "").unwrap_err();
        assert!(e.contains("Unknown workflow step"), "{e}");
    }

    #[test]
    fn every_flow_step_has_a_launch_mapping() {
        for step in crate::flowkit::FLOW_STEPS {
            assert!(flow_action_args(step, "demo").is_ok(), "{step}");
        }
    }
}

#[cfg(test)]
mod freecode_prompt_tests {
    use super::pty::freecode_prompt_ready;

    #[test]
    fn freecode_waits_for_quiet_output_after_bootstrap() {
        // Fresh spawn: never ready before the minimum age, even with no output.
        assert!(!freecode_prompt_ready(1_500, 0, 1_500));
        assert!(!freecode_prompt_ready(3_999, 0, 3_999));
        // Bootstrap still writing at 4 s: wait for 1.5 s of quiet.
        assert!(!freecode_prompt_ready(4_000, 3_900, 4_000));
        assert!(!freecode_prompt_ready(5_000, 4_200, 5_000));
        // TUI drew its prompt at 4.2 s and went quiet: ready at 5.7 s.
        assert!(freecode_prompt_ready(5_700, 4_200, 5_700));
        // Chatty start: the hard cap still sends the text.
        assert!(!freecode_prompt_ready(14_999, 14_900, 14_999));
        assert!(freecode_prompt_ready(15_000, 14_900, 15_000));
    }
}
