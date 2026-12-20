//! Brain mode (v8): one connected CLI account coordinates the workspace.
//!
//! The brain is a reserved extra chat tab of one signed-in account. BuffDeck
//! writes it a compact prompt (`[BuffDeck brain · user]` or
//! `[BuffDeck brain · away tick #N]`) in its own folder (`<buffdeck-home>/brain`)
//! with an `AGENTS.md` playbook. The brain acts through its own CLI tools and
//! the `buffdeck-msg` helper on PATH (`list`, `ask`/`send`, `open-folder`,
//! `new-project`, `projmap`, `send-to-pc`, `brain idle|wake|status`). No new
//! LLM backend, key, daemon or network path is added: it is the same CLI login
//! the user already has, in one extra chat tab that runs only when used.

use gpui_kit::*;
use serde_json::{Value, json};
use std::path::PathBuf;

use crate::app::{AppView, Nav};
use crate::config::{
    self, EXTRA_CHAT_TABS, MAX_CHAT_TABS, MAX_PROFILES, account_tabs, is_primary_tab, tab_account,
};
use crate::log::bd_log;
use crate::theme::pal;
use crate::util::now_ms;

/// Longest user instruction or queued brain prompt (characters).
pub const MAX_BRAIN_TEXT_CHARS: usize = 2000;
/// Minimum gap between two automatic task dispatches in away/night mode.
const AUTO_DISPATCH_GAP_MS: i64 = 15_000;

/// What BuffDeck wakes the brain chat for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainPrompt {
    /// The user told the brain something.
    User(String),
    /// The user is away; BuffDeck asks for one useful next step.
    AwayTick,
}

/// A queued prompt and the time it was queued.
#[derive(Clone, Debug)]
pub struct BrainQueued {
    pub prompt: BrainPrompt,
    pub at_ms: i64,
}

/// Compact workspace state included in each brain prompt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrainContext {
    pub account_name: String,
    /// Live chats other than the brain itself, one line each.
    pub tabs: Vec<String>,
    /// Recent projects, `name (path)`.
    pub projects: Vec<String>,
    pub away: bool,
    pub sleeping: bool,
    /// Night mode is on: the user is asleep and the brain works the task list.
    pub night: bool,
    /// Pending tasks in the autopilot list.
    pub tasks_pending: usize,
    /// Claimed tasks in the autopilot list.
    pub tasks_claimed: usize,
    /// Title of the next pending task (highest priority, oldest first).
    pub next_task: Option<String>,
    /// Active builds in the build loop.
    pub builds_active: usize,
    /// Title and phase of the first active build.
    pub builds_next: Option<String>,
    /// Open a2a asks/tasks addressed directly to this agent.
    pub a2a_open: usize,
    /// Unread mail for the brain account.
    pub mail_unread: usize,
    /// Prompts waiting in the prompt queues across tabs.
    pub queue_waiting: usize,
    /// Signed-in accounts with no working chat, as `aN` labels.
    pub idle_accounts: Vec<String>,
    /// The newest memory notes, `kind: text`.
    pub memory_recent: Vec<String>,
}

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

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clip(s: &str, max: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// Why a sleeping brain should wake, if anything new arrived since it went
/// idle. `seen_*` are the counters saved when it went idle.
#[allow(clippy::too_many_arguments)]
pub fn wake_reason(
    tasks_pending: usize,
    mail_unread: usize,
    bus_seq: u64,
    seen_tasks: usize,
    seen_mail: usize,
    seen_bus: u64,
    tasks_rev: u64,
    seen_rev: u64,
) -> Option<&'static str> {
    if tasks_pending > seen_tasks {
        Some("new task")
    } else if mail_unread > seen_mail {
        Some("new mail")
    } else if bus_seq > seen_bus {
        Some("new bus message")
    } else if tasks_rev != seen_rev && tasks_rev > 0 {
        Some("task update")
    } else {
        None
    }
}

/// Build the one-line prompt typed into the brain chat. It stays single-line so
/// the CLI submits it as one turn even when bracketed paste is off.
pub fn build_prompt(prompt: &BrainPrompt, ctx: &BrainContext, tick: u32) -> String {
    let tabs = if ctx.tabs.is_empty() {
        "none".to_string()
    } else {
        ctx.tabs.join("; ")
    };
    let projects = if ctx.projects.is_empty() {
        "none".to_string()
    } else {
        ctx.projects.join("; ")
    };
    let mut work = format!(
        "Work: tasks {} pending/{} claimed",
        ctx.tasks_pending, ctx.tasks_claimed
    );
    if let Some(t) = &ctx.next_task {
        work.push_str(&format!(" (next: \"{}\")", collapse(&clip(t, 44))));
    }
    work.push_str(&format!("; builds {} active", ctx.builds_active));
    if let Some(b) = &ctx.builds_next {
        work.push_str(&format!(" (next build: \"{}\")", collapse(&clip(b, 36))));
    }
    work.push_str(&format!("; a2a {} open", ctx.a2a_open));
    work.push_str(&format!(
        "; mail {} unread; queue {}; idle accounts {}",
        ctx.mail_unread,
        ctx.queue_waiting,
        if ctx.idle_accounts.is_empty() {
            "none".to_string()
        } else {
            ctx.idle_accounts.join(",")
        }
    ));
    if !ctx.memory_recent.is_empty() {
        let mem: Vec<String> = ctx
            .memory_recent
            .iter()
            .take(2)
            .map(|m| collapse(&clip(m, 48)))
            .collect();
        work.push_str(&format!("; memory: {}", mem.join(" | ")));
    }
    work.push('.');
    let state = format!(
        "State: account {}; away {}; sleeping {}; live chats: {}; projects: {}. {}",
        collapse(&ctx.account_name),
        if ctx.away { "on" } else { "off" },
        if ctx.sleeping { "yes" } else { "no" },
        collapse(&clip(&tabs, 340)),
        collapse(&clip(&projects, 160)),
        work,
    );
    match prompt {
        BrainPrompt::User(text) => {
            let text = collapse(text);
            format!(
                "[BuffDeck brain · user] {} {} Do this now. Use buffdeck-msg (list, ask/send aN, open-folder, new-project, projmap, task dispatch, build list/step, brain idle/wake/status) to coordinate work. Keep your reply short.",
                // Keep room for the state block inside one compact line.
                clip(&text, 900),
                state
            )
        }
        BrainPrompt::AwayTick => {
            let first = if ctx.builds_active > 0 {
                "Check buffdeck-msg build list and continue the active build with buffdeck-msg build step (add or assign build tasks with the build flags);"
            } else if ctx.tasks_pending > 0 {
                "Start with buffdeck-msg task next (or task dispatch) for the queued task first;"
            } else if ctx.mail_unread > 0 {
                "Read buffdeck-msg mail read first;"
            } else {
                "Check buffdeck-msg task next for a queued task first;"
            };
            let a2a_hint = if ctx.a2a_open > 0 {
                format!(
                    " {} a2a open: run buffdeck-msg a2a import or let AUTO-IMPORT handle it;",
                    ctx.a2a_open
                )
            } else {
                String::new()
            };
            format!(
                "[BuffDeck brain · away tick #{}] Away mode is on: the user is gone. {}{}{} {} otherwise do the single most useful next step for these projects, or dispatch it with buffdeck-msg ask/send. Do not repeat work already in progress. If nothing is useful right now, run: buffdeck-msg brain idle. Keep your reply short.",
                tick.max(1),
                state,
                first,
                a2a_hint,
                if ctx.night {
                    " NIGHT MODE is on: the user is asleep. Lead the other agents: check mail, bus and the prompt queue, keep useful work going in safe steps, and keep NIGHT-TASKS.md and MORNING.md in this brain folder up to date."
                } else {
                    ""
                }
            )
        }
    }
}

/// Longest rough prompt kept in a prompt-assist instruction (characters).
/// Leaves room for the instruction inside the single-line brain prompt limit.
const PROMPT_ASSIST_DRAFT_CHARS: usize = 420;

