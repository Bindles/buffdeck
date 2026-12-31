//! Tick phase: NEEDS YOU sources, queue, toasts, state files and answers.
//!
//! The queue is read from real sources every two seconds: open a2a asks,
//! pending remote approvals, blocked autonomy tasks, pending flock inbox asks
//! and blocked rows in flock `jobs/ledger.md` and `jobs/queue.md`. Answers go
//! back through the existing paths (`a2a reply` / `a2a done`,
//! `resolve_remote_request`, `handle_task_reopen` / `handle_task_remove`).
//! Flock asks with a real sender and thread are answered with one normal reply
//! file; blocked flock rows stay read-only. Arrows move, `1`–`9` pick an
//! option, Enter opens a free-text reply, Esc closes it, `r` refreshes now.
//! New items pop one drawn card with the source name, never a native toast.

use super::super::*;
use crate::buffy_ctl;
use crate::folder;
use crate::needs_you::{self, AnswerEffect, NeedKind, NeedSources, TaskStats};
use crate::views_one::OneScreen;

impl AppView {
    /// Project label for source rows: the open project name, else BuffDeck.
    fn needs_project_label(&self) -> String {
        let raw = self.settings.last_cwd.trim();
        if raw.is_empty() {
            return "BuffDeck".to_string();
        }
        folder::directory_of(std::path::Path::new(raw))
            .ok()
            .map(|d| d.name)
            .unwrap_or_else(|| "BuffDeck".to_string())
    }

    /// Read every real source once. No source, no item.
    pub(super) fn needs_sources(&self, now_ms: i64) -> NeedSources {
        let pc = crate::control::remote::factories::this_pc(&self.settings);
        let project = self.needs_project_label();
        let snap = crate::a2a::load();
        let chat_asks = needs_you::chat_asks_from_a2a(&snap, &project, &pc, now_ms);
        let approvals =
            needs_you::approval_asks(&self.control.pending_remote_requests(), &project, &pc);
        let tasks_path = crate::autopilot::tasks_path();
        let (blocked_jobs, stats) = if tasks_path.exists() {
            let tasks = crate::autopilot::list(None, None);
            (
                needs_you::blocked_jobs(&tasks, &pc),
                needs_you::stats_from_tasks(&tasks, now_ms),
            )
        } else {
            (Vec::new(), TaskStats::default())
        };
        let flock_root = crate::workers::flock_dir();
        let flock = needs_you::flock_needs(&flock_root, &pc, now_ms);
        let flock_status = needs_you::read_flock_status(&flock_root);
        NeedSources {
            fleet: crate::fleet_core::needs(now_ms),
            chat_asks,
            approvals,
            blocked_jobs,
            flock,
            stats,
            flock_status,
        }
    }

    /// Write `needs.json` and `stats.json` into the control folder next to
    /// `info.json`.
    pub(super) fn needs_write_files(&mut self, stats: &TaskStats, now_ms: i64) {
        self.sync_decisions(now_ms);
        let dir = buffy_ctl::loop_dir();
        if let Err(e) = needs_you::write_state_files(&dir, &self.needs.items, stats, now_ms) {
            bd_log!(info, "needs", "cannot write need files: {}", e);
        }
    }

    /// Poll sources, toast new items, write state files on change, blink the
    /// window title until read. The first open item stays in the bar.
    pub(super) fn tick_needs_you(
        &mut self,
        now_ms: i64,
        mut dirty: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let scan_due =
            self.needs_last_scan_ms == 0 || now_ms.saturating_sub(self.needs_last_scan_ms) >= 2000;
        if scan_due {
            let first_scan = self.needs_last_scan_ms == 0;
            dirty = self.needs_scan_now(now_ms, first_scan, dirty, cx);
        }
        #[cfg(windows)]
        if let Some(id) = crate::notify::take_needs_click() {
            // A real click opens NEEDS YOU. Only a still-open matching item is
            // selected; a stale click never moves to another job or answers.
            self.settings.one_ui = true;
            self.one.screen = OneScreen::NeedsYou;
            let _ = self.needs.select_by_id(&id);
            dirty = true;
        }
        // The open NEEDS YOU view counts as read; the title stops blinking.
        if self.settings.one_ui && self.one.screen == OneScreen::NeedsYou && self.needs.mark_read()
        {
            dirty = true;
        }
        if self.needs.tick_blink(now_ms) {
            dirty = true;
        }
        dirty
    }

