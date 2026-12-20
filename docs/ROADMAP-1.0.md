# BuffDeck 1.0 roadmap

Status: **1.0.0** on main, with the build loop, the AGENTS `agent2agent` mailbox
screen, desktop activity, the account logout pass and the final polish wave
committed locally. Tag and push wait for the user's OK.

The old 0.2 plan is archived at `docs/archive/ROADMAP-0.2.md`. This file is the
current plan for a finished, polished **1.0.0** that the user can run every day
on Linux and Windows. It lists only what matters for 1.0, and each card has an
owner area, a size (S ≤ 1 day, M 2–4 days, L 1–2 weeks), and a check that can
fail.

## What "1.0" means

1. One build runs on Linux and Windows from the same main branch, with green
   tests on both.
2. One command installs it, it opens from the app menu, and it never runs twice.
3. A prompt reaches any signed-in account or paired PC, and the answer comes
   back, or the user sees exactly why.
4. The layout is simple: 5 main screens plus MORE, readable on a narrow window,
   with advanced settings folded away.
5. Any account slot can be active; the cap is on how many are signed in at once
   (2 CLI + 1 desktop free, 4 CLI + 2 desktop paid opt-in).
6. Night mode is powered by a chosen signed-in agent, survives one crash,
   writes `MORNING.md`, and stops safely on time or quota.
7. The AI can take tasks, keep memory, mail, bus and queue work while the user
   is away, and never touches secrets, account settings, pairing or remote
   approval.
8. Docs match the app; no stale limits, no missing steps, no secrets in logs,
   mail, bus, tasks, memory or commits.

## Where we are now

| Area | State |
| --- | --- |
| Core deck | 4 CLI slots, 3 chats per slot, real PTY, scroll/search/copy, restore session, single instance |
| Screens | Deck, Fleet, Agents, Stats, History, Config, Messages, Prompts, Visual Overview; rail shows 5 main + MORE |
| Agent mailbox | Native AGENTS screen (`Ctrl+9`): direct offline reads of the `agent2agent` git hub, threads, open asks/tasks, notes, send/ask/task, reply, ACK/DONE, MARK ALL READ, TO agent chips, and SYNC through the `a2a` CLI; **IMPORT TO TASKS** turns open asks/tasks into autopilot tasks and closed tasks reply with results and a `done` receipt |
| Accounts | Free/paid caps, held logins, any-slot HOLD / USE / SIGN IN, per-slot **LOG OUT**, **LOG OUT ALL**, desktop sign-in email list with Settings → Account guidance, desktop cap helper |
| Prompting | Prompt queue, AI assist, templates, compare, rules, budgets, digest, prompt recovery |
| LAN | Discovery, signed messages, auto-pair, manual pair, trust levels, remote actions with approval, attachments |
| Zero-cost agent link | Passive mail, shared agent bus, quick prompt from any PC, unread counts, shared `a2a` mailbox |
| Autonomy | Brain mode, away ticks, night mode (lead agent, restart up to 3x, `MORNING.md`), task list with dependencies and verify commands, shared memory, **Build Loop** (plan → build → verify → review → done with capped rounds) |
| History | Unified CLI + Desktop history, search, filters, pins, notes, export, FIND CURRENT CHAT; desktop activity arrives in DECK, the bell, and notifications with blue **DESKTOP** marks |
| Quality | 559 unit tests, 30 e2e suites, diagnostics/doctor, backup/reset, CLI update/rollback, installer |
| Windows | Platform layer, Win32 tiler, and guardrails merged into main; GitHub Actions CI runs Linux and Windows checks |
| Discoverability | Top bar **COMMAND** chip opens the `Ctrl+K` palette (`Search` icon only on narrow windows); CONFIG and DECK account actions use plain wording |

## Completed for 1.0

### R — Release and integration

- [x] **R1. Merge the Windows port into main (L).** Combine `win-port-on-main`
  with main into one linear branch. Keep both sides: `platform.rs`, Win32
  tiler, `desk2`, guardrails (`enabled_accounts`, `locked_account`,
  `account_block_reason`) **and** the count-based any-slot logic
  (`hold_cli_slot`, `restore_cli_slot`, `pick_slot_to_hold`, `use_cli_slot`).
  The cap stays on active count, not on slots 1–2. Check: `cargo test` on Linux
  and Windows; `scripts/e2e.sh all`.
