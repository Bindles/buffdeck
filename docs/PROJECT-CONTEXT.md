# Project context and architecture (2026-12-19)

This is the compact handoff record for future work, including the planned
Astra 6.3 UI pass. The master task board is [TASKS.md](../TASKS.md); the
workbench board is [WORKBENCH-ROADMAP.md](WORKBENCH-ROADMAP.md); the plain
provider guide is [USING-PROVIDERS.md](USING-PROVIDERS.md). Agent rules live in
[AGENTS.md](../AGENTS.md).

## Current state (commits e07a3a2, 5cb9204, audit fixes, WB9, WB10, WB11, WB12, and the PD wave 2026-12-19)

- **Freebuff is the center workflow (WB11, 2026-12-19, D20):** the user asked
  to keep Freebuff at the center until another AI with real computer use is
  found (hosted agents do not do the trick). The WORKBENCH default Chat pane is
  now `wb_freebuff_panel` (`src/views_workbench.rs`): Freebuff state card, Open
  Freebuff CLI (`wb_launch_provider(0)` → DECK tab), open Freebuff tabs (click =
  jump), and **Ask hosted helper**. The sidebar has a **FREEBUFF** block at the
  top; PROVIDERS rows list enabled/running non-Freebuff slots (with pending
  worker count) and focus their PTY. The hosted Studio opens only under ASK
  (`wb_ui.hosted_open`), shows **HELPER · NO COMPUTER USE**, and has a
  **Freebuff** back button. The WB10 Free-only guard (`check_provider_binary`)
  is removed, so the real Freebuff CLI and provider CLIs launch again (the
  fair-use ack and double-ack gates still apply).
- **Hosted Studio is the ASK helper (WB10, 2026-12-19):** `src/studio.rs`,
  `src/views_studio.rs`: nine agents (Ultra/Super/Lightning/Nano on Kilo AI
  Gateway `:free` models, Qwen on AI Horde, Flint/Solar/Glyph/Liquid), a
  zero-price catalog check before every Kilo prompt, model-identity check on
  replies, **Peer review** by a second model, 16,000-char prompts, history in
  `<home>/studio.sqlite3`, and a bounded **build queue** (`src/studio/builds.rs`,
  max 24 queued, 12,000-char tasks, files saved under `<home>/builds/`).
  `buffdeck-msg ask-free <agent> <text>` runs the same helper without the GUI.
  No user keys, no shell, no automatic tool calls, no computer use; untrusted
  replies are data. A live provider PTY session replaces the Chat pane while
  it is active. The browser workbench lives in `hosted/` (same roster,
  browser-local history, web manifest + Home Screen icons, safe-area CSS;
  `node --test hosted/providers.test.mjs` = 2 passed).
- **Computer-use handoffs (WB12, 2026-12-19, D22):** `src/handoff.rs` keeps a
  durable queue (`<home>/handoffs.json`, 0600, cross-process lock, max 32 open,
  8,000 chars, line breaks kept, control bytes stripped, secrets redacted,
  corrupt file quarantined as `handoffs.json.corrupt-<ms>`) of computer-use
  requests for Freebuff. Sources: **Hand to Freebuff** on hosted replies
  (`views_studio.rs` → `wb_handoff_new`), `buffdeck-msg handoff
  send|status|done <id>|cancel <id>|clear` (`msg_cli.rs`), and phone `handoff
  <text>` (`phone.rs`). The Freebuff center lists open handoffs (`wb_ui.
  handoffs`, refreshed in `wb_poll` every 700 ms) with **Use in Freebuff** /
  **Done** / **Cancel**; `wb_handoff_use` opens VISUAL → CHAT
  (`open_chat_view`) for a live Freebuff tab (after the Freebuff gate when none
  is alive), adds the text to the chat composer input `chat`, marks the
  handoff `loaded`, and leaves Enter to the human. `BUFFDECK_DEV_HANDOFF=<id>`
  presses it at startup for e2e. Workflow and alternatives:
  [COMPUTER-USE.md](COMPUTER-USE.md).
