use super::*;
use crate::config::{self, MAX_PROFILES};
use crate::log::bd_log;
use crate::peers;
use crate::util::now_ms;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

impl Control {
    /// `POST /ctl/task-add`: add one pending task to the autopilot task list.
    #[cfg(test)]
    pub fn handle_task_add(
        &self,
        title: &str,
        detail: &str,
        project: &str,
        from_slot: Option<usize>,
    ) -> Value {
        self.handle_task_add_priority(title, detail, project, from_slot, "normal")
    }

    /// `POST /ctl/task-add` with a priority (`high`, `normal` or `low`).
    #[cfg(test)]
    pub fn handle_task_add_priority(
        &self,
        title: &str,
        detail: &str,
        project: &str,
        from_slot: Option<usize>,
        priority: &str,
    ) -> Value {
        self.handle_task_add_full(
            title, detail, project, from_slot, priority, "", "", "", "", "", "",
        )
    }

    /// `POST /ctl/task-add` with build loop and dependency fields.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_task_add_full(
        &self,
        title: &str,
        detail: &str,
        project: &str,
        from_slot: Option<usize>,
        priority: &str,
        build_id: &str,
        stage: &str,
        folder: &str,
        verify: &str,
        after: &str,
        source: &str,
    ) -> Value {
        let label = self.local_actor_label(from_slot);
        let title = redact_secrets(title);
        let detail = redact_secrets(detail);
        let project = redact_secrets(project);
        let mut folder = redact_secrets(folder.trim()).to_string();
        let source = redact_secrets(source.trim());
        let build_id = build_id.trim();
        // PLAN mode blocks BuffDeck build task writes and verify commands.
        if (!build_id.is_empty() || !verify.trim().is_empty())
            && let Err(e) = self.plan_gate()
        {
            return err_json(&e);
        }
        if !build_id.is_empty() {
            if let Err(e) = build_task_gate(build_id) {
                return err_json(&e);
            }
            let Some(build) = crate::build::get(build_id) else {
                return err_json("build not found");
            };
            if folder.is_empty() {
                folder = build.folder.clone();
            } else {
                let Ok(root) = std::fs::canonicalize(&build.folder) else {
                    return err_json("build folder is missing");
                };
                let root = crate::platform::strip_win_prefix(root);
                let Ok(dir) = std::fs::canonicalize(&folder) else {
                    return err_json(&format!("task folder not found: {}", folder));
                };
                let dir = crate::platform::strip_win_prefix(dir);
                if !dir.starts_with(&root) {
                    return err_json("task folder must be inside the build folder");
                }
                folder = dir.to_string_lossy().to_string();
            }
        }
        let mut depends_on: Vec<String> = Vec::new();
        for dep in after.split(',') {
            let d = dep.trim();
            if !d.is_empty() && !depends_on.iter().any(|x| x == d) {
                depends_on.push(d.chars().take(64).collect());
            }
        }
        let verify: String = verify
            .trim()
            .chars()
            .take(crate::autopilot::MAX_VERIFY_CMD_CHARS)
            .collect();
        if let Some(why) = crate::build::verify_block_reason(&verify) {
            return err_json(&format!("verify command is not allowed: {}", why));
        }
        let spec = crate::autopilot::NewTask {
            title,
            detail,
            project,
            from: label,
            priority: priority.to_string(),
            build_id: build_id.to_string(),
            stage: stage.to_string(),
            folder,
            verify,
            depends_on,
            source,
        };
        match crate::autopilot::add_full(&spec, now_ms()) {
            Ok(task) => {
                let build_bit = if task.build_id.is_empty() {
                    String::new()
                } else {
                    format!("build {}/{}", task.build_id, task.stage)
                };
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} added", task.id),
                        &task.priority,
                        &task.title,
                        &task.project,
                        &build_bit,
                    ]),
                );
                json!({"ok": true, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// Worker candidates for task routing: one row per account slot with
    /// (slot, logged_in, busy, tokens_today). The enabled brain account is
    /// skipped so the lead never takes a worker task, and the real token use
    /// today decides ties (lowest first).
    fn worker_candidates(&self, accounts: &[RouteAccount]) -> Vec<(usize, bool, bool, u64)> {
        let bs = self.brain_status();
        let brain_on = bs.get("enabled").and_then(|b| b.as_bool()).unwrap_or(false);
        let brain_slot = bs
            .get("account")
            .and_then(|n| n.as_u64())
            .map(|n| n as usize);
        let mut cands: Vec<(usize, bool, bool, u64)> = Vec::with_capacity(MAX_PROFILES);
        for s in 0..MAX_PROFILES {
            if brain_on && brain_slot == Some(s) {
                continue;
            }
            let row = accounts.iter().find(|a| a.slot == s);
            let logged_in = row.map(|a| a.logged_in).unwrap_or(false);
            let busy = row.map(|a| a.working).unwrap_or(false)
                || self.has_auto_pending(s)
                || self.quota_paused(s, now_ms());
            let tokens = row.map(|a| a.tokens_today).unwrap_or(0);
            cands.push((s, logged_in, busy, tokens));
        }
        cands
    }

    /// Refuse a task close from a different worker account than the owner.
    /// The brain (when enabled) and callers without a slot may close any task.
    fn task_owner_error(&self, id: &str, from_slot: Option<usize>) -> Option<String> {
        let slot = from_slot?;
        let task = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id)?;
        let owner = crate::mail::parse_slot(&task.account)?;
        if owner == slot {
            return None;
        }
        let bs = self.brain_status();
        let brain_on = bs.get("enabled").and_then(|b| b.as_bool()).unwrap_or(false);
        let brain_slot = bs
            .get("account")
            .and_then(|n| n.as_u64())
            .map(|n| n as usize);
        if brain_on && brain_slot == Some(slot) {
            return None;
        }
        Some(format!(
            "task {} belongs to a{} (you are a{})",
            id,
            owner + 1,
            slot + 1
        ))
    }

    /// `POST /ctl/task-list`: tasks oldest first, optional status/project filter.
    pub fn handle_task_list(&self, status: Option<&str>, project: Option<&str>) -> Value {
        let tasks = crate::autopilot::list(status, project);
        let pending = crate::autopilot::list(Some("pending"), None).len();
        json!({"ok": true, "tasks": tasks, "pending": pending})
    }

    /// `POST /ctl/task-next`: claim the next pending task for the best idle
    /// signed-in worker account (lowest token use today; ties go to the lowest
    /// slot). The enabled brain account is not a worker and is skipped.
    pub fn handle_task_next(&self) -> Value {
        let blocked = blocked_build_ids();
        let Some(task) = crate::autopilot::next_pending_excluding_builds(&blocked) else {
            return json!({"ok": true, "task": Value::Null});
        };
        if !task.build_id.trim().is_empty()
            && let Err(e) = self.plan_gate()
        {
            return json!({"ok": false, "error": e, "task": task});
        }
        let accounts = self
            .inner
            .lock()
            .map(|g| g.routes.accounts.clone())
            .unwrap_or_default();
        let cands = self.worker_candidates(&accounts);
        let Some(slot) = crate::autopilot::pick_account(&cands) else {
            return json!({"ok": false, "error": "no idle signed-in worker account", "task": task});
        };
        let tokens = cands
            .iter()
            .find(|(s, _, _, _)| *s == slot)
            .map(|(_, _, _, t)| *t)
            .unwrap_or(0);
        let tag = crate::mail::slot_tag(slot);
        let why = format!("lowest usage today ({} tokens)", tokens);
        match crate::autopilot::claim(&task.id, &tag, now_ms()) {
            Ok(claimed) => {
                let claimed = crate::autopilot::set_why(&claimed.id, &why).unwrap_or(claimed);
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} claimed", claimed.id),
                        &tag,
                        &claimed.title,
                        &why,
                    ]),
                );
                json!({"ok": true, "task": claimed, "account": tag, "why": why})
            }
            Err(e) => json!({"ok": false, "error": e, "task": task}),
        }
    }

    /// `POST /ctl/task-dispatch`: claim the next pending task for the best idle
    /// signed-in Freebuff worker account or an idle enabled non-Freebuff worker
    /// slot, then send it the task prompt. Freebuff automation stays off unless
    /// both acknowledgements are on; non-Freebuff jobs go through the durable
    /// worker queue (no Freebuff launch or typing). `to` accepts `a1..a4` for
    /// Freebuff, or a provider alias / `heavy` / `support` for a provider
    /// worker. If a send fails, the task goes back to pending without using a
    /// try.
    pub fn handle_task_dispatch(&self, to: Option<&str>) -> Value {
        let blocked = blocked_build_ids();
        let Some(task) = crate::autopilot::next_dispatchable_excluding_builds(&blocked) else {
            if !crate::autopilot::list(Some("pending"), None).is_empty() {
                return json!({
                    "ok": false,
                    "error": "no ready pending task (dependencies waiting, paused or finished build, or retries used)",
                    "task": Value::Null
                });
            }
            return json!({"ok": true, "task": Value::Null});
        };
        if !task.build_id.trim().is_empty()
            && let Err(e) = self.plan_gate()
        {
            return json!({"ok": false, "error": e, "task": task});
        }
        let now = now_ms();
        let settings = config::load_settings();
        let raw_to = to.map(str::trim).filter(|s| !s.is_empty());
        // Explicit non-Freebuff target: a provider alias, `heavy`, or `support`.
        if let Some(raw) = raw_to
            && crate::mail::parse_slot(raw).is_none()
        {
            return match crate::worker_queue::resolve_target_for(
                settings.workflow_preset,
                raw,
                &settings.provider_slots,
            ) {
                Ok(idx) => {
                    let target = settings.provider_slots[idx].provider.alias().to_string();
                    let busy = crate::autopilot::list(None, None).into_iter().any(|t| {
                        matches!(t.status.as_str(), "claimed" | "verifying")
                            && t.account.trim().eq_ignore_ascii_case(&target)
                    });
                    if busy {
                        return json!({
                            "ok": false,
                            "error": format!("{} is busy with another task", target),
                            "task": task
                        });
                    }
                    self.dispatch_task_to_worker(task, &target, "chosen by you", now)
                }
                Err(e) => json!({"ok": false, "error": e, "task": task}),
            };
        }
        let fb_allowed = settings.freebuff_ack
            && settings.freebuff_automation_ack
            && crate::account_limits::desktop_signed_in() <= crate::providers::MAX_FREEBUFF_DESKTOP;
        let accounts = self
            .inner
            .lock()
            .map(|g| g.routes.accounts.clone())
            .unwrap_or_default();
        let mut fb_slot: Option<(usize, String)> = None;
        if let Some(raw) = raw_to {
            let Some(slot) = crate::mail::parse_slot(raw) else {
                unreachable!("explicit worker targets returned above");
            };
            if !fb_allowed {
                return json!({
                    "ok": false,
                    "error": "Freebuff automation is off. Turn on both Freebuff acknowledgements in CONFIG, or use a non-Freebuff worker target (opencode, kilo, antigravity, luna, local, heavy, support).",
                    "task": task
                });
            }
            let bs = self.brain_status();
            if bs.get("enabled").and_then(|b| b.as_bool()) == Some(true)
                && bs.get("account").and_then(|n| n.as_u64()) == Some(slot as u64)
            {
                return json!({"ok": false, "error": "that account is the brain; pick a worker account", "task": task});
            }
            let row = accounts.iter().find(|a| a.slot == slot);
            let logged_in = row.map(|a| a.logged_in).unwrap_or(false);
            let busy = row.map(|a| a.working).unwrap_or(false) || self.has_auto_pending(slot);
            if !logged_in {
                return json!({"ok": false, "error": format!("a{} is not logged in", slot + 1), "task": task});
            }
            if busy {
                return json!({"ok": false, "error": format!("a{} is busy", slot + 1), "task": task});
            }
            if self.quota_paused(slot, now) {
                return json!({
                    "ok": false,
                    "error": format!("a{} is paused after a quota or rate-limit error", slot + 1),
                    "task": task
                });
            }
            let tokens = row.map(|a| a.tokens_today).unwrap_or(0);
            fb_slot = Some((slot, format!("chosen by you ({} tokens today)", tokens)));
        } else if fb_allowed {
            let cands = self.worker_candidates(&accounts);
            if let Some(slot) = crate::autopilot::pick_account(&cands) {
                let tokens = cands
                    .iter()
                    .find(|(s, _, _, _)| *s == slot)
                    .map(|(_, _, _, t)| *t)
                    .unwrap_or(0);
                fb_slot = Some((slot, format!("lowest usage today ({} tokens)", tokens)));
            }
        }
        let mut fb_error: Option<Value> = None;
        if let Some((slot, why)) = fb_slot {
            let tag = crate::mail::slot_tag(slot);
            let claimed = match crate::autopilot::claim(&task.id, &tag, now) {
                Ok(t) => t,
                Err(e) => return json!({"ok": false, "error": e, "task": task}),
            };
            let claimed = crate::autopilot::set_why(&claimed.id, &why).unwrap_or(claimed);
            let memory: Vec<String> = crate::memory::context_for(Some(&claimed.project), 3)
                .iter()
                .map(|n| format!("{}: {}", n.kind, n.text))
                .collect();
            let prompt = crate::autopilot::task_prompt_with_memory(&claimed, &memory);
            let sent = self.handle_send(&tag, &prompt, None, false, 0);
            if sent.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                let msg_id = sent.get("id").and_then(|x| x.as_str()).unwrap_or("");
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} dispatched", claimed.id),
                        &tag,
                        &claimed.title,
                    ]),
                );
                return json!({"ok": true, "task": claimed, "account": tag, "why": why, "message": msg_id});
            }
            let _ = crate::autopilot::reopen_after_failed_send(&claimed.id, now);
            let err = sent
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("send failed");
            let out = json!({
                "ok": false,
                "error": format!("could not send task: {}", err),
                "task": task.clone()
            });
            if raw_to.is_some() {
                return out;
            }
            fb_error = Some(out);
        }
        // Auto target: when Freebuff is off or has no idle signed-in worker,
        // route the task to an idle enabled non-Freebuff worker slot.
        let busy: Vec<String> = crate::autopilot::list(None, None)
            .into_iter()
            .filter(|t| matches!(t.status.as_str(), "claimed" | "verifying"))
            .map(|t| t.account)
            .collect();
        if let Some((_idx, target)) = crate::worker_queue::pick_auto_worker_for(
            settings.workflow_preset,
            &settings.provider_slots,
            &busy,
        ) {
            return self.dispatch_task_to_worker(
                task,
                &target,
                "enabled non-Freebuff provider worker",
                now,
            );
        }
        if let Some(out) = fb_error {
            return out;
        }
        if !fb_allowed {
            return json!({
                "ok": false,
                "error": "Freebuff automation is off (both acknowledgements are needed) and no enabled non-Freebuff worker slot is idle. Turn one on in CONFIG → PROVIDERS & FAIR USE.",
                "task": task
            });
        }
        json!({
            "ok": false,
            "error": "no idle worker: free a signed-in account or turn on an enabled non-Freebuff provider",
            "task": task
        })
    }

    /// Claim one task for a non-Freebuff provider and queue its prompt in the
    /// durable worker queue. The app auto-launches and delivers the job; no
    /// Freebuff process is started or typed into.
    fn dispatch_task_to_worker(
        &self,
        task: crate::autopilot::Task,
        target: &str,
        why: &str,
        now: i64,
    ) -> Value {
        let claimed = match crate::autopilot::claim(&task.id, target, now) {
            Ok(t) => t,
            Err(e) => return json!({"ok": false, "error": e, "task": task}),
        };
        let claimed = crate::autopilot::set_why(&claimed.id, why).unwrap_or(claimed);
        let memory: Vec<String> = crate::memory::context_for(Some(&claimed.project), 3)
            .iter()
            .map(|n| format!("{}: {}", n.kind, n.text))
            .collect();
        let prompt = crate::autopilot::task_prompt_with_memory(&claimed, &memory);
        match crate::worker_queue::enqueue(target, &prompt, now) {
            Ok(job) => {
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} dispatched", claimed.id),
                        target,
                        &claimed.title,
                    ]),
                );
                json!({"ok": true, "task": claimed, "account": target, "why": why, "job": job.id})
            }
            Err(e) => {
                let _ = crate::autopilot::reopen_after_failed_send(&claimed.id, now);
                json!({"ok": false, "error": format!("could not queue task for {}: {}", target, e), "task": task})
            }
        }
    }

    /// `POST /ctl/task-claim`: claim a pending task for a local account slot.
    /// The slot must be signed in, idle and not the enabled brain account.
    pub fn handle_task_claim(&self, id: &str, account: &str) -> Value {
        let account = account.trim();
        if account.is_empty() {
            return err_json("missing account");
        }
        let Some(slot) = crate::mail::parse_slot(account) else {
            return err_json("bad account (use a1..a4)");
        };
        let accounts = self
            .inner
            .lock()
            .map(|g| g.routes.accounts.clone())
            .unwrap_or_default();
        let row = accounts.iter().find(|a| a.slot == slot);
        if !row.map(|a| a.logged_in).unwrap_or(false) {
            return err_json(&format!("a{} is not logged in", slot + 1));
        }
        let busy = row.map(|a| a.working).unwrap_or(false) || self.has_auto_pending(slot);
        if busy {
            return err_json(&format!("a{} is busy", slot + 1));
        }
        let bs = self.brain_status();
        if bs.get("enabled").and_then(|b| b.as_bool()) == Some(true)
            && bs.get("account").and_then(|n| n.as_u64()) == Some(slot as u64)
        {
            return err_json("that account is the brain; pick a worker account");
        }
        if let Some(t) = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id.trim())
        {
            if !t.build_id.trim().is_empty()
                && let Err(e) = self.plan_gate()
            {
                return err_json(&e);
            }
            if let Err(e) = build_task_gate(&t.build_id) {
                return err_json(&e);
            }
        }
        let tag = crate::mail::slot_tag(slot);
        match crate::autopilot::claim(id, &tag, now_ms()) {
            Ok(task) => {
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[&format!("task {} claimed", task.id), &tag, &task.title]),
                );
                json!({"ok": true, "task": task, "account": task.account})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/task-done`: mark a task done with a short result.
    #[cfg(test)]
    pub fn handle_task_done(&self, id: &str, result: &str) -> Value {
        self.handle_task_done_from(id, result, None)
    }

    /// `POST /ctl/task-done` with the caller's slot (only the task's owner, the
    /// brain, or a slot-less caller may close it).
    pub fn handle_task_done_from(&self, id: &str, result: &str, from_slot: Option<usize>) -> Value {
        if let Some(e) = self.task_owner_error(id, from_slot) {
            return err_json(&e);
        }
        if let Some(t) = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id.trim())
            && !t.build_id.trim().is_empty()
            && let Err(e) = self.plan_gate()
        {
            return err_json(&e);
        }
        let result = redact_secrets(result);
        match crate::autopilot::finish(id, &result, true, now_ms()) {
            Ok(task) => {
                let verb = if task.status == "verifying" {
                    "verifying"
                } else {
                    "done"
                };
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} {}", task.id, verb),
                        &task.title,
                        &task.result,
                    ]),
                );
                let verify_pending = task.status == "verifying";
                if matches!(task.status.as_str(), "done" | "failed")
                    && task.source.starts_with("a2a:")
                {
                    crate::a2a::publish_task_result_async(task.clone());
                }
                json!({"ok": true, "verify_pending": verify_pending, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/task-fail` with the caller's slot (owner, brain or slot-less).
    pub fn handle_task_fail_from(&self, id: &str, result: &str, from_slot: Option<usize>) -> Value {
        if let Some(e) = self.task_owner_error(id, from_slot) {
            return err_json(&e);
        }
        if let Some(t) = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id.trim())
            && !t.build_id.trim().is_empty()
            && let Err(e) = self.plan_gate()
        {
            return err_json(&e);
        }
        let result = redact_secrets(result);
        match crate::autopilot::finish(id, &result, false, now_ms()) {
            Ok(task) => {
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} failed", task.id),
                        &task.title,
                        &task.result,
                    ]),
                );
                if task.source.starts_with("a2a:") {
                    crate::a2a::publish_task_result_async(task.clone());
                }
                json!({"ok": true, "verify_pending": false, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/task-reopen`: put a task back to pending.
    pub fn handle_task_reopen(&self, id: &str) -> Value {
        if let Some(t) = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id.trim())
        {
            if !t.build_id.trim().is_empty()
                && let Err(e) = self.plan_gate()
            {
                return err_json(&e);
            }
            if let Err(e) = build_task_gate(&t.build_id) {
                return err_json(&e);
            }
        }
        match crate::autopilot::reopen(id, now_ms()) {
            Ok(task) => {
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[&format!("task {} reopened", task.id), &task.title]),
                );
                json!({"ok": true, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/task-rm`: delete a task.
    pub fn handle_task_remove(&self, id: &str) -> Value {
        if let Some(t) = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id.trim())
            && !t.build_id.trim().is_empty()
            && let Err(e) = self.plan_gate()
        {
            return err_json(&e);
        }
        match crate::autopilot::remove(id) {
            Ok(()) => {
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[&format!("task {} removed", id)]),
                );
                json!({"ok": true, "id": id})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/task-board`: merged task board from this PC and paired PCs
    /// (same four columns, each row tagged with its home PC), plus active claims
    /// from every PC. `pull` asks peers for bus events after the saved cursor.
    pub fn handle_task_board(&self, pull: bool) -> Value {
        self.handle_task_board_filtered(pull, "", "", false)
    }

    /// AM-B4: merged task board filtered by exact project and/or build id,
    /// with optional older finished-build history from saved reports.
    pub fn handle_task_board_filtered(
        &self,
        pull: bool,
        project: &str,
        build: &str,
        history: bool,
    ) -> Value {
        let local_name = self.local_pc_name();
        self.sync_local_task_board(&local_name);
        if pull {
            let _ = self.handle_bus_pull(None);
        }
        let now = now_ms();
        let tasks = crate::autopilot::list(None, None);
        let remote = crate::autonomy::remote_tasks();
        let filter = crate::autonomy::BoardFilter {
            project: project.trim().chars().take(64).collect(),
            build: build.trim().chars().take(64).collect(),
        };
        let mut out = if filter.is_empty() {
            crate::autonomy::board_snapshot_json(&tasks, &local_name, &remote, now)
        } else {
            crate::autonomy::board_snapshot_json_filtered(
                &tasks,
                &local_name,
                &remote,
                now,
                &filter,
            )
        };
        out["claims"] = json!(self.active_claims(now));
        out["remote_tasks"] = json!(remote.len());
        if history {
            let all = crate::build::report_history(
                now,
                crate::autonomy::BOARD_DONE_WINDOW_MS,
                crate::build::MAX_REPORT_HISTORY_FILES,
            );
            let matching: Vec<crate::build::ReportSummary> = all
                .into_iter()
                .filter(|r| filter.matches_report(&r.id, &r.project))
                .collect();
            out["history_total"] = json!(matching.len());
            out["history"] = Value::Array(
                matching
                    .into_iter()
                    .take(crate::autonomy::BOARD_HISTORY_LIMIT)
                    .map(|r| r.json())
                    .collect(),
            );
        }
        out
    }

    /// `POST /ctl/task-assign`: assign a task to a worker `<PC>/aN`.
    /// A local task can be claimed here for a local account. A task on another
    /// PC goes as a signed `/task-assign` request to its home PC; the receiver
    /// checks agent trust and a per-peer rate limit.
    pub fn handle_task_assign(&self, id: &str, worker: &str) -> Value {
        let id = id.trim();
        if id.is_empty() {
            return err_json("missing task id");
        }
        let worker = worker.trim();
        let Some((pc, slot_raw)) = worker.split_once('/') else {
            return err_json("bad worker (use <PC>/a1..a4)");
        };
        let pc = pc.trim();
        if pc.is_empty() {
            return err_json("bad worker (use <PC>/a1..a4)");
        }
        let Some(slot) = crate::mail::parse_slot(slot_raw.trim()) else {
            return err_json("bad worker account (use <PC>/a1..a4)");
        };
        let slot_tag = crate::mail::slot_tag(slot);
        let local_name = self.local_pc_name();
        let local_task_exists = crate::autopilot::list(None, None)
            .iter()
            .any(|t| t.id == id);
        if pc.eq_ignore_ascii_case(&local_name) {
            if !local_task_exists {
                return err_json(&format!("task {} is not on this PC", id));
            }
            let mut out = self.handle_task_claim(id, &slot_tag);
            if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                out["home"] = json!(local_name);
            }
            return out;
        }
        if local_task_exists {
            return err_json(&format!(
                "task {} lives on this PC; assign it to {}/aN or use task claim",
                id, local_name
            ));
        }
        let (routes, local_name) = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            (g.routes.clone(), local_name)
        };
        let Some(route) = routes
            .peers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(pc))
            .cloned()
        else {
            return err_json(&format!("unknown paired peer {}", pc));
        };
        let list = peers::load_peers();
        if peers::find_peer(&list, &route.name).is_none() {
            return err_json(&format!("{} is not a paired PC", route.name));
        }
        let trust = self.peer_trust(&route.name);
        if !trust.allows_chat() {
            return json!({
                "ok": false,
                "forbidden": true,
                "error": format!(
                    "peer {} has trust {}: remote task assign needs trust agent",
                    route.name,
                    trust.as_str()
                )
            });
        }
        if let Some(rt) = crate::autonomy::remote_tasks()
            .into_iter()
            .find(|t| t.id == id)
            && !rt.home.eq_ignore_ascii_case(&route.name)
        {
            return err_json(&format!(
                "task {} belongs to {}, not {}",
                id, rt.home, route.name
            ));
        }
        let body = json!({
            "id": id,
            "worker": format!("{}/{}", route.name, slot_tag),
        })
        .to_string();
        let url = format!("http://{}/task-assign", route.addr.trim());
        match signed_post_json(&url, &body, 4000, &route.name, &local_name) {
            Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                Ok(mut v) => {
                    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        v["home"] = json!(route.name);
                    }
                    v
                }
                Err(_) => err_json("bad response from peer"),
            },
            Err(e) => err_json(&e),
        }
    }

    /// Resolve one paired peer for a worker admin call, enforcing agent/control
    /// trust and a LAN address. Shared by send, status, and cancel.
    fn remote_worker_peer(&self, pc: &str, need: &str) -> Result<(RoutePeer, String), Value> {
        let pc = pc.trim();
        let routes = {
            let Ok(g) = self.inner.lock() else {
                return Err(err_json("state error"));
            };
            g.routes.clone()
        };
        let local_name = if routes.pc_name.trim().is_empty() {
            config::hostname()
        } else {
            routes.pc_name.trim().to_string()
        };
        let Some(route) = routes
            .peers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(pc))
            .cloned()
        else {
            return Err(err_json(&format!("unknown paired peer {}", pc)));
        };
        let list = peers::load_peers();
        if peers::find_peer(&list, &route.name).is_none() {
            return Err(err_json(&format!("{} is not a paired PC", route.name)));
        }
        let trust = self.peer_trust(&route.name);
        if !trust.allows_chat() {
            return Err(json!({
                "ok": false,
                "forbidden": true,
                "error": format!(
                    "peer {} has trust {}: {}",
                    route.name,
                    trust.as_str(),
                    need
                )
            }));
        }
        if route.addr.trim().is_empty() {
            return Err(err_json(&format!("{} has no LAN address", route.name)));
        }
        Ok((route, local_name))
    }

    /// Signed POST to one paired PC's worker endpoint with the shared timeout.
    fn remote_worker_post(&self, pc: &str, need: &str, path: &str, body: &str) -> Value {
        let (route, local_name) = match self.remote_worker_peer(pc, need) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let url = format!("http://{}{}", route.addr.trim(), path);
        // Keep the peer's JSON on non-200 so forbidden/rate_limited flags reach
        // the /ctl status mapping instead of collapsing into a generic 400.
        match signed_post_status(&url, body, 6000, &route.name, &local_name) {
            Ok((status, resp)) => match serde_json::from_str::<Value>(&resp) {
                Ok(mut v) => {
                    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        v["peer"] = json!(route.name);
                    }
                    v
                }
                Err(_) if status == 200 => err_json("bad response from peer"),
                Err(_) => err_json(&format!("peer returned HTTP {}", status)),
            },
            Err(e) => err_json(&e),
        }
    }

    /// Bounded worker snapshot for status: newest first, short prompt previews.
    fn worker_jobs_snapshot() -> Value {
        let jobs = crate::worker_queue::jobs();
        let total = jobs.len();
        let pending = jobs.iter().filter(|j| j.is_pending()).count();
        let truncated = total > REMOTE_WORKER_LIST_MAX;
        let items: Vec<Value> = jobs
            .iter()
            .rev()
            .take(REMOTE_WORKER_LIST_MAX)
            .map(|j| {
                json!({
                    "id": j.id,
                    "target": j.target,
                    "status": j.status,
                    "slot": j.slot,
                    "note": j.note,
                    "created_at": j.created_at,
                    "updated_at": j.updated_at,
                    "text": truncate_chars(&j.text, REMOTE_WORKER_PREVIEW_CHARS),
                })
            })
            .collect();
        json!({
            "ok": true,
            "pending": pending,
            "total": total,
            "jobs": items,
            "truncated": truncated,
        })
    }

    /// `POST /ctl/worker-send`: enqueue a worker job locally, or with `peer`
    /// dispatch it to a paired PC over signed `/worker-send` (agent trust).
    pub fn handle_worker_send(&self, target: &str, text: &str, peer: Option<&str>) -> Value {
        let want = peer.map(str::trim).filter(|s| !s.is_empty());
        let Some(pc) = want else {
            return match crate::worker_queue::enqueue(target, text, now_ms()) {
                Ok(job) => json!({"ok": true, "job": job}),
                Err(e) => err_json(&e),
            };
        };
        let clean_target = match crate::worker_queue::canonical_target(target) {
            Ok(t) => t,
            Err(e) => return err_json(&e),
        };
        let clean_text = crate::worker_queue::clean_text(text);
        if clean_text.is_empty() {
            return err_json("missing worker text");
        }
        let body = json!({"target": clean_target, "text": clean_text}).to_string();
        self.remote_worker_post(
            pc,
            "remote worker jobs need trust agent",
            "/worker-send",
            &body,
        )
    }

    /// `POST /ctl/worker-list`: local snapshot, or with `peer` ask a paired PC.
    pub fn handle_worker_list(&self, peer: Option<&str>) -> Value {
        let want = peer.map(str::trim).filter(|s| !s.is_empty());
        let Some(pc) = want else {
            return Self::worker_jobs_snapshot();
        };
        self.remote_worker_post(
            pc,
            "remote worker status needs trust agent",
            "/worker-list",
            "{}",
        )
    }

    /// `POST /ctl/worker-cancel`: cancel a local pending job, or with `peer`
    /// ask a paired PC over signed `/worker-cancel`.
    pub fn handle_worker_cancel(&self, id: &str, peer: Option<&str>) -> Value {
        let id = id.trim();
        if id.is_empty() {
            return err_json("missing worker job id");
        }
        let want = peer.map(str::trim).filter(|s| !s.is_empty());
        let Some(pc) = want else {
            return if crate::worker_queue::cancel(id, now_ms()) {
                json!({"ok": true, "cancelled": true, "id": id})
            } else {
                err_json(&format!("no pending worker job {}", id))
            };
        };
        let body = json!({"id": id}).to_string();
        self.remote_worker_post(
            pc,
            "remote worker cancel needs trust agent",
            "/worker-cancel",
            &body,
        )
    }

    /// `POST /worker-send` on this PC's fleet server: a signed request from a
    /// paired PC with agent trust to queue one local worker job. Freebuff,
    /// Desktop, and Reserved targets stay refused by the worker queue.
    pub fn handle_remote_worker_send(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct WorkerIn {
            #[serde(default)]
            target: String,
            #[serde(default)]
            text: String,
        }
        let Ok(w) = serde_json::from_str::<WorkerIn>(body) else {
            return err_json("bad worker JSON");
        };
        let target_log = truncate_chars(&collapse_text(&w.target), 40);
        match crate::worker_queue::enqueue(&w.target, &w.text, now_ms()) {
            Ok(job) => {
                bd_log!(
                    info,
                    "control",
                    "remote worker accepted peer={} job={} target={}",
                    peer,
                    job.id,
                    job.target
                );
                json!({"ok": true, "job": job})
            }
            Err(e) => {
                bd_log!(
                    info,
                    "control",
                    "remote worker refused peer={} target={} reason={}",
                    peer,
                    target_log,
                    truncate_chars(&collapse_text(&e), 120)
                );
                err_json(&e)
            }
        }
    }

    /// `POST /worker-list` on this PC's fleet server: a signed status snapshot
    /// for a paired PC with agent/control trust (newest jobs, short previews).
    pub fn handle_remote_worker_list(&self, peer: &str, _body: &str) -> Value {
        let out = Self::worker_jobs_snapshot();
        bd_log!(
            info,
            "control",
            "remote worker list peer={} jobs={} pending={}",
            peer,
            out["jobs"].as_array().map(|a| a.len()).unwrap_or(0),
            out["pending"].as_u64().unwrap_or(0)
        );
        out
    }

    /// `POST /worker-cancel` on this PC's fleet server: a signed request from a
    /// paired PC with agent/control trust to cancel one pending local job.
    pub fn handle_remote_worker_cancel(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct CancelIn {
            #[serde(default)]
            id: String,
        }
        let Ok(m) = serde_json::from_str::<CancelIn>(body) else {
            return err_json("bad worker cancel JSON");
        };
        let id = m.id.trim();
        if id.is_empty() {
            return err_json("missing worker job id");
        }
        if id.chars().count() > 80
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return err_json("bad worker job id");
        }
        if crate::worker_queue::cancel(id, now_ms()) {
            bd_log!(
                info,
                "control",
                "remote worker cancel accepted peer={} job={}",
                peer,
                id
            );
            json!({"ok": true, "cancelled": true, "id": id})
        } else {
            bd_log!(
                info,
                "control",
                "remote worker cancel refused peer={} job={} reason=not pending",
                peer,
                id
            );
            err_json(&format!("no pending worker job {}", id))
        }
    }

    /// `POST /task-assign` on this PC's fleet server: a signed request from a
    /// paired PC with agent trust to assign one of this PC's tasks to a local
    /// worker account. The worker PC must be this task's home PC.
    pub fn handle_remote_task_assign(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct AssignIn {
            #[serde(default)]
            id: String,
            #[serde(default)]
            worker: String,
        }
        let Ok(m) = serde_json::from_str::<AssignIn>(body) else {
            return err_json("bad task assign JSON");
        };
        let id = m.id.trim();
        if id.is_empty() {
            return err_json("missing task id");
        }
        let worker = m.worker.trim();
        let Some((pc, slot_raw)) = worker.split_once('/') else {
            return err_json("bad worker (use <PC>/a1..a4)");
        };
        let local_name = self.local_pc_name();
        if !pc.trim().eq_ignore_ascii_case(&local_name) {
            return err_json(&format!(
                "worker must be on the task home PC {}",
                local_name
            ));
        }
        let Some(slot) = crate::mail::parse_slot(slot_raw.trim()) else {
            return err_json("bad worker account (use <PC>/a1..a4)");
        };
        let tag = crate::mail::slot_tag(slot);
        let mut out = self.handle_task_claim(id, &tag);
        let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
        if ok {
            out["home"] = json!(local_name);
            bd_log!(
                info,
                "control",
                "remote task assign accepted peer={} task={} worker={}/{}",
                peer,
                id,
                local_name,
                tag
            );
        } else {
            bd_log!(
                info,
                "control",
                "remote task assign refused peer={} task={} worker={}/{} reason={}",
                peer,
                id,
                local_name,
                tag,
                out.get("error")
                    .and_then(|x| x.as_str())
                    .unwrap_or("refused")
            );
        }
        out
    }

    /// Called by the autonomy card and the app tick. At most every few
    /// seconds, publish local task changes and pull peer bus events in a
    /// background thread so the remote board and LAN mesh notes keep up
    /// without blocking the UI.
    pub fn ensure_task_board_sync(self: &Arc<Self>, now: i64) {
        let last = self.task_board_sync_ms.load(Ordering::Relaxed);
        if now.saturating_sub(last) < 4000 {
            return;
        }
        let (local_name, routes) = {
            let Ok(g) = self.inner.lock() else {
                return;
            };
            (g.routes.pc_name.clone(), g.routes.clone())
        };
        let local_name = if local_name.trim().is_empty() {
            config::hostname()
        } else {
            local_name.trim().to_string()
        };
        let list = peers::load_peers();
        if !routes
            .peers
            .iter()
            .any(|p| peers::find_peer(&list, &p.name).is_some())
        {
            return;
        }
        if self
            .task_board_sync_ms
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        let ctl = Arc::clone(self);
        thread::spawn(move || {
            ctl.sync_local_task_board(&local_name);
            let _ = ctl.handle_bus_pull(None);
        });
    }

    /// Verify a signed `/msg` or `/msg-reply` request from a paired peer.
    pub(super) fn verify_peer_request(
        &self,
        method: &str,
        path: &str,
        headers: &HashMap<String, String>,
        body: &str,
    ) -> Result<String, (u16, String)> {
        self.verify_peer_bytes(method, path, headers, body.as_bytes())
    }

    /// Trust level of a paired peer by name (`messages` when unknown).
    pub(super) fn peer_trust(&self, peer: &str) -> peers::TrustLevel {
        peers::load_peers()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(peer))
            .map(|p| p.trust)
            .unwrap_or(peers::TrustLevel::Messages)
    }

    /// Like [`Self::verify_peer_request`] for raw binary bodies (`/msg-file`).
    pub(super) fn verify_peer_bytes(
        &self,
        method: &str,
        path: &str,
        headers: &HashMap<String, String>,
        body: &[u8],
    ) -> Result<String, (u16, String)> {
        let h = |name: &str| headers.get(name).map(|s| s.trim()).unwrap_or("");
        let peer_name = h("x-buffdeck-peer");
        let ts = h("x-buffdeck-ts");
        let nonce = h("x-buffdeck-nonce");
        let sig = h("x-buffdeck-sig");
        if peer_name.is_empty() || ts.is_empty() || nonce.is_empty() || sig.is_empty() {
            return Err((
                403,
                "missing signature: paired peers must sign peer requests".into(),
            ));
        }
        let list = peers::load_peers();
        let Some(peer) = peers::find_peer(&list, peer_name) else {
            return Err((
                403,
                format!("unpaired peer: {} is not paired with this PC", peer_name),
            ));
        };
        let Some(key) = peers::peer_key(peer) else {
            return Err((
                403,
                format!("unpaired peer: {} has no valid key", peer.name),
            ));
        };
        if peer.trust == peers::TrustLevel::StatusOnly {
            return Err((
                403,
                format!(
                    "peer {} is status only: messages are not allowed",
                    peer.name
                ),
            ));
        }
        let Ok(ts_ms) = ts.parse::<i64>() else {
            return Err((403, peers::AuthError::BadSignature.as_str().into()));
        };
        let mut nonces = self.nonces.lock().unwrap_or_else(|e| e.into_inner());
        match peers::verify_request(
            &key,
            method,
            path,
            ts_ms,
            nonce,
            body,
            sig,
            now_ms(),
            &mut nonces,
        ) {
            Ok(()) => Ok(peer.name.clone()),
            Err(e) => Err((403, e.as_str().to_string())),
        }
    }
}