- [x] **R2. CI gates (M).** GitHub Actions on push and PR: Linux format, lint,
  tests and end-to-end run; Windows check and tests. Check: a red PR fails; a
  green PR passes.
- [x] **R3. Version 1.0.0 (M).** `Cargo.toml` is at 1.0.0, `CHANGELOG.md`
  tracks the release, the Linux release archive has a SHA-256, and
  `scripts/install.sh` installs it. Tag `v1.0.0` and push only after the user
  says OK (see R5).
- [x] **R4. Docs cleanup (S).** The old 0.2 plan is archived at
  `docs/archive/ROADMAP-0.2.md`; README test count and limits were updated;
  `docs/NIGHT-LOG.md` records real runs. This roadmap replaces stale baseline
  notes. Check: read-through; no stale claims.

### C — Cross-PC reliability

- [x] **C1. LAN e2e for the new link (M).** `scripts/e2e.sh link` covers
  auto-pair, mail send/read, bus post/read/wait, and Fleet quick prompt between
  two instances on loopback.
- [x] **C2. Real Linux ↔ Windows smoke (M).** On the pair
  `ASUS-TUF-Z790` ↔ `bindles-alienware-aurorar13`: auto-pair, quick prompt both
  ways, mail, bus, night mode on one PC while the other stays paired. Result is
  recorded in `docs/NIGHT-LOG.md` (no secrets or codes).
- [x] **C3. Pairing code UI flow (S).** With auto-pair off, FLEET shows a code
  on one PC, takes name + code on the other, and enables **PAIR** only for a
  valid 6-digit code. Manual two-PC check recorded in `docs/NIGHT-LOG.md`.
- [x] **C4. Firewall and port check (S).** LAN ports (TCP fleet port, UDP 8790)
  are open on both PCs; allow commands stay current in `docs/CROSS-PC.md`.

### A — AI takeover and autonomy

- [x] **A1. Night mode real smoke test (M).** With a signed-in brain: turn
  NIGHT MODE on, confirm `systemd-inhibit` runs, the brain chat starts, a tick
  arrives, `brain idle` wakes after the recheck, a killed brain chat restarts
  (up to 3x), `MORNING.md` is written, and off/expiry stops the inhibitor.
  Recorded in `docs/NIGHT-LOG.md`.
- [x] **A2. Tasks and memory in the UI (M).** VISUAL OVERVIEW shows the
  autopilot task list and recent memory notes with add, done, reopen, and
  two-click forget, so the user does not need the CLI. Checked with
  `cargo test`, screenshot, and the `autopilot` e2e suite.
- [x] **A3. Brain cost and quota guardrails (M).** Stop or pause away/night
  ticks on repeated quota or limit errors, respect budgets, and show why in the
  brain dialog. Covered by unit tests; no tick loop on error.
- [x] **A4. Morning report surface (S).** When night mode ends and
  `MORNING.md` exists, Deck shows a short summary banner/button that opens the
  report.
- [x] **A5. Any-slot brain and guardrail merge (S).** The brain can be any
  signed-in slot (A1–A4); held or locked slots are refused with a clear message,
  and night mode auto-picks a usable signed-in agent.

### U — UI polish and simplicity

- [x] **U1. Config advanced fold (M).** Top cards (CLI accounts, fleet, machine,
  theme, notifications, names) stay open; templates, budgets, rules, backup,
  checkup, and shortcuts fold behind **SHOW ADVANCED**.
- [x] **U2. Narrow-window pass on all screens (M).** List and detail panes stack
  under 780 px, header actions wrap below the title, empty states wrap, and
  AGENTS uses a compact scrolling layout. Checked with the `narrow` (960×700)
  and `tiny` (420×800) e2e suites.
