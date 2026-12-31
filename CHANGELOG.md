# Changelog

All notable changes to BuffDeck are listed in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
release tags use semantic versioning (`vX.Y.Z`).

## [Unreleased]

### Fixed
- **Agent view closeout: `ctl agents start` capture and live door busy tick (P11 AGENT-VIEW-CHECK, 2026-12-29):** kept P4 AGENT-VIEW-1 and P9 POLISH-2 as built and verified the whole door on the release exe with the real loop folder (456 agents, 24 chart buckets). Fixed two real gaps. `side_agents::start` now calls `platform::detach_std_handles()` before it spawns the hidden `__side-run` runner: on Windows it clears `HANDLE_FLAG_INHERIT` on the CLI's own stdin/stdout/stderr, so a caller that captures output (`$(...)`, agent tools) gets the answer at once (407 ms) instead of blocking until the side agent ends. The live door (`POST /ctl/buffy-command` and the CLI `submit_checked`) now waits up to 3 s for the app's answer instead of 0.9 s, so a tick source scan that holds the UI thread for a second or two no longer turns an applied command into a false `BuffDeck did not answer in 900 ms` failure. New test `platform::tests::detach_std_handles_clears_inherit_on_std_handles`. `docs/ONE-SPEC.md` §18 now says `ctl state --full` carries `agents:`/`unknown_sources:`, `ctl state --json` carries `agent_view`, and the short `ctl state` prints its eight lines with BuffDeck closed; `docs/AGENT-DRIVE.md` no longer claims a fixed 250 ms tick or a hard 900 ms door wait.
- **Phone page blocked message and firewall rule (2026-12-28):** when the LAN
  phone port (default TCP 8792) answers nothing, the app logs and prints a
  clear line that names the blocked port, the LAN address and the exact
  Administrator PowerShell `netsh advfirewall firewall add rule` command to
  allow inbound TCP 8792 on Private for LocalSubnet for the current exe.
  `docs/IPHONE.md` now has the exact rule for the ASUS release exe
  (`...\system\fleet\target\release\buffdeck.exe`), the check command and
  the delete/re-add steps when the exe moves. `phone_web::tests` covers the
  message text and the bound/closed port probe.
- **`buffy ctl state` works closed and always answers fast (2026-12-28):**
  `buffy ctl state` now prints the documented eight-line block (`app`,
  `updated`, `view`, `project`, `selected`, `running_now`, `needs_you`,
  `next`) with `app: closed` when BuffDeck is not running, instead of
  returning the not-running line with exit 1. `ctl_state` only reads
  `state.md` + `info.json` and never waits on the app; the live `state`
  command returns the same block. `ctl help` now says `state` works closed
  and lists the same eight lines. New test covers the closed path, the eight
  keys and the sub-second answer.
- **Agent proof waits on the slow PC and tests stay isolated (2026-12-28):**
  `buffy_agent::run_do_with_voice` now waits for the new view with the time
  left in the caller's timeout, not a fixed 1 s window, so a slow tick scan
  no longer drops `proof.project` or `proof.running`. The simulated app-tick
  tests in `buffy_agent::tests` use `write_view_with_chats(..., &[])` and
  no longer scan the real Freebuff Desktop; the full suite passes with 8
  ignored.
- **Notice toast verification on the release exe (2026-12-28):**
  `scripts/verify-notices.ps1` runs the release `buffdeck.exe` on isolated
  temp homes with `BUFFDECK_START_HIDDEN=1` and checks `toast-hidden-at-boot`,
  `notice-seen-once` (FNV-64 hash in `notices.seen`), `toast-visible-or-held`
  (visible + one `toast:` log when the desktop accepts alerts; hidden by
  design while a fullscreen app makes QUNS busy), `notice-shows-once` and
  `notice-no-replay-after-restart`. `docs/FLEET-CORE.md` has the command and
  check names. Ran on the 2026-12-28 release exe: 5 passed, 0 failed.
- **Polish card: WORKERS installed labels, AGENTS order, NEEDS YOU footer (2026-12-26):**
  the workers snapshot splits a PATH value on `;` and drops quotes
  (`workers::path_dirs_from`), so a quoted run of folders no longer hides
  installed CLIs: `WORKERS` shows `Kilo` and `OpenCode` as installed when
  `kilo.exe` / the pnpm shim exist. The AGENTS screen keeps working rows first
  inside each PC group (stuck next, done last), so a side agent that is up is
  at the top of its group. The NEEDS YOU footer shows key help only while
  items wait and one calm hint when empty. Tests cover each fix.
- **Windows a2a lookup picks a real binary (E2 A2A-WIN-1, 2026-12-23):**
  `src/a2a/hub.rs` and `src/a2a/cli.rs` now try `a2a.exe`, `a2a.cmd` and
  `a2a.bat` in each `PATH` folder before an extensionless file. On Windows an
  extensionless `a2a` must start with `MZ`; a `#!` shell script is skipped
  with a clear error that names the path and says it cannot run on Windows.
  Temp-folder tests cover `.exe` beating an earlier script, skipping a script
  for a `.cmd` launcher, the script-only error and the `MZ` check.

### Added
- **Folder step prompts (BRAIN-2, 2026-12-27):** new `src/one/prompts.rs`
  reads step prompts from the project's `.agents/sequence/<step>.md` files
  (Guide reads `AGENTS.md`, QuickFix uses `quickfix.md`, Done has no prompt)
  and returns a short kickoff line with only the map path, the step file and
  the ticket. It writes grill answers, the spec destination and acceptance
  criteria into `docs/specs/NNN-*.md` (keeping other sections and linking the
  spec on the ticket) and cuts the spec into ticket files in
  `docs/tickets/` in the TICKETS stage. Missing files and empty input give
  plain errors. 11 temp-folder tests in `one::prompts`.
- **Agent drive: `buffy ctl <command>` on the ASUS (2026-12-27):** new
  `buffy` wrapper (installed by BuffDeck beside `buffdeck-msg`, also in
  `scripts/install.sh`) gives Buffy one typed door: `buffy ctl state` prints
  a short block (app, updated, view, project, selected, running_now,
  needs_you, next), `buffy ctl home|board|team|select <card>` drives the
  running app through the live loopback door and prints `ok: <what changed>`
  or `ok: already ... (nothing changed)`. `buffy ctl state --full` and
  `state --json` keep the full outputs. UI commands (home, board, team,
  settings, one, old, select, answer) print `BuffDeck is not running.
  Nothing changed.` and write nothing when the app is closed. New
  `docs/AGENT-DRIVE.md` lists the commands, exact output format and the
  bridge (127.0.0.1 HTTP + token, event-driven live door on the app UI
  thread, no window, no focus; `state.md` rewritten every app tick). Tests:
  `buffy_ctl::tests` +3 (short state block running/closed, closed-app UI
  guard writes nothing, command mapping), `control::helper::cmd_wrapper_tests`
  +1 (buffy wrappers).
- **Freebuff accounts → projects by PC (2026-12-27):** New FLEET card
  `FREEBUFF ACCOUNTS · PROJECTS BY PC` reads the `accountId` on each project
  in Freebuff Desktop's `state.json` on this PC (read-only), merges the same
  `account_id`/`account_label` carried by BuffDeck's workspace index from
  paired PCs, and lists each Freebuff account with its project names, folder
  paths and PC. Project names now use the Freebuff Desktop display name when
  the folder is named by an ID. Account names come from local logins when
  known; other IDs show a short ID. `buffdeck-msg accounts` prints the same
  read-only view. 3 `account_projects` tests and 1 desktop scan test.
- **Side agents: start and stop from the one door (2026-12-26, polish card):**
  new `src/side_agents.rs` adds `buffdeck-msg ctl agents start <lane> <job-file>`
  and `buffdeck-msg ctl agents stop <name>`. `start` runs one hidden CLI side
  agent for a job file on a worker lane (the startable lane on this PC is the
  free `kilo` lane: `kilo run --model kilo/kilo-auto/free <prompt>`, no
  `--auto`, one run per lane at a time) through the same exe in runner mode
  (`buffdeck __side-run <spec>`), logs stdout and stderr to
  `<loop>/side-agents/<name>.log` and records the exit code and state in
  `<loop>/side-agents.json`; `stop` kills the runner and its CLI child and
  removes the run. Each run is one `agents.json` row (`kilo-1`, kind `cli`,
  `working` while up, `done`/`failed` with `exit <code>` after, `process gone`
  when the runner vanished); the fixed CLI row steps aside while its runs are
  listed so the counts line and `done today` chart count each run once. Busy
  lane, freecode lane (`j-22`, the freecode terminal is paused), PC lane,
  Freebuff chat, unknown lane, missing or empty job file, missing folder and
  an uninstalled CLI all fail loud with a plain reason and start nothing. Both
  commands answer in about 0.04-0.16 s. `ctl help`, `src/msg_cli/help.rs` and
  `docs/AGENT-DRIVE.md` list the commands and the real-app round trip;
  `docs/ONE-SPEC.md` §19 records the design. 7 side-agent tests plus one agent
  view test; day and night captures of every ONE screen are in
  `docs/screens/2026-12-26/`.
- **Agent view drive surface (P4 AGENT-VIEW-1, 2026-12-25):** new
  `src/agent_view.rs` writes `agents.json` in the control folder every tick
  (`at`, `counts`, `agents` rows of name/kind/pc/state/since/detail, a 24-hour
  `chart` and `unknown_sources`) from real sources only: Freebuff chats,
  freecode lanes, local CLIs from `<flock home>/services/state.md` plus the
  active process list, and the flock shared home (workers, twins, ledger,
  answers, notices, pcs, leader). A missing source reads `unknown` and is
  named in `unknown_sources`, never zero. The P3 lane-stats state file moved
  from `agents.json` to `agent_stats.json`. New `AGENTS` ONE screen (7th rail
  entry): plain counts line, unknown sources, `BLOCKED OR FAILED` list, small
  finished-today chart, rows grouped by PC in desk order (ASUS, AW, Legion),
  click a row for its detail (state file, last line, job or file it runs).
  ctl adds `agents list`, `agents json` and `agents refresh` (waits for the
  new tick, says before -> after, a re-run changes nothing); `ctl state` and
  `state --json` carry the agent counts, unknown sources and `agent_view`;
  `ctl help` lists every command on one line with example and answer; the
  drive guide is `docs/AGENT-DRIVE.md`. Final layout and hierarchy, new chart
  shape and board or rail redesign are saved for Astra.
- **Start my tools on launch (E4 LOCAL-TOOLS-1, 2026-12-23):** Replaced the E3
  ssh bring-up with local tool start. New offline-tested `src/tools.rs` reads
  per-PC `tools` lists from `<buffdeck_home>/pcs.json` and starts the current
  PC's tools once inside the existing startup path when the new off-by-default
  CONFIG setting **START MY TOOLS ON LAUNCH** is on. No ssh, no remote run, no
  watcher, timer or background thread. Each line is a path or command line;
  missing tools are skipped and get one line in the app log only. Starter
  `pcs.json` in `docs/LAUNCH-TOOLS.md` lists Freebuff Desktop and freecode for
  ASUS, lan-mouse, Helium with freecode.sh and Freebuff Desktop for aurora13,
  and Freebuff Desktop for the legion. Removed the E3 ssh bring-up code and
  `scripts/bringup` scripts. Fleet wake stays as E1. 9 tools tests.
- **Bring-up after wake (E3 BRINGUP-1, 2026-12-23):** Fleet wake now has an
  optional bring-up step. After the magic packet, BuffDeck polls the target
  (ping, then TCP 22 ssh) with a 180 s timeout and a plain progress line, then
  runs the PC's bring-up command over ssh with the existing keys. Each step
  shows one plain line. New `pcs.json` in the BuffDeck config folder sets
  name, IP, MAC, OS, optional user and bring-up command; with no entry, wake
  still works and bring-up is skipped with a clear line. New
  `scripts/bringup/windows.ps1` starts BuffDeck, Freebuff Desktop and freecode
  when installed; `scripts/bringup/linux.sh` imports the running Wayland
  session env and starts buffdeck, lan-mouse, Helium with freecode.sh and
  Freebuff Desktop when installed. 8 bring-up tests. Honest wake status: ASUS
  is the only box with wake armed in Windows, aurora13 has BIOS wake enabled,
  and the legion still needs its BIOS and Windows wake settings.
- **Fleet wake-on-LAN (E1 WAKE-1, 2026-12-23):** `src/wake.rs` ports the
  wake-on-LAN pure pieces: the 102-byte magic packet builder (accepts `:`,
  `-` or bare MAC), an offline-testable UDP sender on port 9 with port 7
  fallback, typed IP/MAC resolve and the saved MAC store under the BuffDeck
  config folder (`network_macs.json`, never Bufferx data). The Fleet tab gets
  a small PCs section with saved IP/MAC rows, WAKE per row, a typed IP or MAC
  box and one plain result line. 9 tests. Enable wake-on-LAN in the target PC
  BIOS and Windows.
- **ONE folder plan step machine (D6 ORCH-1, 2026-12-23):** `src/one/plan.rs`
  adds the step machine (`Guide → Grill → Spec → Tickets → Implement → Checks
  → Review → Done`; QuickFix skips planning to Implement), `PlanGates` for
  grill answers, spec approval, review taste and push, `plan_ready`,
  `advance`, dependency-aware `ready_tickets` and `reviewer_for` on another
  engine. 14 tests, including a temp-folder full path with walktest 5/5.
- **ONE companion job and crew auto-select (D5 CREW-1, 2026-12-23):**
  `src/one/crew.rs` adds `companion_job` (take over the same building ticket
  when the lead stalls, review a ticket in REVIEW, prepare the next planning
  step alongside a build, or stand by; NEEDS YOU tickets stay with the user;
  never a second build) and `auto_select`/`reassign_on_event` over
  `engine::next_crew` for limit, picker, session busy and stopped. 18 tests.
- **ONE TEAM picks and boot crew (D4 TEAM-1, 2026-12-23):** `src/team.rs`
  adds `ModelChoice` (Auto — free first, Pinned, Built-in rules manager-only;
  empty, paid, control and over-long values fall back to Auto), `boot_crew()`
  (Buffy, Assistant and the engine crew from Settings and ready sources),
  `project_next`, `new_project` and `open_project` (start or repair a folder,
  build its board, pick the crew silently and return the first step). 19 tests.
- **ONE crew plan and auto-select (D3 ENG-1, 2026-12-23):** `src/engine.rs` adds
  `order_for` (ready free sources, non-Freebuff before Freebuff), `crew_plan`
  (up to four roles on distinct engines: lead, companion, fallback 1,
  fallback 2; a zero-Freebuff plan still returns 3+ engines) and `next_crew`
  (limit, picker, session busy or stopped moves to the next ready plan member
  with `moved to <name> (<reason>)`, cools the failed source, asks for the user
  with the earliest reset when all are out, and never picks a paid plan).
  13 `engine::tests` tests.
- **ONE factory strip and `Runs on <PC>` chip (FACT-UI, 2026-12-23):**
  `src/views_one/factories.rs` adds the shared chip label (`this PC`,
  `Runs on <PC>`, `Runs on <PC> · offline`), the chip menu (this PC, paired
  PCs with state, `Open on <PC>`, `Stop`, `Take over here`), the HOME 4-row
  factory strip (pinned first, hottest, then recent; pin, state,
  `+N next up`) and the PROJECT header pin + chip. Moving to another PC sets
  `factory_home_pc`, pins the factory and sends one signed `lease` call;
  offline keeps the home PC with a plain message and no silent move.
  6 `views_one::factories` tests.
- **ONE factory tick wiring (FACT-WIRE, 2026-12-23):** `src/app/tick/factories.rs`
  schedules factories in motion each tick: at most 4 runs, one per factory,
  round-robin after the last started, on the home PC only, while present or
  Takeover when I'm away is ON (`Settings.takeover_when_away`, default OFF;
  `Settings.away_after_mins`, default 10). A live lease of another PC blocks a
  factory; this PC renews its own lease and releases it when the run ends.
  Signed factory commands `open`, `stop` and `run` are applied in the tick.
  TEAM shows the takeover switch and `Away after [10] min` button. 10 tests.
- **ONE free supply pool (C4 SUPPLY-1, 2026-12-23):** `src/engine.rs` adds the
  pure free pool: `free_pool` counts ready free sources only (paid rows are
  never picked), `pool_from_statuses` builds it from uptime statuses and
  enabled provider slots (Freebuff only with both acks + auto-fallback switch,
  read-only Desktop skipped), `advance_after_limit` cools the failed source
  and moves to the next in the same tick with `Buffy moved to another free
  source.`, `auto_resume` resumes cooling sources when their reset time
  passes, `pool_line` reports ready sources/engines and the Built-in rules
  fallback, and a paired-PC leased source can take over. TEAM shows the pool
  line; 13 `engine::` tests.
- **ONE signed factory peer actions (C3 REMOTE-1b, 2026-12-23):**
  `POST /factory-action` on the fleet server and `Control::send_factory_action`
  accept only `run`, `stop`, `lease`, `open` on a directory root with
  agent/control trust and a 30/min per-peer limit. A live local lease is
  required before `run`; `stop` releases it; `open` and `stop` queue commands
  for the tick. One move sends one signed call, an offline PC waits with no
  silent move, and settings/accounts/models/shell are refused.
- **ONE `one run` and home PC map (C2 REMOTE-1a, 2026-12-23):**
  `Settings.factory_home_pc` maps a canonical directory root to one home PC;
  `move_home_pc` pins a factory when it moves to another PC and refuses a 5th
  pin. `buffdeck-msg one run <dir> [--pc <PC>]` registers the folder, writes
  `<root>/.buffdeck/factory-lease.json` (30 s TTL) and `last_cwd` for a local
  run, or sets the home PC/pin and waits on an offline PC with no silent
  move. Help lists the new command.
- **ONE hot list and factory slots (C1 FACT-1, 2026-12-23):** `src/factory.rs`
  adds `hot_projects` and `hot_projects_from_roots` over the B5 usage rows
  (72 h window, hot above 50,000 estimated prompt tokens, cold pins kept),
  `factory_slots` (pins first in pin order, then hottest, 4 slots, the rest
  as Next up), `slot_state` (Building, Queued, NeedsYou, Waiting, Empty),
  `home_pc_for` (most recent token use, override wins, default this PC) and
  `motion_order` round-robin. Pin cap stays 4 via `folder::toggle_pin`;
  `factory::` has 21 tests on usage fixtures.
- **ONE one-page guide (B6 GUIDE-1, 2026-12-23):** `docs/ONE-GUIDE.md` is a
  100-line guide to the 4 screens, 6 words, 2 files, start/open/continue,
  walk test, picker/blocker fallback, lead+companion+fallbacks, TEAM-only
  models, factories, accounts, undo, and closed-app CLI directory actions.
  `docs/ONE-KANBAN.md` now marks DIR-INDEX, USAGE-1, GUIDE-1 and the CLI
  DIR-POWER actions as built, notes the Archive/Unarchive BOARD button, and
  records the v6 default (`one_ui` OFF); README links the guide.
- **ONE per-directory usage rows (B5 USAGE-1, 2026-12-23):** `src/usage.rs`
  appends and reads estimate rows under `<root>/.buffdeck/usage.jsonl`
  (`ts, dir_root, chat, model, engine, prompt_tokens, tool_calls`). It skips
  missing files and corrupt lines, drops unknown fields so secrets are never
  kept, merges local and peer rows by canonical root, and sums per-directory
  totals with unique chats (desktop chats count as chats with 0 local
  tokens). Every total keeps the `estimated` label and `usage_line`; hot-list
  wiring stays with FACT-1.
- **ONE directory index (B4 DIR-INDEX, 2026-12-23):** `src/one/dir.rs` adds
  `DirectoryIndex::build` to group chats under their canonical directory root
  with `folder::directory_of_chat` and `folder::root_key`. Loose chats (no
  absolute path) stay in one bucket and never appear on a board. A chat in a
  missing folder keeps its old root and group; `re_resolve_moved` moves a
  group to the new canonical root when the folder moves. Lookups by root and
  chat key are O(1).
- **ONE CLI directory actions (B3 DIR-POWER, 2026-12-23):** `buffdeck-msg one
  start <dir> "<idea>"`, `one open <dir>`, `one list [--all] [--json]`,
  `one archive <dir>` and `one unarchive <dir>` now work with BuffDeck closed.
  They use the same `Settings.known_dirs` and `last_cwd` state as the ONE UI;
  `one list --all` adds archived and missing groups, a moved folder re-resolves
  to its new root by folder name, and archive never deletes the folder. `one
  run <dir> [--pc <PC>]` stays parked with REMOTE-1.
