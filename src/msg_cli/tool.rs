//! `buffdeck-msg tool|computer ...`: native tool loop and computer-use bridge CLI.

use serde_json::json;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ToolRunArgs {
    pub(super) project: Option<String>,
    pub(super) model: Option<String>,
    pub(super) base_url: Option<String>,
    pub(super) max_steps: usize,
    pub(super) allow_write: bool,
    pub(super) allow_shell: bool,
    pub(super) allow_computer: bool,
    pub(super) json: bool,
    pub(super) task: String,
}

const TOOL_RUN_USAGE: &str = "usage: buffdeck-msg tool run [--project DIR] [--model M] [--base-url URL] [--max-steps N] [--allow-write] [--allow-shell] [--allow-computer] [--json] <task...>";

fn parse_tool_run_args(args: &[String]) -> Result<ToolRunArgs, String> {
    let mut out = ToolRunArgs {
        project: None,
        model: None,
        base_url: None,
        max_steps: crate::toolcall::DEFAULT_MAX_STEPS,
        allow_write: false,
        allow_shell: false,
        allow_computer: false,
        json: false,
        task: String::new(),
    };
    let value_for = |flag: &str, i: &mut usize| -> Result<String, String> {
        *i += 1;
        args.get(*i)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{flag} needs a value. {TOOL_RUN_USAGE}"))
    };
    let mut task_words: Vec<String> = Vec::new();
    let mut options_done = false;
    let mut i = 0;
    while i < args.len() {
        let tok = args[i].as_str();
        if options_done {
            task_words.push(tok.to_string());
            i += 1;
            continue;
        }
        if tok == "--" {
            options_done = true;
            i += 1;
            continue;
        }
        let before_task = task_words.is_empty();
        match tok {
            "--project" => out.project = Some(value_for("--project", &mut i)?),
            "--model" => out.model = Some(value_for("--model", &mut i)?),
            "--base-url" => out.base_url = Some(value_for("--base-url", &mut i)?),
            "--max-steps" => {
                let raw = value_for("--max-steps", &mut i)?;
                let n: usize = raw
                    .parse()
                    .map_err(|_| format!("--max-steps needs a whole number 1..20, got '{raw}'"))?;
                if !(1..=20).contains(&n) {
                    return Err(format!("--max-steps must be between 1 and 20, got {n}"));
                }
                out.max_steps = n;
            }
            "--allow-write" => out.allow_write = true,
            "--allow-shell" => out.allow_shell = true,
            "--allow-computer" => out.allow_computer = true,
            "--json" => out.json = true,
            other if other.starts_with("--") && before_task => {
                return Err(format!("unknown option '{other}'. {TOOL_RUN_USAGE}"));
            }
            other => task_words.push(other.to_string()),
        }
        i += 1;
    }
    out.task = task_words.join(" ").trim().to_string();
    if out.task.is_empty() {
        return Err(format!("missing task. {TOOL_RUN_USAGE}"));
    }
    Ok(out)
}

pub(super) fn tool_cli(rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let usage = || {
        println!(
            "Native tool calling for BuffDeck (read-only by default; works with BuffDeck closed)"
        );
        println!("  buffdeck-msg tool list");
        println!("  {TOOL_RUN_USAGE}");
        println!(
            "  Default model: first zero-price tool-capable model on the Kilo gateway; --base-url uses a BYOK OpenAI-compatible endpoint (key in BUFFDECK_TOOL_API_KEY)."
        );
        println!(
            "  Safety: files stay inside --project; write/shell/computer need --allow-write/--allow-shell/--allow-computer."
        );
        println!(
            "  Privacy: --allow-computer sends each screenshot to the model provider; on the default gateway a model with no image input is refused once a screenshot is attached."
        );
    };
    match sub.as_str() {
        "" | "help" | "-h" | "--help" => {
            usage();
            0
        }
        "list" | "ls" => {
            for spec in crate::toolcall::tool_specs(true, true, true) {
                let first = spec.description.split('.').next().unwrap_or("").trim();
                println!("{:<20} {}", spec.name, first);
            }
            0
        }
        "run" => {
            let parsed = match parse_tool_run_args(&rest[1..]) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("buffdeck-msg: {e}");
                    return 1;
                }
            };
            let cfg = crate::toolcall::AgentConfig {
                model: parsed.model.clone().unwrap_or_default(),
                base_url: parsed.base_url.clone(),
                project: parsed
                    .project
                    .clone()
                    .map(std::path::PathBuf::from)
                    .unwrap_or_default(),
                allow_write: parsed.allow_write,
                allow_shell: parsed.allow_shell,
                allow_computer: parsed.allow_computer,
                max_steps: parsed.max_steps,
                ..Default::default()
            };
            match crate::toolcall::run_agent(&cfg, &parsed.task) {
                Ok(out) => {
                    for e in &out.tool_log {
                        eprintln!(
                            "step {} · {} · {} · {}",
                            e.step,
                            e.tool,
                            if e.ok { "ok" } else { "error" },
                            e.preview
                        );
                    }
                    if parsed.json {
                        println!(
                            "{}",
                            json!({
                                "ok": true,
                                "final_text": out.final_text,
                                "steps": out.steps,
                                "tool_log": crate::toolcall::tool_log_json(&out.tool_log),
                            })
                        );
                    } else {
                        println!("{}", out.final_text);
                    }
                    0
                }
                Err(e) => {
                    if parsed.json {
                        println!("{}", json!({"ok": false, "error": e}));
                    }
                    eprintln!("buffdeck-msg: {e}");
                    1
                }
            }
        }
        other => {
            eprintln!(
                "buffdeck-msg: unknown tool command '{other}' (use list or run). {TOOL_RUN_USAGE}"
            );
            1
        }
    }
}

