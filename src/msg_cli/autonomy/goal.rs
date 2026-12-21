use crate::util::now_ms;
use serde_json::json;

/// Parse `goal template save <id> [--name <label>] --goal "<text>" [--task "<title>"]...`.
pub(in crate::msg_cli) fn parse_goal_template_save_args(
    args: &[String],
) -> Result<(String, String, String, Vec<String>), String> {
    let usage = || {
        "usage: buffdeck-msg goal template save <id> [--name <label>] --goal \"<text>\" [--task \"<title>\"]..."
            .to_string()
    };
    let mut id = String::new();
    let mut name = String::new();
    let mut goal: Option<String> = None;
    let mut tasks: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].trim();
        if arg.is_empty() {
            i += 1;
            continue;
        }
        let (key, val_opt) = match arg.split_once('=') {
            Some((k, v)) => (k, Some(v.trim().to_string())),
            None => (arg, None),
        };
        match key.to_ascii_lowercase().as_str() {
            "--name" | "-n" => {
                if !name.is_empty() {
                    return Err("give one template name with --name".into());
                }
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--name needs a label. {}", usage()));
                }
                name = val;
            }
            "--goal" | "-g" => {
                if goal.is_some() {
                    return Err("give one template goal with --goal".into());
                }
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--goal needs a short goal. {}", usage()));
                }
                goal = Some(val);
            }
            "--task" | "-t" => {
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--task needs a task title. {}", usage()));
                }
                tasks.push(val);
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "unknown goal template option '{}'. {}",
                    args[i],
                    usage()
                ));
            }
            _ => {
                if id.is_empty() {
                    id = arg.to_string();
                } else {
                    return Err(format!("unexpected argument '{}'. {}", args[i], usage()));
                }
            }
        }
        i += 1;
    }
    if id.is_empty() {
        return Err(format!("missing goal template id. {}", usage()));
    }
    let id = crate::goal_templates::normalize_id(&id)?;
    let Some(goal) = goal else {
        return Err(format!("missing --goal. {}", usage()));
    };
    Ok((id, name, goal, tasks))
}

