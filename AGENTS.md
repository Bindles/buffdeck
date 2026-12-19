# BuffDeck project context (for coding agents)

Read this first, then [TASKS.md](TASKS.md), [docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md),
and [docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md). Keep those records
updated after every wave.

## What BuffDeck is now (2026-12-19)

BuffDeck is a native Linux workbench and control deck. **Freebuff is the center
workflow** (user direction 2026-12-19, D20 in TASKS.md): the hosted zero-price
Studio is a text-only helper (no computer use) that opens only under ASK.
Revisit this only when the user names another AI that can really use the
computer.

- **Default screen:** WORKBENCH (`Nav::Workbench`, `ui_state` default
  `"workbench"`), grouped project sidebar, Chat/Code switch. **The Chat pane is
  the Freebuff center** (`wb_freebuff_panel` in `views_workbench.rs`): Freebuff
  state card, **Open Freebuff CLI** (`wb_launch_provider(0)` → DECK tab), open
  Freebuff tabs (click = jump to that DECK tab), and **Ask hosted helper**. A
  **FREEBUFF** block at the top of the sidebar launches Freebuff; PROVIDERS
  rows list enabled/running non-Freebuff slots and focus their PTY. A live
  provider PTY session replaces the center pane while active. DECK and all
  previous screens remain.
- **Hosted helper (ASK only):** `src/studio.rs`, `src/views_studio.rs`: nine
  agents (Ultra, Super, Lightning, Nano on Kilo AI Gateway free models; Qwen on
  AI Horde; Flint, Solar, Glyph, Liquid), zero-price catalog check before every
  Kilo prompt, model-identity check, **Peer review** by a second model, local
  `studio.sqlite3` history, and a bounded build queue (`src/studio/builds.rs`,
  max 24 queued, files saved under `<home>/builds/`). `buffdeck-msg ask-free
  <agent> <text>` runs the same helper headlessly. `wb_ui.hosted_open` (set by
  ASK, the roster, `fb-ask`, or `BUFFDECK_DEV_WB_ASK=1`) shows it; a **Freebuff**
  button returns. No shell, no computer use.
- **Real CLIs launch again:** the WB10 Free-only guard (`check_provider_binary`)
  was removed in WB11. Freebuff stays behind `freebuff_gate` (fair-use ack, 2
  Desktop block) and the double-ack gate for automatic sends. The e2e suites
  still exercise the fake Freebuff/worker CLIs.
- **Phone command + iPhone support:** `buffdeck-msg phone` reads
  `SSH_ORIGINAL_COMMAND` as data and accepts only `help`, `status`,
  `send <provider> <prompt>` (max 8,000 chars, enabled non-Freebuff worker
  slots, same target rules as the worker queue), `cancel <id>`, and
  `handoff <text>` (max 8,000 chars, saved as a computer-use handoff for
  Freebuff). `scripts/iphone-ssh-setup.sh` installs one restricted
  `authorized_keys` line (`command="…buffdeck-msg phone",restrict`);
  `docs/IPHONE.md` has the SSH, WSL2 and Shortcuts steps. Freebuff stays manual
  on the PC.
- **Computer-use handoffs (WB12, D22):** hosted helpers, provider terminals,
  and the iPhone cannot use this PC. `src/handoff.rs` + `<home>/handoffs.json`
  (0600, locked, max 32 open, 8,000 chars, line breaks kept, control bytes
  stripped, secrets redacted, corrupt file quarantined) store their requests
  for Freebuff: **Hand to Freebuff** on an ASK reply, `buffdeck-msg handoff
  send|status|done|cancel|clear [--from NAME]`, or phone `handoff <text>`. The
  Freebuff center lists them (`HANDOFFS · FOR FREEBUFF`); **Use in Freebuff**
  opens VISUAL → CHAT for a live Freebuff tab and loads the text into the chat
  composer. It never types into a Freebuff terminal: the human presses Enter.
  `docs/COMPUTER-USE.md` records the workflow and the alternatives (Open
  Interpreter is the best next candidate; none is wired).