/// Build the instruction for the brain to turn a rough prompt into concrete
/// queued prompts for one tab. The brain adds each prompt itself with
/// `buffdeck-msg queue add --tab N`.
pub fn prompt_assist_instruction(tab_label: &str, tab_one_based: usize, draft: &str) -> String {
    let label = collapse(&clip(tab_label, 40));
    let draft = collapse(&clip(draft.trim(), PROMPT_ASSIST_DRAFT_CHARS));
    format!(
        "Prompt assist for tab {tab_one_based} ({label}). Rewrite my rough prompt into at most 3 concrete, self-contained prompts and add each one, in order, to that tab's prompt queue with: buffdeck-msg queue add --tab {tab_one_based} \"<prompt>\". Do not run or send them now. Then reply with one short line: how many prompts you queued for tab {tab_one_based}. My rough prompt: {draft}"
    )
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

fn same_folder(a: &str, b: &str) -> bool {
    let a = a.trim().trim_end_matches('/');
    let b = b.trim().trim_end_matches('/');
    (if a.is_empty() { "/" } else { a }) == (if b.is_empty() { "/" } else { b })
}

impl AppView {
    /// Signed-in account with the lowest tokens used today, or None.
    pub fn brain_auto_candidate(&self) -> Option<usize> {
        let today = crate::stats::today_tokens_by_slot(&self.chats);
        let candidates: Vec<(usize, u64)> = (0..MAX_PROFILES)
            .filter(|a| {
                self.settings.account_on(*a)
                    && !self.settings.account_locked(*a)
                    && self.profiles.get(*a).is_some_and(|p| p.logged_in)
            })
            .map(|a| (a, today.get(a).copied().unwrap_or(0)))
            .collect();
        pick_auto_account(&candidates)
    }

    /// Brain account index (always valid).
    pub fn brain_account_index(&self) -> usize {
        self.settings.brain_account.min(MAX_PROFILES - 1)
    }

    /// True when `tab` is the reserved brain chat of the enabled brain account.
    pub fn is_brain_tab(&self, tab: usize) -> bool {
        self.settings.brain_enabled && tab == brain_tab_for(self.brain_account_index())
    }

    pub(crate) fn brain_profile_name(&self, account: usize) -> String {
        self.profiles
            .get(account)
            .map(|p| p.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("Account {}", account + 1))
    }

    /// Live workspace summary for the next brain prompt.
    pub fn brain_context(&self) -> BrainContext {
        let account = self.brain_account_index();
        let brain_tab = brain_tab_for(account);
        let mut tabs = Vec::new();
        for tab in (0..MAX_PROFILES).flat_map(account_tabs) {
            if self.settings.brain_enabled && tab == brain_tab {
                continue;
            }
            // Incognito tabs never leak folder, status, or title into brain prompts.
            if self.is_incognito(tab) {
                continue;
            }
            let Some(live) = self.live.get(tab).and_then(|l| l.as_ref()) else {
                continue;
            };
            let alive = live.session.alive();
            let status = if !alive {
                "ended"
            } else if live.working {
                "working"
            } else {
                "idle"
            };
            let whose = if tab_account(tab) == account && !is_primary_tab(tab) {
                self.tab_name(tab)
            } else if tab == account {
                self.brain_profile_name(account)
            } else {
                self.tab_name(tab)
            };
            let title = live
                .chat_title
                .clone()
                .or_else(|| live.chat.as_ref().map(|c| c.title.clone()))
                .map(|t| clip(&collapse(&t), 26))
                .filter(|t| !t.is_empty() && t != "New chat");
            let folder = crate::stats::shorten_path(&live.cwd);
            let mut line = format!("{} [{}] {}", whose, status, folder);
            if let Some(t) = title {
                line.push_str(&format!(" \"{}\"", t));
            }
            tabs.push(line);
            if tabs.len() >= 10 {
                break;
            }
        }
        let mut projects = Vec::new();
        for c in self.chats.iter() {
            if c.is_desktop() {
                continue;
            }
            let path = if c.project_root.is_empty() {
                &c.project
            } else {
                &c.project_root
            };
            if path.trim().is_empty() {
                continue;
            }
            let label = format!(
                "{} ({})",
                clip(&collapse(&c.project), 28),
                crate::stats::shorten_path(path)
            );
            if !projects.contains(&label) {
                projects.push(label);
            }
            if projects.len() >= 5 {
                break;
            }
        }
        let tasks = crate::autopilot::list(None, None);
        let a2a_open = crate::a2a::open_direct_count_cached(crate::util::now_ms());
        let active_builds = crate::build::list(Some("active"));
        let builds_active = active_builds.len();
        let builds_next = active_builds.first().map(|b| {
            let phase = if b.phase.trim().is_empty() {
                b.status.as_str()
            } else {
                b.phase.as_str()
            };
            format!("{} ({})", b.title, phase)
        });
        let tasks_pending = tasks.iter().filter(|t| t.status == "pending").count();
        let tasks_claimed = tasks.iter().filter(|t| t.status == "claimed").count();
        let next_pending = crate::autopilot::next_pending();
        let next_project = next_pending
            .as_ref()
            .map(|t| t.project.clone())
            .filter(|p| !p.trim().is_empty());
        let next_task = next_pending.map(|t| t.title);
        let mail_unread = crate::mail::unread_counts()
            .get(account)
            .copied()
            .unwrap_or(0);
        let queue_waiting: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        let idle_accounts = self.idle_account_labels();
        // Ranked memory: the next task's project decisions and handoffs first.
        let memory_recent: Vec<String> = crate::memory::context_for(next_project.as_deref(), 2)
            .iter()
            .map(|n| format!("{}: {}", n.kind, n.text))
            .collect();
        BrainContext {
            account_name: self.brain_profile_name(account),
            tabs,
            projects,
            away: self.brain_away,
            sleeping: self.brain_sleeping,
            night: self.night_on,
            tasks_pending,
            tasks_claimed,
            next_task,
            builds_active,
            builds_next,
            a2a_open,
            mail_unread,
            queue_waiting,
            idle_accounts,
            memory_recent,
        }
    }

    /// JSON snapshot used by `buffdeck-msg brain status`.
    pub fn brain_status_json(&self) -> Value {
        let account = self.brain_account_index();
        let tab = brain_tab_for(account);
        let live = self.live.get(tab).and_then(|l| l.as_ref());
        let alive = live.is_some_and(|l| l.session.alive());
        let working = live.is_some_and(|l| l.working && l.session.alive());
        let ctx = self.brain_context();
        let night_left_ms = if self.night_on && self.night_started_ms > 0 {
            (self.night_started_ms + crate::night::NIGHT_MAX_MS - now_ms()).max(0)
        } else {
            0
        };
        let tick_state = self.brain_board_tick_state();
        let tick_gap_ms = adaptive_interval_ms(interval_ms(&self.settings), tick_state);
        json!({
            "tick_state": tick_state.key(),
            "tick_gap_ms": tick_gap_ms,
            "ok": true,
            "enabled": self.settings.brain_enabled,
            "auto": self.settings.brain_auto,
            "account": account,
            "account_label": format!("a{}", account + 1),
            "account_name": self.brain_profile_name(account),
            "tab_index": tab,
            "tab": self.tab_name(tab),
            "alive": alive,
            "working": working,
            "away": self.brain_away,
            "sleeping": self.brain_sleeping,
            "night": self.night_on,
            "pending": self.brain_pending.len(),
            "ticks": self.brain_ticks,
            "last_prompt_ms": self.brain_last_prompt_ms,
            "note": self.brain_last_note,
            "tasks_pending": ctx.tasks_pending,
            "tasks_claimed": ctx.tasks_claimed,
            "next_task": ctx.next_task,
            "mail_unread": ctx.mail_unread,
            "queue_waiting": ctx.queue_waiting,
            "idle_accounts": ctx.idle_accounts,
            "night_left_ms": night_left_ms,
            "auto_dispatch": self.settings.auto_dispatch,
            "night_schedule_start": self.settings.night_schedule_start,
            "night_schedule_end": self.settings.night_schedule_end,
            "failover_count": self.brain_failover_count,
            "night_end_reason": self.night_end_reason,
        })
    }

    pub(crate) fn publish_brain_status(&self) {
        self.control.set_brain_status(self.brain_status_json());
        self.publish_autonomy_status();
    }

    pub fn open_brain_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.brain_open = true;
        self.focus_input("braintell", window, cx);
        cx.notify();
    }

    pub fn close_brain_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.brain_open = false;
        self.clear_input("braintell");
        window.focus(&self.focus_root, cx);
        cx.notify();
    }

    /// Refuse a logged-out account with one clear toast and note.
    fn brain_require_login(&mut self, account: usize, cx: &mut Context<Self>) -> bool {
        if let Some(reason) = self.account_block_reason(account) {
            self.toast(reason.clone(), pal().amber);
            self.brain_last_note = reason.clone();
            bd_log!(info, "brain", "blocked: {}", reason);
            self.publish_brain_status();
            cx.notify();
            return false;
        }
        if self.profiles.get(account).is_some_and(|p| p.logged_in) {
            return true;
        }
        let msg = format!(
            "{} is not signed in. Sign in first, or pick another account.",
            self.brain_profile_name(account)
        );
        self.toast(msg.clone(), pal().amber);
        self.brain_last_note = msg.clone();
        bd_log!(info, "brain", "blocked: {}", msg);
        self.publish_brain_status();
        cx.notify();
        false
    }

    /// Replace a dead brain-tab session without turning away mode off or
    /// dropping its queued prompts (hand closing the brain chat still turns
    /// away mode off and clears the queue in `close_session`).
    fn brain_clear_dead_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        let keep_away = self.brain_away;
        let keep_sleeping = self.brain_sleeping;
        let keep_ticks = self.brain_ticks;
        let keep_auto = self.brain_auto_started;
        self.close_session_keep_queue(tab, cx);
        if self.settings.brain_enabled && self.is_brain_tab(tab) {
            self.brain_away = keep_away;
            self.brain_sleeping = keep_sleeping;
            self.brain_ticks = keep_ticks;
            self.brain_auto_started = keep_auto;
        }
    }

    /// Enable the brain for `account` as a manual account choice.
    pub fn brain_enable(&mut self, account: usize, cx: &mut Context<Self>) -> bool {
        self.brain_enable_mode(account, false, cx)
    }

    /// Enable the brain on the signed-in account with the most free usage today
    /// (lowest prompt tokens used today). Auto stays set until a manual pick.
    pub fn brain_enable_auto(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(account) = self.brain_auto_candidate() else {
            let msg = "Sign in to at least one account before enabling the brain.".to_string();
            self.toast(msg.clone(), pal().amber);
            self.brain_last_note = msg;
            self.publish_brain_status();
            cx.notify();
            return false;
        };
        if !self.brain_enable_mode(account, true, cx) {
            return false;
        }
        let used = crate::stats::today_tokens_by_slot(&self.chats)
            .get(account)
            .copied()
            .unwrap_or(0);
        self.brain_last_note = format!(
            "Brain enabled for {} (auto: lowest usage today, {} tokens)",
            self.brain_profile_name(account),
            crate::util::fmt_k(used)
        );
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Enable the brain for `account`. Refuses when the reserved chat tab
    /// already runs another chat in a different folder (that work is kept).
    fn brain_enable_mode(&mut self, account: usize, auto: bool, cx: &mut Context<Self>) -> bool {
        let account = account.min(MAX_PROFILES - 1);
        if !self.brain_require_login(account, cx) {
            return false;
        }
        let tab = brain_tab_for(account);
        let office = office_dir();
        let office_s = office.to_string_lossy().to_string();
        let same = self.settings.brain_enabled && self.settings.brain_account == account;
        if !same
            && let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
            && live.session.alive()
            && !same_folder(&live.cwd, &office_s)
        {
            let msg = format!(
                "{} has another chat running ({}). Close that chat first, or pick another account.",
                self.tab_name(tab),
                crate::stats::shorten_path(&live.cwd)
            );
            self.toast(msg.clone(), pal().amber);
            self.brain_last_note = msg.clone();
            bd_log!(info, "brain", "could not enable: {}", msg);
            cx.notify();
            return false;
        }
        let old_tab = brain_tab_for(self.brain_account_index());
        if old_tab != tab {
            self.brain_away = false;
            self.brain_sleeping = false;
            // Keep user instructions across an account switch or failover;
            // away ticks are tied to the old session and are dropped.
            self.brain_pending
                .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
            self.brain_ticks = 0;
            self.brain_auto_started = false;
            self.brain_next_tick_ms = 0;
        }
        // A dead brain chat is replaced on the next start.
        if let Some(sess) = self.sessions.get(tab).and_then(|s| s.as_ref())
            && !sess.alive()
        {
            self.brain_clear_dead_tab(tab, cx);
        }
        ensure_office();
        self.settings.brain_enabled = true;
        self.settings.brain_account = account;
        self.settings.brain_auto = auto;
        self.save_settings();
        let name = self.brain_profile_name(account);
        self.brain_last_note = format!("Brain enabled for {}", name);
        bd_log!(
            info,
            "brain",
            "enabled for a{} ({})",
            account + 1,
            self.tab_name(tab)
        );
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Turn the brain off. The brain chat tab stays open as a normal chat.
    pub fn brain_disable(&mut self, cx: &mut Context<Self>) {
        let was = self.settings.brain_enabled;
        self.settings.brain_enabled = false;
        self.settings.brain_auto = false;
        self.save_settings();
        self.brain_away = false;
        self.brain_sleeping = false;
        self.brain_pending.clear();
        self.brain_ticks = 0;
        self.brain_auto_started = false;
        self.brain_failover_count = 0;
        self.brain_next_tick_ms = 0;
        self.brain_last_note = "Brain off".into();
        self.autonomy_mark_off("Brain turned off");
        if was {
            bd_log!(info, "brain", "disabled");
        }
        self.publish_brain_status();
        cx.notify();
    }

    /// Select the brain account from the dialog (switches a running brain).
    pub fn brain_select_account(&mut self, account: usize, cx: &mut Context<Self>) {
        let account = account.min(MAX_PROFILES - 1);
        if !self.brain_require_login(account, cx) {
            return;
        }
        self.settings.brain_auto = false;
        if self.settings.brain_enabled {
            let _ = self.brain_enable(account, cx);
            return;
        }
        self.settings.brain_account = account;
        self.save_settings();
        self.brain_last_note = format!("Brain account: {}", self.brain_profile_name(account));
        self.publish_brain_status();
        cx.notify();
    }

    /// Make sure the brain chat runs in the brain folder, starting it when
    /// needed. Returns false (with a toast) when the tab is busy with another chat.
    pub fn brain_open_chat(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) -> bool {
        let account = self.brain_account_index();
        if !self.brain_require_login(account, cx) {
            return false;
        }
        if !self.settings.brain_enabled && !self.brain_enable(account, cx) {
            return false;
        }
        let tab = brain_tab_for(account);
        let office = ensure_office();
        let office_s = office.to_string_lossy().to_string();
        if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref()) {
            if live.session.alive() {
                if !same_folder(&live.cwd, &office_s) {
                    let msg = format!(
                        "{} has another chat running ({}). Close that chat first, or pick another account.",
                        self.tab_name(tab),
                        crate::stats::shorten_path(&live.cwd)
                    );
                    self.toast(msg.clone(), pal().amber);
                    self.brain_last_note = msg;
                    self.publish_brain_status();
                    cx.notify();
                    return false;
                }
                self.brain_auto_started = true;
                match window {
                    Some(window) => {
                        self.active_tab = Some(tab);
                        self.account_last_tab[account] = tab;
                        self.activate_tab(tab, window, cx);
                    }
                    None => {
                        self.active_tab = Some(tab);
                        self.account_last_tab[account] = tab;
                        self.nav = Nav::Deck;
                        cx.notify();
                    }
                }
                return true;
            }
            self.brain_clear_dead_tab(tab, cx);
        } else if self.sessions.get(tab).and_then(|s| s.as_ref()).is_some() {
            self.brain_clear_dead_tab(tab, cx);
        }
        let focus = window.is_some();
        let ok = self.spawn_session_in(tab, None, Some(&office_s), focus, window, cx);
        if ok {
            self.brain_auto_started = true;
            self.brain_last_note = "Brain chat started".into();
            bd_log!(
                info,
                "brain",
                "started brain chat {} in {}",
                self.tab_name(tab),
                office_s
            );
        }
        self.publish_brain_status();
        cx.notify();
        ok
    }

    /// Turn away mode on or off. Turning it on enables the brain first.
    pub fn brain_set_away(&mut self, on: bool, cx: &mut Context<Self>) -> bool {
        if on {
            let account = self.brain_account_index();
            let fb_login_ok = self.settings.account_on(account)
                && !self.settings.account_locked(account)
                && self.profiles.get(account).is_some_and(|p| p.logged_in);
            if (!self.freebuff_auto_allowed() || !fb_login_ok) && self.provider_auto_available() {
                // Workers-only away: enabled non-Freebuff providers take the
                // ready tasks through the worker queue. Freebuff stays manual
                // and the Freebuff brain flag is cleared so no brain loop runs.
                if !self.settings.auto_dispatch || self.settings.brain_enabled {
                    self.settings.auto_dispatch = true;
                    self.settings.brain_enabled = false;
                    self.save_settings();
                }
                self.brain_away = true;
                self.brain_sleeping = false;
                self.brain_ticks = 0;
                self.brain_auto_started = false;
                self.brain_next_tick_ms = 0;
                self.brain_pending
                    .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
                self.brain_last_note = "Away mode on: enabled non-Freebuff workers take tasks (Freebuff automation stays off)".into();
                bd_log!(
                    info,
                    "brain",
                    "away mode on (non-Freebuff workers only; Freebuff automation off)"
                );
                self.toast(
                    "Away mode ON. Enabled non-Freebuff workers take tasks; Freebuff stays manual.",
                    pal().lime,
                );
                self.publish_brain_status();
                cx.notify();
                return true;
            }
            if !self.freebuff_auto_allowed() {
                let msg = self.freebuff_auto_block_message().to_string();
                self.brain_last_note = msg.clone();
                self.toast(msg, pal().amber);
                cx.notify();
                return false;
            }
            let account = self.brain_account_index();
            if !self.brain_require_login(account, cx) {
                return false;
            }
            let was_enabled = self.settings.brain_enabled;
            if !was_enabled && !self.brain_enable(account, cx) {
                return false;
            }
            let tab = brain_tab_for(account);
            let office_s = office_dir().to_string_lossy().to_string();
            if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
                && live.session.alive()
                && !same_folder(&live.cwd, &office_s)
            {
                let msg = format!(
                    "{} has another chat running ({}). Close that chat first, or pick another account.",
                    self.tab_name(tab),
                    crate::stats::shorten_path(&live.cwd)
                );
                self.toast(msg.clone(), pal().amber);
                self.brain_last_note = msg.clone();
                bd_log!(info, "brain", "could not turn away mode on: {}", msg);
                cx.notify();
                return false;
            }
            self.brain_away = true;
            self.brain_sleeping = false;
            self.brain_ticks = 0;
            self.brain_auto_started =
                self.live
                    .get(tab)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| {
                        l.session.alive() && same_folder(&l.cwd, &office_dir().to_string_lossy())
                    });
            self.brain_next_tick_ms = now_ms() + 700;
            self.brain_pending
                .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
            self.brain_last_note = "Away mode on: the brain works while you are gone".into();
            bd_log!(info, "brain", "away mode on");
            self.toast("Away mode ON. The brain takes over.", pal().lime);
        } else {
            self.brain_away = false;
            self.brain_sleeping = false;
            self.brain_auto_started = false;
            self.brain_failover_count = 0;
            self.brain_next_tick_ms = 0;
            self.brain_pending
                .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
            self.brain_last_note = "Away mode off".into();
            self.autonomy_mark_off("Away mode off");
            if self.settings.brain_enabled {
                bd_log!(info, "brain", "away mode off");
            }
        }
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Signed-in accounts with no working chat, as `aN` labels. The enabled
    /// brain account is not a worker and is skipped.
    pub(crate) fn idle_account_labels(&self) -> Vec<String> {
        let brain = self.brain_account_index();
        let mut out = Vec::new();
        for a in 0..MAX_PROFILES {
            if self.settings.brain_enabled && a == brain {
                continue;
            }
            if !self.settings.account_on(a)
                || self.settings.account_locked(a)
                || !self.profiles.get(a).is_some_and(|p| p.logged_in)
            {
                continue;
            }
            let busy = account_tabs(a).any(|t| {
                self.live
                    .get(t)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.session.alive() && l.working)
            });
            if !busy {
                out.push(format!("a{}", a + 1));
            }
        }
        out
    }

    /// True when the local account named by a task owner label (`a1`..`a4`) has
    /// a live working chat. Free-form owners count as not busy.
    pub fn account_busy(&self, owner: &str) -> bool {
        let Some(slot) = crate::mail::parse_slot(owner) else {
            // Non-Freebuff worker tasks stay busy while that provider PTY is alive.
            let owner = owner.trim();
            if let Some((idx, _)) = self
                .settings
                .provider_slots
                .iter()
                .enumerate()
                .find(|(_, s)| s.provider.alias() == owner)
            {
                return self
                    .wb_ui
                    .sessions
                    .get(idx)
                    .and_then(|s| s.as_ref())
                    .is_some_and(|r| r.session.alive());
            }
            return false;
        };
        account_tabs(slot).any(|t| {
            self.live
                .get(t)
                .and_then(|l| l.as_ref())
                .is_some_and(|l| l.session.alive() && l.working)
        })
    }

    /// Reclaim tasks whose claim lease expired and whose owner is not working.
    /// Runs at most every 30 seconds. Returns true when a task changed state.
    pub fn tick_task_lease(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        if self.task_lease_check_ms != 0 && now - self.task_lease_check_ms < 30_000 {
            return false;
        }
        self.task_lease_check_ms = now;
        let changed =
            crate::autopilot::reclaim_stale(now, crate::autopilot::TASK_LEASE_MS, &|who| {
                self.account_busy(who)
            });
        if changed.is_empty() {
            return false;
        }
        // AM7: a task that lost its lease after using all tries gets one capped
        // recovery pass per local day, like a task that exhausted verify.
        let mut reclaimed_recovered = 0usize;
        for t in &changed {
            if t.status == "failed"
                && crate::autonomy::recover_failed_task(t, now, "lease expired after all tries")
                    .is_some()
            {
                reclaimed_recovered += 1;
            }
        }
        let n = changed.len();
        let last = changed
            .last()
            .map(|t| format!("{} ({})", t.id, t.status))
            .unwrap_or_default();
        let msg = if reclaimed_recovered > 0 {
            format!(
                "Reclaimed {} stale task(s): {} · recovered {}",
                n, last, reclaimed_recovered
            )
        } else {
            format!("Reclaimed {} stale task(s): {}", n, last)
        };
        self.brain_last_note = msg.clone();
        bd_log!(info, "brain", "{}", msg);
        self.toast(msg, pal().amber);
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Away/night auto-dispatch: BuffDeck sends the next pending task to an
    /// idle signed-in Freebuff account (only when Freebuff automation is
    /// allowed) or an idle enabled non-Freebuff worker slot. Freebuff
    /// automation stays off unless both acknowledgements are on; provider
    /// tasks go through the durable worker queue. Skips tasks that used all
    /// their tries. Returns true when a task was dispatched.
    pub fn tick_auto_dispatch(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        // Build loop: run pending verify checks and build transitions even when
        // auto-dispatch or away mode is off. Control throttles and allows one
        // background step at a time.
        let _ = self.control.build_step_in_background();
        if !self.settings.auto_dispatch {
            return false;
        }
        let active = self.brain_away || self.night_on;
        if !active {
            return false;
        }
        if self.settings.a2a_auto_import {
            let _ = self.control.a2a_import_in_background();
        }
        let all_tasks = crate::autopilot::list(None, None);
        let blocked_builds: Vec<String> = crate::build::list(None)
            .into_iter()
            .filter(|b| b.status != "active")
            .map(|b| b.id)
            .collect();
        let pending = all_tasks
            .iter()
            .filter(|t| {
                t.tries < crate::autopilot::MAX_TASK_TRIES
                    && crate::autopilot::is_ready(t, &all_tasks)
                    && (t.build_id.is_empty() || !blocked_builds.contains(&t.build_id))
            })
            .count();
        // AM6 limits: stop before dispatch when the worker or daily cap is
        // reached; the blocker and one-shot toast/log live in autonomy.rs.
        if pending > 0 {
            if self.autonomy_limits_check(now, &all_tasks, cx).is_some() {
                self.auto_dispatch_next_ms = now + 2_000;
                return false;
            }
        } else {
            let _ = self.autonomy_limits_sync(now, &all_tasks);
        }
        // Freebuff needs both acks, an enabled brain, and an idle signed-in
        // account. Non-Freebuff providers only need an enabled, idle slot.
        let idle_fb = if self.settings.brain_enabled && self.freebuff_auto_allowed() {
            self.idle_account_labels().len()
        } else {
            0
        };
        let busy: Vec<String> = all_tasks
            .iter()
            .filter(|t| matches!(t.status.as_str(), "claimed" | "verifying"))
            .map(|t| t.account.clone())
            .collect();
        let provider_ready = crate::worker_queue::pick_auto_worker_for(
            self.settings.workflow_preset,
            &self.settings.provider_slots,
            &busy,
        )
        .is_some();
        let idle = idle_fb + usize::from(provider_ready);
        if !crate::autopilot::auto_dispatch_due(
            now,
            self.auto_dispatch_next_ms,
            pending,
            idle,
            active,
        ) {
            return false;
        }
        let out = self.control.handle_task_dispatch(None);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let task = &out["task"];
            if !task.is_null() {
                // Wait the full gap only after a real dispatch.
                self.auto_dispatch_next_ms = now + AUTO_DISPATCH_GAP_MS;
                let id = task.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                let acct = out.get("account").and_then(|x| x.as_str()).unwrap_or("?");
                let title = task.get("title").and_then(|x| x.as_str()).unwrap_or("");
                self.brain_last_note = format!(
                    "Auto-dispatched {} to {}: {}",
                    id,
                    acct,
                    crate::util::one_line(title, 40)
                );
                bd_log!(info, "brain", "auto-dispatched task {} to {}", id, acct);
                self.toast(
                    format!(
                        "Auto-dispatched {} to {}: {}",
                        id,
                        acct,
                        crate::util::one_line(title, 40)
                    ),
                    pal().lime,
                );
                self.autonomy_note_dispatch(now, cx);
                self.publish_brain_status();
                cx.notify();
                return true;
            }
            self.auto_dispatch_next_ms = now + AUTO_DISPATCH_GAP_MS;
        } else {
            // Short backoff after a skip (busy worker, send error), so a
            // transient failure recovers quickly without a tight loop.
            self.auto_dispatch_next_ms = now + 2_000;
            let err = out
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("dispatch failed");
            bd_log!(info, "brain", "auto-dispatch skipped: {}", err);
        }
        false
    }

    /// Brain dialog: turn auto-dispatch on or off.
    pub fn brain_toggle_auto_dispatch(&mut self, cx: &mut Context<Self>) {
        self.settings.auto_dispatch = !self.settings.auto_dispatch;
        self.save_settings();
        let on = self.settings.auto_dispatch;
        if !on {
            self.autonomy_cap_block.clear();
            self.autonomy_cap_notified.clear();
        }
        let msg = if on {
            "Auto-dispatch ON: away and night mode send tasks to idle accounts"
        } else {
            "Auto-dispatch OFF"
        };
        self.brain_last_note = msg.into();
        bd_log!(
            info,
            "brain",
            "auto-dispatch {}",
            if on { "on" } else { "off" }
        );
        self.toast(msg, if on { pal().lime } else { pal().muted });
        self.publish_brain_status();
        cx.notify();
    }

    /// Counters used to wake a sleeping brain when new work arrives:
    /// (pending tasks, unread mail for the brain account, bus head seq, task +
    /// build revision).
    fn brain_work_snapshot(&self) -> (usize, usize, u64, u64) {
        let account = self.brain_account_index();
        let tasks = crate::autopilot::list(Some("pending"), None).len();
        let mail = crate::mail::unread_counts()
            .get(account)
            .copied()
            .unwrap_or(0);
        let bus = crate::bus::head_seq();
        let rev = crate::autopilot::revision() ^ crate::build::revision().rotate_left(17);
        (tasks, mail, bus, rev)
    }

    /// Pause away ticks (also called by the brain itself).
    pub fn brain_idle(&mut self, cx: &mut Context<Self>) {
        if !self.settings.brain_enabled {
            return;
        }
        let (tasks, mail, bus, rev) = self.brain_work_snapshot();
        self.brain_seen_tasks = tasks;
        self.brain_seen_mail = mail;
        self.brain_seen_rev = rev;
        self.brain_seen_bus = bus;
        self.brain_sleeping = true;
        self.brain_pending
            .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
        if self.night_on {
            self.night_wake_at = now_ms() + crate::night::NIGHT_RECHECK_MS;
            self.brain_last_note = "Brain idle: night mode checks again later".into();
        } else {
            self.brain_last_note = "Brain idle: away ticks paused until woken".into();
        }
        bd_log!(info, "brain", "sleeping (idle)");
        self.publish_brain_status();
        cx.notify();
    }

    /// Wake the brain and allow away ticks again.
    pub fn brain_wake(&mut self, cx: &mut Context<Self>) {
        if !self.settings.brain_enabled {
            return;
        }
        let was = self.brain_sleeping;
        self.brain_sleeping = false;
        if self.brain_away {
            self.brain_next_tick_ms = now_ms() + 500;
        }
        if was {
            self.brain_last_note = "Brain awake".into();
            bd_log!(info, "brain", "woken");
        }
        self.publish_brain_status();
        cx.notify();
    }

    /// Brain dialog: wake a sleeping brain now.
    pub fn brain_wake_now(&mut self, cx: &mut Context<Self>) {
        if !self.settings.brain_enabled {
            self.toast("Brain is off.", pal().muted);
            return;
        }
        self.brain_sleeping = false;
        if self.brain_away {
            self.brain_next_tick_ms = now_ms() + 500;
        }
        self.brain_last_note = "Brain awake".into();
        bd_log!(info, "brain", "woken from the brain dialog");
        self.publish_brain_status();
        self.toast("Brain awake.", pal().lime);
        cx.notify();
    }

    /// Brain dialog: claim the next pending task and send it to the best idle
    /// signed-in account.
    pub fn brain_dispatch_next(&mut self, cx: &mut Context<Self>) {
        // AM6 limits: manual DISPATCH NEXT and RUN NOW follow the same
        // parallel-worker and daily dispatch caps as automatic dispatch.
        let now = now_ms();
        let tasks = crate::autopilot::list(None, None);
        let blocked_builds: Vec<String> = crate::build::list(None)
            .into_iter()
            .filter(|b| b.status != "active")
            .map(|b| b.id)
            .collect();
        let pending_ready = tasks
            .iter()
            .filter(|t| {
                t.status == "pending"
                    && t.tries < crate::autopilot::MAX_TASK_TRIES
                    && crate::autopilot::is_ready(t, &tasks)
                    && (t.build_id.is_empty() || !blocked_builds.contains(&t.build_id))
            })
            .count();
        if pending_ready > 0 {
            if self.autonomy_limits_check(now, &tasks, cx).is_some() {
                self.publish_brain_status();
                cx.notify();
                return;
            }
        } else {
            let _ = self.autonomy_limits_sync(now, &tasks);
        }
        let out = self.control.handle_task_dispatch(None);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let task = &out["task"];
            if task.is_null() {
                self.toast("No pending tasks.", pal().muted);
            } else {
                let id = task.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                let acct = out.get("account").and_then(|x| x.as_str()).unwrap_or("?");
                let title = task.get("title").and_then(|x| x.as_str()).unwrap_or("");
                self.toast(
                    format!(
                        "Dispatched {} to {}: {}",
                        id,
                        acct,
                        crate::util::one_line(title, 40)
                    ),
                    pal().lime,
                );
                self.autonomy_note_dispatch(now, cx);
            }
        } else {
            let err = out
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("dispatch failed");
            self.toast(format!("Task dispatch: {}", err), pal().amber);
        }
        self.publish_brain_status();
        cx.notify();
    }

    /// Send one instruction to the brain chat. With `focus`, the dialog closes
    /// on success and the brain chat is focused; without it the brain starts
    /// quietly and the user stays where they are (CLI calls).
    pub fn brain_ask(
        &mut self,
        raw: &str,
        window: Option<&mut Window>,
        focus: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let text: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        let text = crate::control::truncate_chars(&text, MAX_BRAIN_TEXT_CHARS);
        if text.is_empty() {
            self.toast("Type an instruction for the brain first.", pal().amber);
            cx.notify();
            return false;
        }
        let account = self.brain_account_index();
        if !self.brain_require_login(account, cx) {
            return false;
        }
        if !self.settings.brain_enabled && !self.brain_enable(account, cx) {
            return false;
        }
        let tab = brain_tab_for(account);
        let office = ensure_office();
        let office_s = office.to_string_lossy().to_string();
        if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
            && live.session.alive()
            && !same_folder(&live.cwd, &office_s)
        {
            let msg = format!(
                "{} has another chat running ({}). Close that chat first, or pick another account.",
                self.tab_name(tab),
                crate::stats::shorten_path(&live.cwd)
            );
            self.toast(msg.clone(), pal().amber);
            self.brain_last_note = msg;
            self.publish_brain_status();
            cx.notify();
            return false;
        }
        let need_start = !self
            .live
            .get(tab)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.session.alive());
        if focus && window.is_some() {
            if need_start {
                if !self.brain_open_chat(window, cx) {
                    return false;
                }
            } else {
                self.brain_open_chat(None, cx);
            }
            self.brain_open = false;
        } else if need_start && !self.brain_open_chat(None, cx) {
            return false;
        }
        self.brain_sleeping = false;
        self.brain_pending.push_back(BrainQueued {
            prompt: BrainPrompt::User(text),
            at_ms: now_ms(),
        });
        self.brain_last_note = format!(
            "Instruction queued for {}",
            self.brain_profile_name(account)
        );
        bd_log!(
            info,
            "brain",
            "queued a user instruction (pending: {})",
            self.brain_pending.len()
        );
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Ask the brain account to shape a rough draft into queued prompts for
    /// `tab`. The brain adds them itself with `buffdeck-msg queue add --tab N`.
    pub fn prompt_assist_for(&mut self, tab: usize, draft: &str, cx: &mut Context<Self>) -> bool {
        let tab = tab.min(crate::config::MAX_CHAT_TABS - 1);
        let text = draft.trim();
        if text.is_empty() {
            self.toast(
                "Type a rough prompt first, then click AI ASSIST.",
                pal().amber,
            );
            cx.notify();
            return false;
        }
        let tab_label = self.tab_name(tab);
        let instruction = prompt_assist_instruction(&tab_label, tab + 1, text);
        if !self.brain_ask(&instruction, None, false, cx) {
            return false;
        }
        let account = self.brain_account_index();
        bd_log!(
            info,
            "brain",
            "prompt assist requested for {} ({})",
            tab_label,
            self.brain_profile_name(account)
        );
        self.toast(
            format!(
                "AI assistant ({}) is shaping your draft into queued prompts for {}.",
                self.brain_profile_name(account),
                tab_label
            ),
            pal().violet,
        );
        cx.notify();
        true
    }

    /// Dialog submit: read the brain box, tell the brain, close the dialog.
    pub fn brain_tell_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input_text("braintell").trim().to_string();
        if text.is_empty() {
            self.toast("Type an instruction for the brain first.", pal().amber);
            cx.notify();
            return;
        }
        if self.brain_ask(&text, Some(window), true, cx) {
            self.clear_input("braintell");
            self.brain_open = false;
            let tab = brain_tab_for(self.brain_account_index());
            self.focus_terminal(tab, window, cx);
            self.toast(
                format!(
                    "Told the brain ({}). Watch it work in the brain chat.",
                    self.brain_profile_name(self.brain_account_index())
                ),
                pal().cyan,
            );
            cx.notify();
        }
    }

    /// Run brain commands sent by `buffdeck-msg brain ...` from the app tick.
    /// Switch the brain to another signed-in idle account after a quota or
    /// login failure, keeping away/night mode going. Limited to
    /// `BRAIN_MAX_FAILOVERS` per away session. Returns true on success.
    fn brain_failover(&mut self, reason: &str, cx: &mut Context<Self>) -> bool {
        if self.brain_failover_count >= BRAIN_MAX_FAILOVERS {
            return false;
        }
        let failed = self.brain_account_index();
        let today = crate::stats::today_tokens_by_slot(&self.chats);
        let cands: Vec<(usize, bool, bool, u64)> = (0..MAX_PROFILES)
            .map(|a| {
                let logged = self.settings.account_on(a)
                    && !self.settings.account_locked(a)
                    && self.profiles.get(a).is_some_and(|p| p.logged_in);
                let busy = account_tabs(a).any(|t| {
                    self.live
                        .get(t)
                        .and_then(|l| l.as_ref())
                        .is_some_and(|l| l.session.alive() && l.working)
                });
                (a, logged, busy, today.get(a).copied().unwrap_or(0))
            })
            .collect();
        let Some(next) = pick_failover_account(failed, &cands) else {
            return false;
        };
        let was_night = self.night_on;
        let was_away = self.brain_away;
        if !self.brain_enable_mode(next, true, cx) {
            return false;
        }
        self.brain_failover_count += 1;
        self.brain_away = was_away || was_night;
        self.brain_sleeping = false;
        self.brain_ticks = 0;
        self.brain_quota_hits = 0;
        self.brain_next_tick_ms = now_ms() + 500;
        let msg = format!(
            "Brain failover: a{} -> a{} ({}). {} is the brain now.",
            failed + 1,
            next + 1,
            reason,
            self.brain_profile_name(next)
        );
        self.brain_last_note = msg.clone();
        bd_log!(
            info,
            "brain",
            "failover a{} -> a{}: {}",
            failed + 1,
            next + 1,
            reason
        );
        let _ = crate::memory::add(
            "status",
            "",
            "buffdeck",
            &format!(
                "brain failover a{} -> a{}: {}",
                failed + 1,
                next + 1,
                reason
            ),
            now_ms(),
        );
        self.toast(msg, pal().amber);
        let cont = format!(
            "[BuffDeck brain failover] The previous brain (a{}) stopped: {}. You are the brain now. Read MORNING.md and the task list, then continue the work. Keep this reply short.",
            failed + 1,
            reason
        );
        self.brain_ask(&cont, None, false, cx);
        self.publish_brain_status();
        cx.notify();
        true
    }

    pub fn handle_brain_commands(&mut self, cx: &mut Context<Self>) {
        for cmd in self.control.take_brain_commands() {
            let action = cmd
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            match action.as_str() {
                "on" | "enable" => {
                    if cmd.get("account").and_then(|v| v.as_str()) == Some("auto") {
                        if self.brain_enable_auto(cx) {
                            let account = self.brain_account_index();
                            self.toast(
                                format!(
                                    "Brain enabled on {} (auto: lowest usage today).",
                                    self.brain_profile_name(account)
                                ),
                                pal().lime,
                            );
                        }
                        continue;
                    }
                    let account = cmd
                        .get("account")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as usize)
                        .unwrap_or_else(|| self.brain_account_index());
                    if account >= MAX_PROFILES {
                        self.brain_last_note = "Brain account out of range".into();
                        continue;
                    }
                    if self.brain_enable(account, cx) {
                        self.toast(
                            format!(
                                "Brain enabled for {} ({}).",
                                self.brain_profile_name(account),
                                self.tab_name(brain_tab_for(account))
                            ),
                            pal().lime,
                        );
                    }
                }
                "off" | "disable" => {
                    self.brain_disable(cx);
                    if self.night_on {
                        self.night_stop("brain off", cx);
                    }
                    self.toast("Brain off.", pal().muted);
                }
                "night" => {
                    let on = cmd.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
                    self.night_set(on, cx);
                }
                "night-schedule" => {
                    let start = cmd
                        .get("start")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let end = cmd
                        .get("end")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let both = !start.is_empty() && !end.is_empty();
                    if both && crate::night::parse_schedule(&start, &end).is_none() {
                        let msg = format!(
                            "Night schedule not saved: use two different HH:MM times (got '{}' '{}')",
                            start, end
                        );
                        self.brain_last_note = msg.clone();
                        bd_log!(info, "night", "{}", msg);
                        self.toast(msg, pal().amber);
                        self.publish_brain_status();
                        cx.notify();
                        continue;
                    }
                    self.settings.night_schedule_start = start.clone();
                    self.settings.night_schedule_end = end.clone();
                    self.save_settings();
                    self.night_sched_try_ms = 0;
                    let msg = if start.is_empty() || end.is_empty() {
                        "Night schedule off".to_string()
                    } else {
                        format!("Night schedule: {} → {} (local time)", start, end)
                    };
                    self.brain_last_note = msg.clone();
                    bd_log!(info, "night", "{}", msg);
                    self.toast(msg, pal().cyan);
                    self.publish_brain_status();
                    cx.notify();
                }
                "autodispatch" => {
                    let on = cmd.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
                    self.settings.auto_dispatch = on;
                    self.save_settings();
                    let msg = if on {
                        "Auto-dispatch ON"
                    } else {
                        "Auto-dispatch OFF"
                    };
                    self.brain_last_note = msg.into();
                    bd_log!(info, "brain", "{}", msg);
                    self.toast(msg, if on { pal().lime } else { pal().muted });
                    self.publish_brain_status();
                    cx.notify();
                }
                "away" => {
                    let on = cmd.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
                    self.brain_set_away(on, cx);
                    if !on {
                        self.toast("Away mode OFF.", pal().muted);
                    }
                }
                "ask" | "tell" => {
                    let text = cmd.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    if self.brain_ask(text, None, false, cx) {
                        self.toast(
                            format!(
                                "Sent to the brain ({}).",
                                self.brain_profile_name(self.brain_account_index())
                            ),
                            pal().cyan,
                        );
                    }
                }
                "start" | "open" => {
                    if self.brain_open_chat(None, cx) {
                        self.toast(
                            format!(
                                "Brain chat ready: {}.",
                                self.tab_name(brain_tab_for(self.brain_account_index()))
                            ),
                            pal().cyan,
                        );
                    }
                }
                "idle" | "sleep" => self.brain_idle(cx),
                "wake" => self.brain_wake(cx),
                other => {
                    self.brain_last_note = format!("Unknown brain command: {}", other);
                    bd_log!(info, "brain", "unknown command '{}'", other);
                }
            }
        }
    }

    /// Tick work for the brain: away ticks and prompt delivery. Cheap when the
    /// brain is off (a few bool checks and a small status publish).
    /// Merged board state for adaptive gaps: local tasks plus cached remote
    /// tasks from paired PCs, so the gap matches what the board shows.
    fn brain_board_tick_state(&self) -> BrainTickState {
        let local = crate::autopilot::list(None, None);
        let remote = crate::autonomy::remote_tasks();
        board_tick_state_merged(&local, &remote)
    }

    /// AM-B3: adapt the away-tick gap to board activity (quiet 4x, verifying
    /// half, active base). The quota guard and wake paths are unchanged.
    fn brain_adaptive_gap(&self, base_ms: i64) -> i64 {
        adaptive_interval_ms(base_ms, self.brain_board_tick_state())
    }

    pub fn tick_brain(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        if !self.brain_away {
            self.brain_quota_hits = 0;
        }
        if !self.settings.brain_enabled {
            // With no brain account, away mode can still run enabled
            // non-Freebuff worker auto-dispatch. Without that, clear it.
            let workers_away =
                self.brain_away && self.settings.auto_dispatch && self.provider_auto_available();
            if !workers_away {
                if self.brain_away || self.brain_sleeping || !self.brain_pending.is_empty() {
                    self.brain_away = false;
                    self.brain_sleeping = false;
                    self.brain_pending.clear();
                    changed = true;
                }
                if self.autonomy_on {
                    self.autonomy_mark_off("Brain turned off");
                    changed = true;
                }
            } else if self.brain_sleeping || !self.brain_pending.is_empty() {
                self.brain_sleeping = false;
                self.brain_pending.clear();
                changed = true;
            }
            return self.finish_brain_tick(now, changed, cx);
        }
        if !self.freebuff_auto_allowed() {
            // Freebuff automation is off: never start or type into the brain
            // chat. Keep workers-only away alive when a provider is enabled.
            let workers_away =
                self.brain_away && self.settings.auto_dispatch && self.provider_auto_available();
            if !workers_away {
                if self.brain_away || self.brain_sleeping || !self.brain_pending.is_empty() {
                    self.brain_away = false;
                    self.brain_sleeping = false;
                    self.brain_pending.clear();
                    changed = true;
                }
                if self.autonomy_on {
                    self.autonomy_mark_off("Freebuff automation is off");
                    changed = true;
                }
            } else if self.brain_sleeping || !self.brain_pending.is_empty() {
                self.brain_sleeping = false;
                self.brain_pending.clear();
                changed = true;
            }
            return self.finish_brain_tick(now, changed, cx);
        }
        let account = self.brain_account_index();
        let tab = brain_tab_for(account);
        let interval = interval_ms(&self.settings);
        let tab_alive = self
            .live
            .get(tab)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.session.alive());
        let tab_has_session = self.sessions.get(tab).and_then(|s| s.as_ref()).is_some();

        // Quota guard: when the brain screen shows a quota or rate-limit error
        // on two ticks in a row, stop away and night ticks instead of retrying
        // in a loop. A user instruction still wakes the brain.
        if self.brain_away && tab_alive {
            let quota = self
                .live
                .get(tab)
                .and_then(|l| l.as_ref())
                .map(|l| l.snapshot.text.as_str())
                .and_then(quota_error_in);
            if let Some(reason) = quota {
                // Keep task dispatch off this account while the quota cools down.
                let slot = self.brain_account_index();
                self.control
                    .set_quota_paused(slot, now_ms() + crate::control::QUOTA_PAUSE_MS);
                self.brain_quota_hits += 1;
                if self.brain_quota_hits >= 2 {
                    // First try another signed-in account; stop only when none
                    // is left (or the failover budget is used). After a
                    // failover the brain tab changed, so stop this tick instead
                    // of delivering to the old, quota-limited tab.
                    if self.brain_failover(reason, cx) {
                        return self.finish_brain_tick(now, true, cx);
                    } else {
                        self.brain_away = false;
                        self.brain_sleeping = false;
                        self.brain_auto_started = false;
                        self.brain_next_tick_ms = 0;
                        self.brain_pending
                            .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
                        self.brain_last_note = format!("Brain paused: {} (quota guard)", reason);
                        bd_log!(info, "brain", "paused away/night ticks: {}", reason);
                        self.toast(
                            format!("Brain paused: {}. Away mode is off.", reason),
                            pal().amber,
                        );
                        if self.night_on {
                            self.night_stop("quota guard", cx);
                        }
                        changed = true;
                    }
                }
            } else {
                self.brain_quota_hits = 0;
            }
        }

        // Auto-wake: a sleeping brain wakes when new work arrives (a pending
        // task, unread mail for its account, or a new bus message).
        if self.brain_away && self.brain_sleeping {
            let (tasks, mail, bus, rev) = self.brain_work_snapshot();
            if let Some(reason) = wake_reason(
                tasks,
                mail,
                bus,
                self.brain_seen_tasks,
                self.brain_seen_mail,
                self.brain_seen_bus,
                rev,
                self.brain_seen_rev,
            ) {
                self.brain_sleeping = false;
                self.brain_next_tick_ms = now + 500;
                self.brain_last_note = format!("Brain woken: {}", reason);
                bd_log!(info, "brain", "woken by {}", reason);
                changed = true;
            }
        }

        // AM-B3: new active work pulls a long quiet gap forward to the active
        // or verifying gap, so a queued task is not left waiting hours.
        if self.brain_away && !self.brain_sleeping && self.brain_pending.is_empty() {
            let state = self.brain_board_tick_state();
            if state != BrainTickState::Quiet {
                let gap = adaptive_interval_ms(interval, state);
                let target = now + gap;
                if self.brain_next_tick_ms > target {
                    self.brain_next_tick_ms = target;
                    bd_log!(
                        info,
                        "brain",
                        "tick gap shortened to {} ms ({})",
                        gap,
                        state.key()
                    );
                    changed = true;
                }
            }
        }

        // A brain chat that ends while away turns away mode off (no restart
        // loop), except in night mode: there BuffDeck restarts it a few times
        // so one crash does not stop the whole night.
        if self.brain_away && !tab_alive && self.brain_auto_started && tab_has_session {
            if self.night_on && self.night_restarts < crate::night::NIGHT_MAX_RESTARTS {
                self.night_restarts += 1;
                let n = self.night_restarts;
                self.brain_clear_dead_tab(tab, cx);
                self.brain_auto_started = false;
                self.brain_sleeping = false;
                self.brain_ticks = 0;
                self.brain_quota_hits = 0;
                self.brain_pending
                    .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
                self.brain_last_note = format!(
                    "Night mode: restarting the brain chat ({}/{})",
                    n,
                    crate::night::NIGHT_MAX_RESTARTS
                );
                bd_log!(
                    info,
                    "brain",
                    "night mode: brain chat ended; restart {}/{}",
                    n,
                    crate::night::NIGHT_MAX_RESTARTS
                );
                changed = true;
            } else {
                self.brain_away = false;
                self.brain_sleeping = false;
                self.brain_auto_started = false;
                self.brain_next_tick_ms = 0;
                self.brain_pending
                    .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
                self.brain_last_note = "Brain chat ended; away mode off".into();
                bd_log!(info, "brain", "away mode off: brain chat ended");
                if self.night_on {
                    self.night_stop("brain chat ended", cx);
                }
                changed = true;
            }
        }

        // Away mode: start (or restart a dead) brain chat quietly once per away
        // session. Never while the brain is sleeping.
        if self.brain_away && !self.brain_sleeping && !tab_alive && !self.brain_auto_started {
            let office = ensure_office();
            let office_s = office.to_string_lossy().to_string();
            if config::cli_installed() {
                if tab_has_session {
                    self.brain_clear_dead_tab(tab, cx);
                }
                self.brain_auto_started = true;
                if self.spawn_session_in(tab, None, Some(&office_s), false, None, cx) {
                    self.brain_last_note = "Brain chat started for away mode".into();
                    bd_log!(
                        info,
                        "brain",
                        "started brain chat {} for away mode",
                        self.tab_name(tab)
                    );
                    changed = true;
                } else {
                    self.brain_last_note = "Could not start the brain chat".into();
                }
            } else {
                self.brain_last_note = "Freebuff CLI not found; cannot start the brain chat".into();
            }
        }

        // Away heartbeat: queue one tick when the brain is alive, idle and ready
        // for a new turn, and no other prompt is waiting.
        if self.brain_away
            && !self.brain_sleeping
            && self.brain_pending.is_empty()
            && now >= self.brain_next_tick_ms
        {
            let office_s = office_dir().to_string_lossy().to_string();
            let ready = self
                .live
                .get(tab)
                .and_then(|l| l.as_ref())
                .is_some_and(|l| {
                    if !l.session.alive() || l.working || l.login_screen {
                        return false;
                    }
                    if !same_folder(&l.cwd, &office_s) {
                        return false;
                    }
                    l.model.is_some()
                        || l.chat_title.is_some()
                        || l.chat.as_ref().map(|c| c.messages > 0).unwrap_or(false)
                });
            if ready {
                self.brain_pending.push_back(BrainQueued {
                    prompt: BrainPrompt::AwayTick,
                    at_ms: now,
                });
                let gap = self.brain_adaptive_gap(interval);
                self.brain_next_tick_ms = now + gap;
                bd_log!(info, "brain", "away tick queued; next gap {} ms", gap);
                // A working brain means the night-restart budget can reset.
                if self.night_on {
                    self.night_restarts = 0;
                }
                changed = true;
            }
        }

        // The tab's own prompt queue has priority over brain prompts. While a
        // queued prompt is in flight, or ready queued prompts have not drained
        // yet, do not type a brain instruction or away tick into the same tab.
        if self.settings.queue_enabled
            && self
                .prompt_queues
                .get(tab)
                .is_some_and(crate::queue::PromptQueue::blocks_brain)
        {
            return self.finish_brain_tick(now, changed, cx);
        }

        // Deliver the oldest queued prompt when the CLI is ready and idle.
        if !self.brain_pending.is_empty() {
            let Some(front) = self.brain_pending.front().cloned() else {
                return self.finish_brain_tick(now, changed, cx);
            };
            let Some(sess) = self.sessions.get(tab).and_then(|s| s.clone()) else {
                if now - front.at_ms > 20_000 {
                    self.brain_pending.pop_front();
                    self.brain_last_note =
                        "Brain prompt dropped: the brain chat did not start".into();
                    bd_log!(info, "brain", "dropped prompt: no brain chat");
                    changed = true;
                }
                return self.finish_brain_tick(now, changed, cx);
            };
            if !sess.alive() {
                if now - sess.started_at > 5000 {
                    self.brain_pending.pop_front();
                    self.brain_last_note = "Brain prompt dropped: the brain chat ended".into();
                    bd_log!(info, "brain", "dropped prompt: brain chat ended");
                    changed = true;
                }
                return self.finish_brain_tick(now, changed, cx);
            }
            let Some(live) = self.live.get(tab).and_then(|l| l.as_ref()) else {
                return self.finish_brain_tick(now, changed, cx);
            };
            if live.working {
                return self.finish_brain_tick(now, changed, cx);
            }
            let office_s = office_dir().to_string_lossy().to_string();
            if !same_folder(&live.cwd, &office_s) {
                // The reserved tab shows another chat: never type into it.
                self.brain_pending.pop_front();
                self.brain_last_note =
                    "Brain prompt dropped: the brain chat tab runs another chat".into();
                bd_log!(info, "brain", "dropped prompt: brain tab has another chat");
                changed = true;
                return self.finish_brain_tick(now, changed, cx);
            }
            let has_ui = live.model.is_some()
                || live.chat_title.is_some()
                || live.chat.as_ref().map(|c| c.messages > 0).unwrap_or(false);
            let phase = crate::control::TabPhase::Live {
                age_ms: now - sess.started_at,
                login_screen: live.login_screen,
                has_ui,
                silent_for_ms: now - live.last_bytes_time,
                since_last_inject_ms: now - live.last_inject_at,
            };
            match crate::control::delivery_action(phase) {
                crate::control::InjectAction::Send => {
                    let ctx = self.brain_context();
                    let tick_no = self.brain_ticks + 1;
                    let text = build_prompt(&front.prompt, &ctx, tick_no);
                    sess.send_text(&text);
                    sess.write_bytes(b"\r");
                    if let Some(l) = self.live.get_mut(tab).and_then(|l| l.as_mut()) {
                        l.last_activity_at = now;
                        l.last_inject_at = now;
                    }
                    self.brain_last_prompt_ms = now;
                    let is_away = matches!(front.prompt, BrainPrompt::AwayTick);
                    if is_away {
                        self.brain_ticks += 1;
                        self.brain_last_note = format!("Away tick #{} sent", self.brain_ticks);
                        bd_log!(
                            info,
                            "brain",
                            "sent away tick #{} to {}",
                            self.brain_ticks,
                            self.tab_name(tab)
                        );
                    } else {
                        // A user instruction always wakes the brain, even if a
                        // stale `brain idle` command landed just after the ask.
                        self.brain_sleeping = false;
                        self.brain_last_note = "Instruction sent to the brain".into();
                        let gap = self.brain_adaptive_gap(interval);
                        self.brain_next_tick_ms = now + gap;
                        bd_log!(
                            info,
                            "brain",
                            "sent user instruction to {}",
                            self.tab_name(tab)
                        );
                    }
                    self.brain_pending.pop_front();
                    changed = true;
                }
                crate::control::InjectAction::Wait => {}
                crate::control::InjectAction::Drop(reason) => {
                    self.brain_pending.pop_front();
                    self.brain_last_note = format!("Brain prompt dropped: {}", reason);
                    bd_log!(info, "brain", "dropped prompt: {}", reason);
                    self.toast(format!("Brain prompt dropped: {}", reason), pal().amber);
                    changed = true;
                }
            }
        }
        self.finish_brain_tick(now, changed, cx)
    }

    /// One status publish per tick at most 4 times a second, plus a redraw
    /// only when something changed.
    fn finish_brain_tick(&mut self, now: i64, changed: bool, cx: &mut Context<Self>) -> bool {
        if changed || now - self.brain_status_ms >= 250 {
            self.publish_brain_status();
            self.brain_status_ms = now;
        }
        if changed {
            cx.notify();
        }
        changed
    }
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

