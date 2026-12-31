//! Native control layer for the Buffy Loop (v2).
//!
//! Control folder: `C:\Users\B1NDL\Work\loop` (override with `BUFFDECK_LOOP_DIR`).
//! Files, all plain text or JSON Buffy can parse:
//! - `state.md`: the snapshot BuffDeck writes (facts + loop fields + layout/screen)
//! - `commands.md`: append-only inbox, one command per line with an id and time
//! - `results.md`: one result per command (`ok` or `fail: <reason>`)
//! - `unsorted.md`: raw barks that matched no command
//! - `info.json`: machine-readable snapshot the running app keeps fresh
//!   (`buffdeck ctl info --json` prints it, or an offline snapshot when closed)
//!
//! Commands v1: `refresh`, `open <project>`, `ask <text>`, `start next`,
//! `stop`, `note <text>`, `park <text>`.
//! Commands v2 (drive the real app): `start <idea>`, `queue <item>`, `home`,
//! `board`, `team`, `settings`, `one`, `old`, `select <card>`.
//! Local files only: zero network, zero paid calls, read-only on repos and chats.
//! The only writes are inside the control folder (and a started project
//! folder for `start` / the open project's `context.md` for `note`).

// The v1 API is wider than the CLI uses; later loop ticks call the rest.
#![allow(dead_code)]

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::board::{COLUMNS, board_from_folder};
use crate::folder::{KnownDir, read_tickets};
use crate::views_one::{explain_step, next_action};

/// The seven commands of v1.
pub const COMMANDS_V1: [&str; 7] = [
    "refresh",
    "open <project>",
    "ask <text>",
    "start next",
    "stop",
    "note <text>",
    "park <text>",
];

/// Every command the loop understands (v1 + v2 app driving).
pub const COMMANDS_V2: &[&str] = &[
    "refresh",
    "open <project>",
    "start <idea>",
    "queue <item>",
    "start next",
    "stop",
    "home",
    "board",
    "team",
    "settings",
    "one",
    "old",
    "select <card>",
    "ask <text>",
    "note <text>",
    "park <text>",
    "needs",
    "answer <id> <choice>",
    "state",
    "open team",
    "open needs",
    "open jobs",
];

const STATE_HEADER: &str =
    "# BuffDeck state - snapshot written by BuffDeck. Keep the loop fields, edit nothing.\n";
const COMMANDS_HEADER: &str =
    "# BuffDeck commands - append-only inbox. One command per line: id | time | command\n";
const RESULTS_HEADER: &str =
    "# BuffDeck results - one result per command: id | time | ok or fail: reason\n";
const UNSORTED_HEADER: &str = "# BuffDeck unsorted - raw barks that matched nothing\n";

/// Default control folder on this PC: `C:\Users\B1NDL\Work\loop`.
pub fn default_loop_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\Users\B1NDL\Work\loop")
    } else {
        home_dir()
            .map(|h| h.join("Work").join("loop"))
            .unwrap_or_else(|| PathBuf::from("loop"))
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Control folder: `BUFFDECK_LOOP_DIR` if set, else the default folder.
pub fn loop_dir() -> PathBuf {
    match std::env::var("BUFFDECK_LOOP_DIR") {
        Ok(v) if !v.trim().is_empty() => PathBuf::from(v.trim()),
        _ => default_loop_dir(),
    }
}

/// Projects live next to the loop folder (`<Work>\loop` -> `<Work>`).
pub fn work_root(dir: &Path) -> PathBuf {
    dir.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dir.to_path_buf())
}

pub fn state_path(dir: &Path) -> PathBuf {
    dir.join("state.md")
}
pub fn commands_path(dir: &Path) -> PathBuf {
    dir.join("commands.md")
}
pub fn results_path(dir: &Path) -> PathBuf {
    dir.join("results.md")
}
pub fn unsorted_path(dir: &Path) -> PathBuf {
    dir.join("unsorted.md")
}

/// Local timestamp used in lines and results: `YYYY-MM-DD HH:MM:SS`.
pub fn now_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Refresh,
    Open(String),
    Ask(String),
    StartNext,
    Stop,
    Note(String),
    Park(String),
    /// `start <idea>`: make a project folder and show its board.
    StartProject(String),
    /// `queue <item>`: add an INBOX card to the open project.
    Queue(String),
    /// `home` | `board` | `team` | `settings` | `one` | `old` (or `show <view>`).
    Show(String),
    /// `select <card>`: select a ticket on the open board.
    Select(String),
    /// `needs`: list the waiting NEEDS YOU items.
    Needs,
    /// `answer <id> <choice>`: answer one waiting NEEDS YOU item.
    Answer {
        id: String,
        choice: String,
    },
    /// Live read-only snapshot of what is on screen now (`state`).
    State,
    Unknown(String),
}

impl Command {
    /// The command word for messages (`unknown` for unmatched text).
    pub fn name(&self) -> &'static str {
        match self {
            Command::Refresh => "refresh",
            Command::Open(_) => "open",
            Command::Ask(_) => "ask",
            Command::StartNext => "start next",
            Command::Stop => "stop",
            Command::Note(_) => "note",
            Command::Park(_) => "park",
            Command::StartProject(_) => "start",
            Command::Queue(_) => "queue",
            Command::Show(_) => "show",
            Command::Select(_) => "select",
            Command::Needs => "needs",
            Command::Answer { .. } => "answer",
            Command::State => "state",
            Command::Unknown(_) => "unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedLine {
    /// Command id (`c-...` from `buffdeck ctl`, or `line-<n>` for a bare line).
    pub id: String,
    /// Time from the line, or `-` when the line has none.
    pub time: String,
    /// The command text.
    pub text: String,
    pub command: Command,
}

/// Parse the command text (no id/time): one of the 7 commands or `Unknown`.
pub fn parse_command(text: &str) -> Command {
    let t = text.trim();
    if t.is_empty() {
        return Command::Unknown(String::new());
    }
    let lower = t.to_ascii_lowercase();
    if lower == "refresh" {
        return Command::Refresh;
    }
    if lower == "stop" {
        return Command::Stop;
    }
    if lower == "needs" || lower == "needs you" {
        return Command::Needs;
    }
    if lower == "state" {
        return Command::State;
    }
    if t.split_whitespace().count() == 2 {
        let mut words = t.split_whitespace();
        if words
            .next()
            .is_some_and(|w| w.eq_ignore_ascii_case("start"))
            && words.next().is_some_and(|w| w.eq_ignore_ascii_case("next"))
        {
            return Command::StartNext;
        }
    }
    if matches!(
        lower.as_str(),
        "home" | "board" | "team" | "settings" | "one" | "old"
    ) {
        return Command::Show(lower);
    }
    if lower == "old ui" || lower == "old layout" {
        return Command::Show("old".into());
    }
    if lower == "one ui" || lower == "one layout" {
        return Command::Show("one".into());
    }
    let (word, rest) = match t.find(char::is_whitespace) {
        Some(i) => (&t[..i], t[i..].trim()),
        None => (t, ""),
    };
    match word.to_ascii_lowercase().as_str() {
        "open" => {
            let view = rest.trim().to_ascii_lowercase();
            if matches!(view.as_str(), "team" | "needs" | "jobs") {
                Command::Show(view)
            } else {
                Command::Open(rest.to_string())
            }
        }
        "ask" => Command::Ask(rest.to_string()),
        "note" => Command::Note(rest.to_string()),
        "park" => Command::Park(rest.to_string()),
        "select" | "card" | "ticket" => Command::Select(rest.to_string()),
        "show" => Command::Show(rest.to_ascii_lowercase()),
        "start" => {
            let r = rest.to_ascii_lowercase();
            if r == "next" || r.starts_with("next ") {
                Command::Unknown(t.to_string())
            } else {
                Command::StartProject(rest.to_string())
            }
        }
        "queue" => Command::Queue(rest.to_string()),
        "answer" => {
            let (id, choice) = match rest.find(char::is_whitespace) {
                Some(i) => (rest[..i].trim().to_string(), rest[i..].trim().to_string()),
                None => (rest.trim().to_string(), String::new()),
            };
            Command::Answer { id, choice }
        }
        _ => Command::Unknown(t.to_string()),
    }
}

fn looks_like_time(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10 && b[..4].iter().all(u8::is_ascii_digit) && b[4] == b'-' && s.contains(':')
}

/// Parse one line of `commands.md`.
///
/// Full form: `- <id> | <time> | <command>` (the leading `- ` is optional).
/// Bare form: `<command>` (Buffy may write it raw); it gets the stable id
/// `line-<n>` and time `-`. Empty lines and `#` comments return `None`.
pub fn parse_command_line(line: &str, line_no: usize) -> Option<ParsedLine> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let body = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .unwrap_or(trimmed)
        .trim();
    if body.is_empty() {
        return None;
    }
    let parts: Vec<&str> = body.split('|').map(str::trim).collect();
    let (id, time, text) = if parts.len() >= 3 {
        let mut id = parts[0].to_string();
        if id.is_empty() {
            id = format!("line-{}", line_no);
        }
        (id, parts[1].to_string(), parts[2..].join(" | "))
    } else if parts.len() == 2 {
        if looks_like_time(parts[0]) {
            (
                format!("line-{}", line_no),
                parts[0].to_string(),
                parts[1].trim().to_string(),
            )
        } else {
            let id = if parts[0].is_empty() {
                format!("line-{}", line_no)
            } else {
                parts[0].to_string()
            };
            (id, "-".to_string(), parts[1].trim().to_string())
        }
    } else {
        (
            format!("line-{}", line_no),
            "-".to_string(),
            body.to_string(),
        )
    };
    let command = parse_command(&text);
    Some(ParsedLine {
        id,
        time,
        text,
        command,
    })
}

/// True when a result status carries success: `ok` or `ok: <what changed>`.
pub fn status_ok(status: &str) -> bool {
    let t = status.trim();
    t == "ok" || t.starts_with("ok:")
}

/// True when a result line carries success (`ok` or `ok: <change>`).
pub fn result_ok(line: &str) -> bool {
    line.split('|').nth(2).map(status_ok).unwrap_or(false)
}

/// Plain reply when a UI command arrives and BuffDeck is not running.
pub const NOT_RUNNING: &str = "BuffDeck is not running. Nothing changed.";

/// True for commands that drive the live app window or read its live screen.
/// These need BuffDeck running and write nothing when it is closed; the
/// loop-folder commands (`open <project>`, `note`, `ask`, `park`, `stop`, ...)
/// still work with the app closed.
pub fn command_needs_app(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::Refresh
            | Command::Show(_)
            | Command::Select(_)
            | Command::Needs
            | Command::Answer { .. }
            | Command::State
    )
}

// ---------------------------------------------------------------------------
// Files and loop state
// ---------------------------------------------------------------------------

/// Loop fields kept between state rewrites (stored in `state.md`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoopState {
    pub running: bool,
    pub current: Option<String>,
    pub project: Option<PathBuf>,
    pub park: Vec<String>,
    /// Each entry is `<time> | <text>`.
    pub notes: Vec<String>,
    /// Each entry is `<time> | <text>`.
    pub asks: Vec<String>,
    /// Each answer is `<id> | <question> => <answer>` (newest last).
    pub answers: Vec<String>,
}

fn ensure_file(path: &Path, header: &str) -> std::io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(header.as_bytes())
}

/// Create the control folder and any missing file. `state.md` gets a fresh
/// snapshot when it is missing; existing files are never overwritten.
pub fn ensure_files(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    ensure_file(&commands_path(dir), COMMANDS_HEADER)?;
    ensure_file(&results_path(dir), RESULTS_HEADER)?;
    ensure_file(&unsorted_path(dir), UNSORTED_HEADER)?;
    if !state_path(dir).exists() {
        let text = snapshot(dir, &LoopState::default(), &now_stamp());
        fs::write(state_path(dir), text)?;
    }
    Ok(())
}

/// Read the loop fields from `state.md` (defaults when missing).
pub fn read_state(dir: &Path) -> LoopState {
    fs::read_to_string(state_path(dir))
        .map(|t| parse_state(&t))
        .unwrap_or_default()
}

/// Parse the loop fields back out of `state.md`.
pub fn parse_state(text: &str) -> LoopState {
    let mut st = LoopState::default();
    let mut section = "";
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if !indented {
            section = "";
            if let Some(v) = trimmed.strip_prefix("running:") {
                st.running = v.trim() == "yes";
            } else if let Some(v) = trimmed.strip_prefix("current:") {
                let v = v.trim();
                if !v.is_empty() && v != "-" {
                    st.current = Some(v.to_string());
                }
            } else if let Some(v) = trimmed.strip_prefix("project:") {
                let v = v.trim();
                if !v.is_empty() && v != "-" {
                    st.project = Some(PathBuf::from(v));
                }
            } else if trimmed == "park:" {
                section = "park";
            } else if trimmed == "notes:" {
                section = "notes";
            } else if trimmed == "asks:" {
                section = "asks";
            } else if trimmed == "answers:" {
                section = "answers";
            }
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ") {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            match section {
                "park" => st.park.push(item.to_string()),
                "notes" => st.notes.push(item.to_string()),
                "asks" => st.asks.push(item.to_string()),
                "answers" => st.answers.push(item.to_string()),
                _ => {}
            }
        }
    }
    st
}

/// Direct child folders of the work root: `(name, path, ticket count)`.
/// Read-only: only directory listing and `docs/tickets` reads.
pub fn scan_projects(root: &Path, loop_dir: &Path) -> Vec<(String, PathBuf, usize)> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(root) else {
        return out;
    };
    let loop_abs = fs::canonicalize(loop_dir).ok();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path == loop_dir || fs::canonicalize(&path).ok() == loop_abs {
            continue;
        }
        let cards = read_tickets(&path).len();
        out.push((name, path, cards));
    }
    out.sort_by_key(|p| p.0.to_ascii_lowercase());
    out
}

/// Live view facts the running app adds to `state.md`. None of them are
/// stored in the folder; they describe only the current window.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// `old` or `one`.
    pub layout: Option<String>,
    /// `home`, `board`, `team`, `settings`, `workbench`, `deck`, ...
    pub screen: Option<String>,
    /// Selected ticket id on BOARD (if any).
    pub selected: Option<String>,
    /// What is running right now, in plain words (agent lanes and counts).
    pub running_now: Option<String>,
    /// Who is working now, in plain words.
    pub working_now: Option<String>,
    /// What is stuck or blocked, in plain words.
    pub stuck: Option<String>,
    /// Finished today and the chart hours, in plain words.
    pub done_chart: Option<String>,
    /// Agent view counts in plain words (`2 working · 3 waiting · ...`).
    pub agents: Option<String>,
    /// Sources the agent view could not read this tick (`none` when all read).
    pub unknown_sources: Option<String>,
    /// What needs Alexandra right now, in plain words.
    pub needs_you: Option<String>,
    /// Next step label and card the open view shows now, if any.
    pub next: Option<String>,
}

/// Render `state.md` from the loop fields plus fresh facts from disk.
/// Repos and chats are read-only: only tickets are read, nothing is written there.
pub fn snapshot(dir: &Path, st: &LoopState, now: &str) -> String {
    snapshot_with(dir, st, now, None)
}

/// Render `state.md` with the optional live layout/screen facts.
pub fn snapshot_with(dir: &Path, st: &LoopState, now: &str, facts: Option<&Facts>) -> String {
    let root = work_root(dir);
    let mut out = String::new();
    out.push_str(STATE_HEADER);
    out.push_str(&format!("updated: {}\n", now));
    out.push_str(&format!("loop: {}\n", dir.display()));
    out.push_str(&format!(
        "running: {}\n",
        if st.running { "yes" } else { "no" }
    ));
    out.push_str(&format!(
        "current: {}\n",
        st.current.as_deref().unwrap_or("-")
    ));
    let project = st
        .project
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "-".to_string());
    out.push_str(&format!("project: {}\n", project));
    if let Some(f) = facts {
        if let Some(layout) = &f.layout {
            out.push_str(&format!("layout: {}\n", layout));
        }
        if let Some(screen) = &f.screen {
            out.push_str(&format!("screen: {}\n", screen));
        }
        out.push_str(&format!(
            "selected: {}\n",
            f.selected
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("-")
        ));
        if let Some(running) = &f.running_now {
            out.push_str(&format!("running_now: {}\n", running));
        }
        if let Some(working) = &f.working_now {
            out.push_str(&format!("working_now: {}\n", working));
        }
        if let Some(stuck) = &f.stuck {
            out.push_str(&format!("stuck: {}\n", stuck));
        }
        if let Some(chart) = &f.done_chart {
            out.push_str(&format!("done_chart: {}\n", chart));
        }
        if let Some(agents) = &f.agents {
            out.push_str(&format!("agents: {}\n", agents));
        }
        if let Some(unknown) = &f.unknown_sources {
            out.push_str(&format!("unknown_sources: {}\n", unknown));
        }
        if let Some(needs) = &f.needs_you {
            out.push_str(&format!("needs_you: {}\n", needs));
        }
    }

    let (board_line, mut next_line) = match &st.project {
        Some(p) if p.is_dir() => {
            let board = board_from_folder(p);
            if board.tickets.is_empty() {
                ("none".to_string(), "-".to_string())
            } else {
                let done = board.columns[6].len();
                let (label, tid) = next_action(&board);
                (
                    format!(
                        "{} cards, {} need you, {} done",
                        board.tickets.len(),
                        board.needs_you.len(),
                        done
                    ),
                    match tid {
                        Some(id) => format!("{} (card {})", label, id),
                        None => label.to_string(),
                    },
                )
            }
        }
        _ => ("none".to_string(), "-".to_string()),
    };
    // The open window follows the agent stats; write the same next step here.
    if let Some(next) = facts.and_then(|f| f.next.as_deref()) {
        next_line = next.to_string();
    }
    out.push_str(&format!("board: {}\n", board_line));
    out.push_str(&format!("next: {}\n", next_line));

    out.push_str("projects:\n");
    for (name, path, cards) in scan_projects(&root, dir) {
        out.push_str(&format!(
            "  - {}: {} ({} cards)\n",
            name,
            path.display(),
            cards
        ));
    }
    out.push_str("park:\n");
    for p in &st.park {
        out.push_str(&format!("  - {}\n", p));
    }
    out.push_str("notes:\n");
    for n in &st.notes {
        out.push_str(&format!("  - {}\n", n));
    }
    out.push_str("asks:\n");
    for a in &st.asks {
        out.push_str(&format!("  - {}\n", a));
    }
    out.push_str("answers:\n");
    for a in &st.answers {
        out.push_str(&format!("  - {}\n", a));
    }
    out
}

/// Rewrite `state.md` in place (temp file + replace).
pub fn write_state(dir: &Path, st: &LoopState, now: &str) -> Result<(), String> {
    write_state_with(dir, st, now, None)
}

/// Rewrite `state.md` with live layout/screen facts.
pub fn write_state_facts(
    dir: &Path,
    st: &LoopState,
    now: &str,
    facts: &Facts,
) -> Result<(), String> {
    write_state_with(dir, st, now, Some(facts))
}

fn write_state_with(
    dir: &Path,
    st: &LoopState,
    now: &str,
    facts: Option<&Facts>,
) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create loop folder: {}", e))?;
    let text = snapshot_with(dir, st, now, facts);
    write_state_text(dir, &text)
}