- **MCP server manager (DP10):** CODE has an **MCP** tab (`code-tab-mcp`,
  `src/mcp.rs`): it lists project `.agents/mcp.json` (`mcpServers` or
  `servers`) and read-only user `<home>/mcp.json` servers (env names only,
  never values), and adds or removes one project server after a CONFIRM click
  with symlink/path-scope guards and atomic writes. It never starts a server
  and never changes the user file. `INPUT_IDS` is 66 (`mcpname`, `mcpcmd`).
  The `code` e2e clicks the MCP tab, ADD SERVER twice, and REMOVE twice (one
  click only arms) and checks `.agents/mcp.json`; `BUFFDECK_DEV_CODE_MCP`
  prefills the add row for that run.
- **Autonomy digest (AM8):** STOP or a mode end writes `<home>/brain/AUTONOMY.md`
  with mode state, runs, last action, board counts, blockers, and next step;
  `autonomy status` prints `digest: <path>` and the VISUAL OVERVIEW autonomy
  card shows `DIGEST: <path>`.
- **Multi-PC task board (AM9):** paired PCs share the WAITING / RUNNING /
  NEEDS YOU / DONE board over signed `agent`/`control` trust (`messages` is
  passive). `src/autonomy.rs` defines `TaskBoardEvent`/`RemoteTask` on bus
  topic `task-board` and the 0600 `<home>/remote_tasks.json` cache (200 rows,
  400 seen event ids); events must come from the task's home PC, one home per
  task id, newest `updated_at` wins, stale/duplicate events are no-ops,
  same-timestamp conflicts are refused, tombstones stop replay revival, and
  local tasks win an id collision. `Control::sync_local_task_board` publishes
  local changes + tombstones on `/bus`; the VISUAL card syncs every 4 s while
  paired (with a `HOME <PC>` pill, worker `<PC>/<account>`, `CLAIMS` row, no
  local RETRY on remote cards); `buffdeck-msg task board [--json]` and
  `POST /ctl/task-board` return the merged board and local + remote claims.
  `buffdeck-msg task assign <id> <PC>/aN` sends a signed `POST /task-assign`
  to the task home PC: both sides require `agent` trust, the receiver allows
  10 assigns per peer per minute, the worker PC must be the home PC, and the
  home claims the task for a local account through `handle_task_claim` checks
  with an audit row. No remote settings route exists (`/settings` 404;
  unsigned `/task-assign` 403); trust changes stay human-only. Events are
  normalized, redacted, and byte-capped on the home PC before serialization
  (`task_board_event_json`, 1900-byte cap) and sanitized as structured JSON
  on `/bus` and `/bus-pull` (never free-text redaction over JSON); duplicate
  `/bus` events re-run side effects under current trust; remote claims are
  pulled and replayed from the local `claims` bus before local claim checks.
  Limits: ids are not home-prefixed; remote assign does not open a remote
  chat or send `task-result`; remote claims are a memory cache rebuilt from
  bus events (not a separate lease store).
