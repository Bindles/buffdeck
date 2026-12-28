//! Tick phase: NEEDS YOU sources, queue, toasts, state files and answers.
//!
//! The queue is read from real sources every second: open a2a asks, pending
//! remote approvals and blocked autonomy tasks. Answers go back through the
//! existing paths (`a2a reply` / `a2a done`, `resolve_remote_request`,
//! `handle_task_reopen` / `handle_task_remove`).

use super::super::*;
use crate::buffy_ctl;
use crate::folder;
use crate::needs_you::{self, AnswerEffect, NeedSources, TaskStats};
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
        NeedSources {
            fleet: crate::fleet_core::needs(now_ms),
            chat_asks,
            approvals,
            blocked_jobs,
            stats,
        }
    }

    /// Write `needs.json` and `stats.json` into the control folder next to
    /// `info.json`.
    pub(super) fn needs_write_files(&mut self, stats: &TaskStats, now_ms: i64) {
        let dir = buffy_ctl::loop_dir();
        if let Err(e) = needs_you::write_state_files(&dir, &self.needs.items, stats, now_ms) {
            bd_log!(info, "needs", "cannot write need files: {}", e);
        }
    }

    /// Poll sources, toast new items, write state files on change, blink the
    /// window title until read. The first open item stays in the bar.
    pub(super) fn tick_needs_you(&mut self, now_ms: i64, mut dirty: bool) -> bool {
        let scan_due =
            self.needs_last_scan_ms == 0 || now_ms.saturating_sub(self.needs_last_scan_ms) >= 1000;
        if scan_due {
            self.needs_last_scan_ms = now_ms;
            let src = self.needs_sources(now_ms);
            self.needs_task_stats = src.stats;
            let toasts = self.needs.absorb(&src);
            if let Some(first) = toasts.first() {
                if !self.window_active && self.settings.notify_autonomy {
                    let count = self.needs.items.len();
                    crate::notify::notify_needs(
                        &first.item_id,
                        &format!("BuffDeck · {count} waiting"),
                        &first.text(),
                    );
                }
                dirty = true;
            }
            let sig = format!("{:?}|{:?}", self.needs.items, src.stats);
            if sig != self.needs_sig {
                self.needs_sig = sig;
                self.needs_write_files(&src.stats, now_ms);
                dirty = true;
            }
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

    /// Answer one waiting item by id (view click, Enter, or `ctl answer`).
    /// Refuses a second answer and keeps the item when sending fails.
    pub fn needs_answer_by_id(
        &mut self,
        id: &str,
        choice: &str,
        now_ms: i64,
    ) -> Result<String, String> {
        let stats = self.needs_task_stats;
        let outcome = {
            let control = &self.control;
            let app = NeedsSender { control };
            needs_you::submit_answer(&mut self.needs, id, choice, now_ms, |effect| {
                app.send(effect)
            })
        };
        let (item, effect, msg) = outcome?;
        self.needs_write_files(&stats, now_ms);
        Ok(format!("{} — {} [{}]", item.id, msg, effect.describe()))
    }

    /// Enter: confirm the picked option on the selected item.
    pub fn needs_confirm_selected(&mut self, now_ms: i64) -> Result<Option<String>, String> {
        let picked = match self.needs.confirm_selected(now_ms) {
            Ok(v) => v,
            Err(e) => {
                self.needs.last_result = e.clone();
                return Err(e);
            }
        };
        let Some((item, effect)) = picked else {
            return Ok(None);
        };
        let stats = self.needs_task_stats;
        let sent = {
            let sender = NeedsSender {
                control: &self.control,
            };
            sender.send(&effect)
        };
        match sent {
            Ok(msg) => {
                self.needs.last_result = format!("Sent {}: {}", item.id, msg);
                self.needs_write_files(&stats, now_ms);
                Ok(Some(format!(
                    "{} — {} [{}]",
                    item.id,
                    msg,
                    effect.describe()
                )))
            }
            Err(e) => {
                self.needs.restore(item);
                self.needs.last_result = format!("Not sent: {}", e);
                Err(e)
            }
        }
    }

    /// Esc: dismiss the selected item for this session (no answer sent).
    pub fn needs_dismiss_selected(&mut self, now_ms: i64) {
        if self.needs.dismiss_selected().is_some() {
            let stats = self.needs_task_stats;
            self.needs_write_files(&stats, now_ms);
        }
    }

    /// One key on the NEEDS YOU view. Returns true when the key was used.
    pub fn needs_apply_key(&mut self, key: &str, ctrl: bool, alt: bool, now_ms: i64) -> bool {
        match needs_you::key_action(key, ctrl, alt) {
            needs_you::NeedsKey::Pick(n) => self.needs.pick(n),
            needs_you::NeedsKey::Confirm => {
                let _ = self.needs_confirm_selected(now_ms);
                true
            }
            needs_you::NeedsKey::Dismiss => {
                self.needs_dismiss_selected(now_ms);
                true
            }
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
        }
    }
}
