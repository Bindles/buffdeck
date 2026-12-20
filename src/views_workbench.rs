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

/// One running non-Freebuff provider PTY in WORKBENCH.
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
    /// Last time a worker job was typed into each provider slot.
    pub worker_last_sent: [i64; providers::MAX_SLOTS],
    /// Pending worker queue count shown in the PROVIDERS header.
    pub worker_pending: usize,
    /// Last time the worker queue file was checked (throttles disk reads).
    pub workers_checked_ms: i64,
    /// True while the hosted helper panel (ASK) replaces the Freebuff center.
    pub hosted_open: bool,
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
}

impl WorkbenchUi {
    pub fn new(focus: FocusHandle) -> Self {
        Self {
            studio: Default::default(),
            view: WbView::Chat,
            sessions: (0..providers::MAX_SLOTS).map(|_| None).collect(),
            active_slot: None,
            errors: (0..providers::MAX_SLOTS).map(|_| None).collect(),
            warnings: (0..providers::MAX_SLOTS).map(|_| None).collect(),
            hints: (0..providers::MAX_SLOTS).map(|_| None).collect(),
            focus,
            selected_path: String::new(),
            projects_loaded_ms: 0,
            project_cache: Arc::new(Vec::new()),
            collapsed: Vec::new(),
            worker_last_sent: [0; providers::MAX_SLOTS],
            worker_pending: 0,
            workers_checked_ms: 0,
            hosted_open: false,
            handoffs: Vec::new(),
            handoffs_checked_ms: 0,
            mesh_unread: 0,
            mesh_checked_ms: 0,
            details: None,
            details_path: String::new(),
            details_checked_ms: 0,
            hover_card: None,
            hover_key: String::new(),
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
    slot: ProviderSlot,
    label: String,
    running: bool,
    active: bool,
    state: &'static str,
}

impl AppView {
    fn wb_current_path(&self) -> String {
        if let Some(tab) = self.active_tab
            && let Some(live) = self.exposed_live_tab(tab)
            && !live.cwd.trim().is_empty()
        {
            return live.cwd.clone();
        }
        let cwd = self.input_text("cwd").trim();
        if !cwd.is_empty() {
            return cwd.to_string();
        }
        self.input_text("codepath").trim().to_string()
    }

    /// Grouped projects: active project first, then recent folders under
    /// `~/Projects` (or PROJMAP_ROOT), folders of live tabs, and provider
    /// session folders. Each project splits its sessions into Working/Settled.
    fn wb_projects(&mut self) -> Arc<Vec<WbGroup>> {
        let now = now_ms();
        if now.saturating_sub(self.wb_ui.projects_loaded_ms) > 4_000
            || self.wb_ui.project_cache.is_empty()
        {
            self.wb_ui.projects_loaded_ms = now;
            let active = self.wb_current_path();
            let root = crate::project::projects_root();
            let mut paths: Vec<(String, String)> = Vec::new();
            let mut add = |p: &str| {
                let p = p.trim();
                if p.is_empty() || !Path::new(p).is_dir() {
                    return;
                }
                if paths.iter().any(|(_, x)| x == p) {
                    return;
                }
                paths.push((folder_name(p), p.to_string()));
            };
            add(&active);
            if Path::new(&self.wb_ui.selected_path).is_dir() {
                add(&self.wb_ui.selected_path);
            }
            // Live tabs and provider sessions come before recent root folders
            // so a full root list can never push an active session out of the
            // sidebar by hitting the group cap.
            for tab in 0..crate::config::MAX_CHAT_TABS {
                if let Some(live) = self.exposed_live_tab(tab) {
                    add(&live.cwd);
                }
            }
            for run in self.wb_ui.sessions.iter().flatten() {
                add(&run.cwd);
            }
            if let Ok(rd) = std::fs::read_dir(&root) {
                let mut dirs: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                dirs.sort_by(|a, b| {
                    dir_mtime(b)
                        .cmp(&dir_mtime(a))
                        .then_with(|| a.file_name().cmp(&b.file_name()))
                });
                for d in dirs.into_iter().take(10) {
                    if let Some(s) = d.to_str() {
                        add(s);
                    }
                }
            }
            let entries: Vec<crate::workbench::WbGroupInput> = paths
                .into_iter()
                .map(|(name, path)| {
                    let mut items: Vec<(String, bool)> = Vec::new();
                    for t in 0..crate::config::MAX_CHAT_TABS {
                        if let Some(live) = self.exposed_live_tab(t)
                            && live.cwd == path
                        {
                            let working = live.working && live.session.alive();
                            items.push((self.tab_name(t), working));
                        }
                    }
                    for (idx, run) in self.wb_ui.sessions.iter().enumerate() {
                        if run.as_ref().is_some_and(|r| r.cwd == path) {
                            let label = self
                                .settings
                                .provider_slots
                                .get(idx)
                                .map(|s| {
                                    if s.label.trim().is_empty() {
                                        s.provider.alias().to_string()
                                    } else {
                                        s.label.clone()
                                    }
                                })
                                .unwrap_or_else(|| format!("Provider {}", idx + 1));
                            let working = run.as_ref().is_some_and(|r| r.session.alive());
                            items.push((label, working));
                        }
                    }
                    (name, path, items)
                })
                .collect();
            self.wb_ui.project_cache = Arc::new(group_projects(&entries, 24));
        }
        self.wb_ui.project_cache.clone()
    }

    /// Details for a hovered project folder; empty paths skip all disk reads.
    fn wb_hover_details(&self, path: &str) -> Option<crate::workbench::ProjectDetails> {
        let path = path.trim();
        if path.is_empty() {
            return None;
        }
        let modified_ms = dir_mtime(Path::new(path))
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        Some(crate::workbench::project_details(
            path,
            modified_ms,
            now_ms(),
            &self.settings.machine_name,
        ))
    }

    fn wb_apply_hover(&mut self, key: String, card: Option<HoverCard>, cx: &mut Context<Self>) {
        let Some(card) = card else {
            self.wb_hover_leave(&key, cx);
            return;
        };
        if self.wb_ui.hover_key == key && self.wb_ui.hover_card.as_ref() == Some(&card) {
            return;
        }
        self.wb_ui.hover_key = key;
        self.wb_ui.hover_card = Some(card);
        if let Some(card) = self.wb_ui.hover_card.as_ref() {
            crate::log::log_line(
                crate::log::Level::Info,
                "workbench",
                &format!("hover: {}", card.log_summary()),
            );
        }
        cx.notify();
    }

    fn wb_hover_project(&mut self, group: &WbGroup, cx: &mut Context<Self>) {
        let key = crate::workbench::project_hover_key(group);
        let details = self.wb_hover_details(&group.path);
        let card = crate::workbench::project_hover_card(group, details.as_ref());
        self.wb_apply_hover(key, card, cx);
    }

    fn wb_hover_session(
        &mut self,
        group: &WbGroup,
        label: &str,
        working: bool,
        cx: &mut Context<Self>,
    ) {
        let key = crate::workbench::session_hover_key(group, label, working);
        let details = self.wb_hover_details(&group.path);
        let card = crate::workbench::session_hover_card(group, label, working, details.as_ref());
        self.wb_apply_hover(key, card, cx);
    }

    /// Row model for provider slot `idx`, shared by the wide sidebar PROVIDERS
    /// list, the narrow provider chips, and the per-slot hover card. Returns
    /// None for the Reserved and Freebuff CLI slots, a missing slot, and a
    /// slot that is off and not running.
    fn wb_provider_row(&self, idx: usize) -> Option<WbProviderRow> {
        let slot = self.settings.provider_slots.get(idx)?.clone();
        if matches!(
            slot.provider,
            ProviderId::Reserved | ProviderId::FreebuffCli
        ) {
            return None;
        }
        let running = self
            .wb_ui
            .sessions
            .get(idx)
            .and_then(|s| s.as_ref())
            .is_some_and(|r| r.session.alive());
        if !slot.enabled && !running {
            return None;
        }
        let label = if slot.label.trim().is_empty() {
            slot.provider.alias().to_string()
        } else {
            slot.label.clone()
        };
        let active = self.wb_ui.active_slot == Some(idx) && running;
        let state = if running {
            if active { "showing" } else { "running" }
        } else {
            "launch"
        };
        Some(WbProviderRow {
            slot,
            label,
            running,
            active,
            state,
        })
    }

    /// True when slot `idx` has a row in the wide sidebar PROVIDERS list or a
    /// chip in the narrow modes row.
    fn wb_provider_row_visible(&self, idx: usize) -> bool {
        self.wb_provider_row(idx).is_some()
    }

    /// Provider-row hover card: reads the live slot and session state so the
    /// card always matches the row that is on screen.
    fn wb_hover_provider(&mut self, idx: usize, cx: &mut Context<Self>) {
        let key = crate::workbench::provider_hover_key(idx);
        let Some(prow) = self.wb_provider_row(idx) else {
            self.wb_hover_leave(&key, cx);
            return;
        };
        let card = crate::workbench::provider_hover_card(idx, &prow.slot, prow.state);
        self.wb_apply_hover(key, card, cx);
    }

    fn wb_hover_leave(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.wb_ui.hover_key == key {
            self.wb_ui.hover_key.clear();
            if self.wb_ui.hover_card.take().is_some() {
                crate::log::log_line(crate::log::Level::Info, "workbench", "hover: clear");
                cx.notify();
            }
        }
    }

    /// Shared absolute hover-card overlay for the wide sidebar and the narrow
    /// project strip. The caller supplies the placement inside a relative
    /// parent; the card never takes part in layout.
    fn wb_hover_card_el(&self, card: HoverCard, top: f32, left: f32, right: f32) -> AnyElement {
        self.wb_hover_card_placed(card, Some(top), left, right)
    }

    /// Bottom-anchored hover card for the narrow modes row: provider chips sit
    /// below the top strip, so a top-anchored card would cover the hovered chip.
    fn wb_hover_card_bottom(&self, card: HoverCard, left: f32, right: f32) -> AnyElement {
        self.wb_hover_card_placed(card, None, left, right)
    }

    fn wb_hover_card_placed(
        &self,
        card: HoverCard,
        top: Option<f32>,
        left: f32,
        right: f32,
    ) -> AnyElement {
        let p = pal();
        let mut tip = div().id("wb-hover-card").absolute();
        tip = match top {
            Some(t) => tip.top(px(t)),
            None => tip.bottom(px(8.)),
        };
        let mut tip = tip
            .left(px(left))
            .right(px(right))
            .p(px(8.))
            .rounded(px(9.))
            .bg(hx(p.panel_hi))
            .border_1()
            .border_color(hxa(p.violet, 0.55))
            .flex()
            .flex_col()
            .gap_1()
            .child(section_label("HOVER", p.violet))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .text_color(hx(p.text))
                    .whitespace_normal()
                    .child(card.title.clone()),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(card.subtitle.clone()),
            );
        for line in &card.lines {
            tip = tip.child(
                div()
                    .w_full()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(p.text_soft))
                    .whitespace_normal()
                    .child(line.clone()),
            );
        }
        tip.into_any_element()
    }

