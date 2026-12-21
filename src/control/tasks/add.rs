//! Task creation handlers for [`Control`] and the worker routing helpers
//! (`task-add` with priority, build loop and dependency fields).

use super::super::*;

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
    pub(super) fn worker_candidates(
        &self,
        accounts: &[RouteAccount],
    ) -> Vec<(usize, bool, bool, u64)> {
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
    pub(super) fn task_owner_error(&self, id: &str, from_slot: Option<usize>) -> Option<String> {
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
}