- **Parallel delivery wave (PD-W1..W4, 2026-12-19):** (1) `worker_queue::plan_tick`
  plus per-slot auto-launch in `deliver_worker_jobs` deliver jobs to different
  non-Freebuff provider slots in parallel in the same tick (at most one job per
  ready slot per tick), keeping the 1.5 s startup grace and 1.8 s per-slot
  pacing; (2) autonomy digest: `digest_snapshot` captures the running mode,
  last action, and start time before STOP clears them, then
  `write_autonomy_digest_snapshot` writes `<home>/brain/AUTONOMY.md` on STOP
  and when a mode end clears an active mode, `autonomy_status_json` adds
  `digest`, and the CLI/card show the path;
  (3) `src/mcp.rs` + CODE **MCP** tab (`code-tab-mcp`) list project
  `.agents/mcp.json` and read-only user `<home>/mcp.json` servers (env names
  only), add/remove one project server with confirmation and path-scope
  guards, and never start a server (`INPUT_IDS` is 66: `mcpname`, `mcpcmd`);
  (4) `scripts/package.sh` builds the versioned Linux tar.gz + optional `.deb`
  + Windows zip (from a supplied `.exe`), with `docs/PACKAGING.md`, CI package
  jobs, and release.yml staging.
- **iPhone support (WB11):** `src/phone.rs` provides `buffdeck-msg phone`, an
  SSH forced command that accepts only `help`, `status`, `send <provider>
  <prompt>`, `cancel <id>` and `handoff <text>` (data, never shell). `status`
  adds `N handoffs for Freebuff`. `scripts/iphone-ssh-setup.sh`
  prints the Shortcuts fields (`--print`), installs one restricted
  `authorized_keys` line (`command="…buffdeck-msg phone",restrict`) with
  duplicate/malformed-key refusal, and removes it (`--uninstall`).
  `docs/IPHONE.md` covers sshd, WSL2 reachability, Shortcuts recipes and limits.
- **8-slot multi-provider workbench** is implemented and tested with unit
  tests; the app's default screen is WORKBENCH.
- **Agent communication** has two layers:
  1. Existing BuffDeck chat mailbox/router (`control.rs`, `mail.rs`,
     `msg_cli.rs`) for prompt-based messages, replies, Fleet, and LAN peers.
  2. New zero-token **agent mesh** (`agent_mesh.rs`) for passive notes between
     provider agents on the existing shared bus. No LLM call, no prompt
     injection, no extra API, no cost.
- **Durable prompt drafts** (`drafts.rs`) protect long prompts against loss,
  crashes, and failed sends.
- **Freebuff safety** is enforced in config sanitization, account limits, app
  spawn gates, night/away/autonomy/queue paths, and the Providers & Fair Use
  card.
- **Audit fixes applied (2026-12-18):** Freebuff gate on plain-login tabs;
  Freebuff CLI OFF blocks Deck/WORKBENCH/login; `LOG OUT ALL` resets one
  enabled account; provider PTYs are included in `shutdown()` and have a STOP
  control; draft saves are coalesced 250 ms, flushed on tick/shutdown, and
  `.bak` is never overwritten by a corrupt main file; non-Freebuff slots
  default OFF; stale paid-uplift messages removed; docs corrected.