#[cfg(test)]
mod tests {
    use super::{
        BRAIN_ADAPTIVE_MAX_MS, BrainContext, BrainPrompt, BrainTickState, adaptive_interval_ms,
        board_tick_state, board_tick_state_merged, brain_tab_for, build_prompt, ensure_office,
        interval_ms, parse_account_token, pick_auto_account, playbook, quota_error_in, wake_reason,
    };
    use crate::config::{EXTRA_CHAT_TABS, MAX_PROFILES, Settings};

    fn ctx() -> BrainContext {
        BrainContext {
            account_name: "Alpha".into(),
            tabs: vec![
                "Alpha [working] ~/Projects/deck \"Fix tabs\"".into(),
                "a2 chat 2 [idle] ~/Projects/notes".into(),
            ],
            projects: vec!["deck (~/Projects/deck)".into()],
            away: true,
            sleeping: false,
            night: false,
            tasks_pending: 0,
            tasks_claimed: 0,
            next_task: None,
            builds_active: 0,
            builds_next: None,
            a2a_open: 0,
            mail_unread: 0,
            queue_waiting: 0,
            idle_accounts: vec!["a2".into()],
            memory_recent: Vec::new(),
        }
    }

    #[test]
    fn brain_tab_is_first_extra_chat_of_the_account() {
        assert_eq!(brain_tab_for(0), MAX_PROFILES);
        assert_eq!(brain_tab_for(1), MAX_PROFILES + EXTRA_CHAT_TABS);
        assert_eq!(brain_tab_for(3), MAX_PROFILES + 3 * EXTRA_CHAT_TABS);
        assert_eq!(brain_tab_for(99), brain_tab_for(MAX_PROFILES - 1));
        for account in 0..MAX_PROFILES {
            let tab = brain_tab_for(account);
            assert!(!crate::config::is_primary_tab(tab));
            assert_eq!(crate::config::tab_account(tab), account);
            assert_eq!(
                crate::config::extra_chat_number(tab),
                Some(2),
                "brain uses the first extra chat slot"
            );
        }
    }

