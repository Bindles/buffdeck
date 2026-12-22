//! Text control layer for the Buffy Loop (v1).
//!
//! Control folder: `C:\Users\B1NDL\Work\loop` (override with `BUFFDECK_LOOP_DIR`).
//! Files, all plain text lines Buffy can parse:
//! - `state.md`: the snapshot BuffDeck writes (facts + loop fields)
//! - `commands.md`: append-only inbox, one command per line with an id and time
//! - `results.md`: one result per command (`ok` or `fail: <reason>`)
//! - `unsorted.md`: raw barks that matched no command
//!
//! Commands v1: `refresh`, `open <project>`, `ask <text>`, `start next`,
//! `stop`, `note <text>`, `park <text>`.
//! Local files only: zero network, zero paid calls, read-only on repos and chats.
//! The only writes are inside the control folder.

// The v1 API is wider than the CLI uses; later loop ticks call the rest.
#![allow(dead_code)]

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::board::board_from_folder;
use crate::folder::read_tickets;
use crate::views_one::next_action;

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
    let (word, rest) = match t.find(char::is_whitespace) {
        Some(i) => (&t[..i], t[i..].trim()),
        None => (t, ""),
    };
    match word.to_ascii_lowercase().as_str() {
        "open" => Command::Open(rest.to_string()),
        "ask" => Command::Ask(rest.to_string()),
        "note" => Command::Note(rest.to_string()),
        "park" => Command::Park(rest.to_string()),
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

/// True when a result line carries the status `ok`.
pub fn result_ok(line: &str) -> bool {
    line.split('|')
        .nth(2)
        .map(|s| s.trim() == "ok")
        .unwrap_or(false)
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

/// Render `state.md` from the loop fields plus fresh facts from disk.
/// Repos and chats are read-only: only tickets are read, nothing is written there.
pub fn snapshot(dir: &Path, st: &LoopState, now: &str) -> String {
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

    let (board_line, next_line) = match &st.project {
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
    out
}

/// Rewrite `state.md` in place (temp file + replace).
pub fn write_state(dir: &Path, st: &LoopState, now: &str) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create loop folder: {}", e))?;
    let text = snapshot(dir, st, now);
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

fn clean_text(text: &str) -> String {
    text.replace(['\r', '\n'], " ").trim().to_string()
}

/// Find a project folder for `open <project>`: an existing path, or a direct
/// child of the work root by name (exact, then unique prefix; case-insensitive).
pub fn find_project(root: &Path, query: &str) -> Option<PathBuf> {
    let q = query.trim().trim_matches('"');
    if q.is_empty() {
        return None;
    }
    let direct = Path::new(q);
    if direct.is_dir() {
        return Some(direct.to_path_buf());
    }
    let needle = q.to_ascii_lowercase();
    let projects = scan_projects(root, &root.join("loop"));
    if let Some((_, path, _)) = projects
        .iter()
        .find(|(name, _, _)| name.to_ascii_lowercase() == needle)
    {
        return Some(path.clone());
    }
    let matches: Vec<&PathBuf> = projects
        .iter()
        .filter(|(name, _, _)| name.to_ascii_lowercase().starts_with(&needle))
        .map(|(_, path, _)| path)
        .collect();
    if matches.len() == 1 {
        return Some(matches[0].clone());
    }
    None
}

fn verify_state(dir: &Path, needle: &str) -> Result<(), String> {
    let text = fs::read_to_string(state_path(dir))
        .map_err(|e| format!("state.md is not readable: {}", e))?;
    if text.contains(needle) {
        Ok(())
    } else {
        Err(format!("state.md does not show {}", needle))
    }
}

/// Do the effect of one command. Returns `Ok(())` only after the effect is
/// visible (checked by reading the file back).
fn execute(dir: &Path, root: &Path, parsed: &ParsedLine, now: &str) -> Result<(), String> {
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
            verify_state(dir, &format!("updated: {}", now))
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
            st.current = Some(display_name.clone());
            st.project = Some(path.clone());
            write_state(dir, &st, now)?;
            verify_state(dir, &format!("current: {}", display_name))?;
            verify_state(dir, &format!("project: {}", path.display()))
        }
        Command::Ask(text) => {
            let text = clean_text(text);
            if text.is_empty() {
                return Err("ask needs text".to_string());
            }
            let mut st = read_state(dir);
            let entry = format!("{} | {}", now, text);
            st.asks.push(entry.clone());
            write_state(dir, &st, now)?;
            verify_state(dir, "asks:")?;
            verify_state(dir, &entry)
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
            st.running = true;
            write_state(dir, &st, now)?;
            verify_state(dir, "running: yes")?;
            verify_state(dir, &expected)
        }
        Command::Stop => {
            let mut st = read_state(dir);
            st.running = false;
            write_state(dir, &st, now)?;
            verify_state(dir, "running: no")
        }
        Command::Note(text) => {
            let text = clean_text(text);
            if text.is_empty() {
                return Err("note needs text".to_string());
            }
            let mut st = read_state(dir);
            let entry = format!("{} | {}", now, text);
            st.notes.push(entry.clone());
            write_state(dir, &st, now)?;
            verify_state(dir, "notes:")?;
            verify_state(dir, &entry)
        }
        Command::Park(text) => {
            let text = clean_text(text);
            if text.is_empty() {
                return Err("park needs text".to_string());
            }
            let mut st = read_state(dir);
            st.park.push(text.clone());
            write_state(dir, &st, now)?;
            verify_state(dir, "park:")?;
            verify_state(dir, &text)
        }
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
/// `fail: <reason>`.
pub fn process_pending(dir: &Path, now: &str) -> Result<Vec<(String, String)>, String> {
    ensure_files(dir).map_err(|e| format!("cannot prepare loop folder: {}", e))?;
    let root = work_root(dir);
    let done = fs::read_to_string(results_path(dir))
        .map(|t| result_ids(&t))
        .unwrap_or_default();
    let commands = fs::read_to_string(commands_path(dir)).unwrap_or_default();
    let mut fresh = Vec::new();
    for (i, line) in commands.lines().enumerate() {
        let Some(parsed) = parse_command_line(line, i + 1) else {
            continue;
        };
        if done.contains(&parsed.id) {
            continue;
        }
        let status = match execute(dir, &root, &parsed, now) {
            Ok(()) => "ok".to_string(),
            Err(reason) => format!("fail: {}", reason),
        };
        let result = format!("- {} | {} | {}", parsed.id, now, status);
        append_line(&results_path(dir), &result)?;
        fresh.push((parsed.id.clone(), status));
    }
    Ok(fresh)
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

/// Append one command, wait briefly for its result, and return the result
/// line. The local processor runs when no other loop tick writes the result.
pub fn submit_and_wait(dir: &Path, text: &str, wait: Duration) -> Result<String, String> {
    ensure_files(dir).map_err(|e| format!("cannot prepare loop folder: {}", e))?;
    let now = now_stamp();
    let id = append_command(dir, text, &now)?;
    let deadline = Instant::now() + wait;
    loop {
        if let Some(line) = find_result(dir, &id) {
            return Ok(line);
        }
        process_pending(dir, &now_stamp())?;
        if let Some(line) = find_result(dir, &id) {
            return Ok(line);
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(format!("no result yet for {}", id))
}

const USAGE: &str = "usage: buffdeck ctl state | buffdeck ctl \"<command>\"\n\
commands: refresh | open <project> | ask <text> | start next | stop | note <text> | park <text>";

/// `buffdeck ctl state` prints `state.md`; `buffdeck ctl "<command>"` appends
/// one command, waits briefly, and prints its result line. Exit code 0 on
/// `ok`, 1 on `fail`, 2 on usage error.
pub fn cli(args: &[String]) -> i32 {
    let dir = loop_dir();
    match args.first().map(String::as_str) {
        None => {
            eprintln!("{}", USAGE);
            2
        }
        Some("state") if args.len() == 1 => {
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
        _ => {
            let text = args.join(" ");
            if text.trim().is_empty() {
                eprintln!("{}", USAGE);
                return 2;
            }
            match submit_and_wait(&dir, &text, Duration::from_millis(1500)) {
                Ok(line) => {
                    println!("{}", line);
                    if result_ok(&line) { 0 } else { 1 }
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
        assert_eq!(out, vec![("c1".into(), "ok".into())]);
        let state = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(state.contains("updated: 2026-12-22 20:01:00"), "{}", state);
        assert!(state.contains("running: no"), "{}", state);
        assert!(state.contains("current: -"), "{}", state);
        assert!(state.contains("alpha:"), "{}", state);
        assert!(state.contains("beta:"), "{}", state);
        assert!(state.contains("(1 cards)"), "{}", state);

        // open alpha: the current project shows in state.md with its board.
        push_line(&dir, "c2", "2026-12-22 20:02:00", "open alpha");
        assert_eq!(
            process_pending(&dir, "2026-12-22 20:02:00").unwrap()[0].1,
            "ok"
        );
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
        assert_eq!(
            process_pending(&dir, "2026-12-22 20:03:00").unwrap()[0].1,
            "ok"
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
        assert!(out.iter().all(|(_, s)| s == "ok"), "{:?}", out);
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
        assert_eq!(
            process_pending(&dir, "2026-12-22 20:08:00").unwrap().len(),
            2
        );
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
        assert!(line.ends_with("| ok"), "{}", line);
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
                .all(|(_, s)| s == "ok")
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
        assert_eq!(out, vec![("r6".into(), "ok".into())]);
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
}