- **ONE fallback tick: live model picker and busy-session blocker (2026-12-23):**
  the app tick (`tick_one_fallback` in `src/app/tick/one.rs`, planned by the
  pure state in `src/views_one/fallback.rs`) scans each live Freebuff CLI tab
  snapshot (`self.live[slot].snapshot.text`). On a detected model picker it
  builds `FallbackPolicy` from the current model, the tab's blocklist, the
  picks in the last hour and the training consent setting, picks the next
  free row (`pick_fallback`), and types `keys_bytes(picker_keys(..))` through
  the tab's PTY only when `freebuff_ack && freebuff_automation_ack &&
  settings.auto_model_fallback` are all on; paid and training rows (without
  consent) are never picked. One action per picker signature within 5 s, max
  6 picks per hour; a picker that re-opens with the model just picked
  blocklists that model for 60 s and picks the next free row. Each pick logs
  one `[fallback] model picker: <from> -> <to> (reason: limit)` line to
  `<buffdeck home>/fallback_log.jsonl` and the BuffDeck log, never prompt text
  or secrets. On a `SessionBusy` blocker the tick writes zero bytes (never
  presses Enter to take over) and records `moved to <next crew> (session
  busy)` in the log, where the next crew is the TEAM plan's companion or
  first ready non-Freebuff engine. Tests: 9 planner tests in
  `views_one::fallback` and 10 tick tests in `app::tick::one` cover dedupe,
  throttle, hourly cap, blocklist on re-open, gates off (zero bytes), busy
  blocker (zero bytes + note), paid never chosen and training consent. A real
  Freebuff picker live was not verified in this session.
- **agentview chat-send lease gate and docs truth pass (2026-12-23):**
  `buffdeck agent do chat-send` now takes or reuses a chat lease
  (`chat:<slug>`, canonical title slug via `chat_lease_whats`), refuses while
  another owner holds it (`chat ch-<slug> is leased by <owner> until HH:MM`),
  and writes the lease id in the outbox line, result and proof. Outbox
  delivery requires a live lease on the chat owned by the line's `who`;
  otherwise the line stays pending with `no live lease for chat <title>`.
  Docs: `docs/AGENTVIEW.md` title and permission levels now match the tree
  (`report-bug`, leases as `write`, `chat-send` destructive and built,
  `card-delete`/`project-archive`/`chat-stop` not built yet) and every verb
  in the `buffdeck agent help` text is in `docs/AGENTVIEW.md`; `TASKS.md`
  records the current tree counts. Tests: `buffy_agent::tests` 55 passed
  (new: a lease-gated chat-send to a fake inbox with no `wake.py`, and the
  help-text verb check against `docs/AGENTVIEW.md`); full `cargo test --bin
  buffdeck` 925 passed / 0 failed / 7 ignored; fmt and clippy clean.
- **agentview slice 12: outbox delivery through the Freebuff CLI injection
  path (2026-12-23):** the app tick (`tick_buffy` → `deliver_outbox` in
  `src/buffy_agent.rs`) takes the oldest pending `agent/chat-outbox.jsonl` line
  for a chat shown in the live Freebuff CLI tab and hands it to that tab
  through the normal injection queue (`Control::inject_agent_text` →
  `deliver_injections`), under the same gates (`freebuff_auto_allowed`, no
  live turn in that chat, 8 s Nick guard, tab ready). Delivery status is
  appended per line to `agent/chat-outbox-status.jsonl` (`delivered`, `failed`
  with reason, or `pending` with the reason it waits) and never rewritten;
  `chat-outbox.jsonl` is never rewritten. A delivered line is never sent
  twice; a failed line is never retried. A line for a Freebuff Desktop chat
  fails with `no send interface for Freebuff Desktop`; a line with no live
  CLI tab stays pending with that reason until it can go. `view.outbox` /
  `agent view --section outbox` lists pending and failed lines
  (`OUTBOX_VIEW_MAX` 50 newest each, totals in `pending_count` and
  `failed_count`). `agent stats` adds `outbox_pending`, `outbox_delivered`
  and `outbox_failed`. Tests use a fake injector: one line delivered once and
  a second pass sends nothing, live-turn / active-Nick / no-tab / not-ready /
  automation-off leave it pending, Desktop chat failed with the exact reason,
  failing injector failed once with the reason. A real send through a live
  Freebuff CLI tab was not proven in this session.
- **agentview slice 11: agent stats and Buffy guide (2026-12-23):**
  `buffdeck agent stats [--days N]` prints compact JSON counts from the ctl
  ledger (calls per verb, succeeded/failed, refusals by reason, destructive
  verbs confirmed, last call time, outbox and bugs line counts); `--days N`
  limits the window; a missing ledger gives zeros. New
  `docs/BUFFY-GUIDE.md`, a 1-2 page guide for an outside agent (verbs, token
  rules, JSON shapes, exit codes, HTTP, examples), linked from
  `docs/AGENTVIEW.md` and `AGENTS.md`.
- **agentview slice 10: HTTP routes and alias (2026-12-23):** the loopback
  control port (`127.0.0.1` only, `x-buffdeck-token` auth) gains
  `GET /ctl/agent/view[?section=NAME]` (same JSON as `buffdeck agent view`)
  and `POST /ctl/agent/do` (JSON `verb` + CLI flag fields, same result and
  error JSON as the CLI: 200 ok, 400 error, 413 body too large). The
  `/ctl/agent/do` body cap is 48 KB; other control routes keep 64 KB and now
  answer 413 JSON. `buffdeck-msg agent <args>` is confirmed and tested as a
  straight alias with the same exit code.
- **agentview slice 9: read-only batch, report-bug and do --raw
  (2026-12-23):** `buffdeck agent view --batch --file plan.json` runs a JSON
  list of read-only calls (`view`, `changes`, `wait`, `log`) and prints one
  JSON result line per call, in order. Destructive or other non-read verbs
  are refused with a clear error line, nothing is sent or written, and the
  batch keeps going; bad calls also get an error line. Caps: 64 KB and 50
  calls. New `buffdeck agent do report-bug --title T --body B [--where W]`
  appends `{id, time, title, body, where, commit}` to
  `<loop>/agent/bugs.jsonl`, reads it back, and prints it with `ok:true` (no
  confirm token). New `buffdeck agent do --raw VERB ...` sends a ctl verb and
  returns at once with `raw:true, sent:true` and no `proof`.
- **agentview slice 8: chats from files and chat-send (2026-12-23):**
  `view.chats` now reads chat `state` (`running`, `waiting`, `done`, `idle` or
  `null`) and `running` from the read-only Freebuff Desktop/CLI files, with no
  screenshot, click or UI Automation. New destructive verb `buffdeck agent do
  chat-send --chat CHAT --text T`: it needs the app gate, both Freebuff acks
  (`freebuff_ack` and `freebuff_auto_ack`), a known chat, no live turn on any
  chat, Nick not active in chat in the last 8 s, and a single-use confirm
  token. A confirmed send writes one line to `<loop>/agent/chat-outbox.jsonl`
  and reads it back (`sent:true`); agentview types into no window. New
  `chat/state` event and `state` in `chat/running`. Ledger and docs updated.
- **agentview slice 7: fleet readers (2026-12-23):** strict readers for
  `QUEUE.md` (table, `Next job`, `- [ready]` block as `queue_ready`),
  `LEADER.md` (`view.leader` with `age_s`, `cold`, `order`), `STATUS.md`
  PCs plus `STATUS-<id>.md` heartbeats (`view.pcs`), and voice files
  (`view.voice`: `mode`, `chat`, `length`, `last`, `last_at`, `speaking`).
  Malformed lines and files become warnings in `view.errors`. New events
  for queue title changes, the ready block and leader/PC changes.
- **agentview slice 6: leases (2026-12-23):** `buffdeck agent lease take
  --what chat:buffy [--ttl 120] [--owner NAME]` and `buffdeck agent lease
  release --id l-42 [--owner NAME]`. Leases are small files in
  `<loop>/agent/leases/l-<n>.json` with owner, what, created, expires_at,
  expires and ttl_s; they work offline. `view.leases` lists live leases; a
  second take fails while one is held (`held by <owner> until HH:MM`); an
  expired lease can be retaken; `chat:` leases are refused while Nick was
  active in voice/chat in the last 8 s (voice state file mtimes); release
  needs the owner. Every take/release writes one ledger line.
- **agentview slice 5: permission levels and confirm tokens (2026-12-23):**
  every verb has a level (`read`, `write`, `destructive`). Destructive verbs
  (`card-delete`, `project-archive`, `chat-send`, `chat-stop`, and `stop`
  while a run is live) need a single-use confirm token: without `--confirm`
  the call returns `needs_confirm:true`, `confirm_token` (`k-<4 hex>`),
  `expires_s:60` and sends nothing; the retry with `--confirm T` applies once
  and is refused when reused or after 60 s; a token never works offline.
  The ledger records the level and `confirm:true|false` for every call.
- **agentview slice 4: dry-run, `--key` idempotency, ledger (2026-12-23):**
  every `buffdeck agent do` call accepts `--dry-run` (returns `dry_run:true`,
  `would`, `needs_confirm:false`, changes nothing, works offline) and
  `--key K` (a repeat with the same key returns the first stored result with
  `replayed:true` and sends no second command). Every call (ok, fail,
  timeout, refusal, dry-run) appends one line to `<loop>/agent/ledger.jsonl`
  with id, key, time, who, level, verb, args, dry_run, ok, proof, error,
  would, ms and the result (secrets redacted). New `buffdeck agent log
  [--last N]` prints recent lines as short text.
- **agentview slice 3: `buffdeck agent do <verb>` (2026-12-23):** one
  action per call for the 15 ctl verbs (`open`, `home`/`board`/`team`/
  `settings`/`one`/`old`, `select`, `note`, `park`, `ask`, `start`,
  `start-next`, `stop`, `refresh`) with one compact JSON result:
  `ok`, `id`, `did`, `proof`, `cursor`, or `ok:false`, `id`, `error`,
  `hint`. Calls go through the app tick via `commands.md`/`results.md`
  with the same verify-then-ok path, only report `ok` after a verified
  result, and are refused before sending when the write gate is closed
  (app not running, `can_write` false, or PLAN mode on).
- **agentview slice 2: events, `changes`, `wait` (2026-12-23):** when `seq`
  rises the app tick diffs old and new state and appends one compact JSON
  event per change to `<loop>/agent/events.jsonl` (seq, time, kind, what,
  short id, changed facts; rotates at 5 MB). New `buffdeck agent changes
  [--since c-N]` prints events newer than the cursor and exits 0. New
  `buffdeck agent wait [--since c-N] [--timeout SECS]` blocks until a newer
  event appears, prints it and exits 0, or exits 3 on timeout.
- **agentview slice 1: `buffdeck agent view` (2026-12-23):** new
  `src/buffy_agent.rs` and `docs/AGENTVIEW.md`. One compact JSON snapshot of
  BuffDeck state (`seq`, `cursor` `c-<seq>`, short stable ids, app, project,
  projects, board, queue, chats, team, voice, asks, leases, gate,
  last_results, errors) printed by `buffdeck agent view [--text] [--brief]
  [--section NAME]` and `buffdeck-msg agent view`. The app tick
  (`tick_buffy`) writes `<loop>/agent/view.json` beside `info.json`; with the
  app closed the snapshot is built from disk. Read-only; humanview and
  `buffdeck ctl` are unchanged. Hooks for `changes`/`wait`/`do`/`lease`/`log`
  are in place; those verbs are not built yet.
- **Buffy Loop native control layer (v2, 2026-12-22):** `src/buffy_ctl.rs`
  now drives the real app. New commands `start <idea>`, `home`, `board`,
  `team`, `settings`, `one`, `old`, `select <card>` join v1 (`refresh`,
  `open <project>`, `ask <text>`, `start next`, `stop`, `note <text>`,
  `park <text>`). New `src/app/tick/buffy.rs` (`tick_buffy`) polls the loop
  folder in the app tick (250 ms; state/info written at most every 1 s),
  applies commands to the real UI state, and verifies the effect in
  `state.md` before `ok`. A 15 s `process.lock` keeps one processor between
  the app tick and the offline CLI fallback. `state.md` adds `layout`,
  `screen`, `selected` and an `answers:` section; `info.json` is written by
  the app with `app`, `pid`, `layout`, `screen`, `selected`, `running`,
  `current`, `project`, `board`, `tickets`, `next`, `projects`, `team`,
  `activity`, `park`, `notes`, `asks`, `answers`, `commands`. CLI:
  `buffdeck ctl info [--json]`, `buffdeck ctl state [--json]`, an `answer:`
  line after `ask`, and the `buffdeck-msg ctl` alias. HTTP:
  `GET /ctl/buffy-info` and `POST /ctl/buffy-command` (same token auth as
  the local control server). The old UI stays the default (`Settings.one_ui`
  false); the top bar shows `ONE` with an `EASY PATH` pill, and inside ONE
  an `OLD UI` button goes back to the old screens. Local files only, no new
  dependencies. Tests: `buffy_ctl::tests` 9; full `cargo test --bin buffdeck`
  851 passed / 0 failed / 7 ignored.
- **Chat activity feed (2026-12-22):** `src/chat_activity.rs` reads the
  buffy-voice `speaker.log` + `read.json` / `active_persona.json` /
  `speaker.pid` (read-only, `BUFFY_VOICE_DIR` override) and shows the newest
  20 events (time, project or `Buffy thread`, chat, what happened) in the
  WORKBENCH Freebuff center and the ONE HOME `CHAT ACTIVITY` card, refreshed
  every 2 s by `wb_poll`. No toast, no new dependencies.
- **Buffy Loop text control layer (v1, 2026-12-22):** new `src/buffy_ctl.rs`
  and `buffdeck ctl state` / `buffdeck ctl "<command>"` in the CLI. Control
  folder `C:\Users\B1NDL\Work\loop` (`BUFFDECK_LOOP_DIR` overrides it for
  tests) with four plain-text files: `state.md` (snapshot BuffDeck writes),
  `commands.md` (append-only inbox, one command per line `- <id> | <time> |
  <command>`), `results.md` (one result per command: `ok` or `fail: <reason>`),
  `unsorted.md` (raw barks that matched nothing). Commands v1: `refresh`,
  `open <project>`, `ask <text>`, `start next`, `stop`, `note <text>`,
  `park <text>`. Each command writes `ok` only after its effect is visible in
  `state.md`, else `fail: <reason>`; unknown lines stay in `commands.md`, get
  `fail: unknown command`, and go to `unsorted.md`. Local files only: zero
  network, zero paid calls, read-only on repos and chats. Six temp-folder unit
  tests cover parse, run, result, unknown command, and state rewrite.
- **v6.1 vision pass — team, directory truth, 1970s Unix style, one loop
  (2026-12-22):** new **Unix 1970s** theme (`theme::UNIX`: phosphor green and
  amber on near-black, contrast-tested; `THEMES` now 4; `Settings.theme`
  defaults to `unix`). The ONE screens now use the 1970s Unix style: square
  flat panels with `-- TITLE --` bars, `HOME$`/`BOARD$`/`TEAM$`/`SETTINGS$`
  headers, square mono buttons (inverse video when filled), `[STATE]` tags,
  `$` input prompts, and a `[1 IDEA] -> [2 PLAN] -> [3 BUILD] -> [4 REVIEW]
  -> [DONE]` flow ribbon with inverse video on the current step. BOARD shows
  one `DIR` line (the folder is the one source of truth) and one `TEAM` line
  (`team_plan`: Buffy leads, the lead engine builds, the companion reviews and
  backs up, the rest are fallbacks, working engines listed). TEAM adds a
  **ONE TEAM · ONE LOOP** table with every worker's job (manager, helper,
  lead, companion, fallbacks, working) above the model picks and live crew
  rows. Old screens stay full featured. Tests: `theme::` contrast (unix),
  `views_one::tests` team plan ×2; full `cargo test --bin buffdeck` 832
  passed / 0 failed / 7 ignored; clippy and fmt clean. UI not viewed.
- **v6 correction — full ONE screens, old layout default, new core up front
  (2026-12-22):** the user said the app was simplified too much; all old
  features stay and the **old screens are the default again**
  (`Settings.one_ui` default OFF; an explicit `true` is kept). A bright **ONE**
  button in the top bar (`top-one`) opens the 4-button layout from any old
  screen. The ONE screens are now full features: **HOME** = Start box + up to
  4 factories (pinned first, up to 4 pins, status, `this PC`) + one search
  line + Assistant panel (`oneask`: start, open, digest, explain, help — never
  edits code or a spec); **BOARD** = flow ribbon, one main next-action button,
  7 columns, ticket detail, note composer that writes `context.md`
  (`onecompose`), Archive/Unarchive, Open old workbench; **TEAM** = Buffy and
  Assistant model picks, live crew rows from real local data, free supply
  count, REFRESH, START NEXT, switches (factories in motion, auto model
  fallback gated by both Freebuff acks, training consent), home PCs line;
  **SETTINGS** = Accounts, Privacy & consent, Appearance (theme cycle, reduce
  motion), Advanced, Models. New settings: `team_manager_model`,
  `team_assistant_model`, `factories_in_motion`, `factory_pins`; new folder
  helpers `toggle_pin`, `is_pinned`, `order_factories`, `home_factories`,
  `add_note`; `INPUT_IDS` 81. Tests: full `cargo test --bin buffdeck` 823
  passed / 0 failed / 7 ignored; clippy and fmt clean. UI not viewed.
- **START-1 + CALM-1: ONE layout by default, HOME starts a project, ≤ 4 projects
  and one search line (2026-12-22):** `Settings.one_ui` now defaults to
  **true** (serde default too; an explicit `"one_ui": false` is kept, and the
  old screens sit behind SETTINGS → Advanced → OPEN OLD SCREENS); legacy e2e
  suites seed `one_ui=false` (`scripts/e2e.sh` `write_settings`,
  `scripts/e2e-windows.ps1`). HOME opens on the **START A PROJECT** box
  `What do you want to build?` + **START** (Enter works): `folder::start_project`
  makes `~/Projects/<slug>` (unique), adds the brain files, writes the idea
  into `context.md`, writes card `001` in GRILLING (the first step) and opens
  BOARD — no provider, model or engine question. A second **PROJECTS** block
  lists at most 4 projects from the new `Settings.known_dirs` registry (root,
  `last_used`, `archived`, cap 200, seeded with `last_cwd` at boot), with one
  search line (`onefind`, ≤ 8 rows, active first then archived, `+N more` /
  match count) and an `Open folder…` line (`onedir`, `OPEN FOLDER`). New
  `INPUT_IDS` 79 (`oneidea`, `onefind`). Tests: `folder::known_tests` 5,
  `config::tests::one_ui_is_on_by_default_and_slice_flags_stay_off`,
  `views_one::tests::home_shows_four_projects_and_one_search_of_eight`; full
  `cargo test --bin buffdeck` 819 passed / 0 failed / 7 ignored; clippy and fmt
  clean. UI not viewed.
- **ONE spec v5 — free supply, one-click PCs, calm projects, obvious start,
  directory power (2026-12-22, docs only):** recorded the user's fifth-pass
  direction in ONE-SPEC v5 and ONE-KANBAN v5 (no code changed, not built):
  free supply guarantee (one free pool across engines + paired PCs, target
  ≥ 3 ready sources on different engines with zero Freebuff; refill,
  same-tick rotate, `Cooling` with reset time, auto-resume when a source
  returns; never a paid row; no "ran out" question on default screens);
  `Runs on <PC>` chip menu on factory rows and PROJECT header (one click
  moves the home PC and runs there; `Open on <PC>`, `Stop`, `Take over here`;
  signed factory actions only; offline PC waits); HOME lists ≤ 4 factories +
  one `+N more · Find a project` line and all projects live in one searchable
  list with `Archive`/`Unarchive` (never delete); HOME's first block is
  `What do you want to build?` + **Start** (creates folder, brain files,
  first card, first step; no provider/model/engine question; ONE layout
  default ON in the M1 beta, old screens behind SETTINGS → Advanced); the
  directory is the unit of work (`buffdeck-msg one start|open|list|archive|
  unarchive|run <dir>`, small `Settings.known_dirs` registry). Decisions
  D19–D23; kanban streams 11–13, parked cards `START-1`, `CALM-1`,
  `DIR-POWER`, `REMOTE-1`, `SUPPLY-1`, checklist items 11–15.
- **ONE defaults approved, `one_ui` off by default (2026-12-22):** the user
  approved ONE-SPEC v4 defaults D1–D18 (N1) and asked for W0 (contracts +
  fixtures) with `one_ui` off. `Settings.one_ui` now defaults to **false**:
  the old screens stay the default, CONFIG → ONE LAYOUT turns the slice on,
  SETTINGS → OLD LAYOUT turns it off (planned default ON only in the M1 beta
  after the user OK, D8). W0 contracts (`src/folder.rs`, `src/board.rs`,
  `src/fallback.rs`, `src/views_one/mod.rs`, `src/msg_cli/one.rs`) and
  fixtures (`tests/fixtures/one/**`, 27 files) are in place; new test
  `config::tests::one_ui_is_off_by_default_and_slice_flags_stay_off`.
- **ONE v4 + Slice S0 (2026-12-22):** `docs/ONE-SPEC.md` v4 (directory truth
  §5.8, crew alongside §5.9, busy-session blocker in §8, D15–D18, slice
  acceptance §14, reasoning decision §15), `docs/ONE-KANBAN.md` v4 (Slice S0
  first, 10-stream roadmap, parked card table), new
  `docs/REASONING-ONE.md`. **Slice S0 code:** `src/folder.rs`
  (`directory_of`, `directory_of_chat`, `ensure_layout`, tickets, `walktest`),
  `src/board.rs` (`board_from_folder`), `src/fallback.rs` (picker detect,
  policy never picking a paid plan, training consent, keys, `SessionBusy`
  blocker → `Reroute` only), `src/views_one/mod.rs` (rail HOME / BOARD / TEAM
  / SETTINGS, BOARD from the folder, LINT FOLDER walk report, OLD LAYOUT),
  `buffdeck-msg one walktest|board|fallback --dry [--json]`, fixtures
  `tests/fixtures/one/**` (27 files, incl. the session-busy screenshot text),
  `Settings.one_ui` (default ON), `auto_model_fallback`,
  `allow_training_free_models`, `INPUT_IDS` 77 (`onedir`). Full suite:
  807 passed / 0 failed / 7 ignored.
- **ONE spec + kanban (2026-12-22, docs only):** `docs/ONE-SPEC.md` and
  `docs/ONE-KANBAN.md`: the plan to make BuffDeck at least 60% simpler
  (counted baselines: 11 rail destinations -> 4, 45 settings fields -> <= 8
  default controls, 50 palette actions -> <= 12 visible, 9 terminal slots and
  10 flowkit buttons -> 0), one unified engine layer (`src/engine.rs`), a
  folder-first brain with `AGENTS.md` (<= 60 lines), `.agents/`
  sequence/shelf/catalog and a walk test, "Takeover when I'm away", the auto
  model fallback for the CLI `choose model` picker (never picks a Paid plan;
  training-notice models need consent; engine-level re-queue when all free
  models of an engine are out), perf budgets (start 312 ms seen, idle CPU
  target <= 1%), the new Freebuff account flow (1-2 accounts; login goes to
  both CLI + Desktop; a 2nd account is held and shown as not logged in;
  switching turns both on at once; ONE-SPEC §11); **v2** (2026-12-22, user
  follow-up): 4 screens HOME / PROJECT / TEAM / SETTINGS with one job and one
  primary button each, HOME = Start / Open / Continue + Assistant, PROJECT =
  flow ribbon + board + work pane, TEAM = the only place for agents, models
  and fallbacks (Buffy the manager + an Assistant, free-first; crew =
  engines), `src/team.rs` (TEAM-1), BRAIN-1 = folder + board; and 24 `/pd`
  cards in waves W0-W5. **v3** (2026-12-22, user follow-up): **factories in
  motion** — the existing token estimate (old STATS screen) feeds a hot list
  (> 50,000 estimated prompt tokens in 72 h), you can pin up to 4 projects,
  the 4 factory slots (pinned first, then hottest; rest on Next up) always
  stay in development (one run per factory, 4 max, round-robin), and each
  factory has one home PC (auto = PC with the most recent token use; another
  PC shows `Runs on <PC>`); less UI (≤ 3 blocks, ≤ 12 controls per screen,
  panels collapsed until needed); new `src/factory.rs`, FACT-1 in W1b, 25
  cards, defaults D12–D14. Not implemented yet.
- **Dual-OS stage (2026-12-21):** merged `linux/core-wave2` (`33daac1`) into
  `main` as `e543929`: CORE-7 uptime strip (`src/uptime.rs`,
  `src/views_workbench/uptime.rs`), freecode `session_v2` / `session_message`
  / `session_part` reader fallback (closes the Windows 0-session gap),
  `workspace_sync::SYNC_TIMEOUT_MS = 20_000`, Linux e2e `freecode` suite with
  `scripts/fake-freecode-cli`, `docs/DUAL-OS-WORKFLOW.md`. Windows checks on
  the merged tree: fmt 0, clippy 0, `cargo test --bin buffdeck` 747 passed /
  0 failed / 7 ignored, smoke 13/0/0, e2e-windows 17/0/0. New roadmap
  `docs/DUAL-OS-ROADMAP.md` (Windows native first, Linux at stage gates) and
  hot reload scripts `scripts/dual-os-hotpush.ps1` (Windows: fmt check,
  release build, commit/push, a2a `hotpush` to linux-buffy) and
  `scripts/dual-os-watch.sh` (Linux watcher draft: pull, release build,
  `--version` smoke, keep `buffdeck.prev`, install, restart, a2a report).
  Windows now runs the release exe (`target/release/buffdeck.exe`, 39.5 MB;
  window opened 323 ms after start) instead of the debug exe. The release exe
  was rebuilt from the merged `e543929` (5m01s) and restarted: `window
  opened` 312 ms after `starting`, 86 MB, responding. WORKBENCH viewed with
  the CORE-7 **UPTIME · NEXT TASK** strip (freecode WORKING) and **ALL
  ENGINES** `142 projects · 120 activity` plus `1 PEER ONLINE`;
  `buffdeck-msg freecode sessions` reads real Windows data (`4 project(s) · 5
  session(s)`), so the `session_v2` gap is closed on Windows.
- **CORE-9: freecode automatic sends + handoff through the official interactive
  CLI.** WORKBENCH has a **freecode CLI** terminal tab (virtual slot outside
  the fixed 8 provider slots; sidebar row `wb-freecode`, narrow chip
  `wb-narrow-freecode`; relaunch/stop/composer reuse the provider terminal
  view; warning line names the real-account rule and the session-licensing
  check). It starts the official `freecode` CLI (PATH, Windows
  `%APPDATA%\npm\freecode.cmd`, or `BUFFDECK_FREECODE_BIN`; the Desktop
  binary is never used) in the real freecode account with no wrapper and no
  API proxy. Worker queue: `freecode` / `fc` targets resolve to the virtual
  slot (`worker_queue::resolve_target` returns `FREECODE_SLOT_INDEX =
  MAX_SLOTS`); `deliver_worker_jobs` auto-launches the CLI, waits for the TUI
  prompt (1.5 s grace, 1.8 s pacing), types the cleaned prompt and
  Enter, and stores `slot = 8` with note `sent to freecode CLI`; `worker
  send`, `--pc`, phone `send freecode`, and `task dispatch --to freecode`
  accept it, while Freebuff / Desktop / Reserved stay refused and away/night
  auto-dispatch never picks freecode. Handoffs: `Handoff.to` (`freebuff`
  default, `freecode`), `enqueue_to`, `normalize_to`, `mark_loaded_in`,
  `handoff send --to freebuff|freecode`, list shows `pending freecode` /
  `loaded freecode`; the Freebuff center card shows target `freecode`, pill
  `IN FREECODE`, and **Use in freecode** (`ho-use-fc-<id>`), which starts the
  CLI when needed and types the handoff text into the freecode terminal
  WITHOUT Enter once the prompt is drawn; the human checks it and presses
  Enter. `BUFFDECK_FREECODE_BIN` and `BUFFDECK_DEV_FREECODE` /
  `BUFFDECK_DEV_HANDOFF_FC` dev hooks for tests. New tests in
  `src/freecode.rs`, `src/handoff.rs`, `src/worker_queue.rs`; Windows e2e
  `scripts/e2e-windows.ps1` gained `freecode-worker` and `freecode-handoff`
  (17 checks) using a temp fake interactive CLI.
- **CORE-9 real-CLI check (2026-12-21, Windows).** `freecode login` (device
  link `https://freecode.sh/activate?user_code=...`, same account as Desktop)
  signs the interactive CLI in (`cli: signed in`). After BuffDeck restarted on
  the CORE-9 build, `buffdeck-msg worker send freecode "Reply with the single
  word OK."` started the real interactive `freecode` CLI in the WORKBENCH
  freecode tab (`[workbench] freecode CLI started in ...`), typed the prompt,
  and the CLI answered `OK` in a new session
  (`C:/Users/B1NDL/Projects/misc2`). Known gap: freecode 0.1.0-rc.1993
  writes chats to `session_v2` / `session_message` / `session_part`; the
  reader still reads only the old `session` table, so `msg freecode sessions`
  shows 0 on Windows (schema fallback on linux-buffy's branch not merged).
  Cold-start fix: a fresh freecode CLI can take several seconds to boot its
  engine and draw its prompt, and bytes typed before then can be dropped (seen
  once with the real CLI). `deliver_worker_jobs` and `deliver_freecode_handoff`
  now wait for the freecode terminal to be at least 4 s old with 1.5 s of
  quiet output (hard cap 15 s; helper `freecode_prompt_ready` in
  `src/views_workbench/pty.rs`, unit test in
  `views_workbench::freecode_prompt_tests`) before typing; verified on the
  real CLI after a fresh BuffDeck start (new session answered `OK`).

### Added

- **Linux CORE-9 integration + CORE-7 uptime strip (2026-12-21, linux-buffy):** Linux now uses the same CORE-9 code as Windows (freecode CLI tab at virtual slot 8, `worker send freecode`, handoff `--to freecode` + **Use in freecode**; duplicate Linux `freecode_pty.rs` / `freecode_panel.rs` and the `freecode send` CLI removed). WORKBENCH gains the **UPTIME · NEXT TASK** strip (`src/uptime.rs`, `src/views_workbench/uptime.rs`: Ready / Working / Cooling / Limit / Unknown from real local data, REFRESH, START NEXT). `freecode::cli_binary` skips the Linux Desktop symlink `/usr/bin/freecode -> /opt/freecode/freecode`; the freecode reader handles the real rc2027 schema (`session_v2` / `session_message` / `session_part`); `workspace_sync::SYNC_TIMEOUT_MS` is 20 s; Linux e2e `freecode` suite uses `scripts/fake-freecode-cli` (DRAFT per key, SENT on Enter) with three screenshot checks; the Windows CORE-9 unit test is fixed for Linux hosts; live two-PC sync verified (`workspace_peers.json`: ASUS-TUF-Z790, 87 projects, 96 timeline rows); runbook `docs/DUAL-OS-WORKFLOW.md`. Checks: fmt/clippy clean, unit tests 752 passed / 0 failed / 6 ignored, node 11/0, Linux e2e all 32/32 suites in 416.1 s.
- **Dual-OS agent workflow (2026-12-21):** `agent2agent` mailbox back on for the Windows + Omarchy Linux build loop (hub `github.com/bindles/agent2agent`, agent `windows-buffy`; shared note `buffdeck-dual-os-2026-12-21`; tasks sent to `linux-buffy` and `windows-buffy-03`; AGENTS.md Agent mailbox section; CORE-SPEC.md R9 + answers updated).
- **CORE wave 2 (2026-12-21, user answers in CORE-SPEC.md v2):** freecode.sh reader (`src/freecode.rs`: schemas + read-only SQLite `opencode.db` via existing `rusqlite`, account email only, no tokens; `buffdeck-msg freecode status|projects|sessions [--json]`), project + change index (`src/project_index.rs`), WORKBENCH **ALL ENGINES** card (`src/views_workbench/all_engines.rs`), signed multi-PC `POST /workspace-index` + 0600 `workspace_peers.json` cache (`src/workspace_sync.rs`, `src/control/remote/workspace.rs`), Use this PC may click vendor desktop windows while PC ACCESS is on, and a screenshot attach fix (`fit_screenshot` now runs before the 2 MB rejection). 734 tests pass / 7 ignored; not yet verified on screen or across two live PCs.
- **Core spec + CORE wave (2026-12-21, user direction: many free agents, one unified workflow):** new root [CORE-SPEC.md](CORE-SPEC.md) is the core direction, pointed at from AGENTS.md, README, TASKS, KANBAN, PROJECT-CONTEXT and WORKBENCH-ROADMAP: Freebuff (~60% of a day before limits, user report) + freecode.sh (freecode by Freecode Inc., separate product) aim for 100% uptime, with BuffDeck's own free vision+tool models as the third engine; urgent needs are project/change tracking, one reading place for Freebuff Desktop + Freebuff CLI + freecode.sh, and other PCs' projects and workflows as one unified workflow. **Use this PC** (CORE-1): in-app opt-in computer-use agent in WORKBENCH (`fb-use-pc` → `src/use_pc.rs` + `src/views_workbench/pc_agent.rs`): PC ACCESS / WRITE FILES / SHELL switches default OFF (START requires PC ACCESS), model picker over verified zero-price vision+tool models (AUTO + listed candidates, up to 4 fallback attempts per step), 24 steps (hard limit 40), 10-minute cap, 8,000-char task, `pctask` input (`INPUT_IDS` 76), live tool rows, `pc-stop` STOP, answer/error display; `toolcall::run_loop_with` (stop checks before every model call and tool call + `on_log`), `node_transport_candidates`/`model_attempts`/`try_models`, `list_free_vision_models`, and `freeToolModels`/`freeVisionToolModels`/`listModels` in `hosted/tool_agent.mjs`. Screenshots go to the model provider; Freebuff is never driven. **Account policy** (CORE-2): Freebuff Desktop + CLI on the same account shows no warning in every preset (`freebuff_identity_warning` compares trimmed, ASCII case-insensitive emails); different accounts on each platform show `ACCOUNT_MISMATCH_WARNING`; 2 Desktop accounts still show CAP EXCEEDED. Hard caps stay 1 CLI + 1 Desktop, Freebuff human-started only. Tests: `use_pc::` 8, `toolcall::` 16, `providers::` 13, `account_limits::` 14, `workbench::` 13, `node --test hosted/tool_agent.test.mjs` 11, `cargo test --bin buffdeck` 687 passed / 0 failed / 7 ignored. Limits: panel not viewed; no live vision/model or real input run; freecode.sh not integrated yet (see CORE-SPEC.md).
- **Deep-module refactor wave (SP8 wave, 2026-12-21):** the eight next backlog refactors split into deep modules with the same public API paths, tests, comments and no behavior change: `src/msg_cli/autonomy.rs` (962 lines -> `src/msg_cli/autonomy/{mod,limits,goal,run,night}.rs`, 5 files), `src/scan.rs` (948 -> `src/scan/{mod,sig,chat,engine,tests}.rs`, 5 files; 5 tests), `src/night.rs` (929 -> `src/night/{mod,schedule,report,inhibit,view,tests}.rs`, 6 files; 9 tests), `src/app/sessions.rs` (916 -> `src/app/sessions/{mod,spawn,login,close,restore,keys}.rs`, 6 files), `src/views_autonomy.rs` (915 -> `src/views_autonomy/{mod,board,inputs,render}.rs`, 4 files), `src/views_deck/panels_live.rs` (911 -> `src/views_deck/panels_live/{mod,now,agents,pulse}.rs`, 4 files), `src/desktop_pane/win.rs` (885 -> `src/desktop_pane/win/{mod,model,winapi,actions,tests}.rs`, 5 files; 5 tests) and `src/views_overview/cards.rs` (883 -> `src/views_overview/cards/{mod,window,account,recent}.rs`, 4 files). Checks: fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` 0; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 415.0 s.
- **Deep-module refactor wave (SP7 wave, 2026-12-21):** the eight next backlog refactors split into deep modules with the same public API paths, tests, comments and no behavior change: `src/autonomy/runtime.rs` (1032 lines -> `src/autonomy/runtime/{mod,limits,goal,status,control,digest,commands}.rs`, 7 files), `src/peers.rs` (1023 -> `src/peers/{mod,crypto,auth,store,tests}.rs`, 5 files; 13 tests), `src/app/tick.rs` (1023 -> `src/app/tick/{mod,commands,scan,terms,peers,finish,bounds}.rs`, 7 files; `tick` now calls phase helpers in the old order), `src/account_limits.rs` (1020 -> `src/account_limits/{mod,limits,cli,desktop,tests}.rs`, 5 files; 14 tests), `src/views_deck/terminal.rs` (992 -> `src/views_deck/terminal/{mod,render,login,select,keys,view}.rs`, 6 files), `src/views_deck/panels_message.rs` (987 -> `src/views_deck/panels_message/{mod,chips,compare,compose,notice,conversation,templates}.rs`, 7 files; six block helpers in the old order), `src/control/remote.rs` (982 -> `src/control/remote/{mod,fleet,messages,bus,state,actions}.rs`, 6 files) and `src/desktop.rs` (977 -> `src/desktop/{mod,types,home,db,chats,tests}.rs`, 6 files; 5 tests). Checks: fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` 0; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 397.3 s.
- **Deep-module refactor wave (SP6 wave, 2026-12-21):** the eight next backlog refactors split into deep modules with the same public API paths, tests, comments and no behavior change: `src/control/mod.rs` (1605 lines -> root 86 + `control/{types,state,delivery,helper,runtime}.rs`, 6 files), `src/control/tasks.rs` (1280 -> `src/control/tasks/{mod,add,flow,workers,sync,verify}.rs`, 6 files), `src/app/render.rs` (1235 -> `src/app/render/{mod,bell,palette,topbar,rail}.rs`, 5 files), `src/views_code/render.rs` (1134 -> `src/views_code/render/{mod,files,changes}.rs`, 3 files), `src/app/queues.rs` (1106 -> `src/app/queues/{mod,inject,commands,edit}.rs`, 4 files), `src/workbench.rs` (1093 -> `src/workbench/{mod,groups,hover,projects,tests}.rs`, 5 files; 10 tests stay `workbench::tests::*`), `src/views_fleet/render.rs` (1082 -> `src/views_fleet/render/{mod,offline,desktop,machine}.rs`, 4 files) and `src/msg_cli/dispatch.rs` (1067 -> `src/msg_cli/dispatch/{mod,messaging,setup,brain}.rs`, 4 files). A runner restart cancelled the `msg_cli.dispatch` card after it wrote its files; the integrator fixed the 14 `&env` borrow mismatches in the match arms. Checks: fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` 0; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 406.0 s.
- **SP5 polish (2026-12-21):** audit of `53260fd` fixes: two `→` characters restored in `src/control/messages/send.rs` and `threads.rs` (mojibake from a cp1252 split script); `scripts/e2e.sh` `shot_region_once` no longer passes `-o HEADLESS-1` with `-g` (this grim ignored the geometry, so the SP5 bell "region crop" PNGs were full 1280x720 shots; real crops are now `33926 -> 17885 -> 33926` bytes); `#[cfg_attr(not(windows), allow(unused_imports))]` on `pub use windows::*;` in `src/computer/mod.rs`; TASKS SP5 rows corrected (literal parity for `messages`, relative literal counts, SP5-1 visibility wording) and stale single-file paths updated in PROJECT-CONTEXT, COMPUTER-USE, NATIVE-TOOLS, ACCOUNT-GUARDRAILS and WINDOWS-PORT. Checks: fmt/clippy clean (Windows + WSL), `cargo test --bin buffdeck` 676/0/7, `cargo build` 0, WSL `./scripts/e2e.sh all` 31/31 in 427.7 s.
- **Deep-module refactor wave (SP5 wave, 2026-12-21):** the seven next backlog files split into root modules plus focused submodules with the same public API paths, tests, comments and no behavior change: `src/control/messages.rs` (1827 lines -> root + `messages/{lifecycle,send,reply,threads,retry}.rs`, 6 files), `src/control/http.rs` (1627 -> root + `http/{request,response,client,routes_local,routes_chat,routes_bus,routes_state,routes_build}.rs`, 9 files), `src/app/mod.rs` (1526 -> root + `app/{consts,nav,prefs,msg_types,live,view,boot}.rs`, 8 files), `src/providers/mod.rs` (1400 -> root + `providers/{consts,ids,presets,caps,slots,launch,tests}.rs`, 8 files; 13 tests stay `providers::tests::*`), `src/views_messages.rs` (1206 -> `src/views_messages/{mod,rows,state,render,detail}.rs`, 5 files), `src/computer.rs` (1139 -> `src/computer/{mod,types,encoding,caps,windows,screenshot,input,tests}.rs`, 8 files; 11 tests) and `src/views_terminal.rs` (1104 -> root + `views_terminal/{model,actions,tick,render,tests}.rs`, 6 files; 3 tests). Integrator fixes: `QueueRowState`/`QueueEditorSnapshot` fields `pub(super)` in `src/app/view.rs`; `#[allow(unused_imports)]` on `pub use windows::*` in `src/computer/mod.rs` for the Linux build. e2e harness: the `desktop` bell toggle check now compares a grim crop of the top-right panel region (`860,92 400x160`) instead of the whole shot: the flat NOTIFICATIONS panel compresses about 12 KB smaller than the card content it covers, so a top-bar toast or late card update cannot make the retry click re-open the panel (new `png_size`, `shot_region_once`, `take_region`, `click_region_open_round`, `click_region_close_round`; `click_shot_back_round` removed). Slow-start hardening from a loaded run: `threads` ask/followup timeouts 30 s, `restart` retries only the `unknown target 'a1'` answer before the kill, `link` polls up to 8 s for the outbox clear after the peer shows the note, `clicks` HISTORY waits for a drawn first frame before the rail click, `click_screen_round` waits 5 s for the debounced screen. Checks: `cargo fmt --check`, `cargo check --all-targets` and `cargo clippy --all-targets -- -D warnings` clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; Windows smoke 13/0/0; Windows e2e 15/0/0; `bash -n scripts/e2e.sh` exit 0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 390.4 s.
- **E2E click and capture reliability (E2E-CLICK, 2026-12-21):** `scripts/e2e.sh` only. `vptr` now runs as a persistent `serve` helper (one virtual pointer per sway and size; `ensure_vptr`/`vptr_send`/`stop_vptr` over FIFOs on fd 8/9, stopped by `start_sway`/`stop_all_procs`), so the app keeps one `wl_pointer` and button events are not dropped when a per-click virtual pointer is created and destroyed faster than the app handles the seat capabilities (the cause of clicks failing in one suite after another in a long `all` run; the one-shot `vptr X Y [move]` form stays). `take_shot` now waits up to about 15 s (60 x 0.25 s) for a drawn PNG of at least `min_bytes` (default 10000; `studio` passes 12000) instead of 6 x 0.25 s at 4000, which covers slow first frames such as VISUAL OVERVIEW. New retry helpers `png_delta`, `click_screen_round`, `click_shot_round` (up to 6 polls for a changed capture) and `click_shot_back_round` (toggle close back within 4000 bytes of the closed baseline) drive the previously raw clicks: `ui` AUTO-IMPORT, `desktop` bell open/close (delta-checked so a slow repaint cannot flip the toggle twice and leave the NOTIFICATIONS panel over HISTORY) and HISTORY/DECK/feed-row clicks, `clicks` brain-dialog CLOSE and FLEET, first HOLD (the SKIP fallback is replaced by 4 `clicks_hold_round` rounds), DECK rail, FIND HISTORY rail, MORE poll and NIGHT MODE poll, `code` CHANGES/RUN/WORKTREES/MCP tabs, MCP ADD/CONFIRM ADD/REMOVE/CONFIRM REMOVE and TERMINAL tab, `build` TASKS details and `studio` Ask hosted helper/Freebuff clicks. Checks: `bash -n scripts/e2e.sh` exit 0; WSL `desktop` PASS 27.3 s and 24.2 s, `code` 27.1 s, `clicks` 34.1 s, `ui` 57.4 s, `narrow` 20.7 s; full WSL `./scripts/e2e.sh all`: all 31 suites passed in 399.7 s (RC=0). No `src/` change; Windows e2e was not re-run.
- **Deep-module refactor wave (SP4 wave, 2026-12-21):** third-pass split of the two render shells that SP3 left as orchestrators, with the same public API, tests and comments (no behavior change): `src/views_chat/` (11 -> 12 files; `render.rs` 145 -> 77 lines + new `status.rs` with `pub(super) struct ChatFrame` and `pub(super) fn chat_frame`; `ChatSendPlan` and `chat_send_plan` moved verbatim from `mod.rs` to `send.rs` and re-exported with `#[allow(unused_imports)] pub use send::{ChatSendPlan, chat_send_plan};`, so `views_chat::ChatSendPlan` and `chat_send_plan` keep their paths; `tests.rs` unchanged, 1 test), `src/views_a2a/` (12 -> 13 files; `render.rs` 133 -> 120 lines + new `select.rs` with `pub(super) fn a2a_select_thread`; CRLF kept in `mod.rs`/`render.rs`; 0 tests). Checks: `cargo fmt --check`, `cargo check --all-targets` and `cargo clippy --all-targets -- -D warnings` clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; WSL `./scripts/e2e.sh all`: all 31 suites passed in 407.7 s.
- **Visual Windows GUI check (WIN-VISUAL, 2026-12-21):** `scripts/e2e-windows.ps1 -ShotDir <dir>` saves PNG captures of the real temp-home windows (pure .NET `SavePng`, PowerShell 5.1 and 7): CODE with the TERMINAL shell, the ProjMap window, WORKBENCH (1280x800) and CONFIG scrolled to the WORKFLOW pills (two extra short launches; posted wheel messages scroll the test window only, not the real cursor). The four captures (`docs/screenshots/windows-{workbench,code,config,projmap}.png`) were viewed. The look found one bug: on CONFIG the FAIR USE warning paragraph, the FREEBUFF AUTOMATION note and the roles footer were cut off at the right edge; `src/views_accounts.rs` now gives those text rows `.flex_1().min_w_0()` so they wrap. Checks: Windows e2e 15 passed, 0 failed, 0 skipped on PowerShell 5.1 and 7; `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` exit 0; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; WSL `./scripts/e2e.sh providers` and `clicks` pass (full WSL `all` not re-run).
- **Deep-module refactor wave (SP3 wave, 2026-12-21):** second-pass splits inside the SP2 module directories with the same public API, ids, labels, tests and comments (no behavior change): `src/views_a2a/` (7 -> 12 files; `render.rs` 914 -> 133 lines as orchestrator only, plus `header.rs`, `compose.rs`, `list.rs`, `detail.rs`, `thread_rows.rs`; `thread.rs` 388 -> 281), `src/views_chat/` (7 -> 11 files; `render.rs` 949 -> 145 lines, plus `top_bar.rs`, `timeline.rs`, `composer.rs`, `empty.rs`; 1 test), `src/snapshots/` (9 -> 13 files; `limits.rs`, `manifest.rs`, `diff.rs`, `restore.rs`; `types.rs` 210 -> 112, `finalize.rs` 222 -> 74, `undo.rs` 215 -> 173; 10 tests), `src/config/` (10 -> 12 files; `layout.rs`, `sanitize.rs`; `settings.rs` 247 -> 221, `store.rs` 193 -> 72; 15 tests), `src/views_prompts/` (8 -> 12 files; `tab_rows.rs`, `list_rows.rs`, `batch_rows.rs`, `recovery_actions.rs`; `tab_detail.rs` 351 -> 223, `list.rs` 288 -> 148, `batch_detail.rs` 241 -> 149, `actions.rs` 252 -> 141). String literals and `.id(...)` ids unchanged in all five directories; `cargo fmt --check`, `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings` clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `scripts/e2e-windows.ps1` 15 passed, 0 failed, 0 skipped on a fresh debug binary; WSL `./scripts/e2e.sh all` was not re-run (last clean run on the SP2 tree: 31 suites, 403.9 s).
- **Windows windowed e2e drawing check (WIN-E2E-DRAW, 2026-12-21):** `scripts/e2e-windows.ps1` now captures the real BuffDeck and ProjMap windows with `PrintWindow` (`PW_RENDERFULLCONTENT` into a top-down 32-bit DIB; pure GDI via `BdWin32.Capture`/`Analyze`/`SaveBmp`, no `System.Drawing`, so PowerShell 5.1 and 7 both work) and adds two checks: `window-draw` (the capture is exactly the BuffDeck window rect, at least 600x400, and its client area is not blank: at least 64 colors, 16 quantized colors and 5% pixels that differ from the dominant color) and `projmap-draw` (the same for the ProjMap window rect, at least 1000x600; skipped when `projmap-launch` is skipped). The checks retry while the first frame draws; captures are saved as 32-bit BMP files under the temp root with `-KeepTemp`. 15 checks total. Checks: PowerShell 5.1 and PowerShell 7 each 15 passed, 0 failed, 0 skipped, exit 0 (`window-draw` 1116x739, client 1100x700, 9009 colors, non-bg 52.4%; `projmap-draw` 1256x899, client 1240x860, 2210 colors, non-bg 46.0%); the saved captures were converted to PNG and viewed (real CODE screen and ProjMap all-projects screen). Limits: the windows were not looked at on screen live; the blank-capture failure path was not triggered by a real blank window.
- **E2E retry helper (E2E-RETRY, 2026-12-21):** `scripts/e2e.sh` now uses one `retry_until <tries> <delay_secs> <cmd> [args...]` helper (exit 0 wins, exit 1 sleeps `<delay_secs>` and retries, any other exit code stops at once and is returned as is, try number in `RETRY_TRY`) instead of separate retry and poll loops, with the same clicks, delays, try counts, state checks and failure messages. Converted: `take_shot` (6 x 0.25 s), `hover_until` (3 moves), the `wait_ctl` / `wait_ui_screen` / `wait_log_grep` / `wait_brain_status` / `wait_queue` / `wait_in_list` / `wait_worker_status` / `wait_window` poll helpers; `ui` screen capture retry (2 tries, fresh sway on the first blank) and PLAN/BUILD probes (4 tries each); `clicks` MORE->STATS rail (4), NIGHT MODE on/off (3 rounds x 10 polls), USE THIS SLOT (4), HOLD (4), LOG OUT (6), LOG OUT ALL (6); `code` diff click (4), preview server and log waits, OPEN IN BROWSER HTTP/HTTPS clicks (3 each), browser log waits; `workbench` provider-log wait, hover clear count polls and launcher evidence wait. Checks: `bash -n scripts/e2e.sh` exit 0; WSL `./scripts/e2e.sh clicks` PASS 35.7 s, `workbench` PASS 18.8 s, `code` PASS 28.4 s, `ui` PASS 54.6 s. Other suites were not re-run; `suite_scale` and `suite_autopilot` loops were left as they are.
- **Deep-module refactor wave (SP2 wave, 2026-12-21):** six more large modules split into focused submodules with the same public API, test names and comments (no behavior change): `src/views_a2a/` (`mod.rs`, `types.rs`, `style.rs`, `rows.rs`, `render.rs`, `thread.rs`, `actions.rs`), `src/views_chat/` (`mod.rs`, `mode.rs`, `send.rs`, `snapshots.rs`, `snapshot_panel.rs`, `render.rs`, `tests.rs`; 1 test), `src/snapshots/` (`mod.rs`, `types.rs`, `util.rs`, `git.rs`, `store.rs`, `capture.rs`, `finalize.rs`, `undo.rs`, `tests.rs`; 10 tests), `src/config/` (`mod.rs`, `tabs.rs`, `settings.rs`, `paths.rs`, `store.rs`, `identity.rs`, `cli.rs`, `profiles.rs`, `net.rs`, `tests.rs`; 15 tests), `src/views_prompts/` (`mod.rs`, `types.rs`, `actions.rs`, `render.rs`, `list.rs`, `detail.rs`, `tab_detail.rs`, `batch_detail.rs`), and `src/autopilot/` (`mod.rs`, `types.rs`, `store.rs`, `dispatch.rs`, `lifecycle.rs`, `verify.rs`, `prompt.rs`, `tests.rs`; 10 tests). Internal helpers shared by submodules are `pub(super)`. Checks: `cargo fmt --check`, `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings` clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `scripts/e2e-windows.ps1` 13 passed, 0 failed, 0 skipped; WSL `./scripts/e2e.sh all`: all 31 suites passed in 403.9 s.
- **Deep-module refactor wave (SP wave, 2026-12-21):** six large modules split into focused submodules with the same public API, test names and comments (no behavior change): `src/build/` (`mod.rs`, `types.rs`, `store.rs`, `tick.rs`, `report.rs`, `verify.rs`, `tests.rs`; 12 tests), `src/code/` (`mod.rs`, `types.rs`, `util.rs`, `tree.rs`, `search.rs`, `files.rs`, `git.rs`, `run.rs`, `worktree.rs`, `tests.rs`; 17 tests), `src/project/` (`mod.rs`, `create.rs`, `preflight.rs`, `projmap.rs`, `lan.rs`, `tests.rs`; 19 tests), `src/preview/` (`mod.rs`, `types.rs`, `url.rs`, `http.rs`, `local.rs`, `html.rs`, `load.rs`, `candidates.rs`, `tests.rs`; 10 tests), `src/a2a/` (`mod.rs`, `types.rs`, `parse.rs`, `hub.rs`, `read.rs`, `load.rs`, `cli.rs`, `work.rs`, `build_bridge.rs`, `tests.rs`; 8 tests), and `src/pty_session/` (`mod.rs`, `screen.rs`, `shell.rs`, `keys.rs`, `incognito.rs`, `session.rs`, `portable_tests.rs`, `win_probe.rs`, `tests.rs`; 15 tests). Internal helpers shared by submodules are `pub(super)`. Checks: `cargo fmt --check`, `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings` clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `scripts/e2e-windows.ps1` 13 passed, 0 failed, 0 skipped; WSL `./scripts/e2e.sh all`: all 31 suites passed in 402.0 s.
- **Windows tray icon option (2026-12-21):** `CONFIG → NOTIFICATIONS → TRAY ICON` (`Settings.notify_tray`, default off) keeps a BuffDeck icon in the Windows notification area for the whole run and shows each desktop notice as a balloon from that icon first (`src/tray/`: hidden `BuffDeckTray` window on its own thread, `Shell_NotifyIconW` NIM_ADD / NIM_MODIFY NIF_INFO / NIM_DELETE, stock application icon, tooltip with the notice count, click restores and raises BuffDeck, icon re-added after an Explorer restart); when the icon is off or not available, `notify::notify` uses the existing PowerShell toast → WinForms balloon helper. Settings reload after import and RESET ALL re-sync the icon; shutdown removes it. New debug hook `BUFFDECK_DEV_NOTIFY=1` sends one startup notice. `scripts/e2e-windows.ps1` adds `tray-icon` (hidden tray window, `Shell_NotifyIconGetRect` reports the icon in the notification area, log `[tray] icon added`), `tray-notice` (`dev notify evidence: sent tray=true`, `[tray] balloon shown ok=true`) and requires `[tray] icon removed` + tray window gone at shutdown (13 checks: PowerShell 5.1 and 7, 13 passed, 0 failed, 0 skipped). Unit tests: 4 tray helper tests + one real shell round trip; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored. Not checked: the balloon and the toggle button by eye/mouse (the option was seeded in settings), the toast path.
- **Windows windowed e2e (2026-12-21):** new `scripts/e2e-windows.ps1` (PowerShell 5.1 and 7) launches the real debug `buffdeck.exe` window with temp `BUFFDECK_HOME`/`BUFFDECK_DESKTOP_HOME`/`HOME` and covers what `scripts/smoke-windows.ps1` cannot: visible `BuffDeck` window (handle, title, size), `instance.lock` PID, loopback control route (`buffdeck msg targets`), temp-home files, single-instance lock (second launch exits 0 in 0.1 s with `BuffDeck is already running (pid N)`, logged; first window and lock stay), CODE TERMINAL shell (default Windows pick `cmd.exe` in the temp project folder runs `echo shell-ok & exit`; screen text shows `shell-ok`, exit 0), ProjMap launch through the app's `/ctl/open-projmap` route (`msg projmap` -> `Opened ProjMap.`, visible `ProjMap` window 1256x899) and focus (second call -> `ProjMap is already open.`, one process), and shutdown (WM_CLOSE on the window -> exit 0 in 0.3 s, log has `BuffDeck shutting down` + `BuffDeck stopped`, `instance.lock` and `ctl.env` removed, `ui_state.json` saved). 11 checks: 11 passed, 0 failed, 0 skipped on PowerShell 5.1 and 7; no leftover processes or temp folders. Audit fix: `USERPROFILE`/`APPDATA`/`LOCALAPPDATA`/`FREEBUFF_DESKTOP_STATE_PATH` under the temp root (so `projmap-win` never reads the real Freebuff Desktop state), strict `ProjMap is already open.` focus message, `ui_state.json` rewrite check, temp setup inside `try`, tree kill in cleanup; rerun PowerShell 5.1 11/0/0 and 7 11/0/0. Not covered: mouse/keyboard clicks, pixel screenshots or a look at the screens by eye, the GUI MAP button (same `open_projmap` as the route), tray icon, real toast, live model calls, GitHub Actions.
- **BR wave (2026-12-20):** deep-module refactors of five more large modules with the same public API, test names and comments: `src/brain.rs` -> `src/brain/` (8 files), `src/views_history.rs` -> `src/views_history/` (7 files), `src/views_overview.rs` -> `src/views_overview/` (4 files), `src/views_fleet.rs` -> `src/views_fleet/` (6 files), `src/history.rs` -> `src/history/` (8 files). e2e polish: `clicks` NIGHT MODE, USE THIS SLOT and second HOLD clicks retry with state checks, `autopilot` polls `night status` up to 2.4 s for the schedule, `scale` gets a third fresh-sway attempt, `workbench` hover checks retry (`hover_until`). Checks: fmt/check/clippy clean on Windows and in WSL; `cargo test --bin buffdeck` 671/0/7 twice; smoke 13/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 400.1 s. Audit fix: `src/history/` internal helpers narrowed to `pub(super)` (only the old public API is re-exported) and the `clicks` NIGHT MODE poll lengthened. Limits: Windows GUI not viewed, no real desktop input or live model call, GitHub Actions not run.
- **AR wave (2026-12-20):** deep-module refactors of five large modules with the same public API and test names: `src/control.rs` -> `src/control/` (13 files), `src/app.rs` -> `src/app/` (18 files), `src/views_code.rs` -> `src/views_code/` (8 files), `src/views_workbench.rs` -> `src/views_workbench/` (8 files), `src/desktop_pane.rs` -> `src/desktop_pane/` (6 files). Two flaky tests fixed: `reports_in_dir` caches on the sorted report file list with length + mtime (NTFS updates a directory mtime lazily), and `TextCache` retries transient non-`NotFound` read errors with a short backoff (Windows refuses a read while a writer renames over the file). `projmap-win/target/` is ignored. Checks: fmt/check/clippy clean on Windows and in WSL; `cargo test --bin buffdeck` 671/0/7 three times in a row; smoke 13/0/0; WSL `./scripts/e2e.sh all` 31/31 in 429.9 s. Audit fix: restored 25 doc-comment blocks in `src/views_workbench/` dropped by its split and updated stale README flake notes. Limits: Windows GUI not viewed, no real desktop input or live model call, GitHub Actions not run.
- **RF wave (2026-12-20):** deep-module refactors + e2e reliability. **Splits (same public API, same test counts, no behavior change):** `src/msg_cli.rs` -> `src/msg_cli/` (17 files: `mod.rs`, `dispatch.rs`, `common.rs`, `help.rs`, `autonomy.rs`, `bus.rs`, `queue.rs`, `task.rs`, `worker.rs`, `code.rs`, `build.rs`, `tool.rs`, `mesh.rs`, `mail.rs`, `workflow.rs`, `flow.rs`, `team.rs`; `msg_cli::` 24 tests), `src/views_deck.rs` -> `src/views_deck/` (11 files: `mod.rs`, `banners.rs`, `topbar.rs`, `dialogs.rs`, `terminal.rs`, `launcher.rs`, `sidebar.rs`, `panels_queue.rs`, `panels_message.rs`, `panels_live.rs`, `actions.rs`; 5 public paths kept), `src/views_settings.rs` -> `src/views_settings/` (11 files: `mod.rs`, `engine.rs`, `cards.rs`, `fleet.rs`, `appearance.rs`, `about.rs`, `catalog.rs`, `templates.rs`, `budgets.rs`, `rules.rs`, `backup.rs`; 1 test), `src/autonomy.rs` -> `src/autonomy/` (10 files: `mod.rs`, `schedule.rs`, `limits.rs`, `runtime.rs`, `board.rs`, `remote.rs`, `view.rs`, `digest.rs`, `recovery.rs`, `tests.rs`; 18 tests, `autonomy::tests::` names unchanged). **E2E harness:** `scripts/e2e.sh` `ui` PLAN/BUILD gate is confirmed by refused/allowed `build create` probes with bounded click retries (screenshots only non-blank/diff, wrapped-prompt wait 20 s), `ui` retries a blank screen capture once with a fresh sway and a relaunched app, `clicks` MORE->STATS and LOG OUT clicks retry with state checks, `scale` gives every screen a fresh sway and retries a dead/blank capture. **Checks:** `cargo fmt --check` clean, `cargo check --all-targets` zero warnings, `cargo clippy --all-targets -- -D warnings` exit 0 on Windows and in WSL, `cargo test --bin buffdeck` 671 passed, 0 failed, 7 ignored (678 total), smoke 13/13; WSL `ui` (53.5 s, 53.7 s, 53.6 s), `clicks` (42.5 s, 42.1 s, 42.0 s) and `scale` (12.6 s, 12.5 s, 12.3 s) each passed at least twice; full WSL `./scripts/e2e.sh all` run A 30/31 in 428.1 s (only `code` diff-view click flaked, passed alone in 28.7 s) and run B 30/31 in 405.5 s (only `ui` visual blank frame flaked, passed alone in 53.6 s, then fixed). Two earlier full runs after the RF changes were 30/31 each (one timing flake each, passed alone); the polish pass gave a clean 31/31 run. Audit and polish fixes: `msg_cli/mod.rs` doc, dead `views_deck` `TermSel` re-export removed, `ui` sway kill on retry (passed 53.9 s), `code` diff-click retry and OPEN IN BROWSER HTTP/HTTPS click retries (passed 28.7 s), `clicks` LOG OUT ALL single-click loop and a state-checked MORE->STATS rail loop (passed 40.0 s). Clean WSL `./scripts/e2e.sh all` after the polish pass: **all 31 suites passed in 400.5 s**. Post-polish audit fix: `control.rs::tests::autonomy_commands_queue_and_status_round_trip` now uses `lock_env()` + a temp `BUFFDECK_HOME` (it wrote `ctl.env` into the real home and flaked `agent_mesh`/`report_history`; `cargo test --bin buffdeck` then passed 3 times in a row, 671/0/7 each). Limits: Windows GUI not viewed, no real desktop input or live model call, GitHub Actions not run.
- **PW wave (2026-12-20):** native Windows toast with balloon fallback, provider hover card, toolcall split, smoke 13 checks, CI Node/Flowkit tests, fmt/clippy parity. **Notifications:** `src/notify.rs` `windows_notify_script` now tries a native Windows toast first (WinRT `Windows.UI.Notifications`, `ToastText02` XML with escaped title/body, PowerShell AppId, hex env vars, `-EncodedCommand`, 9 s kill, background thread) and falls back to the hidden WinForms balloon when any toast step throws; `BD_NOTIFY_DRY=1` builds the XML and notifier without calling `Show` and prints `toast-ok`/`toast-fail:<reason>` (this PC: PowerShell 5.1 `toast-ok`, pwsh 7 `toast-fail:Unable to find type ...`). **Hover:** `src/workbench.rs`/`src/views_workbench.rs` add the per-slot provider hover card (`provider_hover_key`, `provider_hover_card` with STATUS/ROLE/MODEL/CAPS lines, `wb_hover_provider`, `provider:<idx>` hover keys kept across renders) on the wide `PROVIDERS` rows and the narrow `wb-narrow-prov-<idx>` chips; one `wb_provider_row` helper feeds the wide list, the narrow chips, visibility, and hover; narrow provider cards are bottom-anchored (`wb_hover_card_bottom`) so the card never covers the hovered chip; `workbench` e2e adds `wb-hover-prov`/`wb-hover-prov-clear` and `wb-hover-narrow-prov`/`wb-hover-narrow-prov-clear` (narrow `hover-prov-420x800.png` viewed). **Split:** `src/toolcall.rs` is now `src/toolcall/{mod,tools,tests}.rs` with the same public API (`ToolTransport` alias). **Smoke:** `scripts/smoke-windows.ps1` adds `workflow-cli`, `tool-cli`, `tool-help`, `computer-cli` = 13 passed, 0 failed on PowerShell 5.1 and 7. **CI:** `.github/workflows/ci.yml` adds Node 22 and `hosted/providers.test.mjs`, `hosted/tool_agent.test.mjs`, `flowkit/test_flow.py` steps to the `ci` and `windows` jobs. **Integrator:** `cargo fmt --check` clean; `cargo clippy --all-targets -- -D warnings` exit 0 on Windows (48 warnings fixed) and in WSL (clippy component added; one Linux-only `needless_return` in `computer.rs` fixed); Linux `cargo check --all-targets` zero warnings (`cfg_attr(not(windows), allow(dead_code))` on Windows-only helpers, `#[allow(unused_mut)]` in `flowkit::hidden_command`); `snapshots.rs` permission helpers fixed for Unix after clippy auto-fix; `clicks` e2e brain-dialog CLOSE point updated to (920, 566). **Audit fixes:** `notify_windows` clears an inherited `BD_NOTIFY_DRY`, the hex decode is wrapped so bad env hex cannot skip the balloon fallback, and `windows_toast_dry_run_reaches_winrt_without_showing` runs the real hidden PowerShell dry run in unit tests (`notify::` 6); narrow provider hover + bottom-anchored card; `wb_provider_row` dedupe; `seq 1 15` autopilot retry; doc IDs cleaned up. Tests: `workbench::` 13, `toolcall::` 13, node 6 + 9, flowkit 31 OK; full Windows suite 671 passed, 0 failed, 7 ignored (678 total; earlier full runs hit timing flakes in report_history, plus once concurrent_reads_stay_consistent; both pass alone). WSL `./scripts/e2e.sh all`: pre-audit run all 31 suites passed in 403.7s; clean run after audit fixes 30/31 passed in 412.8s with only the timing-flaky `ui` PLAN-mode check failing (`ui` passed alone right after, 53.9s; `workbench` passed with the wide and narrow hover checks; a run under a concurrent Windows rebuild gave 26/31 and all five passed alone). Limits: no real toast shown; GitHub Actions not run.
- **Vision screenshots in the native tool loop (VISION-1, 2026-12-20):** with `--allow-computer`, a `computer_screenshot` PNG is now attached to the model request as an `image_url` data URL (`src/toolcall.rs`: `screenshot_attachment` checks the 2,000,000-byte limit and PNG header; `trim_old_images` keeps only the newest 2 images per request and replaces older ones with `[earlier screenshot omitted]`; images go after all tool results of a step; a short note is sent when a file cannot be attached). `hosted/tool_agent.mjs` adds `supportsVision` (architecture modalities, capability flags, `vision` in supported parameters), `pickFreeToolModel(catalog, needVision)`, `hasImageContent`, and pure `limitImages`: an empty `--model` with computer use prefers a zero-price vision+tool model (text tool fallback only before a screenshot exists), an image in the conversation requires a vision-capable free model, an explicit free model with no image input is refused once a screenshot is attached, and BYOK endpoints pass images through. Oversized PNGs on Windows are downscaled with hidden PowerShell (`screenshot_attachment` → `fit_screenshot` → `computer::shrink_png` / `WINDOWS_SHRINK_SCRIPT`, System.Drawing, scales 0.75 to 0.15) until they fit; a file that still does not fit gets a short note. `src/computer.rs` exports `base64`; `buffdeck-msg tool help` and `tool run` usage now state that `--allow-computer` sends screenshots to the model provider. Tests: `toolcall::` 13 (+3, including a `node_transport` round trip through the embedded Node runner against a local fake server), `computer::` 11 on Windows (+2: shrink script check and a synthetic 64x32 → 32x16 resize with real hidden PowerShell), `node --test hosted/tool_agent.test.mjs` 9 (+2). Full suite: 667 passed, 1 failed (pre-existing timing-flaky `build::tests::report_history_lists_old_finished_builds_and_cache_sees_new_files`, passes alone), 7 ignored. Limit: no live vision model call or real screen capture was run; whether a free model accepts images is decided from catalog metadata; Linux has no downscale step.
- **Windows port + ProjMap on Windows (K wave, 2026-12-20):** BuffDeck now runs on Windows (all 20 gaps in `docs/WINDOWS-PORT.md` handled; §8 records per-gap status). **Paths:** `platform::strip_win_prefix` applied to canonical paths in `src/build.rs`, `src/code.rs` (preview, edit, git context, worktree list/create/remove) and `src/control.rs` (goal/build paths); `read_preview` checks folder/missing before canonicalize. **Terminal:** `src/pty_session.rs` picks `BUFFDECK_SHELL` > `%COMSPEC%` (`cmd.exe`) > `pwsh.exe` > `powershell.exe` > `cmd.exe`, never passes `-l`, passes `-NoLogo` for PowerShell, encodes ConPTY keys (pure tests for Enter/Esc/Tab/Backspace/Ctrl+C/arrows); TERMINAL tab label shows the shell basename. **CLI discovery:** `config::cli_bin` Windows order (`BUFFDECK_CLI_BIN`, `~/.config/manicode/freebuff.exe`, PATH `freebuff.exe`, `%LOCALAPPDATA%\Programs\freebuff\freebuff.exe`, `%APPDATA%\npm\freebuff.cmd`, fallback exe) and `config::cli_invocation` launches `.cmd/.bat` through `cmd.exe /C` (used by PTY spawn, `checks::cli_version`, `cli_release::detect_version`). **Desktop data:** `desktop_home_in` also checks `%APPDATA%\freebuff-desktop`. **ProjMap:** `src/project.rs` discovers `BUFFDECK_PROJMAP_BIN`/`PROJMAP_BIN`, PATH `projmap.exe`, next to `buffdeck.exe`, the repo layout, and `Projects/projmap{,-win}/target/{release,debug}`; `projmap_running_pids` parses hidden `tasklist /FI "IMAGENAME eq projmap.exe" /FO CSV /NH`; `focus_projmap_window` uses `EnumWindows` + hidden PowerShell `AppActivate` fallback; `spawn_projmap` uses `config::home_dir()` + `DETACHED_PROCESS`; `projmap-win/src/projects.rs` fixture fixed with `serde_json::json!`; `projmap-win/README.md` added. **Services:** `platform::terminate_pid` runs hidden `taskkill /PID`; `notify.rs` adds a hidden PowerShell WinForms `NotifyIcon` balloon after `BUFFDECK_NOTIFY_CMD` (hex env vars, `-EncodedCommand`, 9 s kill, background thread); `worker_queue::pid_alive` non-Unix uses `instance::pid_running`; `history::pid_is_freebuff_cli` Windows branch uses `OpenProcess` + `QueryFullProcessImageNameW` then cached CIM `CommandLine` with pure matchers (never matches `buffdeck.exe`); `night.rs` Windows sleep inhibit runs hidden PowerShell looping `SetThreadExecutionState(0x80000001)` while BuffDeck lives. **Ops:** `app.rs` `do_install_cli` Windows branch runs hidden `npm install -g freebuff` (180 s) when npm is on PATH, else shows "Install Freebuff CLI with npm: npm install -g freebuff (Node 22+ required), then check again."; `checks.rs` checks `buffdeck-msg.cmd/.exe/.ps1`, names `<home>/bin` on Windows, and parses hidden `cmd /C ver` to `Windows 11 (10.0.26100)` (build ≥ 22000) or Windows 10; `control.rs` helper wrapper is a label-based CRLF `cmd_wrapper_script` in `<buffdeck_home>/bin/buffdeck-msg.cmd`. **UI:** `widgets.rs` uses `Segoe UI` / `Cascadia Mono` on Windows (Linux fonts unchanged). **Smoke:** `scripts/smoke-windows.ps1` (PS 5.1/7, temp homes) runs 9 headless checks (exe-exists, version, msg help, doctor, fleet-json, goal JSON, flow status, desktop-pane status, temp-home isolation). Tests: `build::` 12, `code::` 16, `control::` 53, `scan::` 5, `night::` 9, `preview::` 10, `project::` 15, `portable_tests` 5, `config::` 13, `desktop::` 5, `platform::` 3, `notify::` 4, `worker_queue::` 9, `history::` 18, `checks::` 4, `installer_tests` 2, `widgets::` 1, `handoff::` 6; full Windows `cargo test --bin buffdeck` = 661 passed, 0 failed, 7 ignored; `cargo check --all-targets` exit 0 (2 pre-existing `snapshots.rs` warnings); `projmap-win` 23 passed; smoke script 9 passed, 0 failed. Docs: README Windows setup, AGENTS, TASKS K1–K10, docs/WINDOWS-PORT.md §8, docs/CROSS-PC.md, docs/KANBAN.md. Limits: Windows GUI was not viewed by eye; real ConPTY tab, ProjMap launch/focus, notifications, taskkill, live external CLI detection, night power-state effect, and a real `npm install` were not observed; tray icon/native toasts remain backlog.
- **Native tool calling + computer-use bridge (K wave, 2026-12-20):** new `src/toolcall.rs` (OpenAI-compatible `tools`/`tool_calls` loop; 9 tools: always-on `read_file`, `list_dir`, `search_files`, `git_status`, `git_diff`, gated `write_file` (`--allow-write`), `run_command` (`--allow-shell`), `computer_screenshot`/`computer_action` (`--allow-computer`); project path sandbox rejects absolute paths, `..` escapes, symlink escapes and `.git` writes; `max_steps` 6, tool output 8000 chars, 2048 `max_tokens` clamp 256–4096, 60 s tool timeout, 120 s model-call wall timeout; `node_transport`/`run_agent` embed `hosted/tool_agent.mjs`), new `src/computer.rs` (screenshot PNG under `<buffdeck-home>/computer/` with dimensions from the PNG header, one `click`/`doubleclick`/`move`/`scroll`/`type`/`key` action; Windows hidden PowerShell with WinForms `CopyFromScreen`/`SendKeys` and user32 P/Invoke, text/coords via hex env vars and `-EncodedCommand`; Linux `grim`/`scrot`/`gnome-screenshot` + `ydotool`/`wtype`; `BUFFDECK_SCREENSHOT_CMD`/`BUFFDECK_INPUT_CMD` test overrides), new `hosted/tool_agent.mjs` (standalone Node 22: mirrors Studio's zero-price rule on the Kilo AI Gateway, auto-picks the first free model with tool support, 2 retries on 429/5xx with 800/1600 ms backoff, 60 s chat timeout, BYOK `--base-url` plus inherited `BUFFDECK_TOOL_API_KEY`), `src/main.rs` adds `mod computer; mod toolcall;`, and `src/msg_cli.rs` adds `buffdeck-msg tool list|run [--project DIR] [--model M] [--base-url URL] [--max-steps N] [--allow-write] [--allow-shell] [--allow-computer] [--json] <task...>` and `buffdeck-msg computer status|screenshot|click X Y|doubleclick X Y|move X Y|scroll X Y DY|type TEXT|key COMBO` (both work with BuffDeck closed; `--json` result `{ok, final_text, steps, tool_log}`). New `docs/NATIVE-TOOLS.md`, tests `toolcall::` 10, `computer::` 9, `msg_cli::` 22, `node --test hosted/tool_agent.test.mjs` 7. Limits at K7 (vision attachments added in VISION-1 above): text-only models got a screenshot path + dimensions + bytes, not pixels; no live model call or real screenshot/input was run; gates default to read-only.
- **Workflow presets + capabilities (K wave, 2026-12-20):** `src/providers/mod.rs` adds `WorkflowPreset` (`freebuff_center` default, `desktop_models`, `desktop_cli_same_account`), `WORKFLOW_PRESETS`, `as_str`/`parse`/`label`/`description`, `ProviderCaps` + `capabilities(id)` (Kilo and Local BYOK support the native tool loop and opt-in computer-use; provider CLIs are interactive only; Freebuff Desktop is interactive/freebuff), `role_order(preset, role)`, `target_for_role_for` (old `target_for_role` delegates to `freebuff_center`), `freebuff_account_warning_for` (same-account preset: 1 CLI + 1 Desktop no warning, >1 CLI still warns, 2 Desktop always warns), `preset_summary`, `capabilities_line`, `isolated_env_vars` (Windows adds `APPDATA`/`LOCALAPPDATA`/`USERPROFILE` under `<buffdeck_home>/providers/<alias>/win/{roaming,local,home}`). `src/config.rs` adds `Settings.workflow_preset`; `src/views_accounts.rs` adds the CONFIG → PROVIDERS → WORKFLOW selector (three pills, summary + capability line, preset-aware role and warning lines, `set_workflow_preset`); `src/worker_queue.rs` adds `resolve_target_for` and `pick_auto_worker_for` honoring the preset, wired into autonomy, brain, control, app, phone and WORKBENCH worker delivery; `buffdeck-msg workflow status [--json]` and `set <preset>` work with BuffDeck closed. Hard caps stay 1 Freebuff CLI + 1 Desktop, 2 Desktop never, Freebuff human-started only. New `docs/WORKFLOW-PRESETS.md`; tests `providers::` 13, `config::` 14 (1 ignored), `workflow_preset` 2, `workflow_cli_tests` 2. Limits: the CONFIG selector UI was compile-checked and unit-tested, not viewed.
- **Flowkit video completion (K wave, 2026-12-20):** Flowkit now covers the rest of the video workflow. New 10th step `arch` (`buffdeck-msg flow prompt arch [--idea SCOPE] [--json]`, WORKFLOW card **ARCH** button, `flow-arch` palette action; ACTIONS is 50) with a new `flowkit/skills/improve-architecture/SKILL.md` (deep modules: find shallow modules, tests at the seam, one refactor per PR, daily scheduled review loop that opens a small PR only after human approval) and new templates `ARCH-REVIEW.md` and `PR.md` (visual summary, execution evidence table with commands/exit codes/test counts, merge danger, rollback, human review note). The review step now requires automated checks first and a PR-ready body; implement/implement-spec/to-tickets add context hygiene (smart zone about 150k tokens, exploration in subagents/separate sessions, new session when context is full, tickets sized to one session budget) and the effort policy. `flowkit/flow.py` installs 9 skills; `src/flowkit.rs` has 10 `FLOW_STEPS` (`arch` last) and 23 `KIT_FILES`; `src/views_workbench.rs` handles `arch` in `flow_action_args` and renders the ARCH button; `docs/WORKFLOW.md` adds a video workflow map. Kit tests `python flowkit/test_flow.py` = 31 OK; Rust `flowkit::` 7, `flow_action` 4, `actions::` 9; WSL `./scripts/e2e.sh flow` PASS 8.4 s (6 checks). Limits: ARCH button/card text and kit-only docs were unit-tested/compile-checked, and the WSL screenshot was not retaken after the button was added.
- **Cost pass: Studio caps, Node lookup, effort detail (K wave, 2026-12-20):** `src/effort.rs` policy now names the deep tasks: high only for research, debugging, performance, verification (medium default + code exploration, max/ultra reserved); all helper names and key phrases kept. `src/studio.rs` adds cross-platform `pick_node`/`node_command` (Windows Program Files `node.exe`, then x86, else `node`; non-Windows keeps the `/mnt/c` check), `trim_history` (last 8 turns, 4000 chars per turn, 24,000 chars total, newest turn always kept) before every request, and token caps 2048 for chat / 3072 for the review pass (2-arg `request` wrapper stays at 2048). `hosted/providers.mjs` exports `trimMessages`, `tokenCap`, `MAX_TOKENS_DEFAULT` 2048 and `MAX_TOKENS_CEILING` 4096; `ask(index, messages, stop, progress, opts)` trims and caps tokens (4-arg callers unchanged). New `docs/COST.md` (app-wide policy: effort levels, zero-price first, hard caps, where costs show); `docs/USING-PROVIDERS.md` effort section updated. Tests: `studio::` 8 (2 ignored), `effort::` 5, `node --test hosted/providers.test.mjs` 6. Limits: no live Studio inference or Node spawn from Rust tests.
- **Flowkit workflow (2026-12-20):** the AI coding loop from the Matt Pocock video (grill with docs → glossary + ADRs → spec → tickets → implement each ticket in a fresh session in its own git worktree → two-axis review → retro) is now a separate, standalone kit in `flowkit/`: a Python 3 stdlib CLI (`flow.py`, launchers `flow`/`flow.cmd`) with `init`, `install`, `status`, `glossary`, `adr`, `spec`, `tickets`, `ticket`, `prompt`, `implement`, and `worktree` commands; eight skills and eight templates; 30 unit tests in `flowkit/test_flow.py`; its own README. The kit writes `GLOSSARY.md`, `docs/adr/`, `docs/specs/`, `docs/tickets/<feature>/`, `docs/reviews/`, `docs/retros/`, `docs/CODING_STANDARDS.md`, an `AGENTS.md` Flowkit block, and `.agents/skills/flow-*/SKILL.md` in the target project. `implement` checks the ticket's `Blocked by` frontier, creates or reuses a git worktree on branch `flow/<feature>-<NN>` under `$FLOWKIT_HOME/worktrees` (or `FLOWKIT_WORKTREES`), sets the ticket `in-progress`, and returns the fresh-session implement prompt; the prompt names the resolved base commit SHA for `git diff <sha>...HEAD`, prints the absolute kit command for `ticket set … --status review`, and reuses an existing branch if `worktree rm` kept it; `done` tickets are refused unless `--force`; review and retro reports are written in the main checkout (retro honors `--worktrees`), and ticket parsing accepts bulleted `Status` / `Blocked by` lines; `worktree rm` removes a clean worktree and keeps the branch. BuffDeck ties in through `src/flowkit.rs` (`KIT_FILES` embeds 20 kit files, `kit_dir` checks `FLOWKIT_DIR`, the source `flowkit/`, an installed copy, then unpacks to `<buffdeck-home>/flowkit`; finds Python 3; `run_flow` parses JSON; `run_flow_cli_status` runs the CLI verbatim). WORKBENCH's Freebuff center adds a `WORKFLOW · FLOWKIT` card with the `wbflow` input (`INPUT_IDS` is 75) and INIT, GRILL, GLOSSARY, ADR, SPEC, TICKETS, IMPLEMENT, REVIEW, RETRO buttons; `src/actions.rs` adds nine `flow-*` actions in group Workflow (no default keys); every step except INIT first runs `init --install`. Prompt steps open a fresh Freebuff chat in the project folder with the prompt loaded into the VISUAL CHAT composer (IMPLEMENT opens the chat in the ticket worktree); BuffDeck never auto-sends — the human presses Enter — and copies the prompt to the clipboard if Freebuff is off, gated, or has no free normal tab. Each loaded prompt also gets a readable copy at `<buffdeck-home>/flow-prompts/<project>-<step>.md` (log field `prompt_file=`), and single-line inputs flatten and clip long text so 5–7 KB prompts no longer draw over the chat screen. `buffdeck-msg flow <command> [args...]` runs the kit locally with BuffDeck closed and keeps `--json` errors on stdout. New tests: `flowkit::tests` (7), `actions::tests` (9, incl. workflow actions), `views_workbench::flow_action_tests` (3), `msg_cli::flow_cli_tests` (4), and the new `flow` e2e suite (31st suite). Docs: new `docs/WORKFLOW.md`, README, AGENTS.md, TASKS.md (`FLOW-1`, D23), docs/PROJECT-CONTEXT.md, docs/WORKBENCH-ROADMAP.md. Limits: Flowkit writes docs and prompts only (no model calls, no GitHub API, no automatic merge or hook install); the `flow` e2e suite passes on its own in WSL and its `flow-strip.png`, `flow-grill.png`, and `flow-implement.png` screenshots were reviewed in a headless Linux window (not native Windows); a full 31-suite `all` run is not recorded.
- **Cost-efficiency effort policy (2026-12-20):** `src/effort.rs` defines one reasoning policy: medium by default and for code exploration, high only for deep tasks, max/ultra reserved. `POLICY`, `DEFAULT_HINT`, `DEEP_HINT`, `RESERVED_HINT`, `model_hint`, `model_hint_short`, `reasoning_hints_line`, `provider_hint`, and `live_hint` feed `providers::model_hint_line` / `model_hint_short_line` / `shows_model_hint`. Launch specs for Freebuff CLI, OpenCode, Kilo, Antigravity, and Junie Lite carry `Model hint: <model> · effort: medium by default and for code exploration; high only for deep tasks; max/ultra reserved`; Local/BYOK keeps its own note. CONFIG → PROVIDERS & FAIR USE shows the policy and `/reasoning` hint line once, a short per-slot model hint (`Model hint: <model> · /reasoning medium default`), and the updated placeholder. A running provider's WORKBENCH header shows the model hint plus `/reasoning` hints, and DECK NOW shows the effort hint beside the live MODEL readout (with a reserved-level reminder when max/ultra is active). Documented in README, docs/USING-PROVIDERS.md, docs/WORKBENCH-ROADMAP.md, AGENTS.md, and docs/PROJECT-CONTEXT.md. 5 unit tests in `effort::tests` plus provider spec tests; the UI text was not viewed in e2e.
- **Windows port preparation (2026-12-20):** `docs/WINDOWS-PORT.md` records the full app map, the measured Windows baseline on B1NDL (`cargo check --all-targets` exit 0 with 2 warnings; `cargo test --bin buffdeck` 575 passed, 8 failed, 7 ignored), 20 gaps with file:line (canonical `\\?\` paths, CODE terminal shell, CLI binary discovery, desktop notifications, external CLI detection, ProjMap launch, installer, Studio node, doctor, provider env isolation, Windows e2e), and the W1–W5 card order. TASKS.md and docs/PROJECT-CONTEXT.md point to it. No app code changed.
- **PD5 wave (parallel delivery, 2026-12-19):** closes the three PD4 limits. **Remote worker admin:** signed `POST /worker-list` and `POST /worker-cancel` are allowed in fleet, require agent/control trust (`messages` is 403), share a separate 30/min per-peer admin limiter, return at most the newest 20 jobs with 200-char text previews, and audit without prompt text; `POST /ctl/worker-list` and `POST /ctl/worker-cancel` accept an optional `peer`, sign the peer request, and preserve 403/429 errors; `buffdeck-msg worker status [--pc NAME]` and `worker cancel [--pc NAME] <id>` add remote status and pending-job cancel (options parse only before the positional; local behavior is unchanged without the app). **Mesh offline outbox:** when the sender app is closed, `mesh send` stores the note in a 0600 atomic `mesh-outbox.json` (max 100, duplicate event ids replace earlier entries, corrupt-file quarantine on read/write, cross-process `mesh-outbox.lock`) and prints `queued for LAN sync when BuffDeck starts`; the running app flushes the outbox before every bus pull (4 s background tick and `mesh sync`), removes an entry only when every paired peer accepts the signed `/bus` push (a paired peer with no current route keeps it), and keeps it when there are no paired peers or a push fails. **Narrow 420x800 hover cards:** `views_workbench.rs` extracts shared `wb_hover_card_el`; narrow `wb-nproj-*` chips use GPUI `on_hover`, `main_col` is relative, and the narrow overlay renders at top 96 with left/right 8 while hovered (wide stays top 146). Tests: 590 passed + 5 ignored (main, 595 total) and 10 helper; `link` e2e adds remote status, remote pending cancel, unsigned `/worker-list` + `/worker-cancel` 403 (four missing-signature checks), and offline send -> restart -> automatic 4 s tick flush -> clear; `workbench` e2e adds the 420x800 hover check and viewed `hover-420x800.png` (`docs/screenshots/workbench-hover-420x800.png`); focused `link` and `workbench` pass; full `./scripts/e2e.sh all` = `all 30 suites passed in 387.3s`. After the single audit pass: the outbox requires an acknowledgement from every paired peer (a route-less paired peer keeps the entry), uses the shared cross-process file lock, and quarantines corrupt JSON on read and write; the `link` outbox check waits for the automatic 4 s tick flush; `VPTR_W`/`VPTR_H` are local to the workbench suite; docs state event-id dedupe and that the narrow overlay covers the provider controls below the chip. **Limits:** remote list is bounded to the newest 20 jobs; remote admin needs both apps and agent/control trust; cancel applies to pending jobs only; the outbox needs every paired peer reachable to clear (`mesh sync` itself still only pulls); e2e covers one reachable peer (missing-route/dead-route/no-peer and concurrent enqueue are unit-tested); narrow hover is checked for a project chip only (narrow session rows and per-slot tooltips untested).
- **PD4 wave (parallel delivery, 2026-12-19):** four cards landed together. **LAN mesh sync + remote worker dispatch:** `agent_mesh::messages_for` excludes only this PC's own posts, so remote notes from another PC with the same alias stay visible; `POST /ctl/mesh-send` stores the note and pushes a signed `/bus` event to paired peers, `buffdeck-msg mesh send` tries the app endpoint first and falls back to local-only when the app is closed, `buffdeck-msg mesh sync [<peer>]` pulls on demand, and the app tick runs the existing 4 s peer bus sync. Signed `POST /worker-send` requires agent/control trust (`messages` is 403), allows 20 requests per peer per minute, and calls `worker_queue::enqueue` (Freebuff/Desktop/Reserved refusal, redaction, 8 KB one-line, queue caps unchanged); local `POST /ctl/worker-send` + `buffdeck-msg worker send --pc <peer> <target> <text>` dispatch from a running app and never fall back to a local job. Unsigned `/worker-send` and `/task-assign` return 403, `/settings` stays 404. **CODE preview OPEN IN BROWSER:** `preview::validate_browser_url` accepts loopback HTTP/HTTPS only; `browser_open_command` builds the system opener (Linux `xdg-open`, macOS `open`, Windows `rundll32.exe url.dll,FileProtocolHandler`, no shell); `open_in_browser` spawns detached with null stdio and a `BUFFDECK_PREVIEW_BROWSER` test override; the `code-preview-open` button hands the URL to the browser, shows a note, and logs `[code] preview open in browser ok=... url=... err=...`; embedded readable preview stays HTTP-only text and points HTTPS users to the browser button. **WB8b provider spike harness:** `scripts/provider-spikes.sh` checks documented binary candidates in fresh temp homes, runs only `--version` under `timeout 10s env -i` (temp HOME/XDG/TMPDIR, `TERM=dumb`), strips ANSI/control bytes from output, records absent CLIs and NOT RUN live status, supports `--out`/`--date`/`--force`, refuses overwrite/invalid dates, and writes dated Markdown with manual steps and the ignored `studio::tests::live_review` command; `docs/spikes/2026-12-19-provider-spikes.md` records OpenCode 1.19.6 and Kilo 7.10.0 found, Antigravity/Junie/Hermes missing, and Freebuff WSL launcher failing because `node` is missing. **WORKBENCH hover cards:** `workbench.rs` adds `HoverCard` + safe project/session card builders; `views_workbench.rs` uses GPUI `on_hover` on project/working/settled rows and shows `wb-hover-card` (title, path/project, `W n · S n`, status, details), clears stale hover, and logs `[workbench] hover: <kind> · <title>` / `hover: clear`. Tests: 585 passed + 5 ignored (main, 590 total) and 10 helper; focused `link`, `code`, `workbench` e2e pass; full `./scripts/e2e.sh all` = `all 30 suites passed in 387.3s`. After the single audit pass: `worker send` parses `--pc`/`-p` only before the target so prompt text keeps such words (unit test); `open_in_browser` reaps the opener child on a background thread and the CODE note says `Sent to your browser` (spawn success only, exit status not checked); the provider harness runs `env -i` in fresh temp homes, strips ANSI/control bytes, and states that `--version` is not sandboxed; the `login` e2e fallback fixture waits 1.5 s (was 300 ms, shorter than one app tick) and polls 15 s for its fallback URL to remove a full-run race. **Limits:** `worker status`/cancel stay local to the target PC; mesh send with the sender app closed stays local (no offline outbox; `mesh sync` only pulls); OPEN IN BROWSER is not an embedded webview, spawn success is not proof the browser opened, and it was exercised with a fake browser in WSL/Linux only (real Windows/macOS launch not run); the provider harness makes no network calls itself, and live provider login/quota/terms/pricing checks were not run; hover was checked on the wide 1280x720 workbench only (420x800 hover untested).
- **NX hardening wave (tasklist follow-up):** remote-aware adaptive brain sleep now uses the merged board (local tasks + cached remote tasks) for `tick_state`/`tick_gap_ms`, the away gap, and quiet-gap pull-in (`board_tick_state_merged`, unit-tested for remote pending/claimed/verifying/done cases). `autonomy::load_remote_file` now uses `TextCache` so repeated remote board reads skip the JSON parse while bytes are unchanged. `POST /ctl/task-board` now goes through `handle_task_board_http` with a control unit test for project/build/combined/history filters, default shape, wrong types, and malformed JSON; `autonomy` e2e adds combined filter and history-by-build checks. The VISUAL board filter/history UI is now exercised: `autonomy-mode` seeds an old e2e report, clicks `P · E2E`, views the 1280x720 screenshot (`FILTER` chips + `OLDER REPORTS · 24H+` pill), and pointer-clicks `ALL`, `B · OLD-SHIP`, `ALL`, `P · E2E`, and `CLEAR FILTER` with one-line sanitized `[autonomy] board filter:` log checks. Tests: 576 passed + 5 ignored (main) and 10 helper; focused `autonomy`, `autonomy-mode`, `brain` pass; full `./scripts/e2e.sh all` = `all 30 suites passed in 378.7s`. Docs and board status/counts refreshed; the bell `visual` target and CONFIG `AUTONOMY` switch remain unclicked, remote adaptive ticks are unit-tested without an e2e `remote_tasks.json` fixture, and WB8b live spikes, LAN mesh/job sync, webview/HTTPS preview, and R5 release steps stay open.
- **Autonomy polish wave (AM-B2, AM-B3, AM-B4 + caches):** closes the optional autonomy backlog. **AM-B2 notifications:** `EventKind::Autonomy`, `Settings.notify_autonomy` (default true), the CONFIG `AUTONOMY` switch, and `EventTarget::visual()` (bell click opens VISUAL) send one generic bell/desktop notice for a cap stop (`Auto-dispatch paused: <reason>`) or newly NEEDS YOU tasks (`Needs you: N task(s) need you.`), never task titles. NEEDS YOU arming is lazy on the first active autonomy/night tick, so old failures are not replayed; turning both modes off clears it. **AM-B3 adaptive sleep:** `BrainTickState`/`board_tick_state`/`adaptive_interval_ms` set away tick gaps to 4x base (capped at 4 h) when the local board is quiet, half base (100 ms floor) when verifying, and base when active; new active work pulls a quiet gap forward; `brain status` shows `tick gap: Ns (state)` and JSON adds `tick_state`/`tick_gap_ms`; the quota stop is unchanged. **AM-B4 board filters and history:** `BoardFilter` narrows the kanban board by exact project/build in the VISUAL card (`FILTER` chips with `ALL`/`CLEAR FILTER`) and in `buffdeck-msg task board [--json] [--project P] [--build ID] [--history]` and `POST /ctl/task-board`; `--history` (and the card's `OLDER REPORTS · 24H+` row) lists finished builds older than 24 h from head-only reads of `<home>/builds/*.md` (regular files, up to 200 per scan, newest 6 shown, filtered before limiting) with a directory-mtime cache. `task board` refuses missing/empty flag values. **Caches:** `goal_templates::load_from` caches the parsed list through `TextCache` while still re-reading file text. Tests: 575 passed + 5 ignored (main) and 10 helper; focused `autonomy`, `autonomy-mode`, `brain`, `code` e2e; full `./scripts/e2e.sh all` = `all 30 suites passed in 372.1s`. Limits: report cache assumes temp+rename report writes; the new filter chips and history row are not pointer-clicked or visually inspected in e2e.
- **Goal templates (AM-B1 / DP-B5):** saved short goals now prefill a build and its task list from the autonomy card, CLI, or CODE. `src/goal_templates.rs` stores `GoalTemplate { id, name, goal, tasks, created_at, updated_at }` in local `<home>/goal_templates.json` (0600, atomic temp+rename, process lock; max 50 templates, id <= 32 chars `[a-z0-9][a-z0-9_-]*`, name <= 60, goal <= 1,000, up to 12 task titles x 120 chars; whitespace collapsed, task titles de-duplicated case-insensitively, all text secret-redacted before the length checks so a saved template always reloads; missing/corrupt files read empty and invalid/duplicate entries are dropped; updates keep `created_at`, and new ids are refused at the cap while updates still work). `buffdeck-msg goal template list [--json]`, `save <id> [--name <label>] --goal "<text>" [--task "<title>"]...`, and `rm <id>` edit the file directly so they work with BuffDeck closed; `POST /ctl/goal-templates` exposes list, save/add/upsert/set, and rm/remove/delete. `buffdeck-msg autonomy goal <name> --template <id>` (goal optional, `--idea` overrides the template goal) and `POST /ctl/autonomy` with `template` create the project folder and build, then add each template task as a pending `stage:"build"` task tied to the build, folder, and project with detail `From goal template <name> (<id>)`, unique source `goal-template:<id>:<build>:<n>`, and `depends_on` set to the build's plan task so template work stays blocked until the plan is done and verified; a missing or bad template is refused before any folder exists. `build create --template <id>` and `handle_build_from_template` do the same in an existing folder (title defaults to the template name, project to the folder name). The VISUAL autonomy card adds a `GOAL TEMPLATES` row after `GOAL → PROJECT` (a button for every saved template fills the goal/project inputs, START FROM GOAL applies the template, CLEAR TEMPLATE drops the selection and stays visible with a `<id> MISSING` pill if that template was removed; an empty store shows the save command), and CODE → FILES adds a bottom `GOAL TEMPLATES` row when templates exist that starts a build with a plan task and the template tasks in the open folder (`code_goal_template_use`). `build create --template` refuses a missing, empty, or invalid id in the CLI. Seven new unit tests cover store validation/redaction including a redaction-before-limits disk round trip, save/update/remove/caps and mode 0600, corrupt/partial load, control save/list/apply/override/build-from-template/PLAN refusal plus template tasks blocked until the plan is done, the `/ctl/goal-templates` HTTP route, and CLI parsing; the `autonomy` e2e saves/lists/applies/updates/removes a template, runs `build create --template` in a second folder, checks plan-task dependencies and refusals plus mode 0600, `autonomy-mode` checks the card render, and the `code` e2e starts a template build from the open folder via `BUFFDECK_DEV_CODE_GOAL_TEMPLATE`, checks plan-task dependencies, and screenshots the row. Goal templates are local only and no trust, login, pairing, or remote settings path changed.
- **Multi-PC task board (AM9):** paired PCs now share one task board over signed `agent` trust, with the same WAITING / RUNNING / NEEDS YOU / DONE columns. `src/autonomy.rs` adds compact `TaskBoardEvent` / `RemoteTask` events on bus topic `task-board`, a 0600 `<home>/remote_tasks.json` cache (200 rows, 400 seen event ids), and `board_entries` / `board_snapshot_json` merge helpers. The event `home` must match the authenticated peer, a task id belongs to one home PC, the newest `updated_at` from the home PC wins, stale/duplicate events are no-ops, same-timestamp conflicts are refused, tombstones stop replay resurrection, and local tasks win a board id collision. `Control::sync_local_task_board` publishes changed tasks and tombstones with signed `/bus` push plus `/bus-pull` replay and cursors; side effects require `agent`/`control` trust (`messages` stays passive). `POST /ctl/task-board` and `buffdeck-msg task board [--json]` return the merged columns with each row's home PC, remote flag, worker `<PC>/<account>`, and active local + remote claims; the VISUAL autonomy card shows remote cards with a `HOME <PC>` pill, no local RETRY button, a `CLAIMS` row, a `FROM PEERS` count, and a throttled 4 s background sync. `buffdeck-msg task assign <id> <PC>/aN` sends a signed `POST /task-assign` to the task's home PC; both sides require `agent` trust, the receiver allows 10 assigns per peer per minute, the worker PC must be the home PC, and the home PC claims the task for a local account through existing `handle_task_claim` checks, with an audit log row. Unsigned `/task-assign` is 403 and no remote settings route was added; trust changes stay human-only. The home PC normalizes, redacts, and byte-caps every event field before serialization (`task_board_event_json`, 1900-byte cap, below the 2000-byte bus line), and `/bus` / `/bus-pull` parse and sanitize `task-board` JSON with `sanitize_task_board_text` instead of plain-text redaction over the JSON envelope, so long or secret-looking results and titles cannot corrupt or vanish from an event; malformed event JSON is refused (push) or skipped (pull). Duplicate `/bus` events re-run side effects under current trust, so an event stored while the peer was `messages` applies after the human upgrades it. Remote file claims are replayed from local `claims` bus events after restart and pulled before local claim checks (`handle_claim_from`, `handle_claims`). Five new unit tests cover duplicate/stale/conflict/wrong-home/one-home/local-wins/trust/rate-limit rules, long/secret event transport and redaction, duplicate replay after a trust upgrade, and claim replay after restart; the `link` e2e checks a task from both PCs in WAITING, a cross-PC claim + refusal, signed remote assign moving the task to RUNNING on both boards, and the signature/settings gates. Limits: remote rows are cache copies; ids are not home-prefixed; remote assign claims only a home-PC local worker (no remote chat launch, `task-result`, or offline assign outbox yet); remote claims are a memory cache rebuilt from `claims` bus events (pulled before local claims and replayed after restart).
- **Embedded local-only CODE preview (DP6, PD3):** CODE has a **PREVIEW** tab (`code-tab-preview`) with a target input (`codepreview`), **RELOAD** (`code-preview-reload`), a candidate row from local HTML files, `package.json` scripts, and common local ports, a status line, a clear error when the server is down, and a scrollable readable-text view. `src/preview.rs` accepts only loopback `http://127.0.0.1`, `localhost`, and `[::1]` URLs or local paths inside the project folder; it uses a raw `TcpStream` HTTP/1.1 GET with a 1.5 s overall deadline per request (connect, write, and the whole read), 256 KiB body cap, 32 KiB header cap, and loopback-only redirects (max 3); a 3xx response without a `Location` is an error. Local files over 512 KiB are cut to 512 KiB and marked truncated. Scripts/styles are stripped and common entities decoded. Remote hosts, credentials, HTTPS, non-local files, symlinks, skipped folders, and binary local files are refused; nothing is sent off the PC. There is no webview, so JavaScript, CSS layout, and images do not run. Six preview tests cover URL refusal/loopback acceptance, paths, redirects, no-location 3xx, total read deadline, HTML text, and candidates. `BUFFDECK_DEV_CODE_PREVIEW=<target-or-url>` loads the tab and logs `dev preview evidence:`; the `code` e2e serves a temp page on a loopback port (`HTTP 200`, `LocalPreview`) and checks a server-down launch (`Server is not running`).
- **Per-turn snapshots and UNDO TURN (DP7, PD3):** before a prompt is typed from CHAT or the prompt queue, `src/snapshots.rs` saves a capped snapshot of git-listed project files under `<home>/turn_snapshots/<turn-id>/` (manifest + blobs, 0600 files, atomic manifest; max 200 files, 2 MiB per file, 20 MiB stored including baseline and result data, 20 snapshots kept; up to 10,000 git-listed paths, 200 changed entries, and 400 skipped rows; larger projects skip snapshots with a note). Every capture stores all baseline paths, so a file skipped at capture (binary, oversized, conflicted, symlinked) is never misreported as created or removed by UNDO. It skips binary/non-UTF-8 files, symlinks, conflicted paths, and build folders; corrupt manifests are ignored without panic. When the turn ends, the CHAT view shows a TURN SNAPSHOT panel with changed files (`M`/`A`/`D`), skipped files, and **UNDO TURN** (`chat-undo-turn`). Undo restores modified/deleted files and removes created files only when the bytes on disk exactly match the turn result; files changed by hand (including a much larger replacement, checked by size before reading), binary, oversized, conflicted, or symlinked files are skipped and reported, not forced. A follow-up prompt sent while the CLI is still working keeps the active baseline instead of replacing it mid-turn. Restore is per-file atomic temp+rename and never runs `git reset`, `git checkout`, or `git clean`. Ten snapshot tests cover caps, skip rules, changed lists, inverse restore, manual-change refusal, skipped-baseline classification, changed/total result caps, bounded undo reads, mid-turn send policy, prune, corrupt input, and path safety. `BUFFDECK_DEV_CHAT_UNDO=1` exercises the real undo path in e2e: a fake turn edits two files, a manual edit to `b.txt` after the turn stays, and `a.txt` is restored.
- **Goal → project (AM10, PD3):** the VISUAL AUTONOMY card has a wrapping `GOAL → PROJECT` row (`autonomy-goal-name`, `autonomy-goal-text`, `autonomy-goal-start`) and `buffdeck-msg autonomy goal <name> --idea "<short goal>"` (aliases `--goal`, `--name`; also `POST /ctl/autonomy` with `{"action":"goal","name":"...","idea":"..."}`). It validates the name and short goal (max 1,000 chars, whitespace collapsed), creates a simple project folder under the chosen projects root through the `new-project` simple path with a `.projmap.json` entry, then starts an active build with its pending plan task through the existing build-create path. Bad names, traversal, existing folders, empty/too-long goals, and PLAN mode are refused; a missing projects root is created only when its own parent already exists, and no parent above the chosen root is created or followed through a symlink. Goal creation is single-flight per process, so concurrent requests for one name cannot both pass. If build creation fails, the just-created folder and map entry are rolled back. The action is synchronous so the CLI returns the folder/build/task ids, and logs `goal project: created ...` or `goal project failed: ...`. The `autonomy` e2e creates `goal-demo` under a temp projects root, checks the folder/map/build/plan task, and checks traversal and duplicate refusals.
- **Autonomy limits (AM6, PD2):** `buffdeck-msg autonomy limits [--parallel 1..4] [--daily 1..999]` (no args prints status) sets the maximum parallel workers (default 4) and daily dispatch cap (default 100). Reaching a cap sets a visible blocker in VISUAL OVERVIEW and `autonomy status` (`BLOCKED: WORKER CAP ...` / `DAILY CAP ...`), pauses automatic dispatch / RUN NOW / DISPATCH NEXT with one toast and one `limits stop:` log line, and resumes when the cap is raised or the local day rolls over. The durable local-day ledger is `<home>/autonomy_limits.json` (0600, corrupt reads as zero); explicit human `task dispatch` is not capped. The VISUAL card shows `LIMITS:` with inputs and SAVE LIMITS; settings keys are `autonomy_max_parallel` and `autonomy_daily_cap`; `POST /ctl/autonomy` accepts `limits`; tests cover caps, busiest-worker dedup, ledger day reset, and corrupt files; the `autonomy` e2e proves cap stop and resume to Kilo/OpenCode.
- **Safe CODE file editing (DP-B2, PD2):** the CODE FILES tab can edit and create plain-text files in the project folder. EDIT opens the selected UTF-8 regular file (up to 200 KiB) in a multiline editor with SAVE, CANCEL, and RELOAD DISK; save writes atomically only when the file on disk still matches the opened snapshot (external changes show a SAVE REFUSED message), and NEW FILE creates a new file without overwriting. Paths never leave the project folder; symlinks, binary files, and skipped build folders are refused, including case-insensitive aliases such as `.GIT` or `Target`. An `UNSAVED` pill marks a changed buffer, and switching files, creating a file, or changing/closing the folder is blocked until SAVE or CANCEL. Four tests cover load/save/create and guards; the `code` e2e saves README.md through the dev hook and takes `edit.png`.
- **Shortcut remapping (DP-B3, PD2):** CONFIG → ABOUT & SHORTCUTS shows each action that has a shortcut with its effective key, plus REMAP, RESET, and RESET ALL; REMAP captures the next key combination, refuses conflicts and invalid keys, and saves overrides to `<home>/keymap.json` (0600, atomic). Saving and reloading keeps a key takeover (for example `go-code=Ctrl+K` while `open-palette` moves to `Ctrl+Alt+P`), and RESET re-resolves the remaining overrides so two actions never share a key. The palette, shortcut sheet, and keyboard handling all read the effective keys; the startup hook `BUFFDECK_DEV_KEYMAP_REMAP="action=key"` exercises remap and conflict refusal in the `ui` e2e and saves a tall CONFIG `shortcuts.png`.
- **DECK launcher polish (DP-B4, PD2):** the DECK launcher lists RECENT PROJECTS from recent chats (existing project folders, max 5) with the git branch, a `WT` pill for linked worktrees, and a CODE button; pinned and recent chat rows and VISUAL OVERVIEW recent cards also get CODE buttons that open the folder in CODE. Workbench helper tests cover worktree detection (a linked worktree must have a `commondir` admin file, so submodules do not get the `WT` pill) and recent-project ordering; the `workbench` e2e seeds a linked worktree and recent chats, asserts the `dev launcher evidence:` log line (`recent_projects=2 worktrees=1` with both branches), then checks `launcher.png`.
- **Provider worker auto-dispatch and task routing (WB9 follow-up):** away/night/autonomy auto-dispatch and `buffdeck-msg task dispatch` route ready tasks to an idle enabled non-Freebuff worker slot (Heavy before Support; busy aliases skipped; explicit `--to <alias|heavy|support>` supported) through the worker queue when Freebuff automation is off or no idle signed-in Freebuff account exists. Freebuff still requires both acknowledgements and its brain loop is skipped while blocked; provider-only away and night start with Freebuff acks off. Provider tasks stay leased while their PTY is alive and explicit busy targets are refused. Focused e2e adds `worker-away` and `worker-night` checks with Freebuff acks off.
- **Scheduled autonomy hours (AM5, PF-W1):** `buffdeck-msg autonomy schedule 22:00 07:00` (and `schedule off`) stores a local-time window (overnight windows work) that starts AUTONOMOUS MODE when a signed-in brain account is available and stops it at window end. `autonomy status`, the status JSON (`schedule_on/start/end/in_window/next/next_at/owned`), and the VISUAL card show the window and next action; `POST /ctl/autonomy` accepts `{"action":"schedule","start":"22:00","end":"07:00"}`. Any manual off inside a window (STOP, brain/away/night off, brain chat close) suppresses the schedule until the window ends; clearing the schedule never stops a running mode; login and pairing are untouched.
- **Incognito chats (DP9, PF-W2):** DECK **NEW INCOGNITO** opens a tab marked `INCOGNITO` that is left out of recent chats, History, prompt queues, stats, Fleet/routes (`buffdeck-msg list`), Workbench tab lists, brain prompts, handoff targets, and the restore offer while it is open. Closing the tab drops BuffDeck's mark; the CLI's own chat files are unchanged and stay on disk (stated limit: they can appear in History again after the tab closes or the app restarts). The queue panel notes that incognito tabs have no queue, and the helper and VISUAL composer both refuse to queue into them.
- **CODE project-wide search (DP-B1, PF-W3):** the CODE FILES tab has a search row with hit counts, matching lines, and click-to-open; `code::search_tree` reuses the tree skip rules, skips symlinks, binary/non-UTF-8 files, and files over 1 MiB, and caps results at 100 files / 500 hits with a `CAPPED` pill; the cap counts matching files only and long-line previews keep the match visible.
- **Auto-recovery reviewer (AM7, RD-W1):** when a task uses all 3 tries, or a build fails its finalize, BuffDeck makes one capped recovery pass per task and per build per day: it writes a `recovery` memory note (`<home>/recovery.json`, 0600, atomic), reopens the task with fresh tries, and reactivates the build. The task board shows a **RECOVERED** pill and a cap hint; when the cap holds the task and build stay `failed`, and manual **RETRY** still works. A failed reopen releases its reservation, and a corrupt `recovery.json` is quarantined as `recovery.json.corrupt-<ms>`.
- **PLAN / BUILD mode guard (DP8, RD-W2):** the chat composer has a PLAN/BUILD switch. PLAN prefixes each prompt with a read-only instruction (`src/plan.rs`), shows a PLAN badge, notice, and `SEND PLAN` label, and blocks BuffDeck build writes and verify runs (build create/set/step, a2a build, build task writes, task next/dispatch) through an atomic control gate until you switch to BUILD. Plain tasks and lists still work. The DECK MESSAGE box and queue drain apply the chat's current PLAN prefix at send time (prompts queued in BUILD, including `/ctl/queue` entries, are wrapped when sent during PLAN), closing a chat clears its mode, and the gate unlocks when no chat or chat screen is shown. It is a rule-based guard, not a sandbox; the DECK queue composer pauses in PLAN, prompts queued in PLAN keep their prefix after a switch to BUILD, and chats start in BUILD.
- **Embedded shell terminal tabs (DP11, RD-W3):** CODE has a **TERMINAL** tab after MCP that opens a real `$SHELL` login shell in the project folder (`src/views_terminal.rs`), with shell chips, `+ NEW SHELL`, `COPY` of the visible screen text, `CLOSE`, scrollback, and an ended state. At most 4 live shells are kept; the least recently used unattached shell closes first. Shells run as your user, not in a sandbox, and stop on app shutdown or when the workspace folder is cleared. Wheel and PageUp/PageDown scrolling use the same direction as the DECK terminal, and selecting a shell resyncs its PTY size to the screen grid.
- **Workbench project details and mesh unread pill (RD-W4):** the selected WORKBENCH project shows `branch · age · computer` under its path (git branch from `.git/HEAD`, folder age, and the configured computer name or `this PC`), and a small violet `MESH n` pill shows in the sidebar FREEBUFF row and Freebuff center header when the local `freebuff` alias has unread mesh notes (peek-only, checked at most every 2 s). Project details are computed in `wb_poll` on selection change and at most every 2 s, not in the sidebar render path.
- **Parallel provider-worker delivery (PD-W1):** queued worker jobs for different non-Freebuff providers now launch and deliver in parallel in the same tick (`worker_queue::plan_tick`, one job per ready slot per tick), while each provider keeps its 1.8 s pacing and 1.5 s startup grace; Freebuff stays refused.
- **Autonomy digest (AM8):** STOP (or any mode end that clears an active mode) writes `<home>/brain/AUTONOMY.md` with mode state, runs, last action, board counts, blockers, and the next step. `buffdeck-msg autonomy status` shows `digest: <path>` and the VISUAL OVERVIEW card shows `DIGEST: <path>`.
- **MCP server manager (DP10):** the CODE screen has an **MCP** tab that lists `.agents/mcp.json` (project) and `<home>/mcp.json` (user, read-only) MCP servers with command, enabled state, and env variable names only; project servers can be added or removed after a confirm click. It never starts a server and never shows env values.
- **Packaging and installers (DP12):** `scripts/package.sh` builds `buffdeck-<version>-x86_64-linux.tar.gz` (+ `.sha256`), an optional `.deb` when `dpkg-deb` is installed, and a Windows zip from a supplied `.exe`. `docs/PACKAGING.md` documents the outputs and limits; CI checks package contents on Linux and Windows without publishing; `release.yml` stages the release archive with the script.
- **Computer-use handoffs for Freebuff (WB12):** hosted helpers, provider terminals, and the iPhone cannot use this PC, so they ask Freebuff. **Hand to Freebuff** on any ASK reply, `buffdeck-msg handoff send [--from NAME] <text>`, or the phone `handoff <text>` saves a request in `<home>/handoffs.json` (0600, locked, 8,000 chars, line breaks kept, control bytes stripped, secrets redacted, 32 open, corrupt-file quarantine). The Freebuff center lists them in **HANDOFFS · FOR FREEBUFF** with **Use in Freebuff** (opens VISUAL → CHAT for a live Freebuff tab and loads the text into the Freebuff chat composer; you press Enter), **Done**, and **Cancel**; the header shows handoff and provider-job counts and the sidebar FREEBUFF block shows waiting handoffs. `buffdeck-msg handoff status|done <id>|cancel <id>|clear` works from the CLI. Freebuff tabs stay human-started.
- **Computer-use alternatives record (WB12):** `docs/COMPUTER-USE.md` explains the one-place workflow and compares computer-use options (Open Interpreter is the best next candidate; UI-TARS Desktop, Agent S3, Browser Use, Cua, Midscene, and the paid Gemini/OpenAI/Claude computer-use APIs). None is wired yet.
- **Phone handoffs (WB12):** `buffdeck-msg phone` also accepts `handoff <text>` (max 8,000 chars; reply and status never echo the text) and `status` adds `N handoffs for Freebuff`.
- **Freebuff center workflow (WB11):** the default WORKBENCH Chat pane is the Freebuff center again (state card, **Open Freebuff CLI**, open Freebuff tabs that jump to DECK, **Ask hosted helper**). A **FREEBUFF** block at the top of the sidebar launches Freebuff; **PROVIDERS** rows focus enabled/running provider slots and show the pending worker count. The hosted Studio opens only under **ASK** as a text-only helper labeled **HELPER · NO COMPUTER USE**, with a **Freebuff** back button. Freebuff stays the center until another AI with real computer use is found (D20).
- **iPhone support (WB11):** `scripts/iphone-ssh-setup.sh` (`--print`, `--key`, `--uninstall`) installs one restricted `authorized_keys` line that can only run `buffdeck-msg phone`; `docs/IPHONE.md` covers sshd, WSL2 reachability, Shortcuts recipes and limits. `buffdeck-msg phone` adds `help`. `hosted/` gains a web manifest, 180/192/512 icons and safe-area CSS so it can be added to the iPhone Home Screen.
- **Hosted Studio (WB10, now the ASK helper):** nine agents (Ultra, Super, Lightning, Nano on Kilo AI Gateway free models; Qwen on AI Horde; Flint, Solar, Glyph, Liquid). Every Kilo prompt first checks the live catalog for explicit zero prompt/completion rates and the reply must come from the chosen model; Qwen polls an AI Horde text job. **Peer review** sends the draft to a second model. Prompts are capped at 16,000 characters and history stays in `<home>/studio.sqlite3`. A bounded **build queue** (max 24 queued, 12,000-char tasks) saves generated files under `<home>/builds/`. `buffdeck-msg ask-free <agent> <text>` calls the same helper from the CLI. The CODE preview adds **Add to draft** for text files. `hosted/` holds a small browser workbench with the same roster and Node tests (`node --test hosted/providers.test.mjs`). The NEON palette is refreshed (graphite/teal) and the WORKBENCH rail item is labeled **WORK**.
- **Phone command:** `buffdeck-msg phone` is an SSH forced command that reads `SSH_ORIGINAL_COMMAND` as data and accepts only `status`, `send <provider> <prompt>` and `cancel <id>`; prompts are never echoed in replies.
- **Removed in WB11:** the Free-only PTY guard (`check_provider_binary`). Real Freebuff CLI and provider CLI launches work again; the fair-use acknowledgement, 1 CLI + 1 Desktop hard cap, and the double-ack gate for automatic sends still apply.
- **Provider worker queue (WB9):**

### Changed

- **Lightweight + polish wave (2026-12-19):** `scan::ChatCache` stops keeping a second summary copy in its entry map and the full snapshot keeps transcript-free brief summaries, with CHAT transcripts parsed only for live tabs; when there are no desktop threads the worker shares the CLI snapshot `Arc` instead of cloning every chat. `worker_queue::jobs_in` and `handoff::items` use `util::TextCache` so the idle tick skips JSON parses while file bytes are unchanged. Release profile uses `lto = "fat"` and `codegen-units = 1` (binary 47,528,328 -> @BIN@ bytes, @BINPCT@ smaller); release builds are warning-free. Freebuff center handoff cards stack state/id and actions on wrapping rows with truncated sender text, tight narrow spacing and a short narrow helper note (duplicate narrow Ask button removed; top ASK HOSTED chip remains), and button hover keeps the filled gradient and brightens borders. Measured release `--scan-bench 400` (median of 5 alternating runs): cold scan 41.99 -> 39.00 ms, warm 2.53 -> 2.43 ms, one-chat change 4.19 -> 4.10 ms, live refresh 3.55 -> 3.65 ms (noise); median peak RSS of 3 runs 18,028 -> 13,696 KB (-24%). Tests: 595 passed + 6 ignored (main, 601 total) and 10 helper; fresh studio screenshots viewed at 420x800 and 1366x800 and copied to `docs/screenshots/freebuff-narrow.png` and `freebuff-wide.png`; full `./scripts/e2e.sh all` = `all 30 suites passed in @E2E@`. Limits: single-PC WSL synthetic fixture (includes process overhead), real-profile and running-app memory, hover visuals, Windows/macOS release builds, live provider/hosted checks and the R5 release gate are not measured or still open.
- **Perf wave (2026-12-19):** HISTORY and list redraws, MESSAGES, WORKBENCH, DECK and the tick do less per-frame work. `views_history.rs` filters into borrowed index rows (one key build per chat, precomputed pin flags, selected chat cloned only) and `history.rs` checks answer text with `util::contains_ci` before splitting lines; `util::one_line` collapses whitespace in one pass; `history_meta.rs` shares a parsed `Arc<HistoryMeta>` cache. `filter_chat_hits` benchmark (`cargo test --quiet bench_history_render_search -- --ignored --nocapture`, ignored, test profile, 1200 chats): answer-only query 4.90 -> 2.45–3.02 ms/render (~1.6–2.0x), empty query + pins 3.37 -> 0.15–0.18 ms/render (~19–23x); GPUI row elements are outside the timer. `Control::threads_arc` caches grouped threads by revision and MESSAGES filters indices instead of cloning rows; History caches another terminal's owner pid for 1 s per chat; WORKBENCH shares `Arc<Vec<WbGroup>>` and borrows sidebar/chip groups; tick teams sync is limited to 1 Hz, `sync_msg_target` is skipped while routes/tab and target are unchanged, sender context setters compare in place before allocating, the MESSAGES/DECK composers read the in-memory teams copy, the settings tick uses `catalog_at` without cloning, the rules tick skips clock/event work with no rules, DECK and CODE TERMINAL runs use `CellRun.cols` and `CellRun.blank`, and the desktop card uses `desktop::today_threads`. Tests: 595 passed + 6 ignored (main, 601 total) and 10 helper; full `./scripts/e2e.sh all` (includes `workbench`, `clicks`, `desktop`, `studio`, `ui`) = `all 30 suites passed in 388.1s`. Limits: the benchmark is test-profile filter timing on one PC (no release build, no frame-rate or memory measurement), teams in the MESSAGES/DECK pickers follow the 1 s tick copy, and the external-owner pid can be up to 1 s stale after a takeover.
- **Release archive name (DP12):** the Linux archive is now versioned (`buffdeck-<version>-x86_64-linux.tar.gz`) and includes the `buffdeck-msg` wrapper and `docs/PACKAGING.md`; README install steps match.
- **E2E migration (WB8a):** `scripts/e2e.sh` suites now seed one signed-in Freebuff CLI account, use `BUFFDECK_DEV_START=none` where no tab must start, wait for the debounced `ui_state.json` (`wait_ui_screen`), and use the 1280×720 rail coordinates for the seven primary items plus MORE (STATS at y=499) and the current brain dialog and DECK held-account buttons. Autonomy/autopilot/build suites assert the real 1-account behavior (the brain holds the only CLI account, so Freebuff auto-dispatch claims nothing). Added `studio` and `phone` suites. `./scripts/e2e.sh all` passes all 30 suites in headless sway (WSL Ubuntu 24.04).

### Fixed

- **hotpush closes a running app before the release build (2026-12-22):**
  `scripts/dual-os-hotpush.ps1` failed on Windows when BuffDeck was open
  because `target\release\buffdeck.exe` was locked. The default build path
  now finds running processes of that exact exe, closes them cleanly with
  WM_CLOSE on the visible window (the same message as the window X button:
  it saves state and exits 0; wait up to 25 s; never force-killed), runs
  `cargo build --release --bin buffdeck`, and starts the app again in the repo
  folder after the build when it was running before (also when the build
  fails). `-SkipBuild` (docs-only) leaves the app alone. Tested on the default
  path with the release app open: it closed cleanly, the build passed, the
  app restarted with a new pid, and the push went through.
- **Windows handoff queue lock race (K wave, 2026-12-20):** on Windows, `handoff::enqueue` could fail with "Access is denied. (os error 5)" during parallel enqueues because a delete-pending lock file made `create_new` return access denied/sharing violation instead of `AlreadyExists`, and `fs::rename` over `handoffs.json` could hit a brief reader handle. `with_lock` now treats Windows os errors 5 and 32 as contention (retry/stale check) and `save_in` retries the rename briefly with a unique per-write temp name. `handoff::` 6 tests pass; the parallel enqueue test passed 10/10 runs. The full Windows suite is 661 passed, 0 failed, 7 ignored.
- **Release build fix:** `cargo build --release` failed (`cannot find macro bd_log`) because `views_code.rs` gated its `bd_log` import to debug builds while normal code logged with it; the import is now unconditional and `views_deck.rs` gates its debug-only import. Debug-only dead-code warnings in release are silenced with `cfg_attr`, so release builds complete with 0 warnings.
- Coordinator owner label no longer changes between claim and renew when the control server answers before the app pushes its route table (`local_actor_label` falls back to the saved machine name).

### Added (older entries in this release)

- **Provider worker queue (WB9):** `buffdeck-msg worker send <alias|heavy|support> <text>`
  queues durable jobs in `worker_jobs.json` (0600, locked, max 32 pending, 8 KB
  one-line text, control bytes stripped, common secrets redacted, stale-lock
  recovery and corrupt-file quarantine) that work with the app closed; `worker status|cancel <id>|clear`
  inspect or edit them. The app tick auto-launches enabled non-Freebuff provider
  PTYs in their isolated profiles and delivers after a 1.5 s startup grace with
  1.8 s per-slot pacing; missing/disabled slots become clear job errors.
  Freebuff, Desktop, Reserved and broadcast targets are refused before launch,
  role targets skip Freebuff, and Freebuff acks are not needed for non-Freebuff
  jobs. WORKBENCH shows the pending job count.
- **WORKBENCH sidebar detail UI (WB9):** Working/Settled session groups per
  project with counts, collapse/expand chevrons, selected-project path + W/S
  counts, `wbsearch` case-insensitive search, NEW, CHAT, and MAP (ProjMap)
  controls; Freebuff tabs and provider sessions are grouped under their cwd
  folder; narrow layout replaces the sidebar with a compact PROJECTS strip
  (search, MAP, clickable project chips), wraps the provider strip and
  terminal actions, and keeps the composer on one line at 420×800.
- **E2E `providers` and `workbench` suites + `scripts/fake-provider`:** fake
  official provider CLI for headless sway tests; covers worker delivery with
  Freebuff acks OFF, role-target selection, Freebuff/Desktop/Reserved/all
  refusal, disabled-slot errors, no Freebuff launch, CONFIG screen render, and
  1280×720 / 420×800 WORKBENCH screenshots (dimension/non-blank checks; look
  inspected by hand). Legacy suites are not migrated yet;
  `./scripts/e2e.sh all` is not claimed to pass.
- **Legacy settings migration coverage:** loading old 4-account/10-hour/paid
  fixtures keeps one CLI account, pads the 8 provider slots, keeps Desktop and
  Reserved off, and honours partial provider entries such as
  `{"provider":"kilo","enabled":true}` with that provider's own label, role,
  and model hint.
- Multi-provider 8-slot workbench:- Multi-provider 8-slot workbench: `src/providers/` registry and adapters for
  Freebuff CLI, Freebuff Desktop (read-only monitor), OpenCode, Kilo Code,
  Antigravity CLI, Junie Lite (GPT-6 Luna), Local/BYOK, and one reserved slot;
  every non-Freebuff provider max 1 slot per PC. New default **WORKBENCH**
  screen with grouped project sidebar, Chat/Code switch, provider strip and
  built-in provider PTY, and autosaved `wbprompt` composer. CONFIG gains a
  **PROVIDERS & FAIR USE** card with the 8-slot toggles, role targets, and
  warnings. Hermes ACP trial helper for non-Freebuff ACP providers only,
  disabled by default (not wired to launch).
- **ProviderId JSON aliases:** settings `provider_slots` accepts short aliases
  (`opencode`, `oc`, `freebuff`, `cli`, `desktop`, `junie`, `luna`, `local`,
  `byok`, `ollama`) as well as the existing snake_case names.
- Zero-token **agent mesh**: `buffdeck-msg mesh send <to|all> <text>`,
  `inbox [--peek]`, `wait [--timeout N]`, `list`, `whoami`, `status` on shared
  bus topics `agent.<alias>` / `agent.all` with per-agent cursors, own-note
  exclusion, no prompt injection, and no app required. `/ctl/bus-post` accepts
  `from_agent`; provider PTY tabs set `BUFFDECK_AGENT`.
- **Durable prompt drafts**: atomic `drafts.json` (0600) + `.bak` + flushed
  `drafts.journal`; restores 15 prompt/notes inputs at startup; clears only
  after a successful send; preserves multiline paste and long prompts.
- Hard Freebuff caps on every plan: max **1 CLI + 1 Desktop** account per PC;
  `more_accounts`/paid uplift ignored; extra CLI logins held, never deleted,
  never auto-restored; **2 Desktop accounts NEVER**; CLI + Desktop together
  warns and is not the default workflow; Desktop monitor off by default.
  Freebuff launch/sign-in requires `freebuff_ack`; all automatic sends need
  both `freebuff_ack` and `freebuff_automation_ack` (default off). Night mode
  maximum reduced to **6 hours**.
- Repo context and roadmap records: `AGENTS.md`, `docs/PROJECT-CONTEXT.md`,
  `docs/USING-PROVIDERS.md`; `TASKS.md`, `docs/WORKBENCH-ROADMAP.md`, README,
  night docs, and account guardrails updated for the 8-slot state and Astra
  6.3 handoff. Unit tests: 460 passed + 3 ignored (main) and 10 passed
  (helper).
- Code workspace: a tenth screen, **CODE** (`Ctrl+0`, rail item after DECK),
  follows the project folder and shows a sorted file tree with a read-only
  preview (line numbers, 200 KB cap, binary notice, path-safe reads), git branch
  and working-tree status with a colored per-file diff viewer (including
  untracked files), a background command runner (60 s timeout, 64 KB output
  cap, exit status and duration, nothing logged), and parallel git worktrees
  (`<buffdeck_home>/worktrees/<repo>-<name>` on branch `buffdeck/<name>`, with
  non-forced removal that refuses dirty, main, or current worktrees; removal
  keeps the branch). Git status uses NUL-separated paths so spaces, non-ASCII
  names, renames, untracked folders, and repository subfolders work; diffs
  compare against `HEAD` so staged and unstaged edits show together; status is
  capped at 400 rows. The command runner stops leftover background children
  after the shell exits so it cannot stay stuck on RUNNING. The viewer never
  stages, commits, resets, or restores files; commands run as the user and are
  not a sandbox. New local helper commands work with or without a
  running app: `buffdeck-msg code status|files|diff <file> [folder]` and
  `buffdeck-msg worktree list|new <name>|rm <path> [folder]`. New
  `docs/DESKTOP-PARITY.md` is a kanban roadmap with DONE cards DP1–DP5 and NEXT
  cards DP6–DP12 (browser preview, per-turn undo, Plan mode, incognito chats,
  MCP server manager, shell tabs, packaging); the README, `ROADMAP-1.0.md`, and
  the `ui` suite (ten screens) are updated. New `scripts/e2e.sh code` suite
  checks code status/files/diff, worktree create and remove, the CODE screen
  at 1280x720 and 420x800, real clicks on the CHANGES/RUN/WORKTREES tabs and a
  changed-file diff, and a UI RUN command that writes and prints a marker file
  in the project folder.
- Autonomous Mode: one runtime switch for the hands-free pipeline. The first
  card in VISUAL OVERVIEW has **START AUTONOMOUS** / **STOP AUTONOMOUS** and
  **RUN NOW**; START auto-picks a signed-in brain account when needed, turns on
  the brain, away mode, and AUTO-DISPATCH, and turns on a2a AUTO-IMPORT when an
  a2a hub exists. STOP ends away/night automatic work. RUN NOW runs a build
  step, imports a2a when auto-import is on, wakes the brain tick when away
  mode is on, and dispatches one task. The same card holds a kanban **TASK
  BOARD** with WAITING / RUNNING / NEEDS YOU / DONE columns (title, project,
  build/stage, worker, tries, verify state, checks, and A2A pill; needs-you
  cards add the check or result line and **RETRY** to reopen with fresh tries
  through the control gate, or **BUILD NOT ACTIVE** when the build cannot take
  work), plus blockers, next step, and run count. START replaces a locked or
  off brain slot with another eligible signed-in account and saves no new auto
  setting if it cannot start.
  The brain dialog adds an **AUTONOMY** button, the top-bar brain chip shows
  **AUTO** while active, and the mode is runtime only (off after restart).
  New `POST /ctl/autonomy` returns the status snapshot and queues on/off/run;
  `buffdeck-msg autonomy [status|on|off|run]` (aliases `autonomous`, `auto`)
  exposes it from a shell. New `docs/AUTONOMY-ROADMAP.md` is a kanban card
  board for delivered cards AM1–AM4 and next cards AM5–AM10; the autonomy,
  build loop, and README guides are updated. New `scripts/e2e.sh autonomy-mode`
  suite covers status/on/auto-import/dispatch/run/off, START/STOP card clicks,
  a locked-brain fallback without a hub, and a 1280x720 VISUAL OVERVIEW
  screenshot.
- Build Loop v2: evidence, reports, and a2a builds. Every verify run is kept
  in `task.checks` (last 8); closing a build writes a redacted Markdown report
  to `<buffdeck_home>/builds/<id>.md`, and `buffdeck-msg build report <id>`
  (with `/ctl/build-report`) prints it. An open a2a ask/task can become a
  linked build with `buffdeck-msg build from-a2a <message-id> --folder <path>
  [--verify <cmd>]` (`/ctl/a2a-build`, `source = a2a:<id>`); closing it replies
  in the thread, adding a `done` receipt for done builds (failed or cancelled
  reply only and leave the thread open). AGENTS shows a **BUILD** pill and
  adds an **AUTO-IMPORT** toggle (`settings.a2a_auto_import`, default off) that
  imports open asks/tasks in the background while away/night mode runs with
  **AUTO-DISPATCH** and the brain; `buffdeck-msg a2a import|publish` exposes
  import and retry from a shell (`/ctl/a2a-publish` accepts a task or build
  id). VISUAL OVERVIEW adds a **TASKS** expander with per-task stage, status,
  tries, verify state, latest check output, and check count, an **A2A** pill
  on linked builds, and failed-try/check-count pills in the WORK QUEUE.
  `scripts/e2e.sh build` now checks reports, a2a import, and linked builds.
- Build Loop (software that builds itself): `buffdeck-msg build create <title>
  --goal <text> --folder <path> [--verify <cmd>]` creates a build in
  `builds.json` with a `plan` task; the planner adds ordered build tasks with
  `task add --build <id> --folder <dir> --verify <cmd> --after <task-id>`.
  Auto-dispatch sends only ready tasks (all `--after` dependencies done and
  verified). When a worker closes a task with `--verify`, the task becomes
  `verifying`; BuffDeck runs the command inside its folder with a 60 s timeout
  and redacted output, closes it on pass, or returns it to `pending` with
  `check_state=failed` and the error for the next try (after 3 tries it becomes
  `failed`). A capped `review` task (or `Recover` when tasks failed) can fix
  gaps or add follow-up tasks (`--rounds`, default 2, max 5; `--no-review`).
  Completed builds write a `status` memory note and a `builds` bus line.
  VISUAL OVERVIEW puts the **BUILD LOOP** card first, with progress, **STEP**,
  **PAUSE**/**RESUME**, two-click **CANCEL**, and title + folder inputs with
  **START BUILD**. The AGENTS screen has **IMPORT TO TASKS** for open a2a
  asks/tasks (deduped by `source = a2a:<id>`, marked **IN TASKS** in the
  thread) and task results reply in the a2a thread with a `done` receipt
  (failed tasks send the failure reply and stay open). Finished a2a tasks show
  **PUBLISH** in VISUAL OVERVIEW for a manual retry. New control endpoints:
  `/ctl/build-create`, `/ctl/build-list`, `/ctl/build-status`, `/ctl/build-set`,
  `/ctl/build-step`, `/ctl/a2a-import`, `/ctl/a2a-publish`; extended
  `/ctl/task-add` fields (`build_id`, `stage`, `folder`, `verify`, `after`,
  `source`). Brain prompts and away ticks include active builds; every app tick
  runs a throttled build step to verify closed tasks and advance reviews, and
  away/night mode with **AUTO-DISPATCH** on also sends ready tasks. Build
  tasks must stay inside the build folder; paused and finished build tasks are
  not dispatched or claimed; verify rejects push/reset/commit, deploy, publish,
  sudo, and destructive delete patterns, runs in its own process group, and
  kills the group on timeout. New `scripts/e2e.sh build` suite covers the pass
  and failed-verify paths plus 1280x720 and 420x800 VISUAL OVERVIEW
  screenshots. See `docs/BUILD-LOOP.md`.