    #[test]
    fn brain_prompts_are_single_line_and_carry_state() {
        let c = ctx();
        let user = build_prompt(&BrainPrompt::User("plan\n the next step".into()), &c, 0);
        assert!(user.starts_with("[BuffDeck brain · user] plan the next step"));
        assert!(!user.contains('\n'), "prompt must be one line");
        assert!(user.contains("account Alpha"));
        assert!(user.contains("away on"));
        assert!(user.contains("Alpha [working]"));
        assert!(user.contains("buffdeck-msg"));
        assert!(user.len() < 1600, "prompt stays compact: {}", user.len());

        let away = build_prompt(&BrainPrompt::AwayTick, &c, 3);
        assert!(away.starts_with("[BuffDeck brain · away tick #3]"));
        assert!(away.contains("buffdeck-msg brain idle"));
        assert!(away.contains("Away mode is on"));
        assert!(!away.contains('\n'));
        assert!(
            away.len() < 1400,
            "away prompt stays compact: {}",
            away.len()
        );
    }

    #[test]
    fn night_sentence_only_appears_in_the_night_away_tick() {
        let mut day = ctx();
        day.night = false;
        let day_prompt = build_prompt(&BrainPrompt::AwayTick, &day, 2);
        assert!(!day_prompt.contains("NIGHT MODE"));
        assert!(
            day_prompt.len() < 1400,
            "day tick stays compact: {}",
            day_prompt.len()
        );

        let mut night = ctx();
        night.night = true;
        let night_prompt = build_prompt(&BrainPrompt::AwayTick, &night, 2);
        assert!(night_prompt.contains("NIGHT MODE is on"));
        assert!(night_prompt.contains("NIGHT-TASKS.md"));
        assert!(!night_prompt.contains('\n'), "prompt must be one line");
        assert!(
            night_prompt.len() < 1400,
            "night tick stays compact: {}",
            night_prompt.len()
        );
    }