- **Autonomy polish wave (AM-B2, AM-B3, AM-B4 + caches):** `EventKind::Autonomy` + `Settings.notify_autonomy` (CONFIG `notify-autonomy` switch, default on) send generic notices (no task text) for cap stops and newly NEEDS YOU tasks, with lazy arming on the first active autonomy/night tick; bell target `visual` opens VISUAL. `BrainTickState`/`board_tick_state`/`board_tick_state_merged`/`adaptive_interval_ms` adapt away tick gaps on the merged local + cached remote board (quiet 4x base capped 4 h, verifying half base floor 100 ms, active base), pull a quiet gap forward when work arrives, and show `tick_state`/`tick_gap_ms` in brain status (`tick gap: Ns (state)`). `BoardFilter`/`filter_board_view`/`board_snapshot_json_filtered`, `/ctl/task-board` `project`/`build`/`history`, `buffdeck-msg task board [--json] [--project P] [--build ID] [--history]`, VISUAL `FILTER` chips + `OLDER REPORTS · 24H+` row, and head-only cached `build::report_history` from `<home>/builds/*.md` (finished, older than 24 h, newest 6, filtered before limiting). `goal_templates::load_from` uses `TextCache`. NX hardening (2026-12-19): remote tasks feed the adaptive state and `autonomy::load_remote_file` uses `TextCache`, `/ctl/task-board` has a direct HTTP route test, and `autonomy-mode` views the filter chips/history row and pointer-clicks `ALL`, `B · OLD-SHIP`, `ALL`, `P · E2E`, and `CLEAR FILTER` with one-line sanitized `[autonomy] board filter:` logs. Limits: UI chips cap at 4 options per kind; report cache assumes temp+rename writes; remote adaptive ticks are unit-tested without an e2e fixture; bell `visual` target and CONFIG `AUTONOMY` switch are not clicked in e2e.
- **Goal templates (AM-B1 / DP-B5):** `src/goal_templates.rs` stores saved
  goals in local `<home>/goal_templates.json` (0600, atomic temp+rename,
  process lock; max 50 templates, id <= 32 chars `[a-z0-9][a-z0-9_-]*`,
  name <= 60, goal <= 1,000, up to 12 task titles x 120 chars; whitespace
  collapsed, task titles de-duplicated case-insensitively, all text
  secret-redacted; missing/corrupt file reads empty and invalid/duplicate
  entries are dropped; updates keep `created_at`; new ids refused at the cap
  while updates still work). `buffdeck-msg goal template list [--json]`,
  `save <id> [--name <label>] --goal "<text>" [--task "<title>"]...`, and
  `rm <id>` edit the file directly so they work with BuffDeck closed;
  `POST /ctl/goal-templates` exposes list/save/rm. `buffdeck-msg autonomy goal
  <name> --template <id>` (goal optional; `--idea` overrides the template
  goal) and `build create --template <id>` add each template task through
  `handle_task_add_full` as a pending `stage:"build"` task on the new build,
  folder, and project with source `goal-template:<id>:<build>:<n>` and
  `depends_on` set to the build's plan task, so template work stays blocked
  until the plan is done and verified; a missing or bad template is refused
  before any folder exists, and `build create --template` refuses a missing,
  empty, or invalid id. Redaction runs before store length checks, so a saved
  template always reloads. VISUAL adds a `GOAL TEMPLATES` row after `GOAL →
  PROJECT` with a button for every saved template (fills the goal/project
  inputs, START FROM GOAL applies the template, CLEAR TEMPLATE stays visible
  with a `<id> MISSING` pill when the selection was removed), and CODE FILES
  adds a bottom row with every template (`code_goal_template_use`) that starts
  a build with its plan task plus template tasks in the open folder. Seven
  unit tests cover store/caps/redaction (including redaction-before-limits
  round trip), control save/list/apply/build-from-template/PLAN refusal plus
  plan-task dependency, the `/ctl/goal-templates` HTTP route, and CLI parsing;
  `autonomy` and `code` e2e cover the flows, plan-task dependency, and
  `build create --template`. Limits: templates are local only (no LAN sync);
  templates are authored through the CLI or `/ctl/goal-templates` (no in-card
  editor); template task entries are titles only; UI template buttons are not
  pointer-clicked in e2e; if adding a template task fails after the build
  exists (disk error), the build stays and an error naming the build is
  returned.
- **Auto-recovery (AM7):** when a task reaches `MAX_TASK_TRIES` or a build
  fails its finalize, one capped recovery pass per task and per build per day
  (`<home>/recovery.json`, 0600, atomic, capped) writes a `recovery` memory
  note, reopens the task with fresh tries (`autopilot::reopen_recovered`), and
  reactivates the build (`build::try_recover_failed_build`); the stale-lease
  reclaim in `brain.rs` recovers too. A failed reopen drops its reservation
  (`release_recovery`), and a corrupt `recovery.json` is quarantined as
  `recovery.json.corrupt-<ms>`. The board shows a **RECOVERED** pill and
  the daily-cap hint; manual **RETRY** is unchanged. When the cap holds, the
  task and build stay `failed`.