/// Write one prepared `state.md` text atomically.
pub fn write_state_text(dir: &Path, text: &str) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create loop folder: {}", e))?;
    let target = state_path(dir);
    let tmp = dir.join("state.md.tmp");
    fs::write(&tmp, text.as_bytes()).map_err(|e| format!("cannot write state.md: {}", e))?;
    if fs::rename(&tmp, &target).is_err() {
        fs::copy(&tmp, &target).map_err(|e| format!("cannot replace state.md: {}", e))?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Effects
// ---------------------------------------------------------------------------

pub(crate) fn clean_text(text: &str) -> String {
    text.replace(['\r', '\n'], " ").trim().to_string()
}

/// First non-empty line, cut to `max` characters for a one-line reply.
fn preview_line(text: &str, max: usize) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if line.chars().count() <= max {
        line.to_string()
    } else {
        format!(
            "{}...",
            line.chars().take(max.saturating_sub(3)).collect::<String>()
        )
    }
}

/// Find a project folder for `open <project>`: an existing path, or a folder
/// by name (exact, then unique prefix; case-insensitive). Known folders win
/// over work-root children with the same name.
pub fn find_project(root: &Path, query: &str) -> Option<PathBuf> {
    find_project_in(root, &[], query)
}

/// Like [`find_project`], also looking in the app's remembered folders.
pub fn find_project_in(root: &Path, known: &[KnownDir], query: &str) -> Option<PathBuf> {
    let q = query.trim().trim_matches('"');
    if q.is_empty() {
        return None;
    }
    let direct = Path::new(q);
    if direct.is_dir() {
        return Some(direct.to_path_buf());
    }
    let needle = q.to_ascii_lowercase();
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    for k in known {
        let path = PathBuf::from(&k.root);
        if !path.is_dir() {
            continue;
        }
        let name = crate::folder::directory_of(&path)
            .map(|d| d.name)
            .unwrap_or_else(|_| k.root.clone());
        candidates.push((name, path));
    }
    for (name, path, _) in scan_projects(root, &root.join("loop")) {
        let path_s = path.display().to_string();
        if candidates
            .iter()
            .any(|(_, p)| crate::folder::same_root(&p.display().to_string(), &path_s))
        {
            continue;
        }
        candidates.push((name, path));
    }
    if let Some((_, path)) = candidates
        .iter()
        .find(|(name, _)| name.to_ascii_lowercase() == needle)
    {
        return Some(path.clone());
    }
    let matches: Vec<&PathBuf> = candidates
        .iter()
        .filter(|(name, _)| name.to_ascii_lowercase().starts_with(&needle))
        .map(|(_, path)| path)
        .collect();
    if matches.len() == 1 {
        return Some(matches[0].clone());
    }
    None
}

/// True when `state.md` contains `needle`.
pub fn verify_state(dir: &Path, needle: &str) -> Result<(), String> {
    let text = fs::read_to_string(state_path(dir))
        .map_err(|e| format!("state.md is not readable: {}", e))?;
    if text.contains(needle) {
        Ok(())
    } else {
        Err(format!("state.md does not show {}", needle))
    }
}

/// Do the effect of one command. Returns `Ok(change)` with plain words for
/// what changed only after the effect is visible (checked by reading the file
/// back). When the command was already true, the words say so.
fn execute(dir: &Path, root: &Path, parsed: &ParsedLine, now: &str) -> Result<String, String> {
    match &parsed.command {
        Command::Unknown(raw) => {
            // The raw bark goes to unsorted.md; the command line stays in commands.md.
            let line = format!("- {} | {}", now, raw);
            append_line(&unsorted_path(dir), &line)?;
            let text = fs::read_to_string(unsorted_path(dir))
                .map_err(|e| format!("unsorted.md is not readable: {}", e))?;
            if text.contains(raw.as_str()) {
                Err("unknown command".to_string())
            } else {
                Err("unsorted.md does not show the raw line".to_string())
            }
        }
        Command::Refresh => {
            let st = read_state(dir);
            write_state(dir, &st, now)?;
            verify_state(dir, &format!("updated: {}", now))?;
            Ok(format!("refreshed state.md (updated: {})", now))
        }
        Command::Open(name) => {
            let name = clean_text(name);
            if name.is_empty() {
                return Err("open needs a project name".to_string());
            }
            let path =
                find_project(root, &name).ok_or_else(|| format!("project not found: {}", name))?;
            let display_name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| name.clone());
            let mut st = read_state(dir);
            let was_open = st.project.as_ref().is_some_and(|p| {
                crate::folder::same_root(&p.display().to_string(), &path.display().to_string())
            });
            st.current = Some(display_name.clone());
            st.project = Some(path.clone());
            write_state(dir, &st, now)?;
            verify_state(dir, &format!("current: {}", display_name))?;
            verify_state(dir, &format!("project: {}", path.display()))?;
            if was_open {
                Ok(format!("already open: {} (nothing changed)", display_name))
            } else {
                Ok(format!(
                    "opened {} · current and project saved in state.md",
                    display_name
                ))
            }
        }
        Command::Ask(text) => {
            let text = clean_text(text);
            if text.is_empty() {
                return Err("ask needs text".to_string());
            }
            let mut st = read_state(dir);
            let entry = format!("{} | {}", now, text);
            st.asks.push(entry.clone());
            let answer = answer_question(dir, &text, st.project.as_deref(), &st, "");
            push_answer(&mut st, &parsed.id, &text, &answer);
            write_state(dir, &st, now)?;
            verify_state(dir, "asks:")?;
            verify_state(dir, &entry)?;
            verify_state(dir, &format!("{} | {} => ", parsed.id, text))?;
            Ok(format!("answered: {}", preview_line(&answer, 72)))
        }
        Command::StartNext => {
            let mut st = read_state(dir);
            let path = st
                .project
                .clone()
                .filter(|p| p.is_dir())
                .ok_or_else(|| "no project open".to_string())?;
            let board = board_from_folder(&path);
            if board.tickets.is_empty() {
                return Err(format!(
                    "no cards in {}",
                    st.current.as_deref().unwrap_or("project")
                ));
            }
            let (label, tid) = next_action(&board);
            if label == "ALL DONE" {
                return Err("all cards are done".to_string());
            }
            if label == "ADD AN IDEA" {
                return Err("no cards to start".to_string());
            }
            let expected = match tid {
                Some(id) => format!("next: {} (card {})", label, id),
                None => format!("next: {}", label),
            };
            let was_running = st.running;
            st.running = true;
            write_state(dir, &st, now)?;
            verify_state(dir, "running: yes")?;
            verify_state(dir, &expected)?;
            if was_running {
                Ok(format!(
                    "loop was already running · {} (nothing else changed)",
                    expected
                ))
            } else {
                Ok(format!("loop running · {}", expected))
            }
        }
        Command::Stop => {
            let mut st = read_state(dir);
            let was_running = st.running;
            st.running = false;
            write_state(dir, &st, now)?;
            verify_state(dir, "running: no")?;
            if was_running {
                Ok("loop stopped (running: yes -> no)".to_string())
            } else {
                Ok("already stopped (nothing changed)".to_string())
            }
        }
        Command::Note(text) => {
            let text = clean_text(text);
            if text.is_empty() {
                return Err("note needs text".to_string());
            }
            let mut st = read_state(dir);
            let project = st.project.clone().filter(|p| p.is_dir());
            if let Some(project) = &project {
                crate::folder::add_note(project, &text)?;
                let context = fs::read_to_string(project.join("context.md")).unwrap_or_default();
                if !context.contains(&text) {
                    return Err("context.md does not show the note".to_string());
                }
            }
            let entry = format!("{} | {}", now, text);
            st.notes.push(entry.clone());
            write_state(dir, &st, now)?;
            verify_state(dir, "notes:")?;
            verify_state(dir, &entry)?;
            if project.is_some() {
                Ok(format!(
                    "note added to state.md and context.md: {}",
                    preview_line(&text, 60)
                ))
            } else {
                Ok(format!(
                    "note added to state.md (no project open): {}",
                    preview_line(&text, 60)
                ))
            }
        }
        Command::Park(text) => {
            let text = clean_text(text);
            if text.is_empty() {
                return Err("park needs text".to_string());
            }
            let mut st = read_state(dir);
            let already = st.park.iter().any(|p| p == &text);
            if !already {
                st.park.push(text.clone());
            }
            write_state(dir, &st, now)?;
            verify_state(dir, "park:")?;
            verify_state(dir, &text)?;
            if already {
                Ok(format!("already parked: {} (nothing changed)", text))
            } else {
                Ok(format!("parked: {}", text))
            }
        }
        Command::StartProject(idea) => {
            let idea = clean_text(idea);
            if idea.is_empty() {
                return Err("start needs an idea".to_string());
            }
            let home = home_dir().ok_or_else(|| "no home folder".to_string())?;
            let started = crate::folder::start_project(&home.join("Projects"), &idea)?;
            let mut st = read_state(dir);
            st.current = Some(started.name.clone());
            st.project = Some(started.root.clone());
            write_state(dir, &st, now)?;
            verify_state(dir, &format!("current: {}", started.name))?;
            verify_state(dir, &format!("project: {}", started.root.display()))?;
            Ok(format!(
                "started {} · card #{} in {} · saved in state.md",
                started.name,
                started.ticket.id,
                started.ticket.stage.label()
            ))
        }
        Command::Queue(item) => {
            let item = clean_text(item);
            if item.is_empty() {
                return Err("queue needs an item".to_string());
            }
            let path = read_state(dir)
                .project
                .filter(|p| p.is_dir())
                .ok_or_else(|| "no project open".to_string())?;
            let ticket = crate::folder::queue_ticket(&path, &item)?;
            let cards = crate::board::board_from_folder(&path).tickets.len();
            let st = read_state(dir);
            write_state(dir, &st, now)?;
            verify_state(dir, &format!("board: {} cards", cards))?;
            verify_state(dir, &format!("project: {}", path.display()))?;
            Ok(format!(
                "queued card #{} in INBOX ({} cards on board)",
                ticket.id, cards
            ))
        }
        Command::Show(which) => match which.as_str() {
            "home" | "board" | "team" | "agents" | "settings" | "needs" | "workers" | "jobs"
            | "one" | "old" => Err(format!("{} needs BuffDeck running", which)),
            other => Err(format!(
                "unknown screen: {} (home, board, team, agents, workers, jobs, settings, needs, old, one)",
                other
            )),
        },
        Command::Select(id) => {
            if clean_text(id).is_empty() {
                Err("select needs a row id".to_string())
            } else {
                Err("select needs BuffDeck running".to_string())
            }
        }
        Command::Needs => Err("needs needs BuffDeck running".to_string()),
        Command::Answer { .. } => Err("answer needs BuffDeck running".to_string()),
        Command::State => Err("state needs BuffDeck running".to_string()),
    }
}

// ---------------------------------------------------------------------------
// Results
// ---------------------------------------------------------------------------

fn append_line(path: &Path, line: &str) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("cannot append to {}: {}", path.display(), e))?;
    writeln!(f, "{}", line).map_err(|e| format!("cannot write {}: {}", path.display(), e))
}

/// Ids that already have a result line.
fn result_ids(text: &str) -> HashSet<String> {
    let mut ids = HashSet::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let body = t.strip_prefix("- ").unwrap_or(t);
        if let Some(id) = body.split('|').next().map(str::trim)
            && !id.is_empty()
        {
            ids.insert(id.to_string());
        }
    }
    ids
}

/// Full result line for `id`, if there is one.
pub fn find_result(dir: &Path, id: &str) -> Option<String> {
    let text = fs::read_to_string(results_path(dir)).ok()?;
    for line in text.lines() {
        let t = line.trim();
        let body = t.strip_prefix("- ").unwrap_or(t);
        if body.split('|').next().map(str::trim) == Some(id) {
            return Some(t.to_string());
        }
    }
    None
}

/// Process every command line without a result yet. Unknown lines stay in
/// `commands.md`, get `fail: unknown command`, and are copied to `unsorted.md`.
/// Returns `(id, status)` for each new result, where status is `ok` or
/// `fail: <reason>`. A small file lock keeps the app tick and this local
/// processor from running the same line twice.
pub fn process_pending(dir: &Path, now: &str) -> Result<Vec<(String, String)>, String> {
    ensure_files(dir).map_err(|e| format!("cannot prepare loop folder: {}", e))?;
    let Some(_lock) = lock_loop(dir) else {
        return Ok(Vec::new());
    };
    let root = work_root(dir);
    let pending = pending_commands(dir)?;
    let mut fresh = Vec::new();
    for parsed in pending {
        let status = match execute(dir, &root, &parsed, now) {
            Ok(change) => format!("ok: {}", change),
            Err(reason) => format!("fail: {}", reason),
        };
        record_result(dir, &parsed.id, now, &status)?;
        fresh.push((parsed.id, status));
    }
    Ok(fresh)
}

// ---------------------------------------------------------------------------
// Lock, pending helpers, answers and info
// ---------------------------------------------------------------------------

/// Held while one processor reads pending commands and writes their results.
pub struct LoopLock {
    path: PathBuf,
}

impl Drop for LoopLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Try to take the loop process lock. A lock older than 15 s is stale and
/// replaced. Returns `None` while another processor holds it.
pub fn lock_loop(dir: &Path) -> Option<LoopLock> {
    let _ = fs::create_dir_all(dir);
    let path = dir.join("process.lock");
    for _ in 0..2 {
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Some(LoopLock { path }),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let stale = fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .map(|d| d.as_secs() > 15)
                    .unwrap_or(false);
                if stale {
                    let _ = fs::remove_file(&path);
                    continue;
                }
                return None;
            }
            Err(_) => return None,
        }
    }
    None
}

/// Commands in `commands.md` that have no result yet.
pub fn pending_commands(dir: &Path) -> Result<Vec<ParsedLine>, String> {
    ensure_files(dir).map_err(|e| format!("cannot prepare loop folder: {}", e))?;
    let done = fs::read_to_string(results_path(dir))
        .map(|t| result_ids(&t))
        .unwrap_or_default();
    let commands = fs::read_to_string(commands_path(dir)).unwrap_or_default();
    let mut out = Vec::new();
    for (i, line) in commands.lines().enumerate() {
        if let Some(parsed) = parse_command_line(line, i + 1)
            && !done.contains(&parsed.id)
        {
            out.push(parsed);
        }
    }
    Ok(out)
}

/// Append one result line.
pub fn record_result(dir: &Path, id: &str, now: &str, status: &str) -> Result<(), String> {
    append_line(
        &results_path(dir),
        &format!("- {} | {} | {}", id, now, status),
    )
}

/// Copy one unmatched bark to `unsorted.md`.
pub fn record_unsorted(dir: &Path, now: &str, raw: &str) -> Result<(), String> {
    append_line(&unsorted_path(dir), &format!("- {} | {}", now, raw))?;
    let text = fs::read_to_string(unsorted_path(dir))
        .map_err(|e| format!("unsorted.md is not readable: {}", e))?;
    if text.contains(raw) {
        Ok(())
    } else {
        Err("unsorted.md does not show the raw line".to_string())
    }
}

/// The id of a result line (`- <id> | <time> | <status>`).
pub fn result_id(line: &str) -> Option<String> {
    let body = line.trim().trim_start_matches("- ");
    body.split('|')
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Cap on answers kept in `state.md`.
pub const MAX_ANSWERS: usize = 50;

/// Record one ask answer in the loop state (the last [`MAX_ANSWERS`] stay).
pub fn push_answer(st: &mut LoopState, id: &str, question: &str, answer: &str) {
    let entry = format!(
        "{} | {} => {}",
        id,
        clean_text(question),
        clean_text(answer)
    );
    st.answers.push(entry);
    if st.answers.len() > MAX_ANSWERS {
        let drop = st.answers.len() - MAX_ANSWERS;
        st.answers.drain(0..drop);
    }
}

/// Answer text for result id `id`, if one was recorded.
pub fn find_answer(dir: &Path, id: &str) -> Option<String> {
    let st = read_state(dir);
    let prefix = format!("{} | ", id);
    for entry in st.answers.iter().rev() {
        if let Some(rest) = entry.strip_prefix(&prefix)
            && let Some((_, answer)) = rest.split_once(" => ")
        {
            return Some(answer.trim().to_string());
        }
    }
    None
}

fn cut_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}

/// Plain answer for `ask <text>`: local facts only, no model or network call.
pub fn answer_question(
    dir: &Path,
    question: &str,
    project: Option<&Path>,
    st: &LoopState,
    extra: &str,
) -> String {
    let q = question.trim();
    let lower = q.to_ascii_lowercase();
    let project = project.filter(|p| p.is_dir());
    let board = project.map(board_from_folder);
    let project_name = project
        .and_then(|p| crate::folder::directory_of(p).ok())
        .map(|d| d.name)
        .or_else(|| st.current.clone());
    let summary = match &board {
        Some(b) if !b.tickets.is_empty() => {
            let done = b.columns[6].len();
            let (label, tid) = next_action(b);
            let next = match tid {
                Some(id) => format!("{} (card {})", label, id),
                None => label.to_string(),
            };
            format!(
                "{} tickets, {} need you, {} done, next: {}",
                b.tickets.len(),
                b.needs_you.len(),
                done,
                next
            )
        }
        Some(_) => "no cards yet".to_string(),
        None => "no project open".to_string(),
    };
    let answer = if lower == "help"
        || lower == "?"
        || lower == "commands"
        || lower.starts_with("what can you")
    {
        format!(
            "I drive BuffDeck through the loop folder. Commands: {}. Ask me: status, next, board, projects, digest, explain <step>, help.",
            COMMANDS_V2.join(" | ")
        )
    } else if lower.starts_with("explain")
        || lower.starts_with("what does ")
        || (lower.starts_with("what is ") && !lower.contains("next") && !lower.contains("running"))
        || lower.starts_with("how does ")
    {
        explain_step(q)
    } else if lower == "projects" || lower.starts_with("list projects") || lower == "list" {
        let root = work_root(dir);
        let rows = scan_projects(&root, dir);
        if rows.is_empty() {
            "No projects in the work folder yet.".to_string()
        } else {
            let list: Vec<String> = rows
                .iter()
                .map(|(name, _, cards)| format!("{} ({} cards)", name, cards))
                .collect();
            format!("Projects: {}", list.join(", "))
        }
    } else if lower == "next"
        || lower.starts_with("what is next")
        || lower.starts_with("what's next")
    {
        match &board {
            Some(b) if !b.tickets.is_empty() => {
                let (label, tid) = next_action(b);
                match tid {
                    Some(id) => format!("Next: {} (card {}).", label, id),
                    None => format!("Next: {}.", label),
                }
            }
            Some(_) => "No cards yet. Add an idea on BOARD or start a project on HOME.".to_string(),
            None => "No project is open yet. Type an idea in the Start box on HOME.".to_string(),
        }
    } else if lower == "board" || lower == "tickets" || lower.starts_with("show board") {
        match &board {
            Some(b) => {
                let cols: Vec<String> = COLUMNS
                    .iter()
                    .enumerate()
                    .map(|(i, stage)| format!("{} {}", stage.label(), b.columns[i].len()))
                    .collect();
                let needs: Vec<String> = b
                    .needs_you
                    .iter()
                    .filter_map(|&i| b.tickets.get(i))
                    .map(|t| t.id.clone())
                    .collect();
                let (label, tid) = next_action(b);
                let next = match tid {
                    Some(id) => format!("{} (card {})", label, id),
                    None => label.to_string(),
                };
                format!(
                    "{}: {} tickets, {} need you{}. Columns: {}. Next: {}.",
                    st.current.as_deref().unwrap_or("Board"),
                    b.tickets.len(),
                    b.needs_you.len(),
                    if needs.is_empty() {
                        String::new()
                    } else {
                        format!(" (cards {})", needs.join(", "))
                    },
                    cols.join(" | "),
                    next
                )
            }
            None => "No project is open yet.".to_string(),
        }
    } else if lower == "digest"
        || lower == "summary"
        || lower == "status"
        || lower.starts_with("summarize")
        || lower.contains("what happened")
        || lower.contains("what is running")
        || lower.contains("while i was away")
    {
        let mut line = format!(
            "{}: {}. Loop running: {}.",
            project_name.unwrap_or_else(|| "No project".to_string()),
            summary,
            if st.running { "yes" } else { "no" }
        );
        if let Some(root) = project
            && let Ok(text) = fs::read_to_string(root.join(".buffdeck/takeover.md"))
            && let Some(first) = text.lines().map(str::trim).find(|l| !l.is_empty())
        {
            line.push_str(&format!(" Digest: {}", first));
        }
        if let Some(last) = st.notes.last() {
            line.push_str(&format!(" Last note: {}", last));
        }
        line
    } else {
        format!(
            "{}: {}. Ask: status, next, board, projects, digest, explain grilling, help.",
            project_name.unwrap_or_else(|| "No project".to_string()),
            summary
        )
    };
    let mut out = clean_text(&answer);
    if !extra.trim().is_empty() {
        out.push_str(" | ");
        out.push_str(extra.trim());
    }
    cut_chars(&out, 1200)
}

