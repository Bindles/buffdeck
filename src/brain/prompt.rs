//! Brain prompt model and builders: BrainPrompt, BrainContext, wake reasons, and the
//! single-line prompt texts typed into the brain chat.

/// Longest user instruction or queued brain prompt (characters).
pub const MAX_BRAIN_TEXT_CHARS: usize = 2000;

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

pub(super) fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn clip(s: &str, max: usize) -> String {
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