- Freebuff Desktop activity in DECK: a blue **DESKTOP** card shows the desktop
  status (`N WORKING` / `IDLE`), signed-in email, thread counts, and recent
  desktop thread events (up to 3 rows, 2 on narrow windows) with a **DESKTOP**
  pill, event pill (**NEW**, **STARTED**, **FINISHED**, **FAILED**, **STOPPED**,
  **ENDED**), project, age, and **NEW** mark. Activity arrives in the bell as
  blue **DESKTOP ACTIVITY** events (`DESKTOP · <project>` source) with a blue
  toast, and as desktop notifications when the window is not focused.
  **CONFIG → NOTIFICATIONS** has a **DESKTOP ACTIVITY** switch. Clicking a
  row, bell entry, or **HISTORY** opens History filtered to **DESKTOP** with
  the thread selected; desktop rows show **NEW** until opened, and the detail
  pane has **OPEN DESKTOP WINDOW** for when you prefer the desktop app. The
  first scan sets a baseline so old threads do not notify. The scan timer runs
  faster while desktop threads work (2.2 s) or exist (3.5 s). The background
  scan now merges desktop threads into History, Stats, and Visual instead of
  dropping them after the first scan, and Visual Overview uses the same blue
  desktop accent. Full desktop chat text stays cloud-only and is not local.