- [x] **U3. Click-driven e2e for key buttons (M).** `scripts/e2e.sh clicks`
  sends real pointer events through a Wayland virtual-pointer helper: MORE rail
  → STATS, NIGHT MODE on/off, Brain dialog CLOSE, HOLD in CONFIG, and FIND
  CURRENT CHAT in HISTORY. USE, LOG OUT, and the FLEET approval strip remain
  covered by unit tests and screenshots, not simulated clicks (LOG OUT click
  coverage is added in R5 if it can be placed without fragile coordinates).
- [x] **U4. First-run flow (S).** A new user sees: install CLI → sign in any
  slot → start a chat → prompt from Fleet. The GET STARTED checklist points to
  the next action only.
- [x] **U5. Readability pass (S).** Fonts fall back cleanly, contrast passes on
  all 3 themes, UI scale 90–125% does not clip, and motion copy matches the
  single sample animation. Checked with `scripts/e2e.sh scale`.

### Q — Quality and safety

- [x] **Q1. Desktop cap wiring (M).** `desktop_accounts_to_hold` is defined and
  tested; desktop sign-ins are counted, listed, and shown against the limit.
  BuffDeck never changes Freebuff Desktop sign-in files; CONFIG shows the emails
  and directs the user to Settings → Account.
- [x] **Q2. Secret and privacy audit (S).** Logs, mail, bus, tasks, memory,
  diagnostics, and error toasts redact or avoid tokens, cookies, credentials,
  and pairing codes; redaction tests cover the stores.
- [x] **Q3. Crash and restart pass (S).** Restore offer, dropped-message retry,
  queue persistence, and stale lock handling are covered by
  `scripts/e2e.sh restart lifecycle`.
- [x] **Q4. Startup and scan speed (S).** Numbers and method are in
  `docs/PERFORMANCE.md` (cold start median 273 ms; scan bench cold 20.2 ms,
  warm 1.0 ms; snapshot rebuild 108 µs).
- [x] **Q5. Test count and coverage (S).** Tests cover every card that adds
  logic; README test count stays current.

### U6–U8 — Polish wave for 1.0

- [x] **U6. Easy log out and clear all CLI logins (M).** CONFIG → CLI ENGINE &
  ACCOUNTS has per-slot **LOG OUT** (first click arms **CONFIRM LOG OUT**) for
  any logged-in or held slot: it deletes the live and held `credentials.json`
  for that slot and turns the slot off. **HOLD** still signs out and keeps the
  saved login for later. **LOG OUT ALL** (two clicks, **CONFIRM LOG OUT ALL**)
  in LOGIN LIMITS removes every CLI slot's live and held login, refuses while
  any account has running chats, resets enabled slots to defaults (slots 1–2
  on, 3–4 off), and clears the lock and brain/night state. DECK launcher has
  **USE THIS SLOT** and **LOG OUT** / **CONFIRM LOG OUT** for held slots, and
  **LOG OUT** for logged-in slots. Desktop
  signed-in emails are listed in CONFIG with the instruction to sign out in
  Freebuff Desktop → Settings → Account; BuffDeck never changes desktop
  sign-in files. Check: unit tests for logout and clear-all file removal,
  screenshots, and the click suite (HOLD, USE THIS SLOT on DECK, LOG OUT,
  LOG OUT ALL).
- [x] **U7. Discoverability pass (M).** Top bar has a **COMMAND** chip (Search
  icon, opens the `Ctrl+K` command palette; icon-only on narrow windows). The
  top-bar toast shrinks in the middle slot so it never pushes the right-side
  controls off the bar. AGENTS compose has clickable **TO** agent chips plus
  **ALL** to fill the target. CONFIG account help copy plainly explains HOLD
  versus LOG OUT, limit copy no longer uses confusing "never 4" wording, and
  account rows stack their buttons under the info below 900 px. Check:
  screenshots at wide, narrow, and tiny sizes; `cargo test`.
- [x] **U8. Roadmap and guardrail truth pass (S).** Old `ROADMAP.md` moved to
  `docs/archive/ROADMAP-0.2.md`; roadmap baseline and Windows status corrected;
  `docs/ACCOUNT-GUARDRAILS.md` describes LOG OUT, LOG OUT ALL, Deck launcher
  logout, and desktop sign-in guidance. Check: read-through with no stale
  claims.