- **Provider workers (WB9 core, committed 2026-12-19):** durable local job
  queue `src/worker_queue.rs` + `buffdeck-msg worker send|status|cancel|clear`
  (`worker_jobs.json`, 0600, cross-process lock, max 32 pending, 8 KB one-line
  text). Targets are non-Freebuff aliases (`opencode`, `kilo`, `antigravity`,
  `luna`, `local`) or roles (`heavy`, `support` -> `target_for_role(...,
  false)`, Freebuff skipped). App tick (`deliver_worker_jobs`) auto-launches
  every stopped enabled provider PTY with a pending job in the same tick via
  the shared `wb_spawn_provider_pty` path and delivers one job per ready slot
  in parallel (`plan_tick`), after a 1.5 s startup grace with 1.8 s per-slot
  pacing; missing/disabled
  provider becomes a job error with a note. Text is collapsed, control bytes
  are stripped, and common secrets are redacted before storing; a corrupt
  queue file is quarantined as `worker_jobs.json.corrupt-<ms>`; a dead-owner
  or >15 s lock is reclaimed; a job is marked `sending` before typing so a
  failed queue write cannot deliver it twice; queue reads are throttled to
  250 ms when idle. Freebuff/Desktop/Reserved/all are refused; Freebuff acks
  are not required for non-Freebuff jobs. WORKBENCH
  shows pending jobs in the PROVIDERS header. Away/night/auto-dispatch/brain
  still operate on Freebuff CLI tabs and stay double-ack gated; worker
  dispatch is on-demand via CLI and local-only (no LAN remote dispatch yet).
- **Workbench sidebar detail UI (WB9 core):** Working/Settled groups per
  project with counts, collapse/expand chevrons, selected-project path + W/S
  counts, `wbsearch` case-insensitive search, NEW, ASK, MAP (ProjMap), provider
  sessions grouped under their cwd folder, and a compact 420 px layout (sidebar
  replaced by a PROJECTS strip with search, MAP and clickable project chips
  above a FREEBUFF / ASK HOSTED switch and provider chips; terminal header
  wraps; draft badge hidden). Provider sessions are labeled by provider and counted as Working
  while their PTY is alive (idle detection is not implemented). The sidebar
  cache keeps up to 24 groups and adds live-tab/provider folders before recent
  root folders so sessions are not pushed out by the cap.
  Hover tooltip details (branch/age/computer) are not rendered.
- **Fixed in this pass:** `ProviderId` serde accepts short aliases
  (`opencode`, `freebuff`, `desktop`, `junie`, `luna`, `local`, `byok`) in
  addition to snake_case; partial `provider_slots` JSON entries such as
  `{"provider":"kilo","enabled":true}` now normalize to that provider's own
  label/role/model hint instead of inheriting Freebuff CLI placeholders;
  CONFIG account wording now states the hard cap on every plan; WORKBENCH
  420×800 clipping fixed.
- **Verified in this pass (2026-12-19, WSL Ubuntu 24.04):** `cargo fmt
  --check` clean; `cargo check` clean; `cargo test --quiet` = 489 passed + 5
  ignored (main) and 10 passed (helper); `node --test hosted/providers.test.mjs`
  = 2 passed; `bash -n scripts/e2e.sh scripts/package.sh scripts/install.sh`
  clean; `./scripts/e2e.sh all` = `all 30 suites passed in 326.7s` in headless sway. The focused
  `code`, `providers`, `autonomy-mode`, `workbench`, and `phone` suites pass;
  `autonomy-mode` checks STOP → `AUTONOMY.md` (running mode, real last action,
  next step) and the `digest:` status line; `code` clicks the MCP tab, ADD
  SERVER twice, and REMOVE twice and checks `.agents/mcp.json` after each step
  (one click only arms); the four MCP screenshots were viewed. Packaging dry-run in WSL: tar/deb/zip contents listed, install from the
  extracted tar printed `buffdeck 1.0.0`, workflows parsed with
  `yaml.safe_load`. `docs/screenshots/freebuff-wide.png`, `freebuff-narrow.png`,
  `handoff-chat.png`, `studio-wide.png`, `studio-narrow.png`,
  `workbench-1280x720.png` and `workbench-420x800.png` were refreshed from the
  full run; the Freebuff center and loaded chat composer were viewed in WB12.