- Agents screen (`Ctrl+9`, primary rail): native viewer and composer for the
  shared `agent2agent` (`a2a`) git mailbox. Reads hub messages, receipts, state,
  and notes directly on a background thread; shows threads oldest-first with
  reply, ACK, and DONE; composes messages, asks, and tasks with kind and
  priority; shows open-for-me work, shared notes, agent activity, runs
  **MARK ALL READ** (`a2a inbox`), and syncs through the `a2a` CLI. Missing
  hubs show setup steps instead of errors. The compose card has clickable
  **TO** agent chips plus **ALL** to fill the target. Message parsing accepts
  CRLF checkouts, and future queue/recovery file versions (even with a changed
  schema) are never overwritten or deleted.
- Account logout and clear: CONFIG → CLI ENGINE & ACCOUNTS has per-slot
  **LOG OUT** / **CONFIRM LOG OUT** for logged-in or held slots (deletes the
  live and held credentials files, turns the slot off), **LOG OUT ALL** /
  **CONFIRM LOG OUT ALL** in LOGIN LIMITS (refuses live chats, clears every
  CLI login and held copy, resets enabled slots), and the DECK launcher has
  **USE THIS SLOT** and **LOG OUT** for held slots and **LOG OUT** for
  logged-in slots. Any armed logout resets when an account is held, used,
  turned on or off, or locked; a partial file-removal failure refreshes the
  real state and reports it instead of claiming success. LOGIN LIMITS lists
  signed-in Freebuff Desktop emails with the Settings → Account sign-out step;
  BuffDeck never changes desktop sign-in files. Account help copy now explains
  HOLD versus LOG OUT without the old "never 4" wording.
