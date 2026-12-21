//! `buffdeck-msg freecode ...`: read-only freecode (`freecode.sh`) status,
//! projects and sessions, plus queued sends and handoffs for the real
//! interactive freecode CLI (CORE-9). Reads local files and writes only
//! BuffDeck's own queue file, so it works even when BuffDeck is closed.

use crate::freecode::{self, FreecodeAccount, FreecodeAccounts, FreecodeData};
use crate::freecode_pty::{self, FcMode};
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
       buffdeck-msg freecode send [--handoff] [--cwd DIR] <text...>
       buffdeck-msg freecode handoff [--cwd DIR] <text...>
       buffdeck-msg freecode jobs [--json] | cancel <id> | clear
  status    read-only freecode.sh summary: data found, CLI on PATH, account, usage
  projects  local freecode projects with session counts and last activity
  sessions  recent freecode sessions with changed files
  send      queue one prompt for the real freecode CLI in a PTY (types it, then Enter)
  handoff   load the text only; press Enter yourself in the WORKBENCH freecode terminal
  jobs      list queued and recent freecode jobs
  cancel    cancel one pending freecode job
  clear     remove finished freecode jobs from the queue file
Status reads local files only; send/handoff queue in BuffDeck's own freecode_jobs.json.
Never signs in or edits freecode files. Works when BuffDeck is closed.";

const QUEUE_HELP: &str = "usage: buffdeck-msg freecode send [--handoff] [--cwd DIR] <text...>
  --handoff  load the text only; you press Enter in the WORKBENCH freecode terminal
  --cwd DIR  project folder the freecode CLI starts in (default: current folder)
A running BuffDeck types queued jobs into the real interactive freecode CLI PTY.";

/// `buffdeck-msg freecode ...` entry point.
pub(super) fn freecode_cli(rest: &[String]) -> i32 {
    let first = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(
        first.as_str(),
        "send" | "handoff" | "jobs" | "queue" | "list" | "cancel" | "clear"
    ) {
        return freecode_queue_cli(rest);
    }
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
            let accounts = freecode::read_freecode_accounts();
            let cli = freecode::cli_present();
            let out = match &args.sub {
                Sub::Status => render_status(&data, &accounts, cli, args.json),
                Sub::Projects => render_projects(&data, args.json),
                Sub::Sessions => render_sessions(&data, args.json),
                Sub::Help | Sub::Unknown(_) => unreachable!(),
            };
            println!("{out}");
            0
        }
    }
}

/// Parsed `send`/`handoff` options and prompt text.
#[derive(Debug, PartialEq, Eq)]
struct SendArgs {
    handoff: bool,
    cwd: String,
    text: String,
}

/// Parse `send [--handoff] [--cwd DIR] <text...>`. Flags are accepted before
/// the first plain word; `--` ends flag parsing so prompt text keeps any word.
fn parse_send_args(rest: &[String], default_handoff: bool) -> Result<SendArgs, String> {
    let mut handoff = default_handoff;
    let mut cwd = String::new();
    let mut words: Vec<String> = Vec::new();
    let mut flags = true;
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i].trim();
        if flags && a == "--" {
            flags = false;
            i += 1;
            continue;
        }
        if flags && a == "--handoff" {
            handoff = true;
            i += 1;
            continue;
        }
        if flags && matches!(a, "--cwd" | "-C" | "--folder") {
            let Some(dir) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                return Err("buffdeck-msg: --cwd needs a folder path".into());
            };
            cwd = dir.to_string();
            i += 2;
            continue;
        }
        if !a.is_empty() {
            words.push(a.to_string());
        }
        flags = false;
        i += 1;
    }
    let text = words.join(" ");
    if text.trim().is_empty() {
        return Err("missing freecode text".into());
    }
    Ok(SendArgs { handoff, cwd, text })
}

