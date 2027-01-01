//! `buffdeck-msg help` text plus the help-line constants shared with tests.

use crate::control::DEFAULT_TIMEOUT_SECS;
use crate::control::MAX_MESSAGE_CHARS;
use crate::control::MAX_TIMEOUT_SECS;

/// Help lines for `buffdeck-msg flow`. Kept as a const so the help text and
/// its unit test stay in sync.
pub(super) const FLOW_HELP: [&str; 2] = [
    "  buffdeck-msg flow <command> [args...]     run the standalone Flowkit workflow kit locally (works with BuffDeck closed)",
    "                                             e.g. flow status --json, flow prompt grill --idea \"improve teleprompter\", flow implement; flow --help lists the kit commands",
];

/// Help lines for native tool calling and the computer bridge (`tool`, `computer`).
pub(super) const TOOL_HELP: [&str; 6] = [
    "  buffdeck-msg tool list                        list native tool-loop tools (read/search/git; write/shell/computer when allowed)",
    "  buffdeck-msg tool run [--project DIR] [--model M] [--base-url URL] [--max-steps N] [--allow-write] [--allow-shell] [--allow-computer] [--json] <task...>",
    "                                             run a native tool-calling loop with a free zero-price model (Kilo gateway) or BYOK --base-url; read-only unless allowed",
    "                                             --allow-computer sends screenshots to the model provider (a free vision-capable model, or your BYOK endpoint); a free model with no image input is refused once a screenshot is attached",
    "  buffdeck-msg computer status | screenshot | click X Y | doubleclick X Y | move X Y | scroll X Y DY | type TEXT | key COMBO",
    "                                             opt-in computer-use bridge (Windows PowerShell; Linux grim/wtype/ydotool)",
];

/// Help lines for the ONE thin slice (`one`).
pub(super) const ONE_HELP: [&str; 9] = [
    "  buffdeck-msg one walktest <dir> [--json]  run the folder walk test on a project directory (works with BuffDeck closed)",
    "  buffdeck-msg one board <dir> [--json]      show the board read from docs/tickets/*.md in a project directory",
    "  buffdeck-msg one fallback --dry <file> [--json]  read a CLI screen text (picker or session-busy blocker), print the free pick + keys, send nothing",
    "  buffdeck-msg one start <dir> \"<idea>\"      create a project folder under <dir>, add it to known_dirs and make it last_cwd (works with BuffDeck closed)",
    "  buffdeck-msg one open <dir>                add or re-resolve a project folder and make it last_cwd (works with BuffDeck closed)",
    "  buffdeck-msg one list [--all] [--json]     list active project folders; --all adds archived and missing groups",
    "  buffdeck-msg one archive <dir>             hide a project folder from HOME (never deletes the folder)",
    "  buffdeck-msg one unarchive <dir>           show an archived project folder on HOME again",
    "  buffdeck-msg one run <dir> [--pc <PC>]     run the factory: local writes the lease marker and last_cwd; --pc moves the home PC, pins it and waits if that PC is offline",
];

/// Help lines for agentview (`agent`).
pub(super) const AGENT_HELP: [&str; 5] = [
    "  buffdeck-msg agent view [--text] [--brief] [--section NAME]   one compact JSON snapshot of BuffDeck state (agentview; local, works with BuffDeck closed); --batch --file plan.json runs a JSON list of read-only calls (view, changes, wait, log), one JSON result line per call; destructive/non-read verbs are refused with an error line and the batch keeps going (max 50 calls, 64 KB)",
    "  buffdeck-msg agent changes [--since c-N]  print event lines newer than the cursor (one compact JSON object per line), exit 0",
    "  buffdeck-msg agent wait [--since c-N] [--timeout SECS]  block until a newer event appears; print it and exit 0, or exit 3 on timeout",
    "  buffdeck-msg agent do <verb> [flags...]  one action per call through the app tick: JSON ok, id, did, proof, cursor (or ok:false, id, error, hint); verbs: open --project P | home|board|team|settings|one|old | select --card ID | note --text T | park --text T | ask --text T | start --idea T | start-next | stop | refresh | chat-send --chat CHAT --text T (destructive: needs --confirm, both Freebuff acks, no live turn, Nick not active; writes agent/chat-outbox.jsonl; the app tick delivers it to the live Freebuff CLI tab through the normal injection gates and appends agent/chat-outbox-status.jsonl; Desktop chats fail with no send interface; types into no window) | report-bug --title T --body B [--where W] (appends agent/bugs.jsonl, no token); flags --dry-run (would, changes nothing), --key K (idempotent retry), --confirm T (destructive verbs need a single-use token, 60 s, online only), --raw (ctl verbs: send and return at once with raw:true, sent:true, no proof)",
    "  buffdeck-msg agent log [--last N]  print recent action ledger lines as short text; agent lease take --what chat:buffy [--ttl 120] [--owner NAME] | release --id l-42; same as `buffdeck agent ...` (args and exit code pass through); HTTP on the loopback control port (same x-buffdeck-token): GET /ctl/agent/view[?section=NAME] and POST /ctl/agent/do (JSON verb + flags; max 48 KB body; 200 ok, 400 error, 413 too large); agent stats [--days N] compact JSON counts from the ledger (calls per verb, succeeded/failed, refusals by reason, destructive verbs confirmed, last call time, outbox, outbox_pending/delivered/failed and bugs line counts); agent view --section outbox lists pending and failed outbox lines; short guide: docs/BUFFY-GUIDE.md",
];