- Discoverability: the top bar has a **COMMAND** chip that opens the `Ctrl+K`
  palette (Search icon only on narrow windows). The top-bar toast now shrinks
  in the middle slot so it never pushes COMMAND, NIGHT, bell, or the clock off
  the bar. CONFIG account rows stack their buttons under the account info on
  windows narrower than 900 px. The old 0.2 plan moved to
  `docs/archive/ROADMAP-0.2.md`; `docs/ROADMAP-1.0.md` and
  `docs/ACCOUNT-GUARDRAILS.md` now match the app.
- UI polish: the MORE rail stays collapsed once closed while keeping the active
  extra screen visible; VISUAL OVERVIEW lists pending and claimed tasks before
  finished ones and asks for a second click before forgetting a note; CHECKUP
  moved to CONFIG → ADVANCED and REDUCE MOTION copy now matches the sample dot;
  overlays and dialogs fit narrow windows and scroll on small heights; future
  queue and recovery file versions are never overwritten.
- Usage-aware task routing: `RouteAccount.tokens_today` is filled from today's
  real token use, so `task next` and `task dispatch` pick the worker with the
  lowest use instead of always the lowest slot. The enabled brain account is
  never a worker; both return a `why` field.
- Task leases: claimed tasks expire after 60 minutes (`TASK_LEASE_MS`) when
  the owner has no working chat and go back to `pending` (or `failed` after 3
  tries) with a `status` memory note. A failed send no longer uses a try, and
  auto-dispatch backs off 2 seconds after a skip.