- **PLAN/BUILD guard (DP8):** `src/plan.rs` holds `PlanUi` (per chat tab) and
  `wrap_prompt` (idempotent read-only prefix). The VISUAL CHAT composer has a
  MODE row (`plan-mode-plan`, `plan-mode-build`), a PLAN pill and notice, and
  `SEND PLAN`/`QUEUE PLAN` labels; DECK shows PLAN and pauses its queue
  composer; `control.rs::plan_gate` blocks build create/set/step, a2a build,
  and build-task add/claim/reopen/remove/done/fail plus task next/dispatch
  with `PLAN mode is on: ...`. Plain tasks and lists still work. The guard is
  rule-based, not a sandbox. The DECK MESSAGE box and the queue drain apply
  the chat's current PLAN prefix at send time (`wrap_prompt` is idempotent),
  so prompts queued in BUILD (including `/ctl/queue` entries) are wrapped
  when sent during PLAN; the DECK queue composer pauses in PLAN, and prompts
  queued in PLAN keep their prefix after a switch to BUILD. A closed chat
  drops its PLAN mode; the gate follows the visible chat (DECK active chat
  or shown VISUAL CHAT) and is off when no chat or another screen is shown.
  Every chat starts in BUILD on app start.
- **Embedded shell terminal (DP11):** CODE has a **TERMINAL** tab after MCP
  (`src/views_terminal.rs`): a real `$SHELL` login shell in the project folder
  (`pty_session::spawn_shell`, `pick_shell`, `user_shell`), up to 4 live
  shells with LRU eviction of the least recently used unattached shell, shell
  chips, `+ NEW SHELL`, `COPY` (visible screen text), `CLOSE`, scroll, and an
  ended state. Shells run as the user, not in a sandbox; they stop on app
  shutdown and workspace folder clear. Wheel/PageUp scrolling uses the DECK
  direction (`scroll_offset_after`, positive = up into history; unit-tested),
  selecting or reusing a shell resyncs its PTY size to the stored grid
  (`code_term_sync_size`), and `encode_key` has a unit test for control keys,
  navigation, modifiers, and UTF-8 text. `BUFFDECK_DEV_CODE_TERM` /
  `BUFFDECK_DEV_CODE_TERM_CMD` and `[term]` app-log lines drive the e2e shell
  check.
- **Packaging (DP12):** `scripts/package.sh` builds the versioned Linux
  `buffdeck-<version>-x86_64-linux.tar.gz` (+ `.sha256`), optional `.deb`
  (`dpkg-deb`), and a Windows zip from a supplied `.exe`; CI checks package
  contents without publishing. See `docs/PACKAGING.md`.
- **Hosted web workbench:** `hosted/` (`index.html`, `app.mjs`, `style.css`,
  `providers.mjs`, `providers.test.mjs`, `manifest.webmanifest`, icons) offers
  the same helper roster in a browser with browser-local history and can be
  added to the iPhone Home Screen; `node --test hosted/providers.test.mjs`
  covers the zero-price check. No keys, no shell, no automatic tool calls.
- **8 fixed slots:** 0 Freebuff CLI, 1 Freebuff Desktop (read-only monitor),
  2 OpenCode, 3 Kilo Code, 4 Antigravity CLI, 5 Junie Lite, 6 Local/BYOK,
  7 Reserved. Every non-Freebuff provider has max 1 slot per PC.
- **Freebuff hard caps:** max 1 CLI account + 1 Desktop account per PC on every
  plan. `more_accounts`/paid uplift no longer raises caps. Two Desktop accounts
  are never allowed. Desktop monitor slot is off by default and BuffDeck never
  launches Desktop or edits its sign-in files. CLI + Desktop signed in together
  shows a warning and is not the default workflow.
- **Freebuff safety gates:** launching/signing in to Freebuff needs
  `freebuff_ack`; all automatic sends (away, night, auto-dispatch, prompt
  queues, injections) also need `freebuff_automation_ack` (default false),
  unless the user explicitly opts in. `sanitize_account_settings` forces
  `auto_dispatch = false` without both.
- **Night mode:** maximum 6 hours (`NIGHT_MAX_MS` in `src/night.rs`), only for
  overnight use. Provider-only night/away start with an enabled non-Freebuff
  provider while Freebuff acks stay off; Freebuff automation follows the
  double-ack gate and its brain loop is skipped while blocked.
