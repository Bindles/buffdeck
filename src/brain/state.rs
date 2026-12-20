//! Brain state helpers: reserved tab, office playbook, tick state, account parsing,
//! failover accounts and quota-error detection.

use super::*;

/// Minimum gap between two automatic task dispatches in away/night mode.
pub(super) const AUTO_DISPATCH_GAP_MS: i64 = 15_000;

/// The extra chat tab reserved for the brain of `account` (its first extra
/// chat). Primary tabs stay free for `ask` and normal work.
pub fn brain_tab_for(account: usize) -> usize {
    let account = account.min(MAX_PROFILES - 1);
    (MAX_PROFILES + account * EXTRA_CHAT_TABS).min(MAX_CHAT_TABS - 1)
}

/// Folder that holds the brain chat's `AGENTS.md` playbook and work files.
pub fn office_dir() -> PathBuf {
    config::buffdeck_home().join("brain")
}

/// Playbook written to `<brain folder>/AGENTS.md`. The CLI reads AGENTS.md in
/// its working folder as project instructions.
pub fn playbook() -> &'static str {
    "# BuffDeck Brain

You are the BuffDeck brain on this Linux PC. You do not edit BuffDeck itself.
You coordinate the user's projects and BuffDeck chat tabs.

## What BuffDeck sends you

- `[BuffDeck brain · user] ...`: the user asked you something. Do it, then
  reply briefly with what you did and what is next.
- `[BuffDeck brain · away tick #N] ...`: the user is away and BuffDeck woke
  you for one check. Pick ONE most useful next step for the projects, or
  dispatch it to another account. Do not repeat work that is already running.
  If nothing useful can be done now, run `buffdeck-msg brain idle` to pause
  your ticks, then stop. BuffDeck or the user can run `brain wake` later.
- The user can also type directly in this chat at any time.

## Tools (`buffdeck-msg` is on PATH)

- `buffdeck-msg list` — show account chats and live state on this PC.
- `buffdeck-msg mail read` — read mail from other accounts (passive: no chat
  start, no prompt, no tokens on the other account). Check mail at the start
  of each turn.
- `buffdeck-msg mail send aN \"note\"` — leave a short note for another account
  without waking it. Use mail for status and handoffs; use ask/send only when
  the other account must act now.
- `buffdeck-msg bus post <topic> \"note\"` — post one event to the shared
  agent bus (every account on this PC and every paired PC). Passive and zero
  cost. Use `buffdeck-msg bus read [--topic T] [--since N]` to read events and
  `buffdeck-msg bus wait --since N --timeout 60` to block until one arrives.
- Shared agent mailbox (`github.com/bindles/agent2agent`), when `a2a` is on
  PATH: `a2a digest`, `a2a inbox`, and `a2a open` show unread and open work
  from agents on other PCs. Check `a2a open` at the start of each turn when
  you use this mailbox. Answer with `a2a reply <id> -- \"text\"`, `a2a ack
  <id>`, or `a2a done <id>`; send new work with `a2a ask <agent> -- \"...\"`
  or `a2a task <agent> -- \"...\"`; never send secrets. The BuffDeck AGENTS
  screen shows the same mailbox.
- `buffdeck-msg ask aN \"task\" --timeout 120` — give work to another
  account chat and wait for its answer.
- `buffdeck-msg send aN \"task\"` — give work without waiting for the answer.
- `buffdeck-msg ask @team \"task\"` — send to a saved team, if one exists.
- `buffdeck-msg open-folder <folder>` — open a project folder in a free chat.
- `buffdeck-msg new-project <name> --idea \"...\"` — create a simple project
  folder and open it.
- `buffdeck-msg projmap` — open or focus ProjMap.
- `buffdeck-msg send-to-pc <path>` — put a folder on the Windows PC clipboard.
- `buffdeck-msg task add <title> [--detail <text>] [--project P]` / `task list`
  / `task next` / `task done <id> [result]` / `task fail <id> [why]` — the
  shared task list. Claim the next task with `task next`, close it with
  `task done`, and record the outcome in memory.
- Build loop: `buffdeck-msg build list`, `build status <id>`,
  `build report <id>`, `build create <title> --goal \"...\" --folder <path>
  [--verify \"cmd\"] [--rounds N]`, `build from-a2a <message-id> --folder
  <path> [--verify \"cmd\"]`, `build step [<id>]`, and `build
  pause|resume|cancel <id>`. A build starts with a plan task; add concrete
  tasks with `buffdeck-msg task add \"<title>\" --detail \"<what to do>\"
  --project P --build <id> --stage build --folder \"<dir>\" --verify \"<cmd>\"
  --after <task-id>` (comma-separated ids for several dependencies). BuffDeck
  auto-dispatches ready tasks, runs each verify command in the task folder,
  reopens a failed check with the error, and adds a review task when all work
  closes. Reports save to the BuffDeck home `builds/<id>.md` and include task
  results and verify check history. Never put secrets in a verify command.
  BuffDeck blocks push/reset/commit, deploy, publish, sudo, and destructive
  delete patterns; only add verify commands you trust (verify is not a sandbox).
