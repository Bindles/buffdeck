//! Helper CLI for `buffdeck-msg` (the `buffdeck msg ...` entry point).
//!
//! Reads the loopback control port and token from `ctl.env` and talks to the running
//! BuffDeck app over HTTP JSON. This lives apart from the router in `control.rs`.

use crate::config::MAX_PROFILES;
use crate::control::{
    DEFAULT_TIMEOUT_SECS, MAX_MESSAGE_CHARS, MAX_REPLY_CHARS, MAX_TIMEOUT_SECS, collapse_text,
    ctl_env_path, truncate_chars,
};
use crate::mailbox;
use crate::teams;
use crate::util::now_ms;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

// ------------------------------------------------------------------ helper CLI

struct CtlEnv {
    port: u16,
    token: String,
}

fn read_ctl_env() -> Result<CtlEnv, String> {
    let path = ctl_env_path();
    let text = fs::read_to_string(&path).map_err(|_| {
        format!(
            "BuffDeck is not running (missing {}). Start BuffDeck first.",
            crate::stats::shorten_path(&path.to_string_lossy())
        )
    })?;
    let mut port = 0u16;
    let mut token = String::new();
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("BUFFDECK_CTL_PORT=") {
            port = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("BUFFDECK_CTL_TOKEN=") {
            token = v.trim().to_string();
        }
    }
    if port == 0 || token.is_empty() {
        return Err("BuffDeck control file is incomplete. Restart BuffDeck.".into());
    }
    Ok(CtlEnv { port, token })
}

fn ctl_request(
    env: &CtlEnv,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout_ms: u64,
) -> Result<String, String> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], env.port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1200))
        .map_err(|_| "cannot connect to BuffDeck. Is BuffDeck running?".to_string())?;
    let wait = Duration::from_millis(timeout_ms + 10_000);
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(3000)));
    let body = body.unwrap_or("");
    let req = format!(
        "{} {} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-BuffDeck-Token: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        method,
        path,
        env.token,
        body.len(),
        body
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "bad response from BuffDeck".to_string())?;
    if !(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")) {
        // Error responses still carry a JSON body with a helpful message.
        if let Ok(v) = serde_json::from_str::<Value>(b.trim())
            && let Some(e) = v.get("error").and_then(|e| e.as_str())
        {
            return Err(e.to_string());
        }
        return Err(format!(
            "BuffDeck returned {}",
            head.lines().next().unwrap_or("an error")
        ));
    }
    Ok(b.trim().to_string())
}

/// True when a local control call failed before the app handled it (closed
/// app, stale ctl.env, or reset connection), so offline fallbacks are safe.
fn ctl_unreachable(e: &str) -> bool {
    e.starts_with("cannot connect")
        || e.starts_with("bad response from BuffDeck")
        || e.starts_with("cannot read")
        || e.contains("Connection refused")
        || e.contains("Connection reset")
        || e.contains("broken pipe")
}

/// Print a `/ctl/bus-pull` response (single peer or all peers) and return the
/// CLI exit code. Shared by `bus pull` and `mesh sync`.
fn report_bus_pull(v: &Value) -> i32 {
    if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
        eprintln!(
            "buffdeck-msg: {}",
            v.get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("bus pull failed")
        );
        return 1;
    }
    let mut errs = 0usize;
    if let Some(errors) = v.get("errors").and_then(|x| x.as_array()) {
        for e in errors {
            if let Some(s) = e.as_str() {
                eprintln!("buffdeck-msg: {}", s);
                errs += 1;
            }
        }
    }
    if let Some(results) = v.get("results").and_then(|x| x.as_array()) {
        if results.is_empty() {
            if errs == 0 {
                println!("No paired PCs to pull from.");
                return 0;
            }
            return 1;
        }
        for r in results {
            println!(
                "pulled {} events from {} (head {})",
                r.get("merged").and_then(|x| x.as_u64()).unwrap_or(0),
                r.get("peer").and_then(|x| x.as_str()).unwrap_or("?"),
                r.get("head").and_then(|x| x.as_u64()).unwrap_or(0)
            );
        }
        return 0;
    }
    println!(
        "pulled {} events from {} (head {})",
        v.get("merged").and_then(|x| x.as_u64()).unwrap_or(0),
        v.get("peer").and_then(|x| x.as_str()).unwrap_or("?"),
        v.get("head").and_then(|x| x.as_u64()).unwrap_or(0)
    );
    0
}

fn print_help() {
    println!("buffdeck-msg — send messages between agents on this PC and LAN PCs");
    println!();
    println!("usage:");
    println!(
        "  buffdeck-msg list                          show targets, pending, dropped and recent replies"
    );
    println!("  buffdeck-msg help                          show this help");
    println!(
        "  buffdeck-msg open-folder <folder>          open a folder in the next free BuffDeck account tab"
    );
    println!("  buffdeck-msg new-project <name> [--idea <text>] [--full] [--check]");
    println!(
        "                                             create a simple project folder (the folder is the project) and open it in BuffDeck; --full adds README/AGENTS/TODO + git; --check shows overlap + machine-fit checks only"
    );
    println!("  buffdeck-msg projmap                       open (or focus) the ProjMap app");
    println!(
        "  buffdeck-msg send-to-pc <path>             put a file or folder on the Lan Mouse shared clipboard for the other PC"
    );
    println!(
        "  buffdeck-msg brain status                  show the brain account, away state and prompt queue"
    );
    println!(
        "  buffdeck-msg brain on [auto|aN] | off      pick one signed-in account (auto = lowest usage today) as the brain (reserves its first extra chat)"
    );
    println!(
        "  buffdeck-msg brain start                   start or show the brain chat in <buffdeck-home>/brain"
    );
    println!("  buffdeck-msg brain ask <text>              send an instruction to the brain chat");
    println!(
        "  buffdeck-msg brain auto-dispatch on|off   let away/night mode send tasks to idle accounts on its own"
    );
    println!(
        "  buffdeck-msg brain away on | off           let the brain work by itself while you are away"
    );
    println!(
        "  buffdeck-msg brain idle | wake             pause or resume away ticks (the brain can call idle itself)"
    );
    println!(
        "  buffdeck-msg autonomy [status|on|off|run|limits|goal]   one-switch hands-free mode: brain, away ticks, AUTO-DISPATCH, build loop, a2a import; status shows the task board counts, limits and blockers"
    );
    println!(
        "  buffdeck-msg autonomy limits [--parallel 1..4] [--daily 1..999]   show or set the worker and daily dispatch caps"
    );
    println!(
        "  buffdeck-msg autonomy goal <name> --idea \"<short goal>\" [--template <id>]   create a simple project folder from a goal (or a saved goal template) and start a build with its plan task"
    );
    println!(
        "  buffdeck-msg goal template list [--json]     list saved goal templates (works when BuffDeck is closed)"
    );
    println!(
        "  buffdeck-msg goal template save <id> [--name <label>] --goal \"<text>\" [--task \"<title>\"]...   save or update a goal template (max 50; up to 12 tasks)"
    );
    println!("  buffdeck-msg goal template rm <id>          remove a saved goal template");
    println!(
        "  buffdeck-msg queue [list] [--tab N] [--json]   show the opt-in prompt queues (1-based tabs: a1=1, a2=2 …)"
    );
    println!("  buffdeck-msg queue on|off                  turn the opt-in prompt queue on or off");
    println!(
        "  buffdeck-msg queue add [--tab N] <text>     add a held prompt (--tab 1=a1, 2=a2, 5=a1 chat 2 …)"
    );
    println!(
        "  buffdeck-msg queue assist [--tab N] <text>  ask the brain to shape a rough prompt into queued prompts for that tab"
    );
    println!(
        "  buffdeck-msg queue edit|move|delete <id> ... | fix [id] | undo [id] | clear | pause | resume"
    );
    println!(
        "  buffdeck-msg mail send <target[,target...]> <text>   passive mail: no chat start, no prompt, no tokens on the target"
    );
    println!(
        "  buffdeck-msg mail read [--all] [--peek]    read unread mail for this account (marks it read)"
    );
    println!("  buffdeck-msg mail status                   show unread mail per account");
    println!(
        "  buffdeck-msg bus post <topic> <text>       post to the shared agent bus (all accounts and paired PCs)"
    );
    println!(
        "  buffdeck-msg bus read [--topic T] [--since N] [--limit N]   read bus events (zero cost)"
    );
    println!(
        "  buffdeck-msg bus wait [--topic T] [--since N] [--timeout N] block until a new event arrives (exit 2 on timeout)"
    );
    println!("  buffdeck-msg bus status                    show bus topics and head sequence");
    println!(
        "  buffdeck-msg mesh list                     show the 8 agent aliases (freebuff, opencode, kilo, antigravity, luna, local ...)"
    );
    println!(
        "  buffdeck-msg mesh send <to|all> <text>    send a zero-token note to another agent (syncs to paired PCs when BuffDeck runs)"
    );
    println!(
        "  buffdeck-msg mesh sync [<peer>]            pull LAN mesh and bus events from paired PCs (needs BuffDeck running)"
    );
    println!(
        "  buffdeck-msg mesh inbox [--peek]           read new notes for this agent (cursor moves; --peek keeps it)"
    );
    println!(
        "  buffdeck-msg mesh wait [--timeout N]       wait for the next note (exit 2 on timeout)"
    );
    println!("  buffdeck-msg phone    restricted SSH command for iPhone Shortcuts");
    println!(
        "  buffdeck-msg worker send [--pc NAME] <alias|heavy|support> <text>   queue a prompt for a non-Freebuff provider; --pc sends it to a paired PC (signed agent trust, BuffDeck running)"
    );
    println!(
        "  buffdeck-msg worker status [--pc NAME] | cancel [--pc NAME] <id> | clear   show, cancel, or clear worker jobs (--pc uses a paired PC; needs BuffDeck running)"
    );
    println!(
        "  buffdeck-msg handoff send [--from NAME] <text>         ask Freebuff to do a computer-use task (loads in the Freebuff chat composer)"
    );
    println!(
        "  buffdeck-msg handoff status | done <id> | cancel <id> | clear   show or close handoffs for Freebuff"
    );
    println!(
        "  buffdeck-msg bus pull [<peer>]             catch up on bus events from paired PCs (no peer = all)"
    );
    println!(
        "  buffdeck-msg coord claim|renew|status|release [--ttl N]   coordinator lease: one PC/brain in control"
    );
    println!(
        "  buffdeck-msg claim <path> [--note text] [--ttl N] [--owner NAME]   claim a file so two agents do not edit it at once"
    );
    println!("  buffdeck-msg claim list | claims       show active file claims with time left");
    println!(
        "  buffdeck-msg claim release <path> [--owner NAME] | unclaim <path>   release a file claim"
    );
    println!(
        "  buffdeck-msg memory add <kind> <text> [--project P]   save a decision, status, handoff or note"
    );
    println!(
        "  buffdeck-msg memory read [--project P] [--kind K] [--limit N]   read shared memory (zero cost)"
    );
    println!("  buffdeck-msg memory search <words> [--project P]   search shared memory");
    println!(
        "  buffdeck-msg memory rm <id> | prune [--kind K] [--keep N]   delete one note or drop old notes"
    );
    println!(
        "  buffdeck-msg task add <title> [--detail <text>] [--project P] [--priority high|normal|low] [--build B] [--stage S] [--folder DIR] [--verify CMD] [--after ID,ID]"
    );
    println!(
        "                                             add an autopilot task (build flags attach it to a build loop)"
    );
    println!("  buffdeck-msg task list [--status S] [--project P]   list autopilot tasks");
    println!(
        "  buffdeck-msg task next                      claim the next pending task for the best idle signed-in account"
    );
    println!(
        "  buffdeck-msg task dispatch [--to aN|opencode|kilo|antigravity|luna|local|heavy|support]  claim and dispatch a task (providers use the worker queue)"
    );
    println!(
        "  buffdeck-msg task claim <id> <aN> | done <id> [result] | fail <id> [result] | reopen <id> | rm <id>"
    );
    println!(
        "  buffdeck-msg task board [--json] [--project P] [--build ID] [--history]  shared board: local + paired PCs tasks and claims (same four columns), optional filter or 24h+ saved-report history"
    );
    println!(
        "  buffdeck-msg task assign <id> <PC>/aN       assign a task to a worker; tasks on another PC use signed agent trust"
    );
    println!(
        "  buffdeck-msg build create <title> --folder <path> [--goal <text>] [--project P] [--template <id>] [--verify <cmd>] [--rounds N] [--no-review]"
    );
    println!(
        "                                             create a build loop: plan -> build -> verify -> review; agents add tasks with task add --build/--after/--verify"
    );
    println!(
        "  buffdeck-msg build from-a2a <message-id> --folder <path> [--verify <cmd>] [--rounds N] [--no-review]"
    );
    println!(
        "                                             turn an open a2a ask/task into a linked build; its result replies in the thread"
    );
    println!(
        "  buffdeck-msg build list [--status S] | status <id> | report <id> | step [<id>] | pause|resume|cancel <id>"
    );
    println!(
        "  buffdeck-msg a2a import                   import open a2a asks/tasks into the autopilot task list"
    );
    println!(
        "  buffdeck-msg a2a publish <task-or-build-id>   publish a finished task or linked build result to its a2a thread"
    );
    println!(
        "  buffdeck-msg night on|off|status           night mode: the brain takes over, PC stays awake, task list keeps agents working"
    );
    println!(
        "  buffdeck-msg night schedule <HH:MM> <HH:MM>|off   start and end night mode from the local clock"
    );
    println!("  buffdeck-msg ask <target[,target...]> <text> [--timeout N] [--hold N]");
    println!(
        "                                             send and wait for the reply (default {}s, max {})",
        DEFAULT_TIMEOUT_SECS, MAX_TIMEOUT_SECS
    );
    println!("  buffdeck-msg send <target[,target...]> <text> [--hold N]");
    println!(
        "                                             send without waiting; the reply arrives later in this terminal"
    );
    println!("  buffdeck-msg ask|send ... --template <name> key=value ...");
    println!(
        "                                             fill a saved prompt from CONFIG → TEMPLATES"
    );
    println!(
        "  buffdeck-msg ask|send ... --file <path>    attach a file (up to 5, 25 MB each; repeat --file)"
    );
    println!("  buffdeck-msg reply <id> <text>             answer a message you received");
    println!("  buffdeck-msg followup <id> <text> [--timeout N] [--hold N] [--with-context]");
    println!(
        "                                             send another message in the same thread"
    );
    println!("  buffdeck-msg team list|add <name> <targets> | rm <name>");
    println!(
        "                                             list, add or remove a team (@name = a3,a4,PC-B/a2)"
    );
    println!(
        "  buffdeck-msg code status [folder]          show git branch and changed files (folder defaults to the current folder)"
    );
    println!(
        "  buffdeck-msg code files [folder]           list project files and folders (local; no git needed)"
    );
    println!(
        "  buffdeck-msg code diff <file> [folder]     show the working-tree diff for one file"
    );
    println!("  buffdeck-msg worktree list [folder]        list git worktrees for a project");
    println!(
        "  buffdeck-msg worktree new <name> [folder]  create a clean side worktree on branch buffdeck/<name>"
    );
    println!(
        "  buffdeck-msg worktree rm <path> [folder]   remove a clean linked worktree (main and current refused)"
    );
    println!(
        "  buffdeck-msg list --thread <tid>           print the ordered timeline of one thread"
    );
    println!("  buffdeck-msg send-now <id>                 try a queued message again at once");
    println!(
        "  buffdeck-msg pair-show                     show a 6-digit code to pair another PC with this one"
    );
    println!(
        "  buffdeck-msg pair <pc> <code>              pair with <pc> by entering the code it shows"
    );
    println!(
        "  buffdeck-msg retry <id>                    send a dropped message again with a new id"
    );
    println!(
        "  buffdeck-msg cancel <id>                   stop waiting for a pending message and drop it"
    );
    println!();
    println!("targets: a1..a4 | <account label> | <pc>/aN | <pc> | <project folder name>");
    println!("         separate several targets with commas: a2,a3 or PC-B/a1,PC-C/a2");
    println!("--timeout N and --hold N can go before or after the target and text.");
    println!(
        "--with-context adds a short handoff block (sender, folder, title, last prompt, last reply)."
    );
    println!("--new starts a new thread; replies and followup stay in the same thread.");
    println!("@name expands to a team from: buffdeck-msg team list. ask @team waits, then prints");
    println!("one summary (who answered, who is pending, who failed) and exits 0 or 2.");
    println!(
        "notes: text is sent as one line (max {} chars). A message to a peer that cannot be",
        MAX_MESSAGE_CHARS
    );
    println!(
        "       reached is queued and retried (5s, 15s, 45s, 2m, 5m) until the hold time ends"
    );
    println!(
        "       (--hold N: 30s, 15m, 1h, or minutes; default 60m). Then it drops with the deadline"
    );
    println!(
        "       reason. Other PCs need SHARE ON LAN and pair automatically on the LAN (AUTO-PAIR on)."
    );
    println!(
        "       Manual: CONFIG → FLEET → PAIR PC, or buffdeck-msg pair-show here, then pair <this-pc> <code> there."
    );
    println!("       exit codes: 0 ok, 1 error, 2 no reply yet.");
}