- **Provider workers (WB9 core):** `buffdeck-msg worker send <alias|heavy|support> <text>`
  queues durable jobs (`src/worker_queue.rs`, `<home>/worker_jobs.json`, 0600,
  stale-lock recovery, corrupt-file quarantine, max 32 pending, 8 KB one-line
  text with control bytes stripped and common secrets redacted) that work
  with the app closed. A job is marked `sending` before typing so a failed
  status write can never deliver it twice; queue reads are throttled to
  250 ms when idle.
  `worker status|cancel <id>|clear` reads/edits them. The running app
  auto-launches every stopped enabled non-Freebuff provider PTY with a pending
  job in the same tick and delivers jobs to different ready slots in parallel
  (one job per ready slot per tick via `worker_queue::plan_tick`), after a
  1.5 s startup grace with 1.8 s per-slot pacing. Freebuff/Desktop/Reserved/all
  are refused; Freebuff acks are NOT needed for non-Freebuff jobs. Role
  targets (`heavy`/`support`) skip Freebuff via `target_for_role(..., false)`.
  Disabled slots become clear job errors. Away/night/autonomy auto-dispatch
  and `task dispatch` / `/ctl/task-dispatch` route ready tasks to an idle
  enabled worker slot via this queue when Freebuff automation is off or has no
  idle signed-in account; explicit `--to <alias|heavy|support>` works and
  refuses a busy alias. Each PC keeps its own worker queue (no queue
  replication); paired peers can call the signed `/ctl/task-dispatch` and
  `/worker-send` endpoints (agent/control trust, 20/min) or use
  `worker send --pc <peer>`. Remote admin uses signed `/worker-list` and
  `/worker-cancel` (agent/control trust, separate 30/min limit, newest 20
  jobs): `worker status --pc <peer>` and `worker cancel --pc <peer> <id>`
  (pending jobs only).
- **Agent mesh:** zero-token notes on the shared bus (`agent.<alias>` and
  `agent.all`), per-agent cursors, works without the app running:
  `buffdeck-msg mesh list|whoami|send <to|all> <text>|inbox [--peek]|wait [--timeout N]|status|sync [<peer>]`.
  With BuffDeck running, `mesh send` pushes to paired PCs over signed `/bus`
  and the app pulls peer bus events every 4 s (`mesh sync` pulls on demand).
  With the sender app closed, notes wait in the 0600 `mesh-outbox.json`
  outbox (max 100, duplicate event ids replace earlier entries) and the next running app flushes them before bus
  pull, removing an entry only when all paired peers accept it. Remote
  notes from another PC with the same alias stay visible; own-PC notes are
  excluded. Never injects prompts into Freebuff slots; Desktop cannot
  send/receive.
- **Durable drafts:** `src/drafts.rs` atomically saves prompt inputs to
  `<buffdeck-home>/drafts.json` (+ `.bak` + flushed `drafts.journal`), restores
  on startup, and clears only after a successful send (`clear_input_sent` /
  workbench submit). Saves are coalesced for 250 ms and flushed on tick and
  shutdown; `.bak` is never overwritten by a corrupt main file. Restored
  inputs include `wbprompt`, `chat`, `queue`, `msg`, `fleetprompt`, `taskadd`,
  `a2a*`, `newproj*`, `braintell`, `tpltext`.
- **Non-Freebuff slots start off** until enabled in CONFIG → PROVIDERS & FAIR
  USE. Freebuff CLI OFF blocks Deck, WORKBENCH, and plain-login launches;
  provider PTY sessions stop on app shutdown and have a STOP control.
- **Workbench sidebar:** project folders with Working/Settled session groups,
  collapse/expand chevrons, item counts, selected-project path + W/S counts,
  case-insensitive search (`wbsearch`), NEW, CHAT, MAP (ProjMap), provider
  sessions and Freebuff tabs grouped under their project folder. Narrow
  (<980 px) mode replaces the sidebar with a compact PROJECTS strip (search,
  MAP, clickable project chips) above a FREEBUFF / ASK HOSTED switch (and the
  roster only under ASK); the provider terminal header wraps and hides the
  composer draft badge at 420 px. The selected project shows a details line
  (git branch, folder age, computer from `settings.machine_name` or
  `this PC`). Hovering a project, working, or settled row shows the
  `wb-hover-card` overlay via GPUI `on_hover` (full title, path/project,
  `W n · S n`, status, and details; logs `[workbench] hover: <kind> · <title>`
  and `hover: clear`; earlier "no hover event" notes were wrong). Project
  details are computed in `wb_poll` (on selection change and at most every
  2 s) and cached in `WorkbenchUi.details`, so the sidebar render path does
  no file I/O. A violet `MESH n` pill shows in the sidebar
  FREEBUFF row and Freebuff center header when the local `freebuff` alias has
  unread mesh notes (`agent_mesh::unread_count`, peek-only, refreshed at most
  every 2 s by `wb_poll`).