/// `buffdeck-msg freecode send|handoff|jobs|cancel|clear`.
fn freecode_queue_cli(rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let now = crate::util::now_ms();
    match sub.as_str() {
        "send" | "handoff" => {
            let parsed = match parse_send_args(&rest[1..], sub == "handoff") {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {e}");
                    eprintln!("{QUEUE_HELP}");
                    return 1;
                }
            };
            if freecode::cli_path().is_none() {
                eprintln!(
                    "buffdeck-msg: freecode CLI not found on PATH (the Desktop app alone cannot take sends; install freecode-sh)"
                );
                return 1;
            }
            let cwd = if parsed.cwd.is_empty() {
                std::env::current_dir()
                    .ok()
                    .filter(|p| p.is_dir())
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default()
            } else {
                parsed.cwd.clone()
            };
            let mode = if parsed.handoff {
                FcMode::Handoff
            } else {
                FcMode::Send
            };
            match freecode_pty::enqueue(mode, &cwd, &parsed.text, now) {
                Ok(job) => {
                    let folder = if cwd.is_empty() {
                        "the current project folder".to_string()
                    } else {
                        cwd
                    };
                    println!(
                        "freecode job {} queued ({}) for {}.",
                        job.id,
                        mode.as_str(),
                        one_line(&folder, 120)
                    );
                    println!(
                        "A running BuffDeck types it into the real freecode CLI PTY. Note: {}",
                        freecode_pty::TERMS_NOTE
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {e}");
                    1
                }
            }
        }
        "jobs" | "queue" | "list" => {
            let json = rest
                .iter()
                .skip(1)
                .any(|a| matches!(a.trim(), "--json" | "-j"));
            let jobs = freecode_pty::jobs();
            let pending = jobs.iter().filter(|j| j.is_pending()).count();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "pending": pending,
                        "jobs": jobs,
                    }))
                    .unwrap_or_else(|_| "{}".into())
                );
                return 0;
            }
            println!(
                "freecode jobs: {} pending · {} kept (real CLI PTY; no wrapper or API)",
                pending,
                jobs.len()
            );
            if jobs.is_empty() {
                println!("no freecode jobs yet. Use: buffdeck-msg freecode send \"run the tests\"");
                return 0;
            }
            for j in jobs.iter().rev() {
                let note = if j.note.is_empty() {
                    String::new()
                } else {
                    format!("  [{}]", one_line(&j.note, 80))
                };
                println!(
                    "  {}  {}  {}  {}{}",
                    j.id,
                    j.status,
                    j.mode,
                    one_line(&j.text, 100),
                    note
                );
            }
            0
        }
        "cancel" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg freecode cancel <id>");
                return 1;
            };
            if freecode_pty::cancel(id, now) {
                println!("freecode job {id} cancelled.");
                0
            } else {
                eprintln!("buffdeck-msg: no pending freecode job '{id}'");
                1
            }
        }
        "clear" => {
            let removed = freecode_pty::clear_finished();
            println!("removed {removed} finished freecode job(s).");
            0
        }
        _ => {
            eprintln!("buffdeck-msg: unknown freecode subcommand '{sub}'");
            eprintln!("{QUEUE_HELP}");
            1
        }
    }
}

fn surface_text(name: &str, list: &[FreecodeAccount]) -> String {
    let signed: Vec<&FreecodeAccount> = list.iter().filter(|a| a.logged_in).collect();
    if signed.is_empty() {
        return if name == "web" {
            "web: unknown (the website keeps no sign-in file on this PC)".into()
        } else {
            format!("{name}: not signed in")
        };
    }
    let who: Vec<String> = signed
        .iter()
        .map(
            |a| match a.email.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
                Some(e) => e.to_string(),
                None => "email unknown".into(),
            },
        )
        .collect();
    format!("{name}: signed in · {}", who.join(" + "))
}

