use crate::app::AppView;
use crate::log::bd_log;
use crate::theme::pal;
use crate::util::one_line;

impl AppView {
    /// Apply a saved goal template on the autonomy card: fill the goal text
    /// with the template goal and prefill the project name when it is empty or
    /// still holds the previous template id. START FROM GOAL then creates the
    /// folder and build with the template tasks.
    pub fn autonomy_goal_template_use(
        &mut self,
        template_id: &str,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let tpl = match crate::goal_templates::get(template_id) {
            Ok(t) => t,
            Err(e) => {
                self.toast(format!("Goal template: {}", one_line(&e, 120)), pal().rose);
                cx.notify();
                return;
            }
        };
        let prev = self.autonomy_goal_template.trim().to_string();
        let name_now = self.input_text("autonomy-goal-name").trim().to_string();
        if name_now.is_empty() || (!prev.is_empty() && name_now == prev) {
            self.set_input_text("autonomy-goal-name", tpl.id.clone());
        }
        self.set_input_text("autonomy-goal-text", tpl.goal.clone());
        self.autonomy_goal_template = tpl.id.clone();
        self.toast(
            format!(
                "Template {} ready: edit the name or goal, then START FROM GOAL.",
                one_line(&tpl.name, 32)
            ),
            pal().cyan,
        );
        bd_log!(
            info,
            "autonomy",
            "goal template ui: selected id={} tasks={}",
            tpl.id,
            tpl.tasks.len()
        );
        cx.notify();
    }

    /// Drop the goal template selection without clearing the typed goal.
    pub fn autonomy_goal_template_clear(&mut self, cx: &mut gpui_kit::Context<Self>) {
        self.autonomy_goal_template.clear();
        self.toast(
            "Goal template cleared; START FROM GOAL uses the typed goal only.",
            pal().muted,
        );
        bd_log!(info, "autonomy", "goal template ui: cleared");
        cx.notify();
    }

    /// START FROM GOAL on the autonomy card: read the project name and short
    /// goal inputs, create the simple project folder under the chosen projects
    /// root, and start a build with its plan task through the shared control
    /// path. A selected goal template supplies an empty goal and adds its
    /// tasks to the build. Refuses bad names, existing folders, empty goals,
    /// missing templates, and PLAN mode.
    pub fn autonomy_goal_start(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let name = self.input_text("autonomy-goal-name").trim().to_string();
        let goal = self.input_text("autonomy-goal-text").trim().to_string();
        let template = self.autonomy_goal_template.trim().to_string();
        if name.is_empty() {
            self.toast("Type a project name for the goal.", pal().amber);
            cx.notify();
            return;
        }
        if goal.is_empty() && template.is_empty() {
            self.toast("Type a short goal for the build.", pal().amber);
            cx.notify();
            return;
        }
        self.autonomy_goal_apply(&name, &goal, &template, true, cx);
    }

    pub(super) fn autonomy_goal_apply(
        &mut self,
        name: &str,
        goal: &str,
        template: &str,
        clear_inputs: bool,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let template = template.trim();
        let out = if template.is_empty() {
            self.control.handle_goal_project(name, goal)
        } else {
            self.control
                .handle_goal_project_template(name, goal, template)
        };
        let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
        if ok {
            let pname = out.get("name").and_then(|x| x.as_str()).unwrap_or(name);
            let path = out.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let bid = out
                .get("build")
                .and_then(|b| b.get("id"))
                .and_then(|x| x.as_str())
                .unwrap_or("?");
            let tid = out
                .get("task")
                .and_then(|t| t.get("id"))
                .and_then(|x| x.as_str())
                .unwrap_or("?");
            let tpl_id = out
                .get("template")
                .and_then(|t| t.get("id"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let tpl_tasks = out
                .get("template_tasks")
                .and_then(|x| x.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            if clear_inputs {
                self.clear_input("autonomy-goal-name");
                self.clear_input("autonomy-goal-text");
                self.autonomy_goal_template.clear();
            }
            let tpl_bit = if tpl_id.is_empty() {
                String::new()
            } else {
                format!(" · template {} ({} tasks)", tpl_id, tpl_tasks)
            };
            let msg = format!(
                "Goal project created: {} at {} · build {} · plan task {}{}",
                pname, path, bid, tid, tpl_bit
            );
            self.autonomy_last_action = msg.clone();
            self.toast(
                format!("Created {} and started build {}.", one_line(pname, 40), bid),
                pal().lime,
            );
            self.auto_dispatch_next_ms = 0;
            bd_log!(
                info,
                "autonomy",
                "goal project ui: created {} build={} plan_task={} template={} template_tasks={}",
                pname,
                bid,
                tid,
                if tpl_id.is_empty() { "-" } else { tpl_id },
                tpl_tasks
            );
        } else {
            let err = out
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("goal project failed");
            let msg = format!("Goal project failed: {}", one_line(err, 140));
            self.autonomy_last_action = msg.clone();
            self.toast(format!("Goal project: {}", one_line(err, 120)), pal().rose);
        }
        self.publish_brain_status();
        cx.notify();
    }
}