## Hard rules

- Never touch real `~/.config/freebuff-desktop`, `~/.config/manicode`,
  `~/.config/buffdeck`, `~/.local`, or `~/.codex` in tests/spikes. Use temp
  `BUFFDECK_HOME`/`HOME` and fake binaries.
- Never log, print, or commit secrets, tokens, cookies, or credentials.
- No wrappers/proxies/headless automation/account rotation/credential import
  for providers whose rules forbid them. Freebuff stays a passive,
  human-started official PTY by default; state the host-as-wrapper caveat.
- No ChatGPT slot yet; only [docs/CONNECT-CHATGPT.md](docs/CONNECT-CHATGPT.md)
  (plan only). No consumer Gemini CLI, Qwen Code, or OmniRush free slots.
- Hermes ACP trial: non-Freebuff ACP providers only (OpenCode/Kilo), disabled
  by default, not wired to launch (`src/providers/hermes_acp.rs`).
- 2 Freebuff Desktop accounts: never allowed, never auto-sign-out; warn and
  refuse launch. Do not edit Desktop sign-in files.
- Do not deploy/reset/push without user request. The user's standing request
  for this cycle is to commit and push fully and often.
- Use the repo's existing libraries; no new dependencies without a reason.

## Build, test, and checks

```sh
cargo fmt                 # --check is clean
cargo check
cargo test --quiet          # 590 passed, 5 ignored (bin, 595 total) + 10 passed (helper)
node --test hosted/providers.test.mjs   # 2 passed
cargo build
```

