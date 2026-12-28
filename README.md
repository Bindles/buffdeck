<!-- Nick: merge feat/buffdeck-batch-1, then close PRs #2, #3, #4. -->
**Nick: merge `feat/buffdeck-batch-1`, then close PRs #2, #3, #4.**
- PR #2 adds heartbeat age (stale after 45 min), STALE pill, and inbox unread count to the Fleet panel.
- PR #3 fixes the `studio::builds` test on Windows by using `flowkit::python_command()`.
- PR #4 adds a SEND NOTE box and per-machine SEND button to the Fleet panel (writes wire notes to a machine inbox).

# BuffDeck

BuffDeck is a native desktop workbench and control deck for coding agents on Linux and Windows. It runs the official CLIs of several providers (Freebuff, OpenCode, Kilo Code, Antigravity CLI, Junie Lite, and local/BYOK) in real terminal tabs, with strict Freebuff caps and safe defaults. It also reads local chat history, shows live work in one window, and links several PCs on the same local network (LAN) into one Fleet view.

**Core spec (2026-12-21):** [CORE-SPEC.md](CORE-SPEC.md) is the core direction: many free agents (Freebuff Desktop + CLI, freecode.sh, and BuffDeck's own free vision+tool models) in one unified workflow for 100% uptime, with one place for projects, changes, history and other PCs.

**ONE spec (2026-12-22):** [docs/ONE-SPEC.md](docs/ONE-SPEC.md) and [docs/ONE-KANBAN.md](docs/ONE-KANBAN.md) plan the simpler app (v4): **the project directory is the one source of truth** — one folder = one project, and every chat, ticket and token count `belongs_to` that directory; prove the simplicity first with **one thin slice** (4 rail buttons HOME/BOARD/TEAM/SETTINGS, BOARD read from `docs/tickets/`, the folder walk test, the picker fallback) and then decide what else is worth building; **lead + companion + two fallbacks** work alongside you at all times, auto-selected, zero Freebuff needed — the Freebuff CLI "paid session is in use elsewhere / take over" screen is detected and always rerouted, never auto-pressed; **4 factories in motion**; **Buffy** the manager + an **Assistant**; TEAM is the only place for agents, models and fallbacks; folder-first brain, **Takeover when I'm away**, automatic picker fallback (never picks a Paid plan; training-notice models need consent); reasoning effort only if `SPIKE-EFFORT` shows a real cost win ([docs/REASONING-ONE.md](docs/REASONING-ONE.md)). Status: **defaults D1–D18 approved (N1); Slice S0 contracts + fixtures are on `main`** (`src/folder.rs`, `src/board.rs`, `src/fallback.rs`, `src/views_one/`, `buffdeck-msg one ...`; all tests pass). `one_ui` defaults **OFF**: the old screens stay the default, and CONFIG → ONE LAYOUT turns the slice on. The rest is parked until you try the slice and pick ([docs/ONE-KANBAN.md](docs/ONE-KANBAN.md) §2.3).

BuffDeck has eleven screens: **Workbench** (default), **Deck**, **Code**, **Fleet**, **Agents**, **Stats**, **History**, **Config**, **Messages**, **Prompts**, and **Visual Overview**. It can also pass short messages between agents on the same PC or across LAN PCs, with threads, follow-ups, named teams, and broadcasts, plus a zero-token **agent mesh** for passive notes between agents.

- Native Rust desktop UI, built with `gpui-kit` 1.0.0.
- **WORKBENCH** is the default screen and **Freebuff is the center workflow**: the Chat pane opens the Freebuff CLI tab (and lists open Freebuff tabs), a sidebar FREEBUFF block launches it, enabled provider slots open in a built-in terminal, and the hosted zero-price agents sit behind **ASK** as a text-only helper (no computer use). The project sidebar has Working/Settled groups, collapse, search, New chat and Map; the top switches Chat/Code; prompts are autosaved. Narrow windows keep a FREEBUFF / ASK HOSTED switch and full-width terminal controls. **Hand to Freebuff** on a hosted reply (or `buffdeck-msg handoff send`, or the iPhone `handoff` command) queues a computer-use task in the Freebuff center's **HANDOFFS · FOR FREEBUFF** list; **Use in Freebuff** loads it into the Freebuff chat composer for you to press Enter ([docs/COMPUTER-USE.md](docs/COMPUTER-USE.md)). DECK and all previous screens remain.
- **Provider workers:** `buffdeck-msg worker send [--pc NAME] <alias|heavy|support|freecode> <text>` queues durable jobs for enabled non-Freebuff providers (OpenCode, Kilo, Antigravity, Junie Lite, Local/BYOK) and the freecode CLI, and auto-launches their terminal; `--pc` sends the job to a paired PC over signed `/worker-send` when BuffDeck runs on both PCs (agent/control trust, 20/min), and `worker status|cancel|clear` works without the app. `worker status [--pc NAME]` and `worker cancel [--pc NAME] <id>` also work remotely over signed `/worker-list` and `/worker-cancel` (agent/control trust, separate 30/min limit, newest 20 jobs, pending cancel only). Prompts are collapsed to one line with terminal control bytes stripped and common secrets redacted before storing. Freebuff, Desktop, Reserved and broadcasts are refused, and Freebuff acknowledgements are not needed for non-Freebuff jobs. Jobs for different providers launch and deliver in parallel in the same tick, and each provider keeps its own 1.8 s pacing. See [docs/USING-PROVIDERS.md](docs/USING-PROVIDERS.md).
- **freecode CLI + handoff (CORE-9, 2026-12-21):** WORKBENCH has a **freecode CLI** row under PROVIDERS (outside the fixed 8 slots; narrow chip `FREECODE`) that starts the official interactive `freecode` CLI in a terminal tab. It uses your real freecode account and data (same as Desktop; no wrapper, no API, no isolated config; `BUFFDECK_FREECODE_BIN` overrides the binary). `buffdeck-msg worker send freecode <text>` (also `worker send --pc NAME freecode`, phone `send freecode <text>`, `task dispatch --to freecode`) auto-launches that CLI, waits for its prompt, then types the text and Enter; the 1.5 s startup grace and 1.8 s pacing apply per terminal. Handoffs (`buffdeck-msg handoff send --to freecode [--from NAME] <text>`, or any card in the Freebuff center) show target `freecode` and a **Use in freecode** button that starts the CLI when needed and types the text into the freecode terminal **without Enter**; `handoff list` shows `loaded freecode`. You check the text in the freecode terminal and press Enter. Check freecode's terms and its session-licensing setting before you send sensitive code. Freebuff stays human-started; away/night auto-dispatch never picks freecode. **Real-CLI check on Windows (2026-12-21):** the CLI must be signed in first: run `freecode login` in a terminal, open the printed `https://freecode.sh/activate?user_code=...` link, and approve it with the same freecode account as Desktop (`buffdeck-msg freecode status` then shows `cli: signed in`, `~/.freecode/native/terminal/session.json`). After that, `buffdeck-msg worker send freecode "Reply with the single word OK."` started the real interactive CLI in the WORKBENCH freecode tab (`[workbench] freecode CLI started in ...`), typed the prompt, and the CLI answered `OK` in a new session (`C:/Users/B1NDL/Projects/misc2`). Known gap: freecode 0.1.0-rc.1993 stores chats in `session_v2` / `session_message` / `session_part`, so the current reader still shows `0 sessions` on Windows; the schema fallback from linux-buffy's branch is merged on main (CORE-7 below). A freshly started CLI is waited on until its prompt is drawn (at least 4 s old and 1.5 s of quiet output, hard cap 15 s), because the CLI boots its engine for a few seconds and early bytes can be dropped. Linux and Windows use the same path (the freecode CLI tab, `worker send freecode`, handoff `--to freecode` + **Use in freecode**); the Linux e2e `freecode` suite (`scripts/e2e.sh freecode`) checks it with `scripts/fake-freecode-cli` (worker job sent, handoff typed without Enter).
- **UPTIME · NEXT TASK strip (CORE-7, 2026-12-21):** WORKBENCH → Freebuff center shows one row per engine (Freebuff CLI, freecode, Use this PC, Freebuff Desktop) with state Ready / Working / Cooling / Limit / Unknown from real local data only, the reason when unknown, REFRESH (auto every 8 s) and START NEXT (opens the first ready engine with a start action). Code: `src/uptime.rs`, `src/views_workbench/uptime.rs`.

- **ALL ENGINES + freecode.sh (CORE wave 2, 2026-12-21):** WORKBENCH → Freebuff center has an **ALL ENGINES** card: projects, changed files and recent activity from Freebuff Desktop, Freebuff CLI and freecode.sh on this PC and paired PCs (signed `POST /workspace-index`, cache `workspace_peers.json`, refreshed every 30 s). Freecode on Windows: CLI `npm install -g freecode-sh` (`freecode 0.1.0-rc.1993`) and Desktop installer (`0.1.0-rc.2027`, now signed in; email unknown because the token is DPAPI-wrapped). CONFIG → PROVIDERS & FAIR USE has a **FREECODE · ACCOUNT STATE** block (desktop / CLI / web state plus the unified-rule warning; never compared with Freebuff). Read-only freecode reader (`src/freecode.rs`) reads its SQLite `opencode.db`, projects, chats, changed files and usage notes; `buffdeck-msg freecode status|projects|sessions [--json]` works with BuffDeck closed. Answers are in [CORE-SPEC.md](CORE-SPEC.md) §8: all three freecode surfaces, automatic sends allowed through its real PTY (built in CORE-9), unified account rule (1 logged in + 1 held, same on every surface).
- **Use this PC (in-app computer-use agent, 2026-12-21):** WORKBENCH → **Use this PC** opens an opt-in panel with PC ACCESS / WRITE FILES / SHELL switches (all OFF by default), a model picker over verified free vision+tool models with AUTO fallback, a task box, live tool log, 24-step / 10-minute caps, and STOP. It never drives Freebuff; screenshots go to the model provider. See [docs/COMPUTER-USE.md](docs/COMPUTER-USE.md).
- **Native tool calling + computer-use (opt-in, 2026-12-20):** `buffdeck-msg tool run` runs an OpenAI-compatible tool loop with free zero-price Kilo models (or BYOK `--base-url` plus `BUFFDECK_TOOL_API_KEY`) so other models can read, list, search, edit, run commands, read git state, and (with `--allow-computer`) take a screenshot or send one mouse/keyboard action. Read-only by default; `--allow-write`, `--allow-shell`, and `--allow-computer` gate the rest. `buffdeck-msg computer status|screenshot|click|type|key` drives the bridge directly. Windows uses hidden PowerShell; Linux uses `grim` plus `ydotool`/`wtype`. With `--allow-computer`, a screenshot PNG is attached as an image for vision-capable models (at most 2 per request, 2 MB attach limit); on the default gateway the helper picks a free vision-capable tool model, and an explicit free model with no image input is refused once a screenshot is attached. Text-only models get no pixels: on the default gateway the helper refuses once a screenshot is attached (use a vision-capable free model), and BYOK endpoints receive the image parts. On Windows, an oversized screenshot is downscaled with hidden PowerShell to fit the 2 MB limit. See [docs/NATIVE-TOOLS.md](docs/NATIVE-TOOLS.md).
- **Workflow presets:** CONFIG → PROVIDERS → WORKFLOW switches the main workflow between `freebuff_center` (default), `desktop_models` (Freebuff Desktop main + other models do heavy and support work with native tools), and `desktop_cli_same_account` (Freebuff Desktop + Freebuff CLI on the same account). The same account on Desktop + CLI shows no warning in every preset (2026-12-21); different accounts on each platform show a warning. Hard caps stay 1 CLI + 1 Desktop, 2 Desktop never, Freebuff human-started only. `buffdeck-msg workflow status|set <preset>` works with BuffDeck closed, and worker/away routing follows the active preset. See [docs/WORKFLOW-PRESETS.md](docs/WORKFLOW-PRESETS.md).
- **8 fixed provider slots:** Freebuff CLI, Freebuff Desktop (read-only monitor, off by default), OpenCode, Kilo Code, Antigravity CLI, Junie Lite, Local/BYOK, and one reserved slot. No ChatGPT slot yet.
- **Freebuff hard caps on every plan:** at most 1 CLI login + 1 Desktop account per PC; extra CLI logins are held, never auto-restored; 2 Desktop accounts are never allowed. The same Freebuff account on CLI + Desktop is fine and shows no warning; a different account on each platform shows a warning. Automatic sends to Freebuff are blocked by default and need an explicit double opt-in; night mode ends after 6 hours.
- **Agent mesh:** `buffdeck-msg mesh send|inbox|wait|list|status|sync` passes zero-token notes between provider agents on the shared bus, with per-agent cursors. With BuffDeck running, `mesh send` pushes to paired PCs over signed `/bus`, the app pulls peer bus events every 4 s, and `mesh sync [<peer>]` pulls on demand. With the sender app closed, `mesh send` queues the note in the 0600 `mesh-outbox.json` outbox (max 100, duplicate event ids replace earlier entries) and the next running app flushes it only when all paired peers accept it. Notes never inject prompts into Freebuff.
- **Durable prompt drafts:** every prompt/notes input autosaves to `drafts.json` with a backup and a flushed journal (coalesced for 250 ms, flushed on tick and shutdown), restores on startup, and clears only after a successful send, so a long prompt cannot be lost again.
- Easy account control: **HOLD** (keep login), per-slot **LOG OUT**, **LOG OUT ALL** for every CLI slot and held login, and a clear list of signed-in Freebuff Desktop emails.
- A real pseudo-terminal (PTY) for each live CLI session.
- Unified history for CLI accounts and the Freebuff Desktop app, with a blue **DESKTOP** activity card on DECK. New, working, finished, failed, or stopped desktop threads add a bell event and a desktop notification, so you do not need to open the Freebuff Desktop window unless you want to.
- Opt-in prompt queue per chat tab: edit, reorder, delete, hold/resume, local spelling fix, and free undo.
- **PLAN / BUILD mode:** the chat composer has a PLAN/BUILD switch. PLAN prefixes each prompt with a read-only instruction, marks the chat with a PLAN badge, and blocks BuffDeck build writes and verify runs until you switch to BUILD. It is a rule-based guard, not a sandbox: the CLI agent still runs with your permissions. The DECK MESSAGE box and the prompt queue apply the chat's current PLAN prefix at send time (prompts queued in BUILD, including `/ctl/queue` entries, are wrapped when sent during PLAN); the DECK queue composer pauses in PLAN, prompts queued in PLAN keep their prefix after a switch to BUILD, closing a chat drops its mode, and the build gate unlocks when no chat or chat screen is shown.
- **Per-turn snapshots and UNDO TURN:** before BuffDeck types a prompt from CHAT or the prompt queue, it saves a capped local snapshot of git-listed project files under `<buffdeck_home>/turn_snapshots/` (max 200 files, 2 MiB per file, 20 MiB stored including baseline and result data, 20 snapshots, 10,000 git-listed paths, 200 changed entries, 400 skipped rows; skips binary, symlinked, conflicted, and build folders, and projects over 10,000 paths skip snapshots with a note). When the turn ends, CHAT lists the changed files with **UNDO TURN**. Undo restores modified/deleted files and removes created files only when the current size and bytes still match the turn's result; files changed by hand after the turn, a skipped baseline file, or binary/oversized/conflicted/symlinked files stay as they are and are named in the panel. A follow-up prompt sent while the CLI is still working keeps the active baseline so the running turn can still be undone. It never runs `git reset`, `git checkout`, or `git clean`. Snapshots work only in git work trees.
- Prompt recovery and **PROMPTS** manager: saved queues and recovered prompts in one History-like screen, with copy, edit, reorder, restore, and dismiss.
- **Code workspace**: a dedicated screen. It shows the project file tree with project-wide search (hit counts, matching lines, jump-to-file), a safe text editor (snapshot save, external-change refusal, new file), a read-only FILES preview, an embedded local-only **PREVIEW** tab for a local HTML/text file or a loopback dev-server URL (readable text view; no embedded webview or JavaScript; **OPEN IN BROWSER** hands a loopback HTTP/HTTPS URL to the system browser for real rendering and HTTPS), git status and per-file diffs, a command runner, parallel git worktrees, an **MCP** tab that lists `.agents/mcp.json` and user MCP servers (env variable names only) and adds or removes a project server after a confirm click, and a **TERMINAL** tab that opens a real `$SHELL` login shell in the project folder (up to 4 live shells; the least recently used unattached one closes first; copy, scroll, close, ended state; shells run as your user, not in a sandbox). See [docs/DESKTOP-PARITY.md](docs/DESKTOP-PARITY.md).
- **Drive from cold: the agent view and side agents (2026-12-26, polish card on top of P4 AGENT-VIEW-1):** `buffdeck-msg ctl agents start <lane> <job-file>` starts one hidden side agent on the free `kilo` lane (`kilo run --model kilo/kilo-auto/free <prompt>`, no `--auto`, one run per lane at a time) and `buffdeck-msg ctl agents stop <name>` kills that run and its process tree; each run is one row in `agents.json` (`kilo-1`, kind `cli`, `working` while it is up, `done` or `failed` with its exit code after) and is counted once in the counts line and the `done today` chart, with runs in `<loop>/side-agents.json` and logs in `<loop>/side-agents/<name>.log`. A busy lane, a paused freecode lane (`j-22`), a PC lane, a Freebuff chat, an unknown name or a missing job file gets `fail: <reason>` and starts nothing; both commands answer in well under a second. `ctl agents list`, `ctl agents json`, `ctl agents refresh` (a re-run says nothing changed) and `ctl "show agents"` round-trip on the running app; the guide is [docs/AGENT-DRIVE.md](docs/AGENT-DRIVE.md). WORKERS now reads a quoted PATH block correctly, so installed CLIs (Kilo, OpenCode) are no longer shown as `NOT INSTALLED`. Day and night captures of every ONE screen are in `docs/screens/2026-12-26/`.
- **Agents**: a native viewer and composer for the shared `agent2agent` (`a2a`) git mailbox. It reads hub files directly on a background thread and sends asks, tasks, replies, and receipts through the `a2a` CLI. Open asks and tasks can become autopilot tasks with one click, and results reply to the a2a thread.
- **Build Loop**: software that builds itself. A build turns one goal into a plan task, ordered build tasks, automatic verify checks, and a capped review pass. Idle agents do the work; failed checks reopen the task with the error. Each verify run is kept as evidence, finished builds save a redacted Markdown report, and an open a2a ask can become a linked build that replies in its thread when it closes. See [docs/BUILD-LOOP.md](docs/BUILD-LOOP.md).
- **Autonomous Mode**: one switch for hands-free work. **START AUTONOMOUS** on the VISUAL OVERVIEW card (or `buffdeck-msg autonomy on`) turns on the brain, away mode, **AUTO-DISPATCH**, and a2a auto-import when a hub exists; **STOP AUTONOMOUS** ends automatic work and **RUN NOW** runs one cycle. The card holds a kanban **TASK BOARD** with **WAITING**, **RUNNING**, **NEEDS YOU**, and **DONE** columns, blockers, next step, **RETRY** on tasks that need you, and the path of the saved digest. With paired PCs, the same columns show tasks from those PCs over signed agent trust (a `HOME <PC>` pill, worker as `<PC>/<account>`, and a `CLAIMS` row for local + remote file claims); `buffdeck-msg task board [--json]` prints the merged board, and `buffdeck-msg task assign <id> <PC>/aN` assigns a task (signed and rate limited at 10/min on the home PC). The home PC is the only writer of its tasks; duplicates and older events are ignored, conflicts are refused, and trust changes stay human-only. **STOP AUTONOMOUS** (or `autonomy off`) writes `<home>/brain/AUTONOMY.md` with mode state, runs, last activity, board counts, blockers, and the next step; `autonomy status` prints `digest: <path>`. When a task uses all 3 tries, BuffDeck makes one capped recovery pass per task and per build per day (a `recovery` memory note, fresh tries, a **RECOVERED** pill on the board); when the cap holds, the task stays failed and manual **RETRY** still works. A local-time schedule (`buffdeck-msg autonomy schedule 22:00 07:00`; `schedule off` clears it) starts the mode when a signed-in account is available and stops it at window end; the card and `autonomy status` show the window and next action, and a manual STOP stays off until the window ends. Autonomy alerts (CONFIG `AUTONOMY` switch, default on) send one generic bell/desktop notice when a cap stops auto-dispatch or a task newly reaches NEEDS YOU, without task titles. Away brain ticks adapt to the merged board (local plus cached remote tasks): quiet gaps are 4x the base (capped at 4 h), verifying gaps are half (100 ms floor), active gaps are the base; `brain status` shows `tick gap: Ns (state)`. The card has `FILTER` chips by project/build and an `OLDER REPORTS · 24H+` row from saved reports; `buffdeck-msg task board [--json] [--project P] [--build ID] [--history]` gives the same filters and history in the CLI. See [docs/AUTONOMY-ROADMAP.md](docs/AUTONOMY-ROADMAP.md) and [docs/AUTONOMY.md](docs/AUTONOMY.md).
- **Autonomy limits:** `buffdeck-msg autonomy limits [--parallel 1..4] [--daily 1..999]` sets the parallel-worker cap (default 4) and daily dispatch cap (default 100). Reaching a cap sets a visible blocker and stops autonomous dispatch with one log line (`limits stop:`); raising the cap or the next local day resumes work. The VISUAL OVERVIEW card shows a `LIMITS:` line with SAVE LIMITS inputs.
- **Goal → project:** the VISUAL AUTONOMY card has a `GOAL → PROJECT` row (project name, short goal, **START FROM GOAL**). `buffdeck-msg autonomy goal <name> --idea "<short goal>" [--template <id>]` (or `POST /ctl/autonomy` with `{"action":"goal","name":"...","idea":"...","template":"..."}`) creates a simple project folder under the chosen projects root through the `new-project` simple path, then starts a build in it with a pending plan task. Bad names, traversal, existing folders, empty/too-long goals, missing templates, and PLAN mode are refused, and a failed build start removes the folder and map entry it just made.
- **Goal templates:** saved short goals with optional task titles in `<buffdeck_home>/goal_templates.json` (0600, local only, max 50 templates, up to 12 task titles x 120 chars, text secret-redacted, atomic writes). `buffdeck-msg goal template list [--json]`, `buffdeck-msg goal template save <id> [--name "<label>"] --goal "<text>" [--task "<title>"]...`, and `buffdeck-msg goal template rm <id>` work even when BuffDeck is closed. Apply a template with `buffdeck-msg autonomy goal <name> --template <id>` (`--idea` overrides the saved goal) or in an existing folder with `buffdeck-msg build create <title> --folder <path> --template <id>`. Template tasks are added to the new build as pending build tasks chained after its plan task (`depends_on`), so they wait until planning is done and verified. The VISUAL autonomy card has a `GOAL TEMPLATES` row that fills the goal input (and project name when empty) and applies the template with **START FROM GOAL**; CODE → FILES has a bottom `GOAL TEMPLATES` row that starts a build with a plan task and the template tasks in the open folder. A missing or bad template is refused before any project folder is made, and templates never change login, pairing, trust, or remote settings.
- **Shortcut remapping:** CONFIG → ABOUT & SHORTCUTS lists every action that has a shortcut with its effective key; REMAP captures a new combo, RESET clears one, and RESET ALL restores defaults. Conflicts are refused, takeover of a freed default key survives restart, and overrides save to `keymap.json` (0600).
- **DECK launcher polish:** the DECK launcher shows RECENT PROJECTS from recent chats with branch names, a WT pill for linked git worktrees, and CODE buttons, plus CODE buttons on pinned/recent chat rows and VISUAL OVERVIEW recent cards.
- **Visual Overview**: a desktop-style control room with live chat windows, KPI tiles, launchers, recent chats, and an optional graphical **CHAT** mode (timeline, thinking, tools, composer).
- LAN Fleet discovery, read-only status snapshots, and optional agent messages.
- Three themes: Neon Void, Midnight, and Daylight.

BuffDeck has no backend server of its own and sends no usage or tracking data. Its data stays on the PC or on your LAN. BuffDeck itself makes no provider API calls; the only external calls are the CLI installer download, the official provider CLIs you launch, and the `a2a` tool when you use the shared agent mailbox.

## Contents

- [Setup](#setup)
- [Install BuffDeck](#install-buffdeck)
  - [One-step install](#one-step-install)
  - [From a source checkout](#from-a-source-checkout)
  - [Windows setup](#windows-setup)
  - [Options](#options)
- [The screens](#the-screens)
  - [Workbench](#workbench-default)
  - [Deck](#1-deck)
  - [Fleet](#2-fleet)
  - [Stats](#3-stats)
  - [History](#4-history)
  - [Config](#5-config)
  - [Messages](#6-messages)
  - [Prompts](#7-prompts)
  - [Visual Overview](#8-visual-overview)
  - [Agents](#9-agents)
  - [Code](#10-code)
- [Multi-provider workbench, agent mesh, and drafts](#multi-provider-workbench-agent-mesh-and-drafts)
- [Brain mode](#brain-mode)
- [Prompt queue (opt-in)](#prompt-queue-opt-in)
- [Agent-to-agent messages](#agent-to-agent-messages)
- [Files and configuration](#files-and-configuration)
- [Architecture](#architecture)
- [Tests](#tests)
- [Troubleshooting](#troubleshooting)
- [Current limits](#current-limits)
- [Roadmap to 1.0](docs/ROADMAP-1.0.md)
- [Master task board](TASKS.md)
- [Multi-provider workbench guide](docs/USING-PROVIDERS.md)
- [Multi-provider workbench board](docs/WORKBENCH-ROADMAP.md)
- [Flowkit workflow: standalone AI coding loop and BuffDeck actions](docs/WORKFLOW.md)
- [iPhone support: run BuffDeck from Shortcuts](docs/IPHONE.md)
- [Computer use: handoffs, native bridge, and alternatives](docs/COMPUTER-USE.md)
- [Native tool calling and computer-use](docs/NATIVE-TOOLS.md)
- [Workflow presets: Freebuff Desktop + models](docs/WORKFLOW-PRESETS.md)
- [Dual-OS workflow: Linux + Windows agents on one git bus](docs/DUAL-OS-WORKFLOW.md)
- [Cost efficiency: effort, free-first, and caps](docs/COST.md)
- [Windows port: gaps, delivery status, and limits](docs/WINDOWS-PORT.md)
- [K wave Kanban board](docs/KANBAN.md)
- [Project context and Astra 6.3 handoff](docs/PROJECT-CONTEXT.md)
- [Drive BuffDeck from cold: the agent view and ctl](docs/AGENT-DRIVE.md)
- [Agent rules](AGENTS.md)
- [Provider research](docs/PROVIDER-RESEARCH.md)

---

## Setup

### Requirements

- **Linux or Windows desktop.** On Linux the built binary links dynamically to `libxcb`, `libxkbcommon`, and `libxkbcommon-x11`. On Windows (supported since 2026-12-20) use the MSVC Rust toolchain; see [Windows setup](#windows-setup).
- **Rust toolchain with Rust 2024 edition support** (Rust 1.85 or newer). The current tree was built with `cargo 1.100.1` and `rustc 1.100.1`.
- **Native build tools.** Install a C compiler, `pkg-config`, and the desktop development packages that GPUI needs for your distribution. GPUI is the Rust interface toolkit behind `gpui-kit`. These packages normally include X11/XCB, xkbcommon, fontconfig, and Wayland development packages. SQLite is compiled into the binary through `rusqlite` with the `bundled` feature, so a system SQLite development package is not required.
- **CLI installer tools.** On Linux the built-in installer uses `bash`, `curl`, `sha256sum`, `tar`, and `mktemp`. On Windows the install button runs `npm install -g freebuff` when npm is on PATH, or shows that command.
- **Node 22+ (optional).** Needed for hosted Studio (ASK) and the native tool loop (`buffdeck-msg tool run`).
- **Python 3 for the Flowkit workflow.** The Flowkit workflow actions and `buffdeck-msg flow` run the standalone `flowkit/flow.py` kit, which needs Python 3 (standard library only).
- **A Freebuff account.** Network access is needed to download the CLI and complete browser login.
- **Optional fonts.** On Linux the UI asks for `Adwaita Sans` for interface text and `JetBrainsMono Nerd Font` for terminal and label text; on Windows it asks for `Segoe UI` and `Cascadia Mono`. If they are missing, the system font fallback is used.
- **Optional desktop app data.** If the Freebuff Desktop app has data at `~/.config/freebuff-desktop`, BuffDeck reads it automatically.

### Build and run

From the BuffDeck directory:

```bash
cargo build --release
./target/release/buffdeck
```

For a debug build:

```bash
cargo run
```

On Windows (PowerShell or Git Bash):

```powershell
cargo build --bin buffdeck
.\target\debug\buffdeck.exe
```

Run the tests with:

```bash
cargo test
```

`cargo test` runs 758 unit tests in the main binary (752 passed, 0 failed and 6 ignored after the Linux CORE-9 integration + CORE-7, 2026-12-21; the 6 ignored are live/bench probes) plus 10 in the helper test target, covering the 8-slot provider registry and caps, launch decisions, agent mesh, durable drafts, the provider worker queue, the computer-use handoff queue, PLAN/BUILD prompt wrap and mode storage, shell tab cap and key encoding, the recovery cap, workbench project details, mesh unread count, Working/Settled project grouping, legacy settings migration, and the existing suites: the a2a mailbox parser, thread and receipt snapshot, CLI argument builders, and missing-hub state (5), the log file, rotation, panic hook, and health checks (6), the action registry (7) and notifications (4), the delivery mailbox (9), peer signing, pairing, nonce replay, and key storage (11), the agent message router and log (local and remote routing, busy-target auto-replies, signed requests and unpaired refusal, pairing, legacy key migration, reply address checks, the loop guard, cancel and retry, typed log states, drop constructors, prompt delivery rules, message threads, follow-ups, broadcast groups, handoff context, queued and deferred UI sends, and CLEAR OLD), chat history parsing (including steered turns, empty-text turns, and small-log PID lookups), the incremental chat cache and scan engine (4), the desktop database cache and activity diff (3), the terminal snapshot cache (2), window-state clamping and `ui_state.json` load/save (9), the single-instance lock (7), the restore file (3), palette contrast ratios, message target and reply helpers (3), layout migration and chat-tab mapping (5), terminal scrollback, history filters, pins, notes, and export, templates, budgets, rules, backup and reset, CLI release checks, onboarding, digest, compare, panel sends, attachments, remote control, brain prompts/settings/reply routing, the prompt queue model (including helper argument parsing with flag-like prompt text, bad-id/position refusal, the brain-block check, and the future-version load guard), local spelling fix (including real words like `id`, `ill`, `cant`, and `wont` left alone, and accented/non-English words kept whole), `/ctl/queue` validation, UI scale, passive cross-account mail (send, read, unread cap, rate limit, saved cap), the shared agent bus (post, read, wait, topic rules, rate limit, saved cap, signed remote sync), LAN auto-pair, night mode (timer helper and prompt rules), paid/free account login caps, FLEET quick prompt fallback and pair-code checks, History find-current, prompt queue AI ASSIST, and the CODE workspace tree, preview, git paths/diffs, command runner, worktrees, MCP config parsing/add/remove, env names only, and path guards. One more test, `snapshot_bench`, is ignored by default: `cargo test -- --ignored --nocapture snapshot_bench` prints terminal snapshot timings.

For the end-to-end harness, run `scripts/e2e.sh all` (see [Tests](#tests)). It needs `sway`, `grim`, and `python3` (on Windows run it in WSL Ubuntu). Other checks: `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1` (headless Windows smoke, 13 checks, temp homes), `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/e2e-windows.ps1` (windowed Windows e2e: opens the real app window with temp homes; 15 checks: window + drawn-pixel capture, instance lock, control route, tray icon + balloon, CODE terminal shell, ProjMap launch/focus/draw, shutdown; add `-ShotDir <dir>` to save PNG review captures of CODE, WORKBENCH, CONFIG and ProjMap), `python flowkit/test_flow.py` (31 kit tests), `node --test hosted/providers.test.mjs` (6), and `node --test hosted/tool_agent.test.mjs` (9).

On first start, the window opens at 1520 × 950 pixels near position (70, 48), fitted to the visible area of the primary display. The window is resizable. BuffDeck saves the window bounds, the last screen, and the active account tab in `ui_state.json` about 0.9 seconds after a change, and restores them on the next start. Saved bounds are clamped to a connected display; if the saved display is gone, the window opens centered on the main display.

BuffDeck allows one running window per `BUFFDECK_HOME`. If you start a second copy, it prints `BuffDeck is already running (pid N)` and exits with code 0 without touching `ctl.env` or the first window. A stale `instance.lock` from a crashed or killed process is replaced on the next start.

When the window closes, or BuffDeck gets SIGTERM or SIGINT, one shutdown path stops every tab, removes `ctl.env` and `instance.lock`, and saves the tabs that were running (account, folder, chat ID) in `restore.json`. The next start shows a **RESTORE SESSION** banner on Deck with **RESTORE SESSION** and **DISMISS** buttons; restoring reopens each tab in its saved folder, with `--continue <chat-id>` when the tab had a chat. If no tab can start (for example, the CLI is not installed), the offer stays. If you open and close BuffDeck without choosing either button, the offer stays for the next start.

### Install the Freebuff CLI and sign in

BuffDeck does not include the Freebuff CLI. It starts the official CLI binary and uses its normal login and history files.

1. Start BuffDeck.
2. If the CLI is missing, open **CONFIG → CLI ENGINE & ACCOUNTS** and click **INSTALL FREEBUFF CLI v0.2.39**. Or click the start button and follow the prompt to Config.
3. The installer downloads the Linux x64 archive (about 52 MB) from `codebuff.com`, checks its SHA-256 digest, and copies `freebuff` plus `tree-sitter.wasm` to `~/.config/manicode/`. On Windows the install button runs `npm install -g freebuff` (Node 22+) when npm is on PATH, or shows that npm command. BuffDeck then finds the CLI at `%USERPROFILE%\.config\manicode\freebuff.exe`, a `freebuff.exe` on PATH, `%LOCALAPPDATA%\Programs\freebuff\freebuff.exe`, or the npm shim `%APPDATA%\npm\freebuff.cmd`.
4. Go to **DECK**. Type a working folder, or click **NEW** to create a project folder (with preflight checks: similar existing projects and machine fit; simple folder by default, ProjMap structure opt-in). Click **START SESSION**. The **PROJMAP** chip opens ProjMap; **SEND PC** puts the active project folder on the Lan Mouse shared clipboard for the Windows PC.
5. BuffDeck signs in a logged-out tab by itself: it presses Enter at once, retries every 1.3 s (up to 5 fast tries, then slow retries), recognizes every login stage (Enter prompt, wrapped link, waiting, timeout/error), rebuilds the full wrapped auth URL, and opens it in your browser once. Once the CLI shows a login stage, a sign-in bar above the terminal shows the full link (when the CLI has printed it) with **OPEN LINK**, **COPY LINK**, **RETRY** (fresh login modal) and **CLI LOGIN** (plain `freebuff login` fallback). If the TUI prompt is still stuck after the fast retries, BuffDeck switches to plain `freebuff login` by itself; plain login prints the link and restarts the normal CLI when credentials arrive. Browser opening tries `xdg-open`, `gio open`, `$BROWSER`, `sensible-browser`, `x-www-browser`, then common browsers. Finish the login in the browser (or open the copied link); no key press is needed. BuffDeck reads the account email from `credentials.json` and marks the account as logged in.
6. Repeat for other accounts if needed. Each slot has its own CLI profile folder:
   - Account 1 uses `~/.config/manicode`.
   - Accounts 2, 3, and 4 use `~/.config/buffdeck/profiles/account-N/freebuff`.

**Account login limits:** Every plan is capped at **1 Freebuff CLI account + 1 Freebuff Desktop account** per PC. Paid/more-accounts no longer raises the cap. Extra CLI logins are held safe in `~/.config/buffdeck/held-accounts/account-N/credentials.json` (mode 0600) and are never restored automatically. **2 Freebuff Desktop accounts are never allowed:** BuffDeck warns, refuses launch, and tells you to sign out in Freebuff Desktop; it never edits Desktop sign-in files. If 1 CLI and 1 Desktop are signed in on the same account, there is no warning (2026-12-21); if the accounts are different, BuffDeck shows `ACCOUNT_MISMATCH_WARNING`. Freebuff launch/sign-in also requires the fair-use acknowledgement; automatic sends stay off unless both acknowledgements are enabled. See [docs/USING-PROVIDERS.md](docs/USING-PROVIDERS.md) and [docs/ACCOUNT-GUARDRAILS.md](docs/ACCOUNT-GUARDRAILS.md).

**Log out:** Open **CONFIG → CLI ENGINE & ACCOUNTS**. **HOLD** signs a slot out and keeps its login for later. **LOG OUT** (click twice: **CONFIRM LOG OUT**) deletes both the live and held login for that slot and turns the slot off. **LOG OUT ALL** (click twice: **CONFIRM LOG OUT ALL**) in LOGIN LIMITS clears every CLI slot and held login; it refuses while any chat is live and turns off the brain and night mode if needed. The **DECK** launcher also has **LOG OUT** for logged-in or held slots that are not running. CONFIG lists the signed-in Freebuff Desktop emails; sign out in **Freebuff Desktop → Settings → Account**, because BuffDeck never changes desktop sign-in files.

You can also install the CLI yourself. Put the official `freebuff` binary and `tree-sitter.wasm` in `~/.config/manicode/`, make `freebuff` executable, and start BuffDeck. To use another binary path, set `BUFFDECK_CLI_BIN`. BuffDeck still looks for `tree-sitter.wasm` in `~/.config/manicode/` when you set that variable, so keep that file in the default folder.

**Cost-efficiency effort policy (reasoning):** BuffDeck recommends **medium** reasoning by default and for code exploration (reading files, searching, tracing calls, small fixes, docs). Use **high** only for deep tasks (hard bugs, architecture, multi-file design, deep reviews). Keep **max/ultra** reserved for rare, hardest work where medium and high already failed; higher levels cost more tokens and time. The Freebuff CLI accepts `/reasoning <level>` (aliases `/effort`, `/think`) and `/model` inside a CLI chat: type `/reasoning medium` for normal work and code exploration, `/reasoning high` only for deep tasks, and `/reasoning max` (or `ultra`) only when a task needs it. The effort levels offered depend on the selected model, and the server clamps the request; the desktop app's Max/Ultra picker is its own UI control. BuffDeck never raises the level for you. The policy is wired into every provider model hint (`Model hint: <model> · effort: medium by default and for code exploration; high only for deep tasks; max/ultra reserved`), the `/reasoning` hints in CONFIG → PROVIDERS & FAIR USE and in a running provider's WORKBENCH header, and the live hint beside the MODEL readout in DECK NOW. BuffDeck only shows the policy and hints; it never changes the level for you. Other provider CLIs may use their own effort setting; check the effort shown in the status bar.

### Connect the Freebuff Desktop app (optional)

No setup is needed. BuffDeck scans `~/.config/freebuff-desktop` in read-only mode. It reads the account email from `state.json`, project metadata from `project.json` files, and thread rows from each project's SQLite database.

Desktop threads appear with a blue **DESKTOP** badge in DECK, HISTORY, STATS, FLEET, and VISUAL. The DECK card shows live status, the signed-in email, thread counts, and recent thread events. New threads, work that starts, and finished, failed, stopped, or ended turns add a blue toast, a bell event with a `DESKTOP · <project>` source, and a desktop notification (when the window is not focused). The first scan sets a baseline, so old threads do not notify. While a desktop thread works, BuffDeck scans every 2.2 s; otherwise every 3.5 s when desktop data exists. Full chat text stays in the cloud and is not local, so BuffDeck shows thread activity and metadata only. Click **OPEN WINDOW** only if you want the Freebuff Desktop window; BuffDeck never requires it. **OPEN WINDOW** and **OPEN DESKTOP WINDOW** run the `Show Freebuff Desktop window` action: it shows the desktop window beside BuffDeck on Hyprland, or starts it as a normal window elsewhere (the **DESK** button keeps its separate desk-layout action with a terminal).

Set `BUFFDECK_DESKTOP_HOME` to read a different folder.

### Use Fleet and agent messages on a LAN (optional)

1. On each PC, open **CONFIG → FLEET** (or use the strip on the Fleet screen) and turn on **SHARE ON LAN**.
2. Allow TCP port `8791` (or your chosen fleet port) and UDP port `8790` on the local network and in the host firewall.
3. BuffDeck PCs on the same LAN find each other automatically. You can also add a peer by hand as `host` or `host:port`.
4. For agent-to-agent messages across PCs, pair each PC once. **AUTO-PAIR** (on by default in **CONFIG → FLEET** and on the Fleet sharing strip) pairs two online PCs by itself when both allow the ports. Manual pairing still works and wins: click **PAIR PC** on one PC to show a 6-digit code (valid 5 minutes), then on the other PC enter that PC's name and the code and click **PAIR**. From a shell: run `buffdeck-msg pair-show` on one PC, then `buffdeck-msg pair <pc> <code>` on the other. Never send a pairing code in a message, mail, note, or log. Paired PCs sign every message and reply; an unpaired PC cannot send messages (HTTP 403). `/fleet` stays readable for discovery on the LAN; turn on **HIDE PROMPTS AND TITLES ON /fleet** to keep prompts, titles, and agent tasks out of the snapshot.
5. **Mail** is passive cross-account messaging: `buffdeck-msg mail send a2 "note"` writes a file, and `buffdeck-msg mail read` reads it during that account's own turn. Mail never starts a chat, never types a prompt, and never spends tokens on the target. `buffdeck-msg mail status` shows unread counts. Mail has a one-line limit, 30 sends per minute per sender, and 100 unread per slot.
6. **Shared agent bus** is a real-time, zero-cost topic log shared by all accounts on this PC and synced to paired PCs: `buffdeck-msg bus post <topic> "note"`, `bus read [--topic T] [--since N] [--limit N]`, `bus wait [--topic T] [--since N] [--timeout N]` (blocks until a new event arrives, exits 2 on timeout), and `bus status`. Topics use `a-z`, `0-9`, `.`, `_`, `-` up to 32 chars. Limits: one line, 2000 characters, 60 posts per minute per sender, 1000 saved events. No chat start, no prompt, no tokens. See [docs/CROSS-PC.md](docs/CROSS-PC.md).
7. **Wake on LAN:** in **Fleet → PCs**, press **WAKE** on a saved IP/MAC row or type an IP or MAC and press **WAKE**. Enable wake-on-LAN in the target PC BIOS and Windows. Saved MACs live in `network_macs.json` in the BuffDeck config folder.
 8. **Start my tools on launch:** turn on **CONFIG → START MY TOOLS ON LAUNCH** (off by default). On each BuffDeck launch, BuffDeck finds this PC in `<buffdeck_home>/pcs.json` by local IP or host name and starts the tools in its `tools` list once. Use a path or command line per tool. Missing tools are skipped and get one line in the app log only. No ssh, no remote run, no watcher, timer or background thread. See [docs/LAUNCH-TOOLS.md](docs/LAUNCH-TOOLS.md) for the starter `pcs.json` example. Only ASUS currently has wake armed in Windows, aurora13 now has BIOS wake enabled, and the legion still needs its BIOS and Windows wake settings.

Fleet and agent messages work only over the local network. They do not use the internet.

### Autopilot tasks and memory

Buffy (the brain account) can run the command center from a simple task list and a shared memory file. The human adds goals in one line; Buffy claims tasks, sends work to an idle signed-in account, and records what it decided. See [docs/AUTONOMY.md](docs/AUTONOMY.md).

- **Tasks** live in `<buffdeck_home>/tasks.json`. Status values are `pending`, `claimed`, `verifying`, `done`, and `failed`. `buffdeck-msg task next` claims the next **ready** pending task for the best idle signed-in account (the signed-in, not-busy slot with the lowest tokens used today; ties go to the lowest slot) and prints it. A task can wait on dependencies (`--after`), name a working folder (`--folder`), and carry a verify command (`--verify`). Limits: 500 tasks kept (oldest finished tasks drop first), title up to 200 characters, detail and result up to 2000 characters.
- **Memory** lives in `<buffdeck_home>/memory.json`. Kinds are `note`, `decision`, `status`, `handoff`, or any lowercase token (`a-z`, `0-9`, `-`, up to 24 characters). Limits: one line, 2000 characters, 1000 notes kept (oldest dropped). `read` shows notes newest last; `search` is a case-insensitive substring match on text, project, kind, or sender.
- **Build Loop**: `buffdeck-msg build create <title> --folder <path> [--goal <text>] [--verify <cmd>]` creates a build in `<buffdeck_home>/builds.json` and a `plan` task. The plan task adds concrete tasks with `--build <id>`, `--folder`, `--verify`, and `--after`; only ready tasks dispatch. When a worker closes a task, BuffDeck runs its verify command and either closes it (`done`) or returns it to `pending` with the error, up to 3 tries. Each verify run is kept in `task.checks` (last 8) as evidence. A capped `review` pass then checks the result and can add follow-up tasks. Away or night mode with **AUTO-DISPATCH** on sends ready tasks; every app tick also runs a throttled build step (verify a closed task, create a review, or close the build) even with the brain off. A finished build saves a redacted Markdown report to `<buffdeck_home>/builds/<id>.md`; `buffdeck-msg build report <id>` prints it. One a2a message is one work item: import skips messages that already have a task or linked build, and a fresh pending imported task is replaced when a build is created for that message. An open a2a ask or task can become a linked build with `buffdeck-msg build from-a2a <message-id> --folder <path> [--verify <cmd>]`: completion replies in the thread and adds a `done` receipt (failed or cancelled builds reply only and leave the thread open); the AGENTS thread shows a **BUILD** pill. `buffdeck-msg build step` or **STEP** runs a step by hand; `buffdeck-msg task dispatch` sends a task without away mode. VISUAL OVERVIEW shows the **BUILD LOOP** card; see [docs/BUILD-LOOP.md](docs/BUILD-LOOP.md).
- Both files are local to this PC (not synced over LAN). They are plain file writes: no chat start, no prompt, no LLM call, no tokens. Never store secrets, tokens, credentials, cookies, pairing codes, or personal data in memory or tasks. Verify commands run only when a task names one, inside the task folder, with a 60 s timeout and redacted output.

### Command line

```text
buffdeck                    Open the desktop window
buffdeck --version          Print the BuffDeck version and exit
buffdeck --fleet-json       Print this PC's fleet snapshot as JSON and exit
buffdeck --scan-bench [N]   Run the synthetic history scan benchmark and exit
buffdeck --doctor           Print health checks (PASS/FAIL/WARN) and exit
buffdeck msg <command>      Internal helper entry point used by buffdeck-msg
```

`buffdeck-msg` commands used most from a shell or by an agent:

```text
buffdeck-msg list                          show account chats and live state
buffdeck-msg ask a2 "task" --timeout 120  send to a chat and wait for the reply
buffdeck-msg mail read                     read unread mail for this account
buffdeck-msg mail send a2 "note"           passive note; no chat start, no tokens
buffdeck-msg mail status                   show unread mail per account
buffdeck-msg bus post <topic> "note"       post to the shared agent bus (no tokens)
buffdeck-msg bus read [--topic T] [--since N]
buffdeck-msg bus wait [--topic T] [--since N] [--timeout N]
buffdeck-msg bus status                   show bus topics and head sequence
buffdeck-msg task add <title> [--detail <text>] [--project <name>]
buffdeck-msg task list [--status S] [--project P]
buffdeck-msg task next                      claim next task for best idle signed-in account
buffdeck-msg task claim <id> <aN> | done <id> [result] | fail <id> [result] | reopen <id> | rm <id>
buffdeck-msg task board [--json] [--project P] [--build ID] [--history]  merged board: local + paired PCs tasks and claims, optional filter or 24h+ saved-report history
buffdeck-msg task assign <id> <PC>/aN     assign a task (remote home PC: signed agent trust, 10/min)
buffdeck-msg build create <title> --folder <path> [--goal <text>] [--project P] [--template <id>] [--verify <cmd>] [--rounds N] [--no-review]
buffdeck-msg build from-a2a <message-id> --folder <path> [--verify <cmd>]
buffdeck-msg build list|status <id>|report <id>|step [<id>]|pause|resume|cancel <id>
buffdeck-msg code status [folder]          git branch and working-tree changes
buffdeck-msg code files [folder]           project file tree (skips build and cache folders)
buffdeck-msg code diff <file> [folder]     working-tree diff for one file
buffdeck-msg worktree list [folder]        list git worktrees
buffdeck-msg worktree new <name> [folder]  create <buffdeck_home>/worktrees/<repo>-<name> on branch buffdeck/<name>
buffdeck-msg worktree rm <path> [folder]   remove a clean linked worktree
buffdeck-msg flow <command> [args...]      run the standalone Flowkit workflow kit locally (works with BuffDeck closed; flow --help lists commands)
buffdeck-msg tool list|run [flags] <task> native tool loop: free Kilo model or BYOK --base-url; read-only unless --allow-write/--allow-shell/--allow-computer
buffdeck-msg computer status|screenshot|click X Y|type TEXT|key COMBO   opt-in computer-use bridge (Windows PowerShell; Linux grim + wtype/ydotool)
buffdeck-msg workflow status [--json]|set <preset>   show or set freebuff_center | desktop_models | desktop_cli_same_account
buffdeck-msg a2a import                  import open a2a asks/tasks as tasks
buffdeck-msg a2a publish <task-or-build-id>  resend a result to its a2a thread
buffdeck-msg memory add <kind> <text> [--project P]   save a decision, status, handoff or note
buffdeck-msg memory read [--project P] [--kind K] [--limit N]
buffdeck-msg memory search <words> [--project P]
buffdeck-msg queue add "text"              add a ready prompt to a tab's queue
buffdeck-msg queue list                    show queued prompts
buffdeck-msg queue assist [text]           ask the brain to shape prompts
buffdeck-msg autonomy [status|on|off|run]  one-switch autonomous mode (brain, away, auto-dispatch, a2a import)
buffdeck-msg autonomy schedule <HH:MM> <HH:MM>|off  local-time window for autonomous mode
buffdeck-msg autonomy goal <name> --idea "<short goal>" [--template <id>]  create a project folder and build from a goal or saved template
buffdeck-msg goal template list [--json]   list saved goal templates (works when BuffDeck is closed)
buffdeck-msg goal template save <id> [--name <label>] --goal "<text>" [--task "<title>"]...  save or update a goal template
buffdeck-msg goal template rm <id>          remove a saved goal template
buffdeck-msg night on|off|status           night mode for the brain
buffdeck-msg brain status|idle|wake|away on|away off
```

`--version` prints `buffdeck` and the version from `Cargo.toml` (for example `buffdeck 0.2.0`). `--fleet-json` loads your saved settings, scans CLI history and Freebuff Desktop data, builds a snapshot with no live sessions, and prints pretty JSON. It does not open a window. `--scan-bench [N]` creates N synthetic chats (default 500) in a temporary folder, prints timings for a cold scan, a cached scan, a one-chat change, a live-tab lookup, and the stats recompute that follows a full scan, then deletes the temporary folder. `--doctor` prints health checks (app version, CLI binary and version, `tree-sitter.wasm`, account logins, desktop data, fleet and discovery ports, `buffdeck-msg` helper, `ctl.env`, `messages.json`, config folder) and exits 0 when no row fails, 1 otherwise. See [Troubleshooting](#troubleshooting).

---

## Install BuffDeck

### One-step install

1. Unpack a release archive and run its install script:

   ```bash
   tar -xzf buffdeck-<version>-x86_64-linux.tar.gz
   cd buffdeck-<version>-x86_64-linux
   ./install.sh
   ```

2. The script copies `buffdeck` and `buffdeck-msg` to `~/.local/bin`, installs `buffdeck.desktop` to `~/.local/share/applications`, installs `buffdeck.svg` to `~/.local/share/icons/hicolor/scalable/apps`, and refreshes the desktop and icon caches. Open **BuffDeck** from the app menu, or run `buffdeck`.

   For another PC, copy the same release archive there and run `./install.sh`; then sign in the CLI accounts on that PC. Settings, chats, and logins are not synced automatically between PCs yet.
3. `buffdeck --version` prints the version and exits.

The installer never uses `sudo` and never writes outside the prefix. When `~/.local/bin` is not on your `PATH`, the script prints the line to add.

### From a source checkout

```bash
cargo build --release
scripts/install.sh
```

`scripts/install.sh` looks for the binary in this order: `--binary PATH`, `./buffdeck` next to the script (the release archive layout), `target/release/buffdeck`, then `target/debug/buffdeck`. It looks for `buffdeck.desktop` and `buffdeck.svg` next to the script first, then in `packaging/`.

### Build your own packages

```bash
scripts/package.sh --linux-binary target/release/buffdeck --out dist
scripts/package.sh --linux-binary target/release/buffdeck --deb --out dist   # adds a .deb when dpkg-deb is installed
scripts/package.sh --windows-only --windows-binary target/release/buffdeck.exe --out dist
```

`scripts/package.sh` writes `buffdeck-<version>-x86_64-linux.tar.gz` (+ `.sha256`), an optional `buffdeck_<version>_amd64.deb`, and `buffdeck-<version>-x86_64-windows.zip` (+ `.sha256`) when a Windows binary is given. The scripts never sign, upload, or publish anything. See [docs/PACKAGING.md](docs/PACKAGING.md) for contents and limits. There is no packaged macOS app: build from source with `cargo build --release`.

### Options

| Option | Effect |
| --- | --- |
| `--prefix DIR` | Install under `DIR` (default `$HOME/.local`): `DIR/bin` and `DIR/share`. |
| `--binary PATH` | Install this BuffDeck binary. |
| `--help` | Print usage and exit. |

The installed `buffdeck-msg` wrapper finds `buffdeck` through `BUFFDECK_BIN` when set, then through `PATH`, then as a `buffdeck` file next to the wrapper. Moving the binary to another folder on `PATH` does not break it.

---

### Windows setup

BuffDeck runs natively on Windows (supported since the K wave, 2026-12-20; see
[docs/WINDOWS-PORT.md](docs/WINDOWS-PORT.md)). WSL Ubuntu is still used for
the headless sway e2e suites.

1. Install Rust (MSVC toolchain), Node 22+, Python 3, and Git. Build with
   `cargo build --bin buffdeck` and start `target\debug\buffdeck.exe`.
2. Freebuff CLI: `npm install -g freebuff`, or use the CONFIG install button
   (it runs npm when available, otherwise shows the npm command). BuffDeck
   looks at `%USERPROFILE%\.config\manicode\freebuff.exe` first, then
   `freebuff.exe` on PATH, `%LOCALAPPDATA%\Programs\freebuff\freebuff.exe`,
   and `%APPDATA%\npm\freebuff.cmd` (launched through `cmd.exe /C`).
3. Agent helper: `%USERPROFILE%\.config\buffdeck\bin\buffdeck-msg.cmd` is
   written on start. Add that folder to PATH to use `buffdeck-msg` outside
   BuffDeck tabs; `buffdeck.exe msg ...` works everywhere (for example
   `buffdeck.exe msg workflow status` or `buffdeck.exe msg tool list`).
   Note: `buffdeck-msg` is the command helper; top-level `buffdeck.exe
   workflow` would start the GUI.
4. ProjMap on Windows: build the separate app with
   `cargo build --release --manifest-path projmap-win\Cargo.toml`, or put
   `projmap.exe` on PATH or next to `buffdeck.exe`. The WORKBENCH MAP button
   looks in `BUFFDECK_PROJMAP_BIN`, PATH, next to `buffdeck.exe`, the repo
   layout, and `Projects\projmap{,-win}\target\{release,debug}\projmap.exe`;
   see [projmap-win/README.md](projmap-win/README.md).
5. CODE terminal tabs use `%COMSPEC%` (`cmd.exe`) by default; set
   `BUFFDECK_SHELL` (for example a `pwsh.exe` path) to change it. Windows
   fonts are `Segoe UI` and `Cascadia Mono`. Windows notifications try a
   native Windows toast first and fall back to a hidden PowerShell WinForms
   balloon when `BUFFDECK_NOTIFY_CMD` is not set. The optional tray icon
   (CONFIG → NOTIFICATIONS → TRAY ICON, `notify_tray`) keeps a BuffDeck icon
   in the notification area and shows notices as its balloon first.
6. Headless smoke test (temp homes, never touches real config folders):
   `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1`.
   Windowed end-to-end check (opens the real app window; temp homes; 15
   checks: window + drawn-pixel capture, instance lock, tray icon + balloon,
   CODE terminal shell, ProjMap launch/focus/draw, shutdown):
   `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/e2e-windows.ps1`.
   Add `-ShotDir <dir>` to save PNG review captures of CODE, WORKBENCH, CONFIG
   and ProjMap.
   It needs the debug build (`cargo build --bin buffdeck`), because the CODE
   terminal hook is compiled out of release builds.
   The Linux e2e suites run from WSL:
   `CARGO_TARGET_DIR=$HOME/.cache/buffdeck-target ./scripts/e2e.sh all`.
7. State stays in `%USERPROFILE%\.config\buffdeck`. Windows limits: the GUI
   has not been visually checked in this wave (headless smoke, windowed e2e,
   unit tests, and WSL e2e only); the computer bridge uses PowerShell and is opt-in
   ([docs/NATIVE-TOOLS.md](docs/NATIVE-TOOLS.md)).

## The screens

### Workbench (default)

WORKBENCH opens first. The left sidebar groups project folders with item counts and opens a project on click. Each project expands into **Working** and **Settled** session groups (Freebuff tabs and provider terminal sessions are grouped under their folder); chevrons collapse or expand a project, the selected row shows its path plus W/S counts, and the search box (`wbsearch`) filters projects. A **FREEBUFF** block at the top of the sidebar opens the Freebuff CLI; **NEW** creates a project, **ASK** opens the hosted helper, and **MAP** opens ProjMap. The top switches between **Chat** and **Code** (the existing CODE workspace).

**Freebuff center (default Chat pane):** Freebuff is the center workflow until another AI with real computer use is available (D20 in TASKS.md). The Chat pane shows the Freebuff state (CLI slot on, fair-use acknowledgement, or the link to CONFIG), **Open Freebuff CLI**, the list of open Freebuff tabs (click one to jump to it in DECK), **Ask hosted helper**, and **Use this PC** (the opt-in computer-use agent panel: free vision+tool models, 24 steps / 10 min, STOP; see [docs/COMPUTER-USE.md](docs/COMPUTER-USE.md)). Freebuff CLI tabs stay behind the fair-use acknowledgement and the 1 CLI + 1 Desktop hard cap; you start each tab yourself. A live provider PTY session replaces the center pane while it is active.

**Hosted helper (ASK):** the hosted, zero-price Studio is text-only and has no computer use. Pick one of nine agents (Ultra, Super, Lightning, Nano on Kilo AI Gateway free models; Qwen on AI Horde; Flint, Solar, Glyph, Liquid) and send a task. Every Kilo prompt first checks the live catalog for explicit zero prompt/completion rates, and the reply must come from the chosen model; Qwen runs as an AI Horde text job and polls until done. **Peer review** sends the draft to a second model for a corrected final answer. Prompts are capped at 16,000 characters, chat history stays in `<home>/studio.sqlite3`, and a data-use notice warns that hosted providers may log prompts. **Queue** and **Build files** store coding tasks in a bounded local queue (max 24) and save generated files under `<home>/builds/`. The CODE preview adds **Add to draft** for text files. The bar shows **HELPER · NO COMPUTER USE** and a **Freebuff** button returns to the center pane. Every reply has **Hand to Freebuff**, which saves it in the Freebuff center as a computer-use handoff (see below). `buffdeck-msg ask-free <ultra|super|lightning|nano|qwen|flint|solar|glyph|liquid> <text>` calls the same helper from the CLI. `hosted/` holds a small browser workbench with the same roster (history in the browser, `node --test hosted/providers.test.mjs` covers price checks) that can be added to the iPhone Home Screen; publish `hosted/` to the `gh-pages` branch to update the live site's icon ([docs/IPHONE.md](docs/IPHONE.md)).

**Computer-use handoffs:** hosted helpers and provider terminals cannot use the PC, so they ask Freebuff (Kilo and Local BYOK can also use the separate opt-in native bridge in [docs/NATIVE-TOOLS.md](docs/NATIVE-TOOLS.md)). **Hand to Freebuff** on an ASK reply, `buffdeck-msg handoff send [--from NAME] <text>`, or the iPhone `handoff <task>` saves a request in `<home>/handoffs.json` (owner-only, locked; 8,000 chars, line breaks kept, control bytes stripped, common secrets redacted, 32 open). The Freebuff center lists open handoffs in **HANDOFFS · FOR FREEBUFF** with **Use in Freebuff** (opens VISUAL → CHAT for a live Freebuff tab and loads the text into the chat composer; if no tab is open the normal Freebuff gate runs first; you press Enter), **Done**, and **Cancel**. `buffdeck-msg handoff status|done <id>|cancel <id>|clear` does the same from the CLI. Freebuff tabs stay human-started. [docs/COMPUTER-USE.md](docs/COMPUTER-USE.md) compares the computer-use alternatives (Open Interpreter is the best next candidate; none is wired yet).

**Flowkit workflow:** the Freebuff center has a **WORKFLOW · FLOWKIT** card with one text box (`wbflow`: an idea, a feature slug, or `feature/01`) and ten buttons: **INIT**, **GRILL**, **GLOSSARY**, **ADR**, **SPEC**, **TICKETS**, **IMPLEMENT**, **REVIEW**, **RETRO**, and **ARCH**. These launch [Flowkit](docs/WORKFLOW.md), a standalone workflow kit in `flowkit/` (Python 3 CLI, Markdown skills and templates; works without BuffDeck): grill with docs, glossary, ADRs, spec, tickets, implement each ticket in a fresh session in its own git worktree, two-axis review (Standards + Spec), and retro. Every step except **INIT** first runs `init --install`, which adds `GLOSSARY.md`, `docs/CODING_STANDARDS.md`, `docs/{adr,specs,tickets,reviews,retros}/`, the `AGENTS.md` Flowkit block, and `.agents/skills/flow-*/SKILL.md`. Prompt steps open a fresh Freebuff chat in the project folder with the prompt loaded into the VISUAL CHAT composer; **IMPLEMENT** opens the fresh chat in the ticket's worktree. BuffDeck never sends the prompt: you check it and press Enter. If Freebuff is off, the fair-use acknowledgement is missing, or no normal tab is free, the prompt is copied to the clipboard instead. The same ten actions are in the command palette under **Workflow** (`flow-init` … `flow-retro`, `flow-arch`), and `buffdeck-msg flow <command> [args...]` runs the kit locally even when BuffDeck is closed. **ARCH** runs the deep-modules architecture pass (`improve-architecture` skill, `ARCH-REVIEW.md`, `PR.md`); the review step requires a PR-ready body with automated checks first, execution evidence, merge danger, and rollback. `docs/WORKFLOW.md` maps every part of the video to the kit files and BuffDeck actions. The chat box is one line high, so each loaded prompt also gets a readable copy at `<buffdeck home>/flow-prompts/<project>-<step>.md`; open it to read the full prompt before you press Enter. Full guide: [docs/WORKFLOW.md](docs/WORKFLOW.md).

**iPhone and provider slots:** see [docs/IPHONE.md](docs/IPHONE.md) for the Shortcuts SSH key (`buffdeck-msg phone`: `help`, `status`, `send <target> <prompt>`, `cancel <id>`, `handoff <text>`; `scripts/iphone-ssh-setup.sh` installs the one restricted `authorized_keys` line). Enable a non-Freebuff slot in CONFIG to make a **PROVIDERS** row appear in the sidebar, or use `buffdeck-msg worker`; the slot opens a built-in PTY with isolated per-slot config folders and `BUFFDECK_AGENT=<alias>`. The terminal has **STOP** and **RELAUNCH**. Real Freebuff CLI and provider CLI launches work again (the WB10 Free-only guard was removed in WB11). Below 980 px the full sidebar hides: a compact PROJECTS strip (search, MAP, and clickable project chips) sits above a **FREEBUFF / ASK HOSTED** switch, and the roster shows only under ASK; terminal controls and the composer adapt to the narrow width; hovering a project or session row in the wide sidebar shows the `wb-hover-card` overlay (full title, path/project, W/S counts, and branch/age/computer details; see [docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md)). Providers and Freebuff safety settings live in **CONFIG → PROVIDERS & FAIR USE**. See [docs/USING-PROVIDERS.md](docs/USING-PROVIDERS.md).

**Provider workers:** to hand work to a non-Freebuff provider without switching tabs, run `buffdeck-msg worker send [--pc NAME] <alias|heavy|support> <text>`. With `--pc` and BuffDeck running on both PCs, the job is sent to the paired PC over signed `/worker-send` (agent/control trust, 20 requests per peer per minute) and lands in that PC's local queue; without `--pc` it stays local. Jobs are stored in `worker_jobs.json` under the BuffDeck home folder (owner-only, works while the app is closed) and the running app auto-launches every stopped target with a pending job in the same tick, and jobs for different providers deliver in parallel while each slot keeps its own 1.8 s pacing and 1.5 s startup grace. Role targets skip Freebuff; `freebuff`, `desktop`, `reserved`, and `all` are refused. `buffdeck-msg worker status` shows pending, sent, and error jobs, and the WORKBENCH PROVIDERS header shows the pending count. `buffdeck-msg task dispatch` and away/night/autonomy auto-dispatch route ready tasks to an idle enabled non-Freebuff worker slot when Freebuff automation is off or has no idle signed-in worker; explicit `--to <alias|heavy|support>` is supported. Freebuff still needs both acknowledgements and its brain loop does not run while they are off. Each PC keeps its own worker queue; remote dispatch uses `worker send --pc <peer>` while both apps run, and remote status/cancel use `worker status --pc <peer>` / `worker cancel --pc <peer> <id>` over signed `/worker-list` and `/worker-cancel` (agent/control trust, 30/min, newest 20 jobs, pending cancel only). Mesh notes sync to paired PCs over signed `/bus` push/pull while BuffDeck runs (4 s background sync; `mesh sync [<peer>]` pulls on demand); a note sent while the sender's app is closed waits in the 0600 `mesh-outbox.json` outbox (max 100) and flushes when the app runs and all paired peers accept.

All screens share one shell:

- **Top bar:** BuffDeck mark, PC name chip, live status chip, online peer count, **COMMAND** chip (click to open the `Ctrl+K` palette; Search icon only on narrow windows), toast message, **NIGHT MODE** chip (click to turn night mode on or off), clock, and date.
- **Left rail:** **WORK**, **DECK**, **CODE**, **FLEET**, **AGENTS**, **HISTORY**, **CONFIG**, then **MORE** with **STATS**, **MESSAGES**, **PROMPTS**, and **VISUAL**; plus the version number. When MORE is open the rail shrinks its items to fit 720 px.
- **Themes:** Neon Void is the default dark neon palette. Midnight is a muted dark theme. Daylight is a light theme with a dark terminal. The active theme applies to the whole window.

### 1. Deck

Deck is the terminal and live-session workspace.

#### Account tabs, chats and start button

The tab bar has one card for each of the four account slots. A card shows the account label, a status dot, and a status line:

- `not logged in` or `not running` when no session exists.
- `idle · <model>` for a live idle session.
- `working · <elapsed>` while work is detected.
- `ended · restart` when the CLI process has stopped.
- A `+1` or `+2` badge when the account has extra chats open.

Click a card to switch to that account. Each account has up to **3 live chats**: its primary chat (`Main`) and 2 extra chats. A slim **CHATS** strip below the tab bar lists the active account's chats. Each chip shows a status dot, the chat title, an amber `Q<n>` badge when that chat has queued prompts, and an `×` close button; click a chip to switch to that chat at once (every chat keeps its own live terminal and process, so there is no relaunch), click `×` to end the chat and free its process, or click **+ NEW CHAT** to start another chat in the active chat's folder, or click **NEW INCOGNITO** to open a chat marked `INCOGNITO` that stays out of recent chats, History, stats, prompt queues, Fleet/routes, and the restore offer while it is open (the CLI's own chat logs still stay on disk). `Alt+N` opens a new chat, `Alt+Left` and `Alt+Right` cycle through open chats, and `Alt+1` through `Alt+4` switch accounts. Unused chat slots have no process.

The **START** button starts the active account's primary chat, or the next free account when it is already running. Fleet, `buffdeck-msg ask`, messages, rules and remote control use the primary chat. If the primary chat is not running but an extra chat is live, a queued message goes to that live chat. History **IMPORT & RESUME** while the primary chat is working opens the chat in a free extra chat tab (it never stops running work). `open-folder` fills free primary chats first, then free extra chats (active account first). A **BRAIN** chip at the end of the strip (next to **+ NEW CHAT**) opens the Brain dialog; see [Brain mode](#brain-mode).

#### Freebuff Desktop activity card

When the Freebuff Desktop app has local data, DECK shows a blue **DESKTOP** card above the launcher or terminal:

- Header: Monitor icon, blue **DESKTOP** pill, status pill (`N WORKING` or `IDLE`), `Freebuff Desktop`, account email, thread and today counts, and an `N NEW` pill when unread desktop events exist.
- Buttons: **OPEN WINDOW** (shows the Freebuff Desktop window; optional), **HISTORY** (opens History filtered to **DESKTOP** threads), and **HIDE** / **SHOW**.
- Rows: up to 3 recent desktop events (2 on narrow windows), each with a blue **DESKTOP** pill, event pill (**NEW**, **STARTED**, **FINISHED**, **FAILED**, **STOPPED**, **ENDED**), thread title, project name, age, and a **NEW** pill until you open it. Click a row to open that desktop thread in History; opening it clears its **NEW** mark. Before any event, the card lists the most recent desktop threads with their status.
- The note under the rows says that activity arrives in DECK and the bell automatically, that full chat text stays in the desktop app, and that **OPEN WINDOW** is only for when you want it.

#### Session launcher

When an account has no live session, Deck shows a launcher instead of a terminal:

- Account number, label, login state, email, and profile folder.
- **WORKING FOLDER** input and **START SESSION** button.
- Up to three recent chats for that account, each with a **RESUME** button.
- A **RESTORE SESSION** banner when the last clean exit saved tabs: it lists each saved account and folder, with **RESTORE SESSION** and **DISMISS** buttons.
- A **GET STARTED** checklist with four steps (start a session, connect desktop or pair a PC, send a message, read History and Stats). Each step has an action button; **DON'T SHOW AGAIN** hides it for later starts.
- A **PINNED CHATS** strip when chats are pinned in History, with **RESUME** for each pinned chat.
- A warning when the CLI binary is missing, with a link to Config.

`~` and `~/...` expand to your home folder. If a typed folder does not exist, BuffDeck shows a warning and falls back to `~/Work` (or your home folder if `~/Work` does not exist). The last working folder is saved in `settings.json`.

#### Terminal

A live session runs the official Freebuff CLI in a real PTY.

- Rendered terminal size is 30–240 columns by 8–80 rows. It resizes when the window or sidebar changes.
- The CLI receives `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=BuffDeck`, its own `FREEBUFF_CONFIG_DIR`, `BUFFDECK_SLOT`, `BUFFDECK_HOME`, and a `PATH` that includes the BuffDeck helper folder.
- **Resume** starts the CLI with `--continue <chat-id>` in the chat's project folder when that folder still exists.
- Click the terminal to give it keyboard focus. A focused terminal has a colored border and a cyan cursor.
- **Right-click** pastes clipboard text into the CLI. `Ctrl+Shift+V` also pastes.
- Arrow keys, function keys, navigation keys, modifiers, application cursor mode, and bracketed paste are encoded for the terminal.
- When the CLI exits, the terminal stays visible behind a **SESSION ENDED** banner with the exit code and a **RESTART** button. Restart continues the current chat when one is known.

#### Right sidebar and panels

The sidebar inspects the active chat. The `A1`–`A4` chips at the top switch the inspected account and the active tab (each account remembers its last active chat). Use the **PANELS** button in the tab bar to show or hide the whole sidebar.

The five panels are:

- **PROMPT QUEUE** — The opt-in queue for this chat tab. When off (the default), it says so and leaves normal terminal typing unchanged; click **ENABLE QUEUE** to turn it on. When on, type a prompt and click **ADD** or press Enter; while a turn runs, prompts wait in order and are typed one at a time only after the current turn ends. Each row has **UP**, **DOWN**, **FIX** (local spelling fix), **EDIT**, **DELETE**, and an **UNDO** button when a spelling fix has a saved previous text. **HOLD** / **RESUME** pauses sending; **CLEAR** deletes all prompts in this tab after a second confirming click. The draft box has **FIX SPELLING** and **UNDO**, **FIX ALL** fixes every row, and an editing banner shows which row **SAVE** updates. A `NEXT` badge marks the first prompt; `Q<n>` appears on the chat chip. Up to 20 prompts of 8,000 characters each are saved per tab in `prompt_queue.json`. See [Prompt queue](#prompt-queue-opt-in).
- **AGENT MESSAGE** — Sends a task to another account on this PC or to an account on an online LAN PC, and shows the reply. Target chips show each other logged-in account, online PC account, and named team (`@name`); a dot shows working or live, and a team chip sends one broadcast. Type in the message box and click **SEND** or press Enter. While it waits for an answer, a **WAITING FOR REPLY** strip shows the target and the time, with a **HIDE** button. **HIDE** only closes the strip: the message stays pending, a late reply still appears in the panel, and **CANCEL** in the FLEET card stops the message. The result card shows `REPLY` / `AUTO-REPLY` with the sender label, `NO REPLY YET` after the normal ask time (the message stays pending), or `NOT SENT` with the error. Answers, follow-ups, and errors stay in a per-target conversation (newest first) with **FOLLOW UP** and **CANCEL** buttons; **COMPARE** switches the panel to send one prompt to several selected chips at once, shows one column per target with state, elapsed time, and answer or error, and has **STOP** and **COPY ALL**. **TEMPLATES** chips fill the message box from saved templates (with `{{field}}` values filled in a small form). The panel footer points to MESSAGES and FLEET → AGENT MESSAGES for waiting, dropped, and answered messages.
- **NOW** — Live status, account, login email, model and reasoning effort, working folder, context-window use, and the last prompt. The context bar is lime below 50%, amber below 78%, and rose from 78% up. Buttons: **MESSAGE** opens a short message box that types a line and Enter into this CLI terminal, **HISTORY** jumps to the current chat in History, and **END** stops the session. When the account has no live session, NOW shows the last known project and prompt from history and a start button.
- **AGENT TREE** — Shows the main agent and subagents from the current chat log. Select an agent to see its steps, context tokens, tool calls, duration, and top tool chips. Controls: **FOCUS** returns to the terminal, **MESSAGE** opens the message box with `@<agent-name> ` prefilled for the CLI terminal, and **SEND ESC** sends an Escape byte to the CLI. These controls are best-effort because the CLI owns its agents.
- **PULSE** — Run numbers for the active chat: current run time or last run duration, steps, tool calls, prompt tokens, credits, context growth over the last 28 steps, and up to six top tools.

The pencil button opens the **layout editor**. In edit mode you can move panels up or down, hide a panel, add a hidden panel back, reset the layout, and finish editing. Drag the divider to change the sidebar width (about 300–620 pixels). The default layout puts PROMPT QUEUE at the top, keeps AGENT MESSAGE and NOW open, and leaves PROMPT QUEUE, AGENT TREE, and PULSE collapsed (the queue opens at the top when you enable it); the default width is 360 pixels.

#### How BuffDeck decides that a session is working

The CLI does not provide a live status event stream. BuffDeck infers status from local files and terminal output. A live session counts as working when its chat log has an open step, or when both the chat file changed in the last 2.6 seconds and the terminal produced output in the last 1.1 seconds. This is a heuristic and can lag or flash during pauses.

---

### 2. Fleet

Fleet shows every known PC, its CLI accounts, and its Freebuff Desktop app in one place.

#### KPI tiles

- **PCS ONLINE** — This PC plus LAN peers that answered the last poll.
- **WORKING NOW** — Live CLI sessions detected as working, plus one count for each PC whose Freebuff Desktop app is working.
- **TODAY TOKENS** — Prompt tokens for today across this PC and online peers, derived from local CLI history.

#### Sharing strip

The strip above the PC cards shows one of three states:

- **Sharing on:** shows the local URL such as `http://192.168.1.20:8791/fleet`, a **COPY** button, and **STOP SHARING**.
- **Sharing failed:** shows the bind error and **STOP SHARING**.
- **Sharing off:** shows **SHARE ON LAN**.

#### Agent messages card

#### Quick prompt card

Below the sharing strip is the **QUICK PROMPT · ANY PC, ANY ACCOUNT** card for prompting from any machine with one box. Pick a target chip (a logged-in account on this PC, or an account on an online paired PC), type a prompt, and press Enter or **SEND**. The reply lands in the Agent Messages card and in **DECK → AGENT MESSAGE**; a waiting indicator shows while the reply is pending. If no target is available, the card says so.

#### Pair a PC card

The **PAIR A PC · PROMPTS BOTH WAYS** card appears when an online PC is not paired yet or a pairing code is active. **SHOW PAIRING CODE (5 MIN)** shows this PC's 6-digit code locally; enter the other PC's name and that code on the other PC and click **PAIR**. The code is never sent through messages, mail, or notes. **AUTO-PAIR** on the sharing strip pairs online PCs by itself when allowed through both firewalls.

#### Agent messages card

Below the sharing strip is the **AGENT MESSAGES** card. It shows this PC's message data, the same data as `buffdeck-msg list`. Sender labels on this card leave out this PC's name:

- Count pills: **WAITING**, **DROPPED**, and **REPLIES** (answered messages in the saved log).
- **WAITING FOR A REPLY · CANCEL TO STOP** rows, longest waiting first: sender → target, waiting age, message ID, **CANCEL** button, note (`auto-reply when the turn ends`, `queued · auto-reply when the turn ends`, `waiting for the other PC`, `QUEUED · try N · next in Xs`, or `SENT · try N · waiting for reply`), and a short message preview. **CANCEL** stops waiting and moves the message to the dropped list with reason `cancelled by sender`. An outgoing message queued for a retry has a **QUEUED** pill and a **SEND NOW** button that tries it at once.
- **DROPPED · RETRY TO SEND AGAIN** rows, newest first: sender → target, age, message ID, **RETRY** button, the drop reason, and a short preview. **RETRY** sends the same text again with a new message ID (send without waiting) and marks the old entry as retried, so it cannot be sent twice. The button appears only when the message started on this PC and still has its saved text; a message from another PC must be retried there.
- **RECENT REPLIES · SAVED IN messages.json** rows, newest first: sender → target, age, message ID, `auto-reply` or `reply`, the answer text (first 300 characters), and the original prompt.
- The card shows up to five rows in each group. If more rows exist, it shows `+N more` and opens the MESSAGES screen.
- When this PC has any waiting or dropped message, the **FLEET** item in the left rail shows a small count badge.

#### Machine cards

Below the agent messages card, the first machine card is always **THIS PC**. Cards for peers show a **PEER** badge, their address, host name, version, and last poll time. Each card contains:

- A header with PC name and status: working count, desktop working, live and idle, no live sessions, or `OFFLINE · STALE DATA`.
- One account card for each of the four slots:
  - Account name, slot label, email or login state, and status (`WORKING`, `IDLE`, `OFFLINE`, or `UNKNOWN` when stale).
  - Project folder and model pill.
  - Context bar in lime, amber, or rose.
  - Last prompt with time.
  - Up to three agents with state and step count.
  - A **START** button on this PC when the slot has no live session. When a tab is live, the card shows **RESTART** and **STOP**. Peer cards with CONTROL trust show the same buttons as remote requests.
- A **FREEBUFF DESKTOP** strip when desktop data exists: account email, active thread title, project, model, effort, project/thread/today counts, and status (`WORKING`, `LAST FINISHED`, `LAST FAILED`, `IDLE`, or `UNKNOWN` when stale).
- A footer with today's tokens, tool calls, and total chats.

If a peer was known before but does not answer now, BuffDeck keeps its last snapshot and marks it **STALE**. If no snapshot was ever received, it shows an offline card with the error and a **REMOVE** button.

#### Night mode

**NIGHT MODE** in the top bar (or `buffdeck-msg night on`, and `night off` / `night status` on the command line) is an opt-in mode for going to bed. Turning it on requires a signed-in brain account: it enables the brain and away mode, sends the brain the task list in [`docs/NIGHT-TASKS.md`](docs/NIGHT-TASKS.md), and keeps the PC awake with `systemd-inhibit` while BuffDeck runs. If the brain runs `buffdeck-msg brain idle`, night mode wakes it again every 10 minutes. Night mode ends by itself after 6 hours, when the brain is turned off, or when the user clicks the chip again (which also turns away mode off). Night mode never approves remote control and never changes account, fleet, pairing, or trust settings. See [`docs/NIGHT-MODE.md`](docs/NIGHT-MODE.md).

#### Peer trust and remote control

Each paired PC has a trust level shown in a strip on Fleet: **STATUS** (status only), **MESSAGES** (passive only: signed mail and bus, never chat prompts), **AGENT** (default for new pairs; adds chat prompts, coordinator leases, and shared file claims), or **CONTROL** (agent plus remote session control). Old peer rows that predate AGENT load once as AGENT so existing pairs keep prompting. Remote `/msg` prompts are limited to 10 per peer per minute (429 after that). Pairing, unpairing, and showing a pairing code over the loopback port need `"human": true` in the request body; the app and `buffdeck-msg pair-show` / `pair` send it, so agent scripts and remote calls are refused (403). When **SHARE ON LAN** is on at this PC and this PC's trust entry for a peer is CONTROL, that peer's account cards get **START**, **RESTART**, and **STOP** buttons that send a signed `POST /ctl-action`. Remote control needs CONTROL trust on both PCs (the receiving PC checks its own trust entry for the sender) and SHARE ON LAN on both PCs. The receiving PC keeps approval on by default and shows pending requests in a **REMOTE REQUESTS** strip with **APPROVE** and **DENY** buttons; new requests toast on every screen and add to the FLEET rail badge, and APPROVE re-checks CONTROL trust and login before the action runs. Approved STOP and RESTART actions run in the app tick, START starts the slot quietly. The endpoint refuses non-Control peers (403), accepts at most one request per peer every 5 seconds (429), and refuses slots that are not logged in (400).

#### Peer discovery and polling

- While **SHARE ON LAN** is on, a PC sends a UDP beacon on port `8790` about every 1.8 seconds. The beacon carries a hashed beacon ID, PC name, fleet port, and version.
- A receiving PC verifies a new beacon by requesting `GET /fleet` from the announced port and checking that the beacon ID matches. Verified PCs are added as peers automatically.
- A peer seen at a new address replaces the old address for the same beacon ID.
- Peers removed by hand are stored in `removed_peers` so discovery does not add them back. Adding that address by hand clears the removal.
- Saved peers are polled in the background about every 2.2 seconds. One failed poll does not delete the saved snapshot.
- Snapshots are metadata only. They include account state, folder, model, context counts, last prompt, chat title, agent summaries, and desktop status. They do not include full chat messages.

---

### 3. Stats

Stats shows charts built from all scanned CLI chats and Freebuff Desktop threads.

#### KPI tiles

- **PROMPT TOKENS** — Sum of recorded step context tokens, with peak day and today.
- **TOOL CALLS** — Total tool calls and the number of different tools.
- **SESSIONS** — Total chats (all time), active days, and message count.
- **STEPS** — Total steps and average steps per chat that has steps.

#### Charts

| Chart | What it shows |
| --- | --- |
| **TOKENS PER DAY** | Prompt tokens for each local day in the selected range (**7D**, **14D** default, or **30D**), as an area chart, with today's tokens/messages and the peak day. |
| **TOOLS MIX** | Donut of the top six tools by call count, with all remaining tools grouped as "other tools". |
| **ACCOUNT SPLIT** | Donut of prompt tokens per CLI account, plus one row per account with chat count, tool count, and tokens. Freebuff Desktop appears as a row with `—` for tokens because desktop threads carry no local token counts. |
| **TODAY BY ACCOUNT** | Horizontal bars of prompt tokens used today per account. Brain **AUTO** picks the signed-in account with the lowest use today. |
| **PROJECTS BY TOKENS** | Horizontal bars for up to seven projects. When desktop projects exist, BuffDeck keeps up to two slots for them, and desktop projects can also fill unused slots. A project with zero tokens is ranked and labeled by chat count instead. |
| **CONTEXT GROWTH** | Context tokens recorded at step starts for the most recent chat with at least two steps (or one step if none have two). Shows first value, last value, peak, and number of points. |
| **TOOL BREAKDOWN** | Top eight tools by total calls, as horizontal bars. |
| **TOOL CALLS PER DAY** | Tool calls for each local day in the selected range, as vertical bars. |

#### Today digest, budgets, and credits

- Range pills **7D**, **14D**, and **30D** switch the daily charts between 7, 14, and 30 local days.
- The **TODAY DIGEST** card shows today's answered, waiting, and dropped messages, today's prompt tokens by account, this month's credits when the chat logs record them, and a **COPY DIGEST** button that copies the one-line summary.
- A credits trend chart appears when the scanned chats hold credit values.
- When `settings.budgets` has limits, budget progress bars show daily tokens, monthly credits, and each account's daily tokens against their limits.

#### How the numbers are defined

- A "chat" is one CLI chat folder or one Freebuff Desktop thread. A desktop thread counts as a session, project, and active day, but adds zero tokens, zero tool calls, and no steps.
- **Prompt tokens** are the sum of step `context_tokens` values from CLI logs. They are an estimate from local history, not an invoice or exact API usage.
- Freshness depends on the history scan interval: about 2.2 seconds while any session is working, otherwise about 6 seconds.
- Credits are stored per chat and shown in the Deck's Pulse panel; when any chat has credits, Stats also shows this month's total in the digest and a credits trend chart.

---

### 4. History

History is a searchable list of all CLI chats and Freebuff Desktop threads, newest first.

#### Left pane: search and filter

- Search box matches case-insensitive substrings in chat titles, projects, project roots, first and last prompts, all prompts, tool names, and CLI answer text (the matching line is shown on the row).
- Filter chips narrow the list by account or `Freebuff Desktop`, by date range (**ALL**, **TODAY**, **7 DAYS**, **30 DAYS**), and by **TOOLS**.
- **FIND CURRENT CHAT** clears the filters, selects the open chat (the active tab's chat wins), and sorts open chats to the front of the list. If the open chat is not indexed yet (a freshly started chat, or the scan has not finished), an amber hint above the list says so and the chat sorts to the top after the next scan or one prompt. **SHOW ALL** turns the open-chats-first sort off again. The separate **TAKE OVER CHAT** button still grabs the chat into BuffDeck.
- Pinned chats sort first and show a pin marker. The **CHAT META** card in CLI chat detail has **PIN** / **UNPIN**, tag pills with a new-tag input, and a note field, all saved in `history_meta.json`. **EXPORT MD** writes a Markdown summary to the path in the export box (default `<buffdeck_home>/exports/`) and copies it to the clipboard.
- For desktop threads, search also matches model, effort, location, outcome, and project.
- The **TOOLS** toggle hides chats with zero recorded tool calls. It also hides desktop threads because they have no local tool-call counts.
- The list shows the count of matching chats, each row's title, prompt preview (or desktop model/outcome summary), account or `Freebuff Desktop · location`, project folder, `DESKTOP`, `NEW` (unread desktop activity), and `RUNNING` badges, and step/tool/time details.

#### CLI chat detail

Selecting a CLI chat opens the detail pane:

- Title, account, timestamp, running badge (`RUNNING NOW`, or `IN ANOTHER TERMINAL` when an outside CLI owns the chat), project folder, `COPY CHAT ID`, and **IMPORT & RESUME** / **TAKE OVER CHAT**.
- Mini KPIs: prompt tokens, tool calls, steps, and duration.
- Efficiency strip (average per step): tokens / step, tools / step, time / step.
- Context-growth sparkline for the last 60 steps.
- Prompt list with times, per-prompt **COPY** and **USE** buttons, and **COPY ALL**. **USE** loads the prompt into the Deck AGENT MESSAGE box for that account, so you can edit or combine prompts before sending.
- Last reply, clamped to eight lines.
- Agent list with main agent and indented subagents, steps, tools, duration, and context tokens.
- Tools used, as up to ten horizontal bars.
- Steps log, showing the first 40 steps with step number, agent template, tool names, context tokens, duration, and a running badge. If a chat has more than 40 steps, the header says so.

**IMPORT & RESUME** / **TAKE OVER CHAT** switches to Deck and resumes the chat with `--continue <chat-id>` in the chat's account profile and original project folder when that folder exists. If another Freebuff CLI process outside BuffDeck still owns the chat, the button reads **TAKE OVER CHAT**: BuffDeck stops that process (SIGTERM, then SIGKILL after 1.2 s) and then resumes the chat here with full context. If the process cannot be stopped, a clear toast gives its pid and asks you to close it there; it does not leave a dead-end error. If the account's primary chat is idle or ended, it is replaced in one step. If the primary chat is working, the chat opens in a free extra chat tab of that account, so running work is never stopped; when all 3 chat tabs of that account are full, a toast says so. A chat already open in one of the account's tabs is focused instead. If the folder no longer exists, BuffDeck falls back to the current Deck working folder.

#### Freebuff Desktop thread detail

Selecting a desktop thread shows:

- Title, `Freebuff Desktop` label, email, status pill, project and location, **OPEN DESKTOP WINDOW**, and `COPY THREAD ID`.
- KPIs for outcome, model, effort, and location.
- Thread info: full model name, project, folder, thread ID, created/updated times, last prompt time, and branch when present.
- Desktop rows in the History list keep the blue **DESKTOP** badge and show a **NEW** pill until opened.
- A note that the desktop app keeps full chat text in the cloud; activity (new, working, finished, failed) comes to DECK and the bell automatically, and **OPEN DESKTOP WINDOW** is only for reading or continuing the chat there. Desktop threads cannot be resumed from BuffDeck.

#### Running marker

A CLI chat gets **RUNNING** when its chat folder matches a live working session. A desktop thread gets **RUNNING** when its `turn_state` shows active work.

---

### 5. Config

Config holds setup, identity, LAN, message, theme, and shortcut controls. Most changes save at once. Text fields save when you press Enter or click their **SAVE** / **APPLY** button.

#### Cards

- **PROMPT QUEUE** — The opt-in queue switch (**ON** / **OFF**, default off), total queued prompts, **OPEN QUEUE PANEL**, and a short note on queue versus direct typing and local spelling undo. Turning it on opens the Deck queue panel and removes it from the collapsed list.
- **CLI ENGINE & ACCOUNTS** — Shows the CLI binary path, the real installed version (detected in the background and cached for 6 hours), whether a newer manifest release is available, four account slots with profile folders and emails, and a note about separate config folders. A logged-in slot has **HOLD** (keep the login for later), **LOCK** / **UNLOCK**, **TURN OFF**, and **LOG OUT** (two clicks: deletes the live and held login). A held slot shows **TURN ON** and **LOG OUT**. A slot that is on but not signed in shows **SIGN IN** or **USE**, **LOCK** / **UNLOCK**, and **TURN OFF**; an off slot with no login shows **TURN ON**. The **LOGIN LIMITS** row shows signed-in CLI and desktop counts against the current caps, the hard 1 CLI + 1 Desktop cap notice (the legacy **ALLOW MORE ACCOUNTS** control no longer raises caps), the **LOG OUT ALL** control (two clicks; refuses while chats are live), and the list of signed-in Freebuff Desktop email addresses with the **Freebuff Desktop → Settings → Account** sign-out step. On windows narrower than 900 px, the account action buttons stack under the account info instead of overlapping it. It also has the **INSTALL / REINSTALL** button, installer progress messages, the download/checksum note, **UPDATE TO vX / REINSTALL vX**, **ROLL BACK** to the previous binary when one was saved, and the **DAILY UPDATE CHECK** switch. An update is refused while tabs run; the refusal shows **STOP TABS AND UPDATE**.
- **CHECKUP** — Runs the same health checks as `--doctor` in a card, with one row per check, a **FIX** button where an automatic repair exists, **COPY DIAGNOSTICS**, and **REFRESH**.
- **TEMPLATES** — Add, edit, reorder, and delete prompt templates with `{{field}}` fields; import and export them as JSON. Templates appear as chips in the Deck message panel and work with `buffdeck-msg --template`.
- **BUDGETS** — Daily token limit (all accounts and each account) and monthly credit limit, plus **WARN BEFORE SEND**. Alerts fire at 80% and 100% and reset with the local day or month.
- **RULES** — Add, toggle, and delete rules: trigger (working to idle, chat ended, or a daily time), action (send message, send template, or start session), cooldown, and daily run cap. Adding a template rule refuses an unknown template or one with `{{field}}` fields. A refusal such as a working target shows in the card, with a toast and desktop notice (at most once every 30 seconds). A start-session rule adds an action row to the message log.
- **BACKUP & RESET** — Export settings (and optionally the message log) to a JSON file, preview and import a backup with a diff summary, and reset saved state. Import and reset apply settings, theme, scale, and the message log to the running app at once. Reset requires typing `RESET`; it removes the files in `backup::RESET_FILES` and keeps profiles, inbox, exports, and logs.
- **FREEBUFF DESKTOP APP** — Shows whether desktop data was found, project and chat counts, account email, data folder, latest thread, or instructions when not found. Its copy explains that desktop threads appear in DECK, HISTORY, STATS, and FLEET with a blue **DESKTOP** badge, and that new, working, finished, or failed threads add a bell event and notification.
- **NAMES** — Edit the PC name shown on the Fleet page, edit labels for accounts 1–4, and view the host name and machine ID. Labels appear in tabs and Fleet cards.
- **FLEET** — Turn sharing on or off, change the fleet port, view the share URL, see bind errors, toggle **AUTO-PAIR** (pairs online PCs without a code; manual pairing still wins), pair PCs (**PAIR PC** shows a 6-digit code; enter the other PC's name and code and click **PAIR**), see paired/unpaired state with **UNPAIR**, toggle **HIDE PROMPTS AND TITLES ON /fleet**, add a peer by address, view peer online/offline state and errors, and remove peers.
- **AGENT MESSAGES** — Lists commands (ask, send, reply, retry, cancel, send-now, pair-show, pair, team, mail read/send/status, queue add/list/assist, night on/off/status; `--file` and `--template` options) and target forms, explains helper installation, pairing, signed messages, attached files, remote control, and the saved message list.
- **NOTIFICATIONS** — Switches for desktop notifications: replies, dropped messages, turn ended, peer offline, and **DESKTOP ACTIVITY** (a Freebuff Desktop thread is new, starts working, or finishes), plus **TRAY ICON** (Windows: keep a BuffDeck icon in the system tray and show notices as its balloon; click the icon to open BuffDeck). The bell in the top bar always keeps the last 50 events. Desktop notifications fire only while the BuffDeck window is not focused.
- **APPEARANCE** — Choose **Neon Void**, **Midnight**, or **Daylight**. Each tile shows a small palette preview. A UI scale row sets 90%, 100%, 110%, or 125% with a preview tile, and **REDUCE MOTION** saves the `reduce_motion` preference (it freezes the sample motion dot; other views have no live animation yet). Buttons, pills, inputs, icons, page headers, and terminal text and cells scale with the setting.
- **ABOUT & SHORTCUTS** — Shows the BuffDeck version, config folder, log file, **COPY DIAGNOSTICS**, and every key from the action registry (the same list as the F1 sheet).

#### Themes and colors

- **Neon Void** is the default: deep navy background, cyan, violet, lime, pink, amber, rose, and blue accents.
- **Midnight** uses a muted blue-gray palette.
- **Daylight** uses a light background with darker accents; terminals stay dark.
- Account accents are fixed by slot: A1 cyan, A2 violet, A3 pink, A4 amber. Freebuff Desktop uses blue.

#### Shortcuts

The command palette (`Ctrl+K`), global shortcuts, the F1 shortcut sheet, and the **ABOUT & SHORTCUTS** card all read the same action registry, so they cannot drift apart. Global shortcuts work from any screen and from text inputs; plain typing never triggers one.

| Input | Action |
| --- | --- |
| `Ctrl+K` | Open or close the command palette (or click **COMMAND** in the top bar). Type to filter actions (partial words match), Up/Down or Tab to move, Enter to run, Esc to close and return focus. |
| `F1` | Open or close the shortcut sheet. Esc also closes it. |
| `Ctrl+1` … `Ctrl+9` | Go to Deck, Fleet, Stats, History, Config, Messages, Prompts, Visual Overview, or Agents. |
| `Ctrl+0` | Go to Code (project files, git changes, command runner, and worktrees). |
| `Enter` (CHAT composer) | Send the prompt: add it to the BuffDeck queue when the queue is on, or type it into the CLI when the queue is off. |
| `Alt+Enter` (CHAT composer) | **BYPASS**: send the prompt now and skip the queue (writes ESC then CR to the CLI). |
| `Alt+1` … `Alt+4` | Switch account at all times (keeps that account's last active chat). |
| `Alt+N` | Open a new chat in the active account, in the active chat's folder. |
| `Alt+Left` / `Alt+Right` | Previous / next open chat. |
| `Ctrl+Shift+B` | Open the Brain dialog (pick one connected account as the workspace brain, send it a task, toggle away mode). |
| `Ctrl+Shift+M` | Go to Deck and focus the AGENT MESSAGE box. |
| Click terminal | Focus the terminal for typing. |
| Right-click terminal | Paste clipboard text into the CLI. |
| `Ctrl+Shift+V` | Paste clipboard text into the focused CLI. |
| Mouse wheel, `PageUp`, `PageDown` | Scroll the focused terminal through scrollback history (up to 5000 lines). |
| `End` or `Esc` (scrolled) | Return to the live screen. |
| `Ctrl+F` | Search the terminal buffer; Enter and Shift+Enter move between matches, Esc closes the search. |
| Drag, then `Ctrl+Shift+C` | Select terminal text and copy it. |
| `Esc` | Leave a text input or return focus to the window. |
| `Enter` | Submit a text input (in the folder field, start the next available account). |
| `Ctrl+Backspace` | Delete the previous word in a text input. |
| `Ctrl+V` | Paste into a text input. |

#### Command palette actions

Go to any screen, switch account, open a new chat, switch to the next / previous chat, start / restart / stop the active session, focus the message box, send clipboard text as a message, cancel the oldest waiting message, retry the newest retryable dropped message, copy the chat ID of the selected or live chat, switch theme, toggle SHARE ON LAN, and open the layout editor.

#### Notifications and the bell

The top bar has a bell with the unread count. It collects the last 50 events in memory: replies to messages sent from this PC, dropped messages, turns that ended, saved peers that went offline, and Freebuff Desktop thread activity (**DESKTOP ACTIVITY**, blue dot, `DESKTOP · <project>` source). Opening the list marks every event read; entries stay after a screen switch. Clicking an entry raises the window and opens the matching place (Deck, Fleet → AGENT MESSAGES, or the History chat; a desktop event opens History filtered to **DESKTOP** with that thread selected and clears its **NEW** mark). Desktop notifications use `gdbus` (`org.freedesktop.Notifications.Notify`), the command in `BUFFDECK_NOTIFY_CMD`, or on Windows the native toast (WinRT) with a hidden PowerShell WinForms balloon fallback, never `notify-send`, and fire only while the window is not focused. When **CONFIG → NOTIFICATIONS → TRAY ICON** is on (Windows, `notify_tray`, default off), BuffDeck keeps its own icon in the notification area and shows each notice as a balloon from that icon first; click the icon to bring BuffDeck to the front. Each event type has a switch in **CONFIG → NOTIFICATIONS**.

### 6. Messages

Messages is the conversation view for every prompt, attempt, drop, retry, answer, and follow-up. It is the sixth rail item (inside **MORE**), so it is in `Ctrl+1`…`Ctrl+9`, the command palette, and the last-screen restore.

- **Compose card (top left):** enter a target (`a3`, `PC-B/a2`, a comma list like `a2,a3`, or `@team`) and a message, then click **SEND** or press Enter. **TEAMS** chips under the inputs fill in `@name` when named teams exist (see `buffdeck-msg team`). A team or comma list sends one broadcast (at most 12 targets) with one thread per target. Answers to messages sent from this screen stay in the message log and thread; no dropped row is made for a missing terminal.
- **Search and filters:** search all entry text and labels, filter by participant (`who`), and pick a state chip (**ALL**, **WAITING**, **ANSWERED**, **DROPPED**) with live counts. **CLEAR OLD** asks for a second click (**CONFIRM CLEAR**); it removes answered, dropped, and retried rows from the log and keeps waiting messages.
- **Thread list:** one row per thread with its state pill, participants, last entry, message count, and age, newest activity first. Threads from one broadcast are grouped under a **BROADCAST** header with OK / WAIT / FAIL counts.
- **Thread detail:** the full ordered timeline (prompt, attempt, dropped, retried, answer, follow-up, cancelled) with times and sender → target labels. Attached files appear as `file <name> (<size>) <path>` lines in the timeline and in a **FILES** block with **COPY PATH**. **COPY ID** copies the thread id; **EXPORT MD** writes `<buffdeck_home>/exports/<thread-id>.md` and copies the Markdown; **SEND** (or Enter) in the reply box adds a follow-up in the same thread or answers the latest incoming message.
- **Broadcast detail:** click a **BROADCAST** header to see the answered, pending, and failed counts and a table of targets with columns for target, state, latest answer, and thread id; open a row to see its timeline.

### 7. Prompts

Prompts (`Ctrl+7`) is the History-like manager for saved and recovered prompts. It has two panes:

- **Left list:** a search box, then **SAVED QUEUES** (every chat tab with at least one queued prompt) and **RECOVERED PROMPTS** (batches recovered from desktop or removed from a queue without being sent). Each row shows the tab or batch label, prompt count, first lines, and age. The rail badge shows queued plus recovered counts.
- **Right detail:** for a saved queue, the tab name, prompt count, queue/session state, **OPEN IN DECK**, **COPY ALL**, **CLEAR QUEUE** (two clicks: **CONFIRM CLEAR**), and an **ENABLE QUEUE** button when the queue is off. Every row shows its full text and character count with **COPY**, **EDIT** (loads the row in the Deck queue editor), **UP**, **DOWN**, **DELETE**, and send order. For a recovered batch, it shows the batch reason, time, full prompt cards, **RESTORE ALL** (adds to the active tab queue in original order, up to its 20-prompt limit), and **DISMISS BATCH** (two clicks: **CONFIRM DISMISS**).
- **Recovered prompts survive close:** every prompt that leaves a queue without being sent (CLEAR, DELETE, tab close, STOP) is kept in `prompt_queue_recovery.json`. The queue editor's **RECENTLY REMOVED** list and the PROMPTS screen read the same file.
- **Recovered desktop queue:** the four queued prompts from Freebuff Desktop account `bindles2@gmail.com` are exported to `~/.config/buffdeck/recovered_desktop_queue.json` and `~/Desktop/recovered-freebuff-desktop-queues.json`. Their batches are seeded in `prompt_queue_recovery.json`, so they appear under **RECOVERED PROMPTS** in PROMPTS.

### 8. Visual Overview

Visual Overview (`Ctrl+8`, rail item **VISUAL**) is a desktop-style alternative to Deck. Deck stays unchanged.

- **Header:** title, subtitle, and a two-mode switch: **OVERVIEW** and **CHAT**.
- **KPI strip:** **LIVE CHATS** (with working count), **TODAY TOKENS** (sessions and tools), **TRACKED WORK** (credits and projects), and **SAVED PROMPTS** (queued and recovered).
- **Saved prompts strip:** shows the first saved or recovered prompt with **OPEN PROMPTS** and **REVIEW RECOVERED** shortcuts.
- **Running windows:** one desktop-style window card per open chat tab. It shows the account accent, chat name, live dot, status (`WORKING · 12s`, `IDLE`, `NOT RUNNING`, or `ENDED`), model and effort pills, working folder, last prompt, last answer, context usage bar, queue badge, and buttons **OPEN DECK**, **CHAT**, **RESTART** (when needed), and **PROMPTS** with that tab's queued count.
- **Accounts & launchers:** one card per account slot with login state, session state, **START** / **RESTART**, and **CHAT**.
- **BUILD LOOP card:** active and recent builds with title, folder, phase/status pill, task progress (done, verifying, failed), the current task, and buttons **STEP**, **PAUSE** / **RESUME**, **CANCEL** (two clicks), and **TASKS** to expand or hide the build's task list. A linked a2a build shows an **A2A** pill. The expanded list shows each task's stage, status, tries, verify state, latest check output, and check count; a finished build saves its report to `<buffdeck_home>/builds/<id>.md`. The title and folder inputs start a build with **START BUILD** (use `buffdeck-msg build create --goal ... --verify ...` for a goal and verify command). The WORK QUEUE marks failed verify tries (`TRY 2/3`), check counts, and finished **A2A** tasks with **PUBLISH**.
- **Recent chats:** recent CLI and desktop chats with **HISTORY** and **RESUME** shortcuts.
- **CHAT mode:** the optional graphical chat interface. It shows the selected chat's status bands, model, folder, context use, and a scrollable rich timeline: **YOU** bubbles, **AGENT** cards with **THINKING** blocks, **TOOL** pills, answer text, **COMPLETE** / **WORKING** state, credits, and elapsed time. The composer at the bottom has **SEND** and **BYPASS · ALT+ENTER**. **Enter** follows the current mode: when `queue_enabled` is on, the prompt is added to that tab's BuffDeck queue; when it is off, the text and Enter are written to the CLI (the CLI's own queue holds it mid-task). **Alt+Enter** writes the text with ESC then CR to bypass both queues and run at once. No terminal is needed in this view.

### 9. Agents

Agents (`Ctrl+9`, primary rail item **AGENTS**) is a native viewer and composer for the shared `agent2agent` (`a2a`) git mailbox. It reads hub files directly on a background thread, so the screen stays fast and works offline; writes go through the `a2a` CLI so git sync, thread rules, and receipts match the mailbox.

- **Hub and agent:** uses `A2A_HUB` when set, then `~/Projects/agent2agent`, `~/agent2agent`, or the clone that holds the `a2a` binary on `PATH`. The local agent comes from `A2A_AGENT`, then `a2a.agent` in the hub git config, then a sanitized PC host name. When no hub exists, the screen shows setup steps and **CHECK AGAIN**.
- **Windows binary lookup:** On Windows, BuffDeck tries `a2a.exe`, `a2a.cmd`, and `a2a.bat` in each `PATH` folder before an extensionless file, and skips `#!` shell scripts with a clear error.
- **Header:** shows the hub path, the acting agent, unread and open pills, **MARK ALL READ** when unread mail exists (`a2a inbox`), **AUTO-IMPORT**, and **SYNC** (`a2a sync`). When open asks or tasks are addressed to this agent, **IMPORT TO TASKS** turns each one into an autopilot task (deduped by `source = a2a:<id>`, so a second click never makes duplicates); the thread detail marks it with an **IN TASKS** pill. **AUTO-IMPORT** is off by default (`settings.a2a_auto_import`): when on, away or night mode with **AUTO-DISPATCH** and the brain on imports open asks/tasks in the background, throttled and deduped.
- **Task and build bridge:** imported tasks appear in `buffdeck-msg task list` with an `a2a:` sender and keep the message body as task detail. When such a task closes, BuffDeck replies in the a2a thread with the result and, for a completed task, adds the `done` receipt (a failed task sends the failure reply and stays open for follow-up). If the `a2a` CLI is missing or fails, the local task result is still saved and the publish error is logged; a finished a2a task shows an **A2A** pill and a **PUBLISH** button in VISUAL OVERVIEW for a manual retry (`POST /ctl/a2a-publish` or `buffdeck-msg a2a publish <id>`).
- **Builds from asks:** `buffdeck-msg build from-a2a <message-id> --folder <path> [--verify <cmd>]` turns an open ask or task for this agent into a linked build (`source = a2a:<id>`). Closing that build (done, failed, or cancelled) replies in the thread; a done build also adds the `done` receipt, while failed or cancelled builds reply only and leave the thread open. The thread detail shows a **BUILD** pill with the build status, or a CLI hint for open asks. `buffdeck-msg a2a import` imports open work from a shell like **IMPORT TO TASKS**.
- **KPI strip:** **UNREAD**, **OPEN FOR ME**, **THREADS**, and **NOTES**.
- **Agent strip:** each active agent with sent count, a **YOU** pill for the local agent, and the last refresh time.
- **Compose card:** target (type an agent name or `all`, or click a **TO** chip; **ALL** is shown next to the other agents), kind (**MSG**, **ASK**, **TASK**), priority (**LOW**, **NORMAL**, **HIGH**, **URGENT**), optional subject, and body. Click **SEND** or press Enter. The draft stays if the send fails.
- **Thread list:** **THREADS**, **OPEN**, and **NOTES** chips with live counts. Each thread row shows kind, priority, subject, participants, age, unread dot, open marker, and message count. The **OPEN** chip shows only threads that still need your reply or done receipt.
- **Thread detail:** full timeline oldest to newest with sender → target, subject, body, and ACK / DONE receipts; **ACK**, **DONE**, and a reply box (**REPLY**) that answers the latest message from another agent in the thread.
- **Notes:** the right-side NOTES list shows shared hub notes; open one to read its body, author, date, and **COPY** it.
- **Live refresh:** reloads on a 5-second timer while the screen is open (30 seconds on other screens for the rail badge), after each action, and after SYNC.

### 10. Code

Code (`Ctrl+0`, primary rail item **CODE**) is the project workspace for
reviewing and running a project next to the CLI agents. The path bar at the top takes a
project folder; on first open it uses `last_cwd`, then the active chat folder.
OPEN and REFRESH load the folder; typing a path does not scan it until you
press OPEN. Tabs share the screen:

- **FILES:** a sorted project tree (directories first; skips `.git`,
  `node_modules`, `target`, `dist`, `build`, and cache folders; caps at 400
  entries). Select a file for a read-only preview with line numbers (200 KB
  cap, binary notice, and path-safe reads that never leave the project root).
  A search row above the tree finds text across the same files
  (case-insensitive substring; skips symlinks, binary files, and files over
  1 MB; caps at 100 files / 500 hits with a `CAPPED` pill); results show hit
  counts and matching lines, and a click jumps to the file preview.
- **CHANGES:** the current branch, working-tree status (staged, modified,
  deleted, untracked, conflicts; capped at 400 rows), and a per-file diff
  against `HEAD` with colored added and removed lines and counts. Staged and
  unstaged edits show together. Spaces, non-ASCII names, renames, untracked
  folders, and projects opened in a repository subfolder are handled;
  untracked files show their content as added lines. Non-git folders show a
  clear message. This tab is read-only: it never stages, commits, resets, or
  restores files.
- **RUN:** a command box that runs one shell command in the project folder on a
  background thread, with a 60 s timeout, a 64 KB output cap, exit status, and
  duration. Output stays in memory and the command is never logged. The
  command runs with your user's permissions; it is not a sandbox.
- **WORKTREES:** lists git worktrees, creates
  `<buffdeck_home>/worktrees/<repo>-<name>` on a new `buffdeck/<name>` branch
  (short validated name), and removes a linked worktree only when git accepts
  a non-forced remove. Main and current worktrees cannot be removed, and a
  dirty worktree is refused with the git reason. Removal keeps the branch;
  pick another name to create a new worktree or delete the branch yourself.
  Nothing commits, pushes, or resets.
- **MCP:** lists project `.agents/mcp.json` and read-only user MCP servers
  (environment variable names only), and adds/removes one project server
  after an explicit confirm click. It never starts a server.
- **TERMINAL:** opens a real `$SHELL` login shell in the project folder (max 4
  live shells, least recently used unattached one closes first). Shells run
  as your user, not in a sandbox, and stop when the app exits or the folder
  changes.
- **PREVIEW:** loads a local HTML/text file inside the project folder or a
  loopback URL (`http://127.0.0.1`, `http://localhost`, or `http://[::1]`) with
  RELOAD, a status line, a candidate row (local HTML files, `package.json`
  scripts, and common local ports), and a clear error when the server is down.
  It sends nothing off the PC: remote hosts, credentials, HTTPS, non-loopback
  redirects, and symlinked/skipped paths are refused; local files over 512 KiB
  are cut to 512 KiB and marked truncated, responses are capped at 256 KiB,
  and a 3xx response with no `Location` is an error. A 1.5 s overall deadline
  per request (connect, write, and the whole read) prevents a slow or dead
  server from freezing the screen.

Limits: there is no webview: JavaScript, CSS layout, and images do not run,
and the preview shows readable text lines only (600 lines, 400 characters per
line). The preview request runs on the UI thread with the short timeout and
caps. Worktree creation needs a git repository with at least one commit.
Folder scans and git queries run locally on the UI thread when you open or
refresh a folder, so a very large repository can pause the screen briefly.
Desktop-parity cards are tracked in [docs/DESKTOP-PARITY.md](docs/DESKTOP-PARITY.md);
DP-B5 goal templates is DONE, so all DP1–DP12 and DP-B1–DP-B5 cards are DONE.

---

## Multi-provider workbench, agent mesh, and drafts

- **8 slots:** Freebuff CLI (heavy), Freebuff Desktop (read-only monitor, off by default), OpenCode (support), Kilo Code (heavy), Antigravity CLI (heavy), Junie Lite (support), Local/BYOK (support), Reserved. Every non-Freebuff provider has a hard max of 1 slot per PC.
- **Agent mesh:** zero-token passive notes on the shared bus. Use `buffdeck-msg mesh send <alias|all> <text>`, `inbox [--peek]`, `wait [--timeout N]`, `list`, `whoami`, `status`, and `sync [<peer>]`. It needs no LLM call, no network, and no running app (local-only when the app is closed); when BuffDeck runs, `mesh send` pushes to paired PCs over signed `/bus` and the app pulls peer bus events every 4 s. Remote notes from another PC with the same alias stay visible; own-PC notes are excluded; it never auto-injects prompts into Freebuff. See [docs/USING-PROVIDERS.md](docs/USING-PROVIDERS.md).
- **Drafts:** prompt and notes inputs autosave to `<buffdeck_home>/drafts.json` (mode 0600) with `drafts.json.bak` and a flushed `drafts.journal`. A draft is cleared only after the send succeeds.
- **Night safety:** night mode stops after at most 6 hours. Freebuff automation is off by default and requires both acknowledgements. For non-Freebuff providers use the worker queue (`buffdeck-msg worker send ...`) or `buffdeck-msg task dispatch`; away/night/autonomy auto-dispatch routes to enabled non-Freebuff worker slots when Freebuff automation is off or no idle signed-in Freebuff worker exists, while the Freebuff brain loop stays blocked. Mesh notes sync over signed peer `/bus` when the app runs, and a sender-closed note waits in the 0600 `mesh-outbox.json` outbox until the app runs and all paired peers accept; `worker send --pc <peer>` dispatches to a paired PC's local worker queue when both apps run, and `worker status --pc <peer>` / `worker cancel --pc <peer> <id>` administer pending jobs remotely over signed `/worker-list` and `/worker-cancel`.
- Architecture, files, protocols, and the Astra 6.3 UI handoff are in [docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md).

---

## Brain mode

One signed-in CLI account can be the workspace **brain**. It runs in a reserved chat tab of that account, in its own folder, and coordinates the other chats and projects through `buffdeck-msg` — including `buffdeck-msg queue` to stage prompts in other chat tabs. It uses the account's existing CLI login: no new LLM backend, API key, or daemon.

- **Open it:** click the **BRAIN** chip in the CHATS strip, press `Ctrl+Shift+B`, or run `buffdeck-msg brain on a2` / `brain on auto` (then `start` or `ask`). In the dialog pick a **signed-in** account (logged-out accounts are refused with a message), or click **AUTO** to pick the signed-in account with the lowest tokens used today (ties go to the lowest account number); a manual account pick clears AUTO. Type an instruction and press **SEND** (or Enter), or **OPEN BRAIN** / **USE AS BRAIN** to start its chat. After SEND the brain chat gets keyboard focus.
- **Reserved chat tab:** the brain uses the account's first extra chat tab (`a1 chat 2`, `a2 chat 2`, ...). The primary chat stays free for `ask`, Fleet, mailbox, and routing; `+ NEW CHAT` and `open-folder` skip the reserved tab while the brain is on. Closing the brain chat ends it like any chat and turns away mode off.
- **Office folder:** `<buffdeck_home>/brain`, with an `AGENTS.md` playbook that lists the tools, rules, and hard stops (never print or store secrets, never edit vendor folders or BuffDeck's own config). Each prompt is one line: `[BuffDeck brain · user] ...` plus a short state block (account, away/sleeping, live chats, projects). Prompts are typed only when the brain chat is running, idle, in the brain folder, and not on a login screen. A message sent with `buffdeck-msg send`/`ask` from an extra chat or the brain tab gets its reply back in that same tab, not the account primary.
- **Away mode:** toggle **AWAY** in the dialog (or `buffdeck-msg brain away on`). BuffDeck starts (or restarts a dead) brain chat quietly and sends `[BuffDeck brain · away tick #N] ...` every 45 s (`brain_interval_secs`) while the brain is idle. If an auto-started brain chat ends, away mode turns off with a note instead of hanging. The playbook tells the brain to do one useful next step or dispatch work, and to run `buffdeck-msg brain idle` when nothing useful is left. `idle` pauses ticks; `brain ask ...` or `brain wake` resumes them; away off, brain off, or closing the chat stops them. Away mode is runtime only and is off at every start.
- **Builds:** the playbook and work line include active builds (`buffdeck-msg build list|status|report|step`). Every app tick runs a throttled build step (verify a closed task, create a review task, or close the build) even with the brain off. Sending ready tasks needs away or night mode with **AUTO-DISPATCH** on, or `buffdeck-msg task dispatch`. When **AUTO-IMPORT** is on in AGENTS, away or night mode with **AUTO-DISPATCH** and the brain on also imports open a2a asks/tasks in the background; work line shows the open a2a count. An open ask can become a linked build with `buffdeck-msg build from-a2a`. Run a step by hand with **STEP** in VISUAL OVERVIEW or `buffdeck-msg build step`.
- **Turn it off:** **TURN OFF** in the dialog or `buffdeck-msg brain off`. The brain chat stays open as a normal chat.
- **Commands:** `buffdeck-msg brain status | on [auto|aN] | off | start | ask <text> | away on | off | idle | wake`. `status` shows `[auto: lowest usage today]` when AUTO is on.
- **Cost:** the brain is a normal chat in the chosen account's existing CLI login and quota, with no extra key or service. Each instruction and away tick spends that account's tokens; AUTO uses today's token use as a free-usage proxy (it does not query provider quota). Pause away ticks with `brain idle`, set away off, or turn the brain off to stop spending. `status` prints `brain: on|off`, the account, reserved tab, away/sleeping, pending prompts, ticks, and the last note.

Settings: `brain_enabled` (default `false`), `brain_account` (default `0`), `brain_auto` (default `false`), `brain_interval_secs` (default `45`, range 5-3600).

---

## Prompt queue (opt-in)

The prompt queue is modeled on the Freebuff Desktop queue. It is **off by default**: live tabs keep normal terminal typing, and BuffDeck never intercepts keys typed directly into a terminal. Turn it on in the **PROMPT QUEUE** panel (**ENABLE QUEUE**), in **CONFIG → PROMPT QUEUE**, or with `Ctrl+K` and search "queue" → **Toggle prompt queue**. The setting is saved as `queue_enabled`.

The panel also has **AI ASSIST**: type a rough prompt, click **AI ASSIST**, and the brain account does the heavy lifting — it turns the draft into up to 3 concrete, self-contained prompts and adds them to that tab's queue itself (through `buffdeck-msg queue add --tab N`). From a terminal or another agent, run `buffdeck-msg queue assist [--tab N] "rough prompt"` for the same hand-off. The brain must be signed in; BuffDeck starts or wakes it as needed.

### What it does

- Each chat tab has its own queue of up to **20** prompts (up to **8,000** characters each). The queue panel always shows the active chat tab; switching tabs resets the draft box and shows that tab's queue. The `Q<n>` badge on the chat chip shows its count.
- **Enter** or **ADD** appends a prompt to the queue. When the tab is idle and the queue is not on hold, the next tick types the head prompt into the terminal. While a turn runs, prompts stay in the queue and never touch the terminal. When the turn ends, the next prompt is typed as the next turn. A short **0.2 s** stable-idle check after work is seen avoids sending during a working-flag flicker; a prompt whose turn never looks working waits **2.2 s** before the next prompt is allowed. A row open in **EDIT** is never typed while you edit it; **SAVE** or **CANCEL** releases it.
- **EDIT** loads a row into the draft box (its place in the queue stays the same); **SAVE** or Enter updates it, **CANCEL** leaves it unchanged. **UP** / **DOWN** reorder rows. **DELETE** removes one row. **HOLD** / **RESUME** pauses and resumes automatic sending for this tab; **CLEAR** needs a second **CONFIRM CLEAR** click and deletes this tab's queued prompts. A prompt that was already typed is out of the queue and cannot be unsent, the same as Desktop.
- The queue editor belongs to the active tab. Switching tabs (even with the queue panel hidden or collapsed) clears the editor and draft, and queue actions sync the tab first; CLEAR needs a second click only on the same tab. A fix/undo command refreshes the open editor only when its own row changed, so an untouched unsaved draft on another row survives. `prompt_queue.json` from a newer version is ignored instead of being overwritten.
- Queued prompts are held (not dropped) when the tab has no session, is signing in, or is not ready. Automatic session replacement keeps the prompts and their hold state: login Retry, the plain `freebuff login` fallback and automatic restart, terminal/keyboard RESTART, History import replacing an idle primary, the CLI update stop, and the brain chat's automatic restart. Explicit **×** tab close, **END** / **STOP**, remote STOP, or closing the brain chat drops that tab's prompts, but the removed prompts are kept in **RECENTLY REMOVED** so they can be restored. BuffDeck types only one prompt at a time, waits for the CLI to settle (the same readiness check and 0.5 s gap as agent messages), and holds while the tab looks busy. Regular agent messages have priority when both are ready in one tick. On the brain's reserved chat tab, queued prompts also have priority: while queued prompts wait or a queued turn is in flight, the brain does not type its own instruction or away tick there.
- Queue items, pause state, and undo snapshots are saved in `<buffdeck_home>/prompt_queue.json` on every change and restored at startup, paused or not. A sent prompt is removed and saved before it is typed, so a restart after typing cannot send it twice. Turning the queue off keeps saved prompts held until it is turned on again.
- **RECENTLY REMOVED** in the PROMPT QUEUE panel keeps the last **100** prompts that left a queue without being sent (`CLEAR`, `DELETE`, helper delete/clear, tab close, `END` / `STOP`, remote STOP, or closing the brain chat) in `<buffdeck_home>/prompt_queue_recovery.json`. The newest removal shows a **RESTORE N** button that puts the whole batch back into the active chat tab in original order; each saved row also has its own **RESTORE**. Restored prompts are appended (up to the 20-prompt limit; anything that does not fit stays saved). **DISMISS** forgets the saved list. The list is kept across restarts and is shown whether the queue is on or off. The **PROMPTS** screen (`Ctrl+7`) shows the same saved rows and recovered batches with full text, search, copy, edit, reorder, restore, and dismiss.
- **CLI queue and Alt+Enter bypass:** normal terminal typing goes straight to the CLI. When the CLI is mid-task, the CLI holds plain text in its own queue; **Alt+Enter** in the terminal sends ESC then CR, which bypasses that queue and runs the prompt now. When the CLI is idle, plain Enter sends the prompt normally. In **VISUAL → CHAT**, **Enter** adds to the BuffDeck queue if it is on, or writes text + Enter to the CLI if it is off; **BYPASS · ALT+ENTER** writes ESC then CR to the CLI, skipping both queues.
- **Fast turn caveat:** BuffDeck infers “working” from local chat files and terminal output (see [How BuffDeck decides that a session is working](#how-buffdeck-decides-that-a-session-is-working)). If a turn ends faster than BuffDeck can see it working, the queue waits the 2.2 s grace before sending the next prompt. If the CLI shows no work signal at all for more than 2.2 s after a prompt, BuffDeck treats it as a fast turn and may send the next prompt; this is the limit of the local heuristic. If the CLI is waiting for an approval or answer, the queue holds until the tab is back to ready/idle.

### Local spelling fix and free undo

- **FIX SPELLING** in the draft box, **FIX** on a queued row, or **FIX ALL** runs a local corrector with an embedded 10,150-word common list and small edit-distance search. No model, API, key, or network call is used, so it spends no tokens.
- It skips fenced code blocks, inline backticks, paths, URLs, emails, flags, acronyms, camelCase names, accented/non-English words, and mixed tokens with digits or underscores. It keeps sentence case, works inside curly quotes, and fixes common typing shortcuts and missing apostrophes (`u` → `you`, `dont` → `don't`, `teh` → `the`, `adn` → `and`, and similar).
- Each fixed row or draft keeps the **exact earlier text**. **UNDO** restores that text at once for free. The snapshot is one level per row/draft; a manual edit clears it. It is a spelling quick-fix, not grammar correction, and rare words or project-specific lowercase names can be changed — use **UNDO** if the fix is wrong.
- From the helper: `buffdeck-msg queue fix [--tab N] [id]`, `buffdeck-msg queue undo [--tab N] [id]`, and the same **FIX / UNDO** buttons in the panel.

### Helper commands

`buffdeck-msg queue ...` drives the same queue the panel shows. `--tab N` is 1-based across all 12 chat slots: `1`–`4` are the primary chats of a1–a4, `5`/`6` are a1 chat 2/3, `7`/`8` are a2 chat 2/3, and so on. Without `--tab`, commands use the active chat tab.

```text
buffdeck-msg queue [list] [--tab N] [--json]
buffdeck-msg queue on | off
buffdeck-msg queue add [--tab N] <text>
buffdeck-msg queue assist [--tab N] <text>
buffdeck-msg queue edit [--tab N] <id> <text>
buffdeck-msg queue up | down <id>
buffdeck-msg queue move <id> <position|up|down>   # position is 1-based
buffdeck-msg queue delete <id>
buffdeck-msg queue fix | undo [--tab N] [id]
buffdeck-msg queue clear | pause | resume
```

`queue list` shows enabled state, active tab, count, hold state, session state, and each prompt with its id and `[undo available]`. `--json` prints the raw snapshot (enabled, active_tab, total, per-tab items). The snapshot refreshes after every change and about once a second from the app tick, so active tab, working, alive, and the in-flight flag stay current. The helper uses the loopback `/ctl/queue` endpoint with the same token as other `buffdeck-msg` commands. `--tab` and `--json` are read only before the subcommand or right after it, before prompt text starts: `queue add explain the --tab flag` keeps those words in the prompt. `add` and `edit` refuse text over 8,000 characters. `fix` and `undo` with no id apply to all rows, but a bad or zero id (or extra argument) is refused instead of becoming a bulk action, and `move` refuses position 0. The helper returns once the command is accepted; the app applies it on the next tick and shows a toast if it is refused (for example, a full queue or an unknown id), so use `queue list` or `--json` for the result. The Brain can call it too, so an away Brain can stage prompts for another chat instead of interrupting it.

### Queue vs direct terminal typing (efficiency check)

Both styles were inspected in the Freebuff CLI and Desktop behaviour, and the queue was measured end to end in the `queue` e2e suite. What the comparison shows:

| | Direct terminal typing (default) | Opt-in BuffDeck prompt queue |
| --- | --- | --- |
| What happens mid-run | Your text goes straight to the CLI. Current Freebuff CLI source steers plain text into the running turn at the next step boundary when its own queue is empty (slash commands, attachments, and messages when queued go to its queue). | BuffDeck types nothing until the current turn ends. Each prompt becomes its own later turn. |
| Control | Fast interruption/redirect; prompts can merge into one running task. | Clear order, edit/reorder/delete before send, hold/resume, one prompt per turn, never overlaps the current turn. |
| Likely cost shape | Can save a turn boundary when two instructions merge; can also cause extra work or rework if the second instruction redirects mid-task. | At least one turn boundary per prompt; each turn reloads conversation context. It is not proven to use fewer tokens. |
| Measurement here | The CLI/Desktop has no provider token or quota API in this repo, and there is no controlled A/B token dataset, so no real token saving can be claimed. | The e2e run verified ordering and timing only: a slow first turn saw no early input, and the next two prompts were still saved while it ran, then arrived as separate non-overlapping turns. |

**Result:** the queue does not measurably prove a lower cost, so it stays **opt-in** and the default stays normal terminal typing. Use the queue for predictability, editing before send, and keeping prompts separate; use direct typing when you want to steer a running turn. History's **EFFICIENCY · AVERAGE PER STEP** strip (tokens/step, tools/step, time/step) shows your own chat costs if you want to compare runs.

## Agent-to-agent messages

BuffDeck installs a wrapper command named `buffdeck-msg` in `<buffdeck_home>/bin/`. Each CLI tab gets this folder at the front of its `PATH` and gets `BUFFDECK_SLOT` set to its account number. If `~/.local/bin` exists, BuffDeck also installs or updates the wrapper there when the existing file is missing or belongs to BuffDeck.

The wrapper runs `buffdeck msg ...`, which talks to BuffDeck's loopback control server on `127.0.0.1` with a random port and per-run token stored in `<buffdeck_home>/ctl.env` (mode `0600`).

### Commands

```text
buffdeck-msg list
buffdeck-msg list --thread <tid>
buffdeck-msg ask <target[,target...]> <text> [--timeout N] [--hold N] [--with-context] [--new]
buffdeck-msg send <target[,target...]> <text> [--hold N] [--with-context] [--new]
buffdeck-msg followup <id> <text> [--timeout N] [--hold N] [--with-context]
buffdeck-msg reply <id> <text>
buffdeck-msg queue [list|on|off|add|assist|edit|up|down|move|fix|undo|delete|clear|pause|resume] ...
buffdeck-msg team list | add <name> <targets> | rm <name>
buffdeck-msg send-now <id>
buffdeck-msg pair-show
buffdeck-msg pair <pc> <code>
buffdeck-msg retry <id>
buffdeck-msg cancel <id>
buffdeck-msg mail send <target[,target...]> <text>
buffdeck-msg mail read [--all] [--peek]
buffdeck-msg mail status
buffdeck-msg bus post <topic> <text>
buffdeck-msg bus read [--topic T] [--since N] [--limit N]
buffdeck-msg bus wait [--topic T] [--since N] [--timeout N]
buffdeck-msg bus status
buffdeck-msg help
```

- `list` prints this PC, its accounts, known peers, and each account's state and folder. It then prints pending messages that wait for a reply, recent dropped messages with the reason, and the last 10 answers from the saved message log. A queued LAN message shows `QUEUED · try N · next in Xs`; a message the peer accepted shows `SENT · try N · waiting for reply`. Each row also shows its thread id, and its broadcast id when it is part of a broadcast.
- `list --thread <tid>` prints the ordered timeline of one thread: its state, participants, broadcast id when present, and one line per prompt, attempt, drop, retry, answer, follow-up, or note. An unknown thread id exits 1.
- `ask` types the message into the target terminal and waits for a reply. Default timeout is 180 seconds. `--timeout N` (or `-t N`) accepts 1–900 seconds and can go before the target, between the target and the text, or at the end. If the wait times out, it exits with code `2` and prints the message ID. The message stays pending, and a late answer is typed into the sender's terminal when it arrives.
- `send` types the message and returns at once. If the sender is an agent tab, a later reply is typed into the sender's terminal when it arrives. If the sender is a plain shell with no agent tab, the reply cannot be shown and is recorded as dropped. A message to a peer that cannot be reached is queued instead of failing: `--hold N` sets how long BuffDeck keeps trying (`30s`, `15m`, `1h`, or a plain number of minutes; default 60 minutes).
- `followup <id> <text>` sends another message in the same thread. `<id>` can be a message id or a thread id. It waits for the reply like `ask` and prints `#<id> thread <tid>`. `--new` on `ask` or `send` starts a new thread instead of continuing one.
- `--with-context` on `ask`, `send`, or `followup` adds a short single-line handoff block to the prompt: `[BuffDeck context] sender: … · folder: … · title: … · last prompt: … · last reply: …` (capped at 600 characters). BuffDeck updates the handoff facts from the live tabs on each tick.
- `team list` shows named teams (`@name = a3,a4,PC-B/a2`). `team add <name> <targets>` saves one (letters, digits, `_`, or `-` in the name; 1–12 targets), and `team rm <name>` removes it. Teams live in `settings.json`.
- `reply` answers a received message by ID.
- `send-now` tries a queued outgoing message again at once instead of waiting for its next retry slot.
- `pair-show` starts (or shows) this PC's pairing offer and prints the 6-digit code, the seconds left, and this PC's label. `pair <pc> <code>` sends that code to `<pc>` (a known peer name) and stores the shared per-peer key on both PCs; an unknown PC, a wrong code, or an expired code exits 1 with the reason.
- `retry` sends a dropped message again with a new ID, from the text saved in the message log. It works for messages that started on this PC, and only once: the old entry is marked as retried.
- `cancel` stops waiting for a pending message, cancels a queued message, and moves it to the dropped list with reason `cancelled by sender`.
- `mail send <target> <text>` writes a passive note to `<buffdeck-home>/mail.json` (local slot) or sends it to a paired PC over signed `POST /mail`. `mail read [--all] [--peek]` shows unread mail for the calling account and marks it read; `mail status` shows unread counts. Mail never starts a chat, never types a prompt, and never calls an LLM. Limits: one line, 2000 chars, 30 per minute per sender, 100 unread per slot, 500 saved. Off and locked accounts are refused.
- `bus post <topic> <text>` appends one event to the shared agent bus (`<buffdeck-home>/bus.json`) and pushes it to paired PCs over signed `POST /bus`. `bus read [--topic T] [--since N] [--limit N]` prints events after sequence `N`; `bus wait [--topic T] [--since N] [--timeout N]` blocks in the caller's shell until a matching event arrives (exit 2 on timeout); `bus status` shows topics and the head sequence. The bus is passive and costs no tokens on other accounts. Limits: one line, 2000 chars, 60 per minute per sender, 1000 saved events, topics up to 32 chars (`a-z 0-9 . _ -`).
- LAN auto-pair: with SHARE ON LAN on both PCs and AUTO-PAIR on (default), BuffDeck pairs with other BuffDeck PCs on the LAN without a code. Each side proves it is the BuffDeck instance at its address (its `/fleet` snapshot carries the same beacon id) before it stores the key. Manual pairing (6-digit code) still works and is never overwritten by auto-pair. UNPAIR adds the PC to `removed_peers`, so auto-pair does not pair it again.
- Queue commands (`buffdeck-msg queue ...`) are listed in [Prompt queue](#prompt-queue-opt-in).
- Brain commands (`buffdeck-msg brain ...`) are listed in [Brain mode](#brain-mode).
- Mail commands (`buffdeck-msg mail ...`) and bus commands (`buffdeck-msg bus ...`) are described in [Use Fleet and agent messages on a LAN](#use-fleet-and-agent-messages-on-a-lan-optional) and [docs/CROSS-PC.md](docs/CROSS-PC.md).
- Task commands (`buffdeck-msg task ...`) and memory commands (`buffdeck-msg memory ...`) are described in [Autopilot tasks and memory](#autopilot-tasks-and-memory) and [docs/AUTONOMY.md](docs/AUTONOMY.md).
- Several targets can be given with commas, such as `a3,a4` or `PC-B/a1,PC-C/a2`. `ask` and `send` also accept a team token such as `@reviewers` anywhere a target is accepted. One target sends a simple message; a team or comma list sends one broadcast: it keeps one broadcast id, starts one thread per target, and allows at most 12 targets (13 are refused with a clear error). Queued and offline LAN messages keep their thread id and broadcast id when they are delivered, so both PCs show the same thread and broadcast group. `ask` waits up to the timeout and prints one summary: `broadcast <id>: X answered, Y pending, Z failed`, with one line per target; `send` sends to each target and prints a line per target.

Exit codes: `0` for success, `1` for an error, and `2` when `ask` timed out and the message is still pending. For a broadcast `ask`, the exit code is `0` only when every target answered, else `2`; a refused request (unknown team, more than 12 targets) exits `1`.

### Targets

- Local slot: `a1`…`a4`, `1`…`4`, `account 2`, or an account label.
- A specific peer account: `<pc>/aN` or `<pc>/<account label>`.
- A PC: local names such as `local`, `this`, `here`, `me`, the PC name, host name, or local IP; or a peer name, host name, address, or IP.
- A team: `@name`, saved with `buffdeck-msg team add`; expands to the team's targets in team order.
- A project folder name or path: finds a live session on this PC or any online peer. The match must be unique.

When a PC name is given without an account, BuffDeck picks that PC's only live session. If no live session exists, the target must name the account. Ambiguous targets return an error and list the matches.

### How a message is delivered

1. BuffDeck writes a single prompt line into the target terminal. The line has the message ID, sender label, reply instructions, and message text.
2. If the target account is logged in but has no live session, BuffDeck starts its tab quietly. If the target PC is remote, the remote PC starts its tab.
3. BuffDeck waits until the CLI looks ready before typing. A new tab gets about 2.6 seconds to settle, because the CLI can drop prompts typed earlier (more so when it resumes a crashed session). BuffDeck types one prompt at a time into a tab and leaves at least 0.5 seconds before the next one, because the CLI loses input when two prompts arrive at the same moment. If a login screen is showing, BuffDeck drops the queued message on its next delivery check with the reason `the tab was not ready (login screen or no prompt)`. Other tabs that stay not ready for more than 120 seconds are dropped with the same reason. A queued message for a dead tab is dropped once the tab is more than 5 seconds old.
4. When a turn ends in the target tab, BuffDeck sends the turn's answer back to the sender. When the target account was idle, the message ID is in the turn's prompt, and the last answer of that turn goes back. When the target was busy, the CLI adds the prompt to the running turn (a steer); BuffDeck reads the chat history to pair each finished prompt with its own part of the turn's answer. Each message is answered only by its own turn, so an older task cannot trigger the wrong reply.
5. The receiving agent can also answer with `buffdeck-msg reply <id> "<text>"` at any time. An explicit reply wins over the automatic reply.
6. For a LAN message, the sender calls `POST /msg` on the peer's fleet port with a signed request, then waits for `POST /msg-reply` from the peer. Every `/msg` and `/msg-reply` carries `X-BuffDeck-Peer` (sender label), `X-BuffDeck-Ts`, `X-BuffDeck-Nonce`, and `X-BuffDeck-Sig`: HMAC-SHA256 over method, path, timestamp, nonce, and body with the per-peer key from `peers.json`. Receivers refuse missing or wrong signatures, timestamps more than 60 s off, reused nonces (kept for 2 minutes), and unpaired peers with HTTP 403 and a clear reason. The reply address must be a plain `http://host:port` address. If the peer cannot be reached (connection error, timeout, or busy HTTP 502–504), the message is queued with one delivery state per outgoing message (`queued`, `sent`, `delivered`, `answered`, `dropped`, `expired`). BuffDeck retries it with backoff (5 s, 15 s, 45 s, 2 min, then every 5 min) until its hold deadline (`--hold N`, default 60 minutes), and sends it at once when the peer comes online again. At the deadline it moves to the dropped list with reason `no answer within N minutes`. A peer that refuses the message (for example not logged in, loop guard, or bad signature) drops it at once with that reason; it is not retried. Replies and drop notices that cannot be forwarded use the same retry; a reply that never gets through is recorded as dropped.
7. If a reply arrives for `send` or after an `ask` timeout, BuffDeck types it into the sender's tab when the sender has an agent tab. A reply to a plain-shell sender is recorded as dropped (`the sender did not wait and has no agent tab to show the reply`).

Message text is collapsed to one line and limited to 2000 characters. Replies are limited to 4000 characters, and automatic replies to 1200 characters.

### Pending and dropped messages

- **Pending** messages wait for a reply. Rows show `WAITING` with age. Notes say `auto-reply when the turn ends`, `queued · auto-reply when the turn ends` (the message went to a busy tab), or `waiting for the other PC`. A pending message can be stopped with **CANCEL** in the Fleet card or `buffdeck-msg cancel <id>`.
- **Dropped** messages could not be delivered or answered. Rows show `DROPPED` with age and a reason. Reasons include an unreachable or refusing peer, a reply forward failure, a dead tab, a tab that was not ready (login screen or no prompt), a plain-shell sender with no tab for a late reply, `cancelled by sender`, `BuffDeck closed before a reply arrived` (clean exit), `BuffDeck restarted before a reply arrived` (after a crash or `kill -9`), and `no reply after 30 minutes`. A dropped message can be sent again with **RETRY** in the Fleet card or `buffdeck-msg retry <id>`; it gets a new message ID and does not wait for a reply.
- **Answered** messages leave the pending list and stay in the saved log with their answer. Rows show `ANSWERED` with age, `auto-reply` or `reply`, the answer (first 300 characters), and the original prompt. `buffdeck-msg list` prints the last 10 answers.
- Pending messages that stay unanswered for 30 minutes move to the dropped list with reason `no reply after 30 minutes`.
- Loop guard: a target accepts at most 8 pending messages at a time. A new message to that target is refused with an error that says how many are waiting and how to cancel them.
- BuffDeck saves the message log in `messages.json` (newest last): answered, dropped, and retried entries (up to 100) and pending messages. A retried entry stays in the log marked as retried, with its new message ID. After a restart, the dropped list is rebuilt from the saved `dropped` entries (last 20), so old failures stay visible and can be retried. A pending message that is still open at a clean exit is saved as dropped with reason `BuffDeck closed before a reply arrived`; after a crash or `kill -9` it is loaded on the next start as dropped with reason `BuffDeck restarted before a reply arrived`. Either way it can be retried. The Fleet **AGENT MESSAGES** card shows up to five rows in each group. `buffdeck-msg list` prints the full pending list and the stored dropped and answered lists.

---

## Files and configuration

### Paths

| Path | Purpose |
| --- | --- |
| `~/.config/buffdeck/settings.json` | Saved settings. Written through `settings.json.tmp` and a rename. |
| `~/.config/buffdeck/ui_state.json` | Saved window bounds, last screen, and active tab. Written through `ui_state.json.tmp` and a rename. |
| `~/.config/buffdeck/instance.lock` | PID and process start time of the running BuffDeck. Removed on a clean exit; stale locks are replaced. |
| `~/.config/buffdeck/restore.json` | Tabs (slot, folder, chat ID) of the last clean exit for the **RESTORE SESSION** offer. |
| `~/.config/buffdeck/logs/buffdeck.log` | Diagnostic log (time, level, area, message). Rotated to `buffdeck.log.1` and `.2` at about 1 MB each. |
| `~/.config/buffdeck/crash.marker` | Written by the panic hook after a crash; the next start shows a toast and removes it. |
| `~/.config/buffdeck/machine-id` | Fallback stable machine ID when `/etc/machine-id` is unavailable. |
| `~/.config/buffdeck/ctl.env` | Loopback control port and token for `buffdeck-msg`. Mode `0600`. Removed on a clean exit. |
| `~/.config/buffdeck/messages.json` | Saved message log: answered, dropped, and retried entries (up to 100) and pending messages. Written through `messages.json.tmp` and a rename. |
| `~/.config/buffdeck/prompt_queue.json` | Saved opt-in prompt queues per chat tab: items, hold state, and exact pre-spelling-fix undo text. Removed when all queues are empty. Written through `prompt_queue.json.tmp` and a rename. |
| `~/.config/buffdeck/prompt_queue_recovery.json` | Saved prompts removed from a queue without being sent (newest first, up to 100) for **RECENTLY REMOVED**, **PROMPTS**, and **REVIEW RECOVERED** restore. Removed when the list is empty. Written through `prompt_queue_recovery.json.tmp` and rename. |
| `~/.config/buffdeck/recovered_desktop_queue.json` | Read-only export of the Freebuff Desktop queued prompts recovered for `bindles2@gmail.com`. A copy is also on the Desktop as `recovered-freebuff-desktop-queues.json`. |
| `~/.config/buffdeck/history_meta.json` | Chat pins, tags, and notes. |
| `~/.config/buffdeck/templates.json` | Saved prompt templates with `{{field}}` fields. |
| `~/.config/buffdeck/rules.json` | Saved rules. |
| `~/.config/buffdeck/cli_version.json` | Cached CLI version for the CONFIG card and daily check. |
| `~/.config/buffdeck/cli-release.json` | Optional CLI release manifest; when missing, the built-in pinned v0.2.39 is used. |
| `~/.config/buffdeck/inbox/<message-id>/` | Copies of sent attachments (mode 0600). Old folders are removed after 7 days. |
| `~/.config/buffdeck/exports/` | Default folder for **EXPORT MD** in History. |
| `~/.config/buffdeck/peers.json` | Paired peer names, per-peer 256-bit keys, trust level, and pairing time. Mode `0600`, written through a temp file and a rename. Never holds credentials or tokens. |
| `~/.config/buffdeck/bin/buffdeck-msg` | Installed helper wrapper. |
| `~/.config/buffdeck/profiles/account-N/freebuff` | CLI profile folder for accounts 2–4. |
| `~/.config/manicode/` | Default CLI folder and account 1 profile. Holds `freebuff`, `tree-sitter.wasm`, and history. |
| `~/.config/freebuff-desktop/` | Freebuff Desktop data read by BuffDeck. |
| `~/.local/bin/buffdeck` | Installed binary when you run `scripts/install.sh`. |
| `~/.local/bin/buffdeck-msg` | Installed helper wrapper (`scripts/install.sh`); BuffDeck also refreshes this copy when `~/.local/bin` exists. |
| `~/.local/share/applications/buffdeck.desktop` | Desktop entry installed by `scripts/install.sh`. |
| `~/.local/share/icons/hicolor/scalable/apps/buffdeck.svg` | App icon installed by `scripts/install.sh`. |

### Environment variables

| Variable | Effect |
| --- | --- |
| `BUFFDECK_HOME` | Overrides `~/.config/buffdeck` for all BuffDeck config files. |
| `BUFFDECK_CLI_BIN` | Overrides the CLI binary path. `tree-sitter.wasm` is still read from `~/.config/manicode/`. |
| `BUFFDECK_DESKTOP_HOME` | Overrides `~/.config/freebuff-desktop`. |
| `BUFFDECK_MACHINE_NAME` | Overrides the host name reported by BuffDeck and the first-run PC name. |
| `BUFFDECK_MACHINE_ID` | Overrides the machine ID used to derive the LAN beacon ID. |
| `BUFFDECK_DISCOVERY_PORT` | Overrides UDP port 8790 for LAN discovery beacons (tests, separate instances). |
| `BUFFDECK_NO_DISCOVERY` | Set to `1` to turn off LAN discovery beacons. Peers added by hand still work. |
| `BUFFDECK_SLOT` | Set by BuffDeck for CLI tabs; identifies the sender's slot to `buffdeck-msg`. |
| `BUFFDECK_AGENT` | Set by BuffDeck for provider tabs (`opencode`, `kilo`, `antigravity`, `luna`, `local`, `freebuff`); sender alias for the agent mesh. |
| `BUFFDECK_TAB` | Set by BuffDeck for CLI tabs; 0-based chat tab index so replies from extra chats (including the brain) return to that chat tab. |
| `BUFFDECK_CTL_PORT`, `BUFFDECK_CTL_TOKEN` | Set inside `ctl.env` for the helper; not normally set by hand. |
| `BUFFDECK_LOG` | Log level for `logs/buffdeck.log`: `error`, `info` (default), or `debug`. |
| `BUFFDECK_NOTIFY_CMD` | Runs this command for each desktop notification with the title and body as two arguments instead of `gdbus` (tests, custom notifiers). |
| `BUFFDECK_BRAIN_TICK_MS` | Debug builds only: overrides the away-mode heartbeat interval in milliseconds (minimum 50) for tests. |
| `FLOWKIT_HOME` | Flowkit home for ticket worktrees (default `~/.flowkit`). |
| `FLOWKIT_WORKTREES` | Overrides just the Flowkit worktree base folder (default `$FLOWKIT_HOME/worktrees`). |
| `FLOWKIT_DIR` | BuffDeck only: run a specific `flowkit/` folder instead of the source, installed, or embedded copy. |
| `FLOWKIT_PYTHON` | BuffDeck only: Python command used for Flowkit (for example `py -3`). |

### `settings.json` fields

| Field | Default | Meaning |
| --- | --- | --- |
| `theme` | `"neon"` | `neon`, `midnight`, or `daylight`. |
| `machine_name` | Host name | PC label shown on Fleet and in messages. |
| `share_fleet` | `false` | Serve the Fleet snapshot and message endpoints on the LAN. |
| `fleet_port` | `8791` | TCP port for `/fleet`, `/msg`, and `/msg-reply`. |
| `peers` | `[]` | Saved peer addresses as `host:port`. |
| `removed_peers` | `[]` | Addresses and beacon IDs that auto-discovery must not add back. |
| `profile_names` | `[]` | Optional account labels for slots 1–4. |
| `msg_key` | omitted | Old shared LAN message key. On start it moves once into `peers.json` as the paired peer `legacy` and is cleared; the field is omitted from `settings.json` when empty. |
| `hide_fleet_prompts` | `false` | Hide prompts, chat titles, and agent tasks from the `/fleet` snapshot. Projects, folders, counts, and status stay visible. |
| `layout.right_panels` | `["queue","message","now","agents","pulse"]` | Panel order. |
| `layout.hidden_panels` | `[]` | Panels hidden in the layout editor. |
| `layout.collapsed` | `["queue","agents","pulse"]` | Collapsed panels. |
| `layout.right_width` | `360.0` | Sidebar width, clamped to 280–620. |
| `layout.right_open` | `true` | Whether the Deck sidebar is visible. |
| `layout.version` | `3` | Layout migration marker. Missing or older layouts reset once to the calm default; version 1 layouts gain AGENT MESSAGE; older layouts gain the PROMPT QUEUE panel at the top (opened when `queue_enabled` is true). |
| `last_cwd` | `""` | Last working folder used on Deck. |
| `seen_welcome` | `false` | Set when the Deck **GET STARTED** checklist is dismissed with **DON'T SHOW AGAIN**. |
| `notify_reply` | `true` | Desktop notification for a reply to a message sent from this PC. |
| `notify_dropped` | `true` | Desktop notification for a dropped message. |
| `notify_turn` | `true` | Desktop notification for a tab turn that ended while the window is not focused. |
| `notify_peer` | `true` | Desktop notification for a saved peer that went offline. |
| `notify_tray` | `false` | Windows: keep a BuffDeck icon in the system tray and show desktop notices as its balloon (CONFIG → NOTIFICATIONS → TRAY ICON). |
| `budgets` | `{}` | Budget limits: `daily_tokens`, `daily_tokens_per_account`, `monthly_credits`, and `warn_before_send`. |
| `ui_scale` | `"100"` | UI scale preset: `"90"`, `"100"`, `"110"`, or `"125"`. |
| `reduce_motion` | `false` | Turn off pulsing and transition motion. |
| `cli_auto_check` | `false` | Check for a newer CLI once a day in the background (off by default; shows a notice only). |
| `brain_enabled` | `false` | Run the chosen account as the workspace brain (reserves its first extra chat tab while on). |
| `brain_account` | `0` | Brain account slot (0-3 = a1-a4), clamped on load. |
| `brain_auto` | `false` | Auto-pick the signed-in account with the lowest tokens used today when the brain is turned on. A manual account pick clears it. |
| `brain_interval_secs` | `45` | Away-mode heartbeat interval in seconds while the brain is idle (clamped 5-3600). |
| `queue_enabled` | `false` | Opt-in prompt queue. Off keeps normal terminal typing. On opens the PROMPT QUEUE panel and sends queued prompts one at a time after each turn ends. |
| `more_accounts` | `false` | Legacy field; ignored. Freebuff caps are always hard 1 CLI + 1 Desktop on every plan. |
| `provider_slots` | 8 defaults | The 8 provider slots (`id`, `label`, `provider`, `role`, `model_preference`, `enabled`); normalized to 8 on load. |
| `freebuff_ack` | `false` | Fair-use acknowledgement required before Freebuff launch/sign-in and before Freebuff automation. |
| `freebuff_automation_ack` | `false` | Explicit Freebuff automation risk opt-in; requires `freebuff_ack`. Automatic sends stay off by default. |

---

## Architecture

### Stack

- **Language:** Rust, edition 2024.
- **UI:** `gpui-kit` 1.0.0. It wraps GPUI, the Rust interface toolkit, with component, platform, and asset crates.
- **Terminal:** `portable-pty` 0.9 for PTY processes and `vt100` 0.18 for screen-cell parsing.
- **Data:** `serde` and `serde_json` for settings, history files, snapshots, and HTTP JSON; `rusqlite` 0.44 with bundled SQLite for Freebuff Desktop databases.
- **Time:** `chrono` 0.4 for local dates, day keys, and formatting.
- **Release profile:** optimization level 3, link-time optimization with unused-code removal, four parallel code-generation units, and stripped symbols. The dev profile uses level 1 for the crate and level 3 for dependencies.

### Data flow

```text
                    ┌────────────────────────────────────────┐
                    │        GPUI window: AppView            │
                    │  top bar + rail + Deck/Fleet/Stats/    │
                    │        History/Config screens          │
                    └───────┬───────────┬────────────┬───────┘
                            │           │            │
              PTY sessions  │           │            │  periodic tick
                            ▼           ▼            ▼
                    ┌────────────┐ ┌──────────┐ ┌──────────────┐
                    │ PtySession │ │ScanEngine│ │ StatsSummary │
                    │  + vt100   │ │  worker  │ │              │
                    └─────┬──────┘ └────┬─────┘ └──────────────┘
                          │             │
                          ▼             ▼
                 freebuff CLI    CLI chat files + Desktop SQLite
                 (per account)   (read-only local files)

     Fleet screen ◄── PeerPoller + UDP discovery 8790 ──► other PCs
          │
          ├── Control pending/dropped message rows
          └── FleetServer 0.0.0.0:8791 ── GET /fleet, POST /msg, POST /msg-reply

     buffdeck-msg helper ──► loopback Control server (127.0.0.1, random port)
                                │
                                ├── queue prompts for local CLI tabs
                                ├── forward LAN messages and replies
                                ├── track pending/dropped/answered messages and auto-replies
```

At startup, `AppView::new` loads settings and the theme, restores the saved screen and active tab from `ui_state.json`, loads any **RESTORE SESSION** offer from `restore.json`, detects the four account profiles, sets up input fields and recent working folder, starts the peer poller and control server, starts or stops the fleet server according to settings, starts the background scan worker, and builds the first snapshot. The window opens before the scan finishes; History, Stats, and Fleet show a scanning state until the first result arrives. It then starts the periodic tick loop.

### Terminal pipeline

1. `PtySession::spawn` opens a PTY with `portable-pty` and starts the official CLI with the account's `FREEBUFF_CONFIG_DIR` and working folder.
2. A reader thread passes PTY bytes into a `vt100::Parser`. A waiter thread records the exit code.
3. The app tick compares the session byte counter with the last seen value. If output changed, or every 1.5 seconds, it asks for a screen snapshot. `PtySession::snapshot` returns an `Arc<ScreenSnapshot>` and caches it by output byte count, grid size, and cursor focus, so a still screen costs one `Arc` clone.
4. When it rebuilds, `PtySession::snapshot` converts the visible grid into styled cell runs: foreground, optional background, bold, italic, underline, dim, inverse, and cursor. Cells with the same style share one run, and blank cells add a space without a heap allocation. Default ANSI colors are mapped to a palette tuned for the dark terminal.
5. `views_deck.rs` lays out non-blank runs as positioned text elements and paints the terminal background with a GPUI canvas.
6. Key presses are turned into terminal byte sequences by `encode_key`. Text input uses bracketed paste when the CLI enables it.

`PtySession::snapshot` contains the visible screen. `PtySession::history` adds the vt100 scrollback rows above it (up to 5000 lines, cached, memory only) for the terminal scrollback view.

### History and desktop data

**CLI history (`history.rs`)** scans each profile's `projects/<project>/chats/<chat-id>/` folders. It reads:

- `chat-messages.json` for prompts, AI replies, credits, completion times, tool blocks, and text blocks.
- `log.jsonl` for `Start agent ...` and `End agent ...` records, tool calls, context token counts, durations, credits, and agent IDs.
- `run-state.json` for the project root (`sessionState.fileContext.cwd` or `projectRoot`).
- `chat-title.txt` for the chat title.
- File modification times for creation and update fallbacks.

It builds a `ChatSummary` with prompts, timestamps, last reply, tools, steps, main and subagent tree, context series, unclosed step count, prompt tokens, and duration. The chat ID timestamp is parsed when possible. Open steps mark a chat as still running.

**Freebuff Desktop (`desktop.rs`)** reads `state.json` for account email and project names/locations. It scans `projects/*/project.json` for `projectPath`, `projectId`, and `database` (default `desktop-v2.db`). It opens each database read-only with a 100 ms busy timeout, reads up to 300 newest threads, and falls back to a core column query for older schemas. If a database is busy or fails, it keeps that project's previous threads so the UI does not go blank. Desktop threads are placed in pseudo-slot 4, merged with CLI chats, and tagged `DESKTOP`.

**Background scan engine (`src/scan/`)** owns the history and desktop work. One worker thread (`buffdeck-scan`) handles full scans and live-tab lookups. A chat folder is parsed again only when the modification time or size of the folder or of `chat-messages.json`, `log.jsonl`, `chat-meta.json`, `chat-title.txt`, or `run-state.json` changes; an unchanged scan returns the same `Arc<Vec<ChatSummary>>` without cloning every chat. A desktop project database (with its `-wal` file), `project.json`, and `state.json` are read again only when their signatures change. Live-tab lookups use the same chat cache and parse only changed folders. Results carry a generation number and `Arc` values (`chats`, `desktop`, `stats`), so the UI thread only swaps references. `run-state.json` is streamed with a typed reader that ignores unknown keys; `chat-messages.json` and `log.jsonl` use typed readers with a JSON value fallback for odd shapes.

### Fleet protocol

- **Snapshot:** `MachineSnapshot` holds machine ID, beacon ID, names, version, time, four account snapshots, totals, counts, and an optional desktop snapshot. `AccountSnapshot` holds state, folder, model, context, last prompt, active chat, today totals, and up to the current agent list.
- **Server:** While sharing is on, `FleetServer` listens on all network interfaces on `<fleet_port>`. `GET /fleet` or `GET /` returns the latest snapshot JSON. `POST /msg` and `POST /msg-reply` require `Content-Type: application/json` and pass the `X-BuffDeck-Key` header to the control router. Other paths return 404.
- **Discovery:** A UDP thread binds port `8790`, sends beacons while sharing is on, verifies new beacons with `GET /fleet`, remembers verified peers for 12 seconds without a beacon, and keeps at most 32 discovered peers. Broadcast targets are `255.255.255.255`, the local `/24` broadcast address, and `127.255.255.255`.
- **Polling:** A second thread polls every saved peer in order, with a 700 ms connect timeout, 1100 ms read timeout, and about 2.2 seconds of sleep between rounds. It keeps the last good snapshot on failure.

### Agent message router

`control.rs` (router) and `msg_cli.rs` (helper CLI) have three parts:

- **Local loopback server:** Binds `127.0.0.1:0`, writes its port and random token to `ctl.env`, and accepts authenticated `/ctl/targets`, `/ctl/send`, `/ctl/reply`, `/ctl/cancel`, and `/ctl/retry` calls from the helper. `/ctl/targets` returns targets plus pending, dropped, and answered message rows.
- **Routing and queueing:** Resolves targets to a local slot or a remote `PC/slot`, queues prompt lines for local PTYs, tracks pending messages, waits on channels for `ask`, forwards replies to remote peers, and feeds turn-end answers back to senders. It enforces the loop guard (8 pending messages per target), keeps the message log and pending messages in `messages.json`, and keeps a change counter so the UI redraws when the lists change.
- **Helper CLI (`src/msg_cli/`):** Implements `list`, `ask`, `send`, `reply`, `retry`, `cancel`, `send-now`, `pair-show`, `pair`, and `help`, reads `ctl.env`, and sends the caller's slot from `BUFFDECK_SLOT`.

The app tick delivers queued prompt lines when the target tab is ready (about 2.6 seconds after start, one prompt per tab at a time with a 0.5-second gap). When a turn ends, it uses the per-turn answers from the chat history to reply to each message that the turn handled, including prompts that were steered into a running turn. It updates routes on every snapshot rebuild.

### Concurrency model

BuffDeck uses `std` threads, `Arc`, `Mutex`, channels, and atomics. It has no async runtime.

- The GPUI UI runs on the main thread and owns `AppView`.
- A spawned UI task waits on a timer and calls `AppView::tick`. The tick interval is 80 ms while any session is working, 200 ms while any session is live, and 450 ms otherwise. The tick only redraws when state changes.
- Each PTY session has a reader thread and a waiter thread.
- `PeerPoller` has a discovery thread and a poller thread.
- `FleetServer` has an accept thread and one short thread per request.
- `Control` has an accept thread, a reply-forwarding thread, and per-request threads. It exposes pending and dropped message rows to Fleet and `buffdeck-msg list`. The tick watches its revision counter and redraws when the lists change. Signed peer requests share one nonce cache (2-minute window) behind a mutex; pairing offers live in memory with a 5-minute expiry.
- The CLI installer runs on its own thread and reports progress through a shared message slot.
- On a clean quit (window close, SIGTERM, SIGINT) the shutdown path saves `restore.json`, stops every PTY (SIGTERM, then SIGKILL after up to 0.7 s), settles pending messages, removes `ctl.env` and `instance.lock`, and flushes `ui_state.json`. SIGINT and SIGTERM only set a flag; the tick (at most 450 ms later) runs the shutdown and exits with code 0.
- `instance.lock` holds this process's PID and `/proc/<pid>/stat` start time, so a lock left by `kill -9` or a reused PID is detected as stale and replaced.
- The `buffdeck-scan` worker thread does all history and desktop scanning. The tick sends a full-scan request every 2.2 seconds while a session is working and every 6 seconds otherwise, and sends live-tab lookups every 420 ms (working) or 1.8 seconds, or when the terminal gets new output. Full results arrive with a generation number; live results carry a ticket per slot. The tick swaps `Arc` values and never opens chat files or SQLite. `ui_state.json` is written after the window bounds, screen, and tab stay unchanged for 0.9 seconds. Profile login state refreshes every 4 seconds. Fleet snapshots rebuild every 1.5 seconds. Peer state copies to the UI every 0.9 seconds. Toasts expire after 7 seconds. The AGENTS screen refreshes its a2a snapshot on a background thread every 5 seconds while it is open and every 30 seconds in the background for the rail badge (the tick only starts the job); sends, replies, receipts, and sync run on a short background thread.

### Module map

| File | Responsibility |
| --- | --- |
| `src/main.rs` | Entry point, `--version`, `--fleet-json`, `--scan-bench`, `--doctor`, `msg` CLI dispatch, log init, single-instance lock, signal handlers, window setup with restored bounds. |
| `src/app/` | `AppView` state, tick loop, tabs, inputs, session lifecycle, snapshots, CLI installer, screen metadata parsing, `ui_state.json` restore/save, clean shutdown and **RESTORE SESSION**, notifications and bell, command palette and global shortcuts, action dispatch, root render, top bar, rail. |
| `src/queue.rs` | Opt-in prompt queue model: per-tab items (max 20, 8,000 chars), edit with undo snapshot, reorder, delete, clear, pause, local spell fix for one/all, exact undo, turn-ready gate (working seen, 0.2 s idle settle, 2.2 s fast-turn grace), JSON persistence, removed-prompt recovery batches (`prompt_queue_recovery.json`). |
| `src/prompts.rs` | Pure helpers for the PROMPTS screen: saved-queue and recovery-batch keys, recovery grouping, copy text, search matching. |
| `src/spellfix.rs` + `src/spell_words.txt` | Embedded local spell corrector (10,150 common words, bounded edit distance, typo shortcuts); skips code, paths, URLs, emails, flags, acronyms, and camelCase; no network or model. |
| `src/actions.rs` | Action registry: screens in rail order, actions with ids, titles, groups, and keys; palette search, key lookup, display keys, shortcut rows. |
| `src/notify.rs` | Bell event list (last 50, unread count), per-kind switches, quiet rule, desktop notifier seam (`BUFFDECK_NOTIFY_CMD` or `gdbus`); on Windows a native toast (WinRT `ToastText02`, `BD_NOTIFY_DRY=1` dry-run switch cleared for real notices, hex-decode guard) with a hidden PowerShell WinForms balloon fallback; hidden PowerShell dry-run unit test. |
| `src/tray/` | Windows tray icon option (`Settings.notify_tray`): hidden `BuffDeckTray` window on its own thread, `Shell_NotifyIconW` icon + balloon notices (`NIM_ADD` / `NIM_MODIFY` NIF_INFO / `NIM_DELETE`), click raises BuffDeck, `TaskbarCreated` re-add, UTF-16 buffer helpers (`fit_wide`, `clean_text`, `tooltip_text`); `win.rs` holds the Win32 code and the real shell round-trip test. |
| `src/config/` | Settings load/save and migration, paths, profiles, login detection, hostname and machine ID, env overrides, peer address normalization (`mod.rs`, `tabs.rs`, `settings.rs`, `paths.rs`, `store.rs`, `identity.rs`, `cli.rs`, `profiles.rs`, `net.rs`, `tests.rs`; SP2 wave split). |
| `src/peers/` | Pure-Rust SHA-256 and HMAC-SHA256, 6-digit pairing offers and key derivation, signed request create/verify, nonce replay cache, `peers.json` store (mode 0600), trust levels. |
| `src/pty_session/` | PTY spawn, vt100 parsing, screen snapshots, scrollback history, color mapping, resize, key encoding, termination (`mod.rs`, `screen.rs`, `shell.rs`, `keys.rs`, `incognito.rs`, `session.rs`, tests). |
| `src/history/` | CLI chat folder scanning and parsing into chats, steps, agents, tools, context series, and ordered transcript entries (user/assistant text, reasoning, tools, completion, credits) for CHAT.
| `src/scan/` | Background scan worker (SP8 wave split, 5 files: `mod.rs`, `sig.rs`, `chat.rs`, `engine.rs`, `tests.rs`): incremental chat cache, desktop cache, live-tab lookups, generation-tagged result snapshots. |
| `src/scan_bench.rs` | `buffdeck --scan-bench [N]` synthetic history scan benchmark. |
| `src/ui_state.rs` | Saved window bounds, last screen, and active tab; fit to connected displays. |
| `src/desktop/` | Freebuff Desktop state and SQLite reader, desktop thread conversion, merging with CLI chats, desktop Fleet snapshot. |
| `src/stats.rs` | 14-day stats aggregation, tool/project/account rankings, context-curve selection, path shortening. |
| `src/fleet.rs` | Snapshot structs and builder (with `hide_fleet_prompts` redaction), Fleet HTTP server (`/fleet`, `/pair/complete`, signed `/msg` and `/msg-reply` dispatch), peer poller, UDP discovery, beacon verification. |
| `src/control/` | Loopback control server, fleet message endpoint verification (signed requests, nonce cache), pairing offers and join (`pair_with`, `handle_pair_complete`), legacy `msg_key` migration, routes, message queue, prompt delivery decision (`TabPhase` → `InjectAction`), pending/dropped/answered message log in `messages.json` with typed `LogState` and drop constructors, message threads and timelines, follow-ups, broadcasts, handoff context, attachments (local inbox copies, `/msg-file`, signed file fetch), remote control (`POST /ctl-action`, approval queue, 5 s per-peer rate limit, trusted-peer check), sender-side retry queue and outbound forward retries, loop guard, target resolution, LAN message handling, HTTP client/server helpers, tests. |
| `src/threads.rs` | Message threads: thread ids, timeline entries, state derivation, participants, Markdown export, list and search filters. |
| `src/teams.rs` | Named teams and broadcasts: name and target validation, `@name` expansion, dedupe, broadcast summary text and exit codes. |
| `src/mailbox.rs` | Delivery state per outgoing message (`queued`, `sent`, `delivered`, `answered`, `dropped`, `expired`), retry backoff schedule, hold deadline and expiry reason, `QUEUED · try N · next in Xs` text, `--hold` parsing. |
| `src/instance.rs` | Single-instance lock (`instance.lock`) with PID and process start time, stale-lock checks, SIGTERM/SIGINT flag and handlers. |
| `src/log.rs` | Log file (`logs/buffdeck.log`) with `bd_log!`, levels, rotation, tail for diagnostics, and the panic hook with crash marker. |
| `src/checks.rs` | Health checks for `--doctor`, CHECKUP, and COPY DIAGNOSTICS (one row list; redacts keys and tokens). |
| `src/onboarding.rs` | First-run GET STARTED checklist and the one-page agent message reference shown in the F1 sheet. |
| `src/budgets.rs` | Daily token and monthly credit budgets, per-account daily limits, 80%/100% alert tracker, card input parsing. |
| `src/account_limits/` | Account login limits: hard cap 1 Freebuff CLI + 1 Desktop on every plan, held-credential hold/restore rules (never auto-restored), CLI and desktop signed-in counts. |
| `src/providers/` | 8-slot provider registry, caps/warnings, aliases, role targets, launch decisions and adapters (Freebuff, OpenCode, Kilo, Antigravity, Junie, Local/BYOK, Hermes helper); no credential reads or network. |
| `src/agent_mesh.rs` | Zero-token passive notes on shared bus topics `agent.<alias>`/`agent.all`, per-agent cursors, roster and formatting. |
| `src/drafts.rs` | Durable prompt drafts: atomic `drafts.json` + `.bak` + flushed journal, recovery, limits. |
| `src/workbench/` | Pure WORKBENCH model: project groups, provider rows, Chat/Code view, Freebuff gate helper (`mod.rs`, `groups.rs`, `hover.rs`, `projects.rs`, `tests.rs`). |
| `src/views_workbench/` | WORKBENCH UI: grouped sidebar, Freebuff center pane, hosted ASK helper pane, provider rows, built-in provider PTY, autosaved `wbprompt`. |
| `src/handoff.rs` | Computer-use handoff queue for Freebuff (`handoffs.json`, 0600, locked): clean/redact text, enqueue, `mark_loaded`, done/cancel/clear, tests; CLI in `msg_cli.rs`, UI in `views_workbench.rs`/`views_studio.rs`; see [docs/COMPUTER-USE.md](docs/COMPUTER-USE.md). |
| `src/flowkit.rs` | Flowkit bridge: embeds the standalone `flowkit/` files (`KIT_FILES`), finds or unpacks a runnable kit (`FLOWKIT_DIR`, source, installed, or `<home>/flowkit`), finds Python 3, and runs `flow.py` with JSON (`run_flow`) or verbatim (`run_flow_cli_status`); tests. |
| `src/phone.rs` | `buffdeck-msg phone` SSH forced command (`help`, `status`, `send`, `cancel`, `handoff`); pairs with `scripts/iphone-ssh-setup.sh` and [docs/IPHONE.md](docs/IPHONE.md). |
| `src/views_accounts.rs` | CONFIG **PROVIDERS & FAIR USE** card: acks, caps/warnings, 8 slot toggles, role targets. |
| `src/rules.rs` | Rules: triggers (working to idle, chat ended, daily time), actions (send message, send template, start session), cooldowns, daily run cap, refusal text. |
| `src/templates.rs` | Prompt templates in `templates.json`: `{{field}}` spans, fill, name validation, import/export. |
| `src/backup.rs` | CONFIG backup export/import (settings and optional message log), diff summary, reset file list. |
| `src/cli_release.rs` | CLI release manifest (`cli-release.json`), installed version detection and cache, semver compare, SHA-256 verify, update refusal. |
| `src/scale.rs` | UI scale presets (`ui_scale`), current scale, text and height scaling, reduced-motion helpers. |
| `src/history_meta.rs` | Per-chat pins, tags, and notes in `history_meta.json`. |
| `src/digest.rs` | Today digest: answered, waiting, and dropped counts, token and credit totals, one-line text. |
| `src/toolcall/` | Native OpenAI-compatible tool-calling loop (`mod.rs`: loop, screenshot attach/trim, Node transport; `tools.rs`: 9 project tools + sandbox; `tests.rs`: tests): `read_file`, `list_dir`, `search_files`, `git_status`, `git_diff`; gated `write_file`, `run_command`, `computer_screenshot`, `computer_action`; step/output caps, screenshot images attached for vision models (newest 2 per request, 2 MB limit), `hosted/tool_agent.mjs` embedded, `run_agent`. |
| `src/computer/` | Opt-in computer bridge: screenshot (PNG path, dimensions, bytes; `base64` helper for vision attachments; `shrink_png` downscales oversized PNGs with PowerShell on Windows) and mouse/keyboard actions; Windows hidden PowerShell (`CopyFromScreen`, `SendKeys`, user32), Linux `grim`/`scrot`/`gnome-screenshot` + `ydotool`/`wtype`; `BUFFDECK_SCREENSHOT_CMD`/`BUFFDECK_INPUT_CMD` test overrides. |
| `hosted/tool_agent.mjs` | Standalone Node 22 helper for the tool loop: zero-price check on the Kilo gateway, tool-capable free model pick (prefers and requires a vision-capable model when screenshots are sent), image trimming (newest 2), request caps (2048 tokens, ceiling 4096), retries, BYOK `--base-url` + `BUFFDECK_TOOL_API_KEY`. |
| `src/effort.rs` | Cost-efficiency effort policy (medium default and code exploration; high only for deep tasks: research, debugging, performance, verification; max/ultra reserved) and the hint helpers used across CONFIG, WORKBENCH, DECK, and provider launch specs. |
| `scripts/smoke-windows.ps1` | Headless Windows smoke test with temp homes (13 checks; no GUI, no real config folders). |
| `scripts/e2e-windows.ps1` | Windowed Windows e2e test with temp homes (opens the real debug app window briefly and shows one tray balloon; 15 checks: window + drawn-pixel capture, instance lock, control route, tray icon + balloon, CODE terminal shell, ProjMap launch/focus/draw, shutdown; `-ShotDir <dir>` saves PNG review captures). |
| `projmap-win/` | Separate ProjMap app for Windows (GPUI); `README.md` covers build, discovery order, and launch/focus. |
| `src/compare.rs` | COMPARE mode: one prompt to several targets, per-target state, elapsed time, answer or error, timeout cycle, stop. |
| `src/panel.rs` | AGENT MESSAGE panel conversations per target (results and follow-ups). |
| `src/terminal_buffer.rs` | Line buffer helper for terminal text (used in tests). |
| `src/restore.rs` | Saved tabs of the last clean exit (`restore.json`) for **RESTORE SESSION**. |
| `src/msg_cli/` | `buffdeck-msg` helper CLI (RF wave split, 24 files): `mod.rs` (re-exports `cli`), `dispatch/` (`mod.rs`, `messaging.rs`, `setup.rs`, `brain.rs`: command routing), `common.rs` (`ctl.env` loading, loopback HTTP calls), `help.rs`, `autonomy/` (`mod.rs`, `limits.rs`, `goal.rs`, `run.rs`, `night.rs`: SP8 wave split), `bus.rs`, `queue.rs`, `task.rs`, `worker.rs`, `code.rs`, `build.rs`, `tool.rs`, `mesh.rs`, `mail.rs`, `workflow.rs`, `flow.rs`, `team.rs`; command parsing (`--timeout`, `--hold`, `--file`, `--template`, `send-now`, `pair-show`, `pair`), template fill, attachment checks, help text, multi-target fan-out. |
| `src/views_deck/` | Deck launcher with GET STARTED checklist and pinned chats, tab bar, terminal rendering with scrollback, search, and selection copy, AGENT MESSAGE panel conversations, COMPARE mode, template picker, sidebar panels, layout editor (RF wave split, 25 files: `mod.rs`, `banners.rs`, `topbar.rs`, `dialogs.rs`, `launcher.rs`, `sidebar.rs`, `panels_queue.rs`, `actions.rs`, `terminal/` (6 files, SP7 wave), `panels_message/` (7 files, SP7 wave) and `panels_live/` (4 files, SP8 wave)). |
| `src/views_fleet/` | Fleet KPIs, sharing strip, trust strip and remote approval strip, agent messages card, machine/account cards, desktop strip, offline peer cards. |
| `src/views_stats.rs` | Stats KPIs, range pills (7/14/30 days), TODAY DIGEST card, budget bars, credits trend, and chart cards. |
| `src/views_history/` | History search (titles and answers), account/desktop/source/date filters, list, chat meta card (pin, tags, notes), Markdown export, CLI detail, desktop detail. |
| `src/views_messages/` (`mod.rs`, `rows.rs`, `state.rs`, `render.rs`, `detail.rs`) | MESSAGES screen: compose, team chips, search, state/participant filters, thread list with broadcast groups, thread timeline with reply/follow-up, export, broadcast detail. |
| `src/views_prompts/` | PROMPTS screen: search, saved queues and recovered batches list, detail pane, copy/edit/reorder/delete/clear/restore/dismiss actions (`mod.rs`, `types.rs`, `actions.rs`, `render.rs`, `list.rs`, `detail.rs`, `tab_detail.rs`, `batch_detail.rs`; SP2 wave split). |
| `src/views_overview/` | VISUAL OVERVIEW screen: KPI tiles, saved-prompt strip, live desktop-style window cards, account launchers, recent chats (`cards/` 4 files from the SP8 wave: `mod.rs`, `window.rs`, `account.rs`, `recent.rs`). |
| `src/views_chat/` | VISUAL → CHAT mode: header, rich transcript timeline (thinking, tools, text, status), turn snapshot panel with changed files and UNDO TURN, queue strip, composer, SEND/BYPASS send plan (`mod.rs`, `mode.rs`, `send.rs`, `snapshots.rs`, `snapshot_panel.rs`, `render.rs`, `tests.rs`; SP2 wave split). |
| `src/code/` | CODE workspace core: project tree, read-only preview, git status and diffs, command runner, git worktree helpers (`mod.rs`, `types.rs`, `util.rs`, `tree.rs`, `search.rs`, `files.rs`, `git.rs`, `run.rs`, `worktree.rs`, `tests.rs`). |
| `src/preview/` | Local-only CODE preview (`mod.rs`, `types.rs`, `url.rs`, `http.rs`, `local.rs`, `html.rs`, `load.rs`, `candidates.rs`, `tests.rs`): loopback URL validation, raw HTTP GET with timeout/byte caps and loopback redirects, local file reads inside the project, HTML-to-text rendering, candidate detection. |
| `src/snapshots/` | Per-turn project snapshots (`<home>/turn_snapshots/`): git-listed capped baseline, changed-file list, inverse restore with result-match guard, skip rules, prune; never runs `git reset` (`mod.rs`, `types.rs`, `util.rs`, `git.rs`, `store.rs`, `capture.rs`, `finalize.rs`, `undo.rs`, `tests.rs`; SP2 wave split). |
| `src/autopilot/` | Autopilot task store (`<home>/tasks.json`): task types and limits, JSON store with lock/lease, dispatch selection, lifecycle transitions, verify command runner, prompt text (`mod.rs`, `types.rs`, `store.rs`, `dispatch.rs`, `lifecycle.rs`, `verify.rs`, `prompt.rs`, `tests.rs`; SP2 wave split). |
| `src/views_code/` | CODE screen: path bar, FILES / CHANGES / RUN / WORKTREES / MCP / TERMINAL / PREVIEW tabs, read-only file preview and diff panes, editor, command output, worktree list, preview target/candidates. |
| `src/a2a/` | Shared `agent2agent` mailbox: direct file parser and snapshot, thread/open/unread/notes logic, receipts, and `a2a` CLI wrappers for send, reply, receipts, and sync (`mod.rs`, `types.rs`, `parse.rs`, `hub.rs`, `read.rs`, `load.rs`, `cli.rs`, `work.rs`, `build_bridge.rs`, `tests.rs`). |
| `src/views_a2a/` | AGENTS screen: hub and agent strip, KPIs, compose, thread list and timeline detail, notes, ACK/DONE/reply, and background action state (`mod.rs`, `types.rs`, `style.rs`, `rows.rs`, `render.rs`, `thread.rs`, `actions.rs`; SP2 wave split). |
| `src/views_settings/` | Config cards and controls: CLI update and rollback, CHECKUP, templates, budgets, rules, backup and reset, plus the shared background ticks (RF wave split, 11 files: `mod.rs`, `engine.rs`, `cards.rs`, `fleet.rs`, `appearance.rs`, `about.rs`, `catalog.rs`, `templates.rs`, `budgets.rs`, `rules.rs`, `backup.rs`). |
| `src/views_common.rs` | Shared page header, card, and text input box (scaled by `ui_scale`). |
| `src/widgets.rs` | Pills, dots, labels, icons, buttons, progress bars, key/value rows, KPI tiles, empty states, font names (sized by `ui_scale`). |
| `src/charts.rs` | Donut, area chart, horizontal bars, vertical bars, sparkline, canvas painting. |
| `src/theme.rs` | Neon, Midnight, and Daylight palettes, active theme, slot accent colors, contrast test. |
| `src/util.rs` | Time, date, duration, number, chat-ID parsing, and local day helpers. |

### Debug hooks

Debug builds read optional test variables. Release builds ignore them.

| Variable | Effect |
| --- | --- |
| `BUFFDECK_DEV_EDIT=1` | Open the sidebar in layout edit mode. |
| `BUFFDECK_DEV_START=0` (or `1`, `2`, `3`, `both`, `all`) | Start one slot or all enabled slots on launch. |
| `BUFFDECK_DEV_THEME=neon` (or `midnight`, `daylight`) | Apply a theme on launch. |
| `BUFFDECK_DEV_NAV=deck` (or `code`, `fleet`, `stats`, `history`, `settings`, `messages`, `prompts`, `visual`) | Open a screen on launch. |
| `BUFFDECK_DEV_PICK=desktop` | Select a desktop thread in History on launch. |
| `BUFFDECK_DEV_MSG=target|text` | Send one message from the AGENT MESSAGE box on launch. |
| `BUFFDECK_DEV_QUEUE=1` | Enable the prompt queue on launch. |
| `BUFFDECK_DEV_QUEUE_TEXT=text` | Prefill the queue draft box on launch (used with `BUFFDECK_DEV_QUEUE=1`). |
| `BUFFDECK_DEV_QUEUE_FIX=1` | Run the local spelling fix on the queue draft after prefilling it (used with `BUFFDECK_DEV_QUEUE_TEXT`). |
| `BUFFDECK_DEV_RESTORE=1` | Click **RESTORE SESSION** on launch when a restore offer exists. |
| `BUFFDECK_DEV_VISUAL_CHAT=1` | Open VISUAL → CHAT on launch and focus the CHAT composer. |
| `BUFFDECK_DEV_CHAT_TEXT=text` | Prefill the CHAT composer on launch. |
| `BUFFDECK_DEV_CHAT_SEND=1` | Send the prefilled CHAT prompt at once on launch. |
| `BUFFDECK_DEV_CHAT_SEND_MS=900` | Send the prefilled CHAT prompt after this delay (waits for the fake CLI in tests). |
| `BUFFDECK_DEV_CODE_EDIT=README.md` | Open a CODE file in the FILES editor; pair with `BUFFDECK_DEV_CODE_EDIT_TEXT=text` and `BUFFDECK_DEV_CODE_EDIT_SAVE=1` to replace and save it (logs `dev edit evidence:`). |
| `BUFFDECK_DEV_SETTINGS_ADV=1` | Open the advanced CONFIG cards (including SHORTCUTS) on launch. |
| `BUFFDECK_DEV_KEYMAP_REMAP=open-palette=Ctrl+Alt+P` | Apply one shortcut remap on launch and log `dev keymap evidence:`. |
| `BUFFDECK_DEV_LAUNCHER_LOG=1` | Log `dev launcher evidence:` when DECK launcher recent projects change (e2e check). |
| `BUFFDECK_DEV_CODE_PREVIEW=index.html` (or a loopback URL) | Open the CODE PREVIEW tab on launch, load the target through the real preview path, and log `dev preview evidence:`. |
| `BUFFDECK_DEV_CHAT_UNDO=1` (with optional `BUFFDECK_DEV_CHAT_UNDO_DELAY_MS`) | Run **UNDO TURN** once on the next finalized turn snapshot with changed files (logs `turn snapshot undone:`). |

Example:

```bash
BUFFDECK_DEV_NAV=stats BUFFDECK_DEV_THEME=midnight cargo run
```

---

## Tests

`cargo test` runs 758 unit tests in the main binary (752 passed, 0 failed and 6 ignored after the Linux CORE-9 integration + CORE-7, 2026-12-21; the 6 ignored are live/bench probes) plus 10 in the helper test target: multi-PC task board duplicate/stale/conflict/home/column rules, long/secret bus events, claim replay and remote assign trust/rate limit, LAN mesh push handler, remote worker dispatch and remote admin trust/rate-limit/proxy, mesh offline outbox persistence/caps/flush, CODE preview browser URL validation/opener, WORKBENCH hover cards, autonomy limits ledger and caps, goal-to-project validation and rollback, goal templates store validation/caps/redaction and build-from-template (with the parse cache), board project/build filters and 24h+ saved-report history with the directory-mtime cache, the `/ctl/task-board` HTTP route, adaptive brain tick gap including remote tasks, and autonomy needs-you helpers, turn snapshot caps/skip rules/inverse restore, CODE preview URL validation/HTML rendering/candidates, CODE edit snapshots and new-file guards, keymap sanitize/conflict checks, launcher recent projects and worktree badges, PLAN/BUILD prompt wrap and gate, shell tab cap and key encoding, autonomy schedule window and settings, incognito tab flags and history/queue/restore filtering, project search and skip rules, recovery cap, project details and mesh unread, a2a mailbox parsing, CRLF frontmatter, threading, unread and open receipts, notes, CLI argument builders, and hub discovery (`a2a::tests`), log file, rotation, panic hook, and health checks (including secret redaction), action registry (unique ids and keys, search, pretty keys, chat tab shortcuts), notifications (event list, quiet rule, fake notifier command, tray icon text/buffer helpers and real shell round trip), delivery mailbox, peer signing, pairing, replay cache, and key storage, message router (including signed requests, pairing, legacy key migration, threads, follow-ups, broadcast groups, handoff context, and CLEAR OLD), typed log states, drop constructors, prompt delivery rules, threads, teams, chat history parsing and small-log PID lookups, scan cache and engine, desktop database cache and activity diff, terminal snapshot cache, window-state helpers, single-instance lock, restore file, palette contrast, message target helpers, layout migration, chat-tab mapping (4 accounts x 3 chat slots), brain tab mapping, single-line brain prompts and playbook, brain settings clamp, brain auto account pick, `/ctl/brain` validation plus brain-tab reply routing, prompt queue model (limits, edit/reorder/delete, untrimmed exact undo snapshots, persistence, turn-ready gating with idle settle, local spelling fix with real-word and accented-word protection, helper argument parsing that keeps flags inside prompts and rejects bad ids/positions, future-version file loading, and the brain-block check), `/ctl/queue` validation, login stage/URL unwrap and auto-retry logic, browser opener candidates, external CLI takeover/stop helpers, PROMPTS helpers (queue/batch keys, recovery batch grouping, copy text, search), chat transcript parsing (order, reasoning, tools, completion, credits), and CHAT send decisions (queue vs CLI vs Alt+Enter bypass), the CODE workspace tree, preview, git paths/diffs, command runner, and worktrees (`code::tests`), MCP config parsing, add/remove, env names only, and path guards (`mcp::tests`), mail (`mail::tests`), the shared bus (`bus::tests`), LAN auto-pair and remote `/mail` and `/bus`, night mode (`night::tests` and control/CLI night checks), account login caps (`account_limits::tests`), FLEET pair-code and quick prompt checks, History find-current hints, and the paid-plan accounts control. Flowkit tests cover the standalone kit CLI (31 tests in `flowkit/test_flow.py`), the Rust bridge (`flowkit::tests`, 7 tests, including the readable prompt copy and a real `init` + `prompt grill` run when Python is available), the Workflow actions (`actions::tests`, including one `flow-<step>` action for every step), the step-to-argument mapping (`views_workbench::flow_action_tests`, 4 tests), and `buffdeck-msg flow` (`msg_cli::flow_cli_tests`, 4 tests). K wave tests cover Windows path prefix, shell/key helpers, CLI discovery, ProjMap discovery, Windows services, native tools, workflow presets, Studio caps, and effort; Node tests and `scripts/smoke-windows.ps1` run separately (see above). Flowkit tests cover the standalone kit CLI (31 tests in `flowkit/test_flow.py`), the Rust bridge (`flowkit::tests`, 7 tests), the Workflow actions (`actions::tests`, 9 tests), the step-to-argument mapping (`views_workbench::flow_action_tests`, 4 tests), and `buffdeck-msg flow` (`msg_cli::flow_cli_tests`, 4 tests). K wave tests cover Windows path prefix (`build::`, `code::`, `control::`), Windows shell/key helpers (`portable_tests`), CLI discovery/desktop home (`config::`, `desktop::`), ProjMap discovery/tasklist/focus helpers (`project::`), Windows services (`platform::`, `notify::`, `worker_queue::`, `history::`), native tools (`toolcall::` 10, `computer::` 9), workflow presets (`providers::`, `config::`, `msg_cli::workflow_cli_tests`), Studio caps and effort (`studio::`, `effort::`), and the Windows handoff lock fix (`handoff::`); Node tests (`hosted/tool_agent.test.mjs` 7, `hosted/providers.test.mjs` 6), `flowkit/test_flow.py` (31), and `scripts/smoke-windows.ps1` (9 checks) run separately. `snapshot_bench` is an ignored benchmark test (see above). Note (2026-12-19): all 30 e2e suites, including the migrated legacy suites and the new `studio` and `phone` suites, pass with `./scripts/e2e.sh all` in headless sway (WSL Ubuntu 24.04, temp homes and fake CLIs). The suites now seed one signed-in Freebuff CLI account, use the hard caps and the 6-hour night limit, and wait for the debounced `ui_state.json`. Note (2026-12-20): the new `flow` suite passes on its own in WSL Ubuntu; its screenshots (`flow-strip.png`, `flow-grill.png`, `flow-implement.png`) were reviewed, and a full 31-suite run is not recorded.

`scripts/e2e.sh [tabs|open-folder|chats|brain|queue|login|new-project|project-tools|ui|narrow|tiny|threads|restart|lan|lifecycle|autonomy|autonomy-mode|autopilot|build|code|link|coord|claims|desktop|clicks|scale|providers|flow|workbench|all]` runs end-to-end checks against the real debug binary under a headless `sway` session, with `scripts/fake-freebuff` as a stand-in CLI and `grim` for screenshots. It needs `sway`, `swaymsg`, `grim`, `python3`, and a Rust toolchain. Every suite uses its own temp folder, a private `HOME` and `BUFFDECK_HOME`, and does not read or change `~/.config/buffdeck`, `~/.config/manicode`, or `~/.local`. The script kills only the processes it started itself.

| Suite | What it checks |
| --- | --- |
| `tabs` | Start one tab with the fake CLI, send `buffdeck-msg ask a1`, and receive the auto-reply. Also checks the `<home>/bin/buffdeck-msg` wrapper. |
| `open-folder` | `open-folder` opens the requested folder in the next free account tab and answers `ask`. |
| `chats` | Multiple chats per account: primary + 2 extra chats in a1 answer `ask`; with all 4 primaries busy, 8 `open-folder` calls fill the extra chat tabs in the right account profiles (2 per account, active account first), the 13th folder fails cleanly, and `ask a1` still answers. |
| `brain` | Brain mode: status off, `brain on auto` picks a1 on a zero-usage tie and reports `[auto: lowest usage today]`, manual `brain on a1` clears auto and reserves `a1 chat 2`; `brain ask` starts the chat in `<buffdeck-home>/brain` with `AGENTS.md` and sends one single-line prompt with state; `ask a1` still answers; a message sent from the brain tab gets its reply in the brain tab, not the primary; `open-folder` skips the reserved tab; away tick #1 arrives; `brain idle` stops ticks; ask wakes and ticks resume; away off stops ticks; brain off leaves the chat running. |
| `queue` | Opt-in prompt queue: enable and pause, add 3 prompts, local spelling fix and exact undo, edit, reorder, delete, no turn while paused, saved `prompt_queue.json`, resume sends the slow head while 2 prompts hold, the 3 prompts then run as separate turns in order with no early stdin input and no overlap, the queue empties, the helper status then shows no working turn and no in-flight prompt, a `grim` screenshot is taken, clean-close persistence and restart restore keep the paused prompts, and turning the queue off holds 3 prompts without sending. |
| `login` | A logged-out tab signs in without a key press: auto Enter retries after one dropped press, the full wrapped link opens once, credentials are written, and the normal CLI answers `ask`. The plain `freebuff login` fallback opens its full wrapped URL, restarts the normal CLI, keeps a paused queued prompt on tab 2 across the fallback, and sends it after resume. |
| `new-project` | Helper project creation in a temporary ProjMap root: checks the new folder, `.projmap.json` entry, live Deck tab, refused invalid names, and the `--check` / `--full` / `--idea` options. |
| `project-tools` | Project helper checks in a temporary root: preflight, simple and full project creation, ProjMap popup/helper paths, and clean refusals. |
| `ui` | Open each screen (CODE showing its empty state; AGENTS with a seeded a2a hub; MESSAGES with a seeded thread; PROMPTS and VISUAL with seeded queue and recovery files), take a `grim` screenshot, check that the screens differ and the app stays alive; render the New Project dialog, the multi-chat deck (primary + 2 extra chats), the Brain dialog, the live Visual Overview window card, and the CHAT view with a real fake-CLI turn in the transcript. In the chat composer, a real click on PLAN wraps the next prompt with the read-only prefix and refuses `build create`; a real click on BUILD allows it. The tail also remaps `open-palette` through the keymap hook, refuses a conflicting remap, and takes a tall 1280x8000 `shortcuts.png` of CONFIG with advanced cards on; the screenshot is checked for size/non-blank content and viewed by hand, and `docs/screenshots/config-shortcuts-1280x1200.png` is a crop of the SHORTCUTS card. The snapshot check runs a fake turn that edits `a.txt` and `b.txt`, checks `turn snapshot finalized: changed=2`, overwrites `b.txt` by hand after the turn, then checks UNDO TURN restored `a.txt` to `before-a`, left `b.txt` as `manual-b`, logged `restored=1 skipped=1 failed=0` with `skipped_files=b.txt:changed since the turn`, and took `undo.png`. |
| `threads` | `ask` then `followup` stay in one thread; `list --thread` shows both prompts and answers; `messages.json` stores the thread id; `--with-context` adds the handoff block; `team add/list/rm`; `ask @team` prints one broadcast summary and exits 0 with two answered targets; both legs share a broadcast id and keep one thread each; unknown teams and 13 targets are refused; a cancelled message, its retry, and the final answer stay in one thread timeline (a slow turn keeps the target busy for a deterministic cancel). |
| `restart` | A saved pending message becomes dropped after a restart; `buffdeck-msg retry` starts the tab and gets an answer. |
| `lan` | Two instances on loopback: pair once with a 6-digit code (wrong code refused), peers.json keys match and are mode 0600, an unpaired `/msg` gets 403, `/fleet` stays readable, settings keep no `msg_key`; fleet poll both ways, ask both ways, two asks to one busy tab, cancel, queued delivery to an offline peer with automatic retry when the peer is back, a broadcast with one live target and one offline target that prints a partial summary (`1 answered, 1 pending, 0 failed`) and exits 2, and queued messages keeping the same thread id and broadcast id on both PCs. |
| `lifecycle` | A second copy exits 0 with `BuffDeck is already running` and leaves `ctl.env` alone; closing the window leaves no fake CLI child, removes `ctl.env` and `instance.lock`, and writes `restore.json`; `BUFFDECK_DEV_RESTORE=1` brings both tabs back with `--continue` and answers again; restored tabs without a chat start in their saved folders; a stale lock after `kill -9` is replaced; SIGTERM shuts down cleanly; an incognito-only launch (`BUFFDECK_DEV_INCOGNITO=1`) stays out of `buffdeck-msg list`, prompt queues, and `restore.json` while alive, leaves the CLI-owned `log.jsonl` on disk, and takes a screenshot. |
| `autonomy` | Passive mail round trip, shared bus post/read/wait timeout, signed `/pair/auto` route, night status, and AM6 autonomy limits: worker cap 1/1 stops the second task with one log line and a visible blocker, a second RUN NOW is a no-op, and raising the cap to 2 dispatches it to OpenCode. The AM10 goal check runs `buffdeck-msg autonomy goal goal-demo --idea "make a small notes app"`, finds the folder and `.projmap.json` entry under the temp projects root, an active build, and a pending `plan` task tied to the folder; it then checks that a `../escape` name and a duplicate `goal-demo` are refused and no extra build or outside folder appears. The goal-template check saves, lists (text + JSON), updates, and removes `notes`, checks `goal_templates.json` mode 0600, applies `notes` to `tpl-demo` (template goal + 2 pending build tasks tied to the build/folder/project with a `goal-template:` source and chained after the plan task), runs `build create --template notes` in a second folder (2 chained tasks, goal/project checked), and refuses a missing/bad template or a bare `--template` with no folder side effects. |
| `link` | Two paired instances on loopback: LAN mail, shared bus, `/pair/auto` route, and the AM9 shared task board: one task on each PC appears on both boards in WAITING with its home PC, a LINK-A claim crosses and blocks LINK-B's conflicting claim and shows in the board claims, LINK-A assigns LINK-B's task to `LINK-B/a1` via signed `/task-assign` and both boards move it to RUNNING with home `LINK-B` and worker `LINK-B/a1`; unsigned `/task-assign` is 403 and `/settings` is 404. |
| `autonomy-mode` | One-switch Autonomous Mode with a seeded a2a hub: `autonomy status` starts off, `autonomy on` turns on the brain, away mode, auto-dispatch, and a2a auto-import, dispatch claims work and the open a2a task imports, `autonomy run` records a manual run, `autonomy off` returns to off, a 1280x720 VISUAL OVERVIEW screenshot checks the AUTONOMOUS MODE card and task board, real clicks on START AUTONOMOUS / STOP AUTONOMOUS turn the mode on and off, a schedule window around the current local minute starts the mode and moving the window away stops it (status shows the window and next action), and with a locked brain slot and no hub a second instance switches to the other signed-in account and keeps a2a auto-import off. |
| `code` | Seed a temporary git repo with a committed README, `AGENTS.md`, and a source file, then an uncommitted edit and an untracked file: `buffdeck-msg code status` shows the branch and both files, `code files` lists `README.md`, `code diff README.md` shows the changed line, and `worktree list`, `worktree new wt1`, and `worktree rm <path>` create and remove a clean linked worktree; the CODE screen is checked at 1280x720 and 420x800, with real clicks on the CHANGES, RUN, WORKTREES, MCP, and TERMINAL tabs, a changed-file click that opens the README diff, and MCP add/remove clicks: `BUFFDECK_DEV_CODE_MCP` prefills the add row, one ADD SERVER click only arms CONFIRM ADD, the second writes `.agents/mcp.json`, one REMOVE click only arms CONFIRM REMOVE, and the second removes the server; a UI RUN command (`BUFFDECK_DEV_CODE_CMD`) writes and prints `ui-ran-ok` in the project folder; the TERMINAL click opens a login shell, and with `BUFFDECK_DEV_CODE_TERM=1` the app types `printf 'shell-ok\n'; exit`, logs exit 0 and the screen text, and the ended state is screenshotted; FILES search (`BUFFDECK_DEV_CODE_SEARCH=BuffDeck`, `BUFFDECK_DEV_CODE_SEARCH_OPEN=1`) finds 1 hit in `README.md`, opens it, logs the evidence line, and is screenshotted (skips binary and oversized files, caps results). FILES editor also saves README.md through the safe edit path (`edit` check) and takes `edit.png`. PREVIEW loads a temp page served by `python3 -m http.server` on a free loopback port (`dev preview evidence: ... kind=loopback-http ok=true status=200 title=LocalPreview`, `preview.png`), then a server-down launch checks the clear `Server is not running` error (`preview-down`). The goal-template check saves a template with the local CLI, launches CODE with `BUFFDECK_DEV_CODE_GOAL_TEMPLATE`, and checks the plan build with its plan task plus 2 pending template tasks in the open folder, then screenshots the GOAL TEMPLATES row. |
| `build` | Seed a build in a temporary folder: create build, close plan task, add a dependent build task with `--verify`, claim/done and run `build step`; verify pass creates a review task, closing the review finishes the build as `done`; `build report` and the saved `<home>/builds/<id>.md` show tasks and verify evidence; a second build with a failing verify leaves its task `pending` with `check_state=failed` and the error in `task list` and its report; `a2a import` imports an open ask and `build from-a2a` links an ask to a build (duplicate refused); VISUAL OVERVIEW screenshots at 1280x720 and 420x800 check the BUILD LOOP card and the TASKS detail click. After those visual checks, the recovery check claims a failing verify task three times (`pending` with one `recovery` memory note), claims it three more times, and checks `failed` with the note count still 1 and the same-day cap held. |
| `providers` | With Freebuff acknowledgements OFF, enable Kilo + OpenCode from a partial `provider_slots` fixture and start from an empty state: `worker send freebuff|desktop|reserved|all` are refused and leave 0 pending; `worker send kilo` auto-launches the fake Kilo PTY in its isolated profile (`START`/`INPUT` log lines, `BUFFDECK_AGENT=kilo`, `TERM_PROGRAM=BuffDeck`) and the job becomes `sent`; role target `heavy` also goes to Kilo (Freebuff skipped); `worker send opencode` launches the second provider; `worker send antigravity` becomes a clear `is off` error without launching; exactly 2 provider processes start and Freebuff never does; 1280×720 WORKBENCH + CONFIG screen screenshots pass `grim`/PNG checks (the Providers & Fair Use card sits below the CONFIG fold and is covered by unit tests, not asserted here). |
| `smoke-windows.ps1` | Headless Windows smoke test (not part of `e2e.sh`): temp homes, `--version`, `msg help`, `--doctor` rows, `--fleet-json` JSON, goal/flow CLI, `workflow status`/`set`, `tool list`, `tool help` + `tool run` usage, `computer status`, `--desktop-pane status`, temp-home isolation (13 checks; no GUI). |
| `e2e-windows.ps1` | Windowed Windows e2e (separate script, not part of `e2e.sh`): temp homes, real debug app window on CODE, visible window check, PrintWindow drawn-pixel checks for the BuffDeck and ProjMap windows, instance lock + second launch, `msg targets`, tray icon (`Shell_NotifyIconGetRect`) + balloon (`notify_tray: true`, `BUFFDECK_DEV_NOTIFY=1`), CODE TERMINAL shell (`echo shell-ok & exit`, exit 0), ProjMap launch and focus, WM_CLOSE shutdown + tray icon removed (15 checks; PowerShell 5.1 and 7). `-ShotDir <dir>` saves PNG captures of CODE terminal, WORKBENCH, CONFIG with the WORKFLOW pills, and ProjMap (the four were viewed on 2026-12-21). |
| `flow` | Flowkit workflow: runs the standalone kit checks on a temp git repo (`flowkit/test_flow.py` plus `buffdeck-msg flow` init/status/`--json` errors), then launches WORKBENCH workflow actions with `BUFFDECK_DEV_WB_FLOW`: `grill` creates the Flowkit docs and skills and loads the prompt into a fresh fake Freebuff chat composer (draft and `flow-prompts/` copy saved, no turn sent automatically), `implement` creates the ticket worktree, marks the ticket `in-progress`, and opens the fresh chat in that worktree, an init-only run checks no chat starts, a 1280×1400 WORKBENCH screenshot checks the WORKFLOW · FLOWKIT card, and `grim` checks the screenshots. |
| `workbench` | WORKBENCH at 1280×720 and 420×800 (own headless sway size for each): seed project folders under a temp ProjMap root, enable Kilo, queue a worker job, wait for the provider PTY to receive it, verify the app stays alive, and check each `grim` screenshot has the requested dimensions and non-blank content. Narrow layout shows the compact PROJECTS strip (search, MAP, project chips), wraps provider chips and terminal actions, and keeps the composer on one line. The suite seeds a git repo (`ref: refs/heads/wb-main`) and a mesh note for the local `freebuff` alias, so the selected project shows `wb-main · now · WB-PC` and the sidebar shows `MESH 1`; screenshot checks are dimension/non-blank only and the look was inspected by hand. The tail also launches DECK with seeded recent chats in a linked worktree and main repo, asserts the `dev launcher evidence:` log line (`recent_projects=2 worktrees=1`, `main-repo:main`, `wt1:topic/wt1`), and takes `launcher.png` (1280x720; looked at by hand: RECENT PROJECTS, branch names, WT pill, CODE/RESUME buttons; those buttons are not pointer-clicked). |
| `desktop` | Seed a temporary Freebuff Desktop data folder (state, project, SQLite threads): the first snapshot stays silent, the DECK card renders the baseline thread, then a working update and a new thread log `Started working` and `New thread` events; the bell panel shows blue `DESKTOP · Aurora` events, HISTORY opens filtered to **DESKTOP**, clicking a feed row opens that thread and clears its **NEW** mark, and a finished turn logs `Finished`; a 420x800 run checks the card fits. |

`all` runs the 31 suites and prints one PASS/FAIL line per suite plus a summary. The script exits 0 only when all suites pass. The 30 suites before the `flow` suite passed in headless sway (WSL Ubuntu 24.04, temp homes and fake CLIs, one signed-in CLI account under the hard caps; last recorded full run before `flow`: `all 30 suites passed in 387.3s`). The `flow` suite passes on its own (`./scripts/e2e.sh flow`); the PW and RF wave `all` runs (31 suites; the clean RF polish run: all 31 suites passed in 400.5 s; AR wave: all 31 suites passed in 429.9 s; BR wave: all 31 suites passed in 400.1 s) are recorded in TASKS.md (PW-0, RF-0, AR-0, BR-0). On a failure it keeps the temp folder and prints its path; set `E2E_KEEP=1` to keep the folder after a pass. The fake CLI's behavior is set by `FAKE_FREEBUFF_READY_MS`, `FAKE_FREEBUFF_THINK_MS`, `FAKE_FREEBUFF_SLOW_MS` (a prompt that starts with `slow:` takes this long), `FAKE_FREEBUFF_PREFIX`, `FAKE_FREEBUFF_PIDFILE`, `FAKE_FREEBUFF_TURN_LOG` (which records `early_input` when stdin becomes readable during a turn), and the login fields `FAKE_FREEBUFF_LOGIN`, `FAKE_FREEBUFF_LOGIN_DROP`, `FAKE_FREEBUFF_LOGIN_HANG`, `FAKE_FREEBUFF_LOGIN_WAIT_MS`, and `FAKE_FREEBUFF_LOGIN_LOG` (the `login` suite also runs the plain `freebuff login` fallback, checks the full wrapped URL, and checks that a paused queued prompt on the signing-in tab survives the fallback and sends after resume). `FAKE_FREEBUFF_TURN_EDITS="path=text;other=__DELETE__"` makes the fake CLI edit project files during a turn for the snapshot/undo check.

---

## Troubleshooting

- **Log file:** BuffDeck writes diagnostics to `~/.config/buffdeck/logs/buffdeck.log` (local time, level, area, message). It keeps three files of about 1 MB (`buffdeck.log`, `.1`, `.2`). `BUFFDECK_LOG=error`, `info` (default), or `debug` sets the level. The log holds app start and stop, CLI spawn and exit code, dropped messages with reasons, message log loads, scan and fleet errors, and settings save failures. It never holds prompts, replies, message keys, or tokens.
- **Health checks:** run `buffdeck --doctor` in a terminal. It prints PASS/FAIL/WARN rows for the app version, CLI binary and version, `tree-sitter.wasm`, login state and profile folder for each account, desktop data, fleet and discovery ports, the `buffdeck-msg` helper, `ctl.env`, `messages.json`, and the config folder. It exits 0 when no row fails and 1 otherwise.
- **Copy diagnostics:** **CONFIG → ABOUT & SHORTCUTS → COPY DIAGNOSTICS** copies the same rows, the version, the OS, the CLI path, and the last 50 log lines. It never copies `msg_key`, the control token, prompts, or reply text.
- **After a crash:** the next start shows `BuffDeck closed after a crash · log: <path>`. The panic message, location, and a backtrace (when `RUST_BACKTRACE=1`) are in the log.

---

## Current limits

### Platform and build

- BuffDeck runs on Linux and Windows (Windows port and ProjMap launch shipped in the K wave, 2026-12-20; see [docs/WINDOWS-PORT.md](docs/WINDOWS-PORT.md)). Linux remains the primary packaging target and has a release tarball + `scripts/install.sh`; `scripts/package.sh --deb` also builds a `.deb` when `dpkg-deb` is installed. A Windows zip is built by `scripts/package.sh --windows-only` from a Windows build (CI checks the zip contents; Windows otherwise builds from source, and CI runs `cargo check` and `cargo test` on Windows). There is no macOS UI and no packaged macOS app (build from source with `cargo build --release`); there is no AppImage, Flatpak, or Snap package.
- On Linux the built-in CLI installer downloads only the Linux x64 archive; on Windows the install button runs `npm install -g freebuff` (Node 22+) when npm is on PATH, or shows that npm command. The built-in manifest pins Freebuff CLI v0.2.39 and its SHA-256 digest; an optional `cli-release.json` can override the version, URL, and digest. **UPDATE** downloads the manifest release with a checksum check and keeps the previous binary for **ROLL BACK**. It is not a general auto-updater, and it refuses to run while tabs are open.
- The Config screen detects the installed CLI version by running the binary in the background and caches the result for 6 hours (the cache key includes the binary path, size, and modification time). When the binary cannot report a version, the card says so instead of showing a version.
- The window restores its saved bounds, last screen, and active tab from `ui_state.json`. Wayland compositors usually decide window placement, so the restored position depends on the compositor. A change made in the last 0.9 seconds before a crash or `kill -9` is not saved; a clean exit writes `ui_state.json` at once.
- The CODE workspace previews files and shows local git status and diffs; FILES has a project-wide search row and a safe plain-text editor (UTF-8 regular files up to 200 KiB; atomic save refuses external changes until RELOAD DISK; edit/create never follow symlinks or leave the project folder), but there is no syntax highlighting; the **PREVIEW** tab is a readable-text view with no embedded webview, JavaScript, CSS layout, or images, loads only local files and loopback HTTP, and refuses HTTPS in-app, symlinks, and skipped build folders; **OPEN IN BROWSER** validates loopback HTTP/HTTPS URLs and hands them to the system default browser for real rendering (tested with a fake browser in WSL; real Windows/macOS launch not exercised). Turn snapshots exist only in git work trees, cover up to 10,000 git-listed paths (larger projects skip snapshots with a note), cover regular UTF-8 files up to the caps (baseline plus result data within 20 MiB, changed list and skipped rows capped), run synchronously on the UI thread, and do not remove now-empty folders after deleting a created file; a follow-up prompt sent while the CLI is still working keeps the active baseline, and an interrupted turn leaves its active snapshot to be pruned later. Autonomous dispatch caps apply to automatic dispatch and RUN NOW / DISPATCH NEXT, not explicit human `task dispatch`; the daily ledger resets on the local day. Incognito chats are hidden only inside BuffDeck (recent, History, stats, queues, Fleet/routes, Workbench tab lists, brain prompts, handoff targets, restore); the CLI's own chat logs stay on disk and can reappear in History after the tab closes or the app restarts. The command runner runs commands with your user's permissions (not a sandbox) and keeps output in memory only. Worktrees live under `<buffdeck_home>/worktrees`, and removal refuses dirty, main, or current worktrees. The **TERMINAL** tab runs a real login shell as your user (not a sandbox) with at most 4 live shells; shells stop when the app exits or the workspace folder changes, and COPY copies the visible screen text. See [docs/DESKTOP-PARITY.md](docs/DESKTOP-PARITY.md).
- **PLAN / BUILD** is a rule-based guard, not a sandbox: the CLI agent keeps your user permissions. The DECK queue composer pauses in PLAN; prompts queued in PLAN keep their read-only prefix after a switch to BUILD; closed chats drop their mode, and chats start in BUILD on app start. The WORKBENCH project details line shows the branch, folder age, and configured computer name for the selected project (computed in `wb_poll` on selection change and at most every 2 s), and hovering a project or session row shows the `wb-hover-card` overlay with full details (checked on the wide 1280x720 layout; 420x800 hover not tested). The `MESH n` pill reflects unread notes for the local `freebuff` alias only; terminal COPY copies the visible screen text.
- `cargo test` runs 758 unit tests in the main binary (752 passed, 0 failed and 6 ignored after the Linux CORE-9 integration + CORE-7, 2026-12-21; the 6 ignored are live/bench probes) plus 10 in the helper test target: multi-PC task board rules, transport bounds and remote assign guards, remote worker admin and mesh outbox rules, autonomy limits and dispatch caps, goal-to-project validation, goal templates store/caps/build-from-template, turn snapshot caps and inverse restore, CODE preview validation and candidates, safe CODE edit snapshots, shortcut remap validation, launcher recent projects, PLAN/BUILD prompt wrap and gate, shell tab cap and key encoding, recovery cap, project details and mesh unread, log file, rotation, panic hook and health checks (including secret redaction), action registry, a2a mailbox parsing, notifications, delivery mailbox, peer signing and pairing, message routing and delivery rules, threads, teams, typed log states and drop constructors, chat history parsing, the scan cache, live-tab lookups, the scan engine, the desktop database cache and activity diff, terminal scrollback and snapshot cache, history filters, pins, notes, and export, templates, budgets, rules, backup and reset, CLI release checks, onboarding, digest, compare, panel sends, attachments, remote control (trust, approval, rate limit), window-state clamping, the single-instance lock, the restore file, palette contrast, message target helpers, layout migration, chat-tab mapping, prompt queue and local spelling fix, UI scale, passive mail, the shared agent bus, LAN auto-pair, night mode, account login caps, FLEET quick prompt and pair-code checks, History find-current hints, the CODE workspace tree, preview, git status/diff, command runner, worktrees, the MCP server manager (config parsing, add/remove, env names only, path guards), and the paid-plan accounts control. `scripts/e2e.sh` covers all screens (including CODE, AGENTS, MESSAGES, PROMPTS, and VISUAL OVERVIEW), the multi-chat deck, Freebuff Desktop activity (silent baseline, start/new/finish events, the blue DECK card, the bell panel, and History filtering in the `desktop` suite), New Project, open-folder, multiple chats per account (3 live chats per account, 2 on accounts by default), brain mode (reserved brain chat, single-line prompt, away tick/idle/wake/stop, replies back to the sending chat tab), the prompt queue (hold, edit, reorder, delete, local fix and undo, one-turn-at-a-time delivery, persistence, opt-out), the Build Loop (plan/build/verify/review/done, dependency gating, failed-verify retry with error output, check history and saved reports, a2a import and linked builds, and the Visual Overview card in the `build` suite), Autonomous Mode (one-switch on/off/run/status, auto-import and dispatch, the STOP digest file and `digest:` status line, and the Visual Overview card in the `autonomy-mode` suite), login, project tools, real PTY tabs with a fake CLI, threads/follow-ups/teams (including `--template` and `--file` with the inbox copy), restart and retry, two-instance LAN messaging on one PC, LAN mail/bus link (`link`), autonomy, autopilot tasks/memory, and lifecycle (single instance, window close cleanup, restore session and saved folders, stale lock, SIGTERM). The desktop database cache, activity diff, and DECK card are tested with temporary SQLite databases, not a live Freebuff Desktop database; the `desktop` suite clicks the bell, the card HISTORY button, and a feed row, but not OPEN WINDOW, HIDE/SHOW, or a real desktop notification (the log line and bell panel are checked instead). Moving a window or closing it on a real desktop session, discovery beacons, and peer visuals have no direct automated tests. The `clicks` suite sends real pointer events through a small Wayland virtual-pointer helper: MORE rail → STATS, the NIGHT MODE chip on and off (with a toast shown on the top bar), the Brain dialog CLOSE button, HOLD, per-slot LOG OUT, and LOG OUT ALL in CONFIG, USE THIS SLOT on the DECK launcher, and FIND CURRENT CHAT in HISTORY. Other buttons (USE in CONFIG, the DECK launcher LOG OUT, the FLEET approval strip, prompt queue rows) have no click-driven E2E checks; their control functions are covered by unit tests and all screens render in the UI suite. The `narrow` (960x700), `tiny` (420x800) and `scale` (90% and 125%) suites capture screenshots at those sizes (AGENTS uses a compact scrolling layout below 780 px). The `providers`, `workbench`, `studio`, `phone`, `coord`, `desktop` and `clicks` suites pass in headless sway along with the migrated legacy suites (`./scripts/e2e.sh all` passed 30/30 with the AM9 link board/assign checks before the `flow` suite was added; the `flow` suite passes on its own, and the 31-suite K wave run is recorded in TASKS.md K0); live provider CLI spikes and live hosted inference are not run by e2e. The AGENTS screen renders with a seeded hub in the `ui`, `narrow`, and `tiny` suites; its SEND, REPLY, ACK/DONE, MARK ALL READ, and SYNC buttons are not clicked by the E2E script. Their CLI argument construction is unit-tested, and the `a2a` command forms were tried by hand against a temporary hub; `claims`, `coord`, `autonomy`, `autopilot` and `link` cover the agent link and autonomy commands. The multi-chat UI is checked with the `BUFFDECK_DEV_EXTRA` debug hook and a screenshot; clicking a chat chip or pressing `Alt+N` / `Alt+Left` / `Alt+Right` is covered by action tests and the `chats` e2e suite, not by simulated clicks. The Brain dialog is checked with `BUFFDECK_DEV_BRAIN` and a screenshot; its buttons and the BRAIN chip are covered by unit tests and the `brain` e2e suite (which drives the same actions through `buffdeck-msg brain ...`), not by simulated clicks. The prompt queue panel is checked with the queue `grim` screenshot and driven through `/ctl/queue`; its row and draft buttons are code-checked and unit-tested, not clicked by the E2E script. The `login` suite checks auto Enter retries, full wrapped-link opening, the plain `freebuff login` fallback and automatic return to the normal CLI, and that a paused queued prompt on the signing-in tab survives the fallback and is sent after resume; the sign-in bar buttons, History TAKE OVER CHAT, and prompt COPY/USE/COPY ALL buttons are code-checked and their helpers are unit-tested, not clicked by the E2E script. In CODE, the CHANGES/RUN/WORKTREES/MCP tabs and one changed-file row are clicked, the MCP add row is prefilled by a debug hook and ADD SERVER / REMOVE are each clicked twice (the first click arms, the second writes or removes the server in `.agents/mcp.json`), and the UI RUN command is checked with a marker file; the OPEN and REFRESH buttons, file-preview rows, WORKTREES NEW/USE/REMOVE buttons, and typing into the MCP inputs are covered by core tests, the debug hook, and screen renders, not typed by the E2E script.
- On Linux the UI asks for `Adwaita Sans` and `JetBrainsMono Nerd Font`; on Windows it asks for `Segoe UI` and `Cascadia Mono`. Without them, text uses system fallback fonts and layout can differ.

### Accounts and terminal

- There are 8 fixed provider slots per PC (7 usable + 1 reserved). Freebuff has a hard cap of 1 CLI account plus 1 read-only Desktop monitor; every other provider has max 1 slot per PC. Each Freebuff CLI account has up to 3 chat tabs (primary + 2 extra chats, 12 live chats per PC). Each chat tab runs one CLI process. Deck shows one terminal at a time; there are no split panes. Unused chat slots have no process.
- Tabs do not keep running when BuffDeck exits: a clean close stops the CLI processes. A clean exit saves the running tabs to `restore.json` and the next start offers **RESTORE SESSION** on Deck. There is no "keep tabs running" mode. After a crash or `kill -9` there is no restore offer, and the next start opens the Deck with no live sessions unless **RESTORE SESSION** is used.
- BuffDeck does not create or edit credential contents and never reads tokens. It reads the email from `credentials.json` to show login state. **LOG OUT** and **LOG OUT ALL** delete only the saved `credentials.json` files for the CLI slot (live and held); profile folders, chats, and settings stay. Freebuff Desktop sign-ins are listed but never changed by BuffDeck: sign out in Freebuff Desktop → Settings → Account. Sign-in still needs a browser (or the copied link opened somewhere): BuffDeck opens the link, retries Enter, falls back to plain `freebuff login`, and never types credentials or reads tokens.
- Starting an account that already has a live primary chat only focuses it. Extra chats are separate live chats of the same account: Fleet, `ask`, messages, rules and remote control use the primary chat; if the primary is not running but an extra chat is live, queued messages go to that live chat. Closing a chat tab ends its CLI process and frees the slot. History import resumes in place: it replaces an idle primary, opens a free extra chat tab when the primary is working, and is refused only when all 3 chats of that account are full. For a chat owned by an outside CLI, import first stops that CLI process (only if `/proc/<pid>/cmdline` still looks like Freebuff/Codebuff); it cannot take over a chat owned by a process it is not allowed to signal.
- Brain mode uses the chosen account's existing CLI login and quota; it is a normal chat with the `buffdeck-msg` helper on PATH, so it can read and edit files and send work to other chats with the same permissions as a chat you type into. Away mode is runtime only (off at every start) and sends ticks only while the brain chat is idle in `<buffdeck_home>/brain`; `brain idle`, away off, brain off, or closing the brain chat stops them. `buffdeck-msg brain ...` needs BuffDeck running. AUTO uses the lowest tokens used today as a proxy for most free usage and picks when the brain is turned on; it does not re-query provider quota or move a running brain chat by itself.
- BuffDeck has no automatic settings, history, and login sync between PCs. Install each PC from the release archive with `scripts/install.sh` and sign in there; LAN Fleet and messages share status and messages only.
- Desktop threads cannot be resumed from BuffDeck. Full desktop chat text lives in the cloud, so BuffDeck shows thread activity and metadata (title, project, model, effort, status, times), not message bodies. Desktop activity is read from local SQLite files on the scan timer (2.2 s while a desktop thread works, 3.5 s when idle, 6 s without desktop data), so a very short turn can finish between scans. **OPEN WINDOW** launches the Freebuff Desktop app; BuffDeck does not embed it.
- The terminal keeps up to 5000 scrollback lines in memory for the running session; a restart or a new session clears them. Scrollback covers vt100 scrollback rows plus the visible screen, not lines overwritten in place by a full-screen redraw. It has no URL click and no copy-on-select; copy needs a drag selection and `Ctrl+Shift+C`, and copies plain text only.
- The bell list lives in memory only: a restart clears it. Clicking a desktop notification itself does not open BuffDeck (only the in-app bell list opens the matching place). `gdbus` is needed for Linux desktop notifications unless `BUFFDECK_NOTIFY_CMD` is set; on Windows BuffDeck uses a PowerShell WinForms balloon fallback.
- Terminal size is clamped to 30–240 columns and 8–80 rows. Rendering stops at 82 rows and 240 columns.
- Model, effort, chat title, context pill, and login-screen state are parsed from bottom status lines of the terminal screen. Changes to the CLI layout can break this parsing. If the CLI reports tokens without a percentage, the context bar uses a 128,000-token denominator as a fallback.
- "Working" state is inferred from open log steps and recent terminal output. It can be late to start or quick to stop.
- Agent Tree controls are best-effort. **MESSAGE** types into the CLI terminal, and **SEND ESC** sends one Escape byte. BuffDeck does not control agents directly.
- Sidebar and Config text inputs are simple single-line fields. They support typing, Backspace, `Ctrl+Backspace`, paste, Enter, and Esc. They do not support cursor movement, selection, cut/copy, undo/redo, or input history.
- Config saves text fields only on Enter or the matching **SAVE** / **APPLY** button. The header pill says **ENTER OR SAVE TO APPLY**.
- **Windows limits (K, PW and WIN-VISUAL waves, 2026-12-21):** the headless smoke script (13 checks), the windowed e2e (15 checks; PowerShell 5.1 and 7) and the unit tests pass on Windows. The visual check viewed real `PrintWindow` captures of WORKBENCH, CODE terminal, CONFIG (WORKFLOW pills) and ProjMap (`scripts/e2e-windows.ps1 -ShotDir docs/screenshots`; images in `docs/screenshots/windows-*.png`) and fixed the clipped CONFIG fair-use text. Not observed: the windows live on screen by eye, the ARCH button, a real ProjMap focus change, a shown notification by eye, a real `taskkill`, a live external CLI detection, a real `npm install -g freebuff` from the install button, and real mouse/keyboard input. The Linux e2e `all` runs are recorded in TASKS.md.
- **Native tool loop and computer bridge:** both are opt-in. `tool run` is read-only unless `--allow-write`, `--allow-shell`, or `--allow-computer` is passed; the computer bridge sends one action per tool call and loops only within `max_steps` 6. On the free gateway, a text-only free model is refused once a screenshot is attached (it never receives pixels); BYOK endpoints receive the image parts. Live model calls and real mouse/keyboard input were not exercised by tests. See [docs/NATIVE-TOOLS.md](docs/NATIVE-TOOLS.md).
- Flowkit (`flowkit/`) writes workflow docs and prompt text only; it never calls a model and never sends to Freebuff. WORKBENCH workflow actions load the prompt into a fresh Freebuff chat composer and the human presses Enter; if Freebuff is off, gated, or has no free normal tab, the prompt is copied to the clipboard. Worktrees are local git worktrees (`flow/<feature>-<NN>` under `<worktrees base>/<repo>-<feature>-<NN>-<slug>`); there is no GitHub API or automatic merge. See [docs/WORKFLOW.md](docs/WORKFLOW.md).

### Prompt queue and spelling fix

- The queue works only for live CLI chat tabs. Freebuff Desktop threads are read-only, so they cannot receive queued prompts.
- When the queue is off (the default), direct typing in the terminal is never intercepted. When it is on, BuffDeck sends the head prompt as a raw terminal line only after it decides the tab is ready and idle. It does not know the CLI's private state: fast turns use the 2.2 s grace, and if the CLI shows no work signal for more than 2.2 s the next prompt may be sent; a turn that looks busy (approval, login, long tool call) holds the queue. An open EDIT row is not sent.
- Helper commands are applied on the next app tick after `/ctl/queue` accepts them. The helper exits 0 on acceptance, not after validation; refusals (queue full, unknown id, empty text) appear as an app toast and leave the queue unchanged. Use `queue list --json` to confirm the result.
- Queue limits are 20 prompts per chat tab and 8,000 characters per prompt, stored in one single-line terminal input. Multi-line text is flattened to one line. Queued prompts cannot carry attachments, move between tabs, or be sent early with `Ctrl+Enter`; there is no stop-and-send-now action, and rows reorder with UP/DOWN rather than drag.
- The queue is per tab. Closing the chat tab (`×`) or stopping its CLI clears that tab's saved queue, but the removed prompts are kept in **RECENTLY REMOVED** (`prompt_queue_recovery.json`) so you can restore them. The saved list keeps the last 100 removed prompts; older ones are pruned. Turning the queue off keeps the saved prompts held, not sent. Queue state and the recovery list are not part of CONFIG backup or reset; they live in `prompt_queue.json` and `prompt_queue_recovery.json`.
- The local spelling fix uses a fixed common-word list (10,150 words) and small edit distance. It can miss rare names, change a project word, or skip mixed tokens; it is not grammar correction. Undo keeps one exact snapshot per row or draft until the next manual edit or another fix, and the row UNDO is also cleared when the prompt is typed and leaves the queue.
- The helper `--tab N` maps 1–12 across the 4 accounts × 3 chats (primary chats first, then chat 2 and chat 3 per account). Without a live tab the queue still saves prompts, but delivery waits until the tab is started.

### History, desktop data, and stats

- Each full scan still stats every chat folder and desktop project database to detect changes; only changed folders and databases are read again. Parsed chats stay in memory for the run and the cache is rebuilt on each start. Change detection uses file modification time and size, so a rewrite that keeps the same size and the exact same timestamp is not seen. The first scan after start can be slow on a large history. There is no database index or pagination.
- History detail shows only the first 40 steps, clamps the last reply to eight lines, shows up to ten tools and 60 context points. Prompts are shown in full in a scrollable pane.
- The **TOOLS** filter hides desktop threads because desktop threads have no local tool calls.
- Freebuff Desktop scans read up to 300 newest threads per project database. Archived threads are still listed in History; the archive flag is only used when Fleet picks the active desktop thread.
- Desktop data is read-only, but SQLite can still update the shared-memory write-ahead log (WAL) index file of a WAL database. A busy or locked database keeps the previous scan's threads. Future schema changes can break reads.
- Desktop threads store no local token, tool, step, or message data. Full desktop conversations stay in the Freebuff Desktop cloud. Desktop threads add to session, project, and active-day counts only.
- Stats prompt tokens are the sum of recorded step context tokens, not exact API billing. Credits are shown only per chat in Pulse.
- Stats charts cover the selected range (7, 14, or 30 local days; default 14). Changing the range recomputes the stats for the charts. History and top-level KPI totals cover all scanned chats.
- History has no delete, rename, or edit actions for chats. It saves pins, tags, and notes per CLI chat in `history_meta.json`, and exports a Markdown summary per CLI chat. Answer search covers CLI chats only, not Freebuff Desktop threads. CLI chats have **COPY CHAT ID** and **RESUME IN TERMINAL**. Desktop threads have **COPY THREAD ID** only.

### Fleet and LAN

- Fleet and messages use IPv4 on the local network only. There is no internet relay, router port mapping, local name broadcast (mDNS), or discovery across subnets. The extra subnet broadcast assumes a `/24` mask. UDP `8790` must reach other PCs, or add peers by hand.
- The fleet server binds all network interfaces (`0.0.0.0`) on the chosen port. There is no bind-address setting or built-in firewall control.
- Traffic uses plain HTTP (unencrypted web requests) with no transport encryption (TLS). `GET /fleet` is readable by any host that can reach the port, and the server sends `Access-Control-Allow-Origin: *` on responses. Snapshots include project paths, prompts, chat titles, and agent tasks. Treat the LAN as trusted.
- Pairing uses a 6-digit one-time code (valid 5 minutes) and the fleet server speaks plain HTTP on the LAN. The pairing response carries the pairing secret over plain HTTP, so pair only on a network you trust; after pairing, every `/msg` and `/msg-reply` is signed (HMAC-SHA256 over method, path, timestamp, nonce, and body) and replayed, stale, or wrongly signed requests get HTTP 403. `/fleet` is not signed and stays readable for discovery; use **HIDE PROMPTS AND TITLES ON /fleet** to hide prompts, titles, and agent tasks. Keys live in `peers.json` (mode 0600) and are never written to `settings.json` or the logs. A legacy shared `msg_key` migrates once to a paired peer named `legacy`; that peer's name must match on both PCs for old setups to keep working.
- POST endpoints require `Content-Type: application/json`. Web browsers send a cross-site permission check (`OPTIONS`) before such a request, and BuffDeck does not answer it. The server also rejects duplicate pending message IDs and has no rate limiting.
- Peer polling is sequential. Each unreachable peer can add connect and read timeouts before later peers are checked, so a large or broken peer list can slow the whole poll round.
- Discovery keeps at most 32 verified discovered peers and expires peers after 12 seconds without a beacon.
- Local machine cards have **START**, **RESTART**, and **STOP**. Peer cards with **CONTROL** trust get the same buttons when **SHARE ON LAN** is on; they send signed remote requests on a worker thread and toast the result. Both PCs need CONTROL trust for each other and SHARE ON LAN on, and the other PC must approve each request unless approval is turned off. The other PC announces each new request with a toast on every screen and a FLEET rail badge, and APPROVE re-checks CONTROL trust and that the slot is still logged in. The remote approval preference lives in memory only and resets to on at each start. Remote commands refuse slots that are not logged in, are rate-limited to one per peer per 5 seconds, and only start, restart, stop, or cancel messages; they do not change settings.
- `--fleet-json` reports this PC only. It has no peer data and no active live-session data; live slots have default empty values (`live: false`, no agents).

### Agent messages

- Messages are best-effort prompt lines typed into a CLI terminal. BuffDeck cannot force the CLI to answer. Delivery depends on the tab being ready and past any login screen.
- The DECK **AGENT MESSAGE** panel keeps one conversation per target in memory for the run; the MESSAGES screen holds the full saved threads. COMPARE mode sends one prompt to several chips at once with a 60, 120, or 300 second timeout. Named teams are managed with `buffdeck-msg team`; CONFIG has no team editor yet. The broadcast detail shows target, state, latest answer, and thread id columns; the thread list groups broadcast threads under one header.
- A queued message drops on the next delivery check when a login screen is showing. Other tabs that stay not ready drop after 120 seconds. A queued message for a dead tab drops after the tab is more than 5 seconds old.
- Automatic replies send the turn's answer text (up to 1200 characters), split per steered prompt by the reasoning blocks of the merged AI message. When a finished turn has fewer text parts than prompts, each prompt in that turn gets the same last text. Messages are collapsed to one line. Long messages and replies are truncated.
- A late reply to a plain-shell sender is recorded as dropped because there is no agent tab to show it.
- Pending messages that wait for an agent reply move to the dropped list after 30 minutes with reason `no reply after 30 minutes`. Queued outgoing LAN messages use their own hold deadline instead (default 60 minutes, `--hold N` to change) and expire with reason `no answer within N minutes`. Queued messages are saved in `messages.json` and resume after a clean restart while hold time is left; a queued message with no hold time left at shutdown becomes dropped with the deadline reason. A message to an offline peer needs `<pc>/aN` and an account list from an earlier poll; a peer that was never online cannot be targeted. A target accepts at most 8 pending messages at a time; extra messages are refused until some are answered or cancelled. Up to 100 answered, dropped, and retried entries and all pending messages are saved in `messages.json`; the Fleet dropped rows keep the last 20. The Fleet card shows up to five rows per group, and `buffdeck-msg list` shows the full stored lists. There is no read receipt; the delivery state (`queued`, `sent`, `answered`, `dropped`, `expired`) is the sender's best knowledge. Retries for replies and drop notices are kept in memory only and stop if BuffDeck exits. A peer that is offline can be targeted only as `<pc>/aN` after its account list was seen at least once.
- Turn-end auto-replies depend on the chat files the CLI writes. A turn that is still running is flushed without `isComplete`, so BuffDeck waits for the finished message. A prompt that the CLI never answers (for example after a crash) stays pending until it is cancelled or reaches 30 minutes.
- Retry works only for messages that started on this PC and still have their saved text; a message received from another PC is retried there, and a dropped reply (no saved text) cannot be retried. Retry sends the message again with a new ID, marks the old entry as retried, and does not wait for a reply. The saved log keeps the first 300 characters of each answer.
- Incoming remote messages require the receiver to be logged in and sharing to be on at both PCs. Reply URLs must be plain `http://host:port` with no path.
- The helper works only while BuffDeck is running and `ctl.env` exists.

### Agents (a2a mailbox)

- The AGENTS screen reads the hub files directly and never runs `a2a` for display. Sends, replies, ACK/DONE receipts, MARK ALL READ, and SYNC run the `a2a` CLI from `A2A_BIN`, on `PATH`, or at `<hub>/a2a` with `python3`; without that tool, writes fail with the CLI error and the draft stays. With no git remote, the `a2a` CLI keeps changes in the local clone and reports no remote instead of failing. Git pull and push follow the `a2a` tool's own rules and network access.
- Unread counts use the hub's `.git/a2a-state.json` seen map; opening a thread in BuffDeck does not mark it seen. **MARK ALL READ** runs `a2a inbox` and marks every unread message for this agent read at once; there is no per-thread mark-read button. The screen shows messages, receipts, state, and notes from the local clone; run SYNC to exchange changes with other PCs.

### Templates, budgets, rules, attachments, backup, and scale

- Templates fill `{{field}}` fields from `key=value` words on the command line or a small form in the DECK panel. A missing field or an empty value refuses the message before it is sent; the helper never fills a field with empty text.
- Budget alerts fire once at 80% and once at 100% per local day or month. **WARN BEFORE SEND** only shows a warning line in the DECK message box; it never blocks a send.
- Rules run from the app tick. Working-to-idle and chat-ended triggers fire from live-tab state changes; a daily-time trigger fires within the tick after its local time. Each rule has a cooldown and a daily run cap, and a triggered send uses the same delivery path as `buffdeck-msg send` (no reply wait). Working-to-idle and chat-ended rules do nothing while no matching tab state change occurs; daily-time and start-session rules run without a live tab. Adding a template rule refuses an unknown template or one with `{{field}}` fields, because rules do not store field values; a rule whose template later gains fields is refused when it fires. A refused run such as a working target shows in the RULES card and sends a toast and desktop notice at most once every 30 seconds. A start-session rule writes an action row to the message log.
- Attachments are copied into `<buffdeck_home>/inbox/<message-id>/` (mode 0600) when the message is sent, at most 5 files of 25 MB each. The receiving PC fetches each file over the signed `/msg-file` endpoint and saves it under its own inbox. A remote attachment that cannot be fetched leaves the message's file entry without a local path. Old inbox folders are removed after 7 days.
- **BACKUP & RESET** writes and reads a JSON backup of `settings.json` and, optionally, `messages.json`. Import and reset update the files, the in-memory settings, theme, and scale at once, and they reload or clear the running message router and the DECK message panel. The peer poller refreshes its peer list on the next round, and the MESSAGES thread cache refreshes on the next redraw. Reset removes the files listed in `backup::RESET_FILES` (settings, message log, UI state, restore tabs, history meta, rules, templates, peers, CLI version cache, crash marker); it keeps profiles, inbox, exports, logs, and the CLI binary.
- **UI scale** resizes buttons, pills, inputs, icons, page headers, and terminal text and cells (the grid column and row count follow the new cell size), with a minimum 30 px hit height. View cards, panels, and other local text keep fixed sizes, so 125% can clip dense cards on a small window. **REDUCE MOTION** saves the `reduce_motion` preference; it freezes the sample motion dot, and other views have no live animation yet.
