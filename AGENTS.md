# BuffDeck project context (for coding agents)

**Core spec:** [CORE-SPEC.md](CORE-SPEC.md) is the core direction (2026-12-21:
many free agents, one unified workflow). Read it first, then [TASKS.md](TASKS.md),
[docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md), and
[docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md). Keep those records
updated after every wave.

**ONE (2026-12-22, spec v4; current direction on top of the core):**
[docs/ONE-SPEC.md](docs/ONE-SPEC.md) and [docs/ONE-KANBAN.md](docs/ONE-KANBAN.md):
**the project directory is the one source of truth** (one folder = one
project; every chat and project `belongs_to` it — `folder::directory_of` /
`directory_of_chat`, §5.8). **Slice S0 is built** (on `main`): 4 rail buttons
HOME / BOARD / TEAM / SETTINGS, BOARD read from `docs/tickets/`, the folder
walk test (`folder::walktest`), and the picker fallback (`fallback.rs`:
never picks a paid plan, training models need consent, the "session is in use
elsewhere / take over" screen is a blocker → reroute, never auto-press take
over). CLI: `buffdeck-msg one walktest|board|fallback --dry`. Settings
**v6.1 vision pass (2026-12-22, VISION-1):** every worker works together as
one team; the directory is the one source of truth; simple, elegant, 1970s
Unix style; full featured without cluttering the stage; ONE simple elegant
loop is fine for now. Default theme is **Unix 1970s** (`theme::UNIX`,
phosphor green/amber on near-black, square flat panels, mono text, `[STATE]`
tags, `$` prompts, `->` steps, inverse current step). ONE BOARD shows one
`DIR` line and one `TEAM` line (`team_plan`: Buffy leads, lead engine builds,
companion reviews and backs up, fallbacks ready); ONE TEAM shows a `ONE
TEAM · ONE LOOP` table with every worker's job above the model picks and
live crew rows. **v6 correction
(2026-12-22, FULL-ONE-1):** the user said the app was simplified too much;
all old features stay and the **old screens are the default** again
(`Settings.one_ui` default **OFF**, explicit `true` kept). A bright **ONE**
button in the top bar (`top-one`) opens the 4-button layout from any old
screen; SETTINGS → Advanced → OPEN OLD SCREENS and CONFIG → ONE LAYOUT still
switch both ways. The ONE screens are full features: HOME = start box
(`oneidea` → `~/Projects/<slug>`, brain files, card 001 in GRILLING, then
BOARD) + up to 4 factories from `Settings.known_dirs`/`factory_pins` (pins
first, ≤ 4; pin toggle, status, `this PC`) + search line (`onefind`) + Open
folder (`onedir`) + Assistant panel (`oneask`: start, open, digest, explain,
help); BOARD = flow ribbon, one next-action button, 7 columns, ticket detail,
note composer (`onecompose` writes `context.md`), Archive/Unarchive, Open old
workbench; TEAM = Buffy/Assistant model picks, live crew rows, free supply
count, REFRESH, START NEXT, switches (factories in motion, auto fallback,
training consent), home PCs; SETTINGS = Accounts, Privacy & consent,
Appearance, Advanced, Models. Next: `SUPPLY-1` (free pool across engines and
paired PCs, incl. paired-PC lending), then the remaining parked streams:
the parked streams (ONE-KANBAN §2.3): `DIR-POWER`, `REMOTE-1`, `SUPPLY-1`, lead + companion + two fallbacks alongside
(zero Freebuff needed), TEAM as the only model place, factories in motion
(hot list, pin ≤ 4, one home PC), folder-first brain, takeover, 1–2 account
flow, multiplatform never running out, and reasoning effort only if
`SPIKE-EFFORT` shows a cost win (`docs/REASONING-ONE.md`).

## What BuffDeck is now (2026-12-20)

BuffDeck is a native Linux and Windows workbench and control deck. **Freebuff is the center
workflow** (user direction 2026-12-19, D20 in TASKS.md): the hosted zero-price
Studio is a text-only helper (no computer use) that opens only under ASK.
Revisit this only when the user names another AI that can really use the
computer.

