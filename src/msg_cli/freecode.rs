//! `buffdeck-msg freecode ...`: read-only freecode (`freecode.sh`) status,
//! projects and sessions. Reads local files directly, so it works even when
//! BuffDeck is closed.

use crate::freecode::{self, FreecodeData};
use crate::util::{fmt_ago, one_line};
use serde_json::json;

#[derive(Debug, PartialEq, Eq)]
enum Sub {
    Status,
    Projects,
    Sessions,
    Help,
    Unknown(String),
}

#[derive(Debug, PartialEq, Eq)]
struct Args {
    sub: Sub,
    json: bool,
}

fn parse_args(rest: &[String]) -> Args {
    let mut sub = Sub::Status;
    let mut json = false;
    let mut seen_sub = false;
    for raw in rest {
        let a = raw.trim();
        match a {
            "--json" | "-j" => json = true,
            "-h" | "--help" | "help" => {
                if !seen_sub {
                    sub = Sub::Help;
                    seen_sub = true;
                }
            }
            "" => {}
            _ if a.starts_with('-') => {}
            _ => {
                if !seen_sub {
                    sub = match a.to_ascii_lowercase().as_str() {
                        "status" | "info" => Sub::Status,
                        "projects" | "project" => Sub::Projects,
                        "sessions" | "chats" | "conversations" => Sub::Sessions,
                        other => Sub::Unknown(other.to_string()),
                    };
                    seen_sub = true;
                }
            }
        }
    }
    Args { sub, json }
}

const HELP: &str = "usage: buffdeck-msg freecode [status|projects|sessions] [--json]
  status    read-only freecode.sh summary: data found, CLI on PATH, account, usage
  projects  local freecode projects with session counts and last activity
  sessions  recent freecode sessions with changed files
Reads local files only; works when BuffDeck is closed. Never signs in or writes.";

/// `buffdeck-msg freecode ...` entry point.
pub(super) fn freecode_cli(rest: &[String]) -> i32 {
    let args = parse_args(rest);
    match &args.sub {
        Sub::Help => {
            println!("{HELP}");
            0
        }
        Sub::Unknown(other) => {
            eprintln!("buffdeck-msg: unknown freecode subcommand '{other}'");
            eprintln!("{HELP}");
            1
        }
        _ => {
            let data = freecode::read_freecode_data();
            let cli = freecode::cli_present();
            let out = match &args.sub {
                Sub::Status => render_status(&data, cli, args.json),
                Sub::Projects => render_projects(&data, args.json),
                Sub::Sessions => render_sessions(&data, args.json),
                Sub::Help | Sub::Unknown(_) => unreachable!(),
            };
            println!("{out}");
            0
        }
    }
}

fn render_status(data: &FreecodeData, cli: bool, json: bool) -> String {
    if json {
        return serde_json::to_string_pretty(&json!({
            "engine": freecode::ENGINE,
            "label": freecode::LABEL,
            "found": data.found,
            "cli_present": cli,
            "project_count": data.projects.len(),
            "session_count": data.sessions.len(),
            "account": data.account,
            "usage": data.usage,
            "roots": data.roots,
            "notes": data.notes,
        }))
        .unwrap_or_else(|_| "{}".into());
    }
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("{} reader (read-only)", freecode::LABEL));
    if data.found {
        lines.push(format!(
            "data: found · {} project(s) · {} session(s) · {} file(s)",
            data.projects.len(),
            data.sessions.len(),
            data.roots.len()
        ));
    } else {
        lines.push("data: not found".into());
    }
    lines.push(format!(
        "cli: {}",
        if cli { "on PATH" } else { "not on PATH" }
    ));
    match &data.account {
        Some(a) if a.logged_in => match &a.email {
            Some(email) => lines.push(format!("account: {email} · signed in ({})", a.source)),
            None => lines.push(format!("account: signed in, email unknown ({})", a.source)),
        },
        _ => lines.push("account: not signed in or not detected".into()),
    }
    if let Some(u) = &data.usage {
        let pct = u
            .window_pct_left
            .map(|p| format!("{p}% left"))
            .unwrap_or_else(|| "percent unknown".into());
        let reset = if u.resets_in.is_empty() {
            String::new()
        } else {
            format!(" · resets {}", u.resets_in)
        };
        lines.push(format!("usage: {pct}{reset} [{}]", u.raw));
    } else {
        lines.push("usage: unknown (not cached on disk)".into());
    }
    if !data.roots.is_empty() {
        lines.push(format!("roots: {}", data.roots.join("; ")));
    }
    for n in data.notes.iter().take(4) {
        lines.push(format!("note: {}", one_line(n, 200)));
    }
    if data.notes.len() > 4 {
        lines.push(format!("note: +{} more", data.notes.len() - 4));
    }
    lines.join("\n")
}

