//! WORKBENCH state: project grouping, hover cards, selection, polling and status.

use super::*;

impl AppView {
    pub(super) fn wb_current_path(&self) -> String {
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
    pub(super) fn wb_projects(&mut self) -> Arc<Vec<WbGroup>> {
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
                            let label = if idx == WB_FREECODE_SLOT {
                                "freecode CLI".to_string()
                            } else {
                                self.settings
                                    .provider_slots
                                    .get(idx)
                                    .map(|s| {
                                        if s.label.trim().is_empty() {
                                            s.provider.alias().to_string()
                                        } else {
                                            s.label.clone()
                                        }
                                    })
                                    .unwrap_or_else(|| format!("Provider {}", idx + 1))
                            };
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
    pub(super) fn wb_hover_details(&self, path: &str) -> Option<crate::workbench::ProjectDetails> {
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

    pub(super) fn wb_apply_hover(
        &mut self,
        key: String,
        card: Option<HoverCard>,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn wb_hover_project(&mut self, group: &WbGroup, cx: &mut Context<Self>) {
        let key = crate::workbench::project_hover_key(group);
        let details = self.wb_hover_details(&group.path);
        let card = crate::workbench::project_hover_card(group, details.as_ref());
        self.wb_apply_hover(key, card, cx);
    }

    pub(super) fn wb_hover_session(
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
    pub(super) fn wb_provider_row(&self, idx: usize) -> Option<WbProviderRow> {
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

    /// freecode terminal state for the sidebar row and narrow chip:
    /// (running, showing).
    pub(super) fn wb_freecode_terminal_state(&self) -> (bool, bool) {
        let running = self
            .wb_ui
            .sessions
            .get(WB_FREECODE_SLOT)
            .and_then(|s| s.as_ref())
            .is_some_and(|r| r.session.alive());
        (
            running,
            running && self.wb_ui.active_slot == Some(WB_FREECODE_SLOT),
        )
    }

    /// True when slot `idx` has a row in the wide sidebar PROVIDERS list or a
    /// chip in the narrow modes row.
    pub(super) fn wb_provider_row_visible(&self, idx: usize) -> bool {
        self.wb_provider_row(idx).is_some()
    }

    /// Provider-row hover card: reads the live slot and session state so the
    /// card always matches the row that is on screen.
    pub(super) fn wb_hover_provider(&mut self, idx: usize, cx: &mut Context<Self>) {
        let key = crate::workbench::provider_hover_key(idx);
        let Some(prow) = self.wb_provider_row(idx) else {
            self.wb_hover_leave(&key, cx);
            return;
        };
        let card = crate::workbench::provider_hover_card(idx, &prow.slot, prow.state);
        self.wb_apply_hover(key, card, cx);
    }

    pub(super) fn wb_hover_leave(&mut self, key: &str, cx: &mut Context<Self>) {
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
    pub(super) fn wb_hover_card_el(
        &self,
        card: HoverCard,
        top: f32,
        left: f32,
        right: f32,
    ) -> AnyElement {
        self.wb_hover_card_placed(card, Some(top), left, right)
    }

    /// Bottom-anchored hover card for the narrow modes row: provider chips sit
    /// below the top strip, so a top-anchored card would cover the hovered chip.
    pub(super) fn wb_hover_card_bottom(
        &self,
        card: HoverCard,
        left: f32,
        right: f32,
    ) -> AnyElement {
        self.wb_hover_card_placed(card, None, left, right)
    }

    pub(super) fn wb_hover_card_placed(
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

    pub(super) fn wb_select_project(&mut self, path: String, cx: &mut Context<Self>) {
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

    pub(super) fn wb_launch_context(&self) -> LaunchContext {
        let mut ctx = LaunchContext::from_env();
        ctx.buffdeck_home = crate::config::buffdeck_home();
        ctx.freebuff_ack = self.settings.freebuff_ack;
        ctx
    }

    /// Launch (or focus) one provider slot from WORKBENCH. Freebuff slots are
    pub(super) fn wb_provider_cwd(&self) -> String {
        let active = self.wb_current_path();
        if Path::new(&active).is_dir() {
            active
        } else if Path::new(&self.wb_ui.selected_path).is_dir() {
            self.wb_ui.selected_path.clone()
        } else {
            crate::config::default_cwd()
        }
    }

    /// Refresh provider snapshots from the tick. Returns true when something
    /// changed so the app redraws.
    pub fn wb_poll(&mut self) -> bool {
        let mut changed = self.wb_ui.studio.poll();
        if self.wb_ui.use_pc.poll() {
            changed = true;
        }
        // The hosted helper and the Use-PC panel never stay open together.
        // The hosted opener (`wb_open_hosted`) lives in flow.rs; clear the PC
        // panel here when ASK opens on top of it.
        if self.wb_ui.hosted_open && self.wb_ui.pc_open {
            self.wb_ui.pc_open = false;
            changed = true;
        }
        if self.wb_refresh_handoffs(false) {
            changed = true;
        }
        let now = now_ms();
        // ALL ENGINES card: rebuild the unified project/timeline index at most
        // every 8 s (local engines + cached indexes from paired PCs).
        // Only the classic WORKBENCH shows ALL ENGINES. Build it in the
        // background so opening the app never blocks the UI thread on it.
        if !self.settings.one_ui
            && now.saturating_sub(self.wb_ui.ae_checked_ms) >= super::all_engines::AE_REFRESH_MS
        {
            self.wb_ui.ae_checked_ms = now;
            super::all_engines::spawn_index_refresh(now);
        }
        if let Some(index) = super::all_engines::take_index_result() {
            let same = self
                .wb_ui
                .ae_index
                .as_ref()
                .is_some_and(|old| crate::project_index::same_content(old, &index));
            if !same {
                changed = true;
            }
            self.wb_ui.ae_index = Some(index);
        }
        // CHAT ACTIVITY feed: read the speaker log at most every 2 s.
        if now.saturating_sub(self.wb_ui.activity_checked_ms) >= crate::chat_activity::REFRESH_MS {
            self.wb_ui.activity_checked_ms = now;
            let feed = crate::chat_activity::scan();
            if feed != self.wb_ui.activity {
                self.wb_ui.activity = feed;
                changed = true;
            }
        }
        // CORE-7 uptime strip: rebuild rows from real facts at most every 8 s.
        if now.saturating_sub(self.wb_ui.up_checked_ms) >= super::uptime::UP_REFRESH_MS {
            self.wb_ui.up_checked_ms = now;
            if self.wb_refresh_uptime(now) {
                changed = true;
            }
        }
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

    /// Freebuff CLI readiness for the WORKBENCH center: (slot on, ack on, text).
    pub(super) fn wb_freebuff_status(&self) -> (bool, bool, &'static str) {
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
}