    #[test]
    fn wake_reason_fires_only_on_new_work() {
        assert_eq!(wake_reason(0, 0, 10, 0, 0, 10, 7, 7), None);
        assert_eq!(wake_reason(1, 0, 10, 0, 0, 10, 7, 7), Some("new task"));
        assert_eq!(wake_reason(0, 2, 10, 0, 1, 10, 7, 7), Some("new mail"));
        assert_eq!(
            wake_reason(0, 0, 11, 0, 0, 10, 7, 7),
            Some("new bus message")
        );
        // A task wins over mail and bus when several arrive together.
        assert_eq!(wake_reason(2, 2, 12, 1, 1, 10, 7, 7), Some("new task"));
        // Counters that went down (task done, mail read) do not wake.
        assert_eq!(wake_reason(0, 0, 5, 3, 4, 10, 7, 7), None);
        // A task close (same pending count, new revision) wakes the brain.
        assert_eq!(wake_reason(0, 0, 10, 0, 0, 10, 8, 7), Some("task update"));
    }

    #[test]
    fn failover_picks_lowest_usage_idle_account() {
        use super::pick_failover_account;
        let cands = [
            (0, true, false, 100), // the failed brain itself
            (1, true, false, 900),
            (2, true, false, 200),
            (3, false, false, 0), // not signed in
        ];
        assert_eq!(pick_failover_account(0, &cands), Some(2));
        // A busy account is skipped.
        let busy = [
            (0, true, false, 0),
            (1, true, true, 10),
            (2, true, false, 50),
        ];
        assert_eq!(pick_failover_account(0, &busy), Some(2));
        // No other account: None.
        assert_eq!(pick_failover_account(0, &[(0, true, false, 0)]), None);
        assert_eq!(pick_failover_account(0, &[(1, false, false, 0)]), None);
    }