    /// Read every source once now, absorb it, toast new items through the
    /// drawn card window and write state files when the queue changes. The
    /// first scan of a run is silent so a restart never replays old cards.
    pub(super) fn needs_scan_now(
        &mut self,
        now_ms: i64,
        first_scan: bool,
        mut dirty: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        self.needs_last_scan_ms = now_ms;
        let src = self.needs_sources(now_ms);
        self.needs_task_stats = src.stats;
        self.dashboard.status = src.flock_status.clone();
        let toasts = self.needs.absorb(&src);
        if let Some(id) = self.needs_answer_to.clone()
            && !self.needs.items.iter().any(|i| i.id == id)
        {
            self.needs_answer_to = None;
            self.needs_answer_draft.clear();
            dirty = true;
        }
        if !toasts.is_empty() {
            // One drawn card per new item. The title is the source PC and the
            // line reads `AW asks: allow port 22?`. No native toast is used.
            if !first_scan && self.settings.notify_autonomy {
                let notices: Vec<crate::notices::Notice> = toasts
                    .iter()
                    .map(needs_you::NeedsToast::to_drawn_notice)
                    .collect();
                let reduce_motion = self.settings.reduce_motion;
                self.notice_toast.update(cx, |toast, cx| {
                    toast.set_reduce_motion(reduce_motion);
                    toast.push(notices, cx);
                });
                for t in &toasts {
                    bd_log!(info, "needs", "new item toast: {}", t.drawn_text);
                }
            }
            dirty = true;
        }
        let sig = format!(
            "{:?}|{:?}|{:?}|{}",
            self.needs.items,
            src.stats,
            src.flock_status,
            self.needs.answered.len()
        );
        if sig != self.needs_sig {
            self.needs_sig = sig;
            self.needs_write_files(&src.stats, now_ms);
            dirty = true;
        }
        dirty
    }

    /// Answer one waiting item by id (tap button or `ctl answer`). Refuses a
    /// second answer and keeps the item when sending fails.
    pub fn needs_answer_by_id(
        &mut self,
        id: &str,
        choice: &str,
        now_ms: i64,
    ) -> Result<String, String> {
        if let Some(item) = self.needs.items.iter().find(|i| i.id == id)
            && matches!(item.kind, NeedKind::FlockAsk | NeedKind::FlockBlocked)
        {
            if !item.can_answer() {
                return Err(format!(
                    "{} is read-only here: its source gives no reply path",
                    id
                ));
            }
            return self.needs_answer_flock_by_id(id, choice, now_ms);
        }
        let stats = self.needs_task_stats;
        let pc = crate::agent_view::desk_pc(&self.settings.machine_name);
        let outcome = {
            let control = &self.control;
            let app = NeedsSender { control, pc: &pc };
            needs_you::submit_answer(&mut self.needs, id, choice, now_ms, |effect| {
                app.send(effect)
            })
        };
        let (item, effect, msg) = outcome?;
        self.needs_write_files(&stats, now_ms);
        Ok(format!("{} — {} [{}]", item.id, msg, effect.describe()))
    }

    /// Answer one flock ask with text: write one normal reply file in its
    /// thread and drop it from NEEDS YOU. Read-only rows are refused.
    pub fn needs_answer_flock_by_id(
        &mut self,
        id: &str,
        body: &str,
        now_ms: i64,
    ) -> Result<String, String> {
        let stats = self.needs_task_stats;
        let pc = crate::agent_view::desk_pc(&self.settings.machine_name);
        let outcome = {
            let control = &self.control;
            let app = NeedsSender { control, pc: &pc };
            needs_you::submit_flock_answer(&mut self.needs, id, body, now_ms, |effect| {
                app.send(effect)
            })
        };
        let (item, effect, msg) = outcome?;
        self.needs_write_files(&stats, now_ms);
        Ok(format!("{} — {} [{}]", item.id, msg, effect.describe()))
    }

    /// Open the selected item: a free-text row opens the reply composer; an
    /// options row shows a key hint; a read-only row shows a plain note.
    pub fn needs_begin_answer(&mut self) -> bool {
        let Some(item) = self.needs.items.get(self.needs.selected).cloned() else {
            return false;
        };
        if item.takes_text() {
            let thread_note = item
                .flock_thread
                .as_ref()
                .map(|t| format!(" · reply to inbox/{} in ask {}", t.to_seat, t.ask_id))
                .unwrap_or_default();
            self.needs_answer_to = Some(item.id.clone());
            self.needs_answer_draft.clear();
            self.needs.last_result = format!(
                "Type your answer{} · Enter sends · Esc cancels",
                thread_note
            );
            return true;
        }
        if !item.options.is_empty() {
            self.needs.last_result = format!(
                "Press 1–{} or tap an option to answer",
                item.options.len().min(9)
            );
            return true;
        }
        if matches!(item.kind, NeedKind::FlockAsk | NeedKind::FlockBlocked) {
            self.needs.last_result = "Read-only row · no reply path from its source".to_string();
            return true;
        }
        false
    }