/// One engine row in the info snapshot.
#[derive(Clone, Debug, Default)]
pub struct EngineInfo {
    pub id: String,
    pub label: String,
    pub state: String,
    pub action: String,
    pub detail: String,
}

/// One chat activity row in the info snapshot.
#[derive(Clone, Debug, Default)]
pub struct ActivityRow {
    pub time: String,
    pub project: String,
    pub chat: String,
    pub what: String,
    pub detail: String,
}

/// One freecode worker row in the info snapshot.
#[derive(Clone, Debug, Default)]
pub struct FreecodeRowInfo {
    pub id: String,
    pub title: String,
    pub project: String,
    pub state: String,
    pub detail: String,
    pub pr_url: String,
    pub queued_waiting: usize,
    pub queued_running: usize,
}

/// Read freecode worker rows from real local data (`freecode_queue::scan`).
pub fn freecode_rows() -> Vec<FreecodeRowInfo> {
    let data = crate::freecode_queue::scan();
    data.workers
        .iter()
        .map(|w| FreecodeRowInfo {
            id: w.id.clone(),
            title: w.title.clone(),
            project: w.project.clone(),
            state: w.state.label().to_string(),
            detail: w.detail.clone(),
            pr_url: w.pr_url.clone(),
            queued_waiting: w
                .queue
                .iter()
                .filter(|q| q.state == crate::freecode_queue::ItemState::Waiting)
                .count(),
            queued_running: w
                .queue
                .iter()
                .filter(|q| q.state == crate::freecode_queue::ItemState::Running)
                .count(),
        })
        .collect()
}

/// Live view facts for the machine-readable `info.json` snapshot.
#[derive(Clone, Debug, Default)]
pub struct ViewInfo {
    pub app: bool,
    pub pid: u32,
    pub layout: String,
    pub screen: String,
    pub selected: Option<String>,
    pub manager_model: String,
    pub assistant_model: String,
    pub engines: Vec<EngineInfo>,
    pub activity: Vec<ActivityRow>,
    pub known: Vec<KnownDir>,
    pub pins: Vec<String>,
    pub freecode: Vec<FreecodeRowInfo>,
}

/// Path of the machine-readable snapshot.
pub fn info_path(dir: &Path) -> PathBuf {
    dir.join("info.json")
}

/// Build the full JSON snapshot from disk facts plus `view`. Pure: no reads
/// outside the control folder and the open project folder.
pub fn info_json(dir: &Path, st: &LoopState, now: &str, view: &ViewInfo) -> Value {
    let root = work_root(dir);
    let project = st.project.clone().filter(|p| p.is_dir());
    let project_s = project
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let project_name = project
        .as_ref()
        .and_then(|p| crate::folder::directory_of(p).ok())
        .map(|d| d.name)
        .or_else(|| st.current.clone());
    let board = project.as_ref().map(|p| board_from_folder(p));
    let mut tickets = Vec::new();
    let mut columns = Vec::new();
    let mut needs = Vec::new();
    let mut next_label: Option<String> = None;
    let mut next_ticket: Option<String> = None;
    if let Some(b) = &board {
        for (i, t) in b.tickets.iter().enumerate() {
            let needs_you = b.needs_you.contains(&i);
            if needs_you {
                needs.push(t.id.clone());
            }
            tickets.push(json!({
                "id": t.id,
                "title": t.title,
                "stage": t.stage.as_str(),
                "stage_label": t.stage.label(),
                "needs_you": needs_you,
                "engine": t.engine,
                "depends_on": t.depends_on,
            }));
        }
        for (i, stage) in COLUMNS.iter().enumerate() {
            let ids: Vec<String> = b.columns[i]
                .iter()
                .filter_map(|&ti| b.tickets.get(ti))
                .map(|t| t.id.clone())
                .collect();
            columns.push(json!({
                "stage": stage.as_str(),
                "label": stage.label(),
                "tickets": ids,
            }));
        }
        let (label, tid) = next_action(b);
        next_label = Some(label.to_string());
        next_ticket = tid;
    }
    let ticket_count = tickets.len();
    let board_json = board.as_ref().map(|_| {
        json!({
            "tickets": ticket_count,
            "needs_you": needs,
            "columns": columns,
            "next": {"label": next_label, "ticket": next_ticket},
        })
    });
    let mut projects: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for k in &view.known {
        let path = Path::new(&k.root);
        if !path.is_dir() {
            continue;
        }
        let cards = read_tickets(path).len();
        let name = crate::folder::directory_of(path)
            .map(|d| d.name)
            .unwrap_or_else(|_| k.root.clone());
        projects.push(json!({
            "name": name,
            "root": k.root,
            "cards": cards,
            "pinned": crate::folder::is_pinned(&view.pins, &k.root),
            "archived": k.archived,
            "current": crate::folder::same_root(&k.root, &project_s),
            "source": "known",
        }));
        seen.push(k.root.clone());
    }
    for (name, path, cards) in scan_projects(&root, dir) {
        let root_s = path.display().to_string();
        if seen.iter().any(|s| crate::folder::same_root(s, &root_s)) {
            continue;
        }
        projects.push(json!({
            "name": name,
            "root": root_s,
            "cards": cards,
            "pinned": crate::folder::is_pinned(&view.pins, &root_s),
            "archived": false,
            "current": crate::folder::same_root(&root_s, &project_s),
            "source": "work",
        }));
    }
    let mut out = json!({
        "updated": now,
        "app": if view.app { "running" } else { "closed" },
        "pid": view.pid,
        "loop": dir.display().to_string(),
        "layout": view.layout,
        "screen": view.screen,
        "selected": view.selected,
        "running": st.running,
        "current": st.current,
        "project": if project_s.is_empty() { Value::Null } else { json!(project_s) },
        "project_name": project_name,
        "board": board_json,
        "tickets": tickets,
        "next": {"label": next_label, "ticket": next_ticket},
        "projects": projects,
        "park": st.park,
        "notes": st.notes,
        "asks": st.asks,
        "answers": st.answers,
        "commands": COMMANDS_V2,
        "freecode": {
            "slots": {
                "goal": crate::freecode_queue::PR_SLOTS_GOAL,
                "in_use": view.freecode.iter().filter(|r| r.state.eq_ignore_ascii_case("running")).count(),
                "available": crate::freecode_queue::PR_SLOTS_GOAL.saturating_sub(
                    view.freecode.iter().filter(|r| r.state.eq_ignore_ascii_case("running")).count()
                ),
            },
            "rows": view.freecode.iter().map(|r| json!({
                "id": r.id,
                "title": r.title,
                "project": r.project,
                "state": r.state,
                "detail": r.detail,
                "pr_url": r.pr_url,
                "queued_waiting": r.queued_waiting,
                "queued_running": r.queued_running,
            })).collect::<Vec<_>>(),
        },
    });
    if let Some(team) = out
        .as_object_mut()
        .map(|o| o.entry("team").or_insert(Value::Null))
    {
        *team = json!({
            "manager_model": view.manager_model,
            "assistant_model": view.assistant_model,
            "engines": view.engines.iter().map(|e| json!({
                "id": e.id,
                "label": e.label,
                "state": e.state,
                "action": e.action,
                "detail": e.detail,
            })).collect::<Vec<_>>(),
        });
    }
    if let Some(activity) = out
        .as_object_mut()
        .map(|o| o.entry("activity").or_insert(Value::Null))
    {
        *activity = json!(
            view.activity
                .iter()
                .map(|a| json!({
                    "time": a.time,
                    "project": a.project,
                    "chat": a.chat,
                    "what": a.what,
                    "detail": a.detail,
                }))
                .collect::<Vec<_>>()
        );
    }
    // Live agent stats: the state file the tick wrote while the app runs, else
    // a fresh read from the real sources (never the old file of a closed app).
    // Live agent stats and the P4 agent view: the state files the tick wrote
    // while the app runs, else a fresh read from the real sources (never the
    // old file of a closed app).
    let now_ms = crate::util::now_ms();
    let agents = if view.app {
        crate::agent_stats::read_state(dir).unwrap_or_else(|| crate::agent_stats::scan(now_ms))
    } else {
        crate::agent_stats::scan(now_ms)
    };
    let agent_view = if view.app {
        crate::agent_view::read_state(dir).unwrap_or_else(|| crate::agent_view::scan(now_ms))
    } else {
        crate::agent_view::scan(now_ms)
    };
    if let Some(obj) = out.as_object_mut() {
        obj.insert("agents".to_string(), agents.to_json(now_ms));
        obj.insert("agent_view".to_string(), agent_view.to_json());
    }
    out
}