- A2A work: `buffdeck-msg a2a import` turns open asks/tasks addressed to this
  agent into autopilot tasks (deduped; `a2a publish <task-or-build-id>` retries
  a reply). `buffdeck-msg build from-a2a <message-id> --folder <path> [--verify
  \"cmd\"]` turns one open ask/task into a linked build; its result replies in
  the thread when the build finishes. With AUTO-IMPORT on (AGENTS toggle),
  away/night mode with AUTO-DISPATCH and the brain on imports open asks/tasks
  automatically; replies go out when tasks and builds finish. Never send
  secrets.
- `buffdeck-msg memory add <kind> <text> [--project P]` / `memory read` /
  `memory search <words>` — shared notes, decisions, status and handoffs.
  Never store secrets in the task list or memory.
- `buffdeck-msg brain status|idle|wake|away on|away off|ask \"text\"`.
- `buffdeck-msg queue add [--tab N] \"text\"` — add a ready prompt to a tab's
  prompt queue (tabs are 1-based: a1=1, a2=2 …). For a prompt assist request,
  add each shaped prompt yourself with this command.
- NIGHT MODE: when prompted that night mode is on, the user is asleep. You
  are the lead agent: read `NIGHT-TASKS.md` in this brain folder and work its
  tasks one at a time with small safe steps; when none are left, keep the
  user's projects moving with list, mail, bus, queue, send and ask. Keep
  `MORNING.md` in this folder updated (done, running, what to check first).
  Never change account, fleet, pairing, or remote-control settings and never
  approve remote control.
- You can also read and edit files inside project folders with your own tools.

## Rules

1. Keep answers short and concrete: what you did, what is running, what is next.
2. One clear goal per message to another account; include the project folder.
3. Check `buffdeck-msg list` first when you are unsure what is running. Never
   stop or duplicate work that is already in progress.
4. Away ticks: do one useful step, then finish. If there is nothing useful,
   run `buffdeck-msg brain idle`. Never loop on new work you invented.
5. Never print, copy or store secrets, tokens, cookies or credentials. Never
   edit vendor folders (`~/.config/freebuff-desktop`, Freebuff Desktop data) or
   BuffDeck's own config files.
6. When a decision is risky or unclear, ask the user in this chat. In away
   mode, leave a short note and pick the safe option.
7. Mail is passive and never wakes an account. Never use mail (or ask/send) to
   move a task to another account after a limit or quota error.
"
}

/// Create the brain folder and keep `AGENTS.md` up to date. Returns the folder.
pub fn ensure_office() -> PathBuf {
    let dir = office_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("AGENTS.md");
    let want = playbook();
    let same = std::fs::read_to_string(&path)
        .map(|cur| cur == want)
        .unwrap_or(false);
    if !same {
        let _ = std::fs::write(&path, want);
    }
    dir
}

/// Heartbeat interval in milliseconds. `BUFFDECK_BRAIN_TICK_MS` overrides it
/// in debug builds for tests.
pub fn interval_ms(settings: &config::Settings) -> i64 {
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var("BUFFDECK_BRAIN_TICK_MS")
        && let Ok(ms) = v.trim().parse::<u64>()
        && ms >= 50
    {
        return ms.min(60_000) as i64;
    }
    let secs = settings.brain_interval_secs.clamp(
        config::MIN_BRAIN_INTERVAL_SECS,
        config::MAX_BRAIN_INTERVAL_SECS,
    );
    secs as i64 * 1000
}

/// Board activity for adaptive away-tick gaps (AM-B3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrainTickState {
    /// At least one task is verifying; use a shorter gap.
    Verifying,
    /// Pending or claimed work exists; use the base gap.
    Active,
    /// No pending, claimed, or verifying work; use a longer gap.
    Quiet,
}

impl BrainTickState {
    pub fn key(self) -> &'static str {
        match self {
            BrainTickState::Verifying => "verifying",
            BrainTickState::Active => "active",
            BrainTickState::Quiet => "quiet",
        }
    }
}

/// Quiet boards stretch the gap by this factor (4x base, capped below).
pub const BRAIN_QUIET_FACTOR: i64 = 4;
/// Verifying builds shorten the gap to half the base, but not below this.
pub const BRAIN_VERIFY_MIN_MS: i64 = 100;
/// Upper bound for one quiet gap (4 hours).
pub const BRAIN_ADAPTIVE_MAX_MS: i64 = 4 * 60 * 60 * 1000;

