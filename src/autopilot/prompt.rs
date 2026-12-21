//! Prompts sent to an account that takes a dispatched task.

use super::types::{Task, one_line};

/// Prompt sent to an account that takes a dispatched task. It names the task
/// and the exact commands that close it.
#[cfg(test)]
pub fn task_prompt(t: &Task) -> String {
    task_prompt_with_memory(t, &[])
}

/// Like `task_prompt`, with up to three recent memory lines for context.
/// Build tasks also carry their folder, verify command, last verify failure,
/// and (for plan and review steps) the exact `buffdeck-msg` commands to use.
pub fn task_prompt_with_memory(t: &Task, memory: &[String]) -> String {
    let mut s = format!("Task {}: {}", t.id, t.title);
    if !t.detail.trim().is_empty() {
        s.push_str(&format!(". {}", t.detail.trim()));
    }
    if !t.folder.trim().is_empty() {
        s.push_str(&format!(". Work in folder: {}", t.folder.trim()));
    }
    if t.check_state == "failed" && !t.check.trim().is_empty() {
        s.push_str(&format!(
            ". The last verify run failed: {}",
            one_line(&t.check, 260)
        ));
    }
    if !memory.is_empty() {
        let ctx: Vec<String> = memory.iter().take(3).map(|m| one_line(m, 90)).collect();
        s.push_str(&format!(". Context from memory: {}", ctx.join(" | ")));
    }
    let verify_flag = if t.verify.trim().is_empty() {
        String::new()
    } else {
        format!(" --verify \"{}\"", one_line(&t.verify, 140))
    };
    match t.stage.as_str() {
        "plan" => {
            let build = if t.build_id.is_empty() {
                "this build".to_string()
            } else {
                format!("build {}", t.build_id)
            };
            s.push_str(&format!(
                ". This is the planning step for {}. Inspect the folder, make a short plan, and add 1-5 concrete tasks with: buffdeck-msg task add \"<title>\" --detail \"<what to do>\" --project \"{}\" --build {} --stage build --folder \"{}\"{} --after <task-id> (use --after to order dependent tasks; comma-separated task ids are allowed). Do not edit outside the folder. Then run: buffdeck-msg task done {} \"<one-line plan summary>\". If blocked, run: buffdeck-msg task fail {} \"<why>\".",
                build,
                t.project,
                if t.build_id.is_empty() {
                    "<build-id>"
                } else {
                    &t.build_id
                },
                t.folder,
                verify_flag,
                t.id,
                t.id
            ));
        }
        "review" => {
            let build = if t.build_id.is_empty() {
                "this build".to_string()
            } else {
                format!("build {}", t.build_id)
            };
            s.push_str(&format!(
                ". This is the review step for {}. Inspect the result against the goal, run the verify command yourself ({}), and fix small gaps. If more work is needed, add follow-up tasks with: buffdeck-msg task add \"<title>\" --detail \"<what to do>\" --project \"{}\" --build {} --stage build --folder \"{}\"{} --after <task-id>. If the detail lists failed tasks, reopen each one with buffdeck-msg task reopen <id>; a new fix task does not clear a failed task. Then run: buffdeck-msg task done {} \"<one-line review result>\". If blocked, run: buffdeck-msg task fail {} \"<why>\".",
                build,
                if t.verify.trim().is_empty() {
                    "if one is set"
                } else {
                    &t.verify
                },
                t.project,
                if t.build_id.is_empty() {
                    "<build-id>"
                } else {
                    &t.build_id
                },
                t.folder,
                verify_flag,
                t.id,
                t.id
            ));
        }
        _ => {
            s.push_str(". Do this task now. When done, run: buffdeck-msg task done ");
            s.push_str(&t.id);
            s.push_str(" \"<one-line result>\". If blocked, run: buffdeck-msg task fail ");
            s.push_str(&t.id);
            s.push_str(" \"<why>\".");
            if !t.verify.trim().is_empty() {
                s.push_str(&format!(
                    " BuffDeck runs this verify command automatically after you finish: {}.",
                    t.verify.trim()
                ));
            }
        }
    }
    s
}