    fn wb_select_project(&mut self, path: String, cx: &mut Context<Self>) {
        if path.trim().is_empty() {
            return;
        }
        self.wb_ui.selected_path = path.clone();
        self.wb_ui.hover_key.clear();
        self.wb_ui.hover_card = None;
        self.set_input_text("cwd", path.clone());
        self.set_input_text("codepath", path.clone());
        // Force CODE workspace to load the new folder on its next render.
        self.code_ui.folder = path;
        self.code_ui.loaded_folder.clear();
        self.code_ui.initialized = true;
        cx.notify();
    }

    pub fn wb_set_view(&mut self, view: WbView, window: &mut Window, cx: &mut Context<Self>) {
        self.wb_ui.view = view;
        if view == WbView::Code {
            let path = if !self.wb_ui.selected_path.is_empty() {
                self.wb_ui.selected_path.clone()
            } else {
                self.wb_current_path()
            };
            if !path.is_empty() && Path::new(&path).is_dir() {
                self.set_input_text("codepath", path.clone());
                self.code_ui.folder = path.clone();
                self.code_ui.loaded_folder.clear();
                self.code_ui.initialized = true;
            }
        }
        window.focus(&self.focus_root, cx);
        self.focused_term = None;
        cx.notify();
    }

    fn wb_launch_context(&self) -> LaunchContext {
        let mut ctx = LaunchContext::from_env();
        ctx.buffdeck_home = crate::config::buffdeck_home();
        ctx.freebuff_ack = self.settings.freebuff_ack;
        ctx
    }

    /// Launch (or focus) one provider slot from WORKBENCH. Freebuff slots are
    fn wb_provider_cwd(&self) -> String {
        let active = self.wb_current_path();
        if Path::new(&active).is_dir() {
            active
        } else if Path::new(&self.wb_ui.selected_path).is_dir() {
            self.wb_ui.selected_path.clone()
        } else {
            crate::config::default_cwd()
        }
    }

    /// Start one non-Freebuff provider PTY and store its session. Shared by
    /// the sidebar launch button and the automatic worker queue launcher.
    fn wb_spawn_provider_pty(
        &mut self,
        slot_idx: usize,
        slot: &ProviderSlot,
        cwd: &str,
        ctx: &LaunchContext,
    ) -> Result<(String, Option<String>), (String, bool)> {
        match providers::launch_decision(slot, cwd, ctx) {
            LaunchDecision::Launch(spec) if spec.kind == LaunchKind::Pty => {
                // Create the isolated config folders before the provider starts.
                for (k, v) in &spec.env {
                    if k.starts_with("XDG_") {
                        let _ = std::fs::create_dir_all(v);
                    }
                }
                match PtySession::spawn_program(
                    &spec.program,
                    &spec.args,
                    &spec.env,
                    &spec.cwd,
                    WB_ROWS,
                    WB_COLS,
                ) {
                    Ok(session) => {
                        let label = if slot.label.trim().is_empty() {
                            slot.provider.alias().to_string()
                        } else {
                            slot.label.clone()
                        };
                        self.wb_ui.sessions[slot_idx] = Some(WbSession {
                            session,
                            snapshot: Arc::new(ScreenSnapshot::default()),
                            last_bytes: u64::MAX,
                            was_alive: true,
                            cwd: spec.cwd.clone(),
                            started_at_ms: now_ms(),
                        });
                        self.wb_ui.errors[slot_idx] = None;
                        self.wb_ui.warnings[slot_idx] = spec.warnings.first().cloned();
                        self.wb_ui.hints[slot_idx] = providers::shows_model_hint(slot)
                            .then(|| crate::effort::provider_hint(&slot.model_preference));
                        // Refresh the sidebar cache so the new provider session
                        // shows under its project as Working.
                        self.wb_ui.projects_loaded_ms = 0;
                        Ok((label, spec.warnings.first().cloned()))
                    }
                    Err(e) => {
                        self.wb_ui.errors[slot_idx] = Some(e.clone());
                        Err((e, false))
                    }
                }
            }
            LaunchDecision::Launch(_) => {
                let msg = "This slot is monitor-only; no process was started.".to_string();
                self.wb_ui.errors[slot_idx] = Some(msg.clone());
                Err((msg, true))
            }
            LaunchDecision::Parked(e) => {
                self.wb_ui.errors[slot_idx] = Some(e.clone());
                Err((e, true))
            }
            LaunchDecision::Refused(e) => {
                self.wb_ui.errors[slot_idx] = Some(e.clone());
                Err((e, false))
            }
        }
    }

    /// Auto-launch an enabled non-Freebuff provider for a queued worker job.
    /// Never touches Freebuff, Desktop, or the reserved slot.
    fn wb_auto_start_provider(&mut self, slot_idx: usize) -> Result<String, String> {
        let Some(slot) = self.settings.provider_slots.get(slot_idx).cloned() else {
            return Err(format!("provider slot {} does not exist", slot_idx + 1));
        };
        match slot.provider {
            ProviderId::FreebuffCli => {
                return Err("Freebuff is human-started only; worker auto-launch refuses it".into());
            }
            ProviderId::FreebuffDesktop => {
                return Err("Freebuff Desktop is a read-only monitor".into());
            }
            ProviderId::Reserved => return Err("the reserved slot cannot run workers".into()),
            _ => {}
        }
        if !slot.enabled {
            return Err(format!(
                "{} is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.",
                slot.label
            ));
        }
        if let Some(run) = self.wb_ui.sessions.get(slot_idx).and_then(|s| s.as_ref())
            && run.session.alive()
        {
            return Ok(if slot.label.trim().is_empty() {
                slot.provider.alias().to_string()
            } else {
                slot.label.clone()
            });
        }
        let cwd = self.wb_provider_cwd();
        let ctx = self.wb_launch_context();
        self.wb_spawn_provider_pty(slot_idx, &slot, &cwd, &ctx)
            .map(|(label, _)| label)
            .map_err(|(e, _)| e)
    }