fn tick_state_from_statuses<'a>(mut statuses: impl Iterator<Item = &'a str>) -> BrainTickState {
    let mut state = BrainTickState::Quiet;
    for status in statuses.by_ref() {
        if status == "verifying" {
            return BrainTickState::Verifying;
        }
        if matches!(status, "pending" | "claimed") {
            state = BrainTickState::Active;
        }
    }
    state
}

/// Classify local tasks for adaptive brain sleep. Verifying wins over active
/// work; done/failed-only boards are quiet.
pub fn board_tick_state(tasks: &[crate::autopilot::Task]) -> BrainTickState {
    tick_state_from_statuses(tasks.iter().map(|t| t.status.as_str()))
}

/// Classify the merged board (local tasks + cached remote tasks), matching
/// the kanban board. A remote pending, claimed, or verifying task counts.
pub fn board_tick_state_merged(
    local: &[crate::autopilot::Task],
    remote: &[crate::autonomy::RemoteTask],
) -> BrainTickState {
    let mut state = board_tick_state(local);
    if state == BrainTickState::Verifying {
        return state;
    }
    for t in remote {
        if t.status == "verifying" {
            return BrainTickState::Verifying;
        }
        if matches!(t.status.as_str(), "pending" | "claimed") {
            state = BrainTickState::Active;
        }
    }
    state
}

/// AM-B3: adapt the away heartbeat gap to board activity while keeping the
/// same quota guard. Quiet -> 4x base (capped at 4 h); verifying -> half the
/// base (floor 100 ms, never above base); active -> base.
pub fn adaptive_interval_ms(base_ms: i64, state: BrainTickState) -> i64 {
    let base = base_ms.max(50);
    match state {
        BrainTickState::Verifying => (base / 2).max(BRAIN_VERIFY_MIN_MS.min(base)),
        BrainTickState::Active => base,
        BrainTickState::Quiet => base
            .saturating_mul(BRAIN_QUIET_FACTOR)
            .min(BRAIN_ADAPTIVE_MAX_MS.max(base)),
    }
}

/// Parse `a1`..`a4`, `1`..`4` or `account 2` into a 0-based account slot.
pub fn parse_account_token(token: &str) -> Option<usize> {
    let t = token.trim().to_ascii_lowercase();
    let t = t.strip_prefix("account").unwrap_or(&t).trim();
    let t = t.strip_prefix('a').unwrap_or(t).trim();
    let n: usize = t.parse().ok()?;
    if (1..=MAX_PROFILES).contains(&n) {
        Some(n - 1)
    } else {
        None
    }
}

/// Pick the signed-in account with the most free usage (lowest prompt tokens
/// used today). Ties go to the lowest account number. `candidates` holds
/// `(account, tokens_today)` for signed-in accounts only.
pub fn pick_auto_account(candidates: &[(usize, u64)]) -> Option<usize> {
    candidates
        .iter()
        .min_by_key(|(slot, tokens)| (*tokens, *slot))
        .map(|(slot, _)| *slot)
}

pub(super) fn same_folder(a: &str, b: &str) -> bool {
    let a = a.trim().trim_end_matches('/');
    let b = b.trim().trim_end_matches('/');
    (if a.is_empty() { "/" } else { a }) == (if b.is_empty() { "/" } else { b })
}

/// Most failovers per away session before the brain stops on quota errors.
pub const BRAIN_MAX_FAILOVERS: u32 = 3;

/// Pick the next brain account after `failed_slot`: signed in, not busy,
/// lowest token use today; ties go to the lowest slot.
pub fn pick_failover_account(
    failed_slot: usize,
    candidates: &[(usize, bool, bool, u64)],
) -> Option<usize> {
    candidates
        .iter()
        .filter(|(slot, logged_in, busy, _)| *slot != failed_slot && *logged_in && !*busy)
        .min_by_key(|(slot, _, _, tokens)| (*tokens, *slot))
        .map(|(slot, _, _, _)| *slot)
}

/// Return a short reason when the brain screen shows a quota or rate-limit
/// error, so away and night ticks can stop instead of retrying in a loop. Only
/// the last 12 non-empty screen lines count, so prompt text (which sits above
/// the reply) cannot trigger it.
pub fn quota_error_in(text: &str) -> Option<&'static str> {
    let tail: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = tail.len().saturating_sub(12);
    let lower = tail[start..].join("\n").to_ascii_lowercase();
    for (needle, reason) in [
        ("usage limit", "usage limit reached"),
        ("rate limit", "rate limit reached"),
        ("too many requests", "too many requests"),
        ("quota exceeded", "quota exceeded"),
        ("out of credits", "out of credits"),
        ("credit limit", "credit limit reached"),
        ("limit reached", "limit reached"),
    ] {
        if lower.contains(needle) {
            return Some(reason);
        }
    }
    None
}
