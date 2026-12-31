//! WORKBENCH provider PTYs: spawning, auto-start, worker queue delivery, launching and prompts.

use super::*;

/// Freecode CLI startup wait (CORE-9): the npm bootstrap and engine boot take
/// several seconds before the TUI draws its prompt, and bytes typed before the
/// TUI is ready can be dropped. Wait for 1.5 s of quiet output after at least
/// 4 s, with a hard cap so a slow or chatty start still gets the text.
const FREECODE_MIN_AGE_MS: i64 = 4_000;
const FREECODE_QUIET_MS: i64 = 1_500;
const FREECODE_MAX_WAIT_MS: i64 = 15_000;

/// True when the freecode TUI has most likely drawn its prompt: past the
/// hard cap, or past the minimum age with no output for the quiet window.
pub(super) fn freecode_prompt_ready(age: i64, last_output_ms: i64, now: i64) -> bool {
    age >= FREECODE_MAX_WAIT_MS
        || (age >= FREECODE_MIN_AGE_MS && now.saturating_sub(last_output_ms) >= FREECODE_QUIET_MS)
}

impl AppView {
    /// Start one non-Freebuff provider PTY and store its session. Shared by
    /// the sidebar launch button and the automatic worker queue launcher.
    pub(super) fn wb_spawn_provider_pty(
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
    pub(super) fn wb_auto_start_provider(&mut self, slot_idx: usize) -> Result<String, String> {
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

    /// Start the official freecode interactive CLI PTY (CORE-9) in the
    /// WORKBENCH terminal slot. Uses the real freecode account and data (same
    /// as freecode Desktop); no wrapper, no API, no isolated config.
    pub(super) fn wb_spawn_freecode_pty(&mut self) -> Result<String, (String, bool)> {
        if let Some(run) = self
            .wb_ui
            .sessions
            .get(WB_FREECODE_SLOT)
            .and_then(|s| s.as_ref())
            && run.session.alive()
        {
            return Ok("freecode CLI".into());
        }
        let cwd = self.wb_provider_cwd();
        match crate::freecode::launch_spec(&cwd) {
            Ok(spec) => match PtySession::spawn_program(
                &spec.program,
                &spec.args,
                &spec.env,
                &spec.cwd,
                WB_ROWS,
                WB_COLS,
            ) {
                Ok(session) => {
                    self.wb_ui.sessions[WB_FREECODE_SLOT] = Some(WbSession {
                        session,
                        snapshot: Arc::new(ScreenSnapshot::default()),
                        last_bytes: u64::MAX,
                        was_alive: true,
                        cwd: spec.cwd.clone(),
                        started_at_ms: now_ms(),
                    });
                    self.wb_ui.errors[WB_FREECODE_SLOT] = None;
                    self.wb_ui.warnings[WB_FREECODE_SLOT] = Some(spec.warning);
                    self.wb_ui.hints[WB_FREECODE_SLOT] = None;
                    self.wb_ui.projects_loaded_ms = 0;
                    crate::log::log_line(
                        crate::log::Level::Info,
                        "workbench",
                        &format!("freecode CLI started in {}", one_line(&spec.cwd, 120)),
                    );
                    Ok("freecode CLI".into())
                }
                Err(e) => {
                    crate::log::log_line(
                        crate::log::Level::Error,
                        "workbench",
                        &format!("freecode CLI launch failed: {}", one_line(&e, 160)),
                    );
                    self.wb_ui.errors[WB_FREECODE_SLOT] = Some(e.clone());
                    Err((e, false))
                }
            },
            Err(e) => {
                crate::log::log_line(
                    crate::log::Level::Error,
                    "workbench",
                    &format!("freecode CLI not started: {}", one_line(&e, 160)),
                );
                self.wb_ui.errors[WB_FREECODE_SLOT] = Some(e.clone());
                Err((e, true))
            }
        }
    }

    /// Auto-launch the freecode CLI for a queued worker job or a handoff.
    fn wb_auto_start_freecode(&mut self) -> Result<String, String> {
        self.wb_spawn_freecode_pty().map_err(|(e, _)| e)
    }

    /// Open or focus the freecode interactive CLI terminal tab (WORKBENCH).
    pub fn wb_launch_freecode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let alive = self
            .wb_ui
            .sessions
            .get(WB_FREECODE_SLOT)
            .and_then(|s| s.as_ref())
            .is_some_and(|r| r.session.alive());
        if !alive {
            let cwd = self.wb_provider_cwd();
            match self.wb_spawn_freecode_pty() {
                Ok(_) => {
                    if self.wb_ui.view == WbView::Code {
                        self.wb_ui.view = WbView::Chat;
                    }
                    self.toast(
                        format!(
                            "freecode CLI launched in {}. Real freecode account; worker jobs can target freecode.",
                            one_line(&cwd, 44)
                        ),
                        pal().lime,
                    );
                }
                Err((e, amber)) => {
                    self.toast(e, if amber { pal().amber } else { pal().rose });
                    cx.notify();
                    return;
                }
            }
        }
        self.wb_ui.active_slot = Some(WB_FREECODE_SLOT);
        self.wb_ui.hosted_open = false;
        self.wb_ui.pc_open = false;
        window.focus(&self.wb_ui.focus, cx);
        self.focused_term = None;
        cx.notify();
    }

    /// Type a pending handoff into the freecode terminal composer (no Enter)
    /// once the freecode TUI has drawn its prompt. The human checks the text
    /// and presses Enter. Returns true when state changed.
    fn deliver_freecode_handoff(&mut self, now: i64) -> bool {
        let Some(pending) = self.wb_ui.handoff_typein.clone() else {
            return false;
        };
        let live = self
            .wb_ui
            .sessions
            .get(WB_FREECODE_SLOT)
            .and_then(|s| s.as_ref())
            .filter(|r| r.session.alive())
            .map(|r| (r.started_at_ms, r.session.clone()));
        let Some((started_at_ms, session)) = live else {
            self.wb_ui.handoff_typein = None;
            self.toast(
                format!(
                    "freecode terminal is not running; handoff {} stays waiting.",
                    pending.id
                ),
                pal().amber,
            );
            return true;
        };
        let age = now.saturating_sub(started_at_ms);
        let quiet_from = session
            .last_output_ms
            .load(std::sync::atomic::Ordering::Relaxed)
            .max(started_at_ms);
        if !freecode_prompt_ready(age, quiet_from, now) {
            // Wait for the freecode TUI to draw its prompt before typing.
            return false;
        }
        // Type the text only: the human checks it in the freecode terminal and
        // presses Enter to send.
        session.send_text(&pending.text);
        self.wb_ui.handoff_typein = None;
        if !session.alive() {
            self.toast(
                format!(
                    "freecode terminal closed before handoff {} could be typed; it stays waiting.",
                    pending.id
                ),
                pal().amber,
            );
            self.wb_refresh_handoffs(true);
            return true;
        }
        match crate::handoff::mark_loaded_in(&pending.id, "freecode", None, now) {
            Ok(true) => {
                self.wb_refresh_handoffs(true);
                self.toast(
                    format!(
                        "Handoff {} is in the freecode terminal. Check it, then press Enter to send.",
                        pending.id
                    ),
                    pal().lime,
                );
            }
            Ok(false) => {
                self.wb_refresh_handoffs(true);
            }
            Err(e) => {
                self.wb_refresh_handoffs(true);
                self.toast(
                    format!(
                        "Handoff {} was typed into freecode, but saving its status failed: {}",
                        pending.id, e
                    ),
                    pal().amber,
                );
            }
        }
        true
    }

    /// Deliver queued worker jobs into provider PTYs and the freecode CLI
    /// terminal tab (CORE-9). Jobs for different slots deliver in parallel in
    /// the same tick, while each slot keeps its own 1.5 s startup grace and
    /// 1.8 s pacing so bursts never collide in one TUI. `freecode` resolves to
    /// [`WB_FREECODE_SLOT`] and starts the official interactive freecode CLI.
    /// Freebuff is refused before anything is launched or typed. A job is
    /// marked `sending` before typing, so a failed queue write can never
    /// deliver the same prompt twice.
    pub fn deliver_worker_jobs(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        // Pending handoff type-in for the freecode terminal (CORE-9): type it
        // without Enter once the freecode TUI has drawn its prompt.
        let mut changed = false;
        if self.wb_ui.handoff_typein.is_some() && self.deliver_freecode_handoff(now) {
            changed = true;
        }
        // Throttle queue-file reads when there is nothing pending.
        if now.saturating_sub(self.wb_ui.workers_checked_ms) < 2000 && self.wb_ui.worker_pending == 0
        {
            return changed;
        }
        self.wb_ui.workers_checked_ms = now;
        let jobs = crate::worker_queue::pending();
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
        let mut launched = [false; WB_TERM_SLOTS];
        let mut ready = [false; WB_TERM_SLOTS];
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
            // `freecode` resolves to the freecode terminal slot (outside the 8
            // provider slots); it needs no slot toggle or Freebuff checks.
            let freecode = slot_idx == WB_FREECODE_SLOT;
            if !freecode {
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
                let started = if freecode {
                    self.wb_auto_start_freecode()
                } else {
                    self.wb_auto_start_provider(slot_idx)
                };
                match started {
                    Ok(label) => {
                        launched[slot_idx] = true;
                        self.wb_ui.active_slot = Some(slot_idx);
                        if freecode {
                            self.wb_ui.hosted_open = false;
                            self.wb_ui.pc_open = false;
                        }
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
            if freecode {
                let quiet_from = run
                    .session
                    .last_output_ms
                    .load(std::sync::atomic::Ordering::Relaxed)
                    .max(run.started_at_ms);
                if !freecode_prompt_ready(age, quiet_from, now) {
                    // The real freecode CLI needs several seconds to boot its
                    // engine and draw the prompt; bytes sent too early can be
                    // dropped, so wait for quiet output after the minimum age.
                    continue;
                }
            } else if age < 1_500 || (bytes == 0 && age < 6_000) {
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
            &|slot| slot < WB_TERM_SLOTS && ready[slot],
        );
        for (slot_idx, job) in plan {
            let label = match self.settings.provider_slots.get(slot_idx) {
                None if slot_idx == WB_FREECODE_SLOT => "freecode CLI".to_string(),
                None => continue,
                Some(slot) if slot.label.trim().is_empty() => slot.provider.alias().to_string(),
                Some(slot) => slot.label.clone(),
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
}