- Task ownership: `task done` / `task fail` are checked against the caller's
  slot (owner, brain, or slot-less caller only); `task claim` checks that the
  slot is signed in, idle and not the brain.
- Brain failover: on a repeated quota or rate-limit error, the brain switches
  to another signed-in idle account (up to 3 per away session), keeps
  away/night mode on, asks the new brain to continue, and records a memory
  note. The quota guard reads only the last 12 screen lines.
- Memory hygiene: `memory rm <id>`, `memory prune [--kind K] [--keep N]`, a
  **FORGET** button per note in VISUAL OVERVIEW, multi-word ranked `memory
  search`, and ranked memory context for the brain and task prompts.
- Task and memory events are mirrored on the shared bus topics `tasks` and
  `memory`. The task revision wakes a sleeping brain with `task update`.
- Night mode: `night_end_reason` shown in `night status` and the fallback
  report; invalid `night schedule` pairs are refused; night mode rolls back
  if its first instruction cannot be queued; the recheck queues a tick; the
  restart budget resets after a working tick; report freshness checks mtime.
- Cross-PC hardening and polish: peer trust adds **AGENT** (chat prompts,
  coordinator leases, file claims; default for new pairs, and old `messages`
  rows load once as AGENT) while **MESSAGES** is passive only (mail and bus);
  remote `/msg` prompts are limited to 10 per peer per minute; remote claims
  are mirrored on bus topic `claims` so another PC's active claim blocks the
  same path; bus pull stops at the first event it cannot store and keeps the
  cursor before it; pairing, unpairing and pairing codes over the loopback
  port require `"human": true`; secrets (Bearer tokens, API keys, `token=...`,
  pairing codes) are redacted from mail, bus, messages, tasks and memory;
  brain quota errors pause task dispatch to that account for 15 minutes;
  new installs hide prompts and titles on `/fleet` by default; task rows
  record why an account was picked.