### B — Autonomous build loop (post-1.0 initiative, delivered in work tree)

- [x] **B1. Build Loop core and CLI (L).** `src/build.rs` and `src/autopilot.rs`
  define durable builds (`builds.json`) and tasks with `build_id`, `stage`,
  `folder`, `verify`, `depends_on`, `source`, and verify state. A build starts
  with a `plan` task, dispatches only ready tasks, runs `--verify` in the task
  folder (60 s timeout, redacted output, 3 tries) on `task done`, reopens
  failed checks with the error, adds a review/recover task after all tasks
  close, and caps review rounds. `buffdeck-msg build create|list|status|step|
  pause|resume|cancel` and the `/ctl/build-*` endpoints expose it. Check:
  `cargo test build:: autopilot:: control::`.
- [x] **B2. AI workflow, brain, and UI (M).** Brain playbook, work line, and
  away tick mention active builds; every app tick runs a throttled build step
  to verify closed tasks and advance reviews, and away/night mode with
  **AUTO-DISPATCH** on sends ready tasks. VISUAL OVERVIEW puts the **BUILD
  LOOP** card first, with progress, **STEP**, **PAUSE**/**RESUME**, two-click
  **CANCEL**, and title + folder inputs with **START BUILD**. Check: `cargo
  test brain::`, screenshots at 1280x720 and 420x800 in `scripts/e2e.sh
  build`.
- [x] **B3. Agent-to-agent bridge (M).** AGENTS screen **IMPORT TO TASKS**
  imports open a2a asks/tasks (deduped by `source = a2a:<id>`); closing an
  imported task replies in the a2a thread and marks a completed task done.
  Finished a2a tasks show **PUBLISH** in VISUAL OVERVIEW for a manual retry.
  See `docs/BUILD-LOOP.md`. Check: `cargo test a2a::`, `scripts/e2e.sh build`.
- [x] **B4. Build evidence, reports, and a2a builds (M).** Every verify run is
  kept in `task.checks` (last 8). Closing a build writes a redacted Markdown
  report to `<buffdeck_home>/builds/<id>.md`; `buffdeck-msg build report <id>`
  and `/ctl/build-report` print it. Open a2a asks/tasks can become linked
  builds (`buffdeck-msg build from-a2a <message-id> --folder <path>`, `/ctl/
  a2a-build`, `source = a2a:<id>`): closing a linked build replies in the
  thread (done adds a `done` receipt; failed or cancelled reply only and stay
  open). AGENTS shows a **BUILD** pill and adds an **AUTO-IMPORT** toggle for
  away/night auto-dispatch; `buffdeck-msg a2a import|publish` exposes import
  and retry, and `/ctl/a2a-publish` accepts a task or build id. VISUAL
  OVERVIEW adds a **TASKS** expander with per-task evidence and an **A2A**
  pill on linked builds. Check: `cargo test build:: autopilot:: a2a::`,
  `scripts/e2e.sh build`.

## Post-1.0: autonomous mode

The next board is [AUTONOMY-ROADMAP.md](AUTONOMY-ROADMAP.md), a
kanban card plan for one easy Autonomous Mode on top of the build loop and
a2a bridge. Delivered in this work tree:

- [x] **AM1. Autonomy core and one switch.** `AUTONOMOUS MODE` turns on the
  brain, away mode, auto-dispatch, and a2a auto-import (when a hub exists);
  STOP ends hands-free work; RUN NOW runs one cycle. The mode is runtime only.
- [x] **AM2. Control API and CLI.** `POST /ctl/autonomy` and
  `buffdeck-msg autonomy [status|on|off|run]`.
- [x] **AM3. Mode card and kanban task board.** VISUAL OVERVIEW first card
  with WAITING / RUNNING / NEEDS YOU / DONE columns, blockers, next step, and
  RETRY on needs-you cards; brain dialog AUTONOMY button.
- [x] **AM4. Roadmap, docs, and e2e.** This board, guide updates, and the
  `autonomy-mode` e2e suite.

Delivered since: AM5 scheduled hours, AM6 limits, AM7 auto-recovery, AM8
digest, AM9 multi-PC task board, AM10 goal-to-project, and AM-B1 goal
templates. Optional AM-B2–AM-B4 remain in the autonomy backlog.

## Post-1.0: Freebuff Desktop parity

The next board is [DESKTOP-PARITY.md](DESKTOP-PARITY.md), a kanban
plan to make BuffDeck the better Freebuff Desktop alternative: keep the
account, Fleet, and Autonomy strengths and close the code-workspace gap.
Delivered in this work tree:

- [x] **DP1. CODE workspace and project files.** Tenth screen with `Ctrl+0`, a
  path bar, a sorted project tree, and a read-only file preview.
- [x] **DP2. Git changes and diff viewer.** Branch, working-tree status, and a
  colored per-file diff for modified and untracked files.
- [x] **DP3. Command runner.** One shell command in the project folder with a
  60 s timeout, 64 KB output cap, exit status, and duration.
- [x] **DP4. Parallel git worktrees.** List, create, and clean-remove worktrees
  under `<buffdeck_home>/worktrees` on `buffdeck/<name>` branches.
- [x] **DP5. Code CLI, docs, and e2e.** `buffdeck-msg code` and `worktree`
  commands, this board, README, changelog, and the `code` e2e suite.
- [x] **DP6. Local-only CODE preview (PD3).** A CODE **PREVIEW** tab loads a
  local HTML/text file or loopback HTTP URL as readable text with RELOAD,
  status, candidates, and a clear server-down error; no remote requests and
  no webview.
- [x] **DP7. Per-turn snapshots and UNDO TURN (PD3).** Capped snapshots of
  git-listed files before CHAT/queue prompts, a changed-file panel after the
  turn, and result-match-guarded inverse restore that skips manual edits.

Delivered since: DP8 Plan/Build guard, DP9 incognito chats, DP10 MCP server
manager, DP11 shell terminal tabs, DP12 cross-platform packaging, DP-B1
project-wide search, DP-B2 safe CODE editing, DP-B3 shortcut remapping,
DP-B4 launcher polish, and DP-B5 goal templates. All DP-B1–DP-B5 cards are
DONE.

## Post-1.0: multi-provider workbench (planning)

The next board is [WORKBENCH-ROADMAP.md](WORKBENCH-ROADMAP.md),
with checked evidence in [PROVIDER-RESEARCH.md](PROVIDER-RESEARCH.md)
and the master index in [TASKS.md](../TASKS.md). It plans provider-neutral
8-slot accounts, strict Freebuff limits, a simple Accounts manager, a
Freebuff-Desktop-like grouped workbench sidebar, and adapters for OpenCode,
Kilo Code, Antigravity CLI, Junie Lite (Luna), and a parked paid ChatGPT slot.
It is **planning only** and waits on answers to Q1–Q7 before code starts.

## Remaining for 1.0

- [ ] **R5. Final release gate (S, local gate passed; tag and push wait for
  the user's OK).** Local gate on the combined tree (2026-12-19, after the PD3,
  AM9, GT, PO, NX, PD4, and PD5 waves): `cargo fmt --check` clean; `cargo check`
  clean; `cargo test --quiet` = 590 passed + 5 ignored (main, 595 total) and 10
  passed (helper); `node --test hosted/providers.test.mjs` = 2 passed;
  `scripts/e2e.sh all` = `all 30 suites passed in 387.3s` (0 FAIL). After one audit pass per wave:
  snapshot skipped-baseline classification, baseline+result
  byte/changed/skipped/path caps, size-before-read undo, mid-turn follow-up
  baseline handling, PREVIEW overall read deadline and 3xx without-location
  refusal, AM10 root-parent/symlink and single-flight guards, and the
  `codepreview` input registration were fixed; the AM9 wave added the multi-PC
  task board and its audit pass fixed long/secret task-board events on the
  bus (sender field redaction + byte caps, structured JSON sanitization on
  `/bus` and `/bus-pull`), duplicate-event reapplication after a trust
  upgrade, remote-claim replay/pull before local claims, and a drafts test
  env lock; and the GT wave added goal templates and its audit pass fixed
  redaction before store limits, template tasks chained after the plan task,
  stale template selection clear, all templates listed in both UI rows,
  `build create --template` value validation, canonical project derivation,
  `from_slot` forwarding, and `/ctl/goal-templates` route tests; and the PO
  wave added AM-B2 autonomy notifications, AM-B3 adaptive brain ticks, AM-B4
  board filters + 24h+ saved-report history, and goal-template/report-history
  caches, and its audit pass fixed lazy NEEDS YOU arming for night mode,
  report filtering before the scan cap, old-report UI filter options,
  quiet-gap pull-in when work arrives, the reset-all notification pref, CLI
  help text, and a `--build` missing-value e2e check; and the NX wave made
  adaptive brain gaps include cached remote tasks, added a direct
  `/ctl/task-board` HTTP route test, and added filter-chip clicks plus a
  viewed filter/history screenshot in `autonomy-mode`; and the PD4 wave added
  LAN mesh sync + remote worker dispatch (`mesh send`/`mesh sync`,
  `worker send --pc`, signed `/worker-send` with agent trust and 20/min),
  CODE OPEN IN BROWSER for loopback HTTP/HTTPS, `scripts/provider-spikes.sh`
  with dated notes, and WORKBENCH hover cards via GPUI `on_hover`; and the PD5
  wave added remote worker status/cancel (`/worker-list`, `/worker-cancel`,
  agent/control trust, separate 30/min, newest 20 jobs, pending cancel only),
  the mesh offline outbox (`mesh-outbox.json`, max 100, flushed before bus pull
  when all paired peers accept), and 420x800 narrow project-chip hover cards
  with the viewed `workbench-hover-420x800.png` screenshot. Their audit pass
  fixes are noted in TASKS.md. `README.md`, `TASKS.md`, `CHANGELOG.md`,
  and the boards are updated; `buffdeck --version` prints `1.0.0`. Left before
  tagging `v1.0.0`: user OK, tag and push, CI (never ran on GitHub), a real
  Windows/macOS build, live provider login/quota/terms verification (WB8b
  harness DONE, live checks NOT RUN), and installing the release archive on a
  clean home. `cargo clippy` could not run at PD5 time (component not
  installed in the WSL toolchain). **After the PW and RF waves (2026-12-20):**
  the WSL toolchain has the clippy component and `cargo clippy --all-targets
  -- -D warnings` passes on Windows and in WSL; `cargo fmt --check` clean;
  `cargo check --all-targets` zero warnings; `cargo test --bin buffdeck` 671
  passed, 0 failed, 7 ignored (678 total) + 10 helper; `node --test
  hosted/providers.test.mjs` 6 pass; `node --test hosted/tool_agent.test.mjs`
  9 pass; `python flowkit/test_flow.py` 31 OK; `scripts/smoke-windows.ps1` 13
  passed; WSL `./scripts/e2e.sh all` results are recorded in TASKS.md (PW-0,
  RF-0). Left before tagging is unchanged: user OK, tag and push, CI (never
  ran on GitHub), a real Windows/macOS build, live provider checks, and a
  clean-home install of the archive.

## Release order

1. Finish and verify the polish wave (U6–U8) on the working tree.
2. Run R5 checks on the combined tree; fix any failure before tagging.
3. Ask the user, then tag `v1.0.0` and push.

## Out of scope for 1.0

- macOS build; cloud relay or internet messaging; exact billing or metering;
  editing Freebuff Desktop threads; split panes; keeping tabs running after
  BuffDeck exits; a self-updater for BuffDeck itself; automatic sign-out of
  Freebuff Desktop accounts.

## Rules for every card

- One owner per shared file; post the file scope on the bus topic `agents`.
- No secrets, tokens, cookies, credentials or pairing codes in messages,
  notes, logs, tasks, memory or commits.
- Automation and the night brain must never change account logins, fleet
  sharing, pairing, trust, or remote-control settings, and must never edit
  `held-accounts/`. Only the user's manual clicks on BuffDeck buttons (LOG OUT,
  LOG OUT ALL, HOLD, USE/SIGN IN) change account logins.
- Run the card's check before you mark it done; keep `cargo test` green.
- Do not push, reset or deploy without the user's OK.