/// Print project preflight checks in plain text (new-project output).
fn print_preflight(v: &Value) {
    let valid = v.get("valid").and_then(|b| b.as_bool()).unwrap_or(true);
    if !valid {
        let err = v
            .get("error")
            .and_then(|x| x.as_str())
            .unwrap_or("Invalid project name.");
        println!("Name check: {}", err);
    }
    let similar = v
        .get("similar")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    if similar.is_empty() {
        println!("Overlap check: no similar project found.");
    } else {
        println!("Overlap check: possible existing projects:");
        for s in similar {
            let name = s.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let path = s.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let shared: Vec<&str> = s
                .get("shared")
                .and_then(|x| x.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                .unwrap_or_default();
            println!("  - {} ({}) shared: {}", name, path, shared.join(", "));
        }
    }
    if let Some(m) = v.get("machine") {
        let label = m.get("label").and_then(|x| x.as_str()).unwrap_or("");
        println!("Machine fit: {}", label);
        if let Some(reasons) = m.get("reasons").and_then(|x| x.as_array()) {
            for r in reasons.iter().filter_map(|x| x.as_str()) {
                println!("  - {}", r);
            }
        }
    }
    if let Some(notes) = v.get("notes").and_then(|x| x.as_array()) {
        for n in notes.iter().filter_map(|x| x.as_str()) {
            println!("Note: {}", n);
        }
    }
    if valid && let Some(path) = v.get("path").and_then(|x| x.as_str()) {
        println!("Folder: {}", path);
    }
}

/// Print the result of one `/ctl/send` or `/ctl/followup` response and return the
/// exit code: 0 ok, 1 error, 2 no reply yet.
fn print_send_outcome(v: &Value, fallback_target: &str) -> i32 {
    let ok = v.get("ok").and_then(|b| b.as_bool()) == Some(true);
    if !ok {
        let e = v
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("request failed");
        eprintln!("buffdeck-msg: {}", e);
        return 1;
    }
    let id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
    let tid = v.get("thread_id").and_then(|s| s.as_str()).unwrap_or("");
    let target_s = v
        .get("target")
        .and_then(|s| s.as_str())
        .unwrap_or(fallback_target);
    if !id.is_empty() {
        if tid.is_empty() {
            println!("#{}", id);
        } else {
            println!("#{} thread {}", id, tid);
        }
    }
    if let Some(reply) = v.get("reply").and_then(|r| r.as_str()) {
        println!("{}", reply);
        return 0;
    }
    if let Some(how) = v.get("result").and_then(|s| s.as_str()) {
        println!("replied #{} ({})", id, how);
        return 0;
    }
    if v.get("pending").and_then(|b| b.as_bool()) == Some(true) {
        println!(
            "no reply yet from {} (message #{}). A late answer will arrive in this terminal.",
            target_s, id
        );
        return 2;
    }
    if v.get("queued").and_then(|b| b.as_bool()) == Some(true) {
        let note = v.get("note").and_then(|s| s.as_str()).unwrap_or("");
        let tail = if note.is_empty() {
            String::new()
        } else {
            format!(" ({})", note)
        };
        println!("queued #{} to {}{}", id, target_s, tail);
        return 0;
    }
    println!("sent #{} to {}", id, target_s);
    0
}

#[derive(Debug, PartialEq, Eq)]
struct QueueCliArgs {
    tab: Option<u64>,
    json: bool,
    sub: String,
    rest: Vec<String>,
}

fn parse_queue_tab(v: &str) -> Result<u64, String> {
    let Ok(n) = v.trim().parse::<usize>() else {
        return Err(format!(
            "bad --tab '{}': use 1..={}",
            v,
            crate::config::MAX_CHAT_TABS
        ));
    };
    if n == 0 || n > crate::config::MAX_CHAT_TABS {
        return Err(format!(
            "--tab must be 1..={}",
            crate::config::MAX_CHAT_TABS
        ));
    }
    Ok((n - 1) as u64)
}

/// Parse queue helper arguments. `--tab`/`--json` are options only before the
/// subcommand or right after it; once prompt/command payload text starts they
/// belong to the text (for example `queue add explain the --tab flag`).
fn parse_queue_args(raw: &[String]) -> Result<QueueCliArgs, String> {
    let mut args: Vec<String> = raw.to_vec();
    let mut tab = None;
    let mut json = false;
    while !args.is_empty() {
        if args[0] == "--json" {
            json = true;
            args.remove(0);
        } else if args[0] == "--tab" || args[0] == "-t" {
            let Some(v) = args.get(1) else {
                return Err(format!(
                    "--tab needs a number (1..={})",
                    crate::config::MAX_CHAT_TABS
                ));
            };
            tab = Some(parse_queue_tab(v)?);
            args.drain(0..=1);
        } else {
            break;
        }
    }
    let sub = args
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "list".into());
    let mut rest: Vec<String> = args.into_iter().skip(1).collect();
    while !rest.is_empty() {
        if rest[0] == "--json" {
            json = true;
            rest.remove(0);
        } else if rest[0] == "--tab" || rest[0] == "-t" {
            let Some(v) = rest.get(1) else {
                return Err(format!(
                    "--tab needs a number (1..={})",
                    crate::config::MAX_CHAT_TABS
                ));
            };
            tab = Some(parse_queue_tab(v)?);
            rest.drain(0..=1);
        } else {
            break;
        }
    }
    Ok(QueueCliArgs {
        tab,
        json,
        sub,
        rest,
    })
}

fn parse_queue_id(s: &str) -> Option<u64> {
    s.trim().parse::<u64>().ok().filter(|n| *n > 0)
}

/// Build the `/ctl/queue` request body for a helper subcommand. Pure so ids,
/// positions, and text limits can be unit-tested without a running app.
fn queue_request(sub: &str, rest: &[String]) -> Result<Value, String> {
    let usage_move = "usage: buffdeck-msg queue move <id> <position|up|down>";
    match sub {
        "list" | "ls" | "status" | "show" => Ok(json!({"action": "status"})),
        "on" | "enable" => Ok(json!({"action": "enable", "on": true})),
        "off" | "disable" => Ok(json!({"action": "enable", "on": false})),
        "add" | "push" | "queue" => {
            let text = rest.join(" ").trim().to_string();
            if text.is_empty() {
                return Err(
                    "missing prompt text. Try: buffdeck-msg queue add \"check the build\"".into(),
                );
            }
            if text.chars().count() > crate::queue::MAX_PROMPT_CHARS {
                return Err(format!(
                    "prompt is too long (limit {} chars)",
                    crate::queue::MAX_PROMPT_CHARS
                ));
            }
            Ok(json!({"action": "add", "text": text}))
        }
        "assist" | "ai" => {
            let text = rest.join(" ").trim().to_string();
            if text.is_empty() {
                return Err(
                    "missing rough prompt text. Try: buffdeck-msg queue assist \"plan the release\""
                        .into(),
                );
            }
            if text.chars().count() > crate::queue::MAX_PROMPT_CHARS {
                return Err(format!(
                    "prompt is too long (limit {} chars)",
                    crate::queue::MAX_PROMPT_CHARS
                ));
            }
            Ok(json!({"action": "assist", "text": text}))
        }
        "edit" => {
            let Some(id) = rest.first().and_then(|s| parse_queue_id(s)) else {
                return Err("usage: buffdeck-msg queue edit <id> <text>".into());
            };
            let text = rest.get(1..).unwrap_or(&[]).join(" ").trim().to_string();
            if text.is_empty() {
                return Err("missing new prompt text".into());
            }
            if text.chars().count() > crate::queue::MAX_PROMPT_CHARS {
                return Err(format!(
                    "prompt is too long (limit {} chars)",
                    crate::queue::MAX_PROMPT_CHARS
                ));
            }
            Ok(json!({"action": "edit", "id": id, "text": text}))
        }
        "fix" | "spellfix" => {
            let mut v = json!({"action": "fix"});
            if let Some(first) = rest.first() {
                if rest.len() > 1 {
                    return Err("usage: buffdeck-msg queue fix [id]".into());
                }
                let Some(id) = parse_queue_id(first) else {
                    return Err(format!("bad prompt id '{}'", first.trim()));
                };
                if let Some(o) = v.as_object_mut() {
                    o.insert("id".into(), json!(id));
                }
            }
            Ok(v)
        }
        "undo" => {
            let mut v = json!({"action": "undo"});
            if let Some(first) = rest.first() {
                if rest.len() > 1 {
                    return Err("usage: buffdeck-msg queue undo [id]".into());
                }
                let Some(id) = parse_queue_id(first) else {
                    return Err(format!("bad prompt id '{}'", first.trim()));
                };
                if let Some(o) = v.as_object_mut() {
                    o.insert("id".into(), json!(id));
                }
            }
            Ok(v)
        }
        "up" | "down" => {
            let Some(id) = rest.first().and_then(|s| parse_queue_id(s)) else {
                return Err("usage: buffdeck-msg queue up|down <id>".into());
            };
            if rest.len() > 1 {
                return Err("usage: buffdeck-msg queue up|down <id>".into());
            }
            Ok(json!({"action": "move", "id": id, "by": if sub == "up" { -1 } else { 1 }}))
        }
        "move" => {
            let Some(id) = rest.first().and_then(|s| parse_queue_id(s)) else {
                return Err(usage_move.into());
            };
            let Some(pos) = rest.get(1).map(|s| s.trim().to_ascii_lowercase()) else {
                return Err(usage_move.into());
            };
            if rest.len() > 2 {
                return Err(usage_move.into());
            }
            if pos == "up" || pos == "down" {
                Ok(json!({"action": "move", "id": id, "by": if pos == "up" { -1 } else { 1 }}))
            } else {
                let to = match pos.parse::<usize>() {
                    Ok(n) if n > 0 => n,
                    _ => return Err(format!("bad move position '{}'", pos)),
                };
                Ok(json!({"action": "move", "id": id, "to": to - 1}))
            }
        }
        "delete" | "del" | "rm" | "remove" => {
            let Some(id) = rest.first().and_then(|s| parse_queue_id(s)) else {
                return Err("usage: buffdeck-msg queue delete <id>".into());
            };
            if rest.len() > 1 {
                return Err("usage: buffdeck-msg queue delete <id>".into());
            }
            Ok(json!({"action": "delete", "id": id}))
        }
        "clear" => Ok(json!({"action": "clear"})),
        "pause" | "hold" => Ok(json!({"action": "pause", "on": true})),
        "resume" => Ok(json!({"action": "pause", "on": false})),
        other => Err(format!(
            "unknown queue command '{}' (use list|on|off|add|assist|edit|up|down|move|fix|undo|delete|clear|pause|resume)",
            other
        )),
    }
}

