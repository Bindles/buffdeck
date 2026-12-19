# BuffDeck project context (for coding agents)

Read this first, then [TASKS.md](TASKS.md), [docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md),
and [docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md). Keep those records
updated after every wave.

## What BuffDeck is now (2026-12-18)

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
  overnight use. Night/away automation for Freebuff follows the same opt-in
  gate. Provider PTYs + mesh notes are interactive/passive today; full role-based
  unattended dispatch for non-Freebuff providers is the next card (WB9), so do
  not claim it works yet.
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
- **Workbench sidebar (actual):** project folders with item counts; provider
  rows for all 8 slots. Working/Settled groups, collapse, hover details, and
  Map/Search are modeled/next for Astra (WB9), not rendered yet.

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
cargo test --quiet          # 460 passed, 3 ignored (bin) + 10 passed (helper)
cargo build
```

E2E (`scripts/e2e.sh`) needs a graphical sway/grim environment. The legacy
suites still assume 2+ Freebuff CLI accounts and 10 h night expiry; they are
not yet migrated to the hard 1 CLI + 1 Desktop caps and have not been run
since the 8-slot work. `write_settings` sets the Freebuff ack flags for the
legacy automation fixtures, but do not claim e2e pass until WB8 is done.

## Handoff for Astra 6.3 UI

- UI state and pure models are separated: `src/providers/` (slots, caps,
  launch decisions), `src/workbench.rs` (grouping, rows, role targets),
  `src/views_workbench.rs` (Workbench rendering + PTY), `src/views_accounts.rs`
  (Providers & Fair Use card), `src/drafts.rs`, `src/agent_mesh.rs`.
- Do not hard-code model IDs; slots carry `model_preference`, and roles choose
  eligible enabled slots via `target_for_role`.
- Keep input ids stable (`wbprompt`, `slot0..slot7`, etc. in `INPUT_IDS`) and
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