    /// Deliver queued non-Freebuff worker jobs into provider PTYs. Jobs for
    /// different provider slots deliver in parallel in the same tick, while
    /// each slot keeps its own 1.5 s startup grace and 1.8 s pacing so bursts
    /// never collide in one TUI. Freebuff is refused before anything is
    /// launched or typed. A job is marked `sending` before typing, so a failed
    /// queue write can never deliver the same prompt twice.
    pub fn deliver_worker_jobs(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        // Throttle queue-file reads when there is nothing pending.
        if now.saturating_sub(self.wb_ui.workers_checked_ms) < 250 && self.wb_ui.worker_pending == 0
        {
            return false;
        }
        self.wb_ui.workers_checked_ms = now;
        let jobs = crate::worker_queue::pending();
        let mut changed = false;
        if self.wb_ui.worker_pending != jobs.len() {
            self.wb_ui.worker_pending = jobs.len();
            changed = true;
        }
        if jobs.is_empty() {
            return changed;
        }
        // First pass: finish jobs that can never run, auto-launch every
        // stopped slot that has a pending job (at most once per slot per
        // tick, so different providers start together), and mark the slots
        // that are live, past their startup grace, and outside their pacing
        // window.
        let mut launched = [false; providers::MAX_SLOTS];
        let mut ready = [false; providers::MAX_SLOTS];
        for job in &jobs {
            let slot_idx = match crate::worker_queue::resolve_target_for(
                self.settings.workflow_preset,
                &job.target,
                &self.settings.provider_slots,
            ) {
                Ok(i) => i,
                Err(e) => {
                    if matches!(
                        crate::worker_queue::finish(&job.id, "error", None, &e, now),
                        Ok(true)
                    ) {
                        self.toast(format!("Worker job {}: {}", job.id, e), pal().amber);
                        changed = true;
                    }
                    continue;
                }
            };
            let Some(slot) = self.settings.provider_slots.get(slot_idx).cloned() else {
                let e = format!("provider slot {} does not exist", slot_idx + 1);
                if matches!(
                    crate::worker_queue::finish(&job.id, "error", None, &e, now),
                    Ok(true)
                ) {
                    self.toast(format!("Worker job {}: {}", job.id, e), pal().rose);
                    changed = true;
                }
                continue;
            };
            if matches!(
                slot.provider,
                ProviderId::FreebuffCli | ProviderId::FreebuffDesktop | ProviderId::Reserved
            ) || !slot.enabled
            {
                let e = format!("{} cannot take worker jobs", slot.label);
                if matches!(
                    crate::worker_queue::finish(&job.id, "error", Some(slot_idx), &e, now),
                    Ok(true)
                ) {
                    self.toast(format!("Worker job {}: {}", job.id, e), pal().rose);
                    changed = true;
                }
                continue;
            }
            let alive = self
                .wb_ui
                .sessions
                .get(slot_idx)
                .and_then(|s| s.as_ref())
                .is_some_and(|r| r.session.alive());
            if !alive {
                if launched[slot_idx] {
                    continue;
                }
                match self.wb_auto_start_provider(slot_idx) {
                    Ok(label) => {
                        launched[slot_idx] = true;
                        self.wb_ui.active_slot = Some(slot_idx);
                        self.toast(
                            format!("Worker auto-launched {} for job {}.", label, job.id),
                            pal().lime,
                        );
                        changed = true;
                        cx.notify();
                    }
                    Err(e) => {
                        if matches!(
                            crate::worker_queue::finish(&job.id, "error", Some(slot_idx), &e, now),
                            Ok(true)
                        ) {
                            self.toast(format!("Worker job {}: {}", job.id, e), pal().amber);
                            changed = true;
                        }
                    }
                }
                continue;
            }
            let Some(run) = self.wb_ui.sessions.get(slot_idx).and_then(|s| s.as_ref()) else {
                continue;
            };
            let age = now.saturating_sub(run.started_at_ms);
            let bytes = run.session.bytes_since();
            if age < 1_500 || (bytes == 0 && age < 6_000) {
                // Wait for the TUI to draw its prompt before typing.
                continue;
            }
            if now.saturating_sub(self.wb_ui.worker_last_sent[slot_idx]) < 1_800 {
                // Pace bursts into the same terminal.
                continue;
            }
            ready[slot_idx] = true;
        }
        // Second pass: type at most one job per ready slot, across all ready
        // slots in the same tick.
        let slots = &self.settings.provider_slots;
        let preset = self.settings.workflow_preset;
        let plan = crate::worker_queue::plan_tick(
            &jobs,
            &|target| crate::worker_queue::resolve_target_for(preset, target, slots),
            &|slot| slot < providers::MAX_SLOTS && ready[slot],
        );
        for (slot_idx, job) in plan {
            let Some(slot) = self.settings.provider_slots.get(slot_idx).cloned() else {
                continue;
            };
            let label = if slot.label.trim().is_empty() {
                slot.provider.alias().to_string()
            } else {
                slot.label.clone()
            };
            let Some(session) = self
                .wb_ui
                .sessions
                .get(slot_idx)
                .and_then(|s| s.as_ref())
                .map(|r| r.session.clone())
            else {
                continue;
            };
            // Claim the job first: if this write fails, do not type anything
            // (the job stays pending and is retried on the next tick).
            match crate::worker_queue::begin_send(&job.id, slot_idx, now) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(e) => {
                    let msg = format!("Worker queue busy: {}", e);
                    if self.wb_ui.errors[slot_idx].as_deref() != Some(msg.as_str()) {
                        self.wb_ui.errors[slot_idx] = Some(msg);
                        changed = true;
                    }
                    continue;
                }
            }
            if self.wb_ui.errors.get(slot_idx).is_some_and(|e| {
                e.as_deref()
                    .is_some_and(|m| m.starts_with("Worker queue busy:"))
            }) {
                self.wb_ui.errors[slot_idx] = None;
            }
            session.send_text(&job.text);
            session.write_bytes(b"\r");
            if session.alive() {
                self.wb_ui.worker_last_sent[slot_idx] = now;
                let note = format!("sent to {}", label);
                match crate::worker_queue::finish(&job.id, "sent", Some(slot_idx), &note, now) {
                    Ok(true) => {
                        self.toast(
                            format!("Worker job {} sent to {}.", job.id, label),
                            pal().lime,
                        );
                        changed = true;
                    }
                    Ok(false) => {}
                    Err(e) => {
                        // The prompt was typed; the job stays `sending` and is
                        // not retried, so it can never be delivered twice.
                        self.toast(
                            format!(
                                "Worker job {} was typed into {}, but saving its status failed: {}",
                                job.id, label, e
                            ),
                            pal().amber,
                        );
                        changed = true;
                    }
                }
            } else {
                let e = format!("{} terminal closed before the job could be sent", label);
                if matches!(
                    crate::worker_queue::finish(&job.id, "error", Some(slot_idx), &e, now),
                    Ok(true)
                ) {
                    self.toast(format!("Worker job {}: {}", job.id, e), pal().rose);
                    changed = true;
                }
            }
        }
        if changed {
            self.wb_ui.worker_pending = crate::worker_queue::pending_count();
        }
        changed
    }

    /// human-started and gated; Desktop is a read-only monitor and never spawns.
    pub fn wb_launch_provider(
        &mut self,
        slot_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(slot) = self.settings.provider_slots.get(slot_idx).cloned() else {
            return;
        };
        if !slot.enabled {
            self.toast(
                format!(
                    "{} is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.",
                    slot.label
                ),
                pal().amber,
            );
            cx.notify();
            return;
        }
        match slot.provider {
            ProviderId::FreebuffDesktop => {
                self.toast(
                    "Freebuff Desktop is a read-only monitor. Open the app yourself; BuffDeck never launches it, signs it in, or edits its files.",
                    pal().amber,
                );
                cx.notify();
                return;
            }
            ProviderId::Reserved => {
                self.toast(
                    "The reserved slot is off until a verified provider is added.",
                    pal().muted,
                );
                cx.notify();
                return;
            }
            ProviderId::FreebuffCli => {
                let desktop = crate::account_limits::desktop_signed_in();
                if let Err(e) = crate::workbench::freebuff_gate(self.settings.freebuff_ack, desktop)
                {
                    self.toast(e, pal().rose);
                    cx.notify();
                    return;
                }
                self.nav = Nav::Deck;
                self.start_session(0, None, window, cx);
                return;
            }
            _ => {}
        }
        if let Some(run) = self.wb_ui.sessions.get(slot_idx).and_then(|s| s.as_ref())
            && run.session.alive()
        {
            self.wb_ui.active_slot = Some(slot_idx);
            window.focus(&self.wb_ui.focus, cx);
            self.focused_term = None;
            cx.notify();
            return;
        }
        let cwd = self.wb_provider_cwd();
        let ctx = self.wb_launch_context();
        match self.wb_spawn_provider_pty(slot_idx, &slot, &cwd, &ctx) {
            Ok((label, warning)) => {
                let _ = warning;
                self.wb_ui.active_slot = Some(slot_idx);
                if self.wb_ui.view == WbView::Code {
                    self.wb_ui.view = WbView::Chat;
                }
                window.focus(&self.wb_ui.focus, cx);
                self.focused_term = None;
                self.toast(
                    format!(
                        "{} launched in {}. Notes: buffdeck-msg mesh.",
                        label,
                        one_line(&cwd, 44)
                    ),
                    pal().lime,
                );
            }
            Err((e, amber)) => {
                self.toast(e, if amber { pal().amber } else { pal().rose });
            }
        }
        cx.notify();
    }

    pub fn wb_prompt_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input_text("wbprompt").trim().to_string();
        if text.is_empty() {
            return;
        }
        let Some(slot) = self.wb_ui.active_slot else {
            self.toast(
                "Pick a provider in the sidebar first. Your prompt draft is saved.",
                pal().amber,
            );
            cx.notify();
            return;
        };
        let alive = self
            .wb_ui
            .sessions
            .get(slot)
            .and_then(|s| s.as_ref())
            .is_some_and(|r| r.session.alive());
        if !alive {
            self.toast(
                "That provider session has ended. Relaunch it from the sidebar. Your prompt draft is saved.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        if let Some(run) = self.wb_ui.sessions.get(slot).and_then(|s| s.as_ref()) {
            run.session.send_text(&text);
            run.session.write_bytes(b"\r");
        }
        // Only clear the box and draft after the prompt was accepted.
        if let Some(s) = self.inputs.get_mut("wbprompt") {
            s.text.clear();
        }
        self.cancel_pending_draft("wbprompt");
        let _ = crate::drafts::clear_draft("wbprompt");
        window.focus(&self.wb_ui.focus, cx);
        self.focused_term = None;
        cx.notify();
    }

    /// Refresh provider snapshots from the tick. Returns true when something
    /// changed so the app redraws.
    pub fn wb_poll(&mut self) -> bool {
        let mut changed = self.wb_ui.studio.poll();
        if self.wb_refresh_handoffs(false) {
            changed = true;
        }
        let now = now_ms();
        if now.saturating_sub(self.wb_ui.mesh_checked_ms) >= WB_MESH_CHECK_MS {
            self.wb_ui.mesh_checked_ms = now;
            let unread = crate::agent_mesh::unread_count(WB_MESH_ALIAS);
            if unread != self.wb_ui.mesh_unread {
                self.wb_ui.mesh_unread = unread;
                changed = true;
            }
        }
        // Project details read `.git/HEAD` and folder mtime, so they are
        // cached here (on selection change and at most every 2 s), not in
        // the sidebar render path.
        let sel = if !self.wb_ui.selected_path.is_empty() {
            self.wb_ui.selected_path.clone()
        } else {
            self.wb_current_path()
        };
        if !sel.is_empty()
            && (self.wb_ui.details_path != sel
                || now.saturating_sub(self.wb_ui.details_checked_ms) >= WB_DETAILS_CHECK_MS)
        {
            self.wb_ui.details_path = sel.clone();
            self.wb_ui.details_checked_ms = now;
            let modified_ms = dir_mtime(Path::new(&sel))
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let details = crate::workbench::project_details(
                &sel,
                modified_ms,
                now,
                &self.settings.machine_name,
            );
            if self.wb_ui.details.as_ref() != Some(&details) {
                self.wb_ui.details = Some(details);
                changed = true;
            }
        }
        for s in self.wb_ui.sessions.iter_mut().flatten() {
            let alive = s.session.alive();
            let bytes = s.session.bytes_since();
            if bytes != s.last_bytes || alive != s.was_alive {
                s.last_bytes = bytes;
                s.snapshot = s.session.snapshot(false);
                s.was_alive = alive;
                changed = true;
            }
        }
        if changed {
            // Session state moved between Working/Settled; refresh the sidebar.
            self.wb_ui.projects_loaded_ms = 0;
        }
        changed
    }

    fn wb_project_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let groups = self.wb_projects();
        let query = self.input_text("wbsearch").trim().to_string();
        let searching = !query.is_empty();
        let visible: Vec<&WbGroup> = groups.iter().filter(|g| g.matches(&query)).collect();
        // Drop hover state when its row left the list (search/filter change).
        if !self.wb_ui.hover_key.is_empty() {
            let key = self.wb_ui.hover_key.clone();
            let mut valid = false;
            if let Some(idx) = key
                .strip_prefix("provider:")
                .and_then(|rest| rest.parse::<usize>().ok())
            {
                valid = self.wb_provider_row_visible(idx);
            }
            'rows: for g in &visible {
                if valid {
                    break;
                }
                if key == crate::workbench::project_hover_key(g) {
                    valid = true;
                    break;
                }
                for it in &g.working {
                    if key == crate::workbench::session_hover_key(g, it, true) {
                        valid = true;
                        break 'rows;
                    }
                }
                for it in &g.settled {
                    if key == crate::workbench::session_hover_key(g, it, false) {
                        valid = true;
                        break 'rows;
                    }
                }
            }
            if !valid {
                self.wb_ui.hover_key.clear();
                self.wb_ui.hover_card = None;
            }
        }
        let active_path = {
            let sel = self.wb_ui.selected_path.clone();
            if !sel.is_empty() {
                sel
            } else {
                self.wb_current_path()
            }
        };
        let mut col = div()
            .id("wb-sidebar")
            .w(px(WB_SIDEBAR_W))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(9.))
            .rounded(px(12.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hx(p.border))
            .overflow_y_scroll();

        let mini_btn = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .h(px(22.))
                .px(px(6.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .border_color(hxa(p.cyan, 0.4))
                .hover(|s| s.bg(hxa(p.cyan, 0.12)))
                .child(icon(IconName::Plus, p.cyan, 10.))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(8.))
                        .text_color(hx(p.cyan))
                        .child(label),
                )
        };
        let (fb_on, fb_ack, _) = self.wb_freebuff_status();
        let fb_ready = fb_on && fb_ack;
        let fb_waiting = self.wb_ui.handoffs.len();
        let fb_state = if fb_waiting > 0 {
            format!(
                "{} handoff{}",
                fb_waiting,
                if fb_waiting == 1 { "" } else { "s" }
            )
        } else if !fb_on {
            "slot off".to_string()
        } else if !fb_ack {
            "ack needed".to_string()
        } else {
            "center · open".to_string()
        };
        let fb_color = if fb_ready { p.lime } else { p.amber };
        col = col.child(
            div()
                .id("wb-freebuff")
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .h(px(30.))
                .px(px(7.))
                .rounded(px(8.))
                .cursor_pointer()
                .border_1()
                .border_color(hxa(fb_color, 0.45))
                .bg(hxa(fb_color, 0.07))
                .hover(|s| s.bg(hxa(p.lime, 0.16)))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.wb_launch_provider(0, window, cx);
                }))
                .child(dot(fb_color, fb_ready))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(if fb_ready { p.lime } else { p.amber }))
                        .child("FREEBUFF"),
                )
                .when(self.wb_ui.mesh_unread > 0, |el| {
                    el.child(pill(
                        format!("MESH {}", self.wb_ui.mesh_unread),
                        p.violet,
                        0.09,
                        p.violet,
                    ))
                })
                .child(div().flex_1())
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(8.))
                        .text_color(hx(if fb_ready { p.text_soft } else { p.amber }))
                        .child(fb_state),
                ),
        );
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .child(section_label("PROJECTS", p.muted))
                .child(div().flex_1())
                .child(mini_btn("wb-new-project", "NEW").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.run_action("new-project", window, cx);
                    },
                )))
                .child(mini_btn("wb-new-chat", "ASK").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.wb_ui.studio.follow = false;
                        this.wb_open_hosted(window, cx);
                    },
                ))),
        );
        // Collapse/expand + search + map: quick navigation on top of projects.
        col = col.child(
            div().w_full().child(
                self.input_box("wbsearch", "Search projects…", window, cx)
                    .w_full(),
            ),
        );
        col = col.child(
            div()
                .id("wb-map")
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .h(px(24.))
                .px(px(7.))
                .rounded(px(7.))
                .cursor_pointer()
                .border_1()
                .border_color(hxa(p.cyan, 0.25))
                .bg(hxa(p.cyan, 0.05))
                .hover(|s| s.bg(hxa(p.cyan, 0.12)))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.run_action("open-projmap", window, cx);
                }))
                .child(icon(IconName::FolderOpen, p.cyan, 11.))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(8.5))
                        .text_color(hx(p.cyan))
                        .child("MAP"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(8.))
                        .text_color(hx(p.muted))
                        .overflow_hidden()
                        .child("central map of all projects"),
                ),
        );
        if visible.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child(if searching {
                        "No projects match this search."
                    } else {
                        "No project folders yet. NEW creates one, or open a folder in DECK."
                    }),
            );
        }
        for (gi, g) in visible.iter().enumerate() {
            let selected = !g.path.is_empty() && g.path == active_path;
            let key = if g.path.is_empty() {
                g.name.clone()
            } else {
                g.path.clone()
            };
            let path = g.path.clone();
            let toggle_key = key.clone();
            let is_collapsed = self.wb_ui.collapsed.contains(&key);
            let show_open = searching || !is_collapsed;
            let name = one_line(&g.name, 20);
            let total = g.total();
            let mut row = div()
                .id(format!("wb-proj-{}", gi))
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .h(px(28.))
                .px(px(4.))
                .rounded(px(7.))
                .cursor_pointer()
                .border_1()
                .when(selected, |el| {
                    el.bg(hxa(p.cyan, 0.13)).border_color(hxa(p.cyan, 0.45))
                })
                .when(!selected, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel_hi)))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.wb_select_project(path.clone(), cx);
                }))
                .child(
                    div()
                        .id(format!("wb-proj-toggle-{}", gi))
                        .w(px(18.))
                        .h(px(22.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .hover(|s| s.bg(hxa(p.text, 0.10)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(i) =
                                this.wb_ui.collapsed.iter().position(|x| x == &toggle_key)
                            {
                                this.wb_ui.collapsed.remove(i);
                            } else {
                                this.wb_ui.collapsed.push(toggle_key.clone());
                            }
                            cx.notify();
                        }))
                        .child(icon(
                            if show_open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            },
                            p.muted,
                            11.,
                        )),
                )
                .child(icon(
                    IconName::FolderOpen,
                    if selected { p.cyan } else { p.muted },
                    13.,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_size(px(10.))
                        .text_color(hx(if selected { p.text } else { p.text_soft }))
                        .overflow_hidden()
                        .child(name),
                );
            if total > 0 {
                row = row.child(pill(format!("{}", total), p.muted, 0.10, p.muted));
            }
            let hover_group: WbGroup = (**g).clone();
            row = row.on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                if *hovered {
                    this.wb_hover_project(&hover_group, cx);
                } else {
                    let key = crate::workbench::project_hover_key(&hover_group);
                    this.wb_hover_leave(&key, cx);
                }
            }));
            col = col.child(row);
            if selected && !g.path.is_empty() {
                col = col.child(
                    div()
                        .w_full()
                        .pl(px(24.))
                        .pr(px(4.))
                        .flex()
                        .items_center()
                        .gap_2()
                        .font_family(FONT_MONO)
                        .text_size(px(8.))
                        .text_color(hx(p.faint))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .child(one_line(&g.path, 28)),
                        )
                        .when(!g.working.is_empty(), |el| {
                            el.child(format!("W {}", g.working.len()))
                        })
                        .when(!g.settled.is_empty(), |el| {
                            el.child(format!("S {}", g.settled.len()))
                        }),
                );
                if let Some(details) = self.wb_ui.details.as_ref()
                    && self.wb_ui.details_path == g.path
                {
                    col = col.child(
                        div()
                            .w_full()
                            .pl(px(24.))
                            .pr(px(4.))
                            .h(px(13.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap_1()
                            .font_family(FONT_MONO)
                            .text_size(px(8.))
                            .text_color(hx(p.muted))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(one_line(&details.line(), 34)),
                            ),
                    );
                }
            }
            if show_open && total > 0 {
                let mut sub = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .pl(px(14.))
                    .pr(px(3.))
                    .pb(px(2.));
                if !g.working.is_empty() {
                    sub = sub.child(div().pl(px(4.)).pt(px(2.)).child(section_label(
                        format!("WORKING · {}", g.working.len()),
                        p.lime,
                    )));
                    for (ii, it) in g.working.iter().take(5).enumerate() {
                        let hover_group: WbGroup = (**g).clone();
                        let hover_label = it.clone();
                        sub = sub.child(
                            div()
                                .id(format!("wb-work-{}-{}", gi, ii))
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .h(px(19.))
                                .pl(px(4.))
                                .rounded(px(5.))
                                .hover(|s| s.bg(hxa(p.text, 0.05)))
                                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                                    if *hovered {
                                        this.wb_hover_session(&hover_group, &hover_label, true, cx);
                                    } else {
                                        let key = crate::workbench::session_hover_key(
                                            &hover_group,
                                            &hover_label,
                                            true,
                                        );
                                        this.wb_hover_leave(&key, cx);
                                    }
                                }))
                                .child(dot(p.lime, true))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family(FONT_MONO)
                                        .text_size(px(8.5))
                                        .text_color(hx(p.text_soft))
                                        .overflow_hidden()
                                        .child(one_line(it, 25)),
                                ),
                        );
                    }
                    if g.working.len() > 5 {
                        sub = sub.child(
                            div()
                                .pl(px(14.))
                                .font_family(FONT_MONO)
                                .text_size(px(8.))
                                .text_color(hx(p.muted))
                                .child(format!("+{} more working", g.working.len() - 5)),
                        );
                    }
                }
                if !g.settled.is_empty() {
                    sub = sub.child(div().pl(px(4.)).pt(px(2.)).child(section_label(
                        format!("SETTLED · {}", g.settled.len()),
                        p.muted,
                    )));
                    for (ii, it) in g.settled.iter().take(5).enumerate() {
                        let hover_group: WbGroup = (**g).clone();
                        let hover_label = it.clone();
                        sub = sub.child(
                            div()
                                .id(format!("wb-settled-{}-{}", gi, ii))
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .h(px(19.))
                                .pl(px(4.))
                                .rounded(px(5.))
                                .hover(|s| s.bg(hxa(p.text, 0.05)))
                                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                                    if *hovered {
                                        this.wb_hover_session(
                                            &hover_group,
                                            &hover_label,
                                            false,
                                            cx,
                                        );
                                    } else {
                                        let key = crate::workbench::session_hover_key(
                                            &hover_group,
                                            &hover_label,
                                            false,
                                        );
                                        this.wb_hover_leave(&key, cx);
                                    }
                                }))
                                .child(dot(p.faint, false))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .font_family(FONT_MONO)
                                        .text_size(px(8.5))
                                        .text_color(hx(p.faint))
                                        .overflow_hidden()
                                        .child(one_line(it, 25)),
                                ),
                        );
                    }
                    if g.settled.len() > 5 {
                        sub = sub.child(
                            div()
                                .pl(px(14.))
                                .font_family(FONT_MONO)
                                .text_size(px(8.))
                                .text_color(hx(p.muted))
                                .child(format!("+{} more settled", g.settled.len() - 5)),
                        );
                    }
                }
                col = col.child(sub);
            }
        }

        let mut provs = div().flex().flex_col().gap_1().w_full();
        let mut has_provs = false;
        for idx in 0..providers::MAX_SLOTS {
            let Some(prow) = self.wb_provider_row(idx) else {
                continue;
            };
            has_provs = true;
            let color = if prow.running {
                p.lime
            } else if prow.slot.enabled {
                p.cyan
            } else {
                p.faint
            };
            let hover_key = crate::workbench::provider_hover_key(idx);
            provs = provs.child(
                div()
                    .id(format!("wb-provider-{}", idx))
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .h(px(25.))
                    .px(px(7.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(prow.active || prow.running, |el| {
                        el.bg(hxa(p.lime, 0.10))
                            .border_1()
                            .border_color(hxa(p.lime, 0.38))
                    })
                    .when(!(prow.active || prow.running), |el| {
                        el.hover(|s| s.bg(hxa(p.text, 0.05)))
                    })
                    .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if *hovered {
                            this.wb_hover_provider(idx, cx);
                        } else {
                            this.wb_hover_leave(&hover_key, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.wb_launch_provider(idx, window, cx);
                    }))
                    .child(dot(color, prow.running))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(if prow.active || prow.running {
                                p.text
                            } else {
                                p.text_soft
                            }))
                            .overflow_hidden()
                            .child(one_line(&prow.label, 14)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.))
                            .text_color(hx(if prow.running { p.lime } else { p.faint }))
                            .child(prow.state),
                    ),
            );
        }
        if has_provs {
            let mut head = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(section_label("PROVIDERS   /   WORKER TARGETS", p.muted))
                .child(div().flex_1());
            if self.wb_ui.worker_pending > 0 {
                head = head.child(pill(
                    format!("{} pending", self.wb_ui.worker_pending),
                    p.amber,
                    0.10,
                    p.amber,
                ));
            }
            col = col
                .child(div().w_full().h(px(1.)).bg(hx(p.border)).my_1())
                .child(head)
                .child(provs);
        }
        col = col
            .child(div().w_full().h(px(1.)).bg(hx(p.border)).my_1())
            .child(section_label(
                "HOSTED HELPERS   /   NO COMPUTER USE",
                p.muted,
            ))
            .child(self.studio_roster(false, cx));
        let hover_card = self.wb_ui.hover_card.clone();
        let mut outer = div()
            .relative()
            .w(px(WB_SIDEBAR_W))
            .h_full()
            .flex_none()
            .child(col);
        if let Some(card) = hover_card {
            outer = outer.child(self.wb_hover_card_el(card, 146., 9., 9.));
        }
        outer.into_any_element()
    }

    /// Compact project picker for narrow windows (<980 px), where the full
    /// sidebar is hidden. Keeps search, Map, and project switching reachable
    /// at 420 px without stealing much height from the terminal.
    fn wb_narrow_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let groups = self.wb_projects();
        let query = self.input_text("wbsearch").trim().to_string();
        let visible: Vec<&WbGroup> = groups.iter().filter(|g| g.matches(&query)).collect();
        let active_path = {
            let sel = self.wb_ui.selected_path.clone();
            if !sel.is_empty() {
                sel
            } else {
                self.wb_current_path()
            }
        };
        let mut chips = div().flex().flex_wrap().items_center().gap_1().w_full();
        for (gi, g) in visible.iter().take(6).enumerate() {
            let selected = !g.path.is_empty() && g.path == active_path;
            let path = g.path.clone();
            let hover_group: WbGroup = (**g).clone();
            let hover_key = crate::workbench::project_hover_key(g);
            let label = if g.total() > 0 {
                format!("{} ({})", one_line(&g.name, 14), g.total())
            } else {
                one_line(&g.name, 16)
            };
            chips = chips.child(
                div()
                    .id(format!("wb-nproj-{}", gi))
                    .h(px(22.))
                    .px(px(7.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .border_1()
                    .when(selected, |el| {
                        el.bg(hxa(p.cyan, 0.14)).border_color(hxa(p.cyan, 0.5))
                    })
                    .when(!selected, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|s| s.bg(hx(p.panel_hi)))
                    })
                    .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if *hovered {
                            this.wb_hover_project(&hover_group, cx);
                        } else {
                            this.wb_hover_leave(&hover_key, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.wb_select_project(path.clone(), cx);
                    }))
                    .child(icon(
                        IconName::FolderOpen,
                        if selected { p.cyan } else { p.muted },
                        10.,
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.5))
                            .text_color(hx(if selected { p.text } else { p.text_soft }))
                            .child(label),
                    ),
            );
        }
        if visible.len() > 6 {
            chips = chips.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.))
                    .text_color(hx(p.faint))
                    .child(format!("+{} more · search", visible.len() - 6)),
            );
        }
        if visible.is_empty() {
            chips = chips.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(p.faint))
                    .child(if query.trim().is_empty() {
                        "No project folders yet."
                    } else {
                        "No projects match this search."
                    }),
            );
        }
        let col = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .flex_none()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(section_label("PROJECTS", p.muted))
                    .child(pill(format!("{}", groups.len()), p.muted, 0.10, p.muted))
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("wb-narrow-map")
                            .h(px(22.))
                            .px(px(7.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .gap_1()
                            .cursor_pointer()
                            .border_1()
                            .border_color(hxa(p.cyan, 0.4))
                            .hover(|s| s.bg(hxa(p.cyan, 0.12)))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_action("open-projmap", window, cx);
                            }))
                            .child(icon(IconName::FolderOpen, p.cyan, 10.))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(8.))
                                    .text_color(hx(p.cyan))
                                    .child("MAP"),
                            ),
                    ),
            )
            .child(
                div().w_full().child(
                    self.input_box("wbsearch", "Search projects…", window, cx)
                        .w_full(),
                ),
            )
            .child(chips);
        col.into_any_element()
    }

    /// Freebuff CLI readiness for the WORKBENCH center: (slot on, ack on, text).
    fn wb_freebuff_status(&self) -> (bool, bool, &'static str) {
        let on = self
            .settings
            .provider_slots
            .first()
            .is_some_and(|s| s.enabled);
        let ack = self.settings.freebuff_ack;
        let state = if !on {
            "Freebuff CLI slot is off. Turn it on in CONFIG → PROVIDERS & FAIR USE."
        } else if !ack {
            "The Freebuff fair-use acknowledgement is off. Open CONFIG → PROVIDERS & FAIR USE to turn it on."
        } else {
            "Freebuff CLI is the lead agent on this PC. One CLI account. You start each tab."
        };
        (on, ack, state)
    }

    /// Open the hosted helper pane (ASK). Text-only, no computer use.
    pub fn wb_open_hosted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wb_ui.hosted_open = true;
        self.wb_ui.active_slot = None;
        self.wb_set_view(WbView::Chat, window, cx);
        self.focus_input("studio", window, cx);
    }

    /// Return from the hosted helper to the Freebuff center.
    pub fn wb_close_hosted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wb_ui.hosted_open = false;
        self.wb_ui.active_slot = None;
        self.wb_set_view(WbView::Chat, window, cx);
    }

    /// Reload open handoffs for Freebuff into the cached list. Returns true
    /// when the list changed; `force` skips the 700 ms throttle.
    pub fn wb_refresh_handoffs(&mut self, force: bool) -> bool {
        let now = crate::util::now_ms();
        if !force && now.saturating_sub(self.wb_ui.handoffs_checked_ms) < 700 {
            return false;
        }
        self.wb_ui.handoffs_checked_ms = now;
        let open = crate::handoff::open_items();
        if open != self.wb_ui.handoffs {
            self.wb_ui.handoffs = open;
            return true;
        }
        false
    }

    /// Save a computer-use handoff for Freebuff (from ASK or another caller).
    /// The text lands in the Freebuff chat composer when the human presses
    /// **Use in Freebuff**; nothing is typed into a terminal here.
    pub fn wb_handoff_new(&mut self, from: &str, text: &str, cx: &mut Context<Self>) {
        match crate::handoff::enqueue(from, text, crate::util::now_ms()) {
            Ok(h) => {
                self.wb_refresh_handoffs(true);
                self.toast(
                    format!(
                        "Handoff {} saved for Freebuff. Open the Freebuff center to use it.",
                        h.id
                    ),
                    pal().lime,
                );
            }
            Err(e) => self.toast(e, pal().amber),
        }
        cx.notify();
    }

    /// Load a handoff into the Freebuff chat composer (VISUAL → CHAT) for the
    /// active Freebuff tab. When no Freebuff tab is alive, the normal Freebuff
    /// gate (slot on, fair-use ack, Desktop limit) runs first; the human still
    /// presses Enter to send.
    pub fn wb_handoff_use(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = crate::handoff::open_items()
            .into_iter()
            .find(|h| h.id == id)
        else {
            self.wb_refresh_handoffs(true);
            self.toast("That handoff is no longer waiting.", pal().muted);
            cx.notify();
            return;
        };
        // Incognito tabs are never handoff targets.
        let tab_alive =
            |this: &Self, t: usize| this.exposed_live_tab(t).is_some_and(|l| l.session.alive());
        // A loaded handoff remembers its tab; prefer that tab while it is alive.
        let preferred = item.tab.filter(|t| tab_alive(self, *t));
        let mut tab = preferred
            .or_else(|| self.visual_chat_tab().filter(|t| tab_alive(self, *t)))
            .or_else(|| (0..crate::config::MAX_CHAT_TABS).find(|t| tab_alive(self, *t)));
        if tab.is_none() {
            let slot_on = self
                .settings
                .provider_slots
                .first()
                .is_some_and(|s| s.enabled);
            if !slot_on {
                self.toast(
                    "Freebuff CLI slot is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.",
                    pal().amber,
                );
                cx.notify();
                return;
            }
            let desktop = crate::account_limits::desktop_signed_in();
            if let Err(e) = crate::workbench::freebuff_gate(self.settings.freebuff_ack, desktop) {
                self.toast(e, pal().rose);
                cx.notify();
                return;
            }
            // Never reuse an incognito tab: start a normal chat in a free tab.
            let free = (0..crate::config::MAX_CHAT_TABS).find(|t| {
                self.sessions.get(*t).is_none_or(|s| s.is_none()) && !self.is_incognito(*t)
            });
            let Some(free) = free else {
                self.toast(
                    "No normal Freebuff tab is free. Close an incognito tab or start a chat in DECK.",
                    pal().amber,
                );
                cx.notify();
                return;
            };
            if self.start_session(free, None, window, cx) {
                tab = self
                    .active_tab
                    .filter(|t| tab_alive(self, *t))
                    .or_else(|| (0..crate::config::MAX_CHAT_TABS).find(|t| tab_alive(self, *t)));
            }
            if tab.is_none() {
                // spawn_session_in already showed the reason (gate, CLI not
                // found, login limit); do not overwrite that toast.
                cx.notify();
                return;
            }
        }
        let Some(tab) = tab else {
            return;
        };
        // The chat composer (input "chat") lives in VISUAL → CHAT mode, not on
        // the DECK terminal: open that view for the Freebuff tab so the loaded
        // text is visible and focused.
        self.open_chat_view(tab, window, cx);
        let current = self.input_text("chat").trim().to_string();
        let text = item.text.clone();
        // Re-pressing Use in Freebuff only adds the text when the composer no
        // longer holds it, so a loaded handoff can always be put back.
        if current != text && !current.contains(&text) {
            let next = if current.is_empty() {
                text.clone()
            } else {
                format!("{current}\n\n{text}")
            };
            self.set_input_text("chat", next);
        }
        self.focus_input("chat", window, cx);
        if let Err(e) = crate::handoff::mark_loaded(id, Some(tab), crate::util::now_ms()) {
            self.toast(e, pal().amber);
        }
        self.wb_refresh_handoffs(true);
        self.toast(
            format!(
                "Handoff {} is in the Freebuff composer. Check it, then press Enter to send.",
                id
            ),
            pal().lime,
        );
        cx.notify();
    }

    fn wb_handoff_done(&mut self, id: &str, cx: &mut Context<Self>) {
        let ok = crate::handoff::done(id, crate::util::now_ms());
        self.wb_refresh_handoffs(true);
        self.toast(
            if ok {
                format!("Handoff {} marked done.", id)
            } else {
                "That handoff is no longer waiting.".to_string()
            },
            pal().muted,
        );
        cx.notify();
    }

    fn wb_handoff_cancel(&mut self, id: &str, cx: &mut Context<Self>) {
        let ok = crate::handoff::cancel(id, crate::util::now_ms());
        self.wb_refresh_handoffs(true);
        self.toast(
            if ok {
                format!("Handoff {} cancelled.", id)
            } else {
                "That handoff is no longer waiting.".to_string()
            },
            pal().amber,
        );
        cx.notify();
    }

    /// Open a fresh Freebuff chat in `cwd`, load `prompt` into its composer, and
    /// open VISUAL → CHAT. Never sends: the human checks the prompt and presses
    /// Enter (the same rule as computer-use handoffs).
    fn wb_flow_open_session(
        &mut self,
        cwd: &str,
        prompt: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<usize, String> {
        let slot_on = self
            .settings
            .provider_slots
            .first()
            .is_some_and(|s| s.enabled);
        if !slot_on {
            return Err(
                "Freebuff CLI slot is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.".into(),
            );
        }
        let desktop = crate::account_limits::desktop_signed_in();
        crate::workbench::freebuff_gate(self.settings.freebuff_ack, desktop)?;
        // Never reuse an incognito tab: start a normal chat in a free tab.
        let free = (0..crate::config::MAX_CHAT_TABS)
            .find(|t| self.sessions.get(*t).is_none_or(|s| s.is_none()) && !self.is_incognito(*t));
        if free.is_none() {
            return Err(
                "No normal Freebuff tab is free. Close a tab or start a chat in DECK.".into(),
            );
        }
        if !self.new_chat_in_active_account(Some(cwd), window, cx) {
            return Err("Could not open a fresh Freebuff chat.".into());
        }
        let Some(tab) = self
            .active_tab
            .filter(|t| self.exposed_live_tab(*t).is_some())
        else {
            return Err("Could not open a fresh Freebuff chat.".into());
        };
        self.open_chat_view(tab, window, cx);
        let current = self.input_text("chat").trim().to_string();
        if current.is_empty() {
            self.set_input_text("chat", prompt.to_string());
        } else if !current.contains(prompt) {
            self.set_input_text("chat", format!("{current}\n\n{prompt}"));
        }
        self.focus_input("chat", window, cx);
        Ok(tab)
    }

    /// Run one Flowkit workflow step in the current WORKBENCH project folder.
    /// `init` creates docs and installs skills; every other step first makes sure
    /// the project docs exist, then loads the step prompt into a fresh Freebuff
    /// chat in the project (or in the new ticket worktree for `implement`).
    pub fn wb_flow_action(&mut self, step: &str, window: &mut Window, cx: &mut Context<Self>) {
        let p = pal();
        let step = step.trim().to_ascii_lowercase();
        if !crate::flowkit::FLOW_STEPS.contains(&step.as_str()) {
            self.toast(
                format!("Unknown workflow step: {}", one_line(&step, 32)),
                p.amber,
            );
            cx.notify();
            return;
        }
        let project = self.wb_current_path().trim().to_string();
        if project.is_empty() || !Path::new(&project).is_dir() {
            self.toast("Pick a project folder first.", p.amber);
            cx.notify();
            return;
        }
        let raw = self.input_text("wbflow").trim().to_string();
        let args = match flow_action_args(&step, &raw) {
            Ok(a) => a,
            Err(e) => {
                self.toast(e, p.amber);
                cx.notify();
                return;
            }
        };
        let root = Path::new(&project);
        if step != "init"
            && let Err(e) = crate::flowkit::run_flow(root, &["init", "--install"])
        {
            crate::log::log_line(
                crate::log::Level::Error,
                "workflow",
                &format!(
                    "flow action failed: step=init project={} err={}",
                    one_line(&project, 120),
                    one_line(&e, 160)
                ),
            );
            self.toast(one_line(&e, 180), p.rose);
            cx.notify();
            return;
        }
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let out = match crate::flowkit::run_flow(root, &arg_refs) {
            Ok(o) => o,
            Err(e) => {
                crate::log::log_line(
                    crate::log::Level::Error,
                    "workflow",
                    &format!(
                        "flow action failed: step={} project={} err={}",
                        step,
                        one_line(&project, 120),
                        one_line(&e, 160)
                    ),
                );
                self.toast(one_line(&e, 180), p.rose);
                cx.notify();
                return;
            }
        };
        if step == "init" {
            let summary = if out.summary.trim().is_empty() {
                "Flowkit docs ready.".to_string()
            } else {
                out.summary.clone()
            };
            crate::log::log_line(
                crate::log::Level::Info,
                "workflow",
                &format!(
                    "flow action: step=init project={} summary={}",
                    one_line(&project, 120),
                    one_line(&summary, 160)
                ),
            );
            self.toast(one_line(&summary, 180), p.lime);
            cx.notify();
            return;
        }
        let prompt = out.prompt.clone();
        if prompt.trim().is_empty() {
            self.toast("Flowkit returned no prompt for this step.", p.amber);
            cx.notify();
            return;
        }
        let cwd = if step == "implement" {
            out.worktree
                .clone()
                .filter(|w| Path::new(w).is_dir())
                .unwrap_or_else(|| project.clone())
        } else {
            project.clone()
        };
        let ticket = out.ticket.clone().unwrap_or_default();
        let summary = if out.summary.trim().is_empty() {
            format!("Flowkit {} ready.", step)
        } else {
            out.summary.clone()
        };
        match self.wb_flow_open_session(&cwd, &prompt, window, cx) {
            Ok(tab) => {
                // The chat composer is one line high, so keep a readable copy of
                // the full prompt for the human to check before pressing Enter.
                let copy = crate::flowkit::save_prompt_copy(Path::new(&project), &step, &prompt);
                crate::log::log_line(
                    crate::log::Level::Info,
                    "workflow",
                    &format!(
                        "flow action: step={} project={} ticket={} worktree={} tab={} composer_chars={} prompt_file={}",
                        step,
                        one_line(&project, 120),
                        if ticket.is_empty() {
                            "-"
                        } else {
                            ticket.as_str()
                        },
                        one_line(&cwd, 120),
                        tab,
                        prompt.chars().count(),
                        copy.as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default()
                    ),
                );
                let msg = if step == "implement" && !ticket.is_empty() {
                    format!(
                        "Worktree ready for {}. Check the composer, then press Enter.",
                        ticket
                    )
                } else if step == "implement" {
                    format!(
                        "Worktree ready in {}. Check the composer, then press Enter.",
                        folder_name(&cwd)
                    )
                } else {
                    format!(
                        "{}. Check the composer, then press Enter.",
                        one_line(summary.trim_end_matches(['.', ' ']), 90)
                    )
                };
                self.toast(msg, p.lime);
            }
            Err(e) => {
                cx.write_to_clipboard(ClipboardItem::new_string(prompt.clone()));
                crate::log::log_line(
                    crate::log::Level::Error,
                    "workflow",
                    &format!(
                        "flow action failed: step={} project={} err={} (prompt copied)",
                        step,
                        one_line(&project, 120),
                        one_line(&e, 160)
                    ),
                );
                self.toast(
                    format!("{} Prompt copied to clipboard.", one_line(&e, 140)),
                    p.amber,
                );
            }
        }
        cx.notify();
    }

    /// Narrow-window switch: Freebuff center, hosted helper, and live provider
    /// terminals (so a running provider PTY stays reachable when the sidebar
    /// is hidden).
    fn wb_narrow_modes(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let hosted = self.wb_ui.hosted_open;
        let live_terminal = self.wb_ui.active_slot.is_some_and(|s| {
            self.wb_ui
                .sessions
                .get(s)
                .and_then(|x| x.as_ref())
                .is_some_and(|r| r.session.alive())
        });
        let chip = |id: String, label: &str, on: bool, color: u32| {
            div()
                .id(id)
                .h(px(22.))
                .px(px(8.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .when(on, |el| {
                    el.bg(hxa(color, 0.14)).border_color(hxa(color, 0.5))
                })
                .when(!on, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel_hi)))
                })
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(8.5))
                        .text_color(hx(if on { color } else { p.muted }))
                        .child(label.to_owned()),
                )
        };
        let mut row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .child(
                chip(
                    "wb-narrow-freebuff".into(),
                    "FREEBUFF",
                    !hosted && !live_terminal,
                    p.lime,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.wb_close_hosted(window, cx);
                })),
            )
            .child(
                chip("wb-narrow-ask".into(), "ASK HOSTED", hosted, p.violet).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.wb_open_hosted(window, cx);
                    },
                )),
            );
        for idx in 0..providers::MAX_SLOTS {
            let Some(prow) = self.wb_provider_row(idx) else {
                continue;
            };
            let hover_key = crate::workbench::provider_hover_key(idx);
            row = row.child(
                chip(
                    format!("wb-narrow-prov-{idx}"),
                    &prow.label.to_uppercase(),
                    prow.active,
                    if prow.running { p.lime } else { p.cyan },
                )
                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                    if *hovered {
                        this.wb_hover_provider(idx, cx);
                    } else {
                        this.wb_hover_leave(&hover_key, cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.wb_launch_provider(idx, window, cx);
                })),
            );
        }
        row.into_any_element()
    }

    /// Center workflow panel: Freebuff CLI is the lead agent on this PC. The
    /// hosted Studio (ASK) is a text-only helper and opens only on request.
    fn wb_freebuff_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let narrow = f32::from(window.viewport_size().width) < 700.;
        let (fb_on, fb_ack, state) = self.wb_freebuff_status();
        let ready = fb_on && fb_ack;
        let mut col =
            div()
                .id("fb-center")
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                // Tighter gaps on narrow keep the helper note readable at
                // 420x800 without scrolling.
                .gap(if narrow { px(8.) } else { px(12.) })
                .px_2()
                .py_1()
                .overflow_y_scroll()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .w_full()
                        .flex_none()
                        .child(dot(if ready { p.lime } else { p.amber }, ready))
                        .child(
                            div()
                                .text_size(px(if narrow { 14. } else { 17. }))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Freebuff"),
                        )
                        .child(pill("CENTER WORKFLOW", p.lime, 0.10, p.lime))
                        .when(self.wb_ui.mesh_unread > 0, |e| {
                            e.child(pill(
                                format!("MESH {}", self.wb_ui.mesh_unread),
                                p.violet,
                                0.09,
                                p.violet,
                            ))
                        })
                        .when(!narrow, |e| {
                            let ho = self.wb_ui.handoffs.len();
                            let hc = if ho > 0 { p.amber } else { p.muted };
                            let wc = if self.wb_ui.worker_pending > 0 {
                                p.cyan
                            } else {
                                p.muted
                            };
                            e.child(pill(format!("{} handoffs", ho), hc, 0.10, hc))
                                .child(pill(
                                    format!("{} provider jobs", self.wb_ui.worker_pending),
                                    wc,
                                    0.10,
                                    wc,
                                ))
                        })
                        .child(div().flex_1())
                        .when(!narrow, |e| {
                            e.child(
                                button_base("fb-ask", "Ask hosted helper", p.violet, false)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.wb_open_hosted(window, cx);
                                    })),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .w_full()
                        .flex_none()
                        .p_3()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(hx(p.border))
                        .bg(hx(p.panel))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(hx(p.text_soft))
                                .whitespace_normal()
                                .child(state),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    button_base("fb-open", "Open Freebuff CLI", p.lime, true)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.wb_launch_provider(0, window, cx);
                                        })),
                                )
                                .when(!ready, |e| {
                                    e.child(
                                        button_base("fb-config", "Open CONFIG", p.cyan, false)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.nav = Nav::Settings;
                                                window.focus(&this.focus_root, cx);
                                                this.focused_term = None;
                                                cx.notify();
                                            })),
                                    )
                                }),
                        ),
                );
        // Flowkit workflow strip: one click loads the step prompt into a
        // fresh Freebuff chat (human presses Enter) or creates a ticket worktree.
        let mut flow_buttons = div().flex().items_center().gap_1().flex_wrap().w_full();
        for (step, label, color) in [
            ("init", "INIT", p.cyan),
            ("grill", "GRILL", p.lime),
            ("glossary", "GLOSSARY", p.cyan),
            ("adr", "ADR", p.cyan),
            ("spec", "SPEC", p.cyan),
            ("tickets", "TICKETS", p.cyan),
            ("implement", "IMPLEMENT", p.lime),
            ("review", "REVIEW", p.amber),
            ("retro", "RETRO", p.violet),
            ("arch", "ARCH", p.cyan),
        ] {
            let id = format!("flow-{step}");
            flow_buttons =
                flow_buttons.child(button_base(id.clone(), label, color, false).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.run_action(&id, window, cx);
                    }),
                ));
        }
        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .flex_none()
                .p_3()
                .rounded(px(12.))
                .border_1()
                .border_color(hx(p.border))
                .bg(hx(p.panel))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .w_full()
                        .child(section_label("WORKFLOW · FLOWKIT", p.muted))
                        .child(pill("STANDALONE KIT", p.violet, 0.10, p.violet)),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(
                            "Grill with docs → spec → tickets → fresh worktree session → two-axis review → retro → architecture pass. Actions load a prompt into a fresh Freebuff chat; you press Enter.",
                        ),
                )
                .child(
                    div().w_full().child(self.input_box(
                        "wbflow",
                        "idea · feature slug · feature/01 (optional)",
                        window,
                        cx,
                    )),
                )
                .child(flow_buttons),
        );
        let live_tabs: Vec<usize> = (0..crate::config::MAX_CHAT_TABS)
            .filter(|t| self.exposed_live_tab(*t).is_some())
            .collect();
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(section_label("OPEN FREEBUFF TABS", p.muted))
                .child(pill(format!("{}", live_tabs.len()), p.muted, 0.10, p.muted)),
        );
        if live_tabs.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("No Freebuff tab is open. Open Freebuff CLI here, or use DECK."),
            );
        } else {
            let mut rows = div().flex().flex_col().gap_2().w_full().flex_none();
            for t in live_tabs {
                let (alive, working, folder) = {
                    let live = self.exposed_live_tab(t);
                    let alive = live.is_some_and(|l| l.session.alive());
                    let working = live.is_some_and(|l| l.working && l.session.alive());
                    let folder = live
                        .map(|l| {
                            if l.cwd.trim().is_empty() {
                                "Unfiled".to_string()
                            } else {
                                folder_name(&l.cwd)
                            }
                        })
                        .unwrap_or_default();
                    (alive, working, folder)
                };
                let tone = if !alive {
                    p.rose
                } else if working {
                    p.lime
                } else {
                    p.cyan
                };
                rows = rows.child(
                    div()
                        .id(format!("fb-tab-{t}"))
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .h(px(30.))
                        .px(px(9.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .border_1()
                        .border_color(hxa(tone, if working { 0.4 } else { 0.25 }))
                        .bg(hx(p.bg_deep))
                        .hover(|s| s.bg(hx(p.panel_hi)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.nav = Nav::Deck;
                            this.active_tab = Some(t);
                            this.account_last_tab[crate::config::tab_account(t)] = t;
                            this.focus_input("chat", window, cx);
                            cx.notify();
                        }))
                        .child(dot(tone, working))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.text))
                                .child(self.tab_name(t)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .overflow_hidden()
                                .child(one_line(&folder, 32)),
                        )
                        .child(pill(
                            if !alive {
                                "ended"
                            } else if working {
                                "working"
                            } else {
                                "open"
                            },
                            tone,
                            0.10,
                            tone,
                        )),
                );
            }
            col = col.child(rows);
        }
        // Computer-use handoffs: other agents cannot use this PC, so they ask
        // Freebuff here. The human still presses Enter in the Freebuff chat.
        let open_handoffs = self.wb_ui.handoffs.clone();
        let waiting = open_handoffs.len();
        let hcolor = if waiting > 0 { p.amber } else { p.muted };
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(section_label("HANDOFFS · FOR FREEBUFF", p.muted))
                .child(pill(format!("{}", waiting), hcolor, 0.10, hcolor)),
        );
        if open_handoffs.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child(
                        "No handoffs waiting. Other agents cannot use this PC: in ASK press Hand to Freebuff on a reply, run buffdeck-msg handoff send, or send handoff from the iPhone.",
                    ),
            );
        } else {
            let mut rows = div().flex().flex_col().gap_2().w_full().flex_none();
            for h in open_handoffs {
                let id_use = h.id.clone();
                let id_done = h.id.clone();
                let id_cancel = h.id.clone();
                let loaded = h.status == "loaded";
                let tone = if loaded { p.cyan } else { p.amber };
                rows =
                    rows.child(
                        div()
                            .id(format!("ho-{}", h.id))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .w_full()
                            .p_2()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(hxa(tone, 0.3))
                            .bg(hx(p.bg_deep))
                            .min_w_0()
                            // Header (state, id) and actions stack on separate rows
                            // so narrow layouts wrap the buttons cleanly and long
                            // sender labels clip instead of pushing buttons out.
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .w_full()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .flex_wrap()
                                            .w_full()
                                            .min_w_0()
                                            .child(pill(
                                                if loaded { "IN COMPOSER" } else { "WAITING" },
                                                tone,
                                                0.10,
                                                tone,
                                            ))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(9.))
                                                    .text_color(hx(p.muted))
                                                    .whitespace_nowrap()
                                                    .child(one_line(
                                                        &format!("{} · from {}", h.id, h.from),
                                                        64,
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .flex_wrap()
                                            .w_full()
                                            .min_w_0()
                                            .child(
                                                button_base(
                                                    format!("ho-use-{}", h.id),
                                                    "Use in Freebuff",
                                                    if loaded { p.cyan } else { p.lime },
                                                    false,
                                                )
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.wb_handoff_use(&id_use, window, cx);
                                                    },
                                                )),
                                            )
                                            .child(
                                                button_base(
                                                    format!("ho-done-{}", h.id),
                                                    "Done",
                                                    p.muted,
                                                    false,
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.wb_handoff_done(&id_done, cx);
                                                })),
                                            )
                                            .child(
                                                button_base(
                                                    format!("ho-cancel-{}", h.id),
                                                    "Cancel",
                                                    p.rose,
                                                    false,
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.wb_handoff_cancel(&id_cancel, cx);
                                                })),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(hx(p.text_soft))
                                    .whitespace_normal()
                                    .child(one_line(&h.text, 220)),
                            ),
                    );
            }
            col = col.child(rows);
        }
        col = col.child(div().flex_1());
        // Narrow already has the ASK HOSTED chip in the strip above and needs a
        // short note to fit 420x800 without clipping; wide keeps the full text.
        let note_text = if narrow {
            "Other agents cannot use this PC. Use ASK → Hand to Freebuff, buffdeck-msg handoff send, or phone handoff. Check the chat and press Enter."
        } else {
            "Hosted agents and providers cannot use this computer. Hand them to Freebuff: press Hand to Freebuff on an ASK reply, run buffdeck-msg handoff send, or send handoff from the iPhone. You check the text in the Freebuff chat and press Enter."
        };
        let note = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .w_full()
            .flex_none()
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .text_size(px(11.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(note_text),
            );
        col.child(note).into_any_element()
    }

    fn wb_terminal_view(
        &mut self,
        slot_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let Some(run) = self.wb_ui.sessions.get(slot_idx).and_then(|s| s.as_ref()) else {
            return div().into_any_element();
        };
        let slot_meta = self.settings.provider_slots.get(slot_idx).cloned();
        let label = slot_meta
            .as_ref()
            .map(|s| s.label.clone())
            .unwrap_or_else(|| "Provider".into());
        let alias = slot_meta
            .as_ref()
            .map(|s| s.provider.alias())
            .unwrap_or("provider");
        let alive = run.session.alive();
        let snap = run.snapshot.clone();
        let warning = self
            .wb_ui
            .warnings
            .get(slot_idx)
            .and_then(|w| w.clone())
            .unwrap_or_default();
        let hint = self
            .wb_ui
            .hints
            .get(slot_idx)
            .and_then(|h| h.clone())
            .unwrap_or_default();
        let err = self
            .wb_ui
            .errors
            .get(slot_idx)
            .and_then(|e| e.clone())
            .unwrap_or_default();
        let focused = self.wb_ui.focus.is_focused(window);
        let narrow = f32::from(window.viewport_size().width) < 980.0;

        let mut head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .px(px(2.))
            .child(pill(
                format!("{} · {}", label.to_uppercase(), alias),
                if alive { p.lime } else { p.amber },
                0.12,
                if alive { p.lime } else { p.amber },
            ))
            .child(pill(
                if alive { "RUNNING" } else { "ENDED" },
                if alive { p.lime } else { p.rose },
                0.10,
                if alive { p.lime } else { p.rose },
            ))
            .child(div().flex_1())
            .child(
                button_base("wb-hide-term", "BACK TO CHAT", p.muted, false).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.wb_ui.active_slot = None;
                        window.focus(&this.focus_root, cx);
                        this.focused_term = None;
                        cx.notify();
                    },
                )),
            )
            .child(
                button_base("wb-stop-term", "STOP", p.rose, false).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(run) =
                            this.wb_ui.sessions.get_mut(slot_idx).and_then(|s| s.take())
                        {
                            run.session.terminate();
                            this.wb_ui.active_slot = None;
                            this.focused_term = None;
                            this.toast("Provider session stopped.", pal().muted);
                        }
                        cx.notify();
                    },
                )),
            )
            .child(
                button_base("wb-relaunch", "RELAUNCH", p.cyan, false).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.wb_launch_provider(slot_idx, window, cx);
                    },
                )),
            );
        if !alive {
            head = head.child(pill("RELAUNCH TO CONTINUE", p.amber, 0.10, p.amber));
        }

        let mut term = div()
            .id("wb-provider-term")
            .track_focus(&self.wb_ui.focus)
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .p(px(10.))
            .rounded(px(10.))
            .bg(hx(p.term_bg))
            .border_1()
            .border_color(if focused {
                hxa(p.cyan, 0.7)
            } else {
                hx(p.border)
            })
            .flex()
            .flex_col()
            .gap_0()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.wb_ui.focus, cx);
                    this.focused_term = None;
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.wb_terminal_key(ev, window, cx);
            }));
        let max_rows = 34usize;
        for runs in snap.rows.iter().take(max_rows) {
            if runs.is_empty() {
                term = term.child(div().h(px(15.)).flex_none().w_full());
                continue;
            }
            let mut row = div()
                .flex()
                .flex_none()
                .h(px(15.))
                .w_full()
                .items_center()
                .overflow_hidden()
                .font_family(FONT_MONO)
                .text_size(px(11.))
                .line_height(px(15.));
            for run in runs {
                if run.text.is_empty() {
                    continue;
                }
                let mut cell = div()
                    .flex_none()
                    .text_color(hx(run.fg))
                    .whitespace_nowrap()
                    .child(SharedString::from(run.text.as_str()));
                if let Some(bg) = run.bg {
                    cell = cell.bg(hx(bg));
                }
                if run.bold {
                    cell = cell.font_weight(FontWeight::BOLD);
                }
                if run.italic {
                    cell = cell.italic();
                }
                if run.underline {
                    cell = cell.underline();
                }
                if run.dim {
                    cell = cell.opacity(0.72);
                }
                if run.cursor {
                    cell = cell.bg(hx(p.cyan)).text_color(hx(p.bg_deep));
                }
                row = row.child(cell);
            }
            term = term.child(row);
        }

        let mut col = div()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(head);
        if !warning.is_empty() {
            col = col.child(msg_row(one_line(&warning, 220), p.amber));
        }
        if !hint.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.cyan))
                    .whitespace_normal()
                    .child(hint),
            );
        }
        if !err.is_empty() && !alive {
            col = col.child(msg_row(err, p.rose));
        }
        col = col.child(term);
        // Composer: Enter sends to the provider PTY; every keystroke autosaves.
        let text_len = self.input_text("wbprompt").chars().count();
        let mut composer = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .child(div().flex_1().min_w_0().child(self.input_box(
                "wbprompt",
                if narrow {
                    "Prompt this provider…"
                } else {
                    "Prompt this provider… (autosaved · Enter sends)"
                },
                window,
                cx,
            )))
            .child(
                button_base(
                    "wb-send",
                    "SEND",
                    if alive { p.cyan } else { p.muted },
                    alive,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.wb_prompt_submit(window, cx);
                })),
            );
        // Keep the composer on one line at 420 px: the draft badge only shows
        // when there is room (or when a draft is pending, without clipping).
        if !narrow {
            composer = composer.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(if text_len > 0 { p.cyan } else { p.faint }))
                    .child(if text_len > 0 {
                        format!("draft · {}", text_len)
                    } else {
                        "draft saved".to_string()
                    }),
            );
        }
        col = col.child(composer);
        col.into_any_element()
    }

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