### Changed

- Freebuff caps are now hard 1 CLI + 1 Desktop on every plan; the paid
  "more accounts" uplift is ignored. Night mode auto-off is 6 hours (was 10).
- Freebuff away/night/auto-dispatch/queue/injection automation is off by
  default and requires explicit fair-use and automation acknowledgements.
- Default screen is WORKBENCH; existing screens remain reachable and `DECK`
  is kept.
- Audit follow-up: Freebuff fair-use/2-Desktop gate now also covers plain-login
  tabs; turning the Freebuff CLI slot off blocks Deck/WORKBENCH/login paths;
  `LOG OUT ALL` resets one enabled account; provider PTY sessions stop on app
  shutdown and have a STOP control; draft saves are coalesced (250 ms) and
  flushed on tick/shutdown, and `.bak` is never overwritten by a corrupt main;
  non-Freebuff slots default OFF; stale paid-uplift messages removed; docs
  corrected for actual sidebar scope, local-only mesh notes, and the WB9
  provider-worker automation gap.

### Fixed

- Partial `provider_slots` JSON entries no longer inherit Freebuff CLI
  placeholder labels/roles/model hints; CONFIG account wording now states the
  hard cap on every plan instead of stale paid-plan/free-plan uplift text.
- WORKBENCH at 420×800 no longer clips STOP/RELAUNCH or overlaps the composer
  draft badge (terminal header wraps; draft badge hidden on narrow windows),
  and project access stays available through the compact PROJECTS strip.