- **Not yet verified:** user-level `mcp.json` read-only rows have unit tests
  only (the e2e covers the project file, and the MCP inputs are prefilled by a
  debug hook rather than typed); CI workflow changes never ran on GitHub; no
  real Windows build or macOS app was packaged; no live two-provider parallel
  launch assertion beyond the `providers` e2e; away/night/brain auto-dispatch to provider
  workers is still open; any computer-use alternative (Open Interpreter is a
  documented candidate in [COMPUTER-USE.md](COMPUTER-USE.md); none installed or
  tested); a real iPhone Shortcuts run or `sshd` login (no iPhone and no sshd
  in the WSL loop); publishing `hosted/` to the remote `gh-pages` branch (no
  push); live third-party CLIs (OpenCode, Kilo, Antigravity, Junie, Hermes);
  live hosted inference (the ignored `studio::tests::live_review` test needs a
  temp `BUFFDECK_HOME` and network) and a real Freebuff account launch;
  `cargo clippy` (component not installed in the WSL toolchain); hover tooltip
  fields and LAN sync are not implemented; other refreshed screenshots were
  not re-inspected by hand in this pass.

## Source map

| Area | Files | Notes |
| --- | --- | --- |
| Hosted Studio (WB10, ASK helper since WB11) | `src/studio.rs`, `src/views_studio.rs`, `src/studio/builds.rs` | Hosted agent roster, zero-price helper runner (Node 22+), `studio.sqlite3` history, build queue, helper panel/roster UI, `buffdeck-msg ask-free`; opens only under ASK |
| Computer-use handoffs (WB12) | `src/handoff.rs`, `src/views_workbench.rs`, `src/views_studio.rs`, `src/msg_cli.rs`, `docs/COMPUTER-USE.md` | Durable `handoffs.json` queue for Freebuff; ASK reply button, `buffdeck-msg handoff`, phone `handoff`; Freebuff center rows with Use in Freebuff → VISUAL → CHAT composer, human presses Enter |
| Phone forced command + iPhone setup | `src/phone.rs`, `src/msg_cli.rs`, `scripts/iphone-ssh-setup.sh`, `docs/IPHONE.md` | `buffdeck-msg phone` parses `SSH_ORIGINAL_COMMAND` as data; only `help`, `status`, `send`, `cancel`, `handoff`; setup script installs one restricted key line |
| Hosted web workbench | `hosted/index.html`, `hosted/app.mjs`, `hosted/style.css`, `hosted/providers.mjs`, `hosted/providers.test.mjs`, `hosted/manifest.webmanifest`, icons | Browser helper chat over Kilo AI Gateway / AI Horde with zero-price check; Node tests; add to iPhone Home Screen |
| Provider contract, caps, launch decisions | `src/providers/mod.rs` | `ProviderId`, `ProviderSlot`, limits, aliases, role targets, warnings, `LaunchContext`, `find_on_path`, isolated XDG env |
| Provider adapters | `src/providers/{freebuff,opencode,kilo,antigravity,junie,byok,hermes_acp}.rs` | Pure detection + `LaunchDecision`; never reads credentials; no network |
| Agent mesh | `src/agent_mesh.rs` | Alias/topic validation, send/inbox/wait/roster, cursors, formatting |
| Mesh CLI + bus bridge | `src/msg_cli.rs`, `src/control.rs` | `buffdeck-msg mesh ...`; `/ctl/bus-post` accepts `from_agent` |
| Durable drafts | `src/drafts.rs` | Atomic JSON + `.bak` + flushed journal; `recover`, `save_draft`, `clear_draft` |
| Workbench model | `src/workbench.rs` | Project groups with Working/Settled lists, `matches` search, provider rows, `WbView`, Freebuff gate helper |
| Workbench UI | `src/views_workbench.rs` | Freebuff center pane, hosted ASK helper pane (`hosted_open`), sidebar FREEBUFF block + PROVIDERS rows, grouped/collapsible/searchable sidebar, NEW/ASK/MAP, Chat/Code switch, built-in provider PTY, `wb_auto_start_provider`, `deliver_worker_jobs`, `wbprompt` composer, narrow switch |
| Provider worker queue | `src/worker_queue.rs` | Durable `worker_jobs.json` queue, target validation/resolution, finish/cancel/clear, `plan_tick` parallel scheduling, tests; `buffdeck-msg worker` CLI in `msg_cli.rs` |
| MCP server manager (DP10) | `src/mcp.rs`, `src/views_code.rs`, `src/app.rs` (`INPUT_IDS`) | CODE → MCP tab: project `.agents/mcp.json` + read-only user `mcp.json`, env names only, confirmed add/remove, path guards |
| Autonomy digest (AM8) | `src/autonomy.rs`, `src/views_autonomy.rs`, `src/msg_cli.rs` | `AUTONOMY.md` in `<home>/brain/` on STOP; `digest:` in status; `DIGEST:` on the card |
| Packaging (DP12) | `scripts/package.sh`, `docs/PACKAGING.md`, `.github/workflows/*.yml` | Linux tar.gz + optional `.deb` + Windows zip; CI package artifacts; release staging |
| E2E fake provider | `scripts/fake-provider` | Fake official CLI for e2e (`START`/`INPUT` log lines, pidfile); used by `providers`/`workbench` suites |
| Accounts UI | `src/views_accounts.rs`, `src/views_settings.rs` | Providers & Fair Use card, 8-slot toggles, ack toggles |
| App wiring | `src/app.rs`, `src/actions.rs`, `src/ui_state.rs`, `src/main.rs` | `Nav::Workbench`, 40 actions/11 screens, draft autosave/restore, slot editing, guards, spawn gates |
| Freebuff limits | `src/config.rs`, `src/account_limits.rs`, `src/night.rs`, `src/brain.rs`, `src/autonomy.rs` | Hard cap 1 CLI + 1 Desktop; 6 h night max; opt-in automation gates |
| PTY | `src/pty_session.rs` | `spawn_program`, `spawn_with_cmd`, `BUFFDECK_AGENT` env |