fn render_status(
    data: &FreecodeData,
    accounts: &FreecodeAccounts,
    cli: bool,
    json: bool,
) -> String {
    if json {
        return serde_json::to_string_pretty(&json!({
            "engine": freecode::ENGINE,
            "label": freecode::LABEL,
            "found": data.found,
            "cli_present": cli,
            "project_count": data.projects.len(),
            "session_count": data.sessions.len(),
            "account": data.account,
            "accounts": {
                "desktop": accounts.desktop,
                "cli": accounts.cli,
                "web": accounts.web,
            },
            "account_warning": freecode::accounts_warning(accounts),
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
    lines.push(surface_text("desktop", &accounts.desktop));
    lines.push(surface_text("cli", &accounts.cli));
    lines.push(surface_text("web", &accounts.web));
    if let Some(w) = freecode::accounts_warning(accounts) {
        lines.push(format!("warning: {w}"));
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
    use crate::freecode::{
        FreecodeAccount, FreecodeAccounts, FreecodeProject, FreecodeSession, FreecodeUsage,
    };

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
    fn parses_send_and_handoff_args() {
        let a = parse_send_args(
            &args(&["--handoff", "--cwd", "/proj", "fix", "the", "build"]),
            false,
        )
        .unwrap();
        assert_eq!(
            a,
            SendArgs {
                handoff: true,
                cwd: "/proj".into(),
                text: "fix the build".into()
            }
        );
        // Flags after the first plain word stay prompt text.
        let a = parse_send_args(&args(&["run", "--cwd", "now"]), false).unwrap();
        assert_eq!(
            a,
            SendArgs {
                handoff: false,
                cwd: String::new(),
                text: "run --cwd now".into()
            }
        );
        // The `handoff` alias defaults to handoff mode.
        let a = parse_send_args(&args(&["write a plan"]), true).unwrap();
        assert!(a.handoff);
        assert_eq!(a.text, "write a plan");
        assert!(parse_send_args(&args(&["--handoff"]), false).is_err());
        assert!(parse_send_args(&args(&["--cwd"]), false).is_err());
        assert!(HELP.contains("freecode send"));
        assert!(QUEUE_HELP.contains("--handoff"));
    }

    fn sample_accounts() -> FreecodeAccounts {
        FreecodeAccounts {
            desktop: vec![FreecodeAccount {
                email: Some("me@example.com".into()),
                logged_in: true,
                source: "/x/desktop/session.json".into(),
            }],
            cli: vec![],
            web: vec![],
            roots: vec![],
            notes: vec![],
        }
    }

    #[test]
    fn renders_status_text_and_json() {
        let d = sample_data();
        let a = sample_accounts();
        let text = render_status(&d, &a, true, false);
        assert!(text.contains("freecode.sh reader"));
        assert!(text.contains("1 project(s) · 1 session(s)"));
        assert!(text.contains("cli: on PATH"));
        assert!(text.contains("account: me@example.com"));
        assert!(text.contains("desktop: signed in · me@example.com"));
        assert!(text.contains("cli: not signed in"));
        assert!(text.contains("web: unknown"));
        assert!(!text.contains("warning:"));
        assert!(text.contains("usage: 62% left · resets 3h"));
        assert!(text.contains("note: SQLite engine database found"));

        let not_found = FreecodeData::default();
        let text = render_status(&not_found, &FreecodeAccounts::default(), false, false);
        assert!(text.contains("data: not found"));
        assert!(text.contains("cli: not on PATH"));
        assert!(text.contains("usage: unknown"));

        let v: serde_json::Value =
            serde_json::from_str(&render_status(&d, &a, false, true)).unwrap();
        assert_eq!(v["engine"], "freecode");
        assert_eq!(v["label"], "freecode.sh");
        assert_eq!(v["found"], true);
        assert_eq!(v["cli_present"], false);
        assert_eq!(v["project_count"], 1);
        assert_eq!(v["account"]["email"], "me@example.com");
        assert_eq!(v["accounts"]["desktop"][0]["email"], "me@example.com");
        assert_eq!(v["accounts"]["cli"].as_array().unwrap().len(), 0);
        assert!(v["account_warning"].is_null());
        assert_eq!(v["usage"]["window_pct_left"], 62);

        // A different CLI account gives a warning line and JSON text.
        let mut mixed = sample_accounts();
        mixed.cli.push(FreecodeAccount {
            email: Some("other@example.com".into()),
            logged_in: true,
            source: "/x/terminal/session.json".into(),
        });
        let text = render_status(&d, &mixed, true, false);
        assert!(text.contains("warning: freecode account mismatch: desktop, cli"));
        assert!(!text.contains("other@example.com · warning"));
        let v: serde_json::Value =
            serde_json::from_str(&render_status(&d, &mixed, true, true)).unwrap();
        assert!(
            v["account_warning"]
                .as_str()
                .unwrap()
                .contains("one account on every surface")
        );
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