fn render_projects(data: &FreecodeData, json: bool) -> String {
    if json {
        return serde_json::to_string_pretty(&json!({
            "found": data.found,
            "projects": data.projects,
        }))
        .unwrap_or_else(|_| "{}".into());
    }
    if data.projects.is_empty() {
        return if data.found {
            format!(
                "No freecode projects found.{}",
                data.notes
                    .first()
                    .map(|n| format!(" ({})", one_line(n, 120)))
                    .unwrap_or_default()
            )
        } else {
            "No freecode data found on this PC.".into()
        };
    }
    let mut lines = vec![format!("freecode projects ({})", data.projects.len())];
    for p in &data.projects {
        let last = if p.last_ms > 0 {
            format!(" · {}", fmt_ago(p.last_ms))
        } else {
            String::new()
        };
        let path = if p.path.is_empty() {
            String::new()
        } else {
            format!("  {}", p.path)
        };
        lines.push(format!(
            "  {}  · {} session(s){last}{path}",
            one_line(&p.name, 60),
            p.session_count
        ));
    }
    lines.join("\n")
}

fn render_sessions(data: &FreecodeData, json: bool) -> String {
    if json {
        return serde_json::to_string_pretty(&json!({
            "found": data.found,
            "sessions": data.sessions,
        }))
        .unwrap_or_else(|_| "{}".into());
    }
    if data.sessions.is_empty() {
        return if data.found {
            format!(
                "No freecode sessions found.{}",
                data.notes
                    .first()
                    .map(|n| format!(" ({})", one_line(n, 120)))
                    .unwrap_or_default()
            )
        } else {
            "No freecode data found on this PC.".into()
        };
    }
    let mut lines = vec![format!("freecode sessions ({})", data.sessions.len())];
    for s in &data.sessions {
        let ago = if s.updated_ms > 0 {
            fmt_ago(s.updated_ms)
        } else {
            "time unknown".into()
        };
        let project = if s.project_path.is_empty() {
            String::new()
        } else {
            format!(" · {}", one_line(&s.project_path, 60))
        };
        let files = if s.changed.is_empty() {
            format!(" · {} file(s)", s.files_changed)
        } else {
            let names = s
                .changed
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let more = if s.files_changed as usize > 3 {
                format!(" +{}", s.files_changed.saturating_sub(3))
            } else {
                String::new()
            };
            format!(
                " · {}/{} changed: {names}{more}",
                s.changed.len(),
                s.files_changed
            )
        };
        let model = if s.model.is_empty() {
            String::new()
        } else {
            format!(" · {}", one_line(&s.model, 32))
        };
        let title = one_line(&s.title, 80);
        let status = one_line(&s.status, 16);
        lines.push(format!(
            "  {ago}  {title}  [{status}{project}{files}{model}]"
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::freecode::{FreecodeAccount, FreecodeProject, FreecodeSession, FreecodeUsage};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn sample_data() -> FreecodeData {
        FreecodeData {
            found: true,
            roots: vec!["/home/me/.freecode/native/data/opencode/opencode.db".into()],
            projects: vec![FreecodeProject {
                name: "Game".into(),
                path: "/home/me/game".into(),
                session_count: 2,
                last_ms: 1_700_000_000_000,
            }],
            sessions: vec![FreecodeSession {
                id: "s1".into(),
                title: "Build level".into(),
                project_path: "/home/me/game".into(),
                updated_ms: 1_700_000_000_000,
                status: "done".into(),
                model: "free-model".into(),
                files_changed: 5,
                changed: vec!["a.rs".into(), "b.rs".into()],
            }],
            usage: Some(FreecodeUsage {
                window_pct_left: Some(62),
                resets_in: "3h".into(),
                raw: "usage.json".into(),
            }),
            account: Some(FreecodeAccount {
                email: Some("me@example.com".into()),
                logged_in: true,
                source: "/home/me/.config/freecode/session.json".into(),
            }),
            notes: vec!["SQLite engine database found".into()],
        }
    }

    #[test]
    fn parses_subcommands_and_json_flag() {
        assert_eq!(
            parse_args(&args(&[])),
            Args {
                sub: Sub::Status,
                json: false
            }
        );
        assert_eq!(
            parse_args(&args(&["projects", "--json"])),
            Args {
                sub: Sub::Projects,
                json: true
            }
        );
        assert_eq!(
            parse_args(&args(&["--json", "SESSIONS"])),
            Args {
                sub: Sub::Sessions,
                json: true
            }
        );
        assert_eq!(parse_args(&args(&["chats"])).sub, Sub::Sessions);
        assert_eq!(parse_args(&args(&["help"])).sub, Sub::Help);
        assert_eq!(
            parse_args(&args(&["bogus"])).sub,
            Sub::Unknown("bogus".into())
        );
    }

    #[test]
    fn renders_status_text_and_json() {
        let d = sample_data();
        let text = render_status(&d, true, false);
        assert!(text.contains("freecode.sh reader"));
        assert!(text.contains("1 project(s) · 1 session(s)"));
        assert!(text.contains("cli: on PATH"));
        assert!(text.contains("account: me@example.com"));
        assert!(text.contains("usage: 62% left · resets 3h"));
        assert!(text.contains("note: SQLite engine database found"));

        let not_found = FreecodeData::default();
        let text = render_status(&not_found, false, false);
        assert!(text.contains("data: not found"));
        assert!(text.contains("cli: not on PATH"));
        assert!(text.contains("usage: unknown"));

        let v: serde_json::Value = serde_json::from_str(&render_status(&d, false, true)).unwrap();
        assert_eq!(v["engine"], "freecode");
        assert_eq!(v["label"], "freecode.sh");
        assert_eq!(v["found"], true);
        assert_eq!(v["cli_present"], false);
        assert_eq!(v["project_count"], 1);
        assert_eq!(v["account"]["email"], "me@example.com");
        assert_eq!(v["usage"]["window_pct_left"], 62);
    }

    #[test]
    fn renders_projects_and_sessions() {
        let d = sample_data();
        let projects = render_projects(&d, false);
        assert!(projects.contains("freecode projects (1)"));
        assert!(projects.contains("Game"));
        assert!(projects.contains("2 session(s)"));
        assert!(projects.contains("/home/me/game"));

        let sessions = render_sessions(&d, false);
        assert!(sessions.contains("freecode sessions (1)"));
        assert!(sessions.contains("Build level"));
        assert!(sessions.contains("2/5 changed: a.rs, b.rs"));
        assert!(sessions.contains("free-model"));

        let pj: serde_json::Value = serde_json::from_str(&render_projects(&d, true)).unwrap();
        assert_eq!(pj["projects"][0]["name"], "Game");
        let sj: serde_json::Value = serde_json::from_str(&render_sessions(&d, true)).unwrap();
        assert_eq!(sj["sessions"][0]["id"], "s1");

        let empty = render_projects(&FreecodeData::default(), false);
        assert_eq!(empty, "No freecode data found on this PC.");
        assert_eq!(render_sessions(&FreecodeData::default(), false), empty);
        let found_empty = render_sessions(&sample_data_without_sessions(), false);
        assert!(found_empty.starts_with("No freecode sessions found."));
    }

    fn sample_data_without_sessions() -> FreecodeData {
        let mut d = sample_data();
        d.sessions.clear();
        d.projects.clear();
        d
    }
}