/// Map a WORKFLOW step and the WORKFLOW box text to Flowkit CLI arguments.
/// `run_flow` appends `--project <dir> --json`.
fn flow_action_args(step: &str, raw: &str) -> Result<Vec<String>, String> {
    let step = step.trim().to_ascii_lowercase();
    let raw = raw.trim();
    let mut out: Vec<String> = Vec::new();
    match step.as_str() {
        "init" => {
            out.push("init".into());
            out.push("--install".into());
        }
        "grill" | "glossary" | "adr" | "arch" => {
            out.push("prompt".into());
            out.push(step.clone());
            if !raw.is_empty() {
                out.push("--idea".into());
                out.push(raw.to_string());
            }
        }
        "spec" => {
            if raw.is_empty() {
                return Err("Type the spec idea or feature slug in the WORKFLOW box first.".into());
            }
            out.push("prompt".into());
            out.push("spec".into());
            out.push("--idea".into());
            out.push(raw.to_string());
        }
        "tickets" => {
            out.push("prompt".into());
            out.push("tickets".into());
            if !raw.is_empty() {
                out.push("--feature".into());
                out.push(raw.to_string());
            }
        }
        "implement" => {
            out.push("implement".into());
            if !raw.is_empty() {
                out.push(raw.to_string());
            }
        }
        "review" | "retro" => {
            out.push("prompt".into());
            out.push(step.clone());
            if !raw.is_empty() {
                out.push(raw.to_string());
            }
        }
        other => return Err(format!("Unknown workflow step: {}", other)),
    }
    Ok(out)
}

#[cfg(test)]
mod flow_action_tests {
    use super::flow_action_args;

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