E2E (`scripts/e2e.sh`) needs headless sway/grim (`sway`, `swaymsg`, `grim`,
`python3`, `cargo`). On this Windows machine run it in WSL Ubuntu with
`CARGO_TARGET_DIR=$HOME/.cache/buffdeck-target ./scripts/e2e.sh all`; it passes
all 30 suites (about 6 minutes; last run 387.3s). PD4/PD5 hooks and checks:
`BUFFDECK_PREVIEW_BROWSER=<program>` overrides the browser opener for the
`code` e2e fake browser; the virtual pointer helper has a `move` mode for
`workbench` hover checks and reads `VPTR_W`/`VPTR_H` output extents (default
1280x720; 420x800 for the narrow hover check). New dev hooks for e2e: `BUFFDECK_DEV_INCOGNITO=1`
starts one incognito chat (`dev incognito evidence:` log line),
`BUFFDECK_DEV_CODE_SEARCH=<text>` / `BUFFDECK_DEV_CODE_SEARCH_OPEN=1` run a
CODE FILES search (`dev search evidence:` log line), and
`buffdeck-msg autonomy schedule HH:MM HH:MM|off` sets a window around the
current local minute to force schedule boundaries, and
`buffdeck-msg autonomy limits [--parallel 1..4] [--daily 1..999]` sets the
worker and daily dispatch caps. PD2 hooks: `BUFFDECK_DEV_CODE_EDIT=<rel>` (with
`BUFFDECK_DEV_CODE_EDIT_TEXT` and `BUFFDECK_DEV_CODE_EDIT_SAVE=1`) opens, fills,
and saves a CODE file (`dev edit evidence:` log line),
`BUFFDECK_DEV_SETTINGS_ADV=1` opens the advanced CONFIG cards,
`BUFFDECK_DEV_KEYMAP_REMAP="action=key"` applies a shortcut remap
(`dev keymap evidence:` log line), and `BUFFDECK_DEV_LAUNCHER_LOG=1` logs DECK
launcher recent projects (`dev launcher evidence:` log line). PD3 hooks:
`BUFFDECK_DEV_CODE_PREVIEW=<target-or-url>` loads the CODE PREVIEW tab
(`dev preview evidence:` log line), `BUFFDECK_DEV_CHAT_UNDO=1` (with optional
`BUFFDECK_DEV_CHAT_UNDO_DELAY_MS`) runs UNDO TURN on the next finalized turn
snapshot (`turn snapshot active/finalized/undone:` log lines), and
`FAKE_FREEBUFF_TURN_EDITS="a.txt=after-a;b.txt=after-b"` makes the fake CLI
edit project files during a turn (also supports `__DELETE__`). GT hook:
`BUFFDECK_DEV_CODE_GOAL_TEMPLATE=<id>` starts a CODE build from a saved goal
template in the open folder (`code goal template:` log line, same handler as
clicking the CODE row button); `autonomy` saves/lists/applies/updates/removes a
template through `buffdeck-msg goal template`. Fixtures use one signed-in Freebuff CLI
account, `BUFFDECK_DEV_START=none` when no tab must start, temp
`HOME`/`BUFFDECK_HOME`, and fake CLIs (`fake-freebuff`, `fake-provider`). The
`clicks`/`desktop` suites use real pointer clicks at 1280×720: rail items are
WORK, DECK, CODE, FLEET, AGENTS, HISTORY, CONFIG, MORE; when MORE is open the
rail shrinks to fit (LESS 465, STATS 499, MESSAGES 548, PROMPTS 597, VISUAL
647). `ui_state.json` is debounced (900 ms), so wait with `wait_ui_screen`.
Do not pass `BUFFDECK_DEV_NAV` when a suite checks saved screen changes (the
hook pins the saved screen); seed `ui_state.json` instead. Under the hard cap
the brain holds the only signed-in CLI account, so Freebuff auto-dispatch
cannot claim worker tasks (the suites assert this). With Freebuff acks off and
an enabled provider, the `providers` suite asserts `worker-away` and
`worker-night` route tasks to Kilo/OpenCode and no Freebuff brain starts.
`cargo clippy` is not
installed in the WSL toolchain; `scripts/provider-spikes.sh` checks local
provider binaries/versions in temp homes (OpenCode/Kilo found; Antigravity,
Junie, and Hermes missing; Freebuff WSL binary lacks `node`), while live
logins, quotas, terms, hosted inference, and R5 release steps are not run.
LAN mesh notes sync through signed peer `/bus` push/pull while BuffDeck runs
(4 s background peer sync; `mesh sync` pulls on demand); with the sender app
closed notes wait in the 0600 `mesh-outbox.json` outbox and flush when the
app runs again. `worker send --pc <peer>` dispatches through signed
`/worker-send` (agent/control trust, 20/min); `worker status --pc <peer>` and
`worker cancel --pc <peer> <id>` use signed `/worker-list` and `/worker-cancel`
(agent/control trust, separate 30/min limit, newest 20 jobs, pending cancel
only). Remote dispatch/admin need the local app and a paired peer with agent
or control trust; the remote queue itself is not replicated.

## Handoff for Astra 6.3 UI

- UI state and pure models are separated: `src/providers/` (slots, caps,
  launch decisions), `src/workbench.rs` (grouping, rows, role targets),
  `src/views_workbench.rs` (Workbench rendering + PTY), `src/views_accounts.rs`
  (Providers & Fair Use card), `src/drafts.rs`, `src/agent_mesh.rs`,
  `src/worker_queue.rs`, `src/handoff.rs`.
- Do not hard-code model IDs; slots carry `model_preference`, and roles choose
  eligible enabled slots via `target_for_role`.
- Keep input ids stable (`wbsearch`, `wbprompt`, `slot0..slot7`, etc. in
  `INPUT_IDS`) and
  the `Nav`/action names so e2e and keybindings survive a UI rewrite.
- See [docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md) for architecture,
  file map, data files, and known gaps.

## Update ritual

1. Before a change, read `TASKS.md`, this file, and the relevant board.
2. After a change, update the card status/evidence in `TASKS.md`,
   `docs/WORKBENCH-ROADMAP.md`, and affected docs; keep history instead of
   deleting decisions.
3. Run the smallest check that covers the change (usually
   `cargo check` + focused tests; full `cargo test --quiet` before commit).
4. Commit and push at meaningful checkpoints and at the end of the cycle.