- Audit hardening for worker jobs: strip terminal control bytes and redact
  common secrets before storing/printing prompts; reclaim stale/dead-owner
  locks and quarantine corrupt queue files; mark a job `sending` before typing
  so a failed status write cannot retype it; throttle idle queue reads.
- Task routing ignored token use because every candidate was passed 0.
- A claimed task could stay stuck forever after a worker crash.
- A task could be closed by an account that did not own it.

## [1.0.0] - 2026-12-18

### Added

- Windows port merged into main: platform layer (`src/platform.rs`), Win32
tiler, `DESK 2`, and portable PTY, notify and instance shims. CI runs
`cargo check` and `cargo test` on Windows.
- Account guardrails: accounts 1–2 on by default, 3–4 opt-in (`TURN ON`), at
most 2 on at once, optional `LOCK`, and `enforce_cli_in_on` holds off-account
logins first.
- Any-slot accounts: `HOLD` / `USE` / `SIGN IN` swap any slot under the count
cap; the cap is on signed-in accounts, not slot numbers.
- Night mode: auto-picks a signed-in lead agent, restarts a dead brain chat up
to 3 times, writes `MORNING.md`, and stops away/night ticks after repeated
quota or rate-limit errors. Deck shows a MORNING REPORT banner.
- Autopilot task list and shared memory store with CLI (`buffdeck-msg task`,
`memory`) and control routes; brain playbook and prompts use them.
- Simpler layout: rail shows 4 main screens plus MORE; narrow windows hide
secondary buttons and keep account tabs visible; CONFIG folds templates,
budgets, rules, backup, checkup and shortcuts behind ADVANCED.
- `link` e2e suite: LAN mail, shared bus and `/pair/auto` route between two
paired loopback instances.

### Changed

- `scripts/e2e.sh` chats and brain suites run with the two default on accounts
(a1, a2).
- README limits, account guardrails docs and the 1.0 roadmap updated.

### Added

- Design pass: the top bar shows a quiet **BRAIN** chip on every screen while
  the brain is on or night mode is active (state, account, pending tasks and
  unread mail; click opens the brain dialog); History shows one calm empty
  state when there are no chats yet; the rail labels are larger and easier to
  read; the app background has a soft vertical wash.
- Fixed CONFIG cards being clipped in the scroll area (cards and page headers
  no longer shrink in flex columns).
- Autonomous powerhouse wave: away and night mode auto-dispatch pending tasks
  to idle signed-in accounts (at most once per 15 s, skips tasks with 3
  tries, prompt includes recent project memory); closing a task writes a
  `status` note to shared memory; scheduled night mode (`buffdeck-msg night
  schedule 23:00 07:00|off`) starts and stops night mode from the local clock;
  `buffdeck-msg brain auto-dispatch on|off` and an **AUTO-DISPATCH** button in
  the brain dialog; the dialog shows the night schedule.
- Brain power wave: tick prompts carry a compact `Work:` block (tasks, next
  task, unread mail, queue, idle accounts, recent memory) and point at tasks
  or mail first; a sleeping brain wakes on a new task, unread mail, or a new
  bus message; night mode writes a fallback `MORNING.md` from tasks and memory
  when the brain did not; the brain dialog shows the work state with **WAKE
  BRAIN** and **RUN NEXT TASK**; `buffdeck-msg brain status` prints the work
  line.
- Task priority and dispatch: `task add --priority high|normal|low`, priority
  order in `task next`, and `buffdeck-msg task dispatch [--to aN]`
  (`POST /ctl/task-dispatch`) that claims the next task and sends it to an
  idle signed-in account with the `task done` / `task fail` commands.
- Prompt recovery for lost or removed queues: prompts that leave a queue without
  being sent (CLEAR, DELETE, tab close, STOP) are saved in
  `prompt_queue_recovery.json` and can be restored. The **PROMPTS** screen
  (`Ctrl+7`) is a History-like manager for saved queues and recovered batches
  with search, full text, copy, edit, reorder, restore, dismiss, and clear.
- The recovered Freebuff Desktop queue for `bindles2@gmail.com` (4 prompts from
  3 chats) is exported to `~/.config/buffdeck/recovered_desktop_queue.json` and
  `~/Desktop/recovered-freebuff-desktop-queues.json`, and seeded into the
  recovered list.
- **VISUAL OVERVIEW** screen (`Ctrl+8`): a desktop-style control room with KPI
  tiles, saved-prompt strip, live window cards (status, model, folder, last
  prompt, last answer, context bar, queue badge, actions), account launchers,
  and recent chats. Deck is unchanged.
- Graphical **CHAT** mode in Visual Overview: rich timeline with user bubbles,
  agent cards, thinking blocks, tool pills, completion/credits, context use,
  and a composer. Enter follows the prompt mode (BuffDeck queue when on, CLI
  text when off); Alt+Enter or **BYPASS** sends ESC CR to skip the queue.
- One-step Linux install: `scripts/install.sh` copies `buffdeck` and the
  `buffdeck-msg` wrapper to `~/.local/bin` (or `--prefix DIR`), installs
  `buffdeck.desktop` and the `buffdeck.svg` icon, and refreshes the desktop and
  icon caches. It works from a release archive or a source checkout.
- `buffdeck --version` prints `buffdeck <version>` and exits.
- `packaging/buffdeck.desktop`, `packaging/buffdeck.svg`, and an MIT `LICENSE`.
- End-to-end test harness: `scripts/e2e.sh [tabs|ui|threads|restart|lan|lifecycle|all]`
  drives the real debug binary under a headless sway compositor, with
  `scripts/fake-freebuff` as a stand-in CLI and `grim` for screenshots. The
  suites cover tabs and auto-replies, all eight screens (MESSAGES with a seeded
  thread; PROMPTS and VISUAL seeded, plus a live CHAT transcript turn),
  threads/follow-ups/teams (including a cancelled message, its retry,
  and the final answer in one thread timeline), restart and retry, two-instance
  LAN messaging on one PC (including a broadcast with one live and one offline
  target that exits 2), and lifecycle (single instance, window close cleanup,
  restore session, stale lock, SIGTERM).
- CI workflow (`.github/workflows/ci.yml`): on every push and pull request, runs
  `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`,
  `cargo build --release`, and the E2E suites.
- Release workflow (`.github/workflows/release.yml`): a `v*` tag builds and
  uploads `buffdeck-x86_64-linux.tar.gz` with a `.sha256` file, takes the
  release notes from this file, and publishes a GitHub Release.
- LAN discovery test seams: `BUFFDECK_DISCOVERY_PORT` overrides UDP port 8790
  and `BUFFDECK_NO_DISCOVERY=1` turns discovery beacons off.
- Background scan engine (`src/scan.rs`): one worker thread does history and
  desktop scans with an incremental chat cache and a desktop SQLite cache keyed
  by file modification time and size, returns generation-tagged `Arc` results,
  and serves live-tab lookups from the same cache. Startup opens the window
  first; History, Stats, and Fleet show a scanning state until the first result.
- `buffdeck --scan-bench [N]` synthetic history benchmark (default 500 chats)
  reporting cold, cached, one-chat-change, live-lookup, and stats-recompute
  timings.
- Window bounds, last screen, and active account tab are saved in
  `ui_state.json` and restored on start, clamped to a connected display
  (`src/ui_state.rs`).
- Single-instance lock (`src/instance.rs`): `instance.lock` holds the PID and
  process start time; a second launch prints `BuffDeck is already running
  (pid N)` and exits 0 without touching `ctl.env`; stale locks are replaced.
- One clean shutdown path for window close, SIGTERM, and SIGINT: stops every tab
  (SIGTERM, then SIGKILL after up to 0.7 s), settles pending messages as
  dropped with reason `BuffDeck closed before a reply arrived`, removes
  `ctl.env` and `instance.lock`, and flushes `ui_state.json`.
- Session restore (`src/restore.rs`): a clean exit saves the running tabs
  (account, folder, chat ID) in `restore.json`; the next start shows a
  **RESTORE SESSION** banner on Deck with **RESTORE SESSION** and **DISMISS**,
  and resumed tabs start in their saved folder, with `--continue <chat-id>`
  when the tab had a chat. The offer stays when no tab can start or when you
  close BuffDeck without choosing. `BUFFDECK_DEV_RESTORE=1` debug hook.
- Signed LAN messages and pairing (`src/peers.rs`): per-peer pairing with a
  6-digit one-time code (5-minute expiry) in CONFIG → FLEET or with
  `buffdeck-msg pair-show` / `pair <pc> <code>`; `peers.json` (mode 0600)
  stores the 256-bit keys. Every `/msg` and `/msg-reply` is signed with
  HMAC-SHA256 over method, path, timestamp, nonce, and body; missing or wrong
  signatures, timestamps over 60 s off, reused nonces (2-minute window), and
  unpaired peers get HTTP 403. `/fleet` stays readable; **HIDE PROMPTS AND
  TITLES ON /fleet** removes prompts, chat titles, and agent tasks from the
  snapshot. Old `msg_key` values migrate once to the paired peer `legacy` and
  are removed from `settings.json`.
- Offline mailbox (`src/mailbox.rs`): outgoing LAN messages carry a delivery
  state (`queued`, `sent`, `delivered`, `answered`, `dropped`, `expired`) with
  attempt count and last error saved in `messages.json`. A message to a peer that
  cannot be reached retries with backoff (5 s, 15 s, 45 s, 2 min, then every
  5 min) until `--hold N` (default 60 minutes) and drops with
  `no answer within N minutes`; it is sent at once when the peer is back.
  Queued messages with hold time left resume after a clean restart, and keep
  their thread id and broadcast id when delivered. Failed reply and drop-notice
  forwards retry too. `buffdeck-msg send-now <id>`, and the FLEET card shows
  QUEUED rows with SEND NOW and CANCEL.
- Message threads and the MESSAGES screen (`src/threads.rs`,
  `src/views_messages.rs`): every message carries a thread id; replies,
  retries, and `buffdeck-msg followup <id> "<text>"` stay in the same thread,
  and `--new` starts a new one. `ask` and `send` print `#<id> thread <tid>`;
  `buffdeck-msg list --thread <tid>` prints the ordered timeline. The MESSAGES
  rail screen (also `Ctrl+6`, the command palette, and last-screen restore)
  lists threads by participants and state (waiting, answered, dropped), groups
  broadcast threads, filters by state, participant, and text, and opens a
  timeline of prompts, attempts, drops, retries, answers, follow-ups, and
  cancellations. Actions: compose a new message or `@team`, reply/follow up in
  the thread, `COPY ID`, `EXPORT MD` (writes `exports/<tid>.md` and copies it),
  and two-step `CLEAR OLD` (keeps waiting messages). Answers to messages sent
  from the screen stay in the log and thread (no dropped row). The broadcast
  detail shows target, state, latest answer, and thread id in columns.
  `--with-context` adds a short single-line handoff block (`[BuffDeck context]
  sender: … · folder: … · title: … · last prompt: … · last reply: …`, capped at
  600 characters) from the sending tab's live chat.
- Named teams and broadcasts (`src/teams.rs`): `buffdeck-msg team list|add|rm`
  stores teams in `settings.json` (1–12 targets, name letters/digits/`_`/`-`).
  A team or comma list sends one broadcast with one broadcast id, one thread
  per target, and at most 12 targets. `ask` and `send` accept `@name` anywhere
  a target is accepted (including the MESSAGES compose card and comma lists).
  `ask @team` waits and prints one summary
  (`broadcast <id>: X answered, Y pending, Z failed`) with one line per target,
  and exits 0 only when every target answered (else 2; refused requests exit
  1). The MESSAGES compose card shows team chips, the DECK message box shows
  team chips, and the FLEET card's `+N more` opens MESSAGES.
- Terminal scrollback, search, selection copy, and wheel/PageUp scrolling on
  Deck, with up to 5000 vt100 scrollback lines kept in memory per session.
- History answer search, account/desktop/date/TOOLS filters, pins, tags, and
  notes saved in `history_meta.json`, and Markdown export to
  `<buffdeck_home>/exports/` (default).
- Deck **GET STARTED** checklist, **PINNED CHATS** strip, persistent
  **AGENT MESSAGE** panel conversations with **FOLLOW UP** and **CANCEL**,
  **COMPARE** mode across several targets, and prompt templates with a fill-in
  form.
- CONFIG **TEMPLATES**, **BUDGETS**, **RULES**, **BACKUP & RESET**, and
  **CHECKUP** cards; real CLI version detection, **UPDATE**, **ROLL BACK**, and
  the **DAILY UPDATE CHECK** switch; UI scale presets (90/100/110/125%) and
  **REDUCE MOTION** in **APPEARANCE**. UI scale covers buttons, pills, inputs,
  icons, page headers, and the terminal font and cells.
- Rules refuse an unknown template or one with `{{field}}` fields when added,
  report refusals in the card with a throttled toast and desktop notice, and
  write an action row for start-session runs.
- Stats range pills (7D/14D/30D), **TODAY DIGEST** card with **COPY DIGEST**,
  budget bars, and a credits trend chart.
- Attachments: `buffdeck-msg --file`, inbox copies (mode 0600, 7-day cleanup),
  signed `/msg-file` fetch, and a **FILES** block with **COPY PATH**.
- Prompt templates on the helper CLI: `buffdeck-msg --template <name> key=value`.
- Remote control on trusted peers: per-peer trust strip, **START**, **RESTART**,
  and **STOP** on CONTROL peers, signed `POST /ctl-action`, approval strip,
  5 s per-peer rate limit, and a `LogState::Action` row in the message log.
  New requests toast from the app tick and add to the FLEET rail badge; sent
  actions run on a worker thread; APPROVE re-checks CONTROL trust and login.
- Unit tests for terminal scrollback, history filters/pins/notes/export,
  templates, budgets, rules, backup/reset, CLI release checks, onboarding,
  digest, compare, attachments, and remote control (213 tests in total, plus
  the ignored `snapshot_bench`).
- Threads E2E suite covers `--template` (fill, missing field, unknown name) and
  `--file` (inbox copy, mode 0600, thread file line, missing file, 6-file cap).
- Unit tests for threads, follow-ups, broadcast groups, handoff context, and
  CLEAR OLD (`control::tests`), plus the threads and teams modules, the
  instance lock (7), the restore file (3), the delivery mailbox (9), delivery
  decisions, typed log states, and small-log PID lookups.
- LAN auto-pair (`POST /pair/auto`): two online PCs with sharing on pair
  without a code when both firewalls allow the ports. The PC with the lower
  beacon id offers a fresh key; the receiver checks the sender through `/fleet`
  and the TCP source IP. **AUTO-PAIR ON/OFF** on the Fleet sharing strip;
  **UNPAIR** adds the PC to `removed_peers`; `auto_pair` defaults to on.
- Passive cross-account mail (`src/mail.rs`): `buffdeck-msg mail send/read/status`,
  `/ctl/mail-send`, `/ctl/mail-read`, `/ctl/mail-status`, and signed `POST /mail`
  from paired PCs. One-line text (2000 chars), 30 sends per minute per sender,
  100 unread per slot, 500 saved; no chat start, no prompt, no LLM call.
- Shared agent bus (`src/bus.rs`): an append-only topic log shared by every
  account and synced to paired PCs over signed `POST /bus`. Commands:
  `buffdeck-msg bus post/read/wait/status`; `bus wait` blocks until a new event
  arrives (exit 2 on timeout). Topics `a-z 0-9 . _ -` up to 32 chars; 2000
  chars per event, 60 posts per minute per sender, 1000 saved events.
- Night mode (`src/night.rs`, `docs/NIGHT-MODE.md`, `docs/NIGHT-TASKS.md`):
  the **NIGHT MODE** top-bar chip and `buffdeck-msg night on/off/status` turn
  on the brain with away mode, send the night task list, keep the PC awake with
  `systemd-inhibit`, wake an idle brain after 10 minutes, and end after 10
  hours or when the brain is turned off.
- FLEET **QUICK PROMPT** card for any local or online paired account, with
  fallback to the first available target when the chosen chat goes offline,
  a waiting row with **CANCEL**, and a **PAIR A PC** card whose **PAIR** button
  needs a PC name and a 6-digit code. Fleet also shows unread mail per account,
  the last auto-pair result, and the LAN ports.
- History **FIND CURRENT CHAT**: clears filters, selects the open chat, sorts
  open chats first, and shows an amber hint when the open chat is not indexed
  yet.
- Account login caps (`src/account_limits.rs`, `docs/ACCOUNT-GUARDRAILS.md`):
  the free plan keeps at most 2 CLI and 1 desktop account signed in; extra CLI
  credentials are held in `<buffdeck-home>/held-accounts/account-N/credentials.json`
  (mode 0600) and restored only when a paid plan is detected
  (`BUFFDECK_PAID_PLAN=1` or `<buffdeck-home>/paid_plan`) and **ALLOW MORE
  ACCOUNTS** is on. The control is greyed with an inline hint on the free plan.
- Prompt queue **AI ASSIST**: the deck queue panel and
  `buffdeck-msg queue assist [--tab N] <text>` ask the brain to shape a rough
  prompt into up to 3 queued prompts; the button now says inline why it is off
  when no brain account is signed in.
- Autopilot task list (`src/autopilot.rs`): `<buffdeck-home>/tasks.json` with
  status values `pending`, `claimed`, `done`, `failed`. Commands:
  `buffdeck-msg task add <title> [--detail <text>] [--project <name>]`,
  `task list [--status S] [--project P]`, `task next` (claims the oldest
  pending task for the idle signed-in account with the lowest tokens used
  today), `task claim <id> <aN>`, `task done|fail <id> [result]`,
  `task reopen <id>`, `task rm <id>`. Routes: `/ctl/task-*`. Limits: 500
  tasks, 200-char title, 2000-char detail and result; local file, no tokens.
- Shared memory store (`src/memory.rs`): `<buffdeck-home>/memory.json` for
  decisions, status, handoffs, and notes. Commands:
  `buffdeck-msg memory add <kind> <text> [--project P]`,
  `memory read [--project P] [--kind K] [--limit N]`, `memory search <words>
  [--project P]`. Routes: `/ctl/memory-*`. Limits: one line, 2000 chars, 1000
  notes kept, kinds lowercase up to 24 chars; local file, no tokens.
- `docs/AUTONOMY.md`: how Buffy uses tasks, memory, mail, and the bus to run
  the command center with little or no human input, and how idle account
  work is routed across signed-in accounts.
- `docs/CROSS-PC.md`: LAN ports, Linux and Windows firewall commands,
  auto-pair and manual pairing, mail and bus, and the cross-PC build flow.

### Changed

- Notifications: a bell in the top bar keeps the last 50 events (replies, dropped
  messages, turn ended, saved peer offline) with an unread count; opening the
  list marks them read. Desktop notifications use `gdbus` or
  `BUFFDECK_NOTIFY_CMD` and fire only when the window is not focused. Each kind
  has a switch in CONFIG → NOTIFICATIONS.
- Command palette (`Ctrl+K`) with search over one action registry; global
  shortcuts `Ctrl+1`…`Ctrl+6`, `Alt+1`…`Alt+4`, `Ctrl+Shift+M`, and `F1` work
  from any focus; the F1 shortcut sheet and CONFIG → ABOUT & SHORTCUTS read the
  same registry.

- The installed `buffdeck-msg` wrapper now finds `buffdeck` through
  `BUFFDECK_BIN` or `PATH` first (the binary that installed it is only a last
  resort), so moving the binary does not break the helper.
- The tree is formatted with `cargo fmt`, and all clippy warnings are fixed.
- Terminal snapshots are cached per output byte count, grid size, and cursor
  focus and returned as `Arc<ScreenSnapshot>`; rebuilding no longer allocates
  per cell, and `render_terminal` skips blank trailing rows and uses
  `SharedString` runs. On the dev PC the cached call costs about 30 ns and a
  rebuild about 105 µs (down from about 178 µs).
- `run-state.json` is streamed with a typed reader that ignores unknown keys;
  `chat-messages.json` and `log.jsonl` use typed readers with a JSON value
  fallback. With `--scan-bench 500`, a cached full scan takes about 2.7 ms
  against about 70 ms for the cold scan (25×), and a one-chat change about
  4.7 ms.
- Palette contrast pass: `muted` and `faint` are raised in all three themes and
  Daylight accents are darker, so every text role and accent color reaches at
  least 4.5:1 on `bg`, `bg_deep`, `panel`, `panel_hi`, and `card`.
- Ghost button borders and hover fills are stronger, and the input focus
  border is more visible.
- History shows **NO CHATS YET** with an empty or missing history and **NO
  CHATS MATCH** only when a search or filter hides results.
- The Deck account heading shows `ACCOUNT N` alone for default profile names
  (no more `ACCOUNT 1 · ACCOUNT 1`), and the Config header pill reads **ENTER
  OR SAVE TO APPLY**.
- Auto-replies have one owner: removed `auto_due`, `auto_reply_pending`, and
  `auto_reply_since`; the per-turn `turn_answers` loop is the only caller of
  `finish_turn`.
- Message log entries use `LogState` (`answered`, `dropped`, `retried`) instead
  of a string; old `messages.json` files load unchanged. Drop rows and log
  entries are built through `Dropped::from_pending`, `from_saved_pending`,
  `from_log`, `bare`, `outgoing`, and `LogEntry::from_dropped`, with one
  `Dropped::new` constructor.
- The prompt delivery decision (`inject_ready`, the 0.5 s gap, and the tab
  start/dead grace checks) moved next to the queue in `control.rs`
  (`TabPhase` → `InjectAction`); `AppView::deliver_injections` only applies the
  action.
- Fixed `history::log_has_pid` for small logs: it now checks every line, so a
  resumed chat's appended PID is found.
- Fixed session restore to start each tab in its saved folder, not the last
  typed folder; a finished turn with no text still answers a pending message
  with the "no text reply" placeholder.
- The instance lock is created by hard-linking a fully written temp file, so a
  concurrent launch never sees an empty lock and replaces it.
- An unknown `state` string in `messages.json` no longer fails the whole log
  load; the row is kept and shown in no list.
- On shutdown, BuffDeck waits up to 0.3 s for drop notices of remote pending
  messages to go out before it exits.

## [0.2.0] - 2026-12-16

First tagged baseline.

### Added

- Native GPUI desktop deck for four Freebuff CLI account tabs with real PTY
  sessions, tab start, stop, restart and resume, and login-state detection.
- Fleet screen and LAN fleet server and poller: `/fleet` snapshots, UDP
  discovery on port 8790, saved peers, **SHARE ON LAN**, and `--fleet-json`.
- Agent messages: `buffdeck-msg` helper (`list`, `ask`, `send`, `reply`,
  `retry`, `cancel`), message router, turn-end auto-replies, a saved message
  log in `messages.json`, pending and dropped rows, and an optional message key
  for LAN posts.
- INSPECT side panels (AGENT MESSAGE, NOW, AGENT TREE, PULSE) and a layout
  editor with saved layout version 2.
- History screen with CLI chat parsing, search, tools filter, and step detail;
  read-only reader for Freebuff Desktop threads.
- Stats screen with KPI tiles, 14-day charts, project and account breakdowns.
- Config screen: CLI engine and accounts, desktop app, names, fleet, agent
  messages, appearance (three themes), about and shortcuts.
- 9 unit tests covering message routing, history parsing, message targets,
  prompt delivery timing, and layout migration.
