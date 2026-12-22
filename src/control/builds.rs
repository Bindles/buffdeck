use super::*;
use crate::log::bd_log;
use crate::util::now_ms;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

impl Control {
    /// `POST /ctl/goal-templates`: list saved goal templates.
    pub fn handle_goal_template_list(&self) -> Value {
        json!({"ok": true, "templates": crate::goal_templates::list()})
    }

    /// `POST /ctl/goal-templates` save/update action.
    pub fn handle_goal_template_save(
        &self,
        id: &str,
        name: &str,
        goal: &str,
        tasks: &[String],
    ) -> Value {
        match crate::goal_templates::save_template(id, name, goal, tasks, now_ms()) {
            Ok((template, created)) => {
                json!({"ok": true, "created": created, "template": template})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/goal-templates` remove action.
    pub fn handle_goal_template_remove(&self, raw_id: &str) -> Value {
        let id = match crate::goal_templates::normalize_id(raw_id) {
            Ok(id) => id,
            Err(e) => return err_json(&e),
        };
        match crate::goal_templates::remove(&id) {
            Ok(true) => json!({"ok": true, "removed": true, "id": id}),
            Ok(false) => err_json(&format!("goal template '{}' not found", id)),
            Err(e) => err_json(&e),
        }
    }

    /// AM10 goal-to-project: validate the name and short goal, make one simple
    /// project folder (the existing new-project simple path) under the chosen
    /// projects root, then create a build in that folder with its plan task.
    /// If the build cannot start, the just-created folder and map entry are
    /// removed. Never writes outside the chosen projects root.
    pub fn handle_goal_project(&self, raw_name: &str, raw_goal: &str) -> Value {
        let root = crate::project::projects_root();
        self.handle_goal_project_in(&root, raw_name, raw_goal)
    }

    /// Goal-to-project using a saved goal template. The template goal is used
    /// when `raw_goal` is empty; the template tasks are added to the new build
    /// as pending work tasks.
    pub fn handle_goal_project_template(
        &self,
        raw_name: &str,
        raw_goal: &str,
        template_id: &str,
    ) -> Value {
        let root = crate::project::projects_root();
        self.handle_goal_project_with_template_in(&root, raw_name, raw_goal, Some(template_id))
    }

    /// Same as [`Self::handle_goal_project`] with an explicit projects root.
    pub fn handle_goal_project_in(&self, root: &Path, raw_name: &str, raw_goal: &str) -> Value {
        self.handle_goal_project_with_template_in(root, raw_name, raw_goal, None)
    }

    /// Same as [`Self::handle_goal_project_in`] with an optional goal template.
    pub fn handle_goal_project_with_template_in(
        &self,
        root: &Path,
        raw_name: &str,
        raw_goal: &str,
        template_id: Option<&str>,
    ) -> Value {
        if let Err(e) = self.plan_gate() {
            bd_log!(info, "autonomy", "goal project failed: {}", e);
            return err_json(&e);
        }
        // Resolve the template before making any folder, so a missing or bad
        // template leaves the projects root untouched.
        let template = match template_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(crate::goal_templates::get)
        {
            Some(Ok(t)) => Some(t),
            Some(Err(e)) => {
                bd_log!(info, "autonomy", "goal project failed: {}", e);
                return err_json(&e);
            }
            None => None,
        };
        let goal_for_project = match &template {
            Some(t) if raw_goal.trim().is_empty() => t.goal.clone(),
            _ => raw_goal.to_string(),
        };
        // One goal-to-project request at a time: the folder check, map entry,
        // and build create must not interleave for two calls with one name.
        static GOAL_PROJECT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _goal_guard = GOAL_PROJECT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let made = match crate::project::prepare_goal_project(root, raw_name, &goal_for_project) {
            Ok(made) => made,
            Err(e) => {
                bd_log!(info, "autonomy", "goal project failed: {}", e);
                return err_json(&e);
            }
        };
        let folder = made.path.to_string_lossy().to_string();
        let title = crate::util::one_line(&made.goal, 80);
        let out =
            self.handle_build_create(&title, &made.goal, &folder, &made.name, "", 0, true, None);
        if out.get("ok").and_then(|b| b.as_bool()) != Some(true) {
            let err = out
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("could not start the build")
                .to_string();
            crate::project::rollback_created_project(root, &made.path);
            let msg = format!("{} (the new project folder was removed)", err);
            bd_log!(info, "autonomy", "goal project failed: {}", msg);
            return err_json(&msg);
        }
        let build = out.get("build").cloned().unwrap_or(Value::Null);
        let task = out.get("task").cloned().unwrap_or(Value::Null);
        let build_id = build.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let task_id = task.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let mut template_tasks: Vec<Value> = Vec::new();
        if let Some(tpl) = &template {
            match self.add_goal_template_tasks(tpl, &build, &made.name, None) {
                Ok(tasks) => template_tasks = tasks,
                Err(e) => {
                    let msg = format!(
                        "build {} was created, but template tasks failed: {}",
                        build_id, e
                    );
                    bd_log!(info, "autonomy", "goal project template failed: {}", msg);
                    return err_json(&msg);
                }
            }
        }
        if let Some(tpl) = &template {
            bd_log!(
                info,
                "autonomy",
                "goal project: created {} folder={} build={} plan_task={} template={} template_tasks={}",
                made.name,
                folder,
                build_id,
                task_id,
                tpl.id,
                template_tasks.len()
            );
        } else {
            bd_log!(
                info,
                "autonomy",
                "goal project: created {} folder={} build={} plan_task={}",
                made.name,
                folder,
                build_id,
                task_id
            );
        }
        let mut resp = json!({
            "ok": true,
            "name": made.name,
            "path": folder,
            "project": made.name,
            "build": build,
            "task": task,
        });
        if let Some(tpl) = &template {
            resp["template"] = json!({"id": tpl.id, "name": tpl.name});
            resp["template_tasks"] = json!(template_tasks);
        }
        resp
    }

    /// `POST /ctl/build-create`: create a build plus its first plan task.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_build_create(
        &self,
        title: &str,
        goal: &str,
        folder: &str,
        project: &str,
        verify: &str,
        rounds: u32,
        review: bool,
        from_slot: Option<usize>,
    ) -> Value {
        if let Err(e) = self.plan_gate() {
            return err_json(&e);
        }
        let label = self.local_actor_label(from_slot);
        let title = redact_secrets(title);
        let goal = redact_secrets(goal);
        let project = redact_secrets(project);
        match crate::build::create(
            &title,
            &goal,
            folder,
            &project,
            verify,
            rounds,
            review,
            &label,
            now_ms(),
        ) {
            Ok((build, task)) => {
                self.mirror_bus(
                    "builds",
                    &Self::mirror_line(&[
                        &format!("build {} created", build.id),
                        &build.title,
                        &build.folder,
                    ]),
                );
                json!({"ok": true, "build": build, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// Create a build in an existing folder from a saved goal template and add
    /// the template tasks as pending work tasks on that build.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_build_from_template(
        &self,
        template_id: &str,
        folder: &str,
        raw_title: &str,
        raw_project: &str,
        raw_goal: &str,
        verify: &str,
        rounds: u32,
        review: bool,
        from_slot: Option<usize>,
    ) -> Value {
        if let Err(e) = self.plan_gate() {
            return err_json(&e);
        }
        let tpl = match crate::goal_templates::get(template_id) {
            Ok(t) => t,
            Err(e) => return err_json(&e),
        };
        let goal = if raw_goal.trim().is_empty() {
            tpl.goal.clone()
        } else {
            raw_goal.trim().to_string()
        };
        let title = if raw_title.trim().is_empty() {
            tpl.name.clone()
        } else {
            raw_title.trim().to_string()
        };
        let project_arg = raw_project.trim();
        let out = self.handle_build_create(
            &title,
            &goal,
            folder,
            project_arg,
            verify,
            rounds,
            review,
            from_slot,
        );
        if out.get("ok").and_then(|b| b.as_bool()) != Some(true) {
            return out;
        }
        let build = out.get("build").cloned().unwrap_or(Value::Null);
        let task = out.get("task").cloned().unwrap_or(Value::Null);
        let build_id = build.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let project = build
            .get("project")
            .and_then(|x| x.as_str())
            .unwrap_or(project_arg);
        let template_tasks = match self.add_goal_template_tasks(&tpl, &build, project, from_slot) {
            Ok(tasks) => tasks,
            Err(e) => {
                let msg = format!(
                    "build {} was created, but template tasks failed: {}",
                    build_id, e
                );
                bd_log!(info, "code", "build template failed: {}", msg);
                return err_json(&msg);
            }
        };
        bd_log!(
            info,
            "code",
            "build template: created folder={} build={} template={} template_tasks={}",
            folder,
            build_id,
            tpl.id,
            template_tasks.len()
        );
        json!({
            "ok": true,
            "build": build,
            "task": task,
            "template": {"id": tpl.id, "name": tpl.name},
            "template_tasks": template_tasks,
        })
    }

    fn add_goal_template_tasks(
        &self,
        tpl: &crate::goal_templates::GoalTemplate,
        build: &Value,
        project: &str,
        from_slot: Option<usize>,
    ) -> Result<Vec<Value>, String> {
        let build_id = build
            .get("id")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "new build has no id".to_string())?;
        let folder = build
            .get("folder")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        // Template work must wait until the plan task is done and verified, so
        // a second worker or a manual claim cannot start it during planning.
        let plan_id = build
            .get("plan_task_id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let mut added = Vec::new();
        for (i, title) in tpl.tasks.iter().enumerate() {
            let out = self.handle_task_add_full(
                title,
                &format!("From goal template {} ({})", tpl.name, tpl.id),
                project,
                from_slot,
                "normal",
                build_id,
                "build",
                &folder,
                "",
                &plan_id,
                &format!("goal-template:{}:{}:{}", tpl.id, build_id, i + 1),
            );
            if out.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                let err = out
                    .get("error")
                    .and_then(|x| x.as_str())
                    .unwrap_or("could not add template task");
                return Err(format!("task {}: {}", i + 1, err));
            }
            added.push(out.get("task").cloned().unwrap_or(Value::Null));
        }
        Ok(added)
    }

    /// `POST /ctl/build-list`: builds newest first with progress.
    pub fn handle_build_list(&self, status: Option<&str>) -> Value {
        let builds = crate::build::list_views(status);
        json!({"ok": true, "builds": builds})
    }

    /// `POST /ctl/build-status`: one build, its progress, and its tasks.
    pub fn handle_build_status(&self, id: &str) -> Value {
        let Some(build) = crate::build::get(id) else {
            return err_json("build not found");
        };
        let all = crate::autopilot::list(None, None);
        let tasks: Vec<crate::autopilot::Task> = all
            .iter()
            .filter(|t| t.build_id == build.id)
            .cloned()
            .collect();
        let progress = crate::build::progress(&build, &all);
        json!({"ok": true, "build": build, "progress": progress, "tasks": tasks})
    }

    /// Publish a closed build's result to a linked a2a thread when the build
    /// came from a2a. The saved report is written by `build` itself. Never
    /// blocks local closing.
    fn build_close_side_effects(&self, build: &crate::build::Build) {
        if build.source.starts_with("a2a:") {
            let tasks: Vec<crate::autopilot::Task> = crate::autopilot::list(None, None)
                .into_iter()
                .filter(|t| t.build_id == build.id)
                .collect();
            crate::a2a::publish_build_result_async(build.clone(), tasks);
        }
    }

    /// `POST /ctl/build-set`: pause, resume, or cancel a build.
    pub fn handle_build_set(&self, id: &str, action: &str) -> Value {
        if let Err(e) = self.plan_gate() {
            return err_json(&e);
        }
        match crate::build::set_status(id, action, now_ms()) {
            Ok(build) => {
                self.mirror_bus(
                    "builds",
                    &Self::mirror_line(&[
                        &format!("build {} {}", build.id, action.trim()),
                        &build.title,
                    ]),
                );
                if action.trim().eq_ignore_ascii_case("cancel") && build.status == "cancelled" {
                    self.build_close_side_effects(&build);
                }
                json!({"ok": true, "build": build})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/build-step`: advance build state machines, then run one
    /// pending verify command. Returns the primary action and event lines.
    pub fn handle_build_step(&self) -> Value {
        let _guard = self
            .build_step_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.handle_build_step_for(None)
    }

    pub(super) fn handle_build_step_for(&self, only: Option<&str>) -> Value {
        if let Err(e) = self.plan_gate() {
            return err_json(&e);
        }
        let now = now_ms();
        let only = only.map(str::trim).filter(|s| !s.is_empty());
        let mut events: Vec<String> = Vec::new();
        let mut last_build: Option<crate::build::Build> = None;
        let mut last_task: Option<crate::autopilot::Task> = None;
        let mut closed: Option<(crate::build::Build, &'static str)> = None;
        let mut reviewed: Option<(crate::build::Build, crate::autopilot::Task)> = None;
        let mut verify_action: Option<&'static str> = None;
        let mut output = String::new();

        for b in crate::build::list(Some("active")) {
            if let Some(want) = only
                && b.id != want
            {
                continue;
            }
            match crate::build::tick(&b.id, now) {
                Ok(t) => {
                    if let Some(task) = &t.created_task {
                        let line = format!("build {} review task {} created", t.build.id, task.id);
                        events.push(line);
                        self.mirror_bus(
                            "builds",
                            &Self::mirror_line(&[
                                &format!("build {} review task created", t.build.id),
                                &t.build.title,
                                &task.title,
                            ]),
                        );
                        reviewed = Some((t.build.clone(), task.clone()));
                    } else if t.changed
                        && t.build.phase != b.phase
                        && !matches!(t.build.status.as_str(), "done" | "failed")
                    {
                        events.push(format!("build {} phase {}", t.build.id, t.build.phase));
                    }
                    if t.build.status != b.status
                        && matches!(t.build.status.as_str(), "done" | "failed")
                    {
                        let status = if t.build.status == "done" {
                            "done"
                        } else {
                            "failed"
                        };
                        let line = format!("build {} {}", t.build.id, status);
                        events.push(line);
                        self.mirror_bus(
                            "builds",
                            &Self::mirror_line(&[
                                &format!("build {} {}", t.build.id, status),
                                &t.build.title,
                                &t.build.result,
                            ]),
                        );
                        self.build_close_side_effects(&t.build);
                        closed = Some((t.build.clone(), status));
                    }
                    if t.created_task.is_none() && !t.note.is_empty() && !events.contains(&t.note) {
                        events.push(t.note.clone());
                    }
                    if t.changed || t.created_task.is_some() {
                        last_build = Some(t.build);
                    }
                }
                Err(e) => events.push(format!("build {} tick error: {}", b.id, e)),
            }
        }

        // Run at most one verify command for an active build (or a normal task
        // with no build). The build must still be active.
        let candidates = crate::autopilot::list(Some("verifying"), None);
        for task in candidates {
            if task.check_state != "pending" || task.verify.trim().is_empty() {
                continue;
            }
            let build = if task.build_id.is_empty() {
                None
            } else {
                match crate::build::get(&task.build_id) {
                    Some(b) if b.status == "active" => Some(b),
                    _ => continue,
                }
            };
            if let Some(want) = only
                && let Some(b) = &build
                && b.id != want
            {
                continue;
            }
            let outcome = crate::build::run_verify(
                &task.verify,
                &task.folder,
                crate::build::VERIFY_TIMEOUT_MS,
            );
            let updated = if outcome.ok {
                crate::autopilot::verify_pass(&task.id, &outcome.output, now)
            } else {
                crate::autopilot::verify_fail(&task.id, &outcome.output, now)
            };
            match updated {
                Ok(done_task) => {
                    let label = if outcome.ok {
                        "verified"
                    } else {
                        "verify failed"
                    };
                    let action = if outcome.ok {
                        "verified"
                    } else {
                        "verify_failed"
                    };
                    events.push(format!("task {} {}", done_task.id, label));
                    self.mirror_bus(
                        "tasks",
                        &Self::mirror_line(&[
                            &format!("task {} {}", done_task.id, label),
                            &done_task.title,
                            &done_task.check,
                        ]),
                    );
                    bd_log!(
                        info,
                        "build",
                        "task {} {} ({}): {}",
                        done_task.id,
                        label,
                        done_task.title,
                        crate::control::truncate_chars(&outcome.output, 120)
                    );
                    verify_action = Some(action);
                    output = truncate_chars(&outcome.output, 300);
                    last_task = Some(done_task.clone());
                    if matches!(done_task.status.as_str(), "done" | "failed")
                        && done_task.source.starts_with("a2a:")
                    {
                        crate::a2a::publish_task_result_async(done_task.clone());
                    }
                    if let Some(b) = build {
                        match crate::build::tick(&b.id, now) {
                            Ok(t) => {
                                if let Some(rt) = &t.created_task {
                                    events.push(format!(
                                        "build {} review task {} created",
                                        t.build.id, rt.id
                                    ));
                                    self.mirror_bus(
                                        "builds",
                                        &Self::mirror_line(&[
                                            &format!("build {} review task created", t.build.id),
                                            &t.build.title,
                                            &rt.title,
                                        ]),
                                    );
                                    reviewed = Some((t.build.clone(), rt.clone()));
                                }
                                if t.build.status != b.status
                                    && matches!(t.build.status.as_str(), "done" | "failed")
                                {
                                    let status = if t.build.status == "done" {
                                        "done"
                                    } else {
                                        "failed"
                                    };
                                    events.push(format!("build {} {}", t.build.id, status));
                                    self.mirror_bus(
                                        "builds",
                                        &Self::mirror_line(&[
                                            &format!("build {} {}", t.build.id, status),
                                            &t.build.title,
                                            &t.build.result,
                                        ]),
                                    );
                                    self.build_close_side_effects(&t.build);
                                    closed = Some((t.build.clone(), status));
                                }
                                if t.created_task.is_none()
                                    && !t.note.is_empty()
                                    && !events.contains(&t.note)
                                {
                                    events.push(t.note.clone());
                                }
                                last_build = Some(t.build);
                            }
                            Err(e) => {
                                events.push(format!("build {} tick error: {}", b.id, e));
                            }
                        }
                    }
                    break;
                }
                Err(e) => events.push(format!("task {} verify update failed: {}", task.id, e)),
            }
        }

        let action: &str = if let Some(a) = verify_action {
            a
        } else if let Some((b, a)) = &closed {
            last_build = Some(b.clone());
            a
        } else if let Some((b, t)) = &reviewed {
            last_build = Some(b.clone());
            last_task = Some(t.clone());
            "review"
        } else {
            "idle"
        };
        let mut out = json!({"ok": true, "action": action, "events": events});
        if let Some(b) = last_build {
            out["build"] = json!(b);
        }
        if let Some(t) = last_task {
            out["task"] = json!(t);
        }
        if !output.is_empty() {
            out["output"] = json!(output);
        }
        out
    }

    /// Run one build step on a background thread. Throttled to about one run
    /// per 1.2 s, and only one thread at a time. Returns true when spawned.
    pub fn build_step_in_background(self: &Arc<Self>) -> bool {
        let now = now_ms();
        // A quiet board has nothing to step: check less often than the 1.2 s
        // cadence so the idle app does not scan task/build files every tick.
        let gap = if self.build_idle.load(Ordering::Relaxed) {
            4_000
        } else {
            1_200
        };
        if now.saturating_sub(self.build_last_ms.load(Ordering::Relaxed)) < gap {
            return false;
        }
        if self.build_inflight.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.build_last_ms.store(now, Ordering::Relaxed);
        let ctl = self.clone();
        thread::spawn(move || {
            let out = ctl.handle_build_step();
            let action = out.get("action").and_then(|x| x.as_str()).unwrap_or("idle");
            ctl.build_idle.store(action == "idle", Ordering::Relaxed);
            if action != "idle" {
                let events = out
                    .get("events")
                    .and_then(|x| x.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str())
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
                    .unwrap_or_default();
                bd_log!(info, "build", "step {}: {}", action, events);
            }
            ctl.build_inflight.store(false, Ordering::Release);
        });
        true
    }

    /// `POST /ctl/a2a-import`: import open asks/tasks as autopilot tasks.
    pub fn handle_a2a_import(&self) -> Value {
        match crate::a2a::import_open_work(now_ms()) {
            Ok(tasks) => {
                for task in &tasks {
                    self.mirror_bus(
                        "tasks",
                        &Self::mirror_line(&[
                            &format!("task {} added", task.id),
                            "a2a",
                            &task.title,
                        ]),
                    );
                }
                json!({"ok": true, "imported": tasks.len(), "tasks": tasks})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/a2a-publish`: publish one finished task result, or a linked
    /// build summary, to its a2a thread.
    pub fn handle_a2a_publish(&self, id: &str) -> Value {
        let id = id.trim();
        let all = crate::autopilot::list(None, None);
        if let Some(task) = all.iter().find(|t| t.id == id) {
            return match crate::a2a::publish_task_result(task) {
                Ok(Some(result)) => json!({"ok": true, "result": result}),
                Ok(None) => err_json("task is not finished or has no a2a source"),
                Err(e) => err_json(&e),
            };
        }
        if let Some(build) = crate::build::get(id) {
            let tasks: Vec<crate::autopilot::Task> =
                all.into_iter().filter(|t| t.build_id == build.id).collect();
            return match crate::a2a::publish_build_result(&build, &tasks) {
                Ok(Some(result)) => json!({"ok": true, "result": result}),
                Ok(None) => err_json("build is not finished or has no a2a source"),
                Err(e) => err_json(&e),
            };
        }
        err_json("task or build not found")
    }

    /// `POST /ctl/build-report`: return the build Markdown report and refresh
    /// the saved copy under `<buffdeck_home>/builds/<id>.md`.
    pub fn handle_build_report(&self, id: &str) -> Value {
        let id = id.trim();
        if id.is_empty() {
            return err_json("missing build id");
        }
        match crate::build::report_for(id) {
            Ok(markdown) => match crate::build::write_report_for(id) {
                Ok(path) => json!({
                    "ok": true,
                    "markdown": markdown,
                    "path": path.to_string_lossy().to_string()
                }),
                Err(e) => err_json(&e),
            },
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/a2a-build`: turn an open a2a ask/task into a linked build.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_a2a_build(
        &self,
        msg_id: &str,
        folder: &str,
        verify: &str,
        rounds: u32,
        review: bool,
    ) -> Value {
        if let Err(e) = self.plan_gate() {
            return err_json(&e);
        }
        match crate::a2a::create_build_from_message(
            msg_id,
            folder,
            verify,
            rounds,
            review,
            now_ms(),
        ) {
            Ok((build, task)) => {
                self.mirror_bus(
                    "builds",
                    &Self::mirror_line(&[
                        &format!("build {} created from a2a", build.id),
                        &build.title,
                        &build.folder,
                    ]),
                );
                json!({"ok": true, "build": build, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// Import open a2a asks/tasks on a background thread. Throttled to about
    /// one run per 5 s, and only one thread at a time. Returns true when
    /// spawned.
    pub fn a2a_import_in_background(self: &Arc<Self>) -> bool {
        let now = now_ms();
        if now.saturating_sub(self.a2a_last_ms.load(Ordering::Relaxed)) < 5000 {
            return false;
        }
        if self.a2a_inflight.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.a2a_last_ms.store(now, Ordering::Relaxed);
        let ctl = self.clone();
        thread::spawn(move || {
            let out = ctl.handle_a2a_import();
            if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                let n = out.get("imported").and_then(|n| n.as_u64()).unwrap_or(0);
                if n > 0 {
                    bd_log!(info, "a2a", "auto-imported {} task(s)", n);
                }
            } else {
                let err = out
                    .get("error")
                    .and_then(|x| x.as_str())
                    .unwrap_or("import failed");
                bd_log!(error, "a2a", "auto-import failed: {}", err);
            }
            ctl.a2a_inflight.store(false, Ordering::Release);
        });
        true
    }
}