/// Write `info.json` when the text changed (temp file + replace).
pub fn write_info_json(dir: &Path, value: &Value) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create loop folder: {}", e))?;
    let text = serde_json::to_string_pretty(value).unwrap_or_default();
    let target = info_path(dir);
    if let Ok(old) = fs::read_to_string(&target)
        && old == text
    {
        return Ok(());
    }
    let tmp = dir.join("info.json.tmp");
    fs::write(&tmp, text.as_bytes()).map_err(|e| format!("cannot write info.json: {}", e))?;
    if fs::rename(&tmp, &target).is_err() {
        fs::copy(&tmp, &target).map_err(|e| format!("cannot replace info.json: {}", e))?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

/// The last `info.json` when it came from a live app process.
fn read_live_info(dir: &Path) -> Option<Value> {
    let text = fs::read_to_string(info_path(dir)).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    if v.get("app").and_then(Value::as_str) != Some("running") {
        return None;
    }
    let pid = v.get("pid").and_then(Value::as_u64)? as u32;
    if pid == 0 || !crate::instance::pid_running(pid) {
        return None;
    }
    Some(v)
}

/// True when a live BuffDeck process wrote `info.json` for this loop folder.
pub fn app_running(dir: &Path) -> bool {
    read_live_info(dir).is_some()
}

/// First value of a top-level `key: value` line in `state.md` (`-` if absent).
fn state_field(text: &str, key: &str) -> String {
    let prefix = format!("{}:", key);
    for line in text.lines() {
        if let Some(v) = line.strip_prefix(&prefix) {
            let v = v.trim();
            return if v.is_empty() {
                "-".to_string()
            } else {
                v.to_string()
            };
        }
    }
    "-".to_string()
}

/// `buffy ctl state` body: ensure the loop files and return the short block.
/// Works with BuffDeck open or closed, and never waits on the app.
pub fn ctl_state(dir: &Path) -> Result<String, String> {
    ensure_files(dir).map_err(|e| format!("cannot prepare loop folder: {}", e))?;
    Ok(state_brief(dir))
}

/// Short plain block for `buffy ctl state`: app state, freshness, view,
/// project, selected card, what is running, what needs Alexandra, next step.
pub fn state_brief(dir: &Path) -> String {
    let text = fs::read_to_string(state_path(dir)).unwrap_or_default();
    let app = match read_live_info(dir) {
        Some(v) => format!(
            "running (pid {})",
            v.get("pid").and_then(Value::as_u64).unwrap_or(0)
        ),
        None => "closed".to_string(),
    };
    let layout = state_field(&text, "layout");
    let screen = state_field(&text, "screen");
    let view = if layout == "-" && screen == "-" {
        "-".to_string()
    } else {
        format!("{} · {}", layout, screen)
    };
    let current = state_field(&text, "current");
    let project = state_field(&text, "project");
    let project_line = if project == "-" {
        "-".to_string()
    } else if current == "-" {
        project
    } else {
        format!("{} ({})", current, project)
    };
    let mut out = String::new();
    out.push_str(&format!("app: {}\n", app));
    out.push_str(&format!("updated: {}\n", state_field(&text, "updated")));
    out.push_str(&format!("view: {}\n", view));
    out.push_str(&format!("project: {}\n", project_line));
    out.push_str(&format!("selected: {}\n", state_field(&text, "selected")));
    out.push_str(&format!(
        "running_now: {}\n",
        state_field(&text, "running_now")
    ));
    out.push_str(&format!("needs_you: {}\n", state_field(&text, "needs_you")));
    out.push_str(&format!("next: {}\n", state_field(&text, "next")));
    out
}

/// Full info for the CLI/HTTP callers: the live app's `info.json` when the
/// app is running, else an offline snapshot from settings, disk and loop files.
pub fn info_for_cli(dir: &Path) -> Value {
    let _ = ensure_files(dir);
    if let Some(live) = read_live_info(dir) {
        return live;
    }
    let now = now_stamp();
    let st = read_state(dir);
    let settings = crate::config::load_settings();
    let ui = crate::ui_state::load_ui_state();
    let layout = if settings.one_ui { "one" } else { "old" };
    let screen = if settings.one_ui {
        "home".to_string()
    } else {
        ui.screen.clone()
    };
    let feed = crate::chat_activity::scan();
    let activity = feed
        .events
        .iter()
        .map(|e| ActivityRow {
            time: e.time.clone(),
            project: e.project.clone(),
            chat: e.chat.clone(),
            what: e.what.clone(),
            detail: e.detail.clone(),
        })
        .collect();
    let view = ViewInfo {
        app: false,
        pid: 0,
        layout: layout.to_string(),
        screen,
        selected: None,
        manager_model: settings.team_manager_model.clone(),
        assistant_model: settings.team_assistant_model.clone(),
        engines: Vec::new(),
        activity,
        known: settings.known_dirs.clone(),
        pins: settings.factory_pins.clone(),
        freecode: freecode_rows(),
    };
    info_json(dir, &st, &now, &view)
}

/// Short human summary of an info snapshot.
pub fn info_text(v: &Value) -> String {
    let s = |ptr: &str| {
        v.pointer(ptr)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let mut out = String::new();
    if s("/app") == "running" {
        out.push_str(&format!(
            "app: running (pid {})\n",
            v.get("pid").and_then(Value::as_u64).unwrap_or(0)
        ));
    } else {
        out.push_str("app: closed\n");
    }
    out.push_str(&format!(
        "layout: {} · screen: {}\n",
        s("/layout"),
        s("/screen")
    ));
    let current = s("/current");
    let project = s("/project");
    if project.is_empty() {
        out.push_str("project: -\n");
    } else {
        out.push_str(&format!(
            "project: {} ({})\n",
            if current.is_empty() {
                "-".to_string()
            } else {
                current.clone()
            },
            project
        ));
    }
    if let Some(b) = v.get("board").filter(|b| b.is_object()) {
        let n = b.get("tickets").and_then(Value::as_u64).unwrap_or(0);
        let needs = b
            .get("needs_you")
            .and_then(Value::as_array)
            .map(|a| a.len())
            .unwrap_or(0);
        let label = b
            .pointer("/next/label")
            .and_then(Value::as_str)
            .unwrap_or("-");
        let ticket = b.pointer("/next/ticket").and_then(Value::as_str);
        let next = match ticket {
            Some(t) if !t.is_empty() => format!("{} (card {})", label, t),
            _ => label.to_string(),
        };
        out.push_str(&format!(
            "board: {} tickets · {} need you · next: {}\n",
            n, needs, next
        ));
    } else {
        out.push_str("board: -\n");
    }
    out.push_str(&format!(
        "loop: running {} · current {}\n",
        if v.get("running").and_then(Value::as_bool).unwrap_or(false) {
            "yes"
        } else {
            "no"
        },
        if current.is_empty() {
            "-".to_string()
        } else {
            current.clone()
        }
    ));
    if let Some(projects) = v.get("projects").and_then(Value::as_array)
        && !projects.is_empty()
    {
        let names: Vec<String> = projects
            .iter()
            .map(|p| {
                let name = p.get("name").and_then(Value::as_str).unwrap_or("?");
                let cards = p.get("cards").and_then(Value::as_u64).unwrap_or(0);
                let mut tags: Vec<&str> = Vec::new();
                if p.get("current").and_then(Value::as_bool) == Some(true) {
                    tags.push("open");
                }
                if p.get("pinned").and_then(Value::as_bool) == Some(true) {
                    tags.push("pinned");
                }
                if p.get("archived").and_then(Value::as_bool) == Some(true) {
                    tags.push("archived");
                }
                format!(
                    "{} ({} cards{})",
                    name,
                    cards,
                    if tags.is_empty() {
                        String::new()
                    } else {
                        format!(", {}", tags.join(", "))
                    }
                )
            })
            .collect();
        out.push_str(&format!("projects: {}\n", names.join(" · ")));
    }
    if let Some(fc) = v.pointer("/freecode/rows").and_then(Value::as_array)
        && !fc.is_empty()
    {
        let rows: Vec<String> = fc
            .iter()
            .map(|r| {
                format!(
                    "{} {} [{}]",
                    r.get("project").and_then(Value::as_str).unwrap_or("?"),
                    r.get("title").and_then(Value::as_str).unwrap_or("?"),
                    r.get("state").and_then(Value::as_str).unwrap_or("?")
                )
            })
            .collect();
        out.push_str(&format!("freecode: {}\n", rows.join(" · ")));
    }
    if let Some(engines) = v.pointer("/team/engines").and_then(Value::as_array)
        && !engines.is_empty()
    {
        let rows: Vec<String> = engines
            .iter()
            .map(|e| {
                format!(
                    "{} [{}]",
                    e.get("label").and_then(Value::as_str).unwrap_or("?"),
                    e.get("state").and_then(Value::as_str).unwrap_or("?")
                )
            })
            .collect();
        out.push_str(&format!("engines: {}\n", rows.join(" · ")));
    }
    if let Some(ans) = v
        .get("answers")
        .and_then(Value::as_array)
        .and_then(|a| a.last())
        .and_then(Value::as_str)
    {
        out.push_str(&format!("last answer: {}\n", ans));
    }
    out
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

fn next_command_id(dir: &Path, base: &str) -> String {
    let existing = fs::read_to_string(commands_path(dir)).unwrap_or_default();
    if !existing.contains(base) {
        return base.to_string();
    }
    for n in 2..10_000 {
        let id = format!("{}-{}", base, n);
        if !existing.contains(&id) {
            return id;
        }
    }
    base.to_string()
}

/// Append one command line to `commands.md` with a fresh id and time.
/// Returns the id.
pub fn append_command(dir: &Path, text: &str, now: &str) -> Result<String, String> {
    let text = clean_text(text);
    if text.is_empty() {
        return Err("empty command".to_string());
    }
    let base = format!("c-{}", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let id = next_command_id(dir, &base);
    let line = format!("- {} | {} | {}", id, now, text);
    append_line(&commands_path(dir), &line)?;
    Ok(id)
}

/// Send one command over the loopback control port and return its JSON reply.
/// `None` means the port could not be reached (app closed); `Some(Ok)` means
/// the running app answered; `Some(Err)` is a plain error from the live door.
fn live_door_request(text: &str, wait: Duration) -> Option<Result<Value, String>> {
    let env = fs::read_to_string(crate::control::ctl_env_path()).ok()?;
    let mut port = 0u16;
    let mut token = String::new();
    for line in env.lines() {
        if let Some(v) = line.strip_prefix("BUFFDECK_CTL_PORT=") {
            port = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("BUFFDECK_CTL_TOKEN=") {
            token = v.trim().to_string();
        }
    }
    if port == 0 || token.is_empty() {
        return None;
    }
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream =
        std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(200)).ok()?;
    let wait_ms = wait.as_millis().clamp(50, 5000) as u64;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(wait_ms + 250)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let body = json!({ "command": text }).to_string();
    let req = format!(
        "POST /ctl/buffy-command HTTP/1.1\r\nHost: 127.0.0.1\r\nX-BuffDeck-Token: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        token,
        body.len(),
        body
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return None;
    }
    let mut raw = Vec::new();
    if let Err(e) = stream.read_to_end(&mut raw) {
        if matches!(
            e.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ) {
            return Some(Err(format!("BuffDeck did not answer in {} ms", wait_ms)));
        }
        return None;
    }
    let text = String::from_utf8_lossy(&raw);
    let (_, b) = text.split_once("\r\n\r\n")?;
    let v: Value = serde_json::from_str(b.trim()).ok()?;
    if v.get("result").is_some() || v.get("answer").is_some() {
        return Some(Ok(v));
    }
    if let Some(e) = v.get("error").and_then(|x| x.as_str()) {
        return Some(Err(e.to_string()));
    }
    Some(Err(
        "unexpected reply from the BuffDeck control port".to_string()
    ))
}

/// Send one command through the running app's live door (loopback control
/// port). Returns `None` when the control port cannot be reached (app closed),
/// so the caller can use the loop-folder path. `Some(Ok(line))` and
/// `Some(Err(reason))` mean the running app owned the command.
fn live_door_command(text: &str, wait: Duration) -> Option<Result<String, String>> {
    let v = match live_door_request(text, wait)? {
        Ok(v) => v,
        Err(e) => return Some(Err(e)),
    };
    if v.get("result").and_then(Value::as_str) == Some("state")
        && let Some(answer) = v.get("answer").and_then(Value::as_str)
        && !answer.is_empty()
    {
        return Some(Ok(answer.to_string()));
    }
    if let Some(result) = v.get("result").and_then(|x| x.as_str()) {
        let ms = v.get("ms").and_then(|x| x.as_u64()).unwrap_or(0);
        return Some(Ok(format!("{} · took {} ms (live)", result, ms)));
    }
    if let Some(e) = v.get("error").and_then(|x| x.as_str()) {
        return Some(Err(e.to_string()));
    }
    Some(Err(
        "unexpected reply from the BuffDeck control port".to_string()
    ))
}

/// Read the live screen snapshot (`state`) over the loopback control port.
/// This path reads only: it never creates loop files and never sends a command
/// that the app would record. `None` means BuffDeck is not reachable.
fn live_state_request(wait: Duration) -> Option<Result<String, String>> {
    let v = match live_door_request("state", wait)? {
        Ok(v) => v,
        Err(e) => return Some(Err(e)),
    };
    if let Some(answer) = v.get("answer").and_then(Value::as_str) {
        if answer.is_empty() {
            return Some(Err("BuffDeck returned an empty state".to_string()));
        }
        return Some(Ok(if answer.ends_with('\n') {
            answer.to_string()
        } else {
            format!("{}\n", answer)
        }));
    }
    if let Some(result) = v.get("result").and_then(Value::as_str) {
        return Some(Ok(format!("{}\n", result)));
    }
    if let Some(e) = v.get("error").and_then(|x| x.as_str()) {
        return Some(Err(e.to_string()));
    }
    Some(Err(
        "unexpected reply from the BuffDeck control port".to_string()
    ))
}

/// Run one command and return its result line. When the running app owns this
/// loop folder, the command goes through the live door and comes back as soon
/// as the app UI thread has run it. Otherwise the local processor runs the
/// command at once from `commands.md`; there is no waiting loop.
pub fn submit_and_wait(dir: &Path, text: &str, wait: Duration) -> Result<String, String> {
    if dir == loop_dir()
        && let Some(res) = live_door_command(text, wait)
    {
        return res;
    }
    ensure_files(dir).map_err(|e| format!("cannot prepare loop folder: {}", e))?;
    let now = now_stamp();
    let id = append_command(dir, text, &now)?;
    process_pending(dir, &now_stamp())?;
    find_result(dir, &id).ok_or_else(|| format!("no result yet for {}", id))
}

/// Like [`submit_and_wait`], but a UI command stops here with a plain message
/// when BuffDeck is not running, before anything is written to the loop folder.
pub fn submit_checked(dir: &Path, text: &str, wait: Duration) -> Result<String, String> {
    if command_needs_app(&parse_command(text)) && !app_running(dir) {
        return Err(NOT_RUNNING.to_string());
    }
    submit_and_wait(dir, text, wait)
}

/// Append one command and wait for the running app tick to write its result.
/// Never processes the command locally (used by the app's HTTP control route).
pub fn submit_and_wait_http(
    dir: &Path,
    text: &str,
    wait: Duration,
) -> Result<(String, Option<String>), String> {
    ensure_files(dir).map_err(|e| format!("cannot prepare loop folder: {}", e))?;
    let now = now_stamp();
    let id = append_command(dir, text, &now)?;
    let deadline = Instant::now() + wait;
    loop {
        if let Some(line) = find_result(dir, &id) {
            let answer = find_answer(dir, &id);
            return Ok((line, answer));
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(format!("no result yet for {}", id))
}

fn ctl_workers(args: &[String]) -> i32 {
    let fleet = crate::workers::fleet_dir();
    let flock = crate::workers::flock_dir();
    match args.first().map(String::as_str) {
        Some("list") if args.len() == 1 => {
            let snap = crate::workers::scan(crate::util::now_ms());
            print!("{}", snap.list_text());
            0
        }
        Some("send") if args.len() >= 3 => {
            let slot = args[1].trim();
            let text = args[2..].join(" ");
            let trimmed = text.trim();
            let path = std::path::Path::new(trimmed);
            let now = crate::util::now_ms();
            let snap = crate::workers::scan(now);
            // An existing file path sends that job file; any other text is the
            // job itself. No path is needed to send a job.
            let result = if path.is_file() {
                crate::workers::send_job_in(&fleet, &flock, &snap, slot, path, now)
            } else {
                crate::workers::send_job_text(&fleet, &flock, &snap, slot, trimmed, now)
            };
            match result {
                Ok(res) => {
                    println!("{}", res.text());
                    0
                }
                Err(e) => {
                    println!("fail: {}", e);
                    1
                }
            }
        }
        _ => {
            eprintln!(
                "usage: buffdeck ctl workers list | buffdeck ctl workers send <slot> <job text|job file>"
            );
            2
        }
    }
}

const USAGE: &str = "usage: buffy ctl <command>   (same as: buffdeck-msg ctl <command>)\n\
One command per line: command · needs · example · what the answer looks like.\n\
\n\
Read state:\n\
  help | -h | --help · works closed · example: buffdeck-msg ctl help · answer: this list, exit 0\n\
  state · works closed, never writes · example: buffy ctl state · answer: 8 short lines: app, updated, view, project, selected, running_now, needs_you, next\n\
  state --full · works closed · example: buffy ctl state --full · answer: full state.md text (updated, loop, screen, needs_you, running_now, agents, unknown_sources)\n\
  state --json · works closed · example: buffdeck-msg ctl state --json · answer: JSON with app, layout, screen, needs_you and agent_view {counts, agents, chart, unknown_sources}\n\
  info [--json] · works closed · example: buffdeck-msg ctl info --json · answer: the same JSON snapshot as state --json\n\
  pc NAME status | pause | resume | job TASK · pc read ID · saved locally until BuffDeck delivers it\n\
Agent messages (works closed, no model calls):\n\
  talk ask FROM TO[@PC] [#project] QUESTION | talk inbox NAME [#project] | talk reply NAME ID ANSWER | talk read NAME ID\n\
Agents (the agent view, agents.json):\n\
  agents list · works closed, reads agents.json · example: buffdeck-msg ctl agents list · answer: \"2 working · 3 waiting · 3 blocked · 17 done today\" then one line per row \"- name | kind | pc | state | since HH:MM | detail\" and \"unknown sources: ...\" when a source is missing\n\
  agents json · works closed, reads agents.json · example: buffdeck-msg ctl agents json · answer: the agents.json content (at, counts, agents, chart, unknown_sources)\n\
  agents refresh · works closed, writes agents.json · example: buffdeck-msg ctl agents refresh · answer: \"ok: agents.json updated · 12 -> 13 agents · added: ... · working 1 -> 2 · at <tick>\" (or \"ok: agents.json created ...\"; a re-run with nothing new: \"ok: nothing changed\")\n\
  agents start <lane> <job-file> · works closed, starts one hidden side agent · example: buffdeck-msg ctl agents start kilo jobs/pong.md · answer: \"ok: started kilo-1 · Kilo · \\\"<job title>\\\" · pid 1234 · hidden · side agents up: 0 -> 1 · log <path>\" (the row kilo-1 shows on AGENTS as working; only the free kilo lane is wired; a busy lane, unknown lane or paused freecode lane gets \"fail: <reason>\")\n\
  agents stop <name> · works closed, stops it · example: buffdeck-msg ctl agents stop kilo-1 · answer: \"ok: stopped kilo-1 · kilo · \\\"<job title>\\\" · ran 12 s · pid 1234 stopped · side agents up: 1 -> 0\" (a name that is not up: \"fail: no side agent named ... is up · up now: ...\")\n\
  agents [--json] · works closed · example: buffdeck-msg ctl agents · answer: \"agents: 3 running · ...\", lanes, working now, stuck, done today, needs you (lane stats the board shows; --json for the same as JSON)\n\
  show agents · needs BuffDeck running · example: buffdeck-msg ctl \"show agents\" · answer: \"ok: view changed: BOARD -> AGENTS\" or \"ok: already on AGENTS (nothing changed)\"\n\
NEEDS YOU:\n\
  needs · works closed · example: buffdeck-msg ctl needs · answer: \"needs: 1 waiting\" then one line per item: id, kind, source, question, options, time\n\
  answer <id> <choice> · needs BuffDeck running · example: buffdeck-msg ctl answer chat-m-1 1 · answer: \"ok: answered ...\" then \"changed: <id> answered \\\"<choice>\\\" · N item(s) still waiting\"\n\
Workers:\n\
  workers list · works closed · example: buffdeck-msg ctl workers list · answer: one line per slot (state, installed, active run)\n\
  workers send <slot> <job text|job file> · works closed · example: buffdeck-msg ctl workers send OpenCode \"fix the login retry\" · answer: \"sent: OpenCode <- ... · \\\"fix the login retry\\\" · job stored ... · no run started\"\n\
  get_work_queue · works closed · example: buffdeck-msg ctl get_work_queue · answer: open jobs from jobs.json or \"fail: <reason>\"\n\
  get_night_work_queue · works closed · example: buffdeck-msg ctl get_night_work_queue · answer: night jobs or \"fail: <reason>\"\n\
Loop and screens (typed into commands.md; need BuffDeck running):\n\
  home | board | team | settings | needs | one | old · example: buffdeck-msg ctl board · answer: \"ok: view changed: HOME -> BOARD\" or \"ok: already on BOARD (nothing changed)\"\n\
  show <screen> · example: buffdeck-msg ctl \"show agents\" · answer: \"ok: view changed: BOARD -> AGENTS\" (screens: home, board, team, agents, workers, settings, needs, old, one)\n\
  refresh · example: buffdeck-msg ctl refresh · answer: \"ok: refreshed the view and state.md (BOARD)\"\n\
  open team | open needs | open jobs · needs BuffDeck running · example: buffdeck-msg ctl \"open needs\" · answer: \"ok: view changed: HOME -> NEEDS YOU\" (jobs opens WORKERS)\n\
  open <project> · example: buffdeck-msg ctl \"open demo-app\" · answer: \"ok: opened demo-app · view BOARD\"\n\
  start <idea> · example: buffdeck-msg ctl \"start grocery list\" · answer: \"ok: started ... · card #001 in ... · view BOARD\"\n\
  queue <item> · example: buffdeck-msg ctl \"queue fix login\" · answer: \"ok: queued card #001 in INBOX (1 cards on board)\"\n\
  start next · example: buffdeck-msg ctl \"start next\" · answer: \"ok: loop running · next: WATCH BUILDING (card 001)\"\n\
  stop · example: buffdeck-msg ctl stop · answer: \"ok: loop stopped (running: yes -> no)\" or \"ok: already stopped (nothing changed)\"\n\
  select <row id> · needs BuffDeck running · example: buffdeck-msg ctl \"select flock-inbox-buffy-0-...\" · answer: \"ok: selected row ... on NEEDS YOU\" (or a board card id / worker row id)\n\
  select <card> · example: buffdeck-msg ctl \"select 001\" · answer: \"ok: selected card #001 on BOARD\"\n\
  ask <text> · example: buffdeck-msg ctl \"ask what is next?\" · answer: \"ok: answered in assistant panel · saved to state.md: ...\" then \"answer: <text>\"\n\
  note <text> · example: buffdeck-msg ctl \"note keep the loop small\" · answer: \"ok: note added to state.md and context.md: ...\"\n\
  park <text> · example: buffdeck-msg ctl \"park try later\" · answer: \"ok: parked: try later\"\n\
Every answer is one result line: \"ok: ...\" or \"fail: <reason>\" (exit 0 ok, 1 fail, 2 usage). A bad name or bad command gets \"fail: <reason>\", never silence. The same command twice changes nothing and says so.\n\
Guide: docs/AGENT-DRIVE.md";

/// Run one `ctl agents ...` subcommand against `dir`: the text to print on
/// `Ok`, or the reason for `fail: <reason>`.
pub fn agents_command(dir: &Path, args: &[String], now_ms: i64) -> Result<String, String> {
    match args.first().map(String::as_str) {
        None => {
            let stats = live_agents(dir, now_ms);
            let needs_line = needs_line_from_dir(dir);
            Ok(agents_text(&stats, &needs_line))
        }
        Some("--json") if args.len() == 1 => {
            let stats = live_agents(dir, now_ms);
            let needs_line = needs_line_from_dir(dir);
            let mut v = stats.to_json(now_ms);
            if let Some(o) = v.as_object_mut() {
                o.insert("needs_you".to_string(), json!(needs_line));
            }
            Ok(format!(
                "{}\n",
                serde_json::to_string_pretty(&v).unwrap_or_default()
            ))
        }
        Some("list") if args.len() == 1 => agents_list(dir),
        Some("list") => Err(format!(
            "agents list takes no extra words (example: buffdeck-msg ctl agents list): {}",
            args[1..].join(" ")
        )),
        Some("json") if args.len() == 1 => agents_json(dir),
        Some("json") => Err(format!(
            "agents json takes no extra words (example: buffdeck-msg ctl agents json): {}",
            args[1..].join(" ")
        )),
        Some("refresh") if args.len() == 1 => agents_refresh(dir, now_ms),
        Some("refresh") => Err(format!(
            "agents refresh takes no extra words (example: buffdeck-msg ctl agents refresh): {}",
            args[1..].join(" ")
        )),
        Some("start") => {
            if args.len() < 3 {
                Err(format!(
                    "agents start needs a lane and a job file (example: buffdeck-msg ctl agents start kilo jobs/pong.md) · startable lanes on this PC: {}",
                    crate::side_agents::STARTABLE
                ))
            } else {
                let lane = args[1].as_str();
                let job_file = args[2..].join(" ");
                crate::side_agents::start(dir, lane, &job_file, now_ms)
            }
        }
        Some("stop") => {
            if args.len() < 2 {
                Err(format!(
                    "agents stop needs a side agent name (example: buffdeck-msg ctl agents stop kilo-1) · up now: {}",
                    {
                        let runs = crate::side_agents::live_runs(dir, now_ms);
                        let up: Vec<String> = runs
                            .iter()
                            .filter(|r| r.state == "up")
                            .map(|r| r.name.clone())
                            .collect();
                        if up.is_empty() {
                            "none".to_string()
                        } else {
                            up.join(", ")
                        }
                    }
                ))
            } else if args.len() > 2 {
                Err(format!(
                    "agents stop takes one name (example: buffdeck-msg ctl agents stop kilo-1): {}",
                    args[1..].join(" ")
                ))
            } else {
                crate::side_agents::stop(dir, &args[1], now_ms)
            }
        }
        Some(other) => Err(format!(
            "unknown agents command: {} (list, json, refresh, start, stop)",
            other
        )),
    }
}

/// Read and validate `agents.json` in `dir`.
fn read_agents_state(dir: &Path) -> Result<crate::agent_view::AgentView, String> {
    let path = crate::agent_view::state_path(dir);
    let text = fs::read_to_string(&path).map_err(|_| {
        format!(
            "agents.json not found at {} · run: buffdeck-msg ctl agents refresh",
            path.display()
        )
    })?;
    let v: Value =
        serde_json::from_str(&text).map_err(|e| format!("agents.json is not valid JSON: {}", e))?;
    crate::agent_view::AgentView::from_json(&v).ok_or_else(|| {
        "agents.json is missing required fields (at, counts, agents, chart, unknown_sources)"
            .to_string()
    })
}

/// `ctl agents list`: counts line, one plain line per row, read straight from
/// `agents.json`.
pub fn agents_list(dir: &Path) -> Result<String, String> {
    let view = read_agents_state(dir)?;
    Ok(crate::agent_view::list_text(&view))
}

/// `ctl agents json`: the `agents.json` content.
pub fn agents_json(dir: &Path) -> Result<String, String> {
    let _ = read_agents_state(dir)?;
    let mut text = fs::read_to_string(crate::agent_view::state_path(dir))
        .map_err(|e| format!("cannot read agents.json: {}", e))?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}

/// `ctl agents refresh`: rebuild `agents.json` now and return only after the
/// file shows the new tick.
pub fn agents_refresh(dir: &Path, now_ms: i64) -> Result<String, String> {
    let view = crate::agent_view::scan_fresh(now_ms);
    crate::agent_view::refresh_view(dir, &view)
}

fn ctl_agents(dir: &Path, args: &[String]) -> i32 {
    let now_ms = crate::util::now_ms();
    match agents_command(dir, args, now_ms) {
        Ok(text) => {
            print!("{}", text);
            if !text.ends_with('\n') {
                println!();
            }
            0
        }
        Err(e) => {
            println!("fail: {}", e);
            1
        }
    }
}

/// Live agent stats for the ctl door: the state file the tick writes while
/// the app is running, else a fresh read from the real sources.
pub fn live_agents(dir: &Path, now_ms: i64) -> crate::agent_stats::AgentStats {
    if read_live_info(dir).is_some()
        && let Some(stats) = crate::agent_stats::read_state(dir)
    {
        return stats;
    }
    crate::agent_stats::scan(now_ms)
}

/// The `needs_you:` line from `state.md`, else the count from `needs.json`.
fn needs_line_from_dir(dir: &Path) -> String {
    if let Ok(text) = fs::read_to_string(state_path(dir))
        && let Some(line) = text.lines().find_map(|l| l.strip_prefix("needs_you:"))
    {
        let line = line.trim();
        if !line.is_empty() {
            return line.to_string();
        }
    }
    match crate::needs_you::read_needs(dir) {
        Ok(v) => match v.get("items").and_then(|i| i.as_array()) {
            Some(items) if items.is_empty() => "nothing waiting".to_string(),
            Some(items) => format!("{} waiting", items.len()),
            None => "unknown".to_string(),
        },
        Err(_) => "unknown".to_string(),
    }
}

/// Plain text of the live agent state: counts, lanes, who is working now,
/// what is stuck, done today with the chart, and the NEEDS YOU cue.
pub fn agents_text(stats: &crate::agent_stats::AgentStats, needs_line: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("agents: {}\n", stats.totals_line()));
    out.push_str(&format!("lanes: {}\n", stats.lanes_line()));
    if stats.running.is_none() {
        out.push_str("working now: unknown\n");
    } else if stats.working.is_empty() {
        out.push_str("working now: nothing running\n");
    } else {
        out.push_str(&format!("working now: {}\n", stats.working.len()));
        for w in &stats.working {
            out.push_str(&format!("- {} | {}\n", w.who, w.what));
        }
    }
    if stats.stuck.is_empty() {
        out.push_str(match stats.blocked {
            Some(_) => "stuck: nothing stuck\n",
            None => "stuck: unknown (flock ledger not seen)\n",
        });
    } else {
        out.push_str(&format!("stuck: {} stuck\n", stats.stuck.len()));
        for s in &stats.stuck {
            out.push_str(&format!("- {} | {} | {}\n", s.source, s.what, s.reason));
        }
    }
    out.push_str(&format!("done today: {}\n", stats.chart_line()));
    if stats.chart.known {
        let text = stats.chart.hours_text();
        out.push_str(&format!(
            "chart: {}\n",
            if text.is_empty() {
                "none yet today".to_string()
            } else {
                text
            }
        ));
    } else {
        out.push_str("chart: unknown\n");
    }
    out.push_str(&format!("needs you: {}\n", needs_line));
    out
}

/// Plain list of waiting items from `needs.json`, one line per item.
pub fn needs_text(v: &Value) -> String {
    let items = v
        .get("items")
        .and_then(|i| i.as_array())
        .cloned()
        .unwrap_or_default();
    if items.is_empty() {
        return "needs: nothing waiting\n".to_string();
    }
    let mut out = format!("needs: {} waiting\n", items.len());
    for it in &items {
        let id = it.get("id").and_then(|x| x.as_str()).unwrap_or("-");
        let kind = it.get("kind").and_then(|x| x.as_str()).unwrap_or("-");
        let src = it.get("source").cloned().unwrap_or(Value::Null);
        let label: Vec<&str> = ["project", "chat", "pc"]
            .iter()
            .filter_map(|k| {
                src.get(*k)
                    .and_then(|x| x.as_str())
                    .filter(|s| !s.trim().is_empty())
            })
            .collect();
        let question = it.get("question").and_then(|x| x.as_str()).unwrap_or("-");
        let options: Vec<String> = it
            .get("options")
            .and_then(|o| o.as_array())
            .map(|a| {
                a.iter()
                    .enumerate()
                    .filter_map(|(i, o)| o.as_str().map(|s| format!("{}) {}", i + 1, s)))
                    .collect()
            })
            .unwrap_or_default();
        let time = it.get("time").and_then(|x| x.as_str()).unwrap_or("-");
        out.push_str(&format!(
            "- {} | {} | {} | {} | options: {} | {}\n",
            id,
            kind,
            label.join(" · "),
            question,
            options.join(" "),
            time
        ));
    }
    out
}

/// One plain stats line from `stats.json` values; unknown stays `unknown`.
pub fn needs_stats_line(stats: &Value) -> String {
    let show = |key: &str| -> String {
        stats
            .get(key)
            .and_then(|v| v.as_u64())
            .map(|n| n.to_string())
            .unwrap_or_else(|| "unknown".to_string())
    };
    format!(
        "stats: running {} · waiting {} · done today {}\n",
        show("running"),
        show("waiting"),
        show("done_today")
    )
}

/// Change line printed after `ctl answer` succeeds.
pub fn answer_change_line(id: &str, choice: &str, waiting: Option<usize>) -> String {
    let waiting = waiting
        .map(|n| n.to_string())
        .unwrap_or_else(|| "unknown".to_string());
    format!(
        "changed: {} answered \"{}\" · {} item(s) still waiting",
        id, choice, waiting
    )
}

/// `buffdeck ctl state [--json]` prints `state.md` or the JSON snapshot;
/// `buffdeck ctl info [--json]` prints a summary or JSON; `buffdeck ctl
/// "<command>"` appends one command, waits briefly, and prints its result
/// line (plus `answer: <text>` for `ask`). Exit code 0 on `ok`, 1 on `fail`,
/// 2 on usage error.
pub fn cli(args: &[String]) -> i32 {
    let dir = loop_dir();
    match args.first().map(String::as_str) {
        None => {
            eprintln!("{}", USAGE);
            2
        }
        Some("help") | Some("-h") | Some("--help") => {
            println!("{}", USAGE);
            0
        }
        Some("state") if args.len() == 1 => match ctl_state(&dir) {
            Ok(text) => {
                print!("{}", text);
                0
            }
            Err(e) => {
                eprintln!("buffdeck ctl: {}", e);
                1
            }
        },
        Some("state") if args.len() == 2 && args[1] == "--full" => {
            if let Err(e) = ensure_files(&dir) {
                eprintln!("buffdeck ctl: {}", e);
                return 1;
            }
            match fs::read_to_string(state_path(&dir)) {
                Ok(text) => {
                    print!("{}", text);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck ctl: cannot read state.md: {}", e);
                    1
                }
            }
        }
        Some("state") if args.len() == 2 && args[1] == "--json" => {
            if let Err(e) = ensure_files(&dir) {
                eprintln!("buffdeck ctl: {}", e);
                return 1;
            }
            let v = info_for_cli(&dir);
            println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            0
        }
        Some("pc") => crate::fleet_core::commands::cli(&args[1..]),
        Some("talk") => crate::fleet_core::talk::cli(&args[1..]),
        Some("agents") => ctl_agents(&dir, &args[1..]),
        Some("needs") if args.len() == 1 || (args.len() == 2 && args[1] == "--json") => {
            let json_mode = args.len() == 2;
            match crate::needs_you::read_needs(&dir) {
                Ok(v) => {
                    if json_mode {
                        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
                    } else {
                        print!("{}", needs_text(&v));
                        print!("{}", needs_stats_line(&crate::needs_you::read_stats(&dir)));
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck ctl: {}", e);
                    1
                }
            }
        }
        Some("answer") if args.len() >= 3 => {
            let id = args[1].trim();
            let choice = args[2..].join(" ");
            let text = format!("answer {} {}", id, choice);
            match submit_checked(&dir, &text, Duration::from_millis(3000)) {
                Ok(line) => {
                    println!("{}", line);
                    if result_ok(&line) {
                        let waiting = crate::needs_you::read_needs(&dir).ok().and_then(|v| {
                            v.get("items").and_then(|i| i.as_array()).map(|a| a.len())
                        });
                        println!("{}", answer_change_line(id, choice.trim(), waiting));
                        0
                    } else {
                        1
                    }
                }
                Err(e) if e == NOT_RUNNING => {
                    println!("{}", e);
                    1
                }
                Err(e) => {
                    eprintln!("buffdeck ctl: {}", e);
                    1
                }
            }
        }
        Some("workers") => ctl_workers(&args[1..]),
        Some("get_work_queue") if args.len() == 1 => {
            match crate::workers::work_queue_text(&crate::workers::fleet_dir()) {
                Ok(text) => {
                    print!("{}", text);
                    0
                }
                Err(e) => {
                    println!("fail: {}", e);
                    1
                }
            }
        }
        Some("get_night_work_queue") if args.len() == 1 => {
            match crate::workers::night_work_queue_text(&crate::workers::fleet_dir()) {
                Ok(text) => {
                    print!("{}", text);
                    0
                }
                Err(e) => {
                    println!("fail: {}", e);
                    1
                }
            }
        }
        Some("info") => {
            if let Err(e) = ensure_files(&dir) {
                eprintln!("buffdeck ctl: {}", e);
                return 1;
            }
            let v = info_for_cli(&dir);
            if args.iter().any(|a| a == "--json") {
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            } else {
                print!("{}", info_text(&v));
            }
            0
        }
        _ => {
            let text = args.join(" ");
            if text.trim().is_empty() {
                eprintln!("{}", USAGE);
                return 2;
            }
            // Wait up to the 3 s drive timeout: a tick source scan can keep the
            // UI thread busy for a second or two, and an applied command must
            // not come back as a false timeout.
            match submit_checked(&dir, &text, Duration::from_millis(3000)) {
                Ok(line) => {
                    println!("{}", line);
                    let ok = result_ok(&line);
                    if ok
                        && let Some(id) = result_id(&line)
                        && let Some(answer) = find_answer(&dir, &id)
                    {
                        println!("answer: {}", answer);
                    }
                    if ok { 0 } else { 1 }
                }
                Err(e) if e == NOT_RUNNING => {
                    println!("{}", e);
                    1
                }
                Err(e) => {
                    eprintln!("buffdeck ctl: {}", e);
                    1
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    /// Temp work root with a `loop/` folder inside; projects sit next to it.
    fn temp_loop(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "buffdeck-buffyctl-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let dir = root.join("loop");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn add_project(loop_dir: &Path, name: &str, ticket: Option<(&str, &str)>) {
        let root = work_root(loop_dir);
        let path = root.join(name);
        fs::create_dir_all(&path).unwrap();
        if let Some((id, stage)) = ticket {
            let tickets = path.join("docs").join("tickets");
            fs::create_dir_all(&tickets).unwrap();
            fs::write(
                tickets.join(format!("{}-card.md", id)),
                format!(
                    "---\nid: {}\ntitle: Card {}\nstage: {}\n---\n",
                    id, id, stage
                ),
            )
            .unwrap();
        }
    }

    fn ok_status(s: &str) -> bool {
        s == "ok" || s.starts_with("ok:")
    }

    fn push_line(dir: &Path, id: &str, now: &str, text: &str) {
        append_line(
            &commands_path(dir),
            &format!("- {} | {} | {}", id, now, text),
        )
        .unwrap();
    }

    #[test]
    fn parse_v1_commands_and_raw_lines() {
        // Full form: id | time | command.
        let p = parse_command_line("- c-1 | 2026-12-22 20:00:00 | open alpha", 1).unwrap();
        assert_eq!(p.id, "c-1");
        assert_eq!(p.time, "2026-12-22 20:00:00");
        assert_eq!(p.command, Command::Open("alpha".into()));

        // Every v1 command is recognized.
        for (text, want) in [
            ("refresh", Command::Refresh),
            ("open beta", Command::Open("beta".into())),
            ("ask what is next?", Command::Ask("what is next?".into())),
            ("start next", Command::StartNext),
            ("stop", Command::Stop),
            (
                "note keep the loop small",
                Command::Note("keep the loop small".into()),
            ),
            (
                "park try again tomorrow",
                Command::Park("try again tomorrow".into()),
            ),
        ] {
            assert_eq!(parse_command(text), want, "text: {}", text);
        }
        // Case and spacing are forgiven; extra words on a fixed command are not.
        assert_eq!(parse_command("  STOP  "), Command::Stop);
        assert_eq!(parse_command("Start   Next"), Command::StartNext);
        assert_eq!(
            parse_command("start next please"),
            Command::Unknown("start next please".into())
        );
        // Bare raw line: stable id from the line number, no time.
        let raw = parse_command_line("refresh", 4).unwrap();
        assert_eq!(raw.id, "line-4");
        assert_eq!(raw.time, "-");
        assert_eq!(raw.command, Command::Refresh);
        // Pipes inside the text stay in the text.
        let piped = parse_command_line("c-9 | 2026-12-22 20:00:00 | note a | b", 1).unwrap();
        assert_eq!(piped.command, Command::Note("a | b".into()));
        // Unknown text is kept for the fail result and unsorted.md.
        let unknown = parse_command_line("bark at the moon", 7).unwrap();
        assert_eq!(unknown.id, "line-7");
        assert_eq!(unknown.command, Command::Unknown("bark at the moon".into()));
        // Comments and blank lines are not commands.
        assert!(parse_command_line("# header", 1).is_none());
        assert!(parse_command_line("   ", 2).is_none());
        assert_eq!(COMMANDS_V1.len(), 7);
    }

    #[test]
    fn run_commands_write_visible_effects() {
        let dir = temp_loop("run");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        add_project(&dir, "beta", None);
        ensure_files(&dir).unwrap();
        for f in ["state.md", "commands.md", "results.md", "unsorted.md"] {
            assert!(dir.join(f).is_file(), "missing {}", f);
        }

        // Empty inbox: nothing to process.
        assert!(
            process_pending(&dir, "2026-12-22 20:00:00")
                .unwrap()
                .is_empty()
        );

        // refresh: rewrites state.md with fresh facts.
        push_line(&dir, "c1", "2026-12-22 20:00:00", "refresh");
        let out = process_pending(&dir, "2026-12-22 20:01:00").unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, "c1");
        assert!(
            out[0]
                .1
                .starts_with("ok: refreshed state.md (updated: 2026-12-22 20:01:00)"),
            "{:?}",
            out
        );
        let state = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(state.contains("updated: 2026-12-22 20:01:00"), "{}", state);
        assert!(state.contains("running: no"), "{}", state);
        assert!(state.contains("current: -"), "{}", state);
        assert!(state.contains("alpha:"), "{}", state);
        assert!(state.contains("beta:"), "{}", state);
        assert!(state.contains("(1 cards)"), "{}", state);

        // open alpha: the current project shows in state.md with its board.
        push_line(&dir, "c2", "2026-12-22 20:02:00", "open alpha");
        let out = process_pending(&dir, "2026-12-22 20:02:00").unwrap();
        assert!(out[0].1.starts_with("ok: opened alpha"), "{:?}", out);
        let state = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(state.contains("current: alpha"), "{}", state);
        assert!(state.contains("project: "), "{}", state);
        assert!(
            state.contains("board: 1 cards, 0 need you, 0 done"),
            "{}",
            state
        );
        assert!(
            state.contains("next: ANSWER QUESTIONS (card 001)"),
            "{}",
            state
        );

        // start next: the loop runs and names the next card.
        push_line(&dir, "c3", "2026-12-22 20:03:00", "start next");
        let out = process_pending(&dir, "2026-12-22 20:03:00").unwrap();
        assert!(
            out[0]
                .1
                .starts_with("ok: loop running · next: ANSWER QUESTIONS (card 001)"),
            "{:?}",
            out
        );
        assert!(
            fs::read_to_string(state_path(&dir))
                .unwrap()
                .contains("running: yes")
        );

        // note, park, ask: each is visible in state.md.
        push_line(&dir, "c4", "2026-12-22 20:04:00", "note keep one loop");
        push_line(
            &dir,
            "c5",
            "2026-12-22 20:05:00",
            "park try the kanban later",
        );
        push_line(&dir, "c6", "2026-12-22 20:06:00", "ask what is next?");
        let out = process_pending(&dir, "2026-12-22 20:07:00").unwrap();
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|(_, s)| ok_status(s)), "{:?}", out);
        assert!(
            out[0]
                .1
                .starts_with("ok: note added to state.md and context.md"),
            "{:?}",
            out
        );
        assert!(
            out[1].1.starts_with("ok: parked: try the kanban later"),
            "{:?}",
            out
        );
        assert!(out[2].1.starts_with("ok: answered: "), "{:?}", out);
        let state = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(
            state.contains("2026-12-22 20:07:00 | keep one loop"),
            "{}",
            state
        );
        assert!(state.contains("try the kanban later"), "{}", state);
        assert!(
            state.contains("2026-12-22 20:07:00 | what is next?"),
            "{}",
            state
        );

        // stop: the loop stops, a second stop is still ok.
        push_line(&dir, "c7", "2026-12-22 20:08:00", "stop");
        push_line(&dir, "c8", "2026-12-22 20:08:01", "stop");
        let out = process_pending(&dir, "2026-12-22 20:08:00").unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].1, "ok: loop stopped (running: yes -> no)");
        assert_eq!(out[1].1, "ok: already stopped (nothing changed)");
        assert!(
            fs::read_to_string(state_path(&dir))
                .unwrap()
                .contains("running: no")
        );

        // Failures name the reason and leave state.md unchanged.
        let before = fs::read_to_string(state_path(&dir)).unwrap();
        push_line(&dir, "c9", "2026-12-22 20:09:00", "open missing");
        push_line(&dir, "c10", "2026-12-22 20:09:01", "ask");
        push_line(&dir, "c11", "2026-12-22 20:09:02", "park");
        push_line(&dir, "c12", "2026-12-22 20:09:03", "note   ");
        let out = process_pending(&dir, "2026-12-22 20:09:00").unwrap();
        let status = |id: &str| {
            out.iter()
                .find(|(i, _)| i == id)
                .map(|(_, s)| s.clone())
                .unwrap()
        };
        assert_eq!(status("c9"), "fail: project not found: missing");
        assert_eq!(status("c10"), "fail: ask needs text");
        assert_eq!(status("c11"), "fail: park needs text");
        assert_eq!(status("c12"), "fail: note needs text");
        assert_eq!(before, fs::read_to_string(state_path(&dir)).unwrap());
        let results = fs::read_to_string(results_path(&dir)).unwrap();
        assert!(
            results.contains("c9 | 2026-12-22 20:09:00 | fail: project not found: missing"),
            "{}",
            results
        );
        assert!(!results.contains("fail: unknown"), "{}", results);

        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn start_next_needs_an_open_project_with_cards() {
        let dir = temp_loop("start");
        add_project(&dir, "empty", None);
        add_project(&dir, "done", Some(("001", "done")));
        ensure_files(&dir).unwrap();
        push_line(&dir, "s1", "2026-12-22 20:00:00", "start next");
        let out = process_pending(&dir, "2026-12-22 20:00:00").unwrap();
        assert_eq!(out[0].1, "fail: no project open");
        push_line(&dir, "s2", "2026-12-22 20:00:01", "open empty");
        push_line(&dir, "s3", "2026-12-22 20:00:02", "start next");
        let out = process_pending(&dir, "2026-12-22 20:00:03").unwrap();
        assert_eq!(out[1].1, "fail: no cards in empty");
        push_line(&dir, "s4", "2026-12-22 20:00:04", "open done");
        push_line(&dir, "s5", "2026-12-22 20:00:05", "start next");
        let out = process_pending(&dir, "2026-12-22 20:00:06").unwrap();
        assert_eq!(out.last().unwrap().1, "fail: all cards are done");
        assert!(
            fs::read_to_string(state_path(&dir))
                .unwrap()
                .contains("running: no")
        );
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn results_are_ok_only_after_effect_and_not_repeated() {
        let dir = temp_loop("result");
        add_project(&dir, "alpha", None);
        ensure_files(&dir).unwrap();

        // Submit through the CLI path: appends id | time | command, waits, returns the result line.
        let line = submit_and_wait(&dir, "open alpha", Duration::from_millis(300)).unwrap();
        assert!(
            line.contains("| ok: opened alpha · current and project saved in state.md"),
            "{}",
            line
        );
        assert!(result_ok(&line));
        let id = line
            .trim_start_matches("- ")
            .split('|')
            .next()
            .unwrap()
            .trim()
            .to_string();
        assert!(id.starts_with("c-"), "{}", id);
        let commands = fs::read_to_string(commands_path(&dir)).unwrap();
        assert!(commands.contains(&format!("- {} | ", id)), "{}", commands);
        assert!(commands.contains("| open alpha"), "{}", commands);
        // state.md shows the effect before the result was printed.
        assert!(
            fs::read_to_string(state_path(&dir))
                .unwrap()
                .contains("current: alpha")
        );
        // find_result returns the same line.
        assert_eq!(find_result(&dir, &id).as_deref(), Some(line.as_str()));

        // A failed submit prints its fail line with a reason.
        let bad = submit_and_wait(&dir, "open nowhere", Duration::from_millis(300)).unwrap();
        assert!(
            bad.ends_with("| fail: project not found: nowhere"),
            "{}",
            bad
        );
        assert!(!result_ok(&bad));

        // Processing again never repeats a result.
        let results_before = fs::read_to_string(results_path(&dir)).unwrap();
        let again = process_pending(&dir, "2026-12-22 21:00:00").unwrap();
        assert!(again.is_empty());
        assert_eq!(
            results_before,
            fs::read_to_string(results_path(&dir)).unwrap()
        );
        // Each command has exactly one result line.
        let ids: Vec<&str> = results_before
            .lines()
            .filter(|l| l.trim_start().starts_with("- "))
            .collect();
        assert_eq!(ids.len(), 2, "{}", results_before);

        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn unknown_command_stays_put_and_gets_fail_and_unsorted() {
        let dir = temp_loop("unknown");
        ensure_files(&dir).unwrap();
        // A raw bark written straight into the inbox, with no id and no time.
        append_line(&commands_path(&dir), "make me a sandwich").unwrap();
        append_line(&commands_path(&dir), "refresh now please").unwrap();
        let before = fs::read_to_string(commands_path(&dir)).unwrap();

        let out = process_pending(&dir, "2026-12-22 20:30:00").unwrap();
        assert_eq!(out.len(), 2, "{:?}", out);
        for (_, status) in &out {
            assert_eq!(status, "fail: unknown command");
        }
        // The lines stay in commands.md, unchanged.
        assert_eq!(before, fs::read_to_string(commands_path(&dir)).unwrap());
        // results.md has one fail line per raw line, with the line-number id.
        let results = fs::read_to_string(results_path(&dir)).unwrap();
        assert!(
            results.contains("line-2 | 2026-12-22 20:30:00 | fail: unknown command"),
            "{}",
            results
        );
        assert!(
            results.contains("line-3 | 2026-12-22 20:30:00 | fail: unknown command"),
            "{}",
            results
        );
        // unsorted.md keeps the raw barks.
        let unsorted = fs::read_to_string(unsorted_path(&dir)).unwrap();
        assert!(
            unsorted.contains("- 2026-12-22 20:30:00 | make me a sandwich"),
            "{}",
            unsorted
        );
        assert!(
            unsorted.contains("- 2026-12-22 20:30:00 | refresh now please"),
            "{}",
            unsorted
        );
        // Never silent, never repeated.
        assert!(
            process_pending(&dir, "2026-12-22 20:31:00")
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            fs::read_to_string(results_path(&dir))
                .unwrap()
                .matches("fail: unknown command")
                .count(),
            2
        );

        // Unknown through the submit path also fails visibly.
        let line = submit_and_wait(&dir, "dance", Duration::from_millis(300)).unwrap();
        assert!(line.ends_with("| fail: unknown command"), "{}", line);
        assert!(!result_ok(&line));
        assert!(
            fs::read_to_string(unsorted_path(&dir))
                .unwrap()
                .contains("dance")
        );
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn state_rewrite_keeps_loop_fields_and_refreshes_facts() {
        let dir = temp_loop("rewrite");
        add_project(&dir, "alpha", Some(("001", "spec")));
        add_project(&dir, "beta", None);
        ensure_files(&dir).unwrap();

        push_line(&dir, "r1", "2026-12-22 20:00:00", "open alpha");
        push_line(
            &dir,
            "r2",
            "2026-12-22 20:00:01",
            "park later: review the loop",
        );
        push_line(&dir, "r3", "2026-12-22 20:00:02", "note first note");
        push_line(&dir, "r4", "2026-12-22 20:00:03", "ask is this visible?");
        push_line(&dir, "r5", "2026-12-22 20:00:04", "start next");
        assert!(
            process_pending(&dir, "2026-12-22 20:00:05")
                .unwrap()
                .iter()
                .all(|(_, s)| ok_status(s))
        );
        let first = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(first.contains("updated: 2026-12-22 20:00:05"), "{}", first);
        assert!(first.contains("current: alpha"), "{}", first);
        assert!(first.contains("next: APPROVE SPEC (card 001)"), "{}", first);

        // Facts change on disk: a new project appears, alpha moves to building.
        add_project(&dir, "gamma", Some(("002", "building")));
        let tickets = work_root(&dir).join("alpha").join("docs").join("tickets");
        fs::write(
            tickets.join("001-card.md"),
            "---\nid: 001\ntitle: Card 001\nstage: building\n---\n",
        )
        .unwrap();

        // Rewrite through refresh.
        push_line(&dir, "r6", "2026-12-22 21:00:00", "refresh");
        let out = process_pending(&dir, "2026-12-22 21:00:01").unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, "r6");
        assert!(out[0].1.starts_with("ok: refreshed state.md"), "{:?}", out);
        let second = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(
            second.contains("updated: 2026-12-22 21:00:01"),
            "{}",
            second
        );
        assert!(
            !second.contains("updated: 2026-12-22 20:00:05"),
            "{}",
            second
        );
        assert!(second.contains("current: alpha"), "{}", second);
        assert!(second.contains("running: yes"), "{}", second);
        assert!(second.contains("gamma:"), "{}", second);
        assert!(
            second.contains("board: 1 cards, 0 need you, 0 done"),
            "{}",
            second
        );
        assert!(
            second.contains("next: WATCH BUILDING (card 001)"),
            "{}",
            second
        );
        // Loop fields survive the rewrite once, in order.
        assert_eq!(
            second.matches("later: review the loop").count(),
            1,
            "{}",
            second
        );
        assert_eq!(
            second.matches("2026-12-22 20:00:05 | first note").count(),
            1,
            "{}",
            second
        );
        assert_eq!(
            second
                .matches("2026-12-22 20:00:05 | is this visible?")
                .count(),
            1,
            "{}",
            second
        );
        assert!(
            second.contains("park:\n  - later: review the loop\n"),
            "{}",
            second
        );
        assert!(
            second.contains("notes:\n  - 2026-12-22 20:00:05 | first note\n"),
            "{}",
            second
        );
        assert!(
            second.contains("asks:\n  - 2026-12-22 20:00:05 | is this visible?\n"),
            "{}",
            second
        );

        // Parsing state.md gives the same loop fields back.
        let st = parse_state(&second);
        assert!(st.running);
        assert_eq!(st.current.as_deref(), Some("alpha"));
        assert_eq!(st.park, vec!["later: review the loop".to_string()]);
        assert_eq!(
            st.notes,
            vec!["2026-12-22 20:00:05 | first note".to_string()]
        );
        assert_eq!(
            st.asks,
            vec!["2026-12-22 20:00:05 | is this visible?".to_string()]
        );
        assert_eq!(st.project, Some(work_root(&dir).join("alpha")));

        // Rewriting again with no new loop fields keeps one copy of each.
        let mut st2 = st.clone();
        st2.running = false;
        write_state(&dir, &st2, "2026-12-22 22:00:00").unwrap();
        let third = fs::read_to_string(state_path(&dir)).unwrap();
        assert_eq!(third.matches("later: review the loop").count(), 1);
        assert!(third.contains("updated: 2026-12-22 22:00:00"), "{}", third);
        assert!(third.contains("running: no"), "{}", third);

        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn v2_commands_parse_and_offline_limits() {
        assert_eq!(
            parse_command("start a todo app"),
            Command::StartProject("a todo app".into())
        );
        assert_eq!(parse_command("home"), Command::Show("home".into()));
        assert_eq!(parse_command("old ui"), Command::Show("old".into()));
        assert_eq!(parse_command("one layout"), Command::Show("one".into()));
        assert_eq!(parse_command("show team"), Command::Show("team".into()));
        assert_eq!(parse_command("select 002"), Command::Select("002".into()));
        assert_eq!(parse_command("card 001"), Command::Select("001".into()));
        assert_eq!(parse_command("show moon"), Command::Show("moon".into()));
        assert_eq!(parse_command("state"), Command::State);
        assert_eq!(parse_command("open team"), Command::Show("team".into()));
        assert_eq!(parse_command("open needs"), Command::Show("needs".into()));
        assert_eq!(parse_command("open jobs"), Command::Show("jobs".into()));
        assert_eq!(parse_command("open alpha"), Command::Open("alpha".into()));
        assert_eq!(
            parse_command("queue fix the login bug"),
            Command::Queue("fix the login bug".into())
        );
        assert_eq!(COMMANDS_V2.len(), 22);
        assert!(COMMANDS_V2.contains(&"needs"));
        assert!(COMMANDS_V2.contains(&"answer <id> <choice>"));
        assert!(COMMANDS_V2.contains(&"state"));
        assert!(COMMANDS_V2.contains(&"open team"));
        assert!(COMMANDS_V2.contains(&"open needs"));
        assert!(COMMANDS_V2.contains(&"open jobs"));

        let dir = temp_loop("v2");
        ensure_files(&dir).unwrap();
        push_line(&dir, "v1", "2026-12-22 20:00:00", "home");
        push_line(&dir, "v2", "2026-12-22 20:00:01", "select 001");
        push_line(&dir, "v3", "2026-12-22 20:00:02", "show moon");
        push_line(&dir, "v4", "2026-12-22 20:00:02", "show workers");
        let out = process_pending(&dir, "2026-12-22 20:00:03").unwrap();
        let status = |id: &str| {
            out.iter()
                .find(|(i, _)| i == id)
                .map(|(_, s)| s.clone())
                .unwrap()
        };
        assert_eq!(status("v1"), "fail: home needs BuffDeck running");
        assert_eq!(status("v2"), "fail: select needs BuffDeck running");
        assert_eq!(
            status("v3"),
            "fail: unknown screen: moon (home, board, team, agents, workers, jobs, settings, needs, old, one)"
        );
        assert_eq!(
            parse_command("show workers"),
            Command::Show("workers".into())
        );
        assert_eq!(status("v4"), "fail: workers needs BuffDeck running");
        assert!(USAGE.contains("workers list"));
        assert!(USAGE.contains("workers send <slot> <job text|job file>"));
        assert!(USAGE.contains("get_night_work_queue"));
        assert!(USAGE.contains("agents [--json]"));
        assert!(USAGE.contains("agents list"));
        assert!(USAGE.contains("agents json"));
        assert!(USAGE.contains("agents refresh"));
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn ctl_state_read_shows_agents_from_the_state_file() {
        use crate::agent_stats::{AgentLane, AgentStats, StuckItem, TodayChart, WorkItem};
        let dir = temp_loop("agentsstate");
        ensure_files(&dir).unwrap();
        let now_ms = crate::util::now_ms();
        let mut hours = [0u32; crate::agent_stats::CHART_HOURS];
        hours[9] = 1;
        let stats = AgentStats {
            lanes: vec![AgentLane {
                id: "lanes",
                name: "Freecode lanes",
                state: "running",
                running: Some(7),
                waiting: Some(0),
                blocked: Some(0),
                done_today: Some(1),
                last_activity_ms: Some(now_ms - 1_000),
                work: vec!["Fix login".into()],
                detail: "from 7 lane state file(s)".into(),
            }],
            running: Some(7),
            waiting: Some(0),
            blocked: Some(0),
            done_today: Some(1),
            done_unknown: vec!["Local CLIs"],
            working: vec![WorkItem {
                who: "Freecode lanes · j-21".into(),
                what: "Fix login".into(),
            }],
            stuck: vec![StuckItem {
                source: "Flock · asus".into(),
                what: "B2".into(),
                reason: "needs Nick: walk".into(),
            }],
            chart: TodayChart {
                hours,
                total: 1,
                known: true,
                unknown: vec!["Local CLIs"],
            },
            notes: Vec::new(),
        };
        // The state file the tick writes, plus state.md with the needs line.
        crate::agent_stats::write_state(&dir, &stats, now_ms).unwrap();
        let facts = Facts {
            needs_you: Some("2 waiting: chat-m-1, job-t-1".into()),
            ..Default::default()
        };
        write_state_facts(&dir, &LoopState::default(), "2026-12-25 10:00:00", &facts).unwrap();
        // info.json names this live process, so the door reads the state file.
        fs::write(
            info_path(&dir),
            serde_json::to_string(&json!({"app": "running", "pid": std::process::id()})).unwrap(),
        )
        .unwrap();
        let live = live_agents(&dir, now_ms);
        assert_eq!(live, stats, "the ctl read uses the state file, not a scan");
        let text = agents_text(&live, &needs_line_from_dir(&dir));
        assert!(
            text.contains(
                "agents: 7 running · 0 waiting · 0 blocked · 1 done today (unknown: Local CLIs)"
            ),
            "{}",
            text
        );
        assert!(
            text.contains("lanes: Freecode lanes: 7 running · 0 waiting · 1 done today"),
            "{}",
            text
        );
        assert!(text.contains("working now: 1"), "{}", text);
        assert!(
            text.contains("- Freecode lanes · j-21 | Fix login"),
            "{}",
            text
        );
        assert!(text.contains("stuck: 1 stuck"), "{}", text);
        assert!(
            text.contains("- Flock · asus | B2 | needs Nick: walk"),
            "{}",
            text
        );
        assert!(
            text.contains("done today: 1 done today · 09:00 1 (unknown: Local CLIs)"),
            "{}",
            text
        );
        assert!(text.contains("chart: 09:00 1"), "{}", text);
        assert!(
            text.contains("needs you: 2 waiting: chat-m-1, job-t-1"),
            "{}",
            text
        );
        // The JSON state read carries the same numbers and the cue.
        let mut v = live.to_json(now_ms);
        v.as_object_mut()
            .unwrap()
            .insert("needs_you".to_string(), json!(needs_line_from_dir(&dir)));
        assert_eq!(v["running"], 7);
        assert_eq!(v["chart"]["hours"][9], 1);
        assert_eq!(v["stuck"][0]["what"], "B2");
        assert_eq!(v["needs_you"], "2 waiting: chat-m-1, job-t-1");
        // A closed app (no live info.json) is never served the old file.
        fs::write(info_path(&dir), "{}").unwrap();
        let fresh = live_agents(&dir, now_ms);
        assert_eq!(fresh, crate::agent_stats::scan(now_ms));
        // Unknown sources read as unknown in the text, never as zero.
        let empty = agents_text(
            &crate::agent_stats::AgentStats::default(),
            "nothing waiting",
        );
        assert!(empty.contains("running unknown"), "{}", empty);
        assert!(empty.contains("working now: unknown"), "{}", empty);
        assert!(empty.contains("stuck: unknown"), "{}", empty);
        assert!(empty.contains("chart: unknown"), "{}", empty);
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn offline_note_ask_answer_and_info_snapshot() {
        let dir = temp_loop("v2info");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        ensure_files(&dir).unwrap();
        push_line(&dir, "n1", "2026-12-22 20:00:00", "open alpha");
        push_line(
            &dir,
            "n2",
            "2026-12-22 20:00:01",
            "note keep the loop small",
        );
        push_line(&dir, "n3", "2026-12-22 20:00:02", "ask what is next?");
        let out = process_pending(&dir, "2026-12-22 20:00:03").unwrap();
        assert!(out.iter().all(|(_, s)| ok_status(s)), "{:?}", out);
        let context = fs::read_to_string(work_root(&dir).join("alpha").join("context.md")).unwrap();
        assert!(context.contains("keep the loop small"), "{}", context);
        let answer = find_answer(&dir, "n3").expect("answer saved");
        assert!(answer.contains("ANSWER QUESTIONS (card 001)"), "{}", answer);
        let st = parse_state(&fs::read_to_string(state_path(&dir)).unwrap());
        let alpha = work_root(&dir).join("alpha");
        for q in [
            "status",
            "digest",
            "board",
            "projects",
            "next",
            "explain grilling",
            "help",
        ] {
            let a = answer_question(&dir, q, Some(&alpha), &st, "");
            assert!(!a.is_empty(), "empty answer for {}", q);
        }
        assert!(answer_question(&dir, "board", Some(&alpha), &st, "").contains("GRILLING 1"));
        assert!(
            answer_question(&dir, "projects", Some(&alpha), &st, "").contains("alpha (1 cards)")
        );
        assert!(
            answer_question(&dir, "status", Some(&alpha), &st, "crew ready").contains("crew ready")
        );

        let view = ViewInfo {
            app: false,
            pid: 0,
            layout: "old".into(),
            screen: "workbench".into(),
            selected: None,
            manager_model: "auto".into(),
            assistant_model: "auto".into(),
            engines: vec![EngineInfo {
                id: "freecode".into(),
                label: "freecode".into(),
                state: "ready".into(),
                action: "fc".into(),
                detail: "ok".into(),
            }],
            activity: vec![ActivityRow {
                time: "10:00:00".into(),
                project: "alpha".into(),
                chat: "Buffy".into(),
                what: "chat opened".into(),
                detail: "".into(),
            }],
            known: vec![KnownDir {
                root: alpha.display().to_string(),
                last_used: 1,
                archived: false,
            }],
            pins: vec![alpha.display().to_string()],
            freecode: vec![FreecodeRowInfo {
                id: "s-1".into(),
                title: "Worker one".into(),
                project: "alpha".into(),
                state: "running".into(),
                detail: "working".into(),
                pr_url: String::new(),
                queued_waiting: 1,
                queued_running: 0,
            }],
        };
        let info = info_json(&dir, &st, "2026-12-22 20:00:04", &view);
        assert_eq!(info["app"], "closed");
        assert_eq!(info["layout"], "old");
        assert_eq!(info["screen"], "workbench");
        assert_eq!(info["board"]["tickets"], 1);
        assert_eq!(info["next"]["label"], "ANSWER QUESTIONS");
        assert_eq!(info["next"]["ticket"], "001");
        assert_eq!(info["tickets"][0]["id"], "001");
        assert_eq!(info["projects"][0]["name"], "alpha");
        assert_eq!(info["projects"][0]["pinned"], true);
        assert_eq!(info["team"]["engines"][0]["state"], "ready");
        assert_eq!(info["activity"][0]["what"], "chat opened");
        assert_eq!(info["freecode"]["rows"][0]["state"], "running");
        assert_eq!(info["freecode"]["slots"]["in_use"], 1);
        assert!(!info["commands"].as_array().unwrap().is_empty());
        let text = info_text(&info);
        assert!(text.contains("app: closed"), "{}", text);
        assert!(text.contains("alpha (1 cards, open, pinned)"), "{}", text);
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn queue_adds_an_inbox_card_only_after_state_shows_it() {
        let dir = temp_loop("queue");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        ensure_files(&dir).unwrap();
        // No open project: clear error, no card.
        let line = submit_and_wait(&dir, "queue orphan item", Duration::from_millis(300)).unwrap();
        assert!(line.ends_with("| fail: no project open"), "{}", line);
        // Empty item: clear error.
        let line = submit_and_wait(&dir, "queue", Duration::from_millis(300)).unwrap();
        assert!(line.ends_with("| fail: queue needs an item"), "{}", line);
        // Open alpha, then queue one item.
        let open = submit_and_wait(&dir, "open alpha", Duration::from_millis(300)).unwrap();
        assert!(result_ok(&open), "{}", open);
        let line =
            submit_and_wait(&dir, "queue fix the login bug", Duration::from_millis(300)).unwrap();
        assert!(
            line.contains("| ok: queued card #002 in INBOX (2 cards on board)"),
            "{}",
            line
        );
        let state = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(state.contains("board: 2 cards"), "{}", state);
        let tickets = crate::folder::read_tickets(&work_root(&dir).join("alpha"));
        let added = tickets
            .iter()
            .find(|t| t.id == "002")
            .expect("card 002 queued");
        assert_eq!(added.title, "fix the login bug");
        assert_eq!(added.stage, crate::board::TicketStage::Inbox);
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn loop_lock_keeps_one_processor_and_releases() {
        let dir = temp_loop("lock");
        ensure_files(&dir).unwrap();
        let held = lock_loop(&dir).expect("first lock");
        assert!(lock_loop(&dir).is_none());
        drop(held);
        let again = lock_loop(&dir).expect("lock after drop");
        drop(again);
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn ctl_needs_and_answer_parse_with_show_needs() {
        assert_eq!(parse_command("needs"), Command::Needs);
        assert_eq!(parse_command("NEEDS"), Command::Needs);
        assert_eq!(parse_command("show needs"), Command::Show("needs".into()));
        assert_eq!(
            parse_command("answer chat-m-1 Done"),
            Command::Answer {
                id: "chat-m-1".into(),
                choice: "Done".into()
            }
        );
        assert_eq!(
            parse_command("answer approval-r-1 Approve"),
            Command::Answer {
                id: "approval-r-1".into(),
                choice: "Approve".into()
            }
        );
        assert_eq!(
            parse_command("answer job-t-1 Remove"),
            Command::Answer {
                id: "job-t-1".into(),
                choice: "Remove".into()
            }
        );
        assert_eq!(Command::Needs.name(), "needs");
        assert_eq!(
            Command::Answer {
                id: "x".into(),
                choice: "y".into()
            }
            .name(),
            "answer"
        );
    }

    #[test]
    fn ctl_needs_lists_waiting_items_or_says_nothing_waiting() {
        let empty = serde_json::json!({"items": []});
        assert_eq!(needs_text(&empty), "needs: nothing waiting\n");
        let v = serde_json::json!({
            "items": [{
                "id": "chat-m-1",
                "kind": "chat",
                "source": {"project": "demo-app", "chat": "Check in", "pc": "ASUS"},
                "question": "buffy-1 asks: Can you read the shared folder?",
                "options": ["On it", "Done"],
                "time": "2026-12-24 02:00:00"
            }]
        });
        let text = needs_text(&v);
        assert!(text.starts_with("needs: 1 waiting\n"), "{}", text);
        assert!(
            text.contains("chat-m-1 | chat | demo-app · Check in · ASUS"),
            "{}",
            text
        );
        assert!(text.contains("options: 1) On it 2) Done"), "{}", text);
        assert!(text.contains("2026-12-24 02:00:00"), "{}", text);
        let stats = serde_json::json!({"running": 2, "waiting": 1, "done_today": null});
        let line = needs_stats_line(&stats);
        assert_eq!(line, "stats: running 2 · waiting 1 · done today unknown\n");
        assert!(needs_stats_line(&serde_json::json!({})).contains("running unknown"));
    }

    #[test]
    fn ctl_answer_change_line_names_item_choice_and_waiting_count() {
        assert_eq!(
            answer_change_line("chat-m-1", "Done", Some(0)),
            "changed: chat-m-1 answered \"Done\" · 0 item(s) still waiting"
        );
        assert!(
            answer_change_line("job-t-1", "Retry", Some(2)).contains("2 item(s) still waiting")
        );
        assert!(answer_change_line("x", "On it", None).contains("unknown"));
    }

    #[test]
    fn ctl_answer_offline_is_refused_with_a_plain_reason() {
        let dir = temp_loop("answer-closed");
        let line =
            submit_and_wait(&dir, "answer chat-m-1 Done", Duration::from_millis(300)).unwrap();
        assert!(
            line.ends_with("| fail: answer needs BuffDeck running"),
            "{}",
            line
        );
        assert!(!result_ok(&line));
        // A bad id while closed is still a plain refusal, not ok.
        let bad = submit_and_wait(&dir, "answer nope On it", Duration::from_millis(300)).unwrap();
        assert!(
            bad.contains("fail: answer needs BuffDeck running"),
            "{}",
            bad
        );
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn result_ok_accepts_plain_change_text_and_live_timing() {
        assert!(result_ok("- c1 | 2026-12-22 20:00:00 | ok"));
        assert!(result_ok(
            "- c2 | 2026-12-22 20:00:00 | ok: view changed HOME -> BOARD"
        ));
        assert!(result_ok(
            "- c3 | 2026-12-22 20:00:00 | ok: opened alpha · took 14 ms (live)"
        ));
        assert!(!result_ok(
            "- c4 | 2026-12-22 20:00:00 | fail: no project open"
        ));
        assert!(!result_ok("garbage"));
    }

    #[test]
    fn offline_park_twice_says_already_and_keeps_one_copy() {
        let dir = temp_loop("park");
        ensure_files(&dir).unwrap();
        push_line(&dir, "p1", "2026-12-22 20:00:00", "park try later");
        push_line(&dir, "p2", "2026-12-22 20:00:01", "park try later");
        let out = process_pending(&dir, "2026-12-22 20:00:02").unwrap();
        assert_eq!(out[0].1, "ok: parked: try later");
        assert_eq!(out[1].1, "ok: already parked: try later (nothing changed)");
        let state = fs::read_to_string(state_path(&dir)).unwrap();
        assert_eq!(state.matches("try later").count(), 1, "{}", state);
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn offline_submit_returns_at_once_even_with_a_long_wait() {
        let dir = temp_loop("nowait");
        ensure_files(&dir).unwrap();
        let started = Instant::now();
        // A 15 s wait argument must not turn into a 15 s loop when the app is closed.
        let line = submit_and_wait(&dir, "stop", Duration::from_secs(15)).unwrap();
        let took = started.elapsed();
        assert!(result_ok(&line), "{}", line);
        assert!(
            line.contains("| ok: already stopped (nothing changed)"),
            "{}",
            line
        );
        assert!(took < Duration::from_secs(1), "took {:?}", took);
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn state_md_carries_running_now_and_needs_you_and_never_leaves_a_temp() {
        let dir = temp_loop("facts");
        ensure_files(&dir).unwrap();
        let facts = Facts {
            layout: Some("one".into()),
            screen: Some("board".into()),
            selected: None,
            running_now: Some("4 running · 1 waiting · 9 blocked · 5 done today".into()),
            working_now: Some("Freecode lanes · j-21: Fix login".into()),
            stuck: Some("1 stuck: Flock · asus B2: needs Nick".into()),
            done_chart: Some("5 done today · 09:00 3 · 14:00 2".into()),
            agents: Some("2 working · 1 waiting · 0 blocked · 5 done today".into()),
            unknown_sources: Some("workers/, answers/".into()),
            needs_you: Some("2 waiting: chat-m-1, job-t-1".into()),
            next: Some("WATCH BUILDING (card 001)".into()),
        };
        write_state_facts(&dir, &LoopState::default(), "2026-12-24 10:00:00", &facts).unwrap();
        let text = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(text.contains("updated: 2026-12-24 10:00:00"), "{}", text);
        assert!(text.contains("layout: one"), "{}", text);
        assert!(text.contains("screen: board"), "{}", text);
        assert!(
            text.contains("running_now: 4 running · 1 waiting · 9 blocked · 5 done today"),
            "{}",
            text
        );
        assert!(
            text.contains("working_now: Freecode lanes · j-21: Fix login"),
            "{}",
            text
        );
        assert!(
            text.contains("stuck: 1 stuck: Flock · asus B2: needs Nick"),
            "{}",
            text
        );
        assert!(
            text.contains("done_chart: 5 done today · 09:00 3 · 14:00 2"),
            "{}",
            text
        );
        assert!(
            text.contains("needs_you: 2 waiting: chat-m-1, job-t-1"),
            "{}",
            text
        );
        assert!(text.contains("next: WATCH BUILDING (card 001)"), "{}", text);
        assert!(!dir.join("state.md.tmp").exists());
        // Loop fields still parse the same way.
        let st = parse_state(&text);
        assert!(!st.running);
        assert!(st.notes.is_empty());
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    /// Tiny HTTP client for the fake live door in tests.
    fn read_http_request_test(stream: &mut std::net::TcpStream) -> String {
        use std::io::Read;
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let n = stream.read(&mut chunk).unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&buf).to_string();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let want = head
                    .lines()
                    .find_map(|l| l.strip_prefix("Content-Length: "))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                if body.len() >= want {
                    return text.to_string();
                }
            }
        }
        String::from_utf8_lossy(&buf).to_string()
    }

    #[test]
    fn submit_through_the_live_door_returns_the_app_reply_fast() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!(
            "buffdeck-buffyctl-live-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let home = root.join("home");
        let dir = root.join("loop");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&dir).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let prev_home = std::env::var_os("BUFFDECK_HOME");
        let prev_loop = std::env::var_os("BUFFDECK_LOOP_DIR");
        // SAFETY: serialized by TEST_ENV_LOCK and restored below.
        unsafe {
            std::env::set_var("BUFFDECK_HOME", &home);
            std::env::set_var("BUFFDECK_LOOP_DIR", &dir);
        }
        fs::write(
            crate::control::ctl_env_path(),
            format!(
                "BUFFDECK_CTL_PORT={}\nBUFFDECK_CTL_TOKEN=test-token\n",
                port
            ),
        )
        .unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_http_request_test(&mut stream);
            assert!(req.starts_with("POST /ctl/buffy-command "), "{}", req);
            assert!(req.contains("X-BuffDeck-Token: test-token"), "{}", req);
            assert!(req.contains("{\"command\":\"board\"}"), "{}", req);
            std::thread::sleep(Duration::from_millis(20));
            let body = serde_json::json!({
                "ok": true,
                "result": "- c-77 | 2026-12-24 10:00:00 | ok: view changed HOME -> BOARD",
                "answer": null,
                "ms": 21,
                "live": true
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
            let _ = stream.flush();
            let _ = stream.shutdown(std::net::Shutdown::Write);
            // Keep the socket alive briefly so the client can read the reply.
            let mut sink = [0u8; 16];
            let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
            let _ = stream.read(&mut sink);
        });
        let started = Instant::now();
        let line = submit_and_wait(&dir, "board", Duration::from_millis(900)).unwrap();
        let took = started.elapsed();
        assert!(
            line.starts_with("- c-77 | 2026-12-24 10:00:00 | ok: view changed HOME -> BOARD"),
            "{}",
            line
        );
        assert!(line.ends_with("· took 21 ms (live)"), "{}", line);
        assert!(result_ok(&line));
        assert!(took < Duration::from_secs(1), "took {:?}", took);
        server.join().unwrap();
        // The live door path did not append a command line to the loop folder.
        let commands = fs::read_to_string(commands_path(&dir)).unwrap_or_default();
        assert!(!commands.contains("board"), "{}", commands);
        // SAFETY: serialized by TEST_ENV_LOCK.
        unsafe {
            match prev_home {
                Some(v) => std::env::set_var("BUFFDECK_HOME", v),
                None => std::env::remove_var("BUFFDECK_HOME"),
            }
            match prev_loop {
                Some(v) => std::env::set_var("BUFFDECK_LOOP_DIR", v),
                None => std::env::remove_var("BUFFDECK_LOOP_DIR"),
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn live_door_error_reply_is_a_plain_failure_without_offline_fallback() {
        use std::io::Write;
        use std::net::TcpListener;
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!(
            "buffdeck-buffyctl-liveerr-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let home = root.join("home");
        let dir = root.join("loop");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&dir).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let prev_home = std::env::var_os("BUFFDECK_HOME");
        let prev_loop = std::env::var_os("BUFFDECK_LOOP_DIR");
        // SAFETY: serialized by TEST_ENV_LOCK and restored below.
        unsafe {
            std::env::set_var("BUFFDECK_HOME", &home);
            std::env::set_var("BUFFDECK_LOOP_DIR", &dir);
        }
        fs::write(
            crate::control::ctl_env_path(),
            format!(
                "BUFFDECK_CTL_PORT={}\nBUFFDECK_CTL_TOKEN=test-token\n",
                port
            ),
        )
        .unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_http_request_test(&mut stream);
            let body = serde_json::json!({
                "ok": false,
                "error": "BuffDeck did not answer in 900 ms"
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });
        let result = submit_and_wait(&dir, "board", Duration::from_millis(900));
        server.join().unwrap();
        let err = result.unwrap_err();
        assert!(err.contains("did not answer in 900 ms"), "{}", err);
        // No offline fallback: "board" needs the app, so nothing was recorded.
        let commands = fs::read_to_string(commands_path(&dir)).unwrap_or_default();
        assert!(!commands.contains("board"), "{}", commands);
        // SAFETY: serialized by TEST_ENV_LOCK.
        unsafe {
            match prev_home {
                Some(v) => std::env::set_var("BUFFDECK_HOME", v),
                None => std::env::remove_var("BUFFDECK_HOME"),
            }
            match prev_loop {
                Some(v) => std::env::set_var("BUFFDECK_LOOP_DIR", v),
                None => std::env::remove_var("BUFFDECK_LOOP_DIR"),
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    // -----------------------------------------------------------------------
    // P4: the agent view drive surface (ctl agents, ctl help, round trip)
    // -----------------------------------------------------------------------

    #[test]
    fn ctl_help_lists_every_command_with_example_and_answer() {
        let lines: Vec<&str> = USAGE.lines().collect();
        let find = |prefix: &str| -> String {
            let needle = format!("{} ·", prefix);
            lines
                .iter()
                .find(|l| l.trim_start().starts_with(&needle))
                .unwrap_or_else(|| panic!("help has no line for {}: {}", prefix, USAGE))
                .to_string()
        };
        let mut checked = 0;
        for cmd in [
            "help | -h | --help",
            "state",
            "state --json",
            "info [--json]",
            "agents list",
            "agents json",
            "agents refresh",
            "agents [--json]",
            "show agents",
            "needs",
            "answer <id> <choice>",
            "workers list",
            "workers send <slot> <job text|job file>",
            "get_work_queue",
            "get_night_work_queue",
            "show <screen>",
            "refresh",
            "open <project>",
            "start <idea>",
            "queue <item>",
            "start next",
            "stop",
            "select <card>",
            "ask <text>",
            "note <text>",
            "park <text>",
        ] {
            let line = find(cmd);
            assert!(line.contains("example:"), "{} lacks example: {}", cmd, line);
            assert!(line.contains("answer:"), "{} lacks answer: {}", cmd, line);
            checked += 1;
        }
        let screens = lines
            .iter()
            .find(|l| l.contains("home | board | team"))
            .expect("help lists the screen shortcuts");
        assert!(screens.contains("example:") && screens.contains("answer:"));
        checked += 1;
        // Every loop command (v1 + v2) is named in the help.
        for cmd in COMMANDS_V1.iter().chain(COMMANDS_V2.iter()) {
            assert!(USAGE.contains(cmd), "help does not name {}", cmd);
        }
        assert_eq!(checked, 27);
        assert!(USAGE.contains("Guide: docs/AGENT-DRIVE.md"));
        assert!(USAGE.contains("fail: <reason>"));
    }

    #[test]
    fn ctl_agents_reads_refresh_and_fails_loud() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!(
            "buffdeck-buffyctl-p4agents-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let dir = root.join("loop");
        let empty_flock = root.join("flock");
        let empty_fleet = root.join("fleet");
        let home = root.join("home");
        let desk = root.join("desk");
        let cli = root.join("cli");
        for p in [&dir, &empty_flock, &empty_fleet, &home, &desk, &cli] {
            fs::create_dir_all(p).unwrap();
        }
        let keys = [
            "BUFFDECK_HOME",
            "BUFFDECK_LOOP_DIR",
            "BUFFDECK_FLOCK_DIR",
            "BUFFDECK_FLEET_DIR",
            "BUFFDECK_DESKTOP_HOME",
            "BUFFDECK_CLI_HOME",
        ];
        let prev: Vec<Option<std::ffi::OsString>> = keys.iter().map(std::env::var_os).collect();
        // SAFETY: serialized by TEST_ENV_LOCK and restored below.
        unsafe {
            std::env::set_var("BUFFDECK_HOME", &home);
            std::env::set_var("BUFFDECK_LOOP_DIR", &dir);
            std::env::set_var("BUFFDECK_FLOCK_DIR", &empty_flock);
            std::env::set_var("BUFFDECK_FLEET_DIR", &empty_fleet);
            std::env::set_var("BUFFDECK_DESKTOP_HOME", &desk);
            std::env::set_var("BUFFDECK_CLI_HOME", &cli);
        }
        let now_ms = crate::util::now_ms();
        let list = vec!["list".to_string()];
        let json_arg = vec!["json".to_string()];
        let refresh = vec!["refresh".to_string()];

        // Closed, no agents.json yet: fail loud with the fix.
        let err = agents_command(&dir, &list, now_ms).unwrap_err();
        assert!(err.contains("agents.json not found at"), "{}", err);
        assert!(err.contains("buffdeck-msg ctl agents refresh"), "{}", err);
        assert!(agents_command(&dir, &json_arg, now_ms).is_err());

        // refresh builds agents.json from the real sources and returns only
        // after the file shows the new tick.
        let out = agents_command(&dir, &refresh, now_ms).unwrap();
        assert!(out.starts_with("ok: agents.json created"), "{}", out);
        assert!(out.contains(" agents · "), "{}", out);
        let raw = fs::read_to_string(dir.join("agents.json")).unwrap();
        let v: Value = serde_json::from_str(&raw).unwrap();
        assert!(out.contains(v["at"].as_str().unwrap()), "{}", out);
        for key in ["at", "counts", "agents", "chart", "unknown_sources"] {
            assert!(v.get(key).is_some(), "agents.json lacks {}: {}", key, raw);
        }
        let unknown = v["unknown_sources"].as_array().unwrap();
        for name in [
            "freebuff chats",
            "freecode lanes",
            "services/state.md",
            "workers/",
            "jobs/ledger.md",
            "answers/",
            "notices.md",
            "pcs/",
            "leader",
        ] {
            assert!(
                unknown.iter().any(|u| u == name),
                "missing source {} not named: {:?}",
                name,
                unknown
            );
        }
        assert_eq!(v["chart"].as_array().unwrap().len(), 24);
        // A missing source reads unknown, never zero.
        let rows = v["agents"].as_array().unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().any(|r| r["state"] == "unknown"), "{}", raw);

        // list reads straight from agents.json: counts line, one line per row,
        // then the unknown sources line.
        let parsed = crate::agent_view::AgentView::from_json(&v).unwrap();
        let listed = agents_command(&dir, &list, now_ms).unwrap();
        let mut it = listed.lines();
        assert_eq!(it.next().unwrap(), parsed.counts_line());
        let row_lines: Vec<&str> = listed.lines().filter(|l| l.starts_with("- ")).collect();
        assert_eq!(row_lines.len(), parsed.agents.len());
        assert!(
            listed.contains("unknown sources: ") && listed.contains("services/state.md"),
            "{}",
            listed
        );
        // json gives back the state file text.
        let js = agents_command(&dir, &json_arg, now_ms).unwrap();
        assert_eq!(js.trim(), raw.trim());

        // A re-run with nothing new changes nothing and writes nothing.
        let again = agents_command(&dir, &refresh, now_ms + 5000).unwrap();
        assert!(again.starts_with("ok: nothing changed"), "{}", again);
        assert_eq!(fs::read_to_string(dir.join("agents.json")).unwrap(), raw);
        // A source change: updated, says before -> after and the new tick.
        fs::create_dir_all(empty_flock.join("home/services")).unwrap();
        fs::write(
            empty_flock.join("home/services/state.md"),
            "opencode | signed in: yes | lanes: 1 | test: -\n",
        )
        .unwrap();
        let out2 = agents_command(&dir, &refresh, now_ms + 5000).unwrap();
        assert!(out2.starts_with("ok: agents.json updated"), "{}", out2);
        assert!(out2.contains("->") && out2.contains("agents"), "{}", out2);
        assert!(out2.contains("changed rows: "), "{}", out2);
        let after_unknown = out2
            .split("unknown sources ")
            .nth(1)
            .and_then(|s| s.split(" -> ").nth(1))
            .unwrap_or("");
        assert!(out2.contains("unknown sources "), "{}", out2);
        assert!(
            !after_unknown.contains("services/state.md"),
            "services/state.md is now read: {}",
            out2
        );
        let raw2 = fs::read_to_string(dir.join("agents.json")).unwrap();
        let v2: Value = serde_json::from_str(&raw2).unwrap();
        assert_ne!(v["at"], v2["at"]);
        assert!(out2.contains(v2["at"].as_str().unwrap()), "{}", out2);
        let listed2 = agents_command(&dir, &list, now_ms).unwrap();
        let oc = listed2
            .lines()
            .find(|l| l.starts_with("- OpenCode | cli | "))
            .unwrap_or_else(|| panic!("no OpenCode row: {}", listed2));
        assert!(!oc.contains("| unknown |"), "{}", oc);
        let unk = listed2
            .lines()
            .find(|l| l.starts_with("unknown sources: "))
            .unwrap_or("");
        assert!(!unk.contains("services/state.md"), "{}", listed2);

        // Bad files and bad words fail loud with a reason.
        fs::write(dir.join("agents.json"), "not json").unwrap();
        let err = agents_command(&dir, &list, now_ms).unwrap_err();
        assert!(err.contains("agents.json is not valid JSON"), "{}", err);
        fs::write(dir.join("agents.json"), r#"{"at":"x"}"#).unwrap();
        let err = agents_command(&dir, &json_arg, now_ms).unwrap_err();
        assert!(err.contains("missing required fields"), "{}", err);
        let err = agents_command(&dir, &["bogus".to_string()], now_ms).unwrap_err();
        assert_eq!(
            err,
            "unknown agents command: bogus (list, json, refresh, start, stop)"
        );
        let err = agents_command(&dir, &["start".to_string()], now_ms).unwrap_err();
        assert!(
            err.starts_with("agents start needs a lane and a job file"),
            "{}",
            err
        );
        let err = agents_command(&dir, &["stop".to_string()], now_ms).unwrap_err();
        assert!(
            err.starts_with("agents stop needs a side agent name"),
            "{}",
            err
        );
        let err =
            agents_command(&dir, &["list".to_string(), "extra".to_string()], now_ms).unwrap_err();
        assert!(err.contains("takes no extra words"), "{}", err);

        // The lane stats form still works: `agents` and `agents --json`.
        let legacy = agents_command(&dir, &[], now_ms).unwrap();
        assert!(legacy.starts_with("agents: "), "{}", legacy);
        let legacy_json = agents_command(&dir, &["--json".to_string()], now_ms).unwrap();
        let lv: Value = serde_json::from_str(&legacy_json).unwrap();
        assert!(lv.get("needs_you").is_some(), "{}", legacy_json);

        // SAFETY: serialized by TEST_ENV_LOCK.
        unsafe {
            for (k, v) in keys.iter().zip(prev.iter()) {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn drive_round_trip_from_the_doc_works_in_a_temp_loop_folder() {
        use crate::agent_view::{AgentCounts, AgentRow, AgentView};
        use crate::needs_you::{NeedKind, NeedSource, NeedsItem, NeedsState, TaskStats};
        use chrono::TimeZone;

        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = temp_loop("drive-p4");
        let root = dir.parent().unwrap().to_path_buf();
        ensure_files(&dir).unwrap();
        let now_ms = crate::util::now_ms();
        let t0 = "2026-12-25 18:00:00";

        // 1. state: the tick writes the agent counts and unknown sources into
        //    state.md in plain words; ctl state works with BuffDeck closed.
        let facts = Facts {
            layout: Some("one".into()),
            screen: Some("home".into()),
            agents: Some("1 working · 0 waiting · 0 blocked · 0 done today".into()),
            unknown_sources: Some("workers/, answers/".into()),
            ..Facts::default()
        };
        let st = read_state(&dir);
        write_state_facts(&dir, &st, t0, &facts).unwrap();
        let state_text = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(
            state_text.contains("agents: 1 working · 0 waiting · 0 blocked · 0 done today"),
            "{}",
            state_text
        );
        assert!(
            state_text.contains("unknown_sources: workers/, answers/"),
            "{}",
            state_text
        );
        assert!(state_text.contains("screen: home"), "{}", state_text);

        // 2. list: the app tick writes agents.json each tick; ctl agents list
        //    reads straight from that file.
        let view = AgentView {
            at: "2026-12-25T18:00:00-05:00".into(),
            counts: AgentCounts {
                working: 1,
                waiting: 0,
                blocked: 0,
                done_today: 0,
            },
            agents: vec![AgentRow {
                name: "BuffDeck P2".into(),
                kind: "chat".into(),
                pc: "ASUS".into(),
                state: "working".into(),
                since: "17:59".into(),
                detail: "turn: working".into(),
                job: String::new(),
                project: "unknown".into(),
            }],
            chart: [0u32; 24],
            unknown_sources: vec!["workers/".into(), "answers/".into()],
        };
        crate::agent_view::write_state(&dir, &view).unwrap();
        let listed = agents_command(&dir, &["list".into()], now_ms).unwrap();
        assert!(
            listed.starts_with("1 working · 0 waiting · 0 blocked · 0 done today\n"),
            "{}",
            listed
        );
        assert!(
            listed.contains("- BuffDeck P2 | chat | ASUS | working | since 17:59 | turn: working"),
            "{}",
            listed
        );
        assert!(
            listed.contains("unknown sources: workers/, answers/"),
            "{}",
            listed
        );

        // 3. open a screen: `show agents` goes through commands.md; the app
        //    tick applies it, writes state.md and records the result line.
        let t1 = "2026-12-25 18:00:05";
        let id = append_command(&dir, "show agents", t1).unwrap();
        let pending = pending_commands(&dir).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].command, Command::Show("agents".into()));
        let mut screen_facts = facts.clone();
        screen_facts.screen = Some("agents".into());
        write_state_facts(&dir, &st, t1, &screen_facts).unwrap();
        let status = match verify_state(&dir, "screen: agents") {
            Ok(()) => "ok: view changed: HOME -> AGENTS".to_string(),
            Err(e) => format!("fail: {}", e),
        };
        record_result(&dir, &pending[0].id, t1, &status).unwrap();
        let result = find_result(&dir, &id).unwrap();
        assert!(
            result.ends_with("| ok: view changed: HOME -> AGENTS"),
            "{}",
            result
        );
        assert!(pending_commands(&dir).unwrap().is_empty());
        assert!(verify_state(&dir, "agents: 1 working").is_ok());
        // Showing the same screen again changes nothing and says so.
        let t2 = "2026-12-25 18:00:06";
        let id2 = append_command(&dir, "show agents", t2).unwrap();
        let p2 = pending_commands(&dir).unwrap();
        record_result(
            &dir,
            &p2[0].id,
            t2,
            "ok: already on AGENTS (nothing changed)",
        )
        .unwrap();
        assert!(
            find_result(&dir, &id2)
                .unwrap()
                .ends_with("| ok: already on AGENTS (nothing changed)")
        );

        // 4. send: `workers send asus <text>` writes the job file in the flock
        //    shared home (temp fleet and flock folders here).
        let fleet = root.join("fleet");
        let flock = root.join("flock");
        fs::create_dir_all(flock.join("pcs")).unwrap();
        fs::create_dir_all(&fleet).unwrap();
        let hb = chrono::Local
            .timestamp_millis_opt(now_ms - 60_000)
            .single()
            .unwrap()
            .to_rfc3339();
        fs::write(
            flock.join("pcs/asus.txt"),
            format!("{} listener=up job=idle\r\n", hb),
        )
        .unwrap();
        let prev_fleet = std::env::var_os("BUFFDECK_FLEET_DIR");
        let prev_flock = std::env::var_os("BUFFDECK_FLOCK_DIR");
        // SAFETY: serialized by TEST_ENV_LOCK and restored below.
        unsafe {
            std::env::set_var("BUFFDECK_FLEET_DIR", &fleet);
            std::env::set_var("BUFFDECK_FLOCK_DIR", &flock);
        }
        let snap = crate::workers::scan(now_ms);
        let sent = crate::workers::send_job_text(
            &fleet,
            &flock,
            &snap,
            "asus",
            "Fix the login retry\n\nDo it now.",
            now_ms,
        )
        .unwrap();
        assert!(
            sent.job_file
                .starts_with(&flock.join("jobs").to_string_lossy().to_string()),
            "{}",
            sent.job_file
        );
        let job_text = fs::read_to_string(&sent.job_file).unwrap();
        assert!(job_text.contains("Fix the login retry"), "{}", job_text);
        // SAFETY: serialized by TEST_ENV_LOCK.
        unsafe {
            match prev_fleet {
                Some(v) => std::env::set_var("BUFFDECK_FLEET_DIR", v),
                None => std::env::remove_var("BUFFDECK_FLEET_DIR"),
            }
            match prev_flock {
                Some(v) => std::env::set_var("BUFFDECK_FLOCK_DIR", v),
                None => std::env::remove_var("BUFFDECK_FLOCK_DIR"),
            }
        }

        // 5. answer: `needs` lists the waiting item; `answer <id> <choice>` goes
        //    through commands.md and the app clears it (same submit_answer and
        //    needs.json write the tick uses).
        let item = NeedsItem {
            id: "chat-m-1".into(),
            kind: NeedKind::Chat,
            source: NeedSource {
                project: "demo-app".into(),
                chat: "Check in".into(),
                pc: "ASUS".into(),
                sender: "buffy-1".into(),
            },
            question: "buffy-1 asks: Can you read the shared folder?".into(),
            options: vec!["On it".into(), "Done".into()],
            free_text: false,
            arrived_ms: now_ms,
            time: "2026-12-25 18:00:00".into(),
            flock_thread: None,
        };
        let stats = TaskStats {
            running: Some(1),
            waiting: Some(1),
            done_today: Some(0),
        };
        crate::needs_you::write_state_files(&dir, std::slice::from_ref(&item), &stats, now_ms)
            .unwrap();
        let before = needs_text(&crate::needs_you::read_needs(&dir).unwrap());
        assert!(before.starts_with("needs: 1 waiting\n"), "{}", before);
        let t3 = "2026-12-25 18:00:10";
        let id3 = append_command(&dir, "answer chat-m-1 1", t3).unwrap();
        let pend = pending_commands(&dir).unwrap();
        let ans = pend.iter().find(|p| p.id == id3).unwrap();
        assert_eq!(
            ans.command,
            Command::Answer {
                id: "chat-m-1".into(),
                choice: "1".into()
            }
        );
        let mut ns = NeedsState {
            items: vec![item.clone()],
            ..Default::default()
        };
        let (answered, effect, msg) =
            crate::needs_you::submit_answer(&mut ns, "chat-m-1", "1", now_ms, |effect| {
                Ok(effect.describe())
            })
            .unwrap();
        crate::needs_you::write_state_files(&dir, &ns.items, &stats, now_ms).unwrap();
        let status3 = format!(
            "ok: answered {} — {} [{}]",
            answered.id,
            msg,
            effect.describe()
        );
        record_result(&dir, &id3, t3, &status3).unwrap();
        let after = needs_text(&crate::needs_you::read_needs(&dir).unwrap());
        assert!(after.starts_with("needs: nothing waiting\n"), "{}", after);
        assert!(
            find_result(&dir, &id3)
                .unwrap()
                .contains("| ok: answered chat-m-1 — "),
            "{}",
            status3
        );

        // 6. verify: state.md, list and json agree; bad commands fail loud.
        assert!(verify_state(&dir, "layout: one").is_ok());
        assert!(verify_state(&dir, "screen: agents").is_ok());
        let listed2 = agents_command(&dir, &["list".into()], now_ms).unwrap();
        assert!(listed2.starts_with("1 working · 0 waiting · 0 blocked · 0 done today\n"));
        let js = agents_command(&dir, &["json".into()], now_ms).unwrap();
        let jv: Value = serde_json::from_str(&js).unwrap();
        assert_eq!(jv["counts"]["working"], 1);
        assert_eq!(jv["counts"]["done_today"], 0);
        let err = agents_command(&dir, &["nope".into()], now_ms).unwrap_err();
        assert!(err.starts_with("unknown agents command: nope"), "{}", err);
        let bad = append_command(&dir, "explode now", "2026-12-25 18:00:11").unwrap();
        let pend = pending_commands(&dir).unwrap();
        let badp = pend.iter().find(|p| p.id == bad).unwrap();
        assert!(
            matches!(&badp.command, Command::Unknown(raw) if raw == "explode now"),
            "{:?}",
            badp.command
        );
        record_result(&dir, &bad, "2026-12-25 18:00:11", "fail: unknown command").unwrap();
        assert!(
            find_result(&dir, &bad)
                .unwrap()
                .ends_with("| fail: unknown command")
        );
        assert!(pending_commands(&dir).unwrap().is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ctl_state_works_closed_fast_and_keeps_eight_plain_lines() {
        let dir = temp_loop("stateclosed");
        let started = Instant::now();
        let out = ctl_state(&dir).unwrap();
        let took = started.elapsed();
        assert!(out.starts_with("app: closed\n"), "{}", out);
        assert_eq!(out.lines().count(), 8, "{}", out);
        for key in [
            "updated:",
            "view:",
            "project:",
            "selected:",
            "running_now:",
            "needs_you:",
            "next:",
        ] {
            assert!(
                out.lines().any(|l| l.starts_with(key)),
                "missing {}: {}",
                key,
                out
            );
        }
        assert!(took < Duration::from_secs(1), "took {:?}", took);
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn state_brief_is_a_short_block_and_marks_app_closed() {
        let dir = temp_loop("brief");
        ensure_files(&dir).unwrap();
        let facts = Facts {
            layout: Some("one".into()),
            screen: Some("home".into()),
            selected: Some("002".into()),
            running_now: Some("1 running · 0 waiting".into()),
            needs_you: Some("nothing waiting".into()),
            next: Some("BUILD (card 001)".into()),
            ..Facts::default()
        };
        write_state_facts(&dir, &LoopState::default(), "2026-12-27 10:00:00", &facts).unwrap();
        let brief = state_brief(&dir);
        assert!(brief.contains("app: closed\n"), "{}", brief);
        assert!(
            brief.contains("updated: 2026-12-27 10:00:00\n"),
            "{}",
            brief
        );
        assert!(brief.contains("view: one · home\n"), "{}", brief);
        assert!(brief.contains("selected: 002\n"), "{}", brief);
        assert!(
            brief.contains("running_now: 1 running · 0 waiting\n"),
            "{}",
            brief
        );
        assert!(brief.contains("next: BUILD (card 001)\n"), "{}", brief);
        assert!(brief.lines().count() <= 9, "{}", brief);
        // A live app pid turns the first line into running.
        fs::write(
            info_path(&dir),
            serde_json::json!({"app": "running", "pid": std::process::id()}).to_string(),
        )
        .unwrap();
        let live = state_brief(&dir);
        assert!(
            live.starts_with(&format!("app: running (pid {})\n", std::process::id())),
            "{}",
            live
        );
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn closed_app_ui_commands_say_not_running_and_write_nothing() {
        let dir = temp_loop("closedui");
        ensure_files(&dir).unwrap();
        let before_cmds = fs::read_to_string(commands_path(&dir)).unwrap();
        let before_results = fs::read_to_string(results_path(&dir)).unwrap();
        for text in [
            "home",
            "board",
            "open needs",
            "refresh",
            "state",
            "select 001",
            "answer x Retry",
        ] {
            let err = submit_checked(&dir, text, Duration::from_millis(50)).unwrap_err();
            assert_eq!(err, NOT_RUNNING, "text: {}", text);
        }
        assert_eq!(
            fs::read_to_string(commands_path(&dir)).unwrap(),
            before_cmds
        );
        assert_eq!(
            fs::read_to_string(results_path(&dir)).unwrap(),
            before_results
        );
        // Offline loop commands still run with the app closed.
        let line = submit_checked(&dir, "stop", Duration::from_millis(50)).unwrap();
        assert!(
            line.contains("| ok: already stopped (nothing changed)"),
            "{}",
            line
        );
        let _ = fs::remove_dir_all(work_root(&dir));
    }

    #[test]
    fn command_needs_app_covers_only_ui_commands() {
        for text in [
            "home",
            "board",
            "team",
            "settings",
            "one",
            "old",
            "show workers",
            "open team",
            "open needs",
            "open jobs",
            "refresh",
            "state",
            "select 001",
            "select flock-ledger-b2",
            "needs",
            "answer a-1 Done",
        ] {
            assert!(command_needs_app(&parse_command(text)), "text: {}", text);
        }
        for text in [
            "open alpha",
            "stop",
            "start next",
            "note hi",
            "park later",
            "ask what is next",
            "start idea",
            "queue item",
        ] {
            assert!(!command_needs_app(&parse_command(text)), "text: {}", text);
        }
    }
}