    #[test]
    fn quota_guard_reads_only_the_reply_tail() {
        // Prompt text far above the reply cannot trigger the guard.
        let prompt = "Task: fix the usage limit message";
        let screen = format!(
            "{}\nline 1\nline 2\nline 3\nline 4\nline 5\nline 6\nline 7\nline 8\nline 9\nline 10\nline 11\nDone: changed the text",
            prompt
        );
        assert_eq!(super::quota_error_in(&screen), None);
        // An error in the reply area still counts.
        let screen2 = format!("{}\nerror: usage limit reached for today", screen);
        assert_eq!(super::quota_error_in(&screen2), Some("usage limit reached"));
    }

    #[test]
    fn prompt_carries_work_state_and_adapts_the_tick() {
        let mut c = ctx();
        c.tasks_pending = 2;
        c.tasks_claimed = 1;
        c.next_task = Some("Fix the login flow".into());
        c.mail_unread = 3;
        c.queue_waiting = 1;
        c.idle_accounts = vec!["a2".into(), "a3".into()];
        c.memory_recent = vec!["decision: use hold".into()];
        let p = build_prompt(&BrainPrompt::AwayTick, &c, 1);
        assert!(p.contains("tasks 2 pending/1 claimed"));
        assert!(p.contains("next: \"Fix the login flow\""));
        assert!(p.contains("mail 3 unread"));
        assert!(p.contains("queue 1"));
        assert!(p.contains("idle accounts a2,a3"));
        assert!(p.contains("memory: decision: use hold"));
        assert!(p.contains("Start with buffdeck-msg task next"));
        assert!(p.len() < 1400, "tick stays compact: {}", p.len());
        // No tasks, mail waiting: the tick points at mail first.
        let mut m = ctx();
        m.mail_unread = 2;
        let pm = build_prompt(&BrainPrompt::AwayTick, &m, 1);
        assert!(pm.contains("Read buffdeck-msg mail read first"));
        // Nothing waiting: the tick keeps the generic task check.
        let pn = build_prompt(&BrainPrompt::AwayTick, &ctx(), 1);
        assert!(pn.contains("Check buffdeck-msg task next"));
    }

