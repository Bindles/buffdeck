//! WORKBENCH: the default multi-provider desk. A compact grouped project
//! sidebar, a Chat/Code switch, and the 8 provider slots. Chat view reuses the
//! familiar DECK, Code view reuses the CODE workspace; non-Freebuff providers
//! open in a fast built-in provider terminal. Provider notes travel over the
//! zero-token agent mesh (`buffdeck-msg mesh`), never by waking Freebuff.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::app::{AppView, Nav};
use crate::providers::{
    self, LaunchContext, LaunchDecision, LaunchKind, ProviderId, ProviderSlot, SlotRole,
};
use crate::pty_session::{PtySession, ScreenSnapshot};
use crate::theme::{hx, hxa, pal};
use crate::util::{now_ms, one_line};
use crate::views_common::page_header;
use crate::views_settings::msg_row;
use crate::widgets::*;
use crate::workbench::{WbGroup, WbView, group_projects, provider_rows};

const WB_SIDEBAR_W: f32 = 212.0;
const WB_ROWS: u16 = 34;
const WB_COLS: u16 = 112;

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
    pub view: WbView,
    pub sessions: Vec<Option<WbSession>>,
    pub active_slot: Option<usize>,
    pub errors: Vec<Option<String>>,
    pub warnings: Vec<Option<String>>,
    pub focus: FocusHandle,
    pub selected_path: String,
    pub projects_loaded_ms: i64,
    pub project_cache: Vec<WbGroup>,
    /// Project paths whose session lists are collapsed in the sidebar.
    pub collapsed: Vec<String>,
    /// Last time a worker job was typed into each provider slot.
    pub worker_last_sent: [i64; providers::MAX_SLOTS],
    /// Pending worker queue count shown in the PROVIDERS header.
    pub worker_pending: usize,
    /// Last time the worker queue file was checked (throttles disk reads).
    pub workers_checked_ms: i64,
}