## 8-slot model

| Index | Provider | Alias | Role | Default | Launch behavior |
| --- | --- | --- | --- | --- | --- |
| 0 | Freebuff CLI | `freebuff` | Heavy | Enabled | Existing official PTY flow; requires `freebuff_ack`; human-started only by default |
| 1 | Freebuff Desktop | `desktop` | Monitor | Off | Read-only monitor; never spawns by BuffDeck; 2 Desktop accounts never allowed |
| 2 | OpenCode | `opencode` | Support | Off until configured | Official `opencode` binary; isolated XDG dirs; `BUFFDECK_AGENT=opencode` |
| 3 | Kilo Code | `kilo` | Heavy | Off until configured | `kilo`/`kilocode`; isolated dirs |
| 4 | Antigravity CLI | `antigravity` | Heavy | Off until configured | `antigravity`/`antigravity-cli`/`agy`; isolated dirs |
| 5 | Junie Lite | `luna` | Support | Off until configured | `junie`; isolated dirs; Lite/Luna offer caveat |
| 6 | Local / BYOK | `local` | Support | Off until configured | User command or local endpoint; BuffDeck stores no keys |
| 7 | Reserved | `reserved` | Parked | Off | Disabled; never launches |

- `normalize_slots` repairs/migrates-keeps 8 slots, maps legacy Freebuff
  profiles to slot 0 and holds extra credentials without deleting them.
- Non-Freebuff providers: max 1 slot per PC (`NON_FREEBUFF_SLOT_CAP = 1`).
- Freebuff: hard `MAX_FREEBUFF_CLI = 1`, `MAX_FREEBUFF_DESKTOP = 1`,
  `MAX_FREEBUFF_ACCOUNTS = 2`; `MAX_ENABLED_ACCOUNTS = 1`; default enabled
  accounts `[true, false, false, false]`.

## Freebuff safety flow

1. **Fair-use ack** (`settings.freebuff_ack`, default false): required before
   Freebuff launch/sign-in and before enabling risky automation.
2. **Automation ack** (`settings.freebuff_automation_ack`, default false):
   required together with `freebuff_ack` for `autonomy`, `brain_set_away`,
   `night_set`, `tick_auto_dispatch`, `deliver_prompt_queues`,
   `deliver_injections`. `sanitize_account_settings` forces
   `auto_dispatch = false` unless both are true.