    #[test]
    fn prompt_carries_build_state_and_playbook_explains_the_loop() {
        let book = playbook();
        assert!(book.contains("buffdeck-msg build list"));
        assert!(book.contains("build step"));
        assert!(book.contains("build report"));
        assert!(book.contains("from-a2a"));
        assert!(book.contains("a2a import"));
        assert!(book.contains("a2a publish"));
        assert!(book.contains("--verify"));
        assert!(book.contains("--build"));
        assert!(book.contains("blocks push/reset/"));
        assert!(book.contains("not a sandbox"));
        let mut c = ctx();
        c.builds_active = 1;
        c.builds_next = Some("Self build (plan)".into());
        c.a2a_open = 2;
        let p = build_prompt(&BrainPrompt::AwayTick, &c, 2);
        assert!(p.contains("builds 1 active"));
        assert!(p.contains("next build: \"Self build (plan)\""));
        assert!(p.contains("a2a 2 open"));
        assert!(p.contains("buffdeck-msg a2a import"));
        assert!(p.contains("buffdeck-msg build step"));
        assert!(
            p.len() < 1400,
            "tick stays compact with builds and a2a: {}",
            p.len()
        );
        // Builds come before queued tasks and mail in the away tick hint.
        c.tasks_pending = 3;
        c.mail_unread = 2;
        let pb = build_prompt(&BrainPrompt::AwayTick, &c, 2);
        assert!(pb.contains("buffdeck-msg build list"));
        assert!(!pb.contains("Start with buffdeck-msg task next"));
        let user = build_prompt(&BrainPrompt::User("ship it".into()), &c, 0);
        assert!(user.contains("build list/step"));
    }