pub(super) fn computer_cli(rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let usage = || {
        println!("Computer-use bridge (opt-in; nothing runs automatically)");
        println!("  buffdeck-msg computer status");
        println!("  buffdeck-msg computer screenshot");
        println!(
            "  buffdeck-msg computer click X Y | doubleclick X Y | move X Y | scroll X Y DY | type TEXT... | key COMBO"
        );
    };
    match sub.as_str() {
        "" | "help" | "-h" | "--help" => {
            usage();
            0
        }
        "status" => {
            let c = crate::computer::caps();
            println!("os: {}", c.os);
            println!("backend: {}", c.backend);
            println!("screenshot: {}", if c.screenshot { "yes" } else { "no" });
            println!("input: {}", if c.input { "yes" } else { "no" });
            0
        }
        "screenshot" => {
            let dir = crate::config::buffdeck_home().join("computer");
            match crate::computer::screenshot(&dir) {
                Ok(s) => {
                    println!(
                        "Screenshot saved: {} ({}x{}, {} bytes)",
                        s.path.display(),
                        s.width,
                        s.height,
                        s.bytes
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {e}");
                    1
                }
            }
        }
        other => match crate::computer::Action::parse(other, &rest[1..]) {
            Ok(action) => match crate::computer::perform(&action) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {e}");
                    1
                }
            },
            Err(e) => {
                eprintln!("buffdeck-msg: {e}");
                1
            }
        },
    }
}

#[cfg(test)]
mod tool_cli_tests {
    use super::*;
    use crate::msg_cli::help::TOOL_HELP;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn tool_help_lists_tool_and_computer_commands() {
        let help = TOOL_HELP.join("\n");
        assert!(help.contains("buffdeck-msg tool list"));
        assert!(help.contains("buffdeck-msg tool run"));
        assert!(help.contains("--allow-write"));
        assert!(help.contains("--allow-shell"));
        assert!(help.contains("--allow-computer"));
        assert!(help.contains("buffdeck-msg computer status"));
        assert!(help.contains("screenshot"));
        assert!(help.contains("key COMBO"));
        assert!(help.contains("sends screenshots to the model provider"));
        assert!(help.contains("no image input is refused"));
    }

    #[test]
    fn parse_tool_run_args_reads_flags_and_task() {
        let parsed = parse_tool_run_args(&args(&[
            "--project",
            "proj",
            "--model",
            "acme/tools:free",
            "--base-url",
            "http://127.0.0.1:1234/v1",
            "--max-steps",
            "3",
            "--allow-write",
            "--allow-shell",
            "--allow-computer",
            "--json",
            "fix",
            "the",
            "bug",
        ]))
        .unwrap();
        assert_eq!(parsed.project.as_deref(), Some("proj"));
        assert_eq!(parsed.model.as_deref(), Some("acme/tools:free"));
        assert_eq!(parsed.base_url.as_deref(), Some("http://127.0.0.1:1234/v1"));
        assert_eq!(parsed.max_steps, 3);
        assert!(parsed.allow_write && parsed.allow_shell && parsed.allow_computer && parsed.json);
        assert_eq!(parsed.task, "fix the bug");

        let after = parse_tool_run_args(&args(&["fix", "it", "--allow-shell", "--json"])).unwrap();
        assert!(after.allow_shell && after.json);
        assert_eq!(after.task, "fix it");

        let dashes = parse_tool_run_args(&args(&["--", "--weird", "task"])).unwrap();
        assert_eq!(dashes.task, "--weird task");

        let defaults = parse_tool_run_args(&args(&["do", "work"])).unwrap();
        assert_eq!(defaults.max_steps, crate::toolcall::DEFAULT_MAX_STEPS);
        assert!(
            defaults.project.is_none() && defaults.model.is_none() && defaults.base_url.is_none()
        );
        assert!(
            !defaults.allow_write
                && !defaults.allow_shell
                && !defaults.allow_computer
                && !defaults.json
        );

        let trailing_flag_like = parse_tool_run_args(&args(&["explain", "--verbose"])).unwrap();
        assert_eq!(trailing_flag_like.task, "explain --verbose");
    }

    #[test]
    fn parse_tool_run_args_rejects_bad_input() {
        assert!(parse_tool_run_args(&[]).is_err());
        assert!(parse_tool_run_args(&args(&["--allow-write"])).is_err());
        assert!(
            parse_tool_run_args(&args(&["--wat", "task"]))
                .unwrap_err()
                .contains("unknown option")
        );
        assert!(parse_tool_run_args(&args(&["--model"])).is_err());
        assert!(parse_tool_run_args(&args(&["--model", "", "task"])).is_err());
        assert!(parse_tool_run_args(&args(&["--max-steps", "0", "task"])).is_err());
        assert!(parse_tool_run_args(&args(&["--max-steps", "21", "task"])).is_err());
        assert!(parse_tool_run_args(&args(&["--max-steps", "many", "task"])).is_err());
    }

    #[test]
    fn tool_and_computer_cli_basics_do_not_run_tools() {
        assert_eq!(tool_cli(&args(&["help"])), 0);
        assert_eq!(tool_cli(&args(&["list"])), 0);
        assert_eq!(tool_cli(&args(&["bogus"])), 1);
        assert_eq!(tool_cli(&args(&["run"])), 1);
        assert_eq!(computer_cli(&args(&["help"])), 0);
        assert_eq!(computer_cli(&args(&["status"])), 0);
        assert_eq!(computer_cli(&args(&["click", "notanumber", "1"])), 1);
        assert_eq!(computer_cli(&args(&["fly"])), 1);
    }
}