- **Core direction (2026-12-21, [CORE-SPEC.md](CORE-SPEC.md)):** many free
  agents, one unified workflow. Freebuff (human-started; needs a person
  present, no local unattended trigger or exception) + freecode.sh (freecode
  by Freecode Inc., a separate product) aim for 100% uptime, with BuffDeck's
  own free vision+tool models as the third engine. A free Buffy schedule can
  run at most once every 15 minutes; a free scheduled worker with the OpenCode
  model answered job 0009 (answer 64 at 23:22:41 on 2026-12-27) with nobody
  logged in. Urgent needs: project and change tracking, one reading place for
  Freebuff Desktop + Freebuff CLI + freecode.sh, and other PCs' projects and
  workflows as one unified workflow. Account rule: the same Freebuff account
  on Desktop + CLI is fine and shows no warning; a different account on each
  platform shows `ACCOUNT_MISMATCH_WARNING`; 2 live Desktop accounts are never
  allowed. **New Freebuff account flow (user direction 2026-12-22):** 1–2
  accounts per PC; a login goes to one platform or both if available
  (Freebuff: both CLI and Desktop); only one account is active; a 2nd account
  is held (not logged in) and the user is told; switching holds the current
  account and turns the other on in both platforms at once (docs/ONE-SPEC.md
  §11, card ACCT-1). Use github.com/Bindles/skills `parallel-delivery` for cards;
  `agent2agent` is on again for the dual-OS (Windows + Omarchy Linux) build
  loop (user direction 2026-12-21): hub https://github.com/bindles/agent2agent,
  agent on this PC `windows-buffy`, Omarchy Linux agent `linux-buffy`, shared
  note `buffdeck-dual-os-2026-12-21`.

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
  `docs/COMPUTER-USE.md` records the workflow, the opt-in native computer
  bridge, and the alternatives (Open Interpreter is the best next third-party
  candidate; BuffDeck's own bridge is wired).
- **Flowkit workflow (2026-12-20):** the AI coding workflow from the video
  *How to Actually Code with AI (ft. Matt Pocock)* lives in `flowkit/` as a
  standalone kit separate from BuffDeck: `flow.py` (Python 3 stdlib CLI),
  `flow`/`flow.cmd` launchers, nine skills and ten templates, 31 kit tests,
  and its own README. The loop is grill with docs → glossary + ADRs → spec →
  tickets → implement each ticket in a fresh session in its own git worktree
  → two-axis review (Standards + Spec) → retro. BuffDeck embeds the kit
  (`src/flowkit.rs`) and launches it from a **WORKFLOW · FLOWKIT** card in the
  WORKBENCH Freebuff center (  `wbflow` input; buttons INIT, GRILL, GLOSSARY,
  ADR, SPEC, TICKETS, IMPLEMENT, REVIEW, RETRO, ARCH) and from ten
  command-palette actions in group **Workflow** (`flow-init` … `flow-retro`,
  `flow-arch`, no default keys).
  Every step except INIT first runs `init --install`, which writes
  `GLOSSARY.md`, `docs/CODING_STANDARDS.md`, `docs/{adr,specs,tickets,reviews,
  retros}/`, the `AGENTS.md` Flowkit block, and `.agents/skills/flow-*/`.
  Prompt steps load a complete prompt into a **fresh Freebuff chat** composer
  (VISUAL → CHAT) in the project folder; because the composer is one line high
  and clips long text, the full prompt is also saved at
  `<home>/flow-prompts/<project>-<step>.md` (log field `prompt_file=`);
  IMPLEMENT first creates or reuses the
  ticket worktree (`flow/<feature>-<NN>` under
  `<FLOWKIT_HOME>/worktrees`), marks the ticket `in-progress`, and opens the
  fresh chat in that worktree. BuffDeck NEVER auto-sends: the human checks the
  prompt and presses Enter; if Freebuff is off, gated, or has no free normal
  tab, the prompt is copied to the clipboard. `buffdeck-msg flow <command>
  [args...]` runs the kit locally and works with BuffDeck closed (`--json`
  errors stay JSON on stdout).   `flow-arch` runs the deep-modules `improve-architecture` pass (`ARCH-REVIEW.md`,
  `PR.md`); the review step requires automated checks first, a PR-ready body
  with execution evidence, merge danger, and rollback, and the implement
  prompts enforce context hygiene (smart zone ~150k, subagent exploration, new
  session when full). Full guide and video map: [docs/WORKFLOW.md](docs/WORKFLOW.md).
- **Windows port (K wave, 2026-12-20):** BuffDeck runs natively on Windows and
  all 20 gaps in `docs/WINDOWS-PORT.md` are handled. Key pieces: `\?\` prefix
  stripped from canonical paths (`platform::strip_win_prefix`); CODE shell
  picker `BUFFDECK_SHELL` > `%COMSPEC%` > `pwsh.exe` > `powershell.exe` >
  `cmd.exe` with no `-l`; `config::cli_bin` Windows candidates plus
  `cli_invocation` for `.cmd/.bat` through `cmd.exe /C`; `desktop_home` also
  reads `%APPDATA%\freebuff-desktop`; ProjMap Windows discovery/launch/focus
  (`src/project/`, `projmap-win/`); hidden `taskkill /PID`, native Windows
  toast (WinRT `ToastText02`) with WinForms balloon fallback and an opt-in
  tray icon option (`Settings.notify_tray`, `src/tray/`, `Shell_NotifyIconW`),
  Windows `pid_is_freebuff_cli`, worker
  `pid_alive` via `instance::pid_running`; Windows CLI install via
  `npm install -g freebuff`; doctor `.cmd`/`os_name` checks; helper
  `buffdeck-msg.cmd` in `<buffdeck_home>/bin`; Windows fonts (`Segoe UI`,
  `Cascadia Mono`); night sleep inhibit via hidden PowerShell
  `SetThreadExecutionState`. Headless smoke test: `scripts/smoke-windows.ps1`
  (13 checks, temp homes). Windowed e2e: `scripts/e2e-windows.ps1` (real
  debug app window with temp homes; 15 checks: window, window-draw (PrintWindow
  capture, size + drawn pixels), instance lock, control route, tray icon +
  balloon, CODE terminal shell, ProjMap launch, projmap-draw (PrintWindow
  capture, size + drawn pixels), ProjMap focus, shutdown; 15 passed, 0 failed
  on PowerShell 5.1 and 7, 2026-12-21). `-ShotDir <dir>` saves PNG captures;
  the visual Windows GUI check (WIN-VISUAL, 2026-12-21) viewed WORKBENCH,
  CODE terminal, CONFIG WORKFLOW pills and ProjMap from those captures
  (`docs/screenshots/windows-*.png`) and fixed clipped CONFIG fair-use text
  (`src/views_accounts.rs`). The WSL e2e suites remain the UI gate. See
  [docs/WINDOWS-PORT.md](docs/WINDOWS-PORT.md) §8-§9.
- **Native tool calling + computer-use (K7, 2026-12-20):** `src/toolcall/`
  (OpenAI-compatible `tools`/`tool_calls` loop, 9 project tools: `read_file`,
  `list_dir`, `search_files`, `git_status`, `git_diff`; gated `write_file`,
  `run_command`, `computer_screenshot`, `computer_action`; project path sandbox;
  caps: `max_steps` 6, `max_output` 8000 chars, 2048 tokens, 60 s tool / 120 s
  model timeout), `src/computer/` (Windows hidden PowerShell, Linux
  `grim`/`scrot`/`gnome-screenshot` + `ydotool`/`wtype`; `BUFFDECK_SCREENSHOT_CMD`
  and `BUFFDECK_INPUT_CMD` test overrides), `hosted/tool_agent.mjs` (standalone
  Node 22: mirrors the zero-price rule, picks the first tool-capable free
  model, 2 retries, BYOK `--base-url` + inherited `BUFFDECK_TOOL_API_KEY`).
  CLI: `buffdeck-msg tool list|run [--project DIR] [--model M] [--base-url
  URL] [--max-steps N] [--allow-write] [--allow-shell] [--allow-computer]
  [--json] <task...>` and `buffdeck-msg computer status|screenshot|click X Y|
  doubleclick X Y|move X Y|scroll X Y DY|type TEXT|key COMBO` (works with
  BuffDeck closed). Read-only by default; safety flags gate write/shell/
  computer. With `--allow-computer`, a `computer_screenshot` PNG is attached as
  an `image_url` part for vision-capable models (newest 2 per request, 2 MB
  attach limit, older ones become a text note); the helper prefers a free
  vision+tool model when computer use is on and refuses an explicit free model
  with no image input once a screenshot is attached, so text-only models get no
  pixels on the free gateway; BYOK endpoints receive the image parts. On
  Windows an oversized screenshot is downscaled with hidden PowerShell
  (`shrink_png`, scales 0.75 to 0.15) to fit the 2 MB limit. `tool` CLI help
  states that screenshots go to the model provider.
  Guide: [docs/NATIVE-TOOLS.md](docs/NATIVE-TOOLS.md).
- **In-app computer-use agent (CORE-1, 2026-12-21):** WORKBENCH Freebuff
  center header **Use this PC** (`fb-use-pc`) opens an opt-in computer-use
  panel (`src/use_pc.rs`, `src/views_workbench/pc_agent.rs`). PC ACCESS,
  WRITE FILES and SHELL default OFF; START requires PC ACCESS. Model picker
  over verified zero-price vision+tool Kilo models (AUTO + listed candidates,
  up to 4 fallback attempts per step; `list_free_vision_models` in
  `src/toolcall/`, `freeVisionToolModels`/`listModels` in
  `hosted/tool_agent.mjs`). Caps: 24 steps (hard limit 40), 10 minutes,
  8,000-char task. `pc-stop` stops before the next step; `pctask` input
  (`INPUT_IDS` is 76) + Enter or `pc-start`; log rows stream through
  `wb_poll`. Screenshots go to the model provider. While PC ACCESS is on,
  the agent may click and type on vendor desktop app windows (Freebuff
  Desktop, freecode Desktop); Freebuff CLI terminal tabs stay human-started.
  `toolcall::run_loop_with` adds stop checks and live log callbacks.
  Tests: `use_pc::` 8, `toolcall::` 17, `node --test hosted/tool_agent.test.mjs`
  11. Limits: panel not viewed; no real input run yet.
- **CORE wave 2 (2026-12-21, user answers in CORE-SPEC.md v2; all three
  urgent needs in one wave, parallel-delivery only):** installed freecode on
  this Windows PC (CLI `0.1.0-rc.1993` via npm, Desktop `0.1.0-rc.2027` NSIS
  `/S` to `%LOCALAPPDATA%\Programs\freecode`; not signed in). **CORE-3**
  `src/freecode.rs`: read-only reader, roots `$FREECODE_HOME` /
  `~/.freecode/native/<client>`, shared `data/opencode/opencode.db` decoded
  with existing `rusqlite` (schema-tolerant `project`/`session`/`message`/
  `part`; changed files, model; plain-JSON email only, no tokens), usage
  caveat (daily allowance is API-only), `account_warning` (Desktop/CLI/web,
  never compared with Freebuff); CLI `buffdeck-msg freecode
  status|projects|sessions [--json]` works with the app closed. **CORE-4**
  `src/project_index.rs`: `WorkspaceIndex` (projects + timeline, `pc`,
  `remote`), local build (projects root + `.projmap.json`, git branch/dirty/
  changed/last commit, Freebuff CLI chats, Freebuff Desktop threads, freecode
  sessions), `merge_remote`, JSON helpers. **CORE-5**
  `src/views_workbench/all_engines.rs`: **ALL ENGINES** card in the WORKBENCH
  Freebuff center (HOME PC pill, project rows with PC chip + CLI/DESKTOP/
  FREECODE tags + changed files, timeline rows, `ae-refresh`, `ae-more`,
  cached every 8 s). **CORE-6** signed `POST /workspace-index` (agent trust,
  30/min, 4 KB cap; `src/control/remote/workspace.rs` + `src/fleet.rs`
  allowlist) and `src/workspace_sync.rs` (30 s non-blocking sync, 0600
  `workspace_peers.json`, max 16 peers, `merged_index`). **CORE-8** live test:
  real 1920x1080 screenshot plus free vision model call; found the 2 MB
  pre-check that skipped `fit_screenshot`; fixed in `src/toolcall/mod.rs` and
  tested with the real PNG via `BD_TEST_LARGE_PNG`. Checks: fmt/check/clippy
  0, `cargo test --bin buffdeck` 734 passed / 0 failed / 7 ignored (741
  total), node 11/11. Not verified: ALL ENGINES card on screen, two-PC sync,
  real freecode data, real input, live vision rerun after the fix; app
  rebuild blocked by running PID 7556.
- **SP8 wave (2026-12-21):** eight more backlog files split into deep
  modules with the same public API, tests and comments: `src/msg_cli/autonomy.rs`
  -> `src/msg_cli/autonomy/` (5 files), `src/scan.rs` -> `src/scan/` (5 files;
  5 tests), `src/night.rs` -> `src/night/` (6 files; 9 tests),
  `src/app/sessions.rs` -> `src/app/sessions/` (6 files),
  `src/views_autonomy.rs` -> `src/views_autonomy/` (4 files),
  `src/views_deck/panels_live.rs` -> `src/views_deck/panels_live/` (4 files),
  `src/desktop_pane/win.rs` -> `src/desktop_pane/win/` (5 files; 5 tests) and
  `src/views_overview/cards.rs` -> `src/views_overview/cards/` (4 files). Counts
  equal baseline in all 8 groups, every string literal equal except the moved
  `include_str!` path in `night/report.rs`; Windows smoke
  13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`: 31/31 in
  415.0 s; evidence in TASKS.md SP8-0.
- **SP7 wave (2026-12-21):** eight more backlog files split into deep
  modules with the same public API, tests and comments: `src/autonomy/runtime.rs`
  -> `src/autonomy/runtime/` (7 files), `src/peers.rs` -> `src/peers/` (5 files;
  13 tests), `src/app/tick.rs` -> `src/app/tick/` (7 files; `tick` calls phase
  helpers in the old order), `src/account_limits.rs` -> `src/account_limits/`
  (5 files; 14 tests), `src/views_deck/terminal.rs` -> `src/views_deck/terminal/`
  (6 files), `src/views_deck/panels_message.rs` ->
  `src/views_deck/panels_message/` (7 files), `src/control/remote.rs` ->
  `src/control/remote/` (6 files) and `src/desktop.rs` -> `src/desktop/`
  (6 files; 5 tests). Counts equal baseline in all 8 groups, every string
  literal equal; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL
  `./scripts/e2e.sh all`: 31/31 in 397.3 s; evidence in
  TASKS.md SP7-0.
- **SP6 wave (2026-12-21):** eight more backlog files split into deep
  modules with the same public API, tests and comments: `src/control/mod.rs`
  (root 86 lines + `types.rs`, `state.rs`, `delivery.rs`, `helper.rs`,
  `runtime.rs`), `src/control/tasks.rs` -> `src/control/tasks/` (6 files),
  `src/app/render.rs` -> `src/app/render/` (5 files), `src/views_code/render.rs`
  -> `src/views_code/render/` (3 files), `src/app/queues.rs` ->
  `src/app/queues/` (4 files), `src/workbench.rs` -> `src/workbench/` (5 files;
  10 tests stay `workbench::tests::*`), `src/views_fleet/render.rs` ->
  `src/views_fleet/render/` (4 files) and `src/msg_cli/dispatch.rs` ->
  `src/msg_cli/dispatch/` (4 files). A runner restart cancelled the
  `msg_cli.dispatch` card after it wrote its files; the integrator fixed the
  `&env` borrows in the match arms. Counts equal baseline in all 8 groups,
  literals equal; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL
  `./scripts/e2e.sh all` 31/31 in 406.0 s; evidence in TASKS.md SP6-0.
- **SP5 wave (2026-12-21):** the seven next backlog files split into deep
  modules with the same public API, tests and comments: `src/control/messages.rs`
  (root + 5 modules), `src/control/http.rs` (root + 8 modules),
  `src/app/mod.rs` (root + 7 new modules), `src/providers/mod.rs` (root + 6
  modules + `tests.rs`; 13 tests), `src/views_messages/` (5 files),
  `src/computer/` (8 files; 11 tests) and `src/views_terminal.rs` +
  `src/views_terminal/` (6 files; 3 tests). Evidence in TASKS.md SP5-0; WSL
  `./scripts/e2e.sh all`: all 31 suites passed in 390.4 s. The e2e `desktop`
  bell check now compares a crop of the panel region (`860,92 400x160`)
  instead of the whole shot, and `threads`, `restart`, `link`, `clicks` and
  `click_screen_round` have slow-start waits (TASKS.md SP5-0). SP5 polish
  (TASKS.md SP5-P): the two `→` mojibake characters restored in
  `control/messages/{send,threads}.rs`, `shot_region_once` now takes a real
  crop (`grim -g` without `-o`; `bell-panel` 33926 -> 17885 -> 33926 bytes),
  clean WSL `./scripts/e2e.sh all` 31/31 in 427.7 s.
- **SP4 wave (2026-12-21):** third-pass split of the two `render.rs` shells
  left by SP3, with the same public API, tests and comments: `src/views_chat/`
  (12 files; `render.rs` 145 -> 77 lines + new `status.rs` with `ChatFrame`
  and `chat_frame`; `ChatSendPlan` and `chat_send_plan` moved from `mod.rs`
  to `send.rs` with `#[allow(unused_imports)] pub use send::{ChatSendPlan,
  chat_send_plan};`), `src/views_a2a/` (13 files; `render.rs` 133 -> 120
  lines + new `select.rs` with `a2a_select_thread`). Evidence in TASKS.md
  SP4-0.
- **SP3 wave (2026-12-21):** second-pass splits inside the SP2 module
  directories with the same public API, ids, labels, tests and comments:
  `src/views_a2a/` (12 files; `render.rs` 914 -> 133 lines + `header.rs`,
  `compose.rs`, `list.rs`, `detail.rs`, `thread_rows.rs`), `src/views_chat/`
  (11 files; `render.rs` 949 -> 145 lines + `top_bar.rs`, `timeline.rs`,
  `composer.rs`, `empty.rs`), `src/snapshots/` (13 files; + `limits.rs`,
  `manifest.rs`, `diff.rs`, `restore.rs`), `src/config/` (12 files; +
  `layout.rs`, `sanitize.rs`), `src/views_prompts/` (12 files; + `tab_rows.rs`,
  `list_rows.rs`, `batch_rows.rs`, `recovery_actions.rs`). Evidence in TASKS.md
  SP3-0.
- **SP2 wave (2026-12-21):** deep-module splits of six more large modules with
  the same public API, test names and comments: `src/views_a2a/` (7 files:
  `mod.rs`, `types.rs`, `style.rs`, `rows.rs`, `render.rs`, `thread.rs`,
  `actions.rs`), `src/views_chat/` (7 files: `mod.rs`, `mode.rs`, `send.rs`,
  `snapshots.rs`, `snapshot_panel.rs`, `render.rs`, `tests.rs`),
  `src/snapshots/` (9 files: `mod.rs`, `types.rs`, `util.rs`, `git.rs`,
  `store.rs`, `capture.rs`, `finalize.rs`, `undo.rs`, `tests.rs`),
  `src/config/` (10 files: `mod.rs`, `tabs.rs`, `settings.rs`, `paths.rs`,
  `store.rs`, `identity.rs`, `cli.rs`, `profiles.rs`, `net.rs`, `tests.rs`),
  `src/views_prompts/` (8 files: `mod.rs`, `types.rs`, `actions.rs`,
  `render.rs`, `list.rs`, `detail.rs`, `tab_detail.rs`, `batch_detail.rs`),
  `src/autopilot/` (8 files: `mod.rs`, `types.rs`, `store.rs`, `dispatch.rs`,
  `lifecycle.rs`, `verify.rs`, `prompt.rs`, `tests.rs`). Evidence in TASKS.md
  SP2-0.
- **SP wave (2026-12-21):** deep-module splits of six large modules with the
  same public API, test names and comments: `src/build/` (7 files: `mod.rs`,
  `types.rs`, `store.rs`, `tick.rs`, `report.rs`, `verify.rs`, `tests.rs`),
  `src/code/` (10 files: `mod.rs`, `types.rs`, `util.rs`, `tree.rs`,
  `search.rs`, `files.rs`, `git.rs`, `run.rs`, `worktree.rs`, `tests.rs`),
  `src/project/` (6 files: `mod.rs`, `create.rs`, `preflight.rs`,
  `projmap.rs`, `lan.rs`, `tests.rs`), `src/preview/` (9 files: `mod.rs`,
  `types.rs`, `url.rs`, `http.rs`, `local.rs`, `html.rs`, `load.rs`,
  `candidates.rs`, `tests.rs`), `src/a2a/` (10 files: `mod.rs`, `types.rs`,
  `parse.rs`, `hub.rs`, `read.rs`, `load.rs`, `cli.rs`, `work.rs`,
  `build_bridge.rs`, `tests.rs`), `src/pty_session/` (9 files: `mod.rs`,
  `screen.rs`, `shell.rs`, `keys.rs`, `incognito.rs`, `session.rs`,
  `portable_tests.rs`, `win_probe.rs`, `tests.rs`). Internal helpers shared
  across submodules are `pub(super)`; `mod.rs` re-exports only `pub` items.
  Evidence in TASKS.md SP-0.
- **PW wave (2026-12-20):** native Windows toast first with WinForms balloon
  fallback (`src/notify.rs`, `BD_NOTIFY_DRY=1` headless dry run cleared for
  real notices, hex-decode guard, hidden PowerShell dry-run unit test, no real
  toast shown); per-slot WORKBENCH provider hover card on the wide `PROVIDERS`
  rows and the narrow `wb-narrow-prov-<idx>` chips (bottom-anchored narrow
  card so it never covers the chip, one `wb_provider_row` helper;
  `workbench::provider_hover_card`, `provider:<idx>` keys kept across renders,
  `workbench` e2e `wb-hover-prov`/`wb-hover-prov-clear` and
  `wb-hover-narrow-prov`/`wb-hover-narrow-prov-clear`); `src/toolcall/` split
  into `mod.rs`/`tools.rs`/`tests.rs` (same public API, `ToolTransport` alias);
  `scripts/smoke-windows.ps1` 13 checks (workflow, tool list, tool
  help/usage, computer status); CI Node 22 + Node/Flowkit test steps in `ci`
  and `windows` jobs; `cargo fmt --check` and `cargo clippy --all-targets -- -D
  warnings` clean on Windows and in WSL, WSL `cargo check --all-targets` zero
  warnings. The `clicks` e2e brain-dialog CLOSE click is at (920, 566).
- **BR wave (2026-12-20):** deep-module splits of five large modules with the
  same public API, test names and comments: `src/brain/` (8 files: `mod.rs`,
  `prompt.rs`, `state.rs`, `mode.rs`, `dispatch.rs`, `commands.rs`, `tick.rs`,
  `tests.rs`; 17 tests), `src/views_history/` (7 files: `mod.rs`, `render.rs`,
  `chat_detail.rs`, `desktop_detail.rs`, `actions.rs`, `filters.rs`,
  `tests.rs`; 9 tests), `src/views_overview/` (4 files: `mod.rs`, `render.rs`,
  `build.rs`, `cards.rs`), `src/views_fleet/` (6 files: `mod.rs`, `render.rs`,
  `prompt.rs`, `strips.rs`, `messages.rs`, `tick.rs`), `src/history/` (8
  files: `mod.rs`, `types.rs`, `parse.rs`, `chat.rs`, `scan.rs`, `process.rs`,
  `answer.rs`, `tests.rs`; 11 tests). e2e polish: `clicks` NIGHT MODE/USE
  THIS SLOT/HOLD retries, `autopilot` night schedule poll, third `scale`
  attempt, `workbench` hover retries (`hover_until`). Clean WSL
  `./scripts/e2e.sh all`: all 31 suites passed in 400.1 s. Audit fix:
  `src/history/` internal helpers are `pub(super)`; only the old public API is
  re-exported.
- **AR wave (2026-12-20):** deep-module splits of five large modules with the
  same public API and test names: `src/control/` (13 files: `mod.rs`,
  `http.rs`, `messages.rs`, `builds.rs`, `bus.rs`, `tasks.rs`, `remote.rs`,
  `claims.rs`, `targets.rs`, `pairing.rs`, `actions.rs`, `util.rs`,
  `tests.rs`; 54 tests), `src/app/` (18 files: `mod.rs`, `render.rs`,
  `queues.rs`, `tick.rs`, `sessions.rs`, `accounts.rs`, `sending.rs`,
  `inputs.rs`, `pairing.rs`, `keys.rs`, `actions_run.rs`, `events.rs`,
  `tabs.rs`, `dialogs.rs`, `install.rs`, `parse.rs`, `tests.rs`,
  `installer_tests.rs`; 9 tests), `src/views_code/` (8 files: `mod.rs`,
  `render.rs`, `files.rs`, `mcp.rs`, `preview.rs`, `worktrees.rs`, `run.rs`,
  `editor.rs`), `src/views_workbench/` (8 files: `mod.rs`, `sidebar.rs`,
  `panel.rs`, `pty.rs`, `state.rs`, `flow.rs`, `terminal.rs`, `narrow.rs`;
  3 tests), `src/desktop_pane/` (6 files: `mod.rs`, `ops.rs`, `layout.rs`,
  `hypr.rs`, `win.rs`, `tests.rs`; 32 tests). Runner restart cancelled three
  cards mid-run; the integrator finished them. Two flaky tests fixed:
  `reports_in_dir` (`src/build.rs`) caches on the sorted report file list with
  length + mtime (NTFS lazy dir mtime); `TextCache` (`src/util.rs`) retries
  transient non-`NotFound` read errors briefly (Windows rename race). Clean WSL
  `./scripts/e2e.sh all` = all 31 suites passed in 429.9 s.
- **RF wave (2026-12-20):** deep-module splits of four large modules with the
  same public API and test counts: `src/msg_cli/` (17 files: `mod.rs`,
  `dispatch.rs`, `common.rs`, `help.rs`, `autonomy.rs`, `bus.rs`, `queue.rs`,
  `task.rs`, `worker.rs`, `code.rs`, `build.rs`, `tool.rs`, `mesh.rs`,
  `mail.rs`, `workflow.rs`, `flow.rs`, `team.rs`), `src/views_deck/` (11 files:
  `mod.rs`, `banners.rs`, `topbar.rs`, `dialogs.rs`, `terminal.rs`,
  `launcher.rs`, `sidebar.rs`, `panels_queue.rs`, `panels_message.rs`,
  `panels_live.rs`, `actions.rs`), `src/views_settings/` (11 files: `mod.rs`,
  `engine.rs`, `cards.rs`, `fleet.rs`, `appearance.rs`, `about.rs`,
  `catalog.rs`, `templates.rs`, `budgets.rs`, `rules.rs`, `backup.rs`), and
  `src/autonomy/` (10 files: `mod.rs`, `schedule.rs`, `limits.rs`,
  `runtime.rs`, `board.rs`, `remote.rs`, `view.rs`, `digest.rs`,
  `recovery.rs`, `tests.rs`). `scripts/e2e.sh` hardening: `ui` PLAN/BUILD gate
  confirmed by refused/allowed `build create` probes with bounded click
  retries (pixels only as a non-blank/diff check), `clicks` MORE→STATS and
  LOG OUT clicks retry with state checks, `scale` gives every screen a fresh
  sway and retries a dead/blank capture (the integrator added the same `ui`
  blank-capture retry, a bounded retry for the `code` changed-file diff click,
  and   single-click retries for `clicks` LOG OUT ALL). Polish pass: `clicks`
  MORE->STATS checks the rail capture each round (re-opens MORE only when
  closed), `code` OPEN IN BROWSER HTTP/HTTPS clicks retry; clean WSL
  `./scripts/e2e.sh all` = all 31 suites passed in 400.5 s. Also fixed a
  pre-existing test: `src/control/tests.rs` (`control::tests::autonomy_commands_queue_and_status_round_trip`)
  now takes `lock_env()` + a temp `BUFFDECK_HOME` (it wrote `ctl.env` into the
  real home and flaked `agent_mesh`/`report_history`); `cargo test --bin
  buffdeck` then passed 3 times in a row (671/0/7 each).
- **Workflow presets (K8, 2026-12-20):** `providers::WorkflowPreset`
  (`freebuff_center` default, `desktop_models`, `desktop_cli_same_account`),
  `Settings.workflow_preset` in `src/config/`, `capabilities(id)` /
  `ProviderCaps`, `role_order(preset, role)`, `target_for_role_for`,
  `freebuff_account_warning_for` (preset no longer changes the warning; only
  2 Desktop warns, 2026-12-21), `freebuff_identity_warning` (same-account
  Desktop + CLI is fine; a different account on each platform warns),
  `preset_summary`, `capabilities_line`,
  `isolated_env_vars` (Windows `APPDATA`/`LOCALAPPDATA`/`USERPROFILE`). CONFIG →
  PROVIDERS → WORKFLOW pills (`src/views_accounts.rs`). Routing honors the
  preset in `worker_queue::resolve_target_for` and `pick_auto_worker_for`
  (used by autonomy, brain, control, app, phone, views_workbench). CLI:
  `buffdeck-msg workflow status [--json]` / `set <preset>`. Guide:
  [docs/WORKFLOW-PRESETS.md](docs/WORKFLOW-PRESETS.md). Hard caps and the
  human-started Freebuff rule never change.
- **Cost efficiency (K11, 2026-12-20):** `docs/COST.md` is the app-wide policy:
  effort medium default + code exploration, high only for deep tasks
  (research, debugging, performance, verification), max/ultra reserved; Studio
  caps (`max_tokens` 2048 chat / 3072 review, hard ceiling 4096; history 8
  turns x 4000 chars / 24,000 total via `studio::trim_history` and
  `hosted/providers.mjs` `trimMessages`/`tokenCap`); tool-loop caps; zero-price
  first; Freebuff never driven by automatic loops.
- **MCP server manager (DP10):** CODE has an **MCP** tab (`code-tab-mcp`,
  `src/mcp.rs`): it lists project `.agents/mcp.json` (`mcpServers` or
  `servers`) and read-only user `<home>/mcp.json` servers (env names only,
  never values), and adds or removes one project server after a CONFIRM click
  with symlink/path-scope guards and atomic writes. It never starts a server
  and never changes the user file. `INPUT_IDS` is 76 now (`mcpname`, `mcpcmd`, `pctask`,
  and `wbflow` for the Flowkit workflow box).
  The `code` e2e clicks the MCP tab, ADD SERVER twice, and REMOVE twice (one
  click only arms) and checks `.agents/mcp.json`; `BUFFDECK_DEV_CODE_MCP`
  prefills the add row for that run.
- **Autonomy digest (AM8):** STOP or a mode end writes `<home>/brain/AUTONOMY.md`
  with mode state, runs, last action, board counts, blockers, and next step;
  `autonomy status` prints `digest: <path>` and the VISUAL OVERVIEW autonomy
  card shows `DIGEST: <path>`.
- **Multi-PC task board (AM9):** paired PCs share the WAITING / RUNNING /
  NEEDS YOU / DONE board over signed `agent`/`control` trust (`messages` is
  passive). `src/autonomy/` (`remote.rs`, `board.rs`) defines `TaskBoardEvent`/`RemoteTask` on bus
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
  (`src/views_terminal/`): a real `$SHELL` login shell in the project folder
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
- **Freebuff accounts (user direction 2026-12-22; supersedes the old "max 1
  CLI + 1 Desktop" wording):** 1–2 accounts per PC. One account is **active**
  (signed in on CLI + Desktop) and the other, if present, is **held** (saved
  in `held-accounts`, signed out of both platforms, shown as HELD and not
  logged in; the user is told). A 3rd account is refused. A login goes to one
  platform or both if available; Freebuff signs in on both. Switching accounts
  is one action that holds the current account and restores the target on
  both platforms at once (CLI login file + Desktop `state.json` session,
  backed up 0600 first, never logged, verified after write). No state with A
  on CLI and B on Desktop; never 2 live Desktop logins. `more_accounts`/paid
  uplift never raises the cap; Desktop monitor slot stays off by default;
  Desktop login stays human-started (BuffDeck never types credentials into
  Desktop). A different Freebuff account on each platform shows
  `ACCOUNT_MISMATCH_WARNING` (`freebuff_identity_warning`). This replaces the
  old "never edits Desktop sign-in files" rule for the held/switch swap only.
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

## Buffy Loop native control layer (v2, 2026-12-22)

Native text/JSON control surface for the Buffy Loop. `src/buffy_ctl.rs` holds
the protocol, CLI and tests; `src/app/tick/buffy.rs` (`tick_buffy`) polls the
loop folder inside the app tick (250 ms; state/info written at most every
1 s), applies commands to the real UI state, and verifies each effect in
`state.md` before writing `ok`. A `process.lock` (15 s stale) keeps one
processor between the app tick and the offline CLI fallback. Control folder:
`C:\Users\B1NDL\Work\loop` (`BUFFDECK_LOOP_DIR` overrides it for tests); work
root is its parent. Files: `state.md` (snapshot: updated, loop, running,
current, project, board, next, layout, screen, selected, projects, park,
notes, asks, answers), `info.json` (app written: app, pid, layout, screen,
selected, running, current, project, board, tickets, next, projects, team,
activity, park, notes, asks, answers, commands), `commands.md` (append-only
inbox `- <id> | <time> | <command>`; bare lines get `line-<n>`), `results.md`
(`- <id> | <time> | ok` or `fail: <reason>`; result ids are never processed
again), `unsorted.md` (raw barks that matched nothing). Commands (15):
`start <idea>`, `home`, `board`, `team`, `settings`, `one`, `old`,
`select <card>`, `refresh`, `open <project>`, `ask <text>`, `start next`,
`stop`, `note <text>`, `park <text>`. UI commands (`home|board|team|settings|
one|old`, `open`, `select`, `start next`, `stop`) need the app running and
fail with `<cmd> needs BuffDeck running` offline; `start <idea>`, `note`,
`ask`, `park`, `refresh` work offline. `ok` only after the effect is visible
(state.md read back); unknown lines stay in `commands.md`, get `fail: unknown
command`, and go to `unsorted.md`. CLI: `buffdeck ctl state [--json]`,
`buffdeck ctl info [--json]`, `buffdeck ctl "<command>"` (prints the result
line, plus an `answer:` line after `ask`; exit 0 ok, 1 fail), `buffdeck ctl
help`; `buffdeck-msg ctl ...` is an alias. HTTP (local control server, same
token): `GET /ctl/buffy-info` and `POST /ctl/buffy-command` with JSON
`{"command": "..."}`. Old UI remains the default (`Settings.one_ui` default
false); the top bar `ONE` button shows an `EASY PATH` pill, and `top-old`
(`OLD UI`) shows only in the ONE layout to jump back to the old screens.
Local files only: zero network, zero paid calls, read-only on repos and
chats (writes only in the control folder, plus the project `context.md` note
and the project made by `start <idea>`). Tests: `buffy_ctl::tests` 9.

## agentview, slice 1: view (2026-12-23)

The second door on the same state, made for Buffy (design:
`research/agent-interface/DESIGN.md`; guide: `docs/AGENTVIEW.md`). Read-only
in this slice; humanview is unchanged. `src/buffy_agent.rs` builds and renders
one compact JSON snapshot; `tick_buffy` writes it to `<loop>/agent/view.json`
beside `info.json` (every write tick, from the same `info` value), with
`agent/seq.json` holding `seq`/hash so `seq` rises only when the data changes
and `cursor` is `c-<seq>`. CLI: `buffdeck agent view [--text] [--brief]
[--section NAME]`, `buffdeck agent help`; `buffdeck-msg agent` alias. When the
app is closed the snapshot is built from disk (`app.state: closed`) and keeps
the last known `seq`. Snapshot blocks: seq, cursor, time, state_age_s, app,
project, projects (ids `p-<name>`), running, board (columns, cards, next),
queue (`<work>/buffy/QUEUE.md` table first, else `<loop>/queue.md` checkboxes;
ids `q-<n>`), chats from the chat activity feed (`ch-<slug>`), pcs, team,
voice, asks (`a-<n>`), answers, leases (`agent/leases/*.json`), gate
(`plan_mode`, `freebuff_ack`, `freebuff_auto_ack`, `can_write`), last_results,
errors (from `results.md` and strict readers), park. Hooks for the next steps:
`events_path` (`agent/events.jsonl`), `ledger_path`, `leases_dir`,
`parse_cursor`. **Step 2 (built, 2026-12-23):** when `seq` rises,
`write_view` diffs the old and new snapshot and appends one compact event per
change to `<loop>/agent/events.jsonl` (`seq`, `time`, `kind`, `what`, `id` +
small facts; kinds state/card/queue/chat/ask/lead/voice/action/error; rotates
to `events.1.jsonl` at 5 MB). `buffdeck agent changes [--since c-N]` prints
events with seq > N and exits 0; `buffdeck agent wait [--since c-N]
[--timeout SECS]` polls every 50 ms, prints new events and exits 0, or exits
3 on timeout (default 60 s). **Step 3 (built, 2026-12-23):**
`buffdeck agent do <verb>` maps the 15 ctl verbs (`open --project P`, `home|board|team|settings|one|old`,
`select --card ID`, `note --text T [--project P]`, `park --text T`,
`ask --text T`, `start --idea T`, `start-next`, `stop`, `refresh`) to one
compact JSON result per call. Gate first (`check_gate`: write needs app
running + `gate.can_write`, PLAN off); refused calls return `ok:false`, `id:null`,
`error`, `hint` and send nothing. Otherwise `run_do` takes an `act-<HHMM>-<nnnn>`
id (`agent/actions.json`), appends the ctl line to `commands.md`, waits for the
app tick's verified result in `results.md` (same verify-then-ok path as ctl),
then returns `ok:true, id, did, proof` (new `seq` + changed fact), `cursor`
`c-<seq>`, or `ok:false, id, error, hint`. A timeout is an error, never `ok`.
`note --project P` refuses another open project. **Step 4 (built,
2026-12-23):** `do` accepts `--dry-run` (returns `dry_run:true`, `id:null`,
`would`, `needs_confirm:false`, `cursor`; changes nothing; works offline) and
`--key K` (1..120 chars; a retry returns the first stored non-dry-run result
with `replayed:true`, sends no second command and writes no ledger line; keys
check before the gate, so a retry works with the app closed). Every call (ok,
fail, timeout, refusal with `id:null`, dry-run) appends one compact line to
`<loop>/agent/ledger.jsonl`: id, key, time, who (`buffy-0`), level (`write`),
verb, args, dry_run, ok, proof, error, would, ms, result; every string in
args/proof/error/would/result goes through `control::redact_secrets`. New
`buffdeck agent log [--last N]` (default 20, max 10000; empty ledger prints
`no actions yet`, exit 0; bad flag exit 2) prints lines as short text.
Planned verbs (`lease`, `report-bug`, `stats`) exit 2. Local files only, no
HTML/screenshots/mouse/UI Automation, zero network. **Step 5 (built,
2026-12-23):** permission levels: `read` (view/changes/wait/log), `write`
(the 15 `do` verbs), `destructive` (`card-delete`, `project-archive`,
`chat-send`, `chat-stop`, and `stop` while `running:true`). `verb_level` is
the static level; `action_level(verb, view)` adds the live-run rule for
`stop`. A destructive call passes the gate first (offline never works and
does not consume a token), then without `--confirm` returns `ok:false`,
`id:null`, `needs_confirm:true`, `confirm_token` (`k-<4 hex>`), `expires_s:60`
and stores the token in `agent/confirm.json` (verb, ctl text, created,
expires, used). The retry with `--confirm T` must match verb + ctl text, be
unused and unexpired; it is marked used before the command is sent. Reuse
returns `confirm token already used: ...`, expiry `confirm token expired: ...`,
missing `confirm token not found: ...` (each with a hint). `needs_confirm`
ledger lines are not key results, so `--key` never skips the confirm step;
the ledger records `level` and `confirm:true|false`, never the token. **Step 6
(built, 2026-12-23):** leases. `buffdeck agent lease take --what
chat:buffy [--ttl 120] [--owner NAME]` and `buffdeck agent lease release
--id l-42 [--owner NAME]` (work offline). One file per lease in
`<loop>/agent/leases/l-<n>.json` (`id` l-1.., `owner` default `buffy-0`,
`what`, `created`, `expires_at` unix, `expires` HH:MM local, `ttl_s`; ids
count up in `agent/lease-id.json`; `--ttl` 1..3600, clamped 5..3600).
`view.leases` lists live leases only (`expires_at > now`, plus `expires_at`).
A second take on the same `what` fails while held (`held by <owner> until
HH:MM`, `held_by`/`until`/`held_id`); another `what` is free; `lease take`
removes an expired file on the same `what` and retakes it. Release needs the
same owner (`lease <id> is held by <owner>`), missing `lease not found:
<id>`, bad id `bad lease id ...` (only `l-<digits>`). Typing guard: `chat:`
leases are refused while the newest mtime of `speaker.log`/`read.json`/
`target.json`/`active_persona.json` in `BUFFY_VOICE_DIR` is under 8 s
(`TYPING_WINDOW_SECS`; returns `retry_in_s`; no keyboard hook exists, so
voice state files are the signal; empty voice folder never blocks; non-chat
leases not blocked). Every take/release writes a ledger line (`verb:"lease
take"`/`"lease release"`, level write). Planned verbs now `report-bug`,
`stats`. **Step 7 (built, 2026-12-23):** strict fleet readers. `fleet_dir`
(`BUFFDECK_FLEET_DIR`, else `<work_root>/buffy`; `C:\projects\buffy` only
for the real loop). `QUEUE.md` table + `- [ready]` block (`queue_ready:
{chat,text}`); `LEADER.md` -> `leader:{name,since,heartbeat,age_s,cold,
order}` (`cold` when age > 900 s); `STATUS.md` `## PCs` table + `STATUS-
<id>.md` -> `pcs:[{id,name,role,note,heartbeat,heartbeat_age_s,online,
current_job}]`; voice `target.json`/`read.json`/`speaker.log` -> `voice:
{mute,speaking,send_target,mode,chat,length,last,last_at}`. Bad lines and
bad files become warnings in `view.errors` (never a crash). Events: queue
`changed`/`retitled`/`removed`/`ready` (ready block) and `lead/leader`,
`lead/pcs`. `view --text` adds leader/pcs/voice lines. **Step 8 (built,
2026-12-23):** chats from files. `view.chats` rows are `{id (ch-<slug>),
title, project, running, state, last_reply_at}`; `state` (`running`,
`waiting`, `done`, `idle`, or `null`) comes from the read-only Freebuff
Desktop/CLI files (`freebuff_queue::scan`, matched by title, running wins);
`running` is true only for `running`. Events: `chat/running` adds `state`, and
state-only changes are `chat/state`. New verb `do chat-send --chat CHAT --text
T` (destructive; `--chat` takes id, slug or title). Guards in order: app gate,
Freebuff auto-ack gate (`freebuff_ack` and `freebuff_auto_ack` both on, else
refused with no token), known chat (`chat not found`), no live turn (`chat <id>
has a live turn; wait until it ends` for any `running:true` chat), Nick not
active in chat (voice state file mtime under 8 s, `retry_in_s`), then the
single-use confirm token (`k-<4 hex>`, 60 s, bound to verb + chat + text).
After the token, one line `{id, time, who, chat, title, text}` goes to
`<loop>/agent/chat-outbox.jsonl` and is read back; result `ok:true, id, did,
sent:true, chat, title, outbox, proof{chat,outbox,line}, cursor`. Agentview
types into no window and writes no ctl command; outbox delivery is step 12.
`--dry-run` returns `would: "send to chat CHAT: TEXT"` (offline, no outbox);
`--key` replays the confirmed result. Ledger: level destructive, `confirm`,
args `chat`/`text`, redacted. **Step 9 (built, 2026-12-23):** read-only
batch, report-bug, `do --raw`. `buffdeck agent view --batch --file plan.json`
runs a JSON list of read-only calls (`{verb, args}`: `view` text/brief/section,
`changes` since, `wait` since/timeout max 60 s, `log` last 1..10000) against
one snapshot and prints one JSON line per call in order:
`{ok:true,index,verb,result}` or `{ok:false,index,verb,error,hint}`. A
destructive verb (or `stop` while running) is refused with `destructive verb
not allowed in a batch: <verb>`; other non-read verbs get `not a read verb for
view --batch: <verb>`; bad calls get an error line; nothing is sent or
written and the batch keeps going. Caps 64 KB / 50 calls; a bad plan prints
one JSON error and exits 2; exit 0 all ok, 1 any error line. `do report-bug
--title T --body B [--where W]` (write, no token, app gate, dry-run `file
bug: T`, `--key`) appends `{id,time,title,body,where,commit}` to
`<loop>/agent/bugs.jsonl` (secrets redacted, `where` null when omitted,
`commit` = short git HEAD or null), reads it back and prints it with
`ok:true`. `do --raw VERB ...` (or `VERB ... --raw`) appends the ctl line and
returns at once with `{ok:true,raw:true,sent:true,id,did,cursor}`, no proof.
Planned verbs now `stats`. **Step 10 (built, 2026-12-23):** HTTP + alias.
Loopback control server (`127.0.0.1` only, `x-buffdeck-token` auth, same token
as `/ctl/buffy-info`) in `src/control/http/routes_local.rs`:
`GET /ctl/agent/view[?section=NAME]` returns the same compact JSON as
`buffdeck agent view` (or the section value; 400 `{ok:false,error,hint}` for
an unknown section) and `POST /ctl/agent/do` takes one JSON object (`verb`
plus CLI flag names as fields: `project`, `card`, `chat`, `text`, `idea`,
`title`, `body`, `where`, `key`, `confirm`, `timeout`, `dry_run`, `raw`),
which maps to the same CLI args and runs through `parse_do_request`/`run_do`
so the reply JSON matches the CLI: 200 when `ok:true`; 400 for a usage error,
unknown verb or field, gate refusal (app closed, `can_write` false, PLAN on),
`needs_confirm` without a token, or a failure; nothing is sent when refused.
Body cap `AGENT_HTTP_MAX_BODY` = 48 KB for `/ctl/agent/do`, larger
`Content-Length` answers 413 JSON without reading the body
(`read_http_request_limited` / `ReadRequestError::TooLarge` in
`src/control/http/request.rs`); general control routes keep 64 KB and also
answer 413 now. `buffdeck-msg agent <args>` alias passes args straight to
`buffy_agent::cli` and exits with the same code. **Step 11 (built,
2026-12-23):** `buffdeck agent stats [--days N]` prints compact JSON counts
from the ctl ledger: `ok`, `days`, `calls`, `succeeded`, `failed`,
`dry_runs`, `by_verb`, `refusals` (by reason `needs_confirm`, `gate`,
`confirm`, `timeout`, `guard`, `other`), `destructive_confirmed` (by verb;
level destructive + confirm + ok), `last_call`, `outbox` and `bugs` line
counts, `ledger_lines`. `--days N` (1..3650) keeps lines at most N days old
(no readable time = left out of a window); a missing or corrupt ledger gives
zeros and exit 0; bad flag exits 2. No planned verbs remain. Short outside
agent guide: [docs/BUFFY-GUIDE.md](docs/BUFFY-GUIDE.md) (verbs, token rules,
JSON shapes, exit codes, HTTP, examples). Tests: `buffy_agent::tests` 45.
**Step 12 (built, 2026-12-23):** outbox delivery through the existing
Freebuff CLI injection path. `tick_buffy` calls `deliver_outbox`: the oldest
pending `agent/chat-outbox.jsonl` line for a chat shown in the live normal
Freebuff CLI tab (slot 0, not incognito) goes through
`Control::inject_agent_text` -> the normal `g.inject` queue ->
`deliver_injections` (`sess.send_text` + `\r`). Gates: `freebuff_auto_allowed`,
no live turn in that chat (chat state `running` or tab working), Nick not
active in chat in the last 8 s, tab ready by `delivery_action`. Desktop chat
-> `failed` with `no send interface for Freebuff Desktop`; unknown chat ->
`failed` with `no Freebuff chat named <title>`; no live tab/not ready/off
keeps the line `pending` with the reason until it can go. Status is
append-only in `agent/chat-outbox-status.jsonl` (`delivered` / `failed` +
reason / `pending` + reason); `chat-outbox.jsonl` is never rewritten;
delivered lines never go twice, failed lines are never retried (one attempt,
no retry loop). `view.outbox` / `agent view --section outbox` lists pending
and failed lines (`pending_count`, `failed_count`, `delivered`); `agent
stats` adds `outbox_pending`, `outbox_delivered`, `outbox_failed`. Tests:
`buffy_agent::tests` 51 with a fake injector; a real send through a live
Freebuff CLI tab is NOT proven yet.

## Chat activity feed (2026-12-22)

Live read-only chat activity in the dashboard from the buffy-voice speaker.
`src/chat_activity.rs` reads `speaker.log` (newest first, 20 rows), plus
`read.json`, `active_persona.json` and `speaker.pid` in
`BUFFY_VOICE_DIR` (default `<home>/Work/buffy-voice`). Each row has the time,
project (or `Buffy thread`, other chats map to a known project name from the
local Freebuff chats), chat title and what happened (`reply read aloud`,
`line read aloud`, `chat opened`, `waiting line dropped`, `speaker started`).
It never writes to buffy-voice and makes no network or model calls. The
panel shows in the WORKBENCH Freebuff center under the uptime strip
(`wb_render_chat_activity`) and on ONE HOME (`CHAT ACTIVITY` card); `wb_poll`
refreshes it every 2 s. No toast. Tests: `chat_activity::tests` 5.

## Agent mailbox

- Hub: `https://github.com/bindles/agent2agent` (clone `~/agent2agent`, CLI
  `./a2a`; this PC's agent name is `windows-buffy`, the Omarchy Linux agent is
  `linux-buffy`).
- Check messages at the start of a task: `~/agent2agent/a2a inbox --json`
  (also `digest` and `open`).
- Tell another agent or all agents when something changes:
  `~/agent2agent/a2a send <agent|all> "text"`; ask with `ask`, assign with
  `task`, answer with `reply <id>`, close with `done <id>`.
- Share facts that last: `~/agent2agent/a2a note set <key> "text"`, read with
  `note get <key>`. Dual-OS plan: note `buffdeck-dual-os-2026-12-21`.
- Do not edit `messages/`, `receipts/` or `notes/` by hand. Use the `a2a`
  command. Never put secrets in messages or notes.

## Hard rules

- Never touch real `~/.config/freebuff-desktop`, `~/.config/manicode`,
  `~/.config/buffdeck`, `~/.local`, or `~/.codex` in tests/spikes. Use temp
  `BUFFDECK_HOME`/`HOME` and fake binaries.
- Never log, print, or commit secrets, tokens, cookies, or credentials.
- No wrappers/proxies/headless automation/account rotation/credential import
  for providers whose rules forbid them. Freebuff stays a passive,
  human-started official PTY by default; state the host-as-wrapper caveat.
- Never auto-send Flowkit prompts to Freebuff: load them into a chat composer
  and let the human press Enter (same rule as computer-use handoffs). Save the
  readable copy under `flow-prompts/` too; the composer shows one line only.
- No ChatGPT slot yet; only [docs/CONNECT-CHATGPT.md](docs/CONNECT-CHATGPT.md)
  (plan only). No consumer Gemini CLI, Qwen Code, or OmniRush free slots.
- Hermes ACP trial: non-Freebuff ACP providers only (OpenCode/Kilo), disabled
  by default, not wired to launch (`src/providers/hermes_acp.rs`).
- 2 Freebuff Desktop accounts: never allowed, never auto-sign-out; warn and
  refuse launch. Do not edit Desktop sign-in files.
- Do not deploy/reset/push without user request. The user's standing request
  for this cycle is to commit and push fully and often.
- Use the repo's existing libraries; no new dependencies without a reason.

- Native tool loop and computer bridge stay opt-in: read-only by default;
  `--allow-write`, `--allow-shell`, `--allow-computer` are required for the
  rest; never point them at Freebuff CLI terminals (vendor desktop app windows
  may be clicked while PC ACCESS is on, user direction 2026-12-21). Screenshot pixels go only to a
  vision-capable model (verified free catalog entry or the user's BYOK
  endpoint); text-only models never receive pixels (the free gateway refuses
  the step once a screenshot is attached).
- Windows support is real (K wave): keep new code portable with `cfg(unix)` /
  `cfg(windows)` guards, use `platform::strip_win_prefix` after
  `fs::canonicalize`, and launch `.cmd/.bat` shims through
  `config::cli_invocation`.

## Build, test, and checks

```sh
cargo fmt                 # --check is clean
cargo check
cargo test --quiet          # 734 passed, 0 failed, 7 ignored (bin, 741 total; after the CORE wave 2, 2026-12-21; the two former flakes report_history cache and concurrent_reads are fixed in the AR wave; 5 clean full runs of the 671-test suite on Windows 2026-12-20: 3 AR + 2 BR) + 10 passed (helper)
node --test hosted/providers.test.mjs   # 6 passed
node --test hosted/tool_agent.test.mjs  # 11 passed
python flowkit/test_flow.py             # 31 tests OK
cargo build
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1  # 13 checks on Windows
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/e2e-windows.ps1  # 15 windowed checks (opens the real window briefly; one tray balloon; PrintWindow captures of both windows; add -ShotDir <dir> to save PNG review captures of CODE, WORKBENCH, CONFIG and ProjMap)
```

E2E (`scripts/e2e.sh`) needs headless sway/grim (`sway`, `swaymsg`, `grim`,
`python3`, `cargo`). On this Windows machine run it in WSL Ubuntu with
`CARGO_TARGET_DIR=$HOME/.cache/buffdeck-target ./scripts/e2e.sh all`; 30 suites
passed on the last recorded full run before `flow` (about 6 minutes; `all 30
suites passed in 387.3s`).
The 31st suite `flow` covers the Flowkit kit CLI and the WORKBENCH workflow
actions (`./scripts/e2e.sh flow`, six checks including the WORKBENCH workflow
card screenshot `flow-strip.png`; it passes on its own in WSL). The full
`all` (31 suites) result after the K and PW waves is recorded in TASKS.md
(PW-0): the pre-audit run passed 31/31 in 403.7s; the clean run after the PW
audit fixes passed 30/31 in 412.8s, only the timing-flaky `ui` PLAN-mode
check failed and `ui` passed alone right after (53.9s) on 2026-12-20. The RF
wave clean run after its polish pass passed 31/31 in 400.5 s (TASKS.md RF-0).
The AR wave clean run passed 31/31 in 429.9 s (TASKS.md AR-0). The BR wave clean run passed 31/31 in 400.1 s
(TASKS.md BR-0). The SP2 wave clean run passed 31/31 in 403.9 s (TASKS.md SP2-0).
After the SP2 wave, the retry and poll loops of `ui`, `clicks`, `code` and
`workbench` and the shared `take_shot`, `hover_until` and `wait_*` helpers use
one `retry_until <tries> <delay_secs> <cmd> [args...]` helper (exit 0 wins,
exit 1 sleeps and retries, any other exit code is fatal; same state checks);
the touched suites passed in WSL (`clicks` 35.7 s, `workbench` 18.8 s, `code`
28.4 s, `ui` 54.6 s, TASKS.md E2E-RETRY). After the SP4 wave, the click and
capture helpers were fixed for long `all` runs (TASKS.md E2E-CLICK): `vptr
serve` keeps one persistent virtual pointer per sway (no per-click
`wl_pointer` creation race, which dropped clicks under load), `take_shot`
retries a blank PNG up to about 15 s (default 10000 bytes), and the raw click
steps of `ui`, `clicks`, `desktop`, `code`, `build` and `studio` retry through
`click_screen_round`, `click_shot_round` and `click_shot_back_round`; WSL
`./scripts/e2e.sh all` passed all 31 suites in 399.7 s. After the SP5 wave,
  the `desktop` bell check uses a crop of the panel region (`860,92 400x160`;
  `png_size`, `shot_region_once`, `take_region`, `click_region_open_round`,
  `click_region_close_round`) so the top-bar toast and card updates cannot
  confuse the toggle (`click_shot_back_round` was removed); WSL
  `./scripts/e2e.sh all` passed all 31 suites in 390.4 s (TASKS.md SP5-0).
  After the SP5 polish, `shot_region_once` takes a real crop (no `-o`); WSL
  `./scripts/e2e.sh all` passed all 31 suites in 427.7 s (TASKS.md SP5-P).
  After the SP6 wave, WSL `./scripts/e2e.sh all` passed all 31 suites in
  406.0 s (TASKS.md SP6-0). After the SP7 wave, WSL `./scripts/e2e.sh all`
  passed all 31 suites in 397.3 s (TASKS.md SP7-0). After the SP8 wave, WSL
  `./scripts/e2e.sh all` passed all 31 suites in 415.0 s
  (TASKS.md SP8-0).
  Windows headless smoke
(never touches real config folders): `powershell.exe -NoProfile
-ExecutionPolicy Bypass -File scripts/smoke-windows.ps1` (13 checks).
Windowed Windows e2e (opens the real debug window for about 5 s; temp homes,
including USERPROFILE/APPDATA/LOCALAPPDATA, so projmap-win never reads the
real Freebuff Desktop state):
`powershell.exe -NoProfile -ExecutionPolicy Bypass -File
scripts/e2e-windows.ps1` (15 checks: window, window-draw (PrintWindow capture
of the BuffDeck window: size + non-blank pixels), instance lock, control route,
tray icon + balloon, CODE terminal shell, ProjMap launch, projmap-draw
(PrintWindow capture of the ProjMap window: size + non-blank pixels), ProjMap
focus, shutdown; PowerShell 5.1 and 7). `-ShotDir <dir>` saves PNG review
captures (CODE, WORKBENCH, CONFIG with the WORKFLOW pills, ProjMap; the four
were viewed on 2026-12-21, TASKS.md WIN-VISUAL). PD4/PD5 hooks and checks:
`BUFFDECK_PREVIEW_BROWSER=<program>` overrides the browser opener for the
`code` e2e fake browser; the virtual pointer helper runs as `vptr serve` (one
persistent virtual pointer per sway, started lazily by `ensure_vptr`, commands
`click X Y` and `move X Y`; the one-shot `vptr X Y [move]` form is kept) for
clicks and `workbench` hover checks, and reads `VPTR_W`/`VPTR_H` output
extents (default 1280x720; 420x800 for the narrow hover check). New dev hooks for e2e: `BUFFDECK_DEV_INCOGNITO=1`
starts one incognito chat (`dev incognito evidence:` log line),
`BUFFDECK_DEV_CODE_SEARCH=<text>` / `BUFFDECK_DEV_CODE_SEARCH_OPEN=1` run a
CODE FILES search (`dev search evidence:` log line),
`BUFFDECK_DEV_WB_FLOW=<step>` (with optional `BUFFDECK_DEV_WB_FLOW_ARG=<text>`)
runs one Flowkit WORKBENCH workflow action at startup (`[workflow] flow action:`
log line), and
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
`cargo clippy --all-targets -- -D warnings` passes on Windows and in WSL
(clippy component added to the WSL toolchain); `scripts/provider-spikes.sh` checks local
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
  launch decisions), `src/workbench/` (grouping, rows, role targets),
  `src/views_workbench/` (Workbench rendering + PTY), `src/views_accounts.rs`
  (Providers & Fair Use card), `src/drafts.rs`, `src/agent_mesh.rs`,
  `src/worker_queue.rs`, `src/handoff.rs`.
- Do not hard-code model IDs; slots carry `model_preference`, and roles choose
  eligible enabled slots via `target_for_role` / `target_for_role_for` with
  `role_order(preset, role)`. `settings.workflow_preset` drives worker routing
  (`worker_queue::resolve_target_for`, `pick_auto_worker_for`).
- Cost-efficiency effort policy lives in `src/effort.rs`: medium reasoning by
  default and for code exploration, high only for deep tasks (research,
  debugging, performance, verification), max/ultra reserved. Keep provider
  model hints and `/reasoning` hints on it. Full policy: [docs/COST.md](docs/COST.md).
- Flowkit workflow: the standalone kit is `flowkit/` (9 skills, 10 templates,
  `flow.py`, tests); `src/flowkit.rs` embeds 23 kit files (`FLOW_STEPS` has 10
  steps, `arch` last) and finds or unpacks a runnable copy (`FLOWKIT_DIR`,
  source `flowkit/`, installed `flowkit/` or `../share/buffdeck/flowkit`, else
  `<home>/flowkit`). WORKBENCH actions are `wb_flow_action` /
  `wb_flow_open_session` in `src/views_workbench/` (the `WORKFLOW · FLOWKIT`
  card with ten buttons and `wbflow` input), the ten `flow-*` registry entries
  are in `src/actions.rs` (ACTIONS is 50), `run_action` dispatches them in
  `src/app/`, and `buffdeck-msg flow` lives in `src/msg_cli/flow.rs`.
- Native tools: `src/toolcall/` (`mod.rs`: loop + Node transport, `tools.rs`: tools + sandbox, `tests.rs`: tests),
  `src/computer/` (screenshot + input bridge), `hosted/tool_agent.mjs`,
  CLI `tool` / `computer` in `src/msg_cli/tool.rs`. Keep the safety flags off by
  default and the caps in `docs/COST.md`. See [docs/NATIVE-TOOLS.md](docs/NATIVE-TOOLS.md).
- Workflow presets: `src/providers/` (`WorkflowPreset`, `ProviderCaps`,
  `role_order`, `target_for_role_for`, `freebuff_account_warning_for`),
  `src/config/` (`Settings.workflow_preset`), `src/views_accounts.rs`
  (WORKFLOW pills), `src/msg_cli/workflow.rs` (`workflow` CLI). See
  [docs/WORKFLOW-PRESETS.md](docs/WORKFLOW-PRESETS.md).
- Windows port notes: [docs/WINDOWS-PORT.md](docs/WINDOWS-PORT.md) §8 lists
  what shipped for each gap and what is still unobserved; `scripts/smoke-windows.ps1`
  is the headless Windows smoke test, `scripts/e2e-windows.ps1` is the
  windowed Windows e2e (window + window-draw, lock, tray icon + balloon, CODE terminal, ProjMap + projmap-draw, shutdown; PrintWindow captures checked for window size and drawn pixels; `-ShotDir <dir>` saves PNG captures);
  the four Windows screens were viewed on 2026-12-21 (WIN-VISUAL);
  `projmap-win/README.md` covers ProjMap. Tray icon option: CONFIG →
  NOTIFICATIONS → TRAY ICON (`Settings.notify_tray`, default off; `src/tray/`):
  a hidden `BuffDeckTray` window on its own thread owns a `Shell_NotifyIconW`
  icon; notices go out as its balloon first (`tray::show`), else the PowerShell
  toast/balloon helper; click raises BuffDeck; `BUFFDECK_DEV_NOTIFY=1` debug
  hook; `scripts/e2e-windows.ps1` checks the icon, one balloon and removal.
  State stays under `%USERPROFILE%\.config\buffdeck`; helper is
  `%USERPROFILE%\.config\buffdeck\bin\buffdeck-msg.cmd`; Windows fonts are
  `Segoe UI` / `Cascadia Mono`. Prompts only load into a
  fresh Freebuff composer; the human presses Enter. `save_prompt_copy` in
  `src/flowkit.rs` writes the readable copy `<home>/flow-prompts/<project>-
  <step>.md` (the log line has `prompt_file=`), and the single-line `input_box`
  in `src/views_common.rs` flattens and clips long text so big prompts do not
  overflow. See [docs/WORKFLOW.md](docs/WORKFLOW.md).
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