    #[test]
    fn brain_prompt_clips_long_instructions_and_lists() {
        let mut c = ctx();
        c.tabs = (0..30)
            .map(|i| format!("chat-{} with a long title", i))
            .collect();
        c.projects = (0..20)
            .map(|i| format!("project-{} (~/Projects/project-{})", i, i))
            .collect();
        let long = "word ".repeat(900);
        let p = build_prompt(&BrainPrompt::User(long), &c, 0);
        assert!(p.len() < 2400, "clipped prompt: {}", p.len());
        assert!(p.ends_with("Keep your reply short."));
        // Empty state is clear, not blank.
        let empty = BrainContext::default();
        let p = build_prompt(&BrainPrompt::AwayTick, &empty, 0);
        assert!(p.contains("live chats: none"));
        assert!(p.contains("projects: none"));
    }

    #[test]
    fn prompt_assist_names_the_tab_and_helper_and_clips_the_draft() {
        let p = super::prompt_assist_instruction("Bindles2", 3, "  fix\nthe build  ");
        assert!(p.contains("tab 3 (Bindles2)"));
        assert!(p.contains("buffdeck-msg queue add --tab 3"));
        assert!(p.contains("fix the build"));
        assert!(!p.contains('\n'));
        assert!(p.len() < 900, "assist stays compact: {}", p.len());
        let long = super::prompt_assist_instruction("x", 1, &"word ".repeat(300));
        assert!(
            long.len() < 900,
            "long assist stays compact: {}",
            long.len()
        );
        assert!(long.contains('…'));
    }

    #[test]
    fn playbook_names_the_helper_commands_and_safety_rules() {
        let text = playbook();
        for needle in [
            "buffdeck-msg list",
            "buffdeck-msg ask aN",
            "buffdeck-msg open-folder",
            "buffdeck-msg new-project",
            "buffdeck-msg brain idle",
            "buffdeck-msg queue add",
            "buffdeck-msg mail read",
            "buffdeck-msg mail send",
            "buffdeck-msg bus post",
            "buffdeck-msg bus read",
            "buffdeck-msg bus wait",
            "[BuffDeck brain · user]",
            "[BuffDeck brain · away tick #N]",
            "secrets",
            "freebuff-desktop",
        ] {
            assert!(text.contains(needle), "playbook misses {needle}");
        }
    }

    #[test]
    fn auto_account_picks_lowest_usage_today() {
        assert_eq!(pick_auto_account(&[(0, 900), (1, 120), (3, 450)]), Some(1));
        // Ties go to the lowest account number; no signed-in account is None.
        assert_eq!(pick_auto_account(&[(2, 0), (1, 0)]), Some(1));
        assert_eq!(pick_auto_account(&[]), None);
    }

    #[test]
    fn account_tokens_parse() {
        assert_eq!(parse_account_token("a1"), Some(0));
        assert_eq!(parse_account_token("A4"), Some(3));
        assert_eq!(parse_account_token("2"), Some(1));
        assert_eq!(parse_account_token("account 3"), Some(2));
        assert_eq!(parse_account_token("a0"), None);
        assert_eq!(parse_account_token("a5"), None);
        assert_eq!(parse_account_token(""), None);
        assert_eq!(parse_account_token("alpha"), None);
    }

    #[test]
    fn interval_defaults_and_env_override() {
        let mut s = Settings::default();
        assert_eq!(interval_ms(&s), 45_000);
        s.brain_interval_secs = 1;
        assert_eq!(interval_ms(&s), 5_000, "clamped to the minimum");
        s.brain_interval_secs = 999_999;
        assert_eq!(interval_ms(&s), 3_600_000, "clamped to the maximum");
        // SAFETY: single-threaded test setup; restored right after.
        unsafe { std::env::set_var("BUFFDECK_BRAIN_TICK_MS", "300") };
        s.brain_interval_secs = 45;
        assert_eq!(interval_ms(&s), 300);
        unsafe { std::env::remove_var("BUFFDECK_BRAIN_TICK_MS") };
    }

    #[test]
    fn quota_errors_are_detected_and_normal_text_is_not() {
        assert_eq!(
            quota_error_in("Error: usage limit reached for today"),
            Some("usage limit reached")
        );
        assert_eq!(
            quota_error_in("429 Too Many Requests"),
            Some("too many requests")
        );
        assert_eq!(
            quota_error_in("You are out of credits"),
            Some("out of credits")
        );
        assert_eq!(
            quota_error_in("quota exceeded, try later"),
            Some("quota exceeded")
        );
        assert_eq!(quota_error_in("Away tick #3 sent"), None);
        assert_eq!(
            quota_error_in("move a task after a limit or quota error"),
            None
        );
    }

    #[test]
    fn adaptive_tick_state_and_gap_follow_board_activity() {
        let mk = |status: &str| crate::autopilot::Task {
            status: status.into(),
            ..Default::default()
        };
        assert_eq!(board_tick_state(&[]), BrainTickState::Quiet);
        assert_eq!(
            board_tick_state(&[mk("done"), mk("failed"), mk("cancelled")]),
            BrainTickState::Quiet
        );
        assert_eq!(
            board_tick_state(&[mk("pending"), mk("claimed")]),
            BrainTickState::Active
        );
        // Verifying wins over other active work.
        assert_eq!(
            board_tick_state(&[mk("pending"), mk("verifying")]),
            BrainTickState::Verifying
        );
        assert_eq!(BrainTickState::Quiet.key(), "quiet");
        assert_eq!(BrainTickState::Active.key(), "active");
        assert_eq!(BrainTickState::Verifying.key(), "verifying");

        // Base gap passes through for active boards; quiet stretches 4x up to 4 h.
        assert_eq!(adaptive_interval_ms(45_000, BrainTickState::Active), 45_000);
        assert_eq!(adaptive_interval_ms(45_000, BrainTickState::Quiet), 180_000);
        assert_eq!(
            adaptive_interval_ms(3_600_000, BrainTickState::Quiet),
            BRAIN_ADAPTIVE_MAX_MS
        );
        // Verifying uses half the base, never below 100 ms and never above base.
        assert_eq!(
            adaptive_interval_ms(45_000, BrainTickState::Verifying),
            22_500
        );
        assert_eq!(adaptive_interval_ms(500, BrainTickState::Verifying), 250);
        assert_eq!(adaptive_interval_ms(120, BrainTickState::Verifying), 100);
        assert_eq!(adaptive_interval_ms(50, BrainTickState::Verifying), 50);
        // Tiny bases are clamped to 50 ms before adapting.
        assert_eq!(adaptive_interval_ms(10, BrainTickState::Active), 50);

        // Merged board: cached remote tasks affect the state like local ones.
        let remote = |status: &str| crate::autonomy::RemoteTask {
            home: "PC-B".into(),
            id: format!("r-{}", status),
            status: status.into(),
            ..Default::default()
        };
        let local_done = [mk("done")];
        assert_eq!(
            board_tick_state_merged(&local_done, &[]),
            BrainTickState::Quiet
        );
        assert_eq!(
            board_tick_state_merged(&local_done, &[remote("done"), remote("failed")]),
            BrainTickState::Quiet
        );
        assert_eq!(
            board_tick_state_merged(&local_done, &[remote("pending")]),
            BrainTickState::Active
        );
        assert_eq!(
            board_tick_state_merged(&[mk("pending")], &[remote("claimed"), remote("verifying")]),
            BrainTickState::Verifying
        );
        assert_eq!(
            board_tick_state_merged(&[], &[remote("claimed")]),
            BrainTickState::Active
        );
    }

    #[test]
    fn office_folder_has_the_playbook() {
        let _env_guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("bd_brain_office_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: test-only env override, restored at the end.
        let old = std::env::var_os("BUFFDECK_HOME");
        unsafe { std::env::set_var("BUFFDECK_HOME", &dir) };
        let office = ensure_office();
        assert!(office.join("AGENTS.md").is_file());
        let text = std::fs::read_to_string(office.join("AGENTS.md")).unwrap();
        assert!(text.contains("BuffDeck Brain"));
        match old {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