/// Help lines for the main workflow preset (`workflow`).
pub(super) const WORKFLOW_HELP: [&str; 2] = [
    "  buffdeck-msg workflow status [--json]      show the main workflow preset, role routing, capabilities and Freebuff caps (works with BuffDeck closed)",
    "  buffdeck-msg workflow set <preset>         set freebuff_center | desktop_models | desktop_cli_same_account in settings.json",
];

pub(super) fn print_help() {
    println!(
        "  buffdeck-msg evidence verify ROOT ATTEMPT   verify local proof under ROOT/manifests/ATTEMPT"
    );
    println!(
        "  buffdeck-msg evidence stage ROOT FILE       verify and record a local review manifest"
    );
    println!("buffdeck-msg — send messages between agents on this PC and LAN PCs");
    println!();
    println!("usage:");
    println!(
        "  buffdeck-msg list                          show targets, pending, dropped and recent replies"
    );
    println!("  buffdeck-msg help                          show this help");
    println!(
        "  buffdeck-msg ctl <command> | info [--json]  Buffy native control: drive BuffDeck (open, start, home, board, team, workers, settings, old, one, select) and read its state; `needs` lists waiting NEEDS YOU items, `answer <id> <choice>` answers one (prints a change line, or a plain reason on refusal); `workers list` lists worker slots (Freebuff chats, flock PC agents, freecode lanes, local CLIs, one reserve kept idle) and `get_work_queue`/`get_night_work_queue` read the work queues, `workers send <slot> <job text|job file>` hands a job to a free slot without starting it (PC job goes to the flock folder, lane job to that lane; job text needs no path), `get_work_queue` and `get_night_work_queue` read jobs.json; `agents` [--json] prints the live agent state the board shows (plain counts, who is working now, what is stuck, done today and the chart, NEEDS YOU) from the state file the tick writes, or a fresh read from real sources when the app is closed; the agent view: `agents list` prints counts and one line per agent from agents.json, `agents json` prints the file, `agents refresh` rebuilds it and waits for the new tick, `agents start <lane> <job-file>` starts one hidden side agent (the free `kilo` lane: `kilo run` with the free model, one row per run such as `kilo-1`, counted in working while it is up), `agents stop <name>` stops that run and its process tree, `show agents` opens the AGENTS screen; `state`, `info`, `needs`, `ask`, `note`, `park`, `agents`, `agents list`, `agents json`, `agents refresh`, `agents start`, `agents stop`, `workers list`, `workers send`, `get_work_queue`, `get_night_work_queue` work with BuffDeck closed; every command is listed by `buffdeck-msg ctl help` and in docs/AGENT-DRIVE.md"
    );
    println!(
        "  buffdeck-msg open-folder <folder>          open a folder in the next free BuffDeck account tab"
    );
    println!("  buffdeck-msg new-project <name> [--idea <text>] [--full] [--check]");
    println!(
        "                                             create a simple project folder (the folder is the project) and open it in BuffDeck; --full adds README/AGENTS/TODO + git; --check shows overlap + machine-fit checks only"
    );
    println!("  buffdeck-msg projmap                       open (or focus) the ProjMap app");
    println!(
        "  buffdeck-msg accounts                      show every Freebuff account with its projects and PC (read-only)"
    );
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
    println!(
        "  buffdeck-msg freecode status [--json]     show freecode.sh local data (projects, sessions, account, notes; works with BuffDeck closed)"
    );
    println!(
        "  buffdeck-msg freecode projects [--json]   list freecode.sh projects found on this PC (works with BuffDeck closed)"
    );
    println!(
        "  buffdeck-msg freecode sessions [--json]   list freecode.sh chats/sessions found on this PC (works with BuffDeck closed)"
    );
    println!("  buffdeck-msg phone    restricted SSH command for iPhone Shortcuts");
    println!(
        "  buffdeck-msg worker send [--pc NAME] <alias|heavy|support|freecode> <text>   queue a prompt for a non-Freebuff provider or the freecode CLI (official interactive CLI in a WORKBENCH terminal tab); --pc sends it to a paired PC (signed agent trust, BuffDeck running)"
    );
    println!(
        "  buffdeck-msg worker status [--pc NAME] | cancel [--pc NAME] <id> | clear   show, cancel, or clear worker jobs (--pc uses a paired PC; needs BuffDeck running)"
    );
    println!(
        "  buffdeck-msg handoff send [--to freebuff|freecode] [--from NAME] <text>   ask for a computer-use task (Use in Freebuff loads the Freebuff chat composer; Use in freecode types it into the freecode terminal, no Enter)"
    );
    println!(
        "  buffdeck-msg handoff status | done <id> | cancel <id> | clear   show or close handoffs for Freebuff / freecode"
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
    for line in FLOW_HELP {
        println!("{}", line);
    }
    for line in TOOL_HELP {
        println!("{}", line);
    }
    for line in AGENT_HELP {
        println!("{}", line);
    }
    for line in WORKFLOW_HELP {
        println!("{}", line);
    }
    for line in ONE_HELP {
        println!("{}", line);
    }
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