/// `buffdeck-msg goal template list|save|rm`: local goal template store, works
/// even when BuffDeck is closed.
pub(in crate::msg_cli) fn goal_cli(rest: &[String]) -> i32 {
    let usage = || {
        eprintln!(
            "buffdeck-msg: usage: buffdeck-msg goal template list [--json] | save <id> [--name <label>] --goal \"<text>\" [--task \"<title>\"]... | rm <id>"
        );
    };
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if sub != "template" && sub != "templates" {
        eprintln!("buffdeck-msg: unknown goal command '{}'", sub);
        usage();
        return 1;
    }
    let action = rest
        .get(1)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_string());
    match action.as_str() {
        "" | "list" | "ls" | "show" => {
            let extra: Vec<&String> = rest[2..]
                .iter()
                .filter(|w| !w.trim().is_empty() && w.as_str() != "--json")
                .collect();
            if !extra.is_empty() {
                eprintln!(
                    "buffdeck-msg: unknown goal template list option '{}'",
                    extra[0]
                );
                usage();
                return 1;
            }
            let json_out = rest[2..].iter().any(|w| w == "--json");
            let list = crate::goal_templates::list();
            if json_out {
                let out = json!({"ok": true, "templates": list});
                println!(
                    "{}",
                    serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".into())
                );
            } else if list.is_empty() {
                println!("No goal templates.");
            } else {
                for t in &list {
                    println!(
                        "{}  {} — {} ({} {})",
                        t.id,
                        t.name,
                        t.goal,
                        t.tasks.len(),
                        if t.tasks.len() == 1 { "task" } else { "tasks" }
                    );
                }
            }
            0
        }
        "save" | "add" | "set" | "upsert" => {
            let (id, name, goal, tasks) = match parse_goal_template_save_args(&rest[2..]) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            match crate::goal_templates::save_template(&id, &name, &goal, &tasks, now_ms()) {
                Ok((tpl, created)) => {
                    println!(
                        "goal template {} {}: {} ({} {})",
                        if created { "saved" } else { "updated" },
                        tpl.id,
                        tpl.name,
                        tpl.tasks.len(),
                        if tpl.tasks.len() == 1 {
                            "task"
                        } else {
                            "tasks"
                        }
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "rm" | "remove" | "delete" => {
            let id = rest.get(2).map(|s| s.trim()).filter(|s| !s.is_empty());
            let Some(id) = id else {
                usage();
                return 1;
            };
            if rest.len() > 3 {
                usage();
                return 1;
            }
            match crate::goal_templates::normalize_id(id) {
                Ok(id) => match crate::goal_templates::remove(&id) {
                    Ok(true) => {
                        println!("goal template removed {}", id);
                        0
                    }
                    Ok(false) => {
                        eprintln!("buffdeck-msg: goal template '{}' not found", id);
                        1
                    }
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        1
                    }
                },
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        other => {
            eprintln!(
                "buffdeck-msg: unknown goal template action '{}' (use list|save|rm)",
                other
            );
            usage();
            1
        }
    }
}

/// Parse `autonomy goal <name> --idea "<short goal>" [--template <id>]`
/// (aliases: `--goal`, `--name`, `-n`, `-g`, `-t`; trailing words without
/// `--idea` become the goal). With `--template`, the goal is optional.
pub(in crate::msg_cli) fn parse_autonomy_goal_args(
    args: &[String],
) -> Result<(String, String, Option<String>), String> {
    let usage = || {
        "usage: buffdeck-msg autonomy goal <name> --idea \"<short goal>\" [--template <id>]"
            .to_string()
    };
    let mut name = String::new();
    let mut idea: Option<String> = None;
    let mut template: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].trim();
        if arg.is_empty() {
            i += 1;
            continue;
        }
        let (key, val_opt) = match arg.split_once('=') {
            Some((k, v)) => (k, Some(v.trim().to_string())),
            None => (arg, None),
        };
        match key.to_ascii_lowercase().as_str() {
            "--idea" | "--goal" | "-g" => {
                if idea.is_some() {
                    return Err("give one goal with --idea".into());
                }
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--idea needs a short goal. {}", usage()));
                }
                idea = Some(val);
            }
            "--template" | "-t" => {
                if template.is_some() {
                    return Err("give one goal template with --template".into());
                }
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--template needs a goal template id. {}", usage()));
                }
                template = Some(
                    crate::goal_templates::normalize_id(&val)
                        .map_err(|e| format!("autonomy goal: {}", e))?,
                );
            }
            "--name" | "-n" => {
                if !name.is_empty() {
                    return Err("give one project name".into());
                }
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--name needs a project name. {}", usage()));
                }
                name = val;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown goal option '{}'. {}", args[i], usage()));
            }
            _ => positional.push(arg.to_string()),
        }
        i += 1;
    }
    if name.is_empty() && !positional.is_empty() {
        name = positional.remove(0);
    }
    let goal = match &idea {
        Some(g) => {
            if !positional.is_empty() {
                return Err(format!(
                    "put the goal in --idea \"<text>\" (or leave --idea off and pass it as words). {}",
                    usage()
                ));
            }
            g.clone()
        }
        None if template.is_some() => {
            if !positional.is_empty() {
                return Err(format!(
                    "put the goal in --idea \"<text>\" when using --template with extra words. {}",
                    usage()
                ));
            }
            String::new()
        }
        None if !positional.is_empty() => positional.join(" "),
        None => String::new(),
    };
    if name.is_empty() {
        return Err(format!("missing project name. {}", usage()));
    }
    let name = crate::project::validate_name(&name).map_err(|e| format!("autonomy goal: {}", e))?;
    let goal = goal.trim();
    if goal.is_empty() && template.is_none() {
        return Err(format!("missing short goal. {}", usage()));
    }
    if goal.chars().count() > crate::project::GOAL_MAX_CHARS {
        return Err(format!(
            "goal is too long (max {} characters)",
            crate::project::GOAL_MAX_CHARS
        ));
    }
    Ok((name, goal.to_string(), template))
}