/// `buffdeck-msg queue ...`: drive the opt-in prompt queue through `/ctl/queue`.
fn queue_cli(env: &CtlEnv, raw: &[String]) -> i32 {
    let QueueCliArgs {
        tab,
        json: json_out,
        sub,
        rest,
    } = match parse_queue_args(raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    let rest: &[String] = &rest;
    let mut req = match queue_request(&sub, rest) {
        Ok(req) => req,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    if let Some(t) = tab
        && let Some(o) = req.as_object_mut()
    {
        o.insert("tab".into(), json!(t));
    }
    let is_status = matches!(sub.as_str(), "list" | "ls" | "status" | "show");
    match ctl_request(env, "POST", "/ctl/queue", Some(&req.to_string()), 5000) {
        Ok(resp) => {
            if json_out {
                println!("{}", resp);
                return 0;
            }
            if !is_status {
                let what = if matches!(sub.as_str(), "assist" | "ai") {
                    "assist requested (the brain is shaping prompts for the queue)"
                } else {
                    sub.as_str()
                };
                println!("queue: {}", what);
                return 0;
            }
            let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
            let on = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
            let active = v.get("active_tab").and_then(|x| x.as_u64()).unwrap_or(0);
            let total = v.get("total").and_then(|x| x.as_u64()).unwrap_or(0);
            println!(
                "queue: {} · {} queued · active tab {} (--tab {})",
                if on { "on" } else { "off" },
                total,
                active,
                active + 1
            );
            let tabs = v
                .get("tabs")
                .and_then(|x| x.as_array())
                .cloned()
                .unwrap_or_default();
            for t in tabs {
                let tnum = t.get("tab").and_then(|x| x.as_u64()).unwrap_or(0);
                if tab.is_some_and(|want| want != tnum) {
                    continue;
                }
                let items = t
                    .get("items")
                    .and_then(|x| x.as_array())
                    .cloned()
                    .unwrap_or_default();
                if items.is_empty() && tab.is_none() {
                    continue;
                }
                let name = t.get("name").and_then(|x| x.as_str()).unwrap_or("");
                let paused = t.get("paused").and_then(|x| x.as_bool()).unwrap_or(false);
                let working = t.get("working").and_then(|x| x.as_bool()).unwrap_or(false);
                let alive = t.get("alive").and_then(|x| x.as_bool()).unwrap_or(false);
                println!(
                    "  tab {} ({} · {}) · {} queued · {} · {} · {}",
                    tnum + 1,
                    name,
                    if tnum == active { "active" } else { "other" },
                    items.len(),
                    if paused { "on hold" } else { "sending" },
                    if !alive {
                        "no session"
                    } else if working {
                        "working"
                    } else {
                        "idle"
                    },
                    if t.get("inflight").and_then(|x| x.as_bool()).unwrap_or(false) {
                        "turn running"
                    } else {
                        "no turn in flight"
                    }
                );
                for (idx, item) in items.iter().enumerate() {
                    let id = item.get("id").and_then(|x| x.as_u64()).unwrap_or(0);
                    let text = item.get("text").and_then(|x| x.as_str()).unwrap_or("");
                    let undo = item
                        .get("can_undo")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false);
                    println!(
                        "    {}. #{} {}{}",
                        idx + 1,
                        id,
                        text,
                        if undo { "  [undo available]" } else { "" }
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

/// `buffdeck-msg team list|add|rm`: teams live in settings.json.
fn team_cli(args: &[String]) -> i32 {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    let mut settings = crate::config::load_settings();
    match sub {
        "list" | "ls" => {
            println!("{}", teams::team_list_text(&settings.teams));
            0
        }
        "add" | "set" => {
            let Some(name) = args.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg team add <name> <targets>");
                return 1;
            };
            let targets = teams::parse_target_list(&args[2..].join(" "));
            let team = match teams::validate_team(name, &targets) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            if let Err(e) = teams::add_team(&mut settings.teams, team) {
                eprintln!("buffdeck-msg: {}", e);
                return 1;
            }
            if let Err(e) = crate::config::save_settings(&settings) {
                eprintln!("buffdeck-msg: could not save settings: {}", e);
                return 1;
            }
            if let Some(t) = settings.teams.last() {
                println!("@{} = {}", t.name, t.targets.join(","));
            }
            0
        }
        "rm" | "remove" | "del" => {
            let Some(name) = args.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg team rm <name>");
                return 1;
            };
            let normalized = teams::normalize_name(name);
            if !teams::remove_team(&mut settings.teams, name) {
                eprintln!("buffdeck-msg: unknown team @{}", normalized);
                return 1;
            }
            if let Err(e) = crate::config::save_settings(&settings) {
                eprintln!("buffdeck-msg: could not save settings: {}", e);
                return 1;
            }
            println!("removed @{}", normalized);
            0
        }
        other => {
            eprintln!(
                "buffdeck-msg: unknown team command '{}' (use list|add|rm)",
                other
            );
            1
        }
    }
}

/// Resolve the project folder for a local code/worktree command.
fn local_code_root(folder: Option<&String>, usage: &str) -> Result<PathBuf, String> {
    match folder {
        Some(f) => {
            let t = f.trim();
            if t.is_empty() {
                return Err(format!("usage: {}", usage));
            }
            Ok(PathBuf::from(t))
        }
        None => std::env::current_dir().map_err(|e| format!("cannot read current folder: {}", e)),
    }
}

fn code_files_text(entries: &[crate::code::TreeEntry]) -> String {
    if entries.is_empty() {
        return "(empty)".into();
    }
    entries
        .iter()
        .map(|e| {
            format!(
                "{}{}",
                e.path.trim_end_matches('/'),
                if e.is_dir { "/" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn code_status_text(st: &crate::code::GitStatus) -> Result<String, String> {
    if !st.is_git {
        return Err(if st.error.trim().is_empty() {
            "not a git repository".into()
        } else {
            st.error.trim().to_string()
        });
    }
    let mut lines = vec![format!(
        "branch: {}",
        if st.branch.trim().is_empty() {
            "(detached)"
        } else {
            st.branch.trim()
        }
    )];
    if st.files.is_empty() {
        lines.push("working tree clean".into());
    } else {
        for f in &st.files {
            lines.push(format!("{} {}", f.code, f.path));
        }
        if st.truncated {
            lines.push(format!("(showing first {} changes)", st.files.len()));
        }
    }
    Ok(lines.join("\n"))
}

fn worktree_text(list: &[crate::code::Worktree]) -> String {
    if list.is_empty() {
        return "(none)".into();
    }
    list.iter()
        .map(|w| {
            let mut line = format!("{}  {}", w.path, w.branch);
            if w.main {
                line.push_str("  [main]");
            }
            if w.current {
                line.push_str("  [current]");
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Build the output for `buffdeck-msg code status|files|diff`. Local only.
fn code_command(args: &[String]) -> Result<String, String> {
    let sub = args
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "status".into());
    let rest = if args.is_empty() { &[][..] } else { &args[1..] };
    match sub.as_str() {
        "status" | "show" => {
            if rest.len() > 1 {
                return Err("usage: buffdeck-msg code status [folder]".into());
            }
            let root = local_code_root(rest.first(), "buffdeck-msg code status [folder]")?;
            code_status_text(&crate::code::git_status(&root))
        }
        "files" | "ls" => {
            if rest.len() > 1 {
                return Err("usage: buffdeck-msg code files [folder]".into());
            }
            let root = local_code_root(rest.first(), "buffdeck-msg code files [folder]")?;
            let (entries, err) = crate::code::scan_tree(&root);
            if !err.trim().is_empty() {
                return Err(err.trim().to_string());
            }
            Ok(code_files_text(&entries))
        }
        "diff" => {
            if rest.is_empty() || rest.len() > 2 {
                return Err("usage: buffdeck-msg code diff <file> [folder]".into());
            }
            let file = rest[0].trim();
            if file.is_empty() {
                return Err("usage: buffdeck-msg code diff <file> [folder]".into());
            }
            let root = local_code_root(rest.get(1), "buffdeck-msg code diff <file> [folder]")?;
            let d = crate::code::git_diff(&root, file);
            if !d.error.trim().is_empty() {
                return Err(d.error.trim().to_string());
            }
            Ok(if d.text.trim().is_empty() {
                "(no diff)".into()
            } else {
                d.text.trim_end().to_string()
            })
        }
        other => Err(format!(
            "unknown code command '{}' (use status|files|diff)",
            other
        )),
    }
}

/// Build the output for `buffdeck-msg worktree list|new|rm`. Local only.
fn worktree_command(args: &[String]) -> Result<String, String> {
    let sub = args
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "list".into());
    let rest = if args.is_empty() { &[][..] } else { &args[1..] };
    match sub.as_str() {
        "list" | "ls" => {
            if rest.len() > 1 {
                return Err("usage: buffdeck-msg worktree list [folder]".into());
            }
            let root = local_code_root(rest.first(), "buffdeck-msg worktree list [folder]")?;
            let list = crate::code::worktree_list(&root)?;
            Ok(worktree_text(&list))
        }
        "new" | "add" => {
            if rest.is_empty() || rest.len() > 2 {
                return Err("usage: buffdeck-msg worktree new <name> [folder]".into());
            }
            let name = rest[0].trim();
            if name.is_empty() {
                return Err("usage: buffdeck-msg worktree new <name> [folder]".into());
            }
            let root = local_code_root(rest.get(1), "buffdeck-msg worktree new <name> [folder]")?;
            let base = crate::config::buffdeck_home().join("worktrees");
            let w = crate::code::worktree_create(&root, name, &base)?;
            Ok(format!("created worktree {}\nbranch: {}", w.path, w.branch))
        }
        "rm" | "remove" => {
            if rest.is_empty() || rest.len() > 2 {
                return Err("usage: buffdeck-msg worktree rm <path> [folder]".into());
            }
            let path = rest[0].trim();
            if path.is_empty() {
                return Err("usage: buffdeck-msg worktree rm <path> [folder]".into());
            }
            let root = local_code_root(rest.get(1), "buffdeck-msg worktree rm <path> [folder]")?;
            crate::code::worktree_remove(&root, path)?;
            Ok(format!("removed worktree {}", path))
        }
        other => Err(format!(
            "unknown worktree command '{}' (use list|new|rm)",
            other
        )),
    }
}

fn print_local_result(result: Result<String, String>) -> i32 {
    match result {
        Ok(text) => {
            if !text.is_empty() {
                println!("{}", text);
            }
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

fn code_cli(args: &[String]) -> i32 {
    print_local_result(code_command(args))
}

fn worktree_cli(args: &[String]) -> i32 {
    print_local_result(worktree_command(args))
}

/// Entry point for `buffdeck msg ...` (called by the `buffdeck-msg` wrapper).
pub fn cli(args: &[String]) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    if matches!(cmd, "help" | "-h" | "--help" | "?") {
        print_help();
        return 0;
    }
    let rest = if args.len() > 1 { &args[1..] } else { &[][..] };
    // Team management edits settings.json directly, so it works even when BuffDeck
    // is closed. The app reloads teams from disk before it saves settings.
    if cmd == "team" {
        return team_cli(rest);
    }
    // Code workspace helpers read the local folder and git directly, so they
    // work even when BuffDeck is closed.
    if cmd == "code" {
        return code_cli(rest);
    }
    if cmd == "worktree" {
        return worktree_cli(rest);
    }
    // Goal templates live in a local file, so saving, listing, and removing
    // them works even when BuffDeck is closed.
    if cmd == "goal" {
        return goal_cli(rest);
    }
    // Agent mesh notes are local file operations on the shared bus, so they
    // work for every provider tab even when BuffDeck is closed.
    if cmd == "mesh" {
        return mesh_cli(rest);
    }
    if cmd == "ask-free" {
        return crate::studio::cli(rest);
    }
    if cmd == "phone" {
        return crate::phone::run();
    }
    // Provider worker jobs are stored in a local file, so queueing works even
    // when BuffDeck is closed; the running app drains them into non-Freebuff PTYs.
    if matches!(cmd, "worker" | "workers") {
        return worker_cli(rest);
    }
    // Handoffs for Freebuff (computer-use requests from other agents) also
    // live in a local file, so they queue while BuffDeck is closed.
    if matches!(cmd, "handoff" | "handoffs") {
        return handoff_cli(rest);
    }
    let env = match read_ctl_env() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    let from_slot = std::env::var("BUFFDECK_SLOT")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| (1..=MAX_PROFILES).contains(n))
        .map(|n| n - 1);
    // Extra chat tab of the sending CLI (0-based), set by BuffDeck.
    let from_tab = std::env::var("BUFFDECK_TAB")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| *n < crate::config::MAX_CHAT_TABS)
        .filter(|n| !crate::config::is_primary_tab(*n))
        .filter(|n| from_slot.is_some_and(|s| crate::config::tab_account(*n) == s));
    match cmd {
        "brain" => {
            let sub = rest
                .first()
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_default();
            let sub = if sub.is_empty() {
                "status".to_string()
            } else {
                sub
            };
            let req = match sub.as_str() {
                "status" | "show" => json!({"action": "status"}),
                "on" | "enable" => {
                    let account = match rest.get(1) {
                        Some(tok) if tok.trim().eq_ignore_ascii_case("auto") => {
                            json!("auto")
                        }
                        Some(tok) => match crate::brain::parse_account_token(tok) {
                            Some(a) => json!(a),
                            None => {
                                eprintln!(
                                    "buffdeck-msg: bad brain account '{}' (use auto or a1..a4)",
                                    tok
                                );
                                return 1;
                            }
                        },
                        None => json!(crate::config::load_settings().brain_account),
                    };
                    json!({"action": "on", "account": account})
                }
                "off" | "disable" => json!({"action": "off"}),
                "start" | "open" => json!({"action": "start"}),
                "idle" | "sleep" => json!({"action": "idle"}),
                "wake" => json!({"action": "wake"}),
                "auto-dispatch" | "autodispatch" => {
                    let on = match rest.get(1).map(|s| s.trim().to_ascii_lowercase()) {
                        Some(ref v) if matches!(v.as_str(), "on" | "1" | "yes" | "true") => true,
                        Some(ref v) if matches!(v.as_str(), "off" | "0" | "no" | "false") => false,
                        _ => {
                            eprintln!(
                                "buffdeck-msg: usage: buffdeck-msg brain auto-dispatch on|off"
                            );
                            return 1;
                        }
                    };
                    json!({"action": "autodispatch", "on": on})
                }
                "away" => {
                    let on = match rest.get(1).map(|s| s.trim().to_ascii_lowercase()) {
                        Some(ref v) if matches!(v.as_str(), "on" | "1" | "yes" | "true") => true,
                        Some(ref v) if matches!(v.as_str(), "off" | "0" | "no" | "false") => false,
                        _ => {
                            eprintln!("buffdeck-msg: usage: buffdeck-msg brain away on|off");
                            return 1;
                        }
                    };
                    json!({"action": "away", "on": on})
                }
                "ask" | "tell" => {
                    let text = rest.get(1..).unwrap_or(&[]).join(" ");
                    let text =
                        truncate_chars(&collapse_text(&text), crate::brain::MAX_BRAIN_TEXT_CHARS);
                    if text.is_empty() {
                        eprintln!(
                            "buffdeck-msg: missing brain text. Try: buffdeck-msg brain ask \"plan the next step\""
                        );
                        return 1;
                    }
                    json!({"action": "ask", "text": text})
                }
                other => {
                    eprintln!(
                        "buffdeck-msg: unknown brain command '{}' (use status|on [auto|aN]|off|start|ask|away|idle|wake|auto-dispatch on|off)",
                        other
                    );
                    return 1;
                }
            };
            match ctl_request(&env, "POST", "/ctl/brain", Some(&req.to_string()), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    if matches!(sub.as_str(), "status" | "show") {
                        let on_off = |b: bool| if b { "on" } else { "off" };
                        let yes_no = |b: bool| if b { "yes" } else { "no" };
                        let get_bool =
                            |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
                        let get_str = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("");
                        println!("brain: {}", if get_bool("enabled") { "on" } else { "off" });
                        println!(
                            "  account: {} ({}){}",
                            get_str("account_label"),
                            get_str("account_name"),
                            if get_bool("auto") {
                                " [auto: lowest usage today]"
                            } else {
                                ""
                            }
                        );
                        println!(
                            "  tab: {} ({}, {})",
                            get_str("tab"),
                            if get_bool("alive") {
                                "running"
                            } else {
                                "not running"
                            },
                            if get_bool("working") {
                                "working"
                            } else {
                                "idle"
                            }
                        );
                        println!(
                            "  away: {}  sleeping: {}  pending: {}  ticks: {}",
                            on_off(get_bool("away")),
                            yes_no(get_bool("sleeping")),
                            v.get("pending").and_then(|x| x.as_u64()).unwrap_or(0),
                            v.get("ticks").and_then(|x| x.as_u64()).unwrap_or(0)
                        );
                        let gap_ms = v.get("tick_gap_ms").and_then(|x| x.as_u64()).unwrap_or(0);
                        let tick_state = get_str("tick_state");
                        if gap_ms > 0 {
                            println!(
                                "  tick gap: {}s ({})",
                                gap_ms.div_ceil(1000),
                                if tick_state.is_empty() {
                                    "active"
                                } else {
                                    tick_state
                                }
                            );
                        }
                        println!("  auto-dispatch: {}", on_off(get_bool("auto_dispatch")));
                        println!(
                            "  work: tasks {} pending / {} claimed; mail {} unread; queue {}; idle accounts {}",
                            v.get("tasks_pending").and_then(|x| x.as_u64()).unwrap_or(0),
                            v.get("tasks_claimed").and_then(|x| x.as_u64()).unwrap_or(0),
                            v.get("mail_unread").and_then(|x| x.as_u64()).unwrap_or(0),
                            v.get("queue_waiting").and_then(|x| x.as_u64()).unwrap_or(0),
                            v.get("idle_accounts")
                                .and_then(|x| x.as_array())
                                .map(|a| a
                                    .iter()
                                    .filter_map(|x| x.as_str())
                                    .collect::<Vec<_>>()
                                    .join(","))
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "none".into())
                        );
                        let note = get_str("note");
                        if !note.is_empty() {
                            println!("  note: {}", note);
                        }
                    } else {
                        println!(
                            "Brain: {} requested.",
                            match sub.as_str() {
                                "on" | "enable" => "enable",
                                "off" | "disable" => "turn off",
                                "start" | "open" => "start",
                                "ask" | "tell" => "instruction",
                                "away" => {
                                    if req.get("on").and_then(|x| x.as_bool()) == Some(true) {
                                        "away mode on"
                                    } else {
                                        "away mode off"
                                    }
                                }
                                "idle" | "sleep" => "pause away ticks",
                                "wake" => "wake",
                                _ => "command",
                            }
                        );
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "queue" | "q" => queue_cli(&env, rest),
        "open-folder" | "openfolder" => {
            let folder = rest.join(" ");
            let folder = folder.trim();
            if folder.is_empty() {
                eprintln!("buffdeck-msg: missing folder. Try: buffdeck-msg open-folder <folder>");
                return 1;
            }
            let body = json!({"folder": folder}).to_string();
            match ctl_request(&env, "POST", "/ctl/open-folder", Some(&body), 4000) {
                Ok(resp) => {
                    let v = serde_json::from_str::<Value>(&resp).unwrap_or(Value::Null);
                    let path = v.get("folder").and_then(|x| x.as_str()).unwrap_or(folder);
                    println!("Asked BuffDeck to open {}", path);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "new-project" | "new_project" | "newproject" => {
            let mut name_parts: Vec<String> = Vec::new();
            let mut idea = String::new();
            let mut full = false;
            let mut check_only = false;
            let mut i = 0;
            while i < rest.len() {
                let w = rest[i].as_str();
                match w {
                    "--idea" => {
                        let Some(v) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty())
                        else {
                            eprintln!("buffdeck-msg: --idea needs some text");
                            return 1;
                        };
                        idea = v.to_string();
                        i += 2;
                        continue;
                    }
                    "--full" | "--projmap" => full = true,
                    "--simple" => full = false,
                    "--check" | "--check-only" => check_only = true,
                    other if other.starts_with("--idea=") => {
                        let v = other[7..].trim();
                        if v.is_empty() {
                            eprintln!("buffdeck-msg: --idea needs some text");
                            return 1;
                        }
                        idea = v.to_string();
                    }
                    other => name_parts.push(other.to_string()),
                }
                i += 1;
            }
            let name = name_parts.join(" ");
            let name = name.trim();
            if name.is_empty() {
                eprintln!(
                    "buffdeck-msg: missing project name. Try: buffdeck-msg new-project <name> [--idea <text>] [--full] [--check]"
                );
                return 1;
            }
            if check_only {
                let body = json!({"name": name, "idea": idea}).to_string();
                return match ctl_request(&env, "POST", "/ctl/project-check", Some(&body), 6000) {
                    Ok(resp) => {
                        let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                        let valid = v.get("valid").and_then(|b| b.as_bool()).unwrap_or(false);
                        print_preflight(&v);
                        if valid { 0 } else { 1 }
                    }
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        1
                    }
                };
            }
            let body = json!({"name": name, "idea": idea, "full": full}).to_string();
            match ctl_request(&env, "POST", "/ctl/new-project", Some(&body), 10_000) {
                Ok(resp) => {
                    let v = serde_json::from_str::<Value>(&resp).unwrap_or(Value::Null);
                    if let Some(checks) = v.get("checks") {
                        print_preflight(checks);
                    }
                    let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
                    println!(
                        "Created {} and asked BuffDeck to open it in the next free account tab",
                        path
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "projmap" | "open-projmap" | "openprojmap" => {
            match ctl_request(&env, "POST", "/ctl/open-projmap", Some("{}"), 8000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    let msg = v
                        .get("message")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Opened ProjMap.");
                    println!("{}", msg);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "send-to-pc" | "sendtopc" => {
            let path = rest.join(" ");
            let path = path.trim();
            if path.is_empty() {
                eprintln!("buffdeck-msg: missing path. Try: buffdeck-msg send-to-pc <path>");
                return 1;
            }
            let body = json!({"path": path}).to_string();
            match ctl_request(&env, "POST", "/ctl/send-to-pc", Some(&body), 15_000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    let msg = v
                        .get("message")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Put on the shared clipboard.");
                    println!("{}", msg);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "list" | "ls" | "targets" => {
            if rest.first().map(|s| s.as_str()) == Some("--thread") {
                let Some(tid) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                    eprintln!(
                        "buffdeck-msg: missing thread id. Try: buffdeck-msg list --thread <tid>"
                    );
                    return 1;
                };
                let body = json!({"id": tid}).to_string();
                return match ctl_request(&env, "POST", "/ctl/thread", Some(&body), 4000) {
                    Ok(body) => {
                        println!("{}", body);
                        0
                    }
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        1
                    }
                };
            }
            match ctl_request(&env, "GET", "/ctl/targets", None, 4000) {
                Ok(body) => {
                    println!("{}", body);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "send" | "ask" => {
            let wait = cmd == "ask";
            let mut timeout_secs = DEFAULT_TIMEOUT_SECS;
            let hold_ms = match mailbox::hold_from_words(rest) {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let mut with_context = false;
            let mut new_thread = false;
            let mut files: Vec<String> = Vec::new();
            let mut template_name: Option<String> = None;
            // --timeout N / -t N, --hold N, --with-context, --new, --file and
            // --template can go anywhere: before the target, between target and
            // text, or at the end.
            let mut words: Vec<String> = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--file" => {
                        let Some(p) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty())
                        else {
                            eprintln!("buffdeck-msg: --file needs a path");
                            return 1;
                        };
                        files.push(p.to_string());
                        i += 2;
                        continue;
                    }
                    w if w.starts_with("--file=") => {
                        let p = w[7..].trim();
                        if p.is_empty() {
                            eprintln!("buffdeck-msg: --file needs a path");
                            return 1;
                        }
                        files.push(p.to_string());
                        i += 1;
                        continue;
                    }
                    "--template" => {
                        let Some(t) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty())
                        else {
                            eprintln!("buffdeck-msg: --template needs a template name");
                            return 1;
                        };
                        template_name = Some(t.to_string());
                        i += 2;
                        continue;
                    }
                    w if w.starts_with("--template=") => {
                        let t = w[11..].trim();
                        if t.is_empty() {
                            eprintln!("buffdeck-msg: --template needs a template name");
                            return 1;
                        }
                        template_name = Some(t.to_string());
                        i += 1;
                        continue;
                    }
                    "--timeout" | "-t" => {
                        match rest.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
                            Some(v) => {
                                timeout_secs = v.clamp(1, MAX_TIMEOUT_SECS);
                                i += 2;
                                continue;
                            }
                            None => {
                                eprintln!(
                                    "buffdeck-msg: --timeout needs a number of seconds (1-{})",
                                    MAX_TIMEOUT_SECS
                                );
                                return 1;
                            }
                        }
                    }
                    "--hold" => {
                        i += 2;
                        continue;
                    }
                    w if w.starts_with("--hold=") => {
                        i += 1;
                        continue;
                    }
                    "--with-context" | "--context" => {
                        with_context = true;
                        i += 1;
                        continue;
                    }
                    "--new" => {
                        new_thread = true;
                        i += 1;
                        continue;
                    }
                    w => {
                        words.push(w.to_string());
                        i += 1;
                    }
                }
            }
            let Some(targets_raw) = words.first().map(|s| s.trim()).filter(|s| !s.is_empty())
            else {
                eprintln!("buffdeck-msg: missing target. Try: buffdeck-msg list");
                return 1;
            };
            let raw_tokens: Vec<String> = targets_raw
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let settings = crate::config::load_settings();
            let targets = match teams::expand_targets(&raw_tokens, &settings.teams) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            if targets.is_empty() {
                eprintln!("buffdeck-msg: missing target. Try: buffdeck-msg list");
                return 1;
            }
            if !files.is_empty() {
                let paths: Vec<std::path::PathBuf> =
                    files.iter().map(std::path::PathBuf::from).collect();
                if let Err(e) = crate::attachments::check_files(&paths) {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            }
            let text = if let Some(tname) = template_name {
                let list = crate::templates::load();
                let Some(tpl) = list
                    .iter()
                    .find(|t| t.name.eq_ignore_ascii_case(tname.trim()))
                else {
                    eprintln!(
                        "buffdeck-msg: unknown template '{}' (add it in CONFIG → TEMPLATES)",
                        tname.trim()
                    );
                    return 1;
                };
                let values = crate::templates::parse_values(&words[1..]);
                match crate::templates::fill(&tpl.text, &values) {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        return 1;
                    }
                }
            } else {
                words[1..].join(" ")
            };
            let text = truncate_chars(&collapse_text(&text), MAX_MESSAGE_CHARS);
            if text.is_empty() {
                eprintln!("buffdeck-msg: missing message text");
                return 1;
            }
            let timeout_ms = timeout_secs * 1000;
            let single = targets.len() == 1
                && raw_tokens.len() == 1
                && !teams::is_team_token(&raw_tokens[0]);
            if single {
                let body = json!({
                    "to": targets[0],
                    "text": text,
                    "from_slot": from_slot,
                    "from_tab": from_tab,
                    "wait": wait,
                    "timeout_ms": timeout_ms,
                    "hold_ms": hold_ms,
                    "with_context": with_context,
                    "new_thread": new_thread,
                    "files": files,
                })
                .to_string();
                let resp = match ctl_request(
                    &env,
                    "POST",
                    "/ctl/send",
                    Some(&body),
                    if wait { timeout_ms } else { 5000 },
                ) {
                    Ok(r) => r,
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        return 1;
                    }
                };
                let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                    eprintln!("buffdeck-msg: bad response from BuffDeck");
                    return 1;
                };
                return print_send_outcome(&v, &targets[0]);
            }
            // Broadcast: one broadcast id, one thread per target.
            if targets.len() > teams::MAX_TEAM_TARGETS {
                eprintln!(
                    "buffdeck-msg: a broadcast can have at most {} targets (got {})",
                    teams::MAX_TEAM_TARGETS,
                    targets.len()
                );
                return 1;
            }
            let broadcast_id = format!(
                "b{:x}-{:x}",
                (now_ms().max(0) as u64) & 0xffff_ffff,
                std::process::id()
            );
            let mut results: Vec<(String, teams::BroadcastState)> = Vec::new();
            if wait {
                let mut handles = Vec::new();
                for t in &targets {
                    let t2 = t.clone();
                    let env = CtlEnv {
                        port: env.port,
                        token: env.token.clone(),
                    };
                    let text2 = text.clone();
                    let bid = broadcast_id.clone();
                    let files2 = files.clone();
                    handles.push(thread::spawn(move || {
                        let body = json!({
                            "to": t2,
                            "text": text2,
                            "from_slot": from_slot,
                            "from_tab": from_tab,
                            "wait": true,
                            "timeout_ms": timeout_ms,
                            "hold_ms": hold_ms,
                            "with_context": with_context,
                            "new_thread": false,
                            "broadcast_id": bid,
                            "files": files2,
                        })
                        .to_string();
                        let out = ctl_request(&env, "POST", "/ctl/send", Some(&body), timeout_ms);
                        (t2, out)
                    }));
                }
                let mut collected: Vec<(String, Result<String, String>)> = Vec::new();
                for h in handles {
                    if let Ok(r) = h.join() {
                        collected.push(r);
                    }
                }
                for (t, out) in collected {
                    match out {
                        Ok(resp) => {
                            let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                            let ok = v.get("ok").and_then(|b| b.as_bool()) == Some(true);
                            if !ok {
                                let e = v
                                    .get("error")
                                    .and_then(|e| e.as_str())
                                    .unwrap_or("request failed")
                                    .to_string();
                                results.push((t, teams::BroadcastState::Failed(e)));
                            } else if let Some(reply) = v.get("reply").and_then(|r| r.as_str()) {
                                results
                                    .push((t, teams::BroadcastState::Answered(reply.to_string())));
                            } else {
                                let id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                                let tid = v.get("thread_id").and_then(|s| s.as_str()).unwrap_or("");
                                if !id.is_empty() && !tid.is_empty() {
                                    println!("#{} thread {} ({})", id, tid, t);
                                }
                                results.push((t, teams::BroadcastState::Pending));
                            }
                        }
                        Err(e) => results.push((
                            t,
                            teams::BroadcastState::Failed(format!("buffdeck-msg: {}", e)),
                        )),
                    }
                }
                let br: Vec<teams::BroadcastResult> = results
                    .iter()
                    .map(|(t, s)| teams::BroadcastResult {
                        target: t.clone(),
                        state: s.clone(),
                    })
                    .collect();
                println!("{}", teams::broadcast_summary(&broadcast_id, &br));
                return teams::broadcast_exit_code(&br);
            }
            let mut failed = false;
            for t in &targets {
                let body = json!({
                    "to": t,
                    "text": text,
                    "from_slot": from_slot,
                    "from_tab": from_tab,
                    "wait": false,
                    "timeout_ms": timeout_ms,
                    "hold_ms": hold_ms,
                    "with_context": with_context,
                    "new_thread": new_thread,
                    "broadcast_id": broadcast_id,
                    "files": files,
                })
                .to_string();
                match ctl_request(&env, "POST", "/ctl/send", Some(&body), 5000) {
                    Ok(resp) => {
                        let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                        let ok = v.get("ok").and_then(|b| b.as_bool()) == Some(true);
                        if !ok {
                            let e = v
                                .get("error")
                                .and_then(|e| e.as_str())
                                .unwrap_or("request failed");
                            eprintln!("{}: buffdeck-msg: {}", t, e);
                            failed = true;
                            continue;
                        }
                        let id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                        let tid = v.get("thread_id").and_then(|s| s.as_str()).unwrap_or("");
                        if !id.is_empty() && !tid.is_empty() {
                            println!("#{} thread {}", id, tid);
                        }
                        if v.get("queued").and_then(|b| b.as_bool()) == Some(true) {
                            let note = v.get("note").and_then(|s| s.as_str()).unwrap_or("");
                            let tail = if note.is_empty() {
                                String::new()
                            } else {
                                format!(" ({})", note)
                            };
                            println!("{}: queued #{} to {}{}", t, id, t, tail);
                        } else {
                            println!("{}: sent #{} to {}", t, id, t);
                        }
                    }
                    Err(e) => {
                        eprintln!("{}: buffdeck-msg: {}", t, e);
                        failed = true;
                    }
                }
            }
            if failed { 1 } else { 0 }
        }
        "followup" | "follow" => {
            let mut timeout_secs = DEFAULT_TIMEOUT_SECS;
            let hold_ms = match mailbox::hold_from_words(rest) {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let mut with_context = false;
            let mut words: Vec<String> = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--timeout" | "-t" => {
                        match rest.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
                            Some(v) => {
                                timeout_secs = v.clamp(1, MAX_TIMEOUT_SECS);
                                i += 2;
                                continue;
                            }
                            None => {
                                eprintln!(
                                    "buffdeck-msg: --timeout needs a number of seconds (1-{})",
                                    MAX_TIMEOUT_SECS
                                );
                                return 1;
                            }
                        }
                    }
                    "--hold" => {
                        i += 2;
                        continue;
                    }
                    w if w.starts_with("--hold=") => {
                        i += 1;
                        continue;
                    }
                    "--with-context" | "--context" => {
                        with_context = true;
                        i += 1;
                        continue;
                    }
                    "--new" => {
                        i += 1;
                        continue;
                    }
                    w => {
                        words.push(w.to_string());
                        i += 1;
                    }
                }
            }
            let Some(id) = words.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!(
                    "buffdeck-msg: missing message id. Try: buffdeck-msg followup <id> \"text\""
                );
                return 1;
            };
            let text = truncate_chars(&collapse_text(&words[1..].join(" ")), MAX_MESSAGE_CHARS);
            if text.is_empty() {
                eprintln!("buffdeck-msg: missing message text");
                return 1;
            }
            let timeout_ms = timeout_secs * 1000;
            let body = json!({
                "id": id,
                "text": text,
                "from_slot": from_slot,
                "from_tab": from_tab,
                "wait": true,
                "timeout_ms": timeout_ms,
                "hold_ms": hold_ms,
                "with_context": with_context,
            })
            .to_string();
            let resp = match ctl_request(&env, "POST", "/ctl/followup", Some(&body), timeout_ms) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                eprintln!("buffdeck-msg: bad response from BuffDeck");
                return 1;
            };
            print_send_outcome(&v, id)
        }
        "pair-show" | "pairshow" => {
            match ctl_request(
                &env,
                "POST",
                "/ctl/pair-show",
                Some(r#"{"human":true}"#),
                4000,
            ) {
                Ok(body) => {
                    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                    let code = v.get("code").and_then(|c| c.as_str()).unwrap_or("");
                    let pc = v.get("pc").and_then(|c| c.as_str()).unwrap_or("");
                    let secs = v
                        .get("expires_in_secs")
                        .and_then(|c| c.as_u64())
                        .unwrap_or(0);
                    if code.is_empty() {
                        eprintln!("buffdeck-msg: could not start pairing on this PC");
                        1
                    } else {
                        println!("pairing code: {}", code);
                        println!("expires in: {}s", secs);
                        println!("pc: {}", pc);
                        println!("On the other PC run: buffdeck-msg pair {} {}", pc, code);
                        0
                    }
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "pair" => {
            let Some(pc) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing PC name. Try: buffdeck-msg pair <pc> <code>");
                return 1;
            };
            let Some(code) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing pairing code. Try: buffdeck-msg pair <pc> <code>");
                return 1;
            };
            let body = json!({"pc": pc, "code": code, "human": true}).to_string();
            match ctl_request(&env, "POST", "/ctl/pair", Some(&body), 8000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    let msg = v
                        .get("message")
                        .and_then(|m| m.as_str())
                        .unwrap_or("paired");
                    println!("{}", msg);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "send-now" | "sendnow" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let body = json!({"id": id}).to_string();
            match ctl_request(&env, "POST", "/ctl/send-now", Some(&body), 5000) {
                Ok(_) => {
                    println!("sending #{} now", id);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "retry" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let body = json!({"id": id}).to_string();
            match ctl_request(&env, "POST", "/ctl/retry", Some(&body), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    let new_id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                    let target_s = v.get("target").and_then(|s| s.as_str()).unwrap_or("");
                    println!("retried #{} as #{} to {}", id, new_id, target_s);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "cancel" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let body = json!({"id": id}).to_string();
            match ctl_request(&env, "POST", "/ctl/cancel", Some(&body), 5000) {
                Ok(_) => {
                    println!("cancelled #{}", id);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "reply" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let text = truncate_chars(&collapse_text(&rest[1..].join(" ")), MAX_REPLY_CHARS);
            if text.is_empty() {
                eprintln!("buffdeck-msg: missing reply text");
                return 1;
            }
            let body = json!({"id": id, "text": text, "from_slot": from_slot}).to_string();
            match ctl_request(&env, "POST", "/ctl/reply", Some(&body), 5000) {
                Ok(_) => {
                    println!("replied #{}", id);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "night" => night_cli(&env, rest),
        "autonomy" | "autonomous" | "auto" => autonomy_cli(&env, rest),
        "bus" => bus_cli(&env, rest, from_slot),
        "coord" => coord_cli(&env, rest, from_slot),
        "claim" => claims_cli(&env, rest, "claim", from_slot),
        "claims" => claims_cli(&env, rest, "claims", from_slot),
        "unclaim" => claims_cli(&env, rest, "unclaim", from_slot),
        "memory" => memory_cli(&env, rest, from_slot),
        "build" => build_cli(&env, rest, from_slot),
        "task" => task_cli(&env, rest, from_slot),
        "a2a" => a2a_cli(&env, rest),
        "mail" => mail_cli(&env, rest, from_slot),
        other => {
            eprintln!("buffdeck-msg: unknown command '{}'", other);
            print_help();
            1
        }
    }
}

/// Parse `autonomy limits` options: `--parallel 1..4` and `--daily 1..999`.
fn parse_autonomy_limits_args(args: &[String]) -> Result<(Option<u32>, Option<u32>), String> {
    let mut par: Option<u32> = None;
    let mut daily: Option<u32> = None;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].trim();
        let (key, val_opt) = match arg.split_once('=') {
            Some((k, v)) => (k, Some(v.trim().to_string())),
            None => (arg, None),
        };
        let target = match key.to_ascii_lowercase().as_str() {
            "--parallel" | "-p" | "--max-parallel" | "--workers" => "parallel",
            "--daily" | "-d" | "--daily-cap" | "--cap" => "daily",
            _ => {
                return Err(format!(
                    "unknown limits option '{}' (use --parallel 1..4 or --daily 1..999)",
                    arg
                ));
            }
        };
        let val = match val_opt {
            Some(v) => v,
            None => {
                i += 1;
                args.get(i)
                    .map(|s| s.trim().to_string())
                    .ok_or_else(|| format!("{} needs a number", key))?
            }
        };
        let n: u32 = val
            .parse()
            .map_err(|_| format!("{} must be a number", key))?;
        if target == "parallel" {
            if !(1..=4).contains(&n) {
                return Err("parallel limit must be 1 to 4".into());
            }
            par = Some(n);
        } else {
            if !(1..=999).contains(&n) {
                return Err("daily dispatch cap must be 1 to 999".into());
            }
            daily = Some(n);
        }
        i += 1;
    }
    if par.is_none() && daily.is_none() {
        return Err(
            "usage: buffdeck-msg autonomy limits [--parallel 1..4] [--daily 1..999]".into(),
        );
    }
    Ok((par, daily))
}

/// Parse `goal template save <id> [--name <label>] --goal "<text>" [--task "<title>"]...`.
fn parse_goal_template_save_args(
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
fn goal_cli(rest: &[String]) -> i32 {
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
fn parse_autonomy_goal_args(args: &[String]) -> Result<(String, String, Option<String>), String> {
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

/// `buffdeck-msg autonomy [status|on|off|run|limits|goal]`: one-switch hands-free mode.
fn autonomy_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let mut sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if sub.is_empty() {
        sub = "status".to_string();
    }
    if sub == "limits" {
        let args = &rest[1..];
        if !args.is_empty() {
            let (par, daily) = match parse_autonomy_limits_args(args) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let mut req = json!({"action": "limits"});
            if let Some(p) = par {
                req["max_parallel"] = json!(p);
            }
            if let Some(d) = daily {
                req["daily_cap"] = json!(d);
            }
            return match ctl_request(env, "POST", "/ctl/autonomy", Some(&req.to_string()), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                        let mut parts = Vec::new();
                        if let Some(p) = par {
                            parts.push(format!("parallel {}", p));
                        }
                        if let Some(d) = daily {
                            parts.push(format!("daily {}", d));
                        }
                        println!(
                            "autonomy limits: {} requested (applied on next tick)",
                            parts.join(" · ")
                        );
                        0
                    } else {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("limits failed")
                        );
                        1
                    }
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            };
        }
        // No options: `autonomy limits` prints the full status (with limits).
        sub = "status".to_string();
    }
    if sub == "goal" || sub == "project" {
        let (name, goal, template) = match parse_autonomy_goal_args(&rest[1..]) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                return 1;
            }
        };
        let mut req = json!({"action": "goal", "name": name.clone(), "goal": goal});
        if let Some(tpl) = &template {
            req["template"] = json!(tpl);
        }
        return match ctl_request(env, "POST", "/ctl/autonomy", Some(&req.to_string()), 10_000) {
            Ok(resp) => {
                let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                    let pname = v
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or(name.as_str());
                    let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
                    let build = v
                        .get("build")
                        .and_then(|b| b.get("id"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("?");
                    let task = v
                        .get("task")
                        .and_then(|t| t.get("id"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("?");
                    println!("goal project: created {} at {}", pname, path);
                    println!("  build: {} · plan task: {}", build, task);
                    if let Some(tpl) = v.get("template") {
                        let tid = tpl.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                        let n = v
                            .get("template_tasks")
                            .and_then(|x| x.as_array())
                            .map(|a| a.len())
                            .unwrap_or(0);
                        println!("  template: {} ({} template tasks)", tid, n);
                    }
                    0
                } else {
                    eprintln!(
                        "buffdeck-msg: {}",
                        v.get("error")
                            .and_then(|x| x.as_str())
                            .unwrap_or("goal project failed")
                    );
                    1
                }
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        };
    }
    let is_status = matches!(sub.as_str(), "status" | "show");
    let req = match sub.as_str() {
        "status" | "show" => json!({"action": "status"}),
        "on" | "start" | "enable" => json!({"action": "on"}),
        "off" | "stop" | "disable" => json!({"action": "off"}),
        "run" | "now" => json!({"action": "run"}),
        "schedule" => {
            let args: Vec<&str> = rest[1..]
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            // A bare `autonomy schedule` must not clear the window by accident.
            let (start, end) = if args.is_empty() {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg autonomy schedule <HH:MM> <HH:MM> | off"
                );
                return 1;
            } else if args[0].eq_ignore_ascii_case("off") || args[0].eq_ignore_ascii_case("none") {
                (String::new(), String::new())
            } else if args.len() >= 2 {
                (args[0].to_string(), args[1].to_string())
            } else {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg autonomy schedule <HH:MM> <HH:MM> | off"
                );
                return 1;
            };
            let req = json!({"action": "schedule", "start": start, "end": end});
            return match ctl_request(env, "POST", "/ctl/autonomy", Some(&req.to_string()), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                        if start.is_empty() {
                            println!("autonomy schedule: off");
                        } else {
                            let norm = |raw: &str| {
                                crate::night::parse_hhmm(raw)
                                    .map(crate::night::fmt_hhmm)
                                    .unwrap_or_else(|| raw.to_string())
                            };
                            println!("autonomy schedule: {} → {}", norm(&start), norm(&end));
                        }
                        0
                    } else {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("schedule failed")
                        );
                        1
                    }
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            };
        }
        other => {
            eprintln!(
                "buffdeck-msg: unknown autonomy command '{}' (use status|on|off|run|schedule|limits|goal)",
                other
            );
            eprintln!(
                "buffdeck-msg: usage: buffdeck-msg autonomy [status|on|off|run|schedule [HH:MM HH:MM|off]|limits [--parallel 1..4] [--daily 1..999]|goal <name> --idea \"<short goal>\" [--template <id>] ]"
            );
            return 1;
        }
    };
    match ctl_request(env, "POST", "/ctl/autonomy", Some(&req.to_string()), 5000) {
        Ok(resp) => {
            let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
            if is_status {
                let on_off = |b: bool| if b { "on" } else { "off" };
                let yes_no = |b: bool| if b { "yes" } else { "no" };
                let get_bool = |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
                let get_str = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("");
                let get_u = |k: &str| v.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
                println!("autonomy: {}", on_off(get_bool("on")));
                println!(
                    "  brain: {} ({})  away: {}  night: {}  auto-dispatch: {}  a2a auto-import: {}  a2a hub: {}",
                    on_off(get_bool("brain")),
                    if get_str("brain_account_name").is_empty() {
                        if get_str("brain_account_label").is_empty() {
                            "-".to_string()
                        } else {
                            get_str("brain_account_label").to_string()
                        }
                    } else if get_str("brain_account_label").is_empty() {
                        get_str("brain_account_name").to_string()
                    } else {
                        format!(
                            "{} {}",
                            get_str("brain_account_label"),
                            get_str("brain_account_name")
                        )
                    },
                    on_off(get_bool("away")),
                    on_off(get_bool("night")),
                    on_off(get_bool("auto_dispatch")),
                    on_off(get_bool("a2a_auto_import")),
                    yes_no(get_bool("a2a_hub"))
                );
                println!(
                    "  board: waiting {} / running {} / needs you {} / done {}; builds active {}, paused {}, failed {}",
                    get_u("waiting"),
                    get_u("running"),
                    get_u("needs_you"),
                    get_u("done"),
                    get_u("builds_active"),
                    get_u("builds_paused"),
                    get_u("builds_failed")
                );
                if !get_bool("schedule_on") {
                    println!("  schedule: off");
                } else {
                    let next = get_str("schedule_next");
                    let next_txt = if next.is_empty() || next == "none" {
                        "none".to_string()
                    } else {
                        format!("{} at {}", next, get_str("schedule_next_at"))
                    };
                    println!(
                        "  schedule: {} → {} · {} · next: {}",
                        get_str("schedule_start"),
                        get_str("schedule_end"),
                        if get_bool("schedule_in_window") {
                            "in window"
                        } else {
                            "outside window"
                        },
                        next_txt
                    );
                }
                if let Some(lim) = v.get("limits") {
                    let num = |k: &str| lim.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
                    let blocked = lim
                        .get("blocked")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false);
                    let tail = if blocked {
                        format!(
                            " · BLOCKED: {}",
                            lim.get("reason")
                                .and_then(|x| x.as_str())
                                .unwrap_or("cap reached")
                        )
                    } else {
                        String::new()
                    };
                    println!(
                        "  limits: {}/{} workers · {}/{} dispatches today ({}){}",
                        num("busy_workers"),
                        num("max_parallel"),
                        num("dispatches_today"),
                        num("daily_cap"),
                        lim.get("day").and_then(|x| x.as_str()).unwrap_or("-"),
                        tail
                    );
                }
                let labels = v
                    .get("idle_labels")
                    .and_then(|x| x.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "none".into());
                println!("  workers idle: {} ({})", get_u("idle_workers"), labels);
                println!("  next: {}", get_str("next_step"));
                let blockers: Vec<&str> = v
                    .get("blockers")
                    .and_then(|x| x.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                    .unwrap_or_default();
                if blockers.is_empty() {
                    println!("  blockers: none");
                } else {
                    for b in blockers {
                        println!("  blocker: {}", b);
                    }
                }
                println!("  runs: {}", get_u("runs"));
                let digest = get_str("digest");
                if digest.is_empty() {
                    println!("  digest: none yet");
                } else {
                    println!("  digest: {}", digest);
                }
                let note = get_str("last_action");
                if !note.is_empty() {
                    println!("  note: {}", note);
                }
                0
            } else if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                let word = match sub.as_str() {
                    "on" | "start" | "enable" => "on",
                    "off" | "stop" | "disable" => "off",
                    _ => "run",
                };
                println!("Autonomy: {} requested.", word);
                0
            } else {
                eprintln!(
                    "buffdeck-msg: {}",
                    v.get("error")
                        .and_then(|x| x.as_str())
                        .unwrap_or("autonomy command failed")
                );
                1
            }
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

/// `buffdeck-msg night on|off|status`: opt-in night mode for the brain.
fn night_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let sub = if sub.is_empty() {
        "status".to_string()
    } else {
        sub
    };
    let is_status = matches!(sub.as_str(), "status" | "show");
    let req = match sub.as_str() {
        "status" | "show" => json!({"action": "status"}),
        "on" | "enable" | "start" => json!({"action": "night", "on": true}),
        "off" | "disable" | "stop" => json!({"action": "night", "on": false}),
        "schedule" => {
            let args: Vec<&str> = rest[1..]
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            let (start, end) = if args.is_empty()
                || args[0].eq_ignore_ascii_case("off")
                || args[0].eq_ignore_ascii_case("none")
            {
                (String::new(), String::new())
            } else if args.len() >= 2 {
                (args[0].to_string(), args[1].to_string())
            } else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg night schedule <HH:MM> <HH:MM> | off");
                return 1;
            };
            let req = json!({"action": "night-schedule", "start": start, "end": end});
            return match ctl_request(env, "POST", "/ctl/brain", Some(&req.to_string()), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                        if start.is_empty() {
                            println!("night schedule: off");
                        } else {
                            println!("night schedule: {} → {}", start, end);
                        }
                        0
                    } else {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("schedule failed")
                        );
                        1
                    }
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            };
        }
        other => {
            eprintln!(
                "buffdeck-msg: unknown night command '{}' (use status|on|off|schedule)",
                other
            );
            return 1;
        }
    };
    let requested_on = matches!(sub.as_str(), "on" | "enable" | "start");
    let first = match ctl_request(env, "POST", "/ctl/brain", Some(&req.to_string()), 5000) {
        Ok(resp) => serde_json::from_str::<Value>(&resp).unwrap_or(Value::Null),
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    if is_status {
        for line in night_status_lines(&first, true, false) {
            println!("{}", line);
        }
        return 0;
    }
    // on/off commands are applied on the next app tick. Wait briefly for the
    // published state so a refused change (for example, no signed-in account)
    // prints the real state and exits nonzero instead of claiming success.
    let mut state = first;
    let mut matched = state.get("night").and_then(|x| x.as_bool()) == Some(requested_on);
    for _ in 0..20 {
        if matched {
            break;
        }
        thread::sleep(Duration::from_millis(100));
        if let Ok(resp) = ctl_request(
            env,
            "POST",
            "/ctl/brain",
            Some(r#"{"action":"status"}"#),
            2000,
        ) && let Ok(v) = serde_json::from_str::<Value>(&resp)
        {
            state = v;
            matched = state.get("night").and_then(|x| x.as_bool()) == Some(requested_on);
        }
    }
    for line in night_status_lines(&state, false, requested_on) {
        println!("{}", line);
    }
    if matched {
        0
    } else {
        let note = state
            .get("note")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim();
        if note.is_empty() {
            eprintln!(
                "buffdeck-msg: night mode did not turn {}.",
                if requested_on { "on" } else { "off" }
            );
        } else {
            eprintln!(
                "buffdeck-msg: night mode did not turn {}: {}",
                if requested_on { "on" } else { "off" },
                note
            );
        }
        1
    }
}

/// Output lines for `buffdeck-msg night status|on|off`.
fn night_status_lines(v: &Value, is_status: bool, requested_on: bool) -> Vec<String> {
    let on_off = |b: bool| if b { "on" } else { "off" };
    let night = v
        .get("night")
        .and_then(|x| x.as_bool())
        .unwrap_or(requested_on);
    let mut lines = vec![format!("night: {}", on_off(night))];
    if is_status {
        lines.push(format!(
            "  brain: {}",
            on_off(v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false))
        ));
        lines.push(format!(
            "  away: {}  sleeping: {}",
            on_off(v.get("away").and_then(|x| x.as_bool()).unwrap_or(false)),
            if v.get("sleeping").and_then(|x| x.as_bool()).unwrap_or(false) {
                "yes"
            } else {
                "no"
            }
        ));
        let sched_start = v
            .get("night_schedule_start")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        let sched_end = v
            .get("night_schedule_end")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        lines.push(format!(
            "  schedule: {}",
            if sched_start.is_empty() || sched_end.is_empty() {
                "off".to_string()
            } else {
                format!("{} → {}", sched_start, sched_end)
            }
        ));
        let ended = v
            .get("night_end_reason")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        if !night && !ended.trim().is_empty() {
            lines.push(format!("  last ended: {}", ended.trim()));
        }
        let fails = v
            .get("failover_count")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        if fails > 0 {
            lines.push(format!("  failovers: {}", fails));
        }
    }
    lines
}

/// Split `worker <cmd> [--pc NAME|-p NAME] ...` options. Options are accepted
/// only before the first positional so prompt text or ids keep such words.
fn worker_pc_and_args(rest: &[String]) -> Result<(Option<String>, &[String]), String> {
    let mut pc: Option<String> = None;
    let mut i = 1;
    while i < rest.len() {
        match rest[i].as_str() {
            "--pc" | "-p" => {
                let Some(val) = rest
                    .get(i + 1)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty() && !s.starts_with('-'))
                else {
                    return Err("buffdeck-msg: --pc needs a paired PC name".to_string());
                };
                pc = Some(val.to_string());
                i += 2;
            }
            _ => break,
        }
    }
    Ok((pc, &rest[i..]))
}

/// Parse `worker send [--pc NAME] <target> <text...>`. Options are accepted
/// only before the target so prompt text that contains `--pc`/`-p` stays text.
fn parse_worker_send_args(rest: &[String]) -> Result<(Option<String>, String, String), String> {
    let (pc, args) = worker_pc_and_args(rest)?;
    let Some(target) = args.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        return Err(
            "buffdeck-msg: usage: buffdeck-msg worker send [--pc NAME] <alias|heavy|support> <text>"
                .to_string(),
        );
    };
    Ok((pc, target.to_string(), args[1..].join(" ")))
}

/// `buffdeck-msg worker ...`: queue prompts for non-Freebuff provider workers.
/// Freebuff targets are refused by the queue itself.
fn worker_cli(rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let now = crate::util::now_ms();
    let usage = || {
        println!("Provider worker queue (non-Freebuff only; never injects Freebuff)");
        println!("  buffdeck-msg worker send [--pc NAME] <alias|heavy|support> <text>");
        println!("  buffdeck-msg worker status [--pc NAME] | list");
        println!("  buffdeck-msg worker cancel [--pc NAME] <id>");
        println!("  buffdeck-msg worker clear");
        println!(
            "    --pc NAME uses a paired PC over signed agent trust (needs BuffDeck running here and there); without --pc, status and cancel act on this PC and work with the app closed"
        );
    };
    let print_local_status = || -> i32 {
        let jobs = crate::worker_queue::jobs();
        let pending = jobs.iter().filter(|j| j.is_pending()).count();
        println!(
            "worker queue: {} pending · {} kept jobs (Freebuff is never a worker target)",
            pending,
            jobs.len()
        );
        if jobs.is_empty() {
            println!("no worker jobs yet. Use: buffdeck-msg worker send kilo \"run the tests\"");
            return 0;
        }
        for j in jobs.iter().rev() {
            let slot = j.slot.map(|s| format!(" slot {}", s)).unwrap_or_default();
            let note = if j.note.is_empty() {
                String::new()
            } else {
                format!(" · {}", j.note)
            };
            println!(
                "  {} -> {} · {}{}{} · {}",
                j.id,
                j.target,
                j.status,
                slot,
                note,
                crate::util::one_line(&j.text, 72)
            );
        }
        0
    };
    match sub.as_str() {
        "" => return print_local_status(),
        "help" | "-h" | "--help" => {
            usage();
            return 0;
        }
        "status" | "list" | "ls" => {
            let (pc, args) = match worker_pc_and_args(rest) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            if !args.is_empty() {
                eprintln!("buffdeck-msg: usage: buffdeck-msg worker status [--pc NAME]");
                return 1;
            }
            let Some(pc) = pc else {
                return print_local_status();
            };
            let env = match read_ctl_env() {
                Ok(e) => e,
                Err(e) => {
                    eprintln!(
                        "buffdeck-msg: remote worker status needs BuffDeck running ({})",
                        e
                    );
                    return 1;
                }
            };
            let body = json!({"peer": &pc}).to_string();
            let resp = match ctl_request(&env, "POST", "/ctl/worker-list", Some(&body), 9000) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                eprintln!("buffdeck-msg: bad response from BuffDeck");
                return 1;
            };
            if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                eprintln!(
                    "buffdeck-msg: {}",
                    v.get("error")
                        .and_then(|e| e.as_str())
                        .unwrap_or("remote worker status failed")
                );
                return 1;
            }
            let peer_name = v.get("peer").and_then(|x| x.as_str()).unwrap_or(&pc);
            let pending = v.get("pending").and_then(|x| x.as_u64()).unwrap_or(0);
            let jobs = v
                .get("jobs")
                .and_then(|x| x.as_array())
                .cloned()
                .unwrap_or_default();
            let kept = v
                .get("total")
                .and_then(|x| x.as_u64())
                .unwrap_or(jobs.len() as u64);
            println!(
                "worker queue on {}: {} pending · {} kept jobs (Freebuff is never a worker target)",
                peer_name, pending, kept
            );
            if jobs.is_empty() {
                println!("no worker jobs on {}", peer_name);
                return 0;
            }
            for j in &jobs {
                let slot = j
                    .get("slot")
                    .and_then(|x| x.as_u64())
                    .map(|s| format!(" slot {}", s))
                    .unwrap_or_default();
                let note = j
                    .get("note")
                    .and_then(|x| x.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| format!(" · {}", s))
                    .unwrap_or_default();
                println!(
                    "  {} -> {} · {}{}{} · {}",
                    j.get("id").and_then(|x| x.as_str()).unwrap_or("?"),
                    j.get("target").and_then(|x| x.as_str()).unwrap_or("?"),
                    j.get("status").and_then(|x| x.as_str()).unwrap_or("?"),
                    slot,
                    note,
                    crate::util::one_line(j.get("text").and_then(|x| x.as_str()).unwrap_or(""), 72)
                );
            }
            if v.get("truncated").and_then(|x| x.as_bool()) == Some(true) {
                println!("  … newest {} shown; older jobs are not listed", jobs.len());
            }
            0
        }
        "send" | "add" | "push" | "run" => {
            let (pc, target, text) = match parse_worker_send_args(rest) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            if let Some(pc) = pc {
                let body = json!({"target": target, "text": text, "peer": &pc}).to_string();
                let env = match read_ctl_env() {
                    Ok(e) => e,
                    Err(e) => {
                        eprintln!(
                            "buffdeck-msg: remote worker send needs BuffDeck running ({})",
                            e
                        );
                        return 1;
                    }
                };
                return match ctl_request(&env, "POST", "/ctl/worker-send", Some(&body), 9000) {
                    Ok(resp) => {
                        let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                            eprintln!("buffdeck-msg: bad response from BuffDeck");
                            return 1;
                        };
                        if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                            eprintln!(
                                "buffdeck-msg: {}",
                                v.get("error")
                                    .and_then(|e| e.as_str())
                                    .unwrap_or("remote worker send failed")
                            );
                            return 1;
                        }
                        let job = v.get("job").cloned().unwrap_or(Value::Null);
                        println!(
                            "worker job {} queued for {} on {}",
                            job.get("id").and_then(|x| x.as_str()).unwrap_or("?"),
                            job.get("target")
                                .and_then(|x| x.as_str())
                                .unwrap_or(target.as_str()),
                            v.get("peer").and_then(|x| x.as_str()).unwrap_or(&pc)
                        );
                        0
                    }
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        1
                    }
                };
            }
            match crate::worker_queue::enqueue(&target, &text, now) {
                Ok(job) => {
                    let pending = crate::worker_queue::pending_count();
                    println!(
                        "worker job {} queued for {} ({} pending). BuffDeck delivers it to the provider terminal when running.",
                        job.id, job.target, pending
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "cancel" | "rm" | "remove" => {
            let (pc, args) = match worker_pc_and_args(rest) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            let Some(id) = args.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg worker cancel [--pc NAME] <id>");
                return 1;
            };
            if args.len() != 1 {
                eprintln!("buffdeck-msg: usage: buffdeck-msg worker cancel [--pc NAME] <id>");
                return 1;
            }
            if let Some(pc) = pc {
                let env = match read_ctl_env() {
                    Ok(e) => e,
                    Err(e) => {
                        eprintln!(
                            "buffdeck-msg: remote worker cancel needs BuffDeck running ({})",
                            e
                        );
                        return 1;
                    }
                };
                let body = json!({"id": id, "peer": &pc}).to_string();
                return match ctl_request(&env, "POST", "/ctl/worker-cancel", Some(&body), 9000) {
                    Ok(resp) => {
                        let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                            eprintln!("buffdeck-msg: bad response from BuffDeck");
                            return 1;
                        };
                        if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                            eprintln!(
                                "buffdeck-msg: {}",
                                v.get("error")
                                    .and_then(|e| e.as_str())
                                    .unwrap_or("remote worker cancel failed")
                            );
                            return 1;
                        }
                        println!(
                            "worker job {} cancelled on {}",
                            v.get("id").and_then(|x| x.as_str()).unwrap_or(id),
                            v.get("peer").and_then(|x| x.as_str()).unwrap_or(&pc)
                        );
                        0
                    }
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        1
                    }
                };
            }
            if crate::worker_queue::cancel(id, now) {
                println!("worker job {} cancelled", id);
                0
            } else {
                eprintln!("buffdeck-msg: no pending worker job {}", id);
                1
            }
        }
        "clear" | "clean" => {
            let n = crate::worker_queue::clear_finished();
            println!("cleared {} finished worker job(s)", n);
            0
        }
        other => {
            eprintln!("buffdeck-msg: unknown worker command '{}'", other);
            usage();
            1
        }
    }
}

/// `buffdeck-msg handoff ...`: computer-use tasks from other agents for
/// Freebuff. A handoff is only stored and listed; it never launches Freebuff,
/// types into a terminal, or spends tokens. The human presses **Use in
/// Freebuff** in WORKBENCH (which opens VISUAL → CHAT and loads the text into
/// the Freebuff composer) and then presses Enter.
fn handoff_cli(rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let now = crate::util::now_ms();
    let usage = || {
        println!(
            "Handoffs for Freebuff: computer-use tasks from other agents (Freebuff tabs stay human-started)"
        );
        println!(
            "  buffdeck-msg handoff send [--from NAME] <text>   save a handoff (Use in Freebuff loads the Freebuff chat composer)"
        );
        println!("  buffdeck-msg handoff status | list");
        println!("  buffdeck-msg handoff done <id> | cancel <id> | clear");
    };
    match sub.as_str() {
        "" | "help" | "-h" | "--help" | "status" | "list" | "ls" => {
            if matches!(sub.as_str(), "help" | "-h" | "--help") {
                usage();
                return 0;
            }
            let items = crate::handoff::items();
            let open = items.iter().filter(|h| h.is_open()).count();
            println!(
                "handoffs for Freebuff: {} open · {} kept (hosted helpers, providers, and the phone can ask; Freebuff tabs stay human-started)",
                open,
                items.len()
            );
            if items.is_empty() {
                println!(
                    "no handoffs yet. Use: buffdeck-msg handoff send \"open the browser and download the invoice\""
                );
                return 0;
            }
            for h in items.iter().rev() {
                let tab = h.tab.map(|t| format!(" tab {}", t)).unwrap_or_default();
                println!(
                    "  {} · from {} · {}{} · {}",
                    h.id,
                    h.from,
                    h.status,
                    tab,
                    crate::util::one_line(&h.text, 72)
                );
            }
            0
        }
        "send" | "add" | "new" | "push" => {
            // `--from NAME` is only read before the task text; anything after
            // the first task word (including "--from") stays part of the task.
            let mut from = "cli".to_string();
            let mut i = 1;
            while i < rest.len() && rest[i].trim() == "--from" {
                let Some(name) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                    eprintln!(
                        "buffdeck-msg: --from needs a name (usage: buffdeck-msg handoff send [--from NAME] <text>)"
                    );
                    return 1;
                };
                from = name.to_string();
                i += 2;
            }
            let text = rest[i.min(rest.len())..].join(" ");
            if text.trim().is_empty() {
                eprintln!("buffdeck-msg: usage: buffdeck-msg handoff send [--from NAME] <text>");
                return 1;
            }
            match crate::handoff::enqueue(&from, &text, now) {
                Ok(item) => {
                    let open = crate::handoff::open_count();
                    println!(
                        "Handoff {} saved for Freebuff from {} ({} open). Use it in WORKBENCH → Freebuff center: press Use in Freebuff, check the text, then press Enter.",
                        item.id, item.from, open
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "done" | "finish" | "rm" | "remove" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg handoff done <id>");
                return 1;
            };
            if crate::handoff::done(id, now) {
                println!("handoff {} marked done", id);
                0
            } else {
                eprintln!("buffdeck-msg: no open handoff {}", id);
                1
            }
        }
        "cancel" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg handoff cancel <id>");
                return 1;
            };
            if crate::handoff::cancel(id, now) {
                println!("handoff {} cancelled", id);
                0
            } else {
                eprintln!("buffdeck-msg: no open handoff {}", id);
                1
            }
        }
        "clear" | "clean" => {
            let n = crate::handoff::clear_finished();
            println!("cleared {} finished handoff(s)", n);
            0
        }
        other => {
            eprintln!("buffdeck-msg: unknown handoff command '{}'", other);
            usage();
            1
        }
    }
}

/// `buffdeck-msg mesh ...`: provider-neutral, zero-token agent notes on top of
/// the shared bus. No chat start, no prompt injection, no LLM call. Works for
/// every provider alias without needing the BuffDeck app to be open.
fn mesh_cli(rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let flag = |name: &str| -> Option<String> {
        rest.iter()
            .position(|w| w == name)
            .and_then(|i| rest.get(i + 1))
            .map(|s| s.trim().to_string())
    };
    let me = || -> Result<String, String> {
        match crate::agent_mesh::agent_from_env() {
            Some(a) if a != "user" => Ok(a),
            _ => Err("this agent needs a BUFFDECK_AGENT alias (BuffDeck sets it automatically in provider tabs)".into()),
        }
    };
    let sender =
        || -> String { crate::agent_mesh::agent_from_env().unwrap_or_else(|| "user".into()) };
    match sub.as_str() {
        "" | "help" | "list" | "agents" | "roster" => {
            println!(
                "Agent mesh · simple zero-token notes between agents (no prompts, no LLM calls)"
            );
            println!("  alias       role");
            for (alias, note, active) in crate::agent_mesh::roster() {
                if !active {
                    continue;
                }
                println!("  {:<11} {}", alias, note);
            }
            println!("  all         broadcast to every agent inbox");
            println!();
            println!("usage: buffdeck-msg mesh send <to|all> <text>");
            println!("       buffdeck-msg mesh sync [<peer>]");
            println!("       buffdeck-msg mesh inbox [--peek]");
            println!("       buffdeck-msg mesh wait [--timeout N]");
            println!("       buffdeck-msg mesh status");
            println!("       buffdeck-msg mesh whoami");
            println!("your alias comes from BUFFDECK_AGENT (set automatically in provider tabs).");
            println!(
                "send syncs to paired PCs while BuffDeck runs; notes sent with the app closed queue for LAN sync; mesh sync pulls missed events and flushes the queue (needs BuffDeck)."
            );
            0
        }
        "whoami" => {
            let s = sender();
            println!("{}", s);
            0
        }
        "send" | "say" | "note" => {
            let Some(to) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg mesh send <to|all> <text>");
                return 1;
            };
            let text = rest[2..].join(" ");
            if text.trim().is_empty() {
                eprintln!("buffdeck-msg: missing note text");
                return 1;
            }
            let from = match crate::agent_mesh::clean_sender(&sender()) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let to_clean = match crate::agent_mesh::canonical_recipient(to) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let text_clean = match crate::agent_mesh::clean_text(&text) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            // With BuffDeck running, let the app store the note and push it to
            // paired PCs over the signed bus. If the app is closed, fall back
            // to the local bus so mesh notes still work offline.
            if let Ok(env) = read_ctl_env() {
                let body = json!({"to": &to_clean, "text": &text_clean, "from": &from}).to_string();
                match ctl_request(&env, "POST", "/ctl/mesh-send", Some(&body), 6000) {
                    Ok(resp) => {
                        let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                            eprintln!("buffdeck-msg: bad response from BuffDeck");
                            return 1;
                        };
                        if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                            eprintln!(
                                "buffdeck-msg: {}",
                                v.get("error")
                                    .and_then(|e| e.as_str())
                                    .unwrap_or("mesh send failed")
                            );
                            return 1;
                        }
                        let seq = v
                            .get("event")
                            .and_then(|e| e.get("seq"))
                            .and_then(|x| x.as_u64())
                            .unwrap_or(0);
                        let pushed = v
                            .get("pushed")
                            .and_then(|x| x.as_array())
                            .map(|a| a.len())
                            .unwrap_or(0);
                        if pushed > 0 {
                            println!(
                                "sent seq {} to {} (pushed {} peer(s))",
                                seq, to_clean, pushed
                            );
                        } else {
                            println!("sent seq {} to {}", seq, to_clean);
                        }
                        if let Some(errs) = v.get("errors").and_then(|x| x.as_array()) {
                            for e in errs {
                                if let Some(s) = e.as_str() {
                                    eprintln!("buffdeck-msg: {}", s);
                                }
                            }
                        }
                        return 0;
                    }
                    Err(e) if ctl_unreachable(&e) => {}
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        return 1;
                    }
                }
            }
            match crate::agent_mesh::send(&from, &to_clean, &text_clean, now_ms()) {
                Ok(ev) => {
                    match crate::agent_mesh::outbox_enqueue(&ev) {
                        Ok(()) => println!(
                            "sent seq {} to {} (local only; queued for LAN sync when BuffDeck starts)",
                            ev.seq, to_clean
                        ),
                        Err(e) => {
                            println!("sent seq {} to {}", ev.seq, to_clean);
                            eprintln!("buffdeck-msg: could not queue LAN sync: {}", e);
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
        "sync" | "pull" => {
            let env = match read_ctl_env() {
                Ok(e) => e,
                Err(e) => {
                    eprintln!("buffdeck-msg: mesh sync needs BuffDeck running ({})", e);
                    return 1;
                }
            };
            let peer = rest
                .get(1)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let body = json!({"peer": peer}).to_string();
            match ctl_request(&env, "POST", "/ctl/bus-pull", Some(&body), 12000) {
                Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                    Ok(v) => report_bus_pull(&v),
                    Err(_) => {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        1
                    }
                },
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "inbox" | "read" | "ls" => {
            let alias = match me() {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let peek = rest.iter().any(|w| w == "--peek" || w == "-p");
            match crate::agent_mesh::inbox(&alias, peek) {
                Ok((msgs, _)) => {
                    if msgs.is_empty() {
                        println!("no new mesh notes for {}", alias);
                    } else {
                        for m in &msgs {
                            println!("{}", crate::agent_mesh::format_message(m));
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
        "wait" => {
            let alias = match me() {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let secs: u64 = flag("--timeout")
                .or_else(|| flag("-t"))
                .and_then(|s| s.parse().ok())
                .unwrap_or(crate::agent_mesh::DEFAULT_WAIT_SECS)
                .min(crate::agent_mesh::MAX_WAIT_SECS);
            match crate::agent_mesh::wait(&alias, secs * 1000) {
                Ok((msgs, _)) => {
                    if msgs.is_empty() {
                        println!("no mesh notes for {} within {}s", alias, secs);
                        return 2;
                    }
                    for m in &msgs {
                        println!("{}", crate::agent_mesh::format_message(m));
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "status" => {
            let alias = match me() {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let cursor = crate::agent_mesh::read_cursor(&alias);
            let (msgs, _) = match crate::agent_mesh::inbox(&alias, true) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            println!(
                "mesh: {} · cursor seq {} · {} unread · bus head {}",
                alias,
                cursor,
                msgs.len(),
                crate::bus::head_seq()
            );
            0
        }
        other => {
            eprintln!("buffdeck-msg: unknown mesh command '{}'", other);
            eprintln!(
                "usage: buffdeck-msg mesh send <to|all> <text> | sync [<peer>] | inbox [--peek] | wait [--timeout N] | status | list | whoami"
            );
            1
        }
    }
}

/// `buffdeck-msg bus ...`: shared agent bus (topics + blocking wait). No chat
/// start, no prompt, no LLM call.
fn bus_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let flag = |name: &str| -> Option<String> {
        rest.iter()
            .position(|w| w == name)
            .and_then(|i| rest.get(i + 1))
            .map(|s| s.trim().to_string())
    };
    match sub.as_str() {
        "" | "status" => match ctl_request(env, "POST", "/ctl/bus-status", Some("{}"), 4000) {
            Ok(body) => {
                let Ok(v) = serde_json::from_str::<Value>(&body) else {
                    eprintln!("buffdeck-msg: bad response from BuffDeck");
                    return 1;
                };
                println!(
                    "Bus: {} events, head seq {}",
                    v.get("total").and_then(|x| x.as_u64()).unwrap_or(0),
                    v.get("head").and_then(|x| x.as_u64()).unwrap_or(0)
                );
                if let Some(topics) = v.get("topics").and_then(|x| x.as_array()) {
                    for t in topics {
                        println!(
                            "  {}  {}",
                            t.get("topic").and_then(|x| x.as_str()).unwrap_or("?"),
                            t.get("count").and_then(|x| x.as_u64()).unwrap_or(0)
                        );
                    }
                }
                0
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        },
        "post" | "pub" | "publish" => {
            let Some(topic) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg bus post <topic> <text>");
                return 1;
            };
            let text = rest[2..].join(" ");
            if text.trim().is_empty() {
                eprintln!("buffdeck-msg: missing bus text");
                return 1;
            }
            // Freebuff tabs keep their slot labels (a1..a4) on the shared bus;
            // provider tabs have no slot and use their mesh alias instead.
            let from_agent = if from_slot.is_some() {
                None
            } else {
                crate::agent_mesh::agent_from_env()
            };
            let body = json!({
                "topic": topic,
                "text": text,
                "from_slot": from_slot,
                "from_agent": from_agent
            })
            .to_string();
            match ctl_request(env, "POST", "/ctl/bus-post", Some(&body), 8000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let seq = v
                        .get("event")
                        .and_then(|e| e.get("seq"))
                        .and_then(|x| x.as_u64())
                        .unwrap_or(0);
                    let pushed = v
                        .get("pushed")
                        .and_then(|x| x.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    println!("posted seq {} (pushed to {} PC(s))", seq, pushed);
                    if let Some(errs) = v.get("errors").and_then(|x| x.as_array()) {
                        for e in errs {
                            if let Some(s) = e.as_str() {
                                eprintln!("buffdeck-msg: {}", s);
                            }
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
        "read" | "ls" | "list" => {
            let topic = flag("--topic").or_else(|| flag("-t"));
            let since: u64 = flag("--since").and_then(|s| s.parse().ok()).unwrap_or(0);
            let limit: u64 = flag("--limit").and_then(|s| s.parse().ok()).unwrap_or(20);
            let body = json!({"topic": topic, "since": since, "limit": limit}).to_string();
            match ctl_request(env, "POST", "/ctl/bus-read", Some(&body), 4000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let evs = v
                        .get("events")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if evs.is_empty() {
                        println!("No bus events.");
                    }
                    for e in &evs {
                        print_bus_event(e);
                    }
                    println!(
                        "head seq {}",
                        v.get("head").and_then(|x| x.as_u64()).unwrap_or(0)
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "wait" => {
            let topic = flag("--topic").or_else(|| flag("-t"));
            let since: u64 = flag("--since").and_then(|s| s.parse().ok()).unwrap_or(0);
            let secs: u64 = flag("--timeout")
                .and_then(|s| s.parse().ok())
                .unwrap_or(crate::bus::DEFAULT_WAIT_SECS)
                .clamp(1, crate::bus::MAX_WAIT_SECS);
            let body =
                json!({"topic": topic, "since": since, "timeout_ms": secs * 1000}).to_string();
            match ctl_request(
                env,
                "POST",
                "/ctl/bus-wait",
                Some(&body),
                secs * 1000 + 5000,
            ) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let evs = v
                        .get("events")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if evs.is_empty() {
                        println!("No new bus events (timeout {}s).", secs);
                        return 2;
                    }
                    for e in &evs {
                        print_bus_event(e);
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "pull" | "sync" => {
            let peer = rest
                .get(1)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let body = json!({"peer": peer}).to_string();
            match ctl_request(env, "POST", "/ctl/bus-pull", Some(&body), 10000) {
                Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                    Ok(v) => report_bus_pull(&v),
                    Err(_) => {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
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
            eprintln!("buffdeck-msg: unknown bus command '{}'", other);
            eprintln!(
                "usage: buffdeck-msg bus post <topic> <text> | read [--topic T] [--since N] [--limit N] | wait [--topic T] [--since N] [--timeout N] | status | pull [<peer>]"
            );
            1
        }
    }
}

/// `buffdeck-msg coord claim|renew|status|release [--ttl N]`:
/// the cross-PC coordinator lease (one PC/brain in control at a time).
fn coord_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let action = if sub.is_empty() {
        "status".to_string()
    } else {
        sub
    };
    let is_claim = matches!(action.as_str(), "claim" | "renew");
    if !matches!(action.as_str(), "claim" | "renew" | "status" | "release") {
        eprintln!(
            "buffdeck-msg: unknown coord command '{}' (use claim|renew|status|release)",
            action
        );
        return 1;
    }
    let mut body = json!({"action": action, "from_slot": from_slot});
    if is_claim
        && let Some(ttl) = rest
            .iter()
            .position(|w| w == "--ttl")
            .and_then(|i| rest.get(i + 1))
            .and_then(|s| s.parse::<u64>().ok())
    {
        body["ttl_ms"] = json!(ttl.saturating_mul(1000));
    }
    match ctl_request(env, "POST", "/ctl/coord", Some(&body.to_string()), 4000) {
        Ok(resp) => {
            let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                eprintln!("buffdeck-msg: bad response from BuffDeck");
                return 1;
            };
            if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                eprintln!(
                    "buffdeck-msg: {}",
                    v.get("error")
                        .and_then(|e| e.as_str())
                        .unwrap_or("coordinator error")
                );
                return 1;
            }
            let now = now_ms();
            match action.as_str() {
                "claim" | "renew" => {
                    let lease = &v["lease"];
                    let owner = lease.get("owner").and_then(|x| x.as_str()).unwrap_or("?");
                    let until = lease.get("until_ms").and_then(|x| x.as_i64()).unwrap_or(0);
                    let secs = ((until - now).max(0) + 999) / 1000;
                    println!("coordinator: {} until {}s", owner, secs);
                    0
                }
                "status" => {
                    if v.get("active").and_then(|x| x.as_bool()) == Some(true) {
                        let lease = &v["lease"];
                        let owner = lease.get("owner").and_then(|x| x.as_str()).unwrap_or("?");
                        let until = lease.get("until_ms").and_then(|x| x.as_i64()).unwrap_or(0);
                        let secs = ((until - now).max(0) + 999) / 1000;
                        println!("coordinator: {} (active, {}s left)", owner, secs);
                    } else {
                        println!("coordinator: free");
                    }
                    0
                }
                _ => {
                    if v.get("released").and_then(|x| x.as_bool()) == Some(true) {
                        println!("coordinator released");
                    } else {
                        println!("coordinator was not held by you");
                    }
                    0
                }
            }
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

/// `buffdeck-msg claim ...`: shared file claims with expiry so two agents do
/// not edit the same file. `claim` / `claims` (list) / `unclaim` aliases.
fn claims_cli(env: &CtlEnv, rest: &[String], cmd: &str, from_slot: Option<usize>) -> i32 {
    let flag_val = |name: &str| -> Option<String> {
        rest.iter()
            .position(|w| w == name)
            .and_then(|i| rest.get(i + 1))
            .map(|s| s.trim().to_string())
    };
    let is_list = cmd == "claims"
        || (cmd == "claim"
            && rest
                .first()
                .map(|s| {
                    matches!(
                        s.trim().to_ascii_lowercase().as_str(),
                        "list" | "ls" | "status"
                    )
                })
                .unwrap_or(false));
    if is_list {
        return match ctl_request(env, "POST", "/ctl/claims", Some("{}"), 4000) {
            Ok(resp) => {
                let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                    eprintln!("buffdeck-msg: bad response from BuffDeck");
                    return 1;
                };
                let list = v
                    .get("claims")
                    .and_then(|x| x.as_array())
                    .cloned()
                    .unwrap_or_default();
                if list.is_empty() {
                    println!("No active claims.");
                    return 0;
                }
                let now = now_ms();
                for c in &list {
                    let path = c.get("path").and_then(|x| x.as_str()).unwrap_or("?");
                    let owner = c.get("owner").and_then(|x| x.as_str()).unwrap_or("?");
                    let note = c.get("note").and_then(|x| x.as_str()).unwrap_or("");
                    let until = c.get("until_ms").and_then(|x| x.as_i64()).unwrap_or(0);
                    let secs = ((until - now).max(0) + 999) / 1000;
                    if note.is_empty() {
                        println!("[{}s] {}  {}", secs, path, owner);
                    } else {
                        println!("[{}s] {}  {}  {}", secs, path, owner, note);
                    }
                }
                0
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        };
    }
    let is_release = cmd == "unclaim"
        || (cmd == "claim"
            && rest
                .first()
                .map(|s| {
                    matches!(
                        s.trim().to_ascii_lowercase().as_str(),
                        "release" | "rm" | "unclaim" | "drop"
                    )
                })
                .unwrap_or(false));
    if is_release {
        let path = if cmd == "unclaim" {
            rest.first().map(|s| s.trim().to_string())
        } else {
            rest.get(1).map(|s| s.trim().to_string())
        };
        let Some(path) = path.filter(|s| !s.is_empty()) else {
            eprintln!("buffdeck-msg: usage: buffdeck-msg claim release <path> [--owner NAME]");
            return 1;
        };
        let mut body = json!({"path": path, "from_slot": from_slot});
        if let Some(o) = flag_val("--owner") {
            body["owner"] = json!(o);
        }
        return match ctl_request(
            env,
            "POST",
            "/ctl/claim-release",
            Some(&body.to_string()),
            4000,
        ) {
            Ok(resp) => {
                let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                    eprintln!("buffdeck-msg: bad response from BuffDeck");
                    return 1;
                };
                if v.get("released").and_then(|x| x.as_bool()) == Some(true) {
                    println!("released {}", path);
                } else {
                    println!("claim on {} was not held by you", path);
                }
                0
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        };
    }
    // New claim.
    let Some(path) = rest
        .first()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        eprintln!(
            "buffdeck-msg: usage: buffdeck-msg claim <path> [--note text] [--ttl N] [--owner NAME]"
        );
        return 1;
    };
    // `--note` takes every following word until the next `--flag`.
    let mut note = String::new();
    if let Some(i) = rest.iter().position(|w| w == "--note") {
        for w in &rest[i + 1..] {
            if w.starts_with("--") {
                break;
            }
            if !note.is_empty() {
                note.push(' ');
            }
            note.push_str(w);
        }
    }
    let mut body = json!({"path": path, "note": note, "from_slot": from_slot});
    if let Some(ttl) = flag_val("--ttl").and_then(|s| s.parse::<u64>().ok()) {
        body["ttl_ms"] = json!(ttl.saturating_mul(1000));
    }
    if let Some(o) = flag_val("--owner") {
        body["owner"] = json!(o);
    }
    match ctl_request(env, "POST", "/ctl/claim", Some(&body.to_string()), 4000) {
        Ok(resp) => {
            let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                eprintln!("buffdeck-msg: bad response from BuffDeck");
                return 1;
            };
            if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                eprintln!(
                    "buffdeck-msg: {}",
                    v.get("error")
                        .and_then(|e| e.as_str())
                        .unwrap_or("claim error")
                );
                return 1;
            }
            let now = now_ms();
            let claim = &v["claim"];
            let path = claim.get("path").and_then(|x| x.as_str()).unwrap_or("?");
            let owner = claim.get("owner").and_then(|x| x.as_str()).unwrap_or("?");
            let until = claim.get("until_ms").and_then(|x| x.as_i64()).unwrap_or(0);
            let secs = ((until - now).max(0) + 999) / 1000;
            println!("claimed {} by {} until {}s", path, owner, secs);
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

fn print_bus_event(e: &Value) {
    let seq = e.get("seq").and_then(|x| x.as_u64()).unwrap_or(0);
    let topic = e.get("topic").and_then(|x| x.as_str()).unwrap_or("?");
    let from = e.get("from").and_then(|x| x.as_str()).unwrap_or("?");
    let text = e.get("text").and_then(|x| x.as_str()).unwrap_or("");
    println!("[{}] #{} {}: {}", seq, topic, from, text);
}

/// Remove `name` and its value from `words`; returns the first value found.
fn take_flag(words: &[String], name: &str) -> (Option<String>, Vec<String>) {
    let mut val: Option<String> = None;
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if words[i] == name {
            if val.is_none() {
                val = words.get(i + 1).map(|s| s.trim().to_string());
            }
            i += 2;
        } else {
            out.push(words[i].clone());
            i += 1;
        }
    }
    (val, out)
}

fn print_memory_note(n: &Value) {
    let id = n.get("id").and_then(|x| x.as_str()).unwrap_or("?");
    let kind = n.get("kind").and_then(|x| x.as_str()).unwrap_or("note");
    let project = n.get("project").and_then(|x| x.as_str()).unwrap_or("");
    let from = n.get("from").and_then(|x| x.as_str()).unwrap_or("?");
    let at = n.get("at").and_then(|x| x.as_i64()).unwrap_or(0);
    let text = n.get("text").and_then(|x| x.as_str()).unwrap_or("");
    let proj = if project.is_empty() { "-" } else { project };
    println!("[{}] {} {}: {} @{}: {}", id, kind, proj, from, at, text);
}

/// `buffdeck-msg memory ...`: shared memory notes (zero cost, file-only).
fn memory_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    match sub.as_str() {
        "add" | "save" => {
            let (project, words) = take_flag(&rest[1..], "--project");
            let kind = words
                .first()
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            let text = words[1.min(words.len())..].join(" ");
            if kind.is_empty() || text.trim().is_empty() {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg memory add <kind> <text> [--project P]"
                );
                return 1;
            }
            let body = json!({
                "kind": kind,
                "project": project.unwrap_or_default(),
                "text": text,
                "from_slot": from_slot
            })
            .to_string();
            match ctl_request(env, "POST", "/ctl/memory-add", Some(&body), 4000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("memory add failed")
                        );
                        return 1;
                    }
                    let id = v["note"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let saved_kind = v["note"]
                        .get("kind")
                        .and_then(|x| x.as_str())
                        .unwrap_or("note");
                    println!("memory saved {} ({})", id, saved_kind);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "" | "read" | "list" => {
            let (project, words) = take_flag(&rest[1..], "--project");
            let (kind, words) = take_flag(&words, "--kind");
            let (limit, _) = take_flag(&words, "--limit");
            let limit: u64 = limit.and_then(|s| s.parse().ok()).unwrap_or(0);
            let body = json!({"project": project, "kind": kind, "limit": limit}).to_string();
            match ctl_request(env, "POST", "/ctl/memory-read", Some(&body), 4000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let notes = v
                        .get("notes")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if notes.is_empty() {
                        println!("No memory notes.");
                    }
                    for n in &notes {
                        print_memory_note(n);
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "search" | "find" => {
            let (project, words) = take_flag(&rest[1..], "--project");
            let (limit, words) = take_flag(&words, "--limit");
            let limit: u64 = limit.and_then(|s| s.parse().ok()).unwrap_or(0);
            let query = words.join(" ");
            let body = json!({"query": query, "project": project, "limit": limit}).to_string();
            match ctl_request(env, "POST", "/ctl/memory-search", Some(&body), 4000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let notes = v
                        .get("notes")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if notes.is_empty() {
                        println!("No matching memory notes.");
                    }
                    for n in &notes {
                        print_memory_note(n);
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "rm" | "remove" | "delete" | "forget" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg memory rm <id>");
                return 1;
            };
            match ctl_request(
                env,
                "POST",
                "/ctl/memory-rm",
                Some(&json!({"id": id}).to_string()),
                4000,
            ) {
                Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                    Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                        println!("memory removed {}", id);
                        0
                    }
                    Ok(v) => {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("memory rm failed")
                        );
                        1
                    }
                    Err(_) => {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        1
                    }
                },
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "prune" | "clean" => {
            let (kind, words) = take_flag(&rest[1..], "--kind");
            let (keep, _) = take_flag(&words, "--keep");
            let keep: u64 = keep.and_then(|s| s.parse().ok()).unwrap_or(50).max(1);
            let body = json!({"kind": kind, "keep": keep}).to_string();
            match ctl_request(env, "POST", "/ctl/memory-prune", Some(&body), 4000) {
                Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                    Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                        println!(
                            "memory pruned: {} note(s) removed",
                            v["removed"].as_u64().unwrap_or(0)
                        );
                        0
                    }
                    Ok(v) => {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("memory prune failed")
                        );
                        1
                    }
                    Err(_) => {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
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
            eprintln!("buffdeck-msg: unknown memory command '{}'", other);
            eprintln!(
                "usage: buffdeck-msg memory add <kind> <text> [--project P] | read [--project P] [--kind K] [--limit N] | search <words> [--project P] | rm <id> | prune [--kind K] [--keep N]"
            );
            1
        }
    }
}

fn print_task_row(t: &Value) {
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
fn task_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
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

/// `buffdeck-msg build ...`: build loop control (plan -> build -> verify -> review).
fn build_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let call = |path: &str, body: &Value, timeout_ms: u64| -> Result<Value, i32> {
        match ctl_request(env, "POST", path, Some(&body.to_string()), timeout_ms) {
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
    let usage = || {
        eprintln!(
            "buffdeck-msg: usage: buffdeck-msg build create <title> --folder <path> [--goal <text>] [--project P] [--template <id>] [--verify CMD] [--rounds N] [--no-review] | from-a2a <message-id> --folder <path> [--verify CMD] [--rounds N] [--no-review] | list [--status S] | status <id> | report <id> | step [<id>] | pause|resume|cancel <id>"
        );
    };
    match sub.as_str() {
        "create" | "new" | "add" => {
            let no_review = rest.iter().any(|w| w == "--no-review");
            let words: Vec<String> = rest
                .iter()
                .skip(1)
                .filter(|w| w.as_str() != "--no-review")
                .cloned()
                .collect();
            let (goal, words) = take_flag(&words, "--goal");
            let (folder, words) = take_flag(&words, "--folder");
            let (project, words) = take_flag(&words, "--project");
            let missing_template_value = words.last().is_some_and(|w| w == "--template");
            let (template_raw, words) = take_flag(&words, "--template");
            if missing_template_value
                || template_raw.as_deref().is_some_and(|v| v.trim().is_empty())
            {
                eprintln!("buffdeck-msg: --template needs a goal template id");
                return 1;
            }
            let template = match template_raw {
                Some(raw) => match crate::goal_templates::normalize_id(&raw) {
                    Ok(id) => Some(id),
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        return 1;
                    }
                },
                None => None,
            };
            let (verify, words) = take_flag(&words, "--verify");
            let (rounds_raw, words) = take_flag(&words, "--rounds");
            let title = words.join(" ");
            if title.trim().is_empty() && template.is_none() {
                usage();
                return 1;
            }
            let rounds = match rounds_raw {
                Some(raw) => match raw.trim().parse::<u32>() {
                    Ok(n) => n,
                    Err(_) => {
                        eprintln!("buffdeck-msg: bad --rounds '{}' (use a number 1..5)", raw);
                        return 1;
                    }
                },
                None => 0,
            };
            let body = json!({
                "title": title,
                "goal": goal.unwrap_or_default(),
                "folder": folder.unwrap_or_default(),
                "project": project.unwrap_or_default(),
                "template": template.unwrap_or_default(),
                "verify": verify.unwrap_or_default(),
                "rounds": rounds,
                "review": !no_review,
                "from_slot": from_slot
            });
            match call("/ctl/build-create", &body, 5000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let id = v["build"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let title = v["build"]
                        .get("title")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let plan = v["task"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let extra = v
                        .get("template_tasks")
                        .and_then(|x| x.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    if let Some(tpl) = v.get("template") {
                        println!(
                            "build created {}: {} (plan task {}, {} template tasks from {})",
                            id,
                            title,
                            plan,
                            extra,
                            tpl.get("id").and_then(|x| x.as_str()).unwrap_or("?")
                        );
                    } else {
                        println!("build created {}: {} (plan task {})", id, title, plan);
                    }
                    0
                }
                Ok(v) => fail(&v, "build create failed"),
                Err(c) => c,
            }
        }
        "from-a2a" | "a2a" => {
            let Some(msg_id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                usage();
                return 1;
            };
            let no_review = rest.iter().any(|w| w == "--no-review");
            let words: Vec<String> = rest
                .iter()
                .skip(2)
                .filter(|w| w.as_str() != "--no-review")
                .cloned()
                .collect();
            let (folder, words) = take_flag(&words, "--folder");
            let (verify, words) = take_flag(&words, "--verify");
            let (rounds_raw, words) = take_flag(&words, "--rounds");
            if !words.is_empty() {
                eprintln!(
                    "buffdeck-msg: unexpected words after from-a2a: {}",
                    words.join(" ")
                );
                usage();
                return 1;
            }
            let rounds = match rounds_raw {
                Some(raw) => match raw.trim().parse::<u32>() {
                    Ok(n) => n,
                    Err(_) => {
                        eprintln!("buffdeck-msg: bad --rounds '{}' (use a number 1..5)", raw);
                        return 1;
                    }
                },
                None => 0,
            };
            let body = json!({
                "id": msg_id,
                "folder": folder.unwrap_or_default(),
                "verify": verify.unwrap_or_default(),
                "rounds": rounds,
                "review": !no_review
            });
            match call("/ctl/a2a-build", &body, 5000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let id = v["build"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let title = v["build"]
                        .get("title")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let plan = v["task"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    println!(
                        "build created {}: {} (plan task {} from a2a)",
                        id, title, plan
                    );
                    0
                }
                Ok(v) => fail(&v, "a2a build failed"),
                Err(c) => c,
            }
        }
        "report" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                usage();
                return 1;
            };
            match call("/ctl/build-report", &json!({"id": id}), 10_000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    if let Some(md) = v.get("markdown").and_then(|x| x.as_str()) {
                        print!("{}", md);
                        if !md.ends_with('\n') {
                            println!();
                        }
                    }
                    if let Some(path) = v.get("path").and_then(|x| x.as_str()) {
                        eprintln!("report saved: {}", path);
                    }
                    0
                }
                Ok(v) => fail(&v, "build report failed"),
                Err(c) => c,
            }
        }
        "" | "list" | "ls" => {
            let args: Vec<String> = rest.iter().skip(1).cloned().collect();
            let (status, _) = take_flag(&args, "--status");
            match call("/ctl/build-list", &json!({"status": status}), 5000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let builds = v
                        .get("builds")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if builds.is_empty() {
                        println!("No builds.");
                    }
                    for b in &builds {
                        let id = b.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                        let title = b.get("title").and_then(|x| x.as_str()).unwrap_or("");
                        let status = b.get("status").and_then(|x| x.as_str()).unwrap_or("?");
                        let phase = b.get("phase").and_then(|x| x.as_str()).unwrap_or("?");
                        let p = b.get("progress").cloned().unwrap_or(Value::Null);
                        let num = |k: &str| p.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
                        println!(
                            "build {} [{}/{}] {} — {}/{} done, {} in hand, {} verifying, {} failed",
                            id,
                            status,
                            phase,
                            title,
                            num("done"),
                            num("total"),
                            num("claimed"),
                            num("verifying"),
                            num("failed")
                        );
                    }
                    0
                }
                Ok(v) => fail(&v, "build list failed"),
                Err(c) => c,
            }
        }
        "status" | "show" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                usage();
                return 1;
            };
            match call("/ctl/build-status", &json!({"id": id}), 5000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let b = &v["build"];
                    let get = |k: &str| b.get(k).and_then(|x| x.as_str()).unwrap_or("");
                    let p = &v["progress"];
                    let num = |k: &str| p.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
                    println!("build {}: {}", get("id"), get("title"));
                    println!(
                        "  status: {}/{}  round {}/{}",
                        get("status"),
                        get("phase"),
                        b.get("round").and_then(|x| x.as_u64()).unwrap_or(0),
                        b.get("max_rounds").and_then(|x| x.as_u64()).unwrap_or(0)
                    );
                    println!("  folder: {}", get("folder"));
                    if !get("goal").is_empty() {
                        println!("  goal: {}", get("goal"));
                    }
                    if !get("verify").is_empty() {
                        println!("  verify: {}", get("verify"));
                    }
                    println!(
                        "  progress: {}/{} done, {} waiting, {} in hand, {} verifying, {} failed",
                        num("done"),
                        num("total"),
                        num("pending"),
                        num("claimed"),
                        num("verifying"),
                        num("failed")
                    );
                    if !get("result").is_empty() {
                        println!("  result: {}", get("result"));
                    }
                    let tasks = v
                        .get("tasks")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if tasks.is_empty() {
                        println!("  No tasks.");
                    }
                    for t in &tasks {
                        print_task_row(t);
                    }
                    0
                }
                Ok(v) => fail(&v, "build status failed"),
                Err(c) => c,
            }
        }
        "step" | "tick" => {
            let id = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty());
            let body = match id {
                Some(id) => json!({"id": id}),
                None => json!({}),
            };
            match call("/ctl/build-step", &body, 75_000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let events = v
                        .get("events")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if events.is_empty() {
                        println!(
                            "build step: {}",
                            v.get("action").and_then(|x| x.as_str()).unwrap_or("idle")
                        );
                    } else {
                        for e in &events {
                            if let Some(line) = e.as_str() {
                                println!("{}", line);
                            }
                        }
                        if let Some(out) = v.get("output").and_then(|x| x.as_str())
                            && !out.trim().is_empty()
                        {
                            println!("  output: {}", out);
                        }
                    }
                    0
                }
                Ok(v) => fail(&v, "build step failed"),
                Err(c) => c,
            }
        }
        "pause" | "resume" | "cancel" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                usage();
                return 1;
            };
            let body = json!({"id": id, "action": sub});
            match call("/ctl/build-set", &body, 5000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let status = v["build"]
                        .get("status")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    println!("build {} {}", id, status);
                    0
                }
                Ok(v) => fail(&v, "build update failed"),
                Err(c) => c,
            }
        }
        _ => {
            eprintln!("buffdeck-msg: unknown build command '{}'", sub);
            usage();
            1
        }
    }
}

/// `buffdeck-msg a2a import|publish`: bridge to the shared a2a mailbox.
fn a2a_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let call = |path: &str, body: &Value, timeout_ms: u64| -> Result<Value, i32> {
        match ctl_request(env, "POST", path, Some(&body.to_string()), timeout_ms) {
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
    let usage = || {
        eprintln!("buffdeck-msg: usage: buffdeck-msg a2a import | a2a publish <task-or-build-id>");
    };
    match sub.as_str() {
        "import" | "pull" | "sync-tasks" => match call("/ctl/a2a-import", &json!({}), 15_000) {
            Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                let n = v.get("imported").and_then(|x| x.as_u64()).unwrap_or(0);
                println!("imported {} a2a task(s)", n);
                if let Some(tasks) = v.get("tasks").and_then(|x| x.as_array()) {
                    for t in tasks {
                        let id = t.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                        let title = t.get("title").and_then(|x| x.as_str()).unwrap_or("");
                        println!("  {} {}", id, title);
                    }
                }
                0
            }
            Ok(v) => fail(&v, "a2a import failed"),
            Err(c) => c,
        },
        "publish" | "send-result" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                usage();
                return 1;
            };
            match call("/ctl/a2a-publish", &json!({"id": id}), 15_000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let result = v
                        .get("result")
                        .and_then(|x| x.as_str())
                        .unwrap_or("published");
                    println!("a2a publish {}: {}", id, result);
                    0
                }
                Ok(v) => fail(&v, "a2a publish failed"),
                Err(c) => c,
            }
        }
        _ => {
            eprintln!("buffdeck-msg: unknown a2a command '{}'", sub);
            usage();
            1
        }
    }
}

/// `buffdeck-msg mail ...`: passive cross-account mail. It never starts a chat
/// or types a prompt; the target reads it during its own turn.
fn mail_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    match sub.as_str() {
        "" | "status" | "list" => {
            match ctl_request(env, "POST", "/ctl/mail-status", Some("{}"), 4000) {
                Ok(body) => {
                    let Ok(v) = serde_json::from_str::<Value>(&body) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let total = v.get("total").and_then(|x| x.as_u64()).unwrap_or(0);
                    println!("Mail: {} unread", total);
                    if let Some(slots) = v.get("slots").and_then(|x| x.as_array()) {
                        for s in slots {
                            let n = s.get("unread").and_then(|x| x.as_u64()).unwrap_or(0);
                            if n > 0 {
                                println!(
                                    "  {}  {} unread",
                                    s.get("tag").and_then(|x| x.as_str()).unwrap_or("?"),
                                    n
                                );
                            }
                        }
                    }
                    println!("Read with: buffdeck-msg mail read [--all] [--peek]");
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "read" | "inbox" => {
            let peek = rest.iter().any(|w| w == "--peek");
            let all = rest.iter().any(|w| w == "--all");
            let slot = if all { None } else { from_slot };
            let body = json!({"slot": slot, "peek": peek}).to_string();
            match ctl_request(env, "POST", "/ctl/mail-read", Some(&body), 4000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let msgs = v
                        .get("messages")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if msgs.is_empty() {
                        println!("No unread mail.");
                        return 0;
                    }
                    for m in &msgs {
                        let id = m.get("id").and_then(|x| x.as_str()).unwrap_or("");
                        let from = m.get("from").and_then(|x| x.as_str()).unwrap_or("?");
                        let to = m.get("to").and_then(|x| x.as_str()).unwrap_or("?");
                        let text = m.get("text").and_then(|x| x.as_str()).unwrap_or("");
                        println!("[{}] {} -> {}: {}", id, from, to, text);
                    }
                    if peek {
                        println!("({} unread, not marked read)", msgs.len());
                    } else {
                        println!("({} marked read)", msgs.len());
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "send" | "to" => {
            let Some(to) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg mail send <target[,target...]> <text>"
                );
                return 1;
            };
            let text = rest[2..].join(" ");
            if text.trim().is_empty() {
                eprintln!("buffdeck-msg: missing mail text");
                return 1;
            }
            let body = json!({"to": to, "text": text, "from_slot": from_slot}).to_string();
            match ctl_request(env, "POST", "/ctl/mail-send", Some(&body), 8000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let sent = v
                        .get("sent")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    for s in &sent {
                        println!(
                            "mail sent to {}",
                            s.get("to").and_then(|x| x.as_str()).unwrap_or("?")
                        );
                    }
                    if let Some(errs) = v.get("errors").and_then(|x| x.as_array()) {
                        for e in errs {
                            if let Some(s) = e.as_str() {
                                eprintln!("buffdeck-msg: {}", s);
                            }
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
        other => {
            eprintln!("buffdeck-msg: unknown mail command '{}'", other);
            eprintln!(
                "usage: buffdeck-msg mail send <target[,target...]> <text> | read [--all] [--peek] | status"
            );
            1
        }
    }
}

#[cfg(test)]
mod queue_arg_tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn worker_send_options_parse_only_before_target() {
        let out = |v: &[&str]| parse_worker_send_args(&args(v));
        assert_eq!(
            out(&["send", "kilo", "check", "--pc", "flag"]).unwrap(),
            (None, "kilo".to_string(), "check --pc flag".to_string())
        );
        assert_eq!(
            out(&["send", "--pc", "LINK-B", "kilo", "run", "--pc", "x"]).unwrap(),
            (
                Some("LINK-B".to_string()),
                "kilo".to_string(),
                "run --pc x".to_string()
            )
        );
        assert_eq!(
            out(&["send", "-p", "LINK-B", "heavy", "do", "it"]).unwrap(),
            (
                Some("LINK-B".to_string()),
                "heavy".to_string(),
                "do it".to_string()
            )
        );
        assert_eq!(
            out(&["send", "kilo"]).unwrap(),
            (None, "kilo".to_string(), String::new())
        );
        for bad in [
            vec!["send"],
            vec!["send", "--pc"],
            vec!["send", "--pc", "-x", "kilo", "text"],
            vec!["send", "-p", "LINK-B"],
        ] {
            assert!(out(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn worker_pc_options_parse_only_before_positional() {
        let out = |v: &[&str]| -> Result<(Option<String>, Vec<String>), String> {
            worker_pc_and_args(&args(v)).map(|(pc, rest)| (pc, rest.to_vec()))
        };
        let (pc, rest) = out(&["status"]).unwrap();
        assert!(pc.is_none() && rest.is_empty());
        let (pc, rest) = out(&["status", "--pc", "LINK-B"]).unwrap();
        assert_eq!(pc.as_deref(), Some("LINK-B"));
        assert!(rest.is_empty());
        let (pc, rest) = out(&["status", "-p", "LINK-B"]).unwrap();
        assert_eq!(pc.as_deref(), Some("LINK-B"));
        assert!(rest.is_empty());
        let (pc, rest) = out(&["cancel", "--pc", "LINK-B", "w1-1"]).unwrap();
        assert_eq!(pc.as_deref(), Some("LINK-B"));
        assert_eq!(rest, args(&["w1-1"]));
        // Options after the id stay positional so the CLI can reject them.
        let (pc, rest) = out(&["cancel", "w1-1", "--pc", "LINK-B"]).unwrap();
        assert!(pc.is_none());
        assert_eq!(rest, args(&["w1-1", "--pc", "LINK-B"]));
        for bad in [
            vec!["status", "--pc"],
            vec!["status", "--pc", "-x"],
            vec!["cancel", "-p"],
        ] {
            assert!(out(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn queue_prompt_keeps_flag_like_words() {
        let a = parse_queue_args(&args(&[
            "add", "explain", "the", "--tab", "flag", "and", "--json",
        ]))
        .unwrap();
        assert_eq!(a.tab, None);
        assert!(!a.json);
        assert_eq!(a.sub, "add");
        assert_eq!(
            a.rest,
            args(&["explain", "the", "--tab", "flag", "and", "--json"])
        );
    }

    #[test]
    fn queue_options_parse_before_payload() {
        let a = parse_queue_args(&args(&["--tab", "2", "add", "--json", "x"])).unwrap();
        assert_eq!(a.tab, Some(1));
        assert!(a.json);
        assert_eq!(a.sub, "add");
        assert_eq!(a.rest, args(&["x"]));
        let b = parse_queue_args(&args(&["fix", "--tab", "12", "7"])).unwrap();
        assert_eq!(b.tab, Some(11));
        assert_eq!(b.rest, args(&["7"]));
        let c = parse_queue_args(&args(&["add", "print", "--json", "out"])).unwrap();
        assert!(!c.json);
        assert_eq!(c.rest, args(&["print", "--json", "out"]));
    }

    #[test]
    fn queue_assist_builds_the_brain_request() {
        let a =
            parse_queue_args(&args(&["--tab", "2", "assist", "plan", "the", "release"])).unwrap();
        assert_eq!(a.tab, Some(1));
        assert_eq!(a.sub, "assist");
        assert_eq!(a.rest, args(&["plan", "the", "release"]));
        assert_eq!(
            queue_request("assist", &a.rest).unwrap(),
            json!({"action": "assist", "text": "plan the release"})
        );
        assert!(queue_request("assist", &[]).is_err());
        assert!(queue_request("assist", &args(&["   "])).is_err());
    }

    #[test]
    fn night_status_prints_on_and_off() {
        let on = night_status_lines(
            &json!({"night": true, "enabled": true, "away": true, "sleeping": false}),
            true,
            false,
        );
        assert_eq!(on[0], "night: on");
        assert!(on.iter().any(|l| l == "  brain: on"));
        assert_eq!(on[2], "  away: on  sleeping: no");
        let off = night_status_lines(&json!({"night": false, "enabled": false}), false, false);
        assert_eq!(off, vec!["night: off".to_string()]);
        // Missing field: the requested state on on/off, off for status.
        assert_eq!(night_status_lines(&json!({}), false, true)[0], "night: on");
        assert_eq!(night_status_lines(&json!({}), true, false)[0], "night: off");
    }

    #[test]
    fn queue_bad_tab_is_refused() {
        assert!(parse_queue_args(&args(&["add", "--tab", "0", "x"])).is_err());
        assert!(parse_queue_args(&args(&["add", "-t", "13", "x"])).is_err());
        assert!(parse_queue_args(&args(&["list", "--tab"])).is_err());
    }

    #[test]
    fn queue_helper_rejects_bad_ids_and_positions() {
        assert!(queue_request("fix", &args(&["abc"])).is_err());
        assert!(queue_request("fix", &args(&["0"])).is_err());
        assert!(queue_request("fix", &args(&["2", "extra"])).is_err());
        assert!(queue_request("undo", &args(&["-3"])).is_err());
        assert_eq!(queue_request("fix", &[]).unwrap(), json!({"action": "fix"}));
        assert_eq!(queue_request("fix", &args(&["3"])).unwrap()["id"], 3);
        assert_eq!(queue_request("undo", &args(&["4"])).unwrap()["id"], 4);
        assert!(queue_request("move", &args(&["2", "0"])).is_err());
        assert!(queue_request("move", &args(&["2", "x"])).is_err());
        assert_eq!(queue_request("move", &args(&["2", "3"])).unwrap()["to"], 2);
        assert_eq!(queue_request("up", &args(&["2"])).unwrap()["by"], -1);
        assert!(queue_request("delete", &args(&["0"])).is_err());
        assert!(queue_request("add", &[]).is_err());
        assert!(queue_request("add", &["x".repeat(crate::queue::MAX_PROMPT_CHARS + 1)]).is_err());
    }
}

#[cfg(test)]
mod code_cli_tests {
    use super::*;
    use crate::code::{GitFile, GitStatus, TreeEntry, Worktree};

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn code_and_worktree_args_are_validated() {
        for bad in [
            args(&["status", "a", "b"]),
            args(&["files", "a", "b"]),
            args(&["diff"]),
            args(&["diff", "a", "b", "c"]),
        ] {
            let e = code_command(&bad).unwrap_err();
            assert!(e.contains("usage"), "{}", e);
        }
        assert!(
            code_command(&args(&["bogus"]))
                .unwrap_err()
                .contains("unknown code command")
        );
        for bad in [
            args(&["list", "a", "b"]),
            args(&["new"]),
            args(&["new", "a", "b", "c"]),
            args(&["rm"]),
            args(&["rm", "a", "b", "c"]),
        ] {
            let e = worktree_command(&bad).unwrap_err();
            assert!(e.contains("usage"), "{}", e);
        }
        assert!(
            worktree_command(&args(&["bogus"]))
                .unwrap_err()
                .contains("unknown worktree command")
        );
    }

    #[test]
    fn code_text_formatters_are_plain() {
        let entries = vec![
            TreeEntry {
                path: "src".into(),
                name: "src".into(),
                depth: 0,
                is_dir: true,
            },
            TreeEntry {
                path: "src/main.rs".into(),
                name: "main.rs".into(),
                depth: 1,
                is_dir: false,
            },
        ];
        assert_eq!(code_files_text(&entries), "src/\nsrc/main.rs");
        assert_eq!(code_files_text(&[]), "(empty)");

        let main = Worktree {
            path: "/repo".into(),
            branch: "main".into(),
            head: "abc".into(),
            main: true,
            current: true,
            ..Default::default()
        };
        let side = Worktree {
            path: "/wt/demo".into(),
            branch: "buffdeck/demo".into(),
            ..Default::default()
        };
        assert_eq!(
            worktree_text(&[main, side]),
            "/repo  main  [main]  [current]\n/wt/demo  buffdeck/demo"
        );
        assert_eq!(worktree_text(&[]), "(none)");

        let changed = GitStatus {
            is_git: true,
            branch: "main".into(),
            files: vec![GitFile {
                path: "a.txt".into(),
                code: " M".into(),
            }],
            ..Default::default()
        };
        assert_eq!(
            code_status_text(&changed).unwrap(),
            "branch: main\n M a.txt"
        );
        let clean = GitStatus {
            is_git: true,
            branch: "dev".into(),
            ..Default::default()
        };
        assert_eq!(
            code_status_text(&clean).unwrap(),
            "branch: dev\nworking tree clean"
        );
        let nongit = GitStatus {
            is_git: false,
            ..Default::default()
        };
        assert_eq!(
            code_status_text(&nongit).unwrap_err(),
            "not a git repository"
        );
    }

    #[test]
    fn code_status_outside_git_is_an_error() {
        let dir = std::env::temp_dir().join(format!("buffdeck-code-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let err = code_command(&args(&["status", &dir.to_string_lossy()])).unwrap_err();
        assert!(!err.trim().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn autonomy_limits_args_parse_and_validate_ranges() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_autonomy_limits_args(&args(&["--parallel", "2"])).unwrap(),
            (Some(2), None)
        );
        assert_eq!(
            parse_autonomy_limits_args(&args(&["--daily=250"])).unwrap(),
            (None, Some(250))
        );
        assert_eq!(
            parse_autonomy_limits_args(&args(&["--parallel", "4", "--daily", "999"])).unwrap(),
            (Some(4), Some(999))
        );
        assert_eq!(
            parse_autonomy_limits_args(&args(&["-p", "1", "-d", "1"])).unwrap(),
            (Some(1), Some(1))
        );
        assert!(parse_autonomy_limits_args(&args(&[])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--parallel", "0"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--parallel", "5"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--daily", "0"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--daily", "1000"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--daily", "abc"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--parallel"])).is_err());
        assert!(parse_autonomy_limits_args(&args(&["--nope", "1"])).is_err());
    }

    #[test]
    fn autonomy_goal_args_parse_name_and_idea() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_autonomy_goal_args(&args(&["goal-demo", "--idea", "build a notes app"])).unwrap(),
            (
                "goal-demo".to_string(),
                "build a notes app".to_string(),
                None
            )
        );
        assert_eq!(
            parse_autonomy_goal_args(&args(&["--name", " demo ", "--goal=make a page"])).unwrap(),
            ("demo".to_string(), "make a page".to_string(), None)
        );
        assert_eq!(
            parse_autonomy_goal_args(&args(&["-n", "demo", "-g", "idea text"])).unwrap(),
            ("demo".to_string(), "idea text".to_string(), None)
        );
        assert_eq!(
            parse_autonomy_goal_args(&args(&["demo", "build", "a", "page"])).unwrap(),
            ("demo".to_string(), "build a page".to_string(), None)
        );
        assert_eq!(
            parse_autonomy_goal_args(&args(&["demo", "--template", "Notes-App"])).unwrap(),
            ("demo".to_string(), String::new(), Some("notes-app".into()))
        );
        assert_eq!(
            parse_autonomy_goal_args(&args(&[
                "--name=demo",
                "--template=notes",
                "--idea",
                "override"
            ]))
            .unwrap(),
            (
                "demo".to_string(),
                "override".to_string(),
                Some("notes".into())
            )
        );
        for bad in [
            vec![],
            vec!["demo"],
            vec!["demo", "--idea"],
            vec!["demo", "--idea", "x", "extra"],
            vec![".hidden", "--idea", "x"],
            vec!["../escape", "--idea", "x"],
            vec!["demo", "--nope", "x"],
            vec!["demo", "--template"],
            vec!["demo", "--template", "../bad"],
            vec!["demo", "--template", "notes", "--template", "other"],
            vec!["demo", "--template", "notes", "extra words"],
        ] {
            assert!(parse_autonomy_goal_args(&args(&bad)).is_err(), "{bad:?}");
        }
        let long = "x".repeat(crate::project::GOAL_MAX_CHARS + 1);
        assert!(parse_autonomy_goal_args(&args(&["demo", "--idea", &long])).is_err());
    }

    #[test]
    fn goal_template_save_args_parse_and_validate() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_goal_template_save_args(&args(&[
                "notes",
                "--name",
                "Notes App",
                "--goal",
                "make a notes app",
                "--task",
                "Add list",
                "--task=Add save"
            ]))
            .unwrap(),
            (
                "notes".to_string(),
                "Notes App".to_string(),
                "make a notes app".to_string(),
                vec!["Add list".to_string(), "Add save".to_string()]
            )
        );
        assert_eq!(
            parse_goal_template_save_args(&args(&["--goal=ship it", "-n", "Ship", "fast"]))
                .unwrap(),
            (
                "fast".to_string(),
                "Ship".to_string(),
                "ship it".to_string(),
                Vec::<String>::new()
            )
        );
        for bad in [
            vec![],
            vec!["notes"],
            vec!["notes", "--goal"],
            vec!["notes", "--goal", "x", "extra"],
            vec!["../bad", "--goal", "x"],
            vec!["notes", "--goal", "x", "--task"],
            vec![
                "notes", "--goal", "x", "--task", "a", "--task", "b", "extra",
            ],
            vec!["notes", "--goal", "x", "--nope", "y"],
            vec!["notes", "--goal", "x", "--goal", "y"],
            vec!["notes", "--goal", "x", "--name", "a", "--name", "b"],
        ] {
            assert!(
                parse_goal_template_save_args(&args(&bad)).is_err(),
                "{bad:?}"
            );
        }
    }
}