impl WorkbenchUi {
    pub fn new(focus: FocusHandle) -> Self {
        Self {
            view: WbView::Chat,
            sessions: (0..providers::MAX_SLOTS).map(|_| None).collect(),
            active_slot: None,
            errors: (0..providers::MAX_SLOTS).map(|_| None).collect(),
            warnings: (0..providers::MAX_SLOTS).map(|_| None).collect(),
            focus,
            selected_path: String::new(),
            projects_loaded_ms: 0,
            project_cache: Vec::new(),
            collapsed: Vec::new(),
            worker_last_sent: [0; providers::MAX_SLOTS],
            worker_pending: 0,
            workers_checked_ms: 0,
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

impl AppView {
    fn wb_current_path(&self) -> String {
        if let Some(tab) = self.active_tab
            && let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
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
    fn wb_projects(&mut self) -> Vec<WbGroup> {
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
                if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref()) {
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
            let entries: Vec<(String, String, Vec<(String, bool)>)> = paths
                .into_iter()
                .map(|(name, path)| {
                    let mut items: Vec<(String, bool)> = Vec::new();
                    for t in 0..crate::config::MAX_CHAT_TABS {
                        if let Some(live) = self.live.get(t).and_then(|l| l.as_ref())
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
            self.wb_ui.project_cache = group_projects(&entries, 24);
        }
        self.wb_ui.project_cache.clone()
    }

    fn wb_select_project(&mut self, path: String, cx: &mut Context<Self>) {
        if path.trim().is_empty() {
            return;
        }
        self.wb_ui.selected_path = path.clone();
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
        if let Some(run) = self.wb_ui.sessions.get(slot_idx).and_then(|s| s.as_ref()) {
            if run.session.alive() {
                return Ok(if slot.label.trim().is_empty() {
                    slot.provider.alias().to_string()
                } else {
                    slot.label.clone()
                });
            }
        }
        let cwd = self.wb_provider_cwd();
        let ctx = self.wb_launch_context();
        self.wb_spawn_provider_pty(slot_idx, &slot, &cwd, &ctx)
            .map(|(label, _)| label)
            .map_err(|(e, _)| e)
    }

    /// Deliver queued non-Freebuff worker jobs into provider PTYs. Jobs stay
    /// pending while a provider starts (1.5 s grace) or while that slot is in
    /// its 1.8 s pacing window, so quick bursts do not collide in one TUI.
    /// Freebuff is refused before anything is launched or typed. A job is
    /// marked `sending` before typing, so a failed queue write can never
    /// deliver the same prompt twice.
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
        let mut launched_this_tick = false;
        for job in jobs {
            let slot_idx = match crate::worker_queue::resolve_target(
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
            let label = if slot.label.trim().is_empty() {
                slot.provider.alias().to_string()
            } else {
                slot.label.clone()
            };
            let alive = self
                .wb_ui
                .sessions
                .get(slot_idx)
                .and_then(|s| s.as_ref())
                .is_some_and(|r| r.session.alive());
            if !alive {
                if launched_this_tick {
                    continue;
                }
                match self.wb_auto_start_provider(slot_idx) {
                    Ok(label) => {
                        launched_this_tick = true;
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
            let session = run.session.clone();
            let age = now.saturating_sub(run.started_at_ms);
            let bytes = session.bytes_since();
            if age < 1_500 || (bytes == 0 && age < 6_000) {
                // Wait for the TUI to draw its prompt before typing.
                continue;
            }
            if now.saturating_sub(self.wb_ui.worker_last_sent[slot_idx]) < 1_800 {
                // Pace bursts into the same terminal.
                continue;
            }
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
        let mut changed = false;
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

    fn wb_sidebar_provider(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.wb_launch_provider(idx, window, cx);
    }

    fn wb_project_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let groups = self.wb_projects();
        let query = self.input_text("wbsearch").trim().to_string();
        let searching = !query.is_empty();
        let visible: Vec<WbGroup> = groups
            .iter()
            .filter(|g| g.matches(&query))
            .cloned()
            .collect();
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
                .child(mini_btn("wb-new-chat", "CHAT").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.run_action("new-chat", window, cx);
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

        col = col
            .child(div().w_full().h(px(1.)).bg(hx(p.border)).my(px(1.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(section_label("PROVIDERS", p.muted))
                    .child(div().flex_1())
                    .child(pill(
                        format!("{}", self.wb_ui.running_count()),
                        if self.wb_ui.running_count() > 0 {
                            p.lime
                        } else {
                            p.muted
                        },
                        0.12,
                        if self.wb_ui.running_count() > 0 {
                            p.lime
                        } else {
                            p.muted
                        },
                    ))
                    .when(self.wb_ui.worker_pending > 0, |el| {
                        el.child(pill(
                            format!("{} jobs", self.wb_ui.worker_pending),
                            p.cyan,
                            0.12,
                            p.cyan,
                        ))
                    }),
            );
        let rows = provider_rows(&self.settings.provider_slots, self.wb_ui.active_slot);
        for row in rows {
            let idx = row.index;
            let slot_on = self
                .settings
                .provider_slots
                .get(idx)
                .map(|s| s.enabled)
                .unwrap_or(false);
            let running = self
                .wb_ui
                .sessions
                .get(idx)
                .and_then(|s| s.as_ref())
                .is_some_and(|r| r.session.alive());
            let is_active = self.wb_ui.active_slot == Some(idx) && running;
            let color = if running {
                p.lime
            } else if slot_on {
                p.cyan
            } else {
                p.faint
            };
            let role = match row.role {
                SlotRole::Heavy => "H",
                SlotRole::Support => "S",
                SlotRole::Monitor => "M",
            };
            let state = if running {
                "running".to_string()
            } else if row.provider == ProviderId::FreebuffDesktop {
                if slot_on {
                    "monitor".into()
                } else {
                    "off".into()
                }
            } else if !slot_on {
                "off".into()
            } else if row.provider == ProviderId::FreebuffCli {
                if self.settings.freebuff_ack {
                    "start".into()
                } else {
                    "ack".into()
                }
            } else {
                "launch".into()
            };
            let label = one_line(&row.label, 14);
            let enabled_bg = is_active || running;
            let mut pbtn = div()
                .id(format!("wb-provider-{}", idx))
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .h(px(25.))
                .px(px(7.))
                .rounded(px(7.))
                .cursor_pointer()
                .when(enabled_bg, |el| {
                    el.bg(hxa(p.lime, 0.10))
                        .border_1()
                        .border_color(hxa(p.lime, 0.38))
                })
                .when(!enabled_bg, |el| el.hover(|s| s.bg(hxa(p.text, 0.05))))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.wb_sidebar_provider(idx, window, cx);
                }))
                .child(dot(color, running))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(if row.active || running {
                            p.text
                        } else {
                            p.text_soft
                        }))
                        .overflow_hidden()
                        .child(format!("{} {}", role, label)),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(8.))
                        .text_color(hx(if running { p.lime } else { p.faint }))
                        .child(state),
                );
            if let Some(err) = self
                .wb_ui
                .errors
                .get(idx)
                .and_then(|e| e.as_ref())
                .filter(|_| !running)
            {
                let _ = err;
                pbtn = pbtn.border_1().border_color(hxa(p.rose, 0.5));
            }
            col = col.child(pbtn);
        }
        col = col.child(
            div()
                .id("wb-open-config")
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .h(px(24.))
                .rounded(px(7.))
                .cursor_pointer()
                .border_1()
                .border_color(hx(p.border))
                .hover(|s| s.bg(hx(p.panel_hi)))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.nav = Nav::Settings;
                    window.focus(&this.focus_root, cx);
                    this.focused_term = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.muted))
                        .child("CONFIG · PROVIDERS & FAIR USE"),
                ),
        );
        col.into_any_element()
    }

    /// Compact project picker for narrow windows (<980 px), where the full
    /// sidebar is hidden. Keeps search, Map, and project switching reachable
    /// at 420 px without stealing much height from the terminal.
    fn wb_narrow_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let groups = self.wb_projects();
        let query = self.input_text("wbsearch").trim().to_string();
        let visible: Vec<WbGroup> = groups
            .iter()
            .filter(|g| g.matches(&query))
            .cloned()
            .collect();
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

    fn wb_provider_strip(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let mut row = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_none()
            .flex_wrap();
        for (i, slot) in self
            .settings
            .provider_slots
            .iter()
            .enumerate()
            .take(providers::MAX_SLOTS)
        {
            if slot.provider == ProviderId::Reserved {
                continue;
            }
            let running = self
                .wb_ui
                .sessions
                .get(i)
                .and_then(|s| s.as_ref())
                .is_some_and(|r| r.session.alive());
            let on = slot.enabled;
            let color = if running {
                p.lime
            } else if on {
                p.cyan
            } else {
                p.faint
            };
            let label = slot.provider.alias();
            row = row.child(
                div()
                    .id(format!("wb-strip-{}", i))
                    .h(px(24.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .border_1()
                    .border_color(hxa(color, 0.35))
                    .when(self.wb_ui.active_slot == Some(i) && running, |el| {
                        el.bg(hxa(p.lime, 0.14))
                    })
                    .hover(|s| s.bg(hxa(p.cyan, 0.10)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.wb_launch_provider(i, window, cx);
                    }))
                    .child(dot(color, running))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.5))
                            .text_color(hx(if on { p.text_soft } else { p.faint }))
                            .child(label),
                    ),
            );
        }
        row.into_any_element()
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
        let summary = crate::workbench::ready_summary(&self.settings.provider_slots);
        let header = page_header(
            "WORKBENCH",
            &format!(
                "{} · agent notes: buffdeck-msg mesh",
                one_line(&summary, 72)
            ),
            p.cyan,
            Some(header_right),
        );

        let main: AnyElement = if view == WbView::Code {
            self.render_code(window, cx)
        } else if let Some(slot) = self.wb_ui.active_slot {
            if self
                .wb_ui
                .sessions
                .get(slot)
                .and_then(|s| s.as_ref())
                .is_some()
            {
                self.wb_terminal_view(slot, window, cx)
            } else {
                self.render_deck(window, cx)
            }
        } else {
            self.render_deck(window, cx)
        };

        let mut body = div().flex().flex_1().min_h_0().w_full().gap_2();
        if !narrow {
            body = body.child(self.wb_project_sidebar(window, cx));
        }
        let mut main_col = div()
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
            main_col = main_col.child(self.wb_provider_strip(cx));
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
