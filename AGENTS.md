# BuffDeck project context (for coding agents)

Read this first, then [TASKS.md](TASKS.md), [docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md),
and [docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md). Keep those records
updated after every wave.

## What BuffDeck is now (2026-12-19)

BuffDeck is an 8-slot, multi-provider agent workbench and control deck for
Linux. It is not Freebuff-only anymore:

- **Default screen:** WORKBENCH (`Nav::Workbench`, `ui_state` default
  `"workbench"`), grouped project sidebar, Chat/Code switch, provider slots
  and provider PTY terminal with an autosaved prompt composer. DECK and all
  previous screens remain.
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
  overnight use. Night/away automation still targets Freebuff tabs and follows
  the double-ack gate; do not claim away/night auto-dispatch for non-Freebuff
  providers yet.
- **Provider workers (WB9 core):** `buffdeck-msg worker send <alias|heavy|support> <text>`
  queues durable jobs (`src/worker_queue.rs`, `<home>/worker_jobs.json`, 0600,
  stale-lock recovery, corrupt-file quarantine, max 32 pending, 8 KB one-line
  text with control bytes stripped and common secrets redacted) that work
  with the app closed. A job is marked `sending` before typing so a failed
  status write can never deliver it twice; queue reads are throttled to
  250 ms when idle.
  `worker status|cancel <id>|clear` reads/edits them. The running app
  auto-launches an enabled non-Freebuff provider PTY and delivers after a
  1.5 s startup grace with 1.8 s per-slot pacing. Freebuff/Desktop/Reserved/all
  are refused; Freebuff acks are NOT needed for non-Freebuff jobs. Role
  targets (`heavy`/`support`) skip Freebuff via `target_for_role(..., false)`.
  Disabled slots become clear job errors. Jobs/mesh are local-only (no LAN
  remote dispatch).
- **Agent mesh:** zero-token notes on the existing local bus (`agent.<alias>`
  and `agent.all`), per-agent cursors, works without the app running:
  `buffdeck-msg mesh list|whoami|send <to|all> <text>|inbox [--peek]|wait [--timeout N]|status`.
  Local to this PC for now (LAN mesh sync is not wired). Never injects prompts
  into Freebuff slots; Desktop cannot send/receive.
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
  MAP, clickable project chips) above the wrapping provider strip; the
  provider terminal header wraps and hides the composer draft badge at 420 px. Hover
  tooltip details (branch/age/computer) are not rendered.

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
cargo fmt
cargo check
cargo test --quiet          # 467 passed, 3 ignored (bin) + 10 passed (helper)
cargo build
```

E2E (`scripts/e2e.sh`) needs headless sway/grim (`sway`, `swaymsg`, `grim`,
`python3`, `cargo`). New suites **`providers`** and **`workbench`** pass with
`scripts/fake-provider` (aliases `kilo`/`opencode` on a temp PATH) and temp
`HOME`/`BUFFDECK_HOME`; they cover worker delivery with Freebuff acks OFF,
role targets skipping Freebuff, Freebuff/Desktop/Reserved/all refusal, disabled
slot errors, CONFIG screen render, and WORKBENCH screenshots at 1280×720 and
420×800 (dimension/non-blank checks; the look was inspected by hand). The legacy suites (`tabs`, `narrow`, `tiny`, …) still assume 4
Freebuff CLI accounts and 10 h night expiry; they are not migrated, and
`./scripts/e2e.sh all` is not claimed to pass yet. Live provider CLI spikes
are also not run. `write_settings` sets the Freebuff ack flags for legacy
automation fixtures only.

## Handoff for Astra 6.3 UI

- UI state and pure models are separated: `src/providers/` (slots, caps,
  launch decisions), `src/workbench.rs` (grouping, rows, role targets),
  `src/views_workbench.rs` (Workbench rendering + PTY), `src/views_accounts.rs`
  (Providers & Fair Use card), `src/drafts.rs`, `src/agent_mesh.rs`,
  `src/worker_queue.rs`.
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