    /// One key on the NEEDS YOU view: arrows move, `1`–`9` answer with that
    /// option, Enter opens the selected item, Esc closes it, `r` reads the
    /// live sources now.
    pub fn needs_apply_key(
        &mut self,
        key: &str,
        ctrl: bool,
        alt: bool,
        now_ms: i64,
        cx: &mut Context<Self>,
    ) -> bool {
        match needs_you::key_action(key, ctrl, alt) {
            needs_you::NeedsKey::Pick(n) => {
                let Some(item) = self.needs.items.get(self.needs.selected).cloned() else {
                    return true;
                };
                let Some(option) = item.options.get(n.saturating_sub(1)).cloned() else {
                    self.needs.last_result = if item.takes_text() {
                        "This item takes typed words · press Enter to type".to_string()
                    } else {
                        format!("No option {} on this row", n)
                    };
                    return true;
                };
                match self.needs_answer_by_id(&item.id, &option, now_ms) {
                    Ok(msg) => self.toast(format!("Answered: {}", msg), pal().lime),
                    Err(e) => {
                        self.needs.last_result = format!("Not sent: {}", e);
                        self.toast(format!("Not sent: {}", e), pal().amber);
                    }
                }
                true
            }
            needs_you::NeedsKey::Open => self.needs_begin_answer(),
            needs_you::NeedsKey::Close => {
                self.needs_answer_to = None;
                self.needs_answer_draft.clear();
                self.needs.chosen = None;
                self.needs.last_result = "Closed · item stays in the list".to_string();
                true
            }
            needs_you::NeedsKey::Refresh => {
                let first_scan = self.needs_last_scan_ms == 0;
                let dirty = self.needs_scan_now(now_ms, first_scan, true, cx);
                self.needs.mark_read();
                if dirty {
                    cx.notify();
                }
                true
            }
            needs_you::NeedsKey::Answer => self.needs_begin_answer(),
            needs_you::NeedsKey::Prev => {
                self.needs.step(false);
                true
            }
            needs_you::NeedsKey::Next => {
                self.needs.step(true);
                true
            }
            needs_you::NeedsKey::None => false,
        }
    }
}

/// Small adapter so the pure `submit_answer` can call the app sender while
/// the queue state is borrowed mutably.
struct NeedsSender<'a> {
    control: &'a crate::control::Control,
    pc: &'a str,
}

impl NeedsSender<'_> {
    fn send(&self, effect: &AnswerEffect) -> Result<String, String> {
        match effect {
            AnswerEffect::Fleet { id, reply } => crate::fleet_core::answer(id, reply),
            AnswerEffect::Chat { message_id, option } => {
                let snap = crate::a2a::load();
                let Some(hub) = snap.hub.clone() else {
                    return Err("a2a hub not found; open the mailbox first".to_string());
                };
                if snap.agent.trim().is_empty() {
                    return Err("a2a agent name is unknown; run a2a join <name>".to_string());
                }
                if option.eq_ignore_ascii_case("Done") {
                    crate::a2a::receipt(&hub, &snap.agent, message_id, true, "Done from NEEDS YOU")
                } else {
                    crate::a2a::reply(&hub, &snap.agent, message_id, "normal", "On it.")
                }
            }
            AnswerEffect::Approval {
                request_id,
                approve,
            } => {
                let res = self.control.resolve_remote_request(request_id, *approve);
                if res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                    Ok(if *approve {
                        format!("Approved request {}.", request_id)
                    } else {
                        format!("Denied request {}.", request_id)
                    })
                } else {
                    Err(res
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or("the request is no longer pending")
                        .to_string())
                }
            }
            AnswerEffect::JobRetry { task_id } => {
                let res = self.control.handle_task_reopen(task_id);
                if res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                    Ok(format!("Reopened job {}.", task_id))
                } else {
                    Err(res
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or("the job is no longer blocked")
                        .to_string())
                }
            }
            AnswerEffect::JobRemove { task_id } => {
                let res = self.control.handle_task_remove(task_id);
                if res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                    Ok(format!("Removed job {}.", task_id))
                } else {
                    Err(res
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or("the job is no longer blocked")
                        .to_string())
                }
            }
            AnswerEffect::FlockReply {
                row_id,
                ask_id,
                from_seat,
                to_seat,
                subject,
                body,
            } => {
                let thread = needs_you::FlockAskThread {
                    ask_id: ask_id.clone(),
                    from_seat: from_seat.clone(),
                    to_seat: to_seat.clone(),
                    subject: subject.clone(),
                };
                needs_you::write_flock_answer(
                    &crate::workers::flock_dir(),
                    self.pc,
                    row_id,
                    to_seat,
                    &thread,
                    body,
                )
                .map(|p| p.display().to_string())
            }
        }
    }
}