3. **Simultaneous 1 CLI + 1 Desktop:** allowed at the hard cap but warned as
   not the default workflow. Turning the Desktop monitor on is off by default.
4. **2 Desktop accounts:** CAP EXCEEDED warning; launch/promote refused; user
   must sign out inside Freebuff Desktop; BuffDeck never edits Desktop files.
5. **Night mode max 6 hours** (`NIGHT_MAX_MS = 6 * 60 * 60 * 1000`).
6. **Worker queue:** refuses Freebuff, Desktop, Reserved and broadcast targets
   before launching or typing; role targets use `target_for_role(..., false)`
   so Freebuff is never picked. Non-Freebuff worker jobs do not need Freebuff
   acks and never start Freebuff.
7. **Mesh/Freebuff:** mesh notes are bus files only and never auto-inject
   prompts into Freebuff. Freebuff tabs post with `from_slot`; provider tabs
   post with `from_agent` from `BUFFDECK_AGENT`.

## Agent mesh protocol

- Bus topics: `agent.<alias>` (direct) and `agent.all` (broadcast).
- Valid aliases: the 8 provider aliases plus `all` where allowed; sender comes
  from `BUFFDECK_AGENT` or `mesh send` fallback/user.
- Cursors: `<buffdeck-home>/mesh-cursors.json` (per alias, last seen `seq`).
- Commands (work with no running app):
  - `buffdeck-msg mesh list`
  - `buffdeck-msg mesh whoami`
  - `buffdeck-msg mesh send <to|all> <text>`
  - `buffdeck-msg mesh inbox [--peek]`
  - `buffdeck-msg mesh wait [--timeout N]`
  - `buffdeck-msg mesh status`
- Inbox excludes the reader's own messages (including its own broadcasts).
- Direct notes and broadcasts are delivered by seq; no replay after cursor
  advance; `--peek` does not move the cursor.
- Zero tokens, zero API calls, zero extra service cost; suitable for handoffs
  like "tests pass" or "step 1 done" without user clutter.
- Notes are **local to this PC for now**; mesh notes are not pushed to paired
  LAN peers yet (`control.rs` pushes generic bus posts, but the CLI writes the
  local bus directly). LAN mesh sync is optional future work.
- Provider PTY tabs set `BUFFDECK_AGENT`; `send` refuses `desktop`/`reserved`,
  and Freebuff notes stay passive (never auto-injected).

## Durable drafts

- File: `<buffdeck-home>/drafts.json`, mode 0600; backup `drafts.json.bak`;
  journal `drafts.journal` appended and flushed on each save.
- Recovery order: main JSON → backup → journal; a failed/corrupt main file is
  rewritten from recovered data at startup.
- Limit: 100,000 chars per draft, 160 drafts; journal folds at 512 KB.
- Saves are coalesced for 250 ms in `AppView` (`autosave_draft` marks pending;
  `flush_drafts` runs in `tick()` and `shutdown()`). `clear_input_sent`
  cancels any pending save before clearing the draft. `.bak` is only replaced
  when the previous main file parses.
- Autosaved inputs: `wbprompt`, `chat`, `queue`, `msg`, `msgq`, `msgnewtext`,
  `fleetprompt`, `taskadd`, `a2asubject`, `a2atext`, `a2areply`,
  `newprojname`, `newprojidea`, `braintell`, `tpltext`.
- Cleared only on successful send (`clear_input_sent` / workbench submit /
  chat success). Copy/templates do not clear a draft.
- Multiline paste is preserved for draft inputs.

## UI surface and Astra 6.3 notes

- `Nav`: Workbench, Deck, Code, Fleet, Agents, History, Config, Stats,
  Messages, Prompts, Visual Overview (11 screens; 40 registered actions).
