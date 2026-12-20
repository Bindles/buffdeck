//! `buffdeck-msg task ...`: task board commands.

use super::bus::take_flag;
use super::common::CtlEnv;
use super::common::ctl_request;
use crate::util::now_ms;
use serde_json::Value;
use serde_json::json;

pub(super) fn print_task_row(t: &Value) {
    let id = t.get("id").and_then(|x| x.as_str()).unwrap_or("?");
    let status = t.get("status").and_then(|x| x.as_str()).unwrap_or("?");
    let account = t.get("account").and_then(|x| x.as_str()).unwrap_or("");
    let project = t.get("project").and_then(|x| x.as_str()).unwrap_or("");
    let title = t.get("title").and_then(|x| x.as_str()).unwrap_or("");
    let priority = t
        .get("priority")
        .and_then(|x| x.as_str())
        .unwrap_or("normal");
    let build_id = t.get("build_id").and_then(|x| x.as_str()).unwrap_or("");
    let stage = t.get("stage").and_then(|x| x.as_str()).unwrap_or("");
    let verify = t.get("verify").and_then(|x| x.as_str()).unwrap_or("");
    let check_state = t.get("check_state").and_then(|x| x.as_str()).unwrap_or("");
    let acct = if account.is_empty() { "-" } else { account };
    let proj = if project.is_empty() { "-" } else { project };
    let pri = if priority == "normal" {
        String::new()
    } else {
        format!(" [{}]", priority)
    };
    let mut extra = String::new();
    if !build_id.is_empty() {
        extra.push_str(&format!(" [build {}/{}]", build_id, stage));
    }
    let deps: Vec<&str> = t
        .get("depends_on")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    if !deps.is_empty() {
        extra.push_str(&format!(" [after: {}]", deps.join(",")));
    }
    if !verify.is_empty() {
        let state = if check_state.is_empty() {
            "pending"
        } else {
            check_state
        };
        extra.push_str(&format!(" [verify: {}]", state));
    }
    let checks = t
        .get("checks")
        .and_then(|x| x.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    if checks > 0 {
        extra.push_str(&format!(" [checks {}]", checks));
    }
    println!(
        "[{}] {}{}{} {} {}: {}",
        id, status, pri, extra, acct, proj, title
    );
}

/// `buffdeck-msg task ...`: autopilot task list. Zero cost: file-only.
pub(super) fn task_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let call = |path: &str, body: &Value| -> Result<Value, i32> {
        match ctl_request(env, "POST", path, Some(&body.to_string()), 4000) {
            Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                Ok(v) => Ok(v),
                Err(_) => {
                    eprintln!("buffdeck-msg: bad response from BuffDeck");
                    Err(1)
                }
            },
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                Err(1)
            }
        }
    };
    let fail = |v: &Value, fallback: &str| -> i32 {
        eprintln!(
            "buffdeck-msg: {}",
            v.get("error").and_then(|x| x.as_str()).unwrap_or(fallback)
        );
        1
    };
    match sub.as_str() {
        "add" => {
            let (detail, words) = take_flag(&rest[1..], "--detail");
            let (project, words) = take_flag(&words, "--project");
            let (priority, words) = take_flag(&words, "--priority");
            let (build_id, words) = take_flag(&words, "--build");
            let (stage, words) = take_flag(&words, "--stage");
            let (folder, words) = take_flag(&words, "--folder");
            let (verify, words) = take_flag(&words, "--verify");
            let (after, words) = take_flag(&words, "--after");
            let title = words.join(" ");
            if title.trim().is_empty() {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg task add <title> [--detail <text>] [--project P] [--priority high|normal|low] [--build B] [--stage S] [--folder DIR] [--verify CMD] [--after ID,ID]"
                );
                return 1;
            }
            let body = json!({
                "title": title,
                "detail": detail.unwrap_or_default(),
                "project": project.unwrap_or_default(),
                "priority": priority.unwrap_or_else(|| "normal".into()),
                "build_id": build_id.unwrap_or_default(),
                "stage": stage.unwrap_or_default(),
                "folder": folder.unwrap_or_default(),
                "verify": verify.unwrap_or_default(),
                "after": after.unwrap_or_default(),
                "from_slot": from_slot
            });
            match call("/ctl/task-add", &body) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let id = v["task"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let title = v["task"]
                        .get("title")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    println!("task added {}: {}", id, title);
                    0
                }
                Ok(v) => fail(&v, "task add failed"),
                Err(c) => c,
            }
        }
        "" | "list" | "ls" => {
            let (status, words) = take_flag(&rest[1..], "--status");
            let (project, _) = take_flag(&words, "--project");
            let body = json!({"status": status, "project": project});
            match call("/ctl/task-list", &body) {
                Ok(v) => {
                    let tasks = v
                        .get("tasks")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if tasks.is_empty() {
                        println!("No tasks.");
                    }
                    for t in &tasks {
                        print_task_row(t);
                    }
                    0
                }
                Err(c) => c,
            }
        }
        "next" => {
            let raw = rest.iter().any(|w| w == "--json");
            match call("/ctl/task-next", &json!({})) {
                Ok(v) if raw => {
                    println!("{}", v);
                    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        0
                    } else {
                        fail(&v, "task next failed")
                    }
                }
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let task = &v["task"];
                    if task.is_null() {
                        println!("No pending tasks.");
                        return 0;
                    }
                    let id = task.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let acct = v.get("account").and_then(|x| x.as_str()).unwrap_or("?");
                    let title = task.get("title").and_then(|x| x.as_str()).unwrap_or("");
                    println!("claimed {} for {}: {}", id, acct, title);
                    0
                }
                Ok(v) => fail(&v, "task next failed"),
                Err(c) => c,
            }
        }
        "dispatch" => {
            let (to, _) = take_flag(&rest[1..], "--to");
            let body = json!({"to": to});
            match call("/ctl/task-dispatch", &body) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let task = &v["task"];
                    if task.is_null() {
                        println!("No pending tasks.");
                        return 0;
                    }
                    let id = task.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let acct = v.get("account").and_then(|x| x.as_str()).unwrap_or("?");
                    let title = task.get("title").and_then(|x| x.as_str()).unwrap_or("");
                    println!("dispatched {} to {}: {}", id, acct, title);
                    0
                }
                Ok(v) => fail(&v, "task dispatch failed"),
                Err(c) => c,
            }
        }
        "claim" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg task claim <id> <aN>");
                return 1;
            };
            let account = rest.get(2).map(|s| s.trim()).unwrap_or("");
            let body = json!({"id": id, "account": account});
            match call("/ctl/task-claim", &body) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let acct = v["task"]
                        .get("account")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    println!("claimed {} for {}", id, acct);
                    0
                }
                Ok(v) => fail(&v, "task claim failed"),
                Err(c) => c,
            }
        }
        "done" | "fail" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg task {} <id> [result]",
                    sub
                );
                return 1;
            };
            let result = rest[2.min(rest.len())..].join(" ");
            let path = if sub == "done" {
                "/ctl/task-done"
            } else {
                "/ctl/task-fail"
            };
            let body = json!({"id": id, "result": result, "from_slot": from_slot});
            match call(path, &body) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let pending = v.get("verify_pending").and_then(|b| b.as_bool()) == Some(true)
                        || v["task"].get("status").and_then(|x| x.as_str()) == Some("verifying");
                    if pending {
                        println!("task {} done (verify pending)", id);
                    } else {
                        println!("task {} {}", id, sub);
                    }
                    0
                }
                Ok(v) => fail(&v, "task update failed"),
                Err(c) => c,
            }
        }
        "reopen" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg task reopen <id>");
                return 1;
            };
            match call("/ctl/task-reopen", &json!({"id": id})) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    println!("task reopened {}", id);
                    0
                }
                Ok(v) => fail(&v, "task reopen failed"),
                Err(c) => c,
            }
        }
        "rm" | "remove" | "delete" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg task rm <id>");
                return 1;
            };
            match call("/ctl/task-rm", &json!({"id": id})) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    println!("task removed {}", id);
                    0
                }
                Ok(v) => fail(&v, "task rm failed"),
                Err(c) => c,
            }
        }
        "board" | "boards" => {
            let words: Vec<String> = rest.iter().skip(1).cloned().collect();
            let raw = words.iter().any(|w| w == "--json");
            let want_history = words.iter().any(|w| w == "--history");
            let flags: Vec<String> = words
                .iter()
                .filter(|w| *w != "--json" && *w != "--history")
                .cloned()
                .collect();
            let missing_project_value = flags.last().is_some_and(|w| w == "--project");
            let (project_raw, flags) = take_flag(&flags, "--project");
            if missing_project_value
                || project_raw.as_deref().is_some_and(|v| {
                    let t = v.trim();
                    t.is_empty() || t.starts_with("--")
                })
            {
                eprintln!("buffdeck-msg: --project needs a project name");
                return 1;
            }
            let missing_build_value = flags.last().is_some_and(|w| w == "--build");
            let (build_raw, _rest) = take_flag(&flags, "--build");
            if missing_build_value
                || build_raw.as_deref().is_some_and(|v| {
                    let t = v.trim();
                    t.is_empty() || t.starts_with("--")
                })
            {
                eprintln!("buffdeck-msg: --build needs a build id");
                return 1;
            }
            let body = json!({
                "pull": true,
                "project": project_raw.unwrap_or_default(),
                "build": build_raw.unwrap_or_default(),
                "history": want_history,
            })
            .to_string();
            match ctl_request(env, "POST", "/ctl/task-board", Some(&body), 8000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    if raw {
                        println!("{}", v);
                        return 0;
                    }
                    let home = v.get("home").and_then(|x| x.as_str()).unwrap_or("?");
                    println!("TASK BOARD · home {}", home);
                    if let Some(f) = v.get("filter") {
                        let p = f.get("project").and_then(|x| x.as_str()).unwrap_or("");
                        let b = f.get("build").and_then(|x| x.as_str()).unwrap_or("");
                        let mut parts = Vec::new();
                        if !p.is_empty() {
                            parts.push(format!("project {}", p));
                        }
                        if !b.is_empty() {
                            parts.push(format!("build {}", b));
                        }
                        if !parts.is_empty() {
                            println!("FILTER: {}", parts.join(" · "));
                        }
                    }
                    for (key, title) in [
                        ("waiting", "WAITING"),
                        ("running", "RUNNING"),
                        ("needs_you", "NEEDS YOU"),
                        ("done", "DONE"),
                    ] {
                        let list = v
                            .get("columns")
                            .and_then(|c| c.get(key))
                            .and_then(|x| x.as_array())
                            .cloned()
                            .unwrap_or_default();
                        println!("{} ({})", title, list.len());
                        for row in &list {
                            let id = row.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                            let rhome = row.get("home").and_then(|x| x.as_str()).unwrap_or("?");
                            let title = row.get("title").and_then(|x| x.as_str()).unwrap_or("");
                            let worker = row.get("worker").and_then(|x| x.as_str()).unwrap_or("");
                            let project = row.get("project").and_then(|x| x.as_str()).unwrap_or("");
                            let mut extra = Vec::new();
                            if !worker.is_empty() {
                                extra.push(format!("worker {}", worker));
                            }
                            if !project.is_empty() {
                                extra.push(project.to_string());
                            }
                            let tail = if extra.is_empty() {
                                String::new()
                            } else {
                                format!(" · {}", extra.join(" · "))
                            };
                            println!("  [{}] {} · {}{}", rhome, id, title, tail);
                        }
                    }
                    let claims = v
                        .get("claims")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    println!("CLAIMS ({})", claims.len());
                    let now = now_ms();
                    for c in &claims {
                        let path = c.get("path").and_then(|x| x.as_str()).unwrap_or("?");
                        let owner = c.get("owner").and_then(|x| x.as_str()).unwrap_or("?");
                        let until = c.get("until_ms").and_then(|x| x.as_i64()).unwrap_or(0);
                        let mins = ((until - now).max(0) + 59_999) / 60_000;
                        println!("  {} · {} · {}m", path, owner, mins);
                    }
                    if let Some(list) = v.get("history").and_then(|x| x.as_array()) {
                        println!("HISTORY · 24H+ ({})", list.len());
                        for row in list {
                            let id = row.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                            let title = row.get("title").and_then(|x| x.as_str()).unwrap_or("");
                            let status = row.get("status").and_then(|x| x.as_str()).unwrap_or("");
                            let project = row.get("project").and_then(|x| x.as_str()).unwrap_or("");
                            let updated =
                                row.get("updated_at").and_then(|x| x.as_i64()).unwrap_or(0);
                            println!(
                                "  [{}] {} · {} · {} · {}",
                                id,
                                title,
                                status,
                                if project.is_empty() {
                                    "no project"
                                } else {
                                    project
                                },
                                if updated > 0 {
                                    crate::util::fmt_ago(updated)
                                } else {
                                    "?".to_string()
                                }
                            );
                        }
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "assign" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg task assign <id> <PC>/aN");
                return 1;
            };
            let Some(worker) = rest.get(2).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg task assign <id> <PC>/aN");
                return 1;
            };
            let body = json!({"id": id, "worker": worker}).to_string();
            match ctl_request(env, "POST", "/ctl/task-assign", Some(&body), 8000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        let home = v.get("home").and_then(|x| x.as_str()).unwrap_or("");
                        let task = &v["task"];
                        let account = task
                            .get("account")
                            .and_then(|x| x.as_str())
                            .or_else(|| v.get("account").and_then(|x| x.as_str()))
                            .unwrap_or("?");
                        let title = task.get("title").and_then(|x| x.as_str()).unwrap_or("");
                        let label = if task
                            .get("account")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .contains('/')
                        {
                            task.get("account")
                                .and_then(|x| x.as_str())
                                .unwrap_or("?")
                                .to_string()
                        } else if home.is_empty() {
                            account.to_string()
                        } else {
                            format!("{}/{}", home, account)
                        };
                        println!("assigned {} to {}: {}", id, label, title);
                        0
                    } else {
                        fail(&v, "task assign failed")
                    }
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        other => {
            eprintln!("buffdeck-msg: unknown task command '{}'", other);
            eprintln!(
                "usage: buffdeck-msg task add <title> [--detail <text>] [--project P] [--priority high|normal|low] [--build B] [--stage S] [--folder DIR] [--verify CMD] [--after ID,ID] | list [--status S] [--project P] | next | dispatch [--to aN|provider|heavy|support] | claim <id> <aN> | done <id> [result] | fail <id> [result] | reopen <id> | rm <id> | board [--json] [--project P] [--build ID] [--history] | assign <id> <PC>/aN"
            );
            1
        }
    }
}