- Default screen is stored in `ui_state` as `"workbench"`.
- WORKBENCH (actual today): left sidebar lists project folders with
  Working/Settled session groups, counts, collapse/expand, selected-project
  path + W/S counts, `wbsearch` search, NEW, ASK, MAP, and click-to-open
  (`group_projects`/`WbGroup` in `workbench.rs`); provider sessions and
  Freebuff tabs are grouped under their cwd folder. Main pane is Chat
  (Freebuff center by default, hosted helper under ASK, or a live provider
  terminal) or Code (existing CODE workspace); sidebar FREEBUFF block,
  PROVIDERS rows for enabled/running non-Freebuff slots (non-Freebuff slots
  default OFF) with a pending worker job pill, built-in provider PTY with
  STOP/RELAUNCH, and `wbprompt`. At <980 px the sidebar is replaced by a
  compact PROJECTS strip (search, MAP, clickable project chips) plus a
  FREEBUFF / ASK HOSTED switch and provider chips (roster only under ASK), and
  terminal controls wrap. Hover tooltips (branch, age, computer) are not
  rendered; selected-project path + W/S counts are.
- The Providers & Fair Use card lives in CONFIG and shows: fair-use text, ack
  button, CLI/Desktop counters, simultaneous warning, CAP EXCEEDED when 2
  Desktop emails, automation opt-in, 8 slot rows with ON/OFF toggles, primary
  role targets, and Hermes-disabled note.
- Stable names to preserve in a future UI rewrite: `INPUT_IDS` (`wbsearch`,
  `wbprompt`, `slot0..slot7`), action ids (e.g. `go-workbench`), `Nav`
  variants, and the pure model functions above. Rendering is isolated in
  `views_*.rs`.

## Known gaps / next work

1. **WB8a e2e migration (DONE 2026-12-19):** all 30 `scripts/e2e.sh` suites
   pass in headless sway under WSL Ubuntu (`./scripts/e2e.sh all`). Fixtures
   seed one signed-in CLI account; the brain holds that account, so Freebuff
   auto-dispatch cannot claim worker tasks under the hard cap (the suites
   assert this). Run e2e in WSL from this Windows checkout with
   `CARGO_TARGET_DIR=$HOME/.cache/buffdeck-target ./scripts/e2e.sh all`.
2. **Real provider spikes (WB8b, open):** verify current install/login
   commands, quotas, and third-party PTY host rules for OpenCode, Kilo,
   Antigravity, Junie Lite (Lite offer validity), and Hermes ACP
   (`docs/spikes/` not yet created). Re-verify hosted endpoint pricing and
   logging with the ignored `studio::tests::live_review` test in a temp home.
3. **Away/night + worker queue:** away, night, auto-dispatch, prompt queues, and
   brain still target Freebuff tabs (double-ack gated). Follow-up: let them
   dispatch to non-Freebuff workers without Freebuff injection; keep Freebuff
   double-ack gated or skipped.
4. **LAN mesh/worker sync:** mesh notes and worker jobs are local to this PC;
   optional bridge through the existing control/peer layer is future work.
5. **Hover details / model editor / mesh badge:** per-project hover tooltip
   (branch, age, computer), compact per-slot `model_preference` editor, and a
   subtle mesh unread indicator are optional polish; never auto-inject
   Freebuff.
6. **Docs hygiene:** historical `docs/NIGHT-LOG.md` entries mention 10 h tests;
   they are kept as history with a note that the live limit is now 6 h.
7. **WB11 (DONE 2026-12-19):** Freebuff center workflow (D20) and iPhone
   support (D21): default WORKBENCH Chat pane is `wb_freebuff_panel`, hosted
   Studio opens only under ASK as a text-only helper, the Free-only PTY guard
   is removed, `buffdeck-msg phone` gains `help`,
   `scripts/iphone-ssh-setup.sh` + `docs/IPHONE.md` finish the Shortcuts SSH
   path, and `hosted/` gains a web manifest, Home Screen icons and safe-area
   CSS. Evidence and screenshots: see TASKS.md and `studio` e2e.
