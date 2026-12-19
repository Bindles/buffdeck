# BuffDeck master task board

Status date: **2026-12-18**. **WB1–WB7 core implemented and committed
(e07a3a2, 5cb9204)**; an audit ran and its safety/lifecycle/draft fixes are in
the tree. **WB8** (e2e migration, live spikes, screenshots, Astra sidebar
details) is IN PROGRESS, and **WB9** (provider-worker unattended dispatch) is
the next high-value card. Unit tests are green. The old task list is archived
at [docs/archive/TASKS-0.2.md](docs/archive/TASKS-0.2.md).

Current records to keep updated:

- [AGENTS.md](AGENTS.md) — agent rules, checks, Astra 6.3 handoff
- [docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md) — architecture, file map, gaps
- [docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md) — WB cards and evidence
- [docs/USING-PROVIDERS.md](docs/USING-PROVIDERS.md) — plain provider/mesh guide

## North star

Make BuffDeck the only daily app the user needs: a fast, simple, elegant
workbench that runs many official coding agents (not just Freebuff), keeps
agent communication invisible and zero-cost, protects prompt drafts, stays
strictly inside provider rules to avoid bans, and keeps BuffDeck's Fleet,
history, CODE workspace, and safety strengths. Keep the roadmap and context in
the repo so a future Astra 6.3 UI pass can start without rediscovering it.

## Goals (bigger picture)

| ID | Goal | Measure | Status |
| --- | --- | --- | --- |
| G1 | Workbench with grouped sidebar | Default WORKBENCH: grouped project folders + Chat/Code switch + main pane; DECK kept; 1280×720 and 420×800 screenshots | Core implemented; Working/Settled + collapse/detail UI and visual/e2e checks pending (WB8/WB9) |
| G2 | Capped provider slots, not a Freebuff farm | Max 8 slots; Freebuff hard max 1 CLI + 1 Desktop; every other provider max 1 slot per PC; tests prove caps | DONE |
| G3 | Four new providers plus local/BYOK | OpenCode, Kilo, Antigravity, Junie Lite (GPT-6 Luna), Local/BYOK; 8th slot reserved; no ChatGPT slot | DONE (adapters + unit tests); live CLI spikes pending |
| G4 | Calm, simple provider management | One compact Providers & Fair Use card; one primary action per slot; no secrets shown | DONE (unit tests); visual check pending |
| G5 | Safe, compliant provider use | Official CLIs/PTYs; hard Freebuff caps + fair-use ack; no automatic Freebuff sends by default; Hermes trial disabled/non-Freebuff only | DONE |
| G6 | Keep the platform strong | No regressions in existing screens, CODE workspace, Fleet, autonomy, history; checks green | DONE (460 + 10 tests) |
| G7 | Blazing-fast, low-cost agent communication | Zero-token local mesh notes on existing bus; passive, per-agent cursors, CLI works without app; no prompt injection | DONE (local-only; LAN mesh sync backlog) |
| G8 | Never lose a long prompt | Durable autosave + backup + journal; restore on startup; clear only after success | DONE |
| G9 | No ban risk / 6 h night | Night max 6 h; Freebuff automation requires explicit acks; 1 CLI + 1 Desktop warned and non-default; 2 Desktop never | DONE |

## Guardrails

- Commit and push often and at the end of every cycle (standing user request).
  Do not reset/deploy without a request.
- Never touch real `~/.config/freebuff-desktop`, `~/.config/manicode`,
  `~/.config/buffdeck`, `~/.local`, or `~/.codex` in tests/spikes; use temp
  `BUFFDECK_HOME`/`HOME` and fake binaries.
- No secrets/tokens/cookies/credentials in logs, UI, docs, tests, or commits.
- Provider terms come first. No wrappers, API proxies, headless automation,
  account rotation, or credential import for providers that ban them.
- Freebuff hard cap on every plan: **1 CLI + 1 Desktop per PC**. Extra CLI
  logins are held, never deleted, never auto-restored. **2 Desktop accounts:
  NEVER**; never edit Desktop sign-in files or sign out for the user.
- 1 CLI + 1 Desktop signed in together is allowed at the hard cap but warned
  and **not the default workflow**; Desktop monitor slot is off by default.
- All Freebuff automatic sends are blocked by default (away/night ticks, queue
  auto-dispatch, Fleet/remote prompts, injections). They require both
  `freebuff_ack` and `freebuff_automation_ack` (explicit risk acceptance).
- Night/away maximum is **6 hours**. Use non-Freebuff providers for
  unattended work.
- No ChatGPT slot now; only the plan in
  [docs/CONNECT-CHATGPT.md](docs/CONNECT-CHATGPT.md).
- Hermes ACP trial: non-Freebuff ACP providers only (OpenCode/Kilo), disabled
  by default, not wired to launch; Freebuff stays direct official PTY.
- Never auto-inject mesh notes or prompts into Freebuff.

## Where we are now

- **11 screens / 40 actions:** WORKBENCH (default), DECK, CODE, FLEET, AGENTS,
  HISTORY, CONFIG, plus MORE (STATS, MESSAGES, PROMPTS, VISUAL).
- **8 slots:** 0 Freebuff CLI, 1 Freebuff Desktop (read-only, off by default),
  2 OpenCode, 3 Kilo Code, 4 Antigravity CLI, 5 Junie Lite, 6 Local/BYOK,
  7 Reserved. `MAX_ENABLED_ACCOUNTS = 1`; default enabled `[true,false,false,false]`.
- **Providers & Fair Use card** in CONFIG: fair-use text + acks, hard caps,
  CLI/Desktop counters, simultaneous warning, CAP EXCEEDED for 2 Desktop
  emails, 8 slot rows with ON/OFF, role targets, Hermes note.
- **WORKBENCH:** project-folder sidebar with item counts and click-to-open,
  Chat/Code switch reusing existing chat/CODE rendering, 8-slot provider strip
  (non-Freebuff slots start off), built-in PTY with STOP/RELAUNCH, autosaved
  `wbprompt` composer. Working/Settled groups, collapse, hover details, and
  Map/Search are modeled/next for the Astra UI pass (WB9); the current sidebar
  does not render them yet.
- **Agent mesh:** `buffdeck-msg mesh send|inbox|wait|list|whoami|status` on the
  shared bus topics `agent.<alias>` / `agent.all`; per-agent cursors; excludes
  own notes and own broadcasts; zero tokens, works with app closed. Notes are
  local to this PC for now; LAN mesh sync is not wired.
- **Drafts:** `drafts.json` (atomic, 0600) + `.bak` + flushed `drafts.journal`;
  autosaves 15 prompt/notes inputs with 250 ms coalescing + tick/shutdown
  flush; clears only after successful send; `.bak` is never overwritten by a
  corrupt main file.
- **Night mode:** max 6 h; automation gates wired into autonomy, away, night,
  auto-dispatch, prompt queues, and injections.
- **Provider-worker gap:** away/night/auto-dispatch/queue/brain still operate
  on Freebuff CLI tabs and are gated by the double ack. Non-Freebuff providers
  launch as interactive PTYs and use zero-token mesh notes; role-based
  unattended dispatch for them is **WB9** (next).
- **Audit fixes applied:** plain-login Freebuff gate; Freebuff CLI OFF blocks
  Deck/WORKBENCH/login; `LOG OUT ALL` resets one enabled account; provider PTY
  sessions stop in `shutdown()` and have STOP; provider saves flushed on
  shutdown; non-Freebuff slots default off; draft saves debounced + backup
  guard; stale paid-uplift messaging replaced; docs corrected to match UI.
- **Checks:** `cargo fmt`; `cargo check` clean (no warnings); `cargo test
  --quiet`: 460 passed, 3 ignored (main; added draft backup regression test) +
  10 passed (helper). `e2e` suites are legacy and have not been run since the
  8-slot/cap changes.

## Active boards

| Board | Scope | Status / next |
| --- | --- | --- |
| [docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md) | 8-slot registry, caps, Accounts UI, WORKBENCH, adapters, mesh, drafts | WB1–WB7 DONE; WB8 IN PROGRESS (e2e migration, spikes, screenshots) |
| [docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md) | Architecture, file map, protocols, Astra 6.3 handoff | Current as of 2026-12-18 |
| [docs/USING-PROVIDERS.md](docs/USING-PROVIDERS.md) | Plain user guide for providers, mesh, drafts, safety | DONE |
| [docs/PROVIDER-RESEARCH.md](docs/PROVIDER-RESEARCH.md) | Checked provider evidence and sources | DONE; re-verify in live spikes |
| [docs/CONNECT-CHATGPT.md](docs/CONNECT-CHATGPT.md) | Future paid ChatGPT connection plan | PLAN ONLY; no slot/login/usage |
| [docs/DESKTOP-PARITY.md](docs/DESKTOP-PARITY.md) | CODE workspace parity | DP1–DP5 done; DP6–DP12 next |
| [docs/AUTONOMY-ROADMAP.md](docs/AUTONOMY-ROADMAP.md) | Autonomous mode | AM1–AM4 done; guard updates noted here |
| [docs/ROADMAP-1.0.md](docs/ROADMAP-1.0.md) | 1.0 release gate R5 | Active; R5 waits for user go-ahead |

## Current cycle

| ID | Deliverable | Status | Evidence / next |
| --- | --- | --- | --- |
| PLAN-1 | Provider research and Hermes analysis | DONE | docs/PROVIDER-RESEARCH.md |
| PLAN-2 | Master board, decisions, roadmap | DONE | TASKS.md updated 2026-12-18 |
| PLAN-3 | Future ChatGPT plan (no slot) | DONE (docs) | docs/CONNECT-CHATGPT.md |
| WB0 | Lock decisions and boards | DONE | Decisions D1–D18 recorded |
| WB1 | Provider registry + 8-slot contract | DONE | `src/providers/`; `cargo test providers::` green; 8-slot normalize tests |
| WB2 | Caps, fair-use gate, account limits | DONE | `src/account_limits.rs`, `src/config.rs`; 1 CLI + 1 Desktop hard cap on every plan; `more_accounts` ignored; held never auto-restore |
| WB3 | Simple Accounts manager UI | DONE | `src/views_accounts.rs`, `views_settings.rs`; Providers & Fair Use card + slot toggles/tests |
| WB4 | Workbench grouping + role model | DONE | `src/workbench.rs`; pure grouping/rows/targets tests |
| WB5 | WORKBENCH screen + grouped sidebar | DONE (core; unit-tested) | `src/views_workbench.rs`, `app.rs`, `actions.rs`, `ui_state.rs`, `main.rs`; default screen `workbench`; Working/Settled/collapse/detail sidebar UI in WB9; visual check pending in WB8 |
| WB6.0 | Provider launch + slot gate | DONE | `src/pty_session.rs` `spawn_program`; `LaunchContext`/`LaunchDecision` wired in WORKBENCH for non-Freebuff slots; Freebuff gate in app spawn |
| WB6.1 | OpenCode adapter | DONE (unit-tested) | `src/providers/opencode.rs`; isolated XDG; live CLI spike pending |
| WB6.2 | Kilo Code adapter | DONE (unit-tested) | `src/providers/kilo.rs`; live CLI spike pending |
| WB6.3 | Antigravity CLI adapter | DONE (unit-tested) | `src/providers/antigravity.rs`; live terms/quota spike pending |
| WB6.4 | Junie Lite adapter | DONE (unit-tested) | `src/providers/junie.rs`; Lite offer/date spike pending |
| WB6.6 | Freebuff adapter + human-in-loop guard | DONE | `src/providers/freebuff.rs`, `autonomy.rs`, `brain.rs`, `night.rs`, `app.rs`; automation guards tested |
| WB6.7 | Hermes ACP trial helper | DONE (helper only) | `src/providers/hermes_acp.rs`; disabled by default; non-Freebuff only; live Hermes capability spike not run |
| WB7 | Slots across app/CLI/control + mesh | DONE (core) | `agent_mesh.rs`, `msg_cli.rs`, `control.rs` `from_agent`, draft wiring in `app.rs`, guard wiring; 460 tests pass; provider-worker automation remains WB9 |
| WB8 | e2e, docs, spikes, screenshots | IN PROGRESS | Docs/context created + audit corrections; e2e migration, live provider spikes, and visual/screenshot verification not done; legacy e2e not run |
| WB9 | Provider-worker automation + sidebar detail UI | NEXT | Non-Freebuff role-based dispatch/queue/away for provider PTYs; Working/Settled + collapse/hover/Map/Search sidebar; optional mesh LAN sync; see Backlog |
| WB-B1 | Future ChatGPT/Codex slot | BACKLOG | Blocked until user explicitly enables later |

## Decision log (locked 2026-12-18)

| ID | Decision | Status | Basis |
| --- | --- | --- | --- |
| D1 | **8-slot ceiling:** Freebuff CLI, Freebuff Desktop, OpenCode, Kilo, Antigravity, Junie Lite, Local/BYOK, one reserved disabled slot | DONE | User lineup |
| D2 | **Freebuff hard cap:** 1 CLI + 1 Desktop per PC on every plan; no second Desktop; every other provider max 1 slot per PC | DONE | Updated by latest user request; `more_accounts`/paid uplift ignored |
| D3 | **Fair-use gate:** warning + required checkbox before Freebuff sign-in/launch; no bypass; never edit Desktop files | DONE | Terms safety |
| D4 | **Provider lineup:** OpenCode, Kilo, Antigravity, Junie Lite (GPT-6 Luna), Local/BYOK; no Qwen Code, consumer Gemini CLI, or OmniRush free slots | DONE | Research |
| D5 | **No rule-breaking providers:** exclude ended free tiers and wrappers-banned terms | DONE | Research |
| D6 | **ChatGPT:** plan only; no slot, login, network, credential read, or plan usage | DONE | docs/CONNECT-CHATGPT.md |
| D7 | **Hermes:** trial helper only for non-Freebuff ACP providers (OpenCode/Kilo), disabled by default; never Freebuff | DONE (helper) | Research caveat; spike pending |
| D8 | **Workbench:** default WORKBENCH screen with grouped left sidebar + Chat/Code switch + main pane; keep DECK | DONE | User layout |
| D9 | **Sidebar groups:** project folders with counts now; Working/Settled groups, collapse/expand, hover details, Map/Search next | PARTIAL | `workbench.rs` grouping + folder list in `views_workbench.rs`; detail UI in WB9 |
| D10 | **Heavy roles:** provider + model preference per role; live model shown; no single hard-coded volatile model | DONE | `model_preference` + role targets |
| D11 | **Tracking:** TASKS.md + board files + project context + decision log + update ritual | DONE | This pass adds AGENTS.md and PROJECT-CONTEXT.md |
| D12 | **Freebuff automation:** all automatic sends blocked by default; manual human-started prompts only | UPDATED by D15 | Latest user request allows explicit opt-in risk acceptance |
| D13 | **1 CLI + 1 Desktop simultaneous:** allowed at hard cap, shows a warning, **not the default workflow**; Desktop monitor off by default; **2 Desktop NEVER** | DONE | `freebuff_account_warning`, `SIMULTANEOUS_WARNING`, `TWO_DESKTOP_WARNING`, cap tests |
| D14 | **Night/away limit:** maximum **6 hours**, overnight only | DONE | `NIGHT_MAX_MS = 6h` in `src/night.rs` |
| D15 | **Freebuff automation opt-in:** requires `freebuff_ack` AND `freebuff_automation_ack`; otherwise `auto_dispatch=false` and away/night/queue/injection blocked | DONE | `config.rs` sanitize + guards in `brain.rs`/`autonomy.rs`/`night.rs`/`app.rs`; default false |
| D16 | **Agent mesh:** zero-token passive local notes on shared bus (`agent.<alias>`, `agent.all`), per-agent cursors, CLI works without app; no Freebuff prompt injection; Desktop cannot send/receive | DONE (local-only) | `agent_mesh.rs`, `msg_cli.rs`, `control.rs`; unit tests; LAN sync backlog |
| D17 | **Durable drafts:** autosave every prompt/notes input atomically with backup + flush journal; recover at startup; clear only after successful send | DONE | `drafts.rs`, `app.rs`, `views_chat.rs`, `views_workbench.rs`; tests |
| D18 | **Astra 6.3 context:** keep roadmap, kanban, decisions, and architecture in-repo and update them every cycle | ONGOING | AGENTS.md, PROJECT-CONTEXT.md, TASKS.md, WORKBENCH-ROADMAP.md |

## User requirements recorded (2026-12-18, latest pass)

- Run the app on many agents, not just Freebuff; make communication between
  agents flawless, seamless, mostly hidden, never overwhelming, blazing fast,
  easy to use.
- Be careful about ban risk: away only for 6 hours at night, do not push luck,
  but keep power.
- Communication must be simple, cost-effective (zero-token/passive), efficient,
  modern, and have no chance of a ban.
- Extract small headaches away from the user.
- Keep detailed roadmap/kanban/context records in the repo and update them
  often, including for a future Astra 6.3 UI pass; commit and push fully and
  often, and at the end.
- 1 Freebuff Desktop + 1 Freebuff CLI logged in simultaneously must warn and
  not be the default workflow; 2 Freebuff Desktop accounts: NEVER.
- A 1000+ word prompt was lost: make sure it can never happen again.

## Risk register (top items)

| Risk | Owner | Mitigation | Status |
| --- | --- | --- | --- |
| Freebuff terms violation / account suspension (extra accounts, wrappers, automation) | WB2, WB6.6, WB7 | Hard 1 CLI + 1 Desktop; fair-use ack; automatic sends off unless double opt-in; passive human-started PTY; honest host caveat | DONE in code |
| Desktop sign-ins exceed cap outside the app | WB2, WB3 | Read-only count; CAP EXCEEDED; block launch/promote; user signs out in Desktop; never edit files | DONE |
| Prompt loss (long prompts, crash, failed send) | drafts | Atomic drafts.json + `.bak` + flushed journal; clear only after success; tests | DONE |
| Agent comms spam/overwhelm or accidental Freebuff injection | mesh | Bus notes only; own notes excluded; cursors prevent replay; no Freebuff injection; CLI passive | DONE |
| Free tiers/terms change (Antigravity, Junie Lite, Kilo, OpenCode roster) | WB6.1–6.4/WB8 | Adapters have warnings; live spikes still needed; model roles not hard-coded | OPEN |
| Hermes ACP trial fails or adds risk | WB6.7/WB8 | Disabled by default; non-Freebuff ACP only; live spike not run | OPEN |
| Legacy e2e suites assume 2+ CLI accounts and 10 h night | WB8 | Migrate `scripts/e2e.sh` to hard caps + 6 h; add provider/workbench/mesh/drafts cases; run graphically | OPEN |
| UI overwhelm / unviewed Workbench rendering | WB5/WB8 | Pure model tests pass; visual review + 1280×720 and 420×800 screenshots still pending | OPEN |
| Future ChatGPT plan accidentally consumes usage | WB-B1 | No slot now; plan-only doc; explicit user enable later | Deferred |
| Non-Freebuff providers have no unattended dispatch/queue yet; away/brain remains Freebuff-tab based and gated | WB9 | Honest docs; next card routes role-based work/queue/away to provider workers while gating only Freebuff targets | OPEN |
| Mesh notes are local-only; LAN sync not implemented | WB9/backlog | Docs say local-only; optional future card can push mesh notes through control/peers | OPEN |

## Backlog / next cards

- **WB9 (next, high value):** make provider slots first-class workers. Move
  provider PTY sessions into the central session lifecycle; route role-based
  dispatch, queue, away, and remote work to enabled non-Freebuff provider
  workers while `freebuff_auto_allowed()` gates only Freebuff targets (never
  auto-inject Freebuff; never 2 Desktop). Also add Working/Settled grouping,
  collapse, hover details, and Map/Search to the WORKBENCH sidebar; optional
  LAN mesh sync via control/peer bridge.
- **WB8a:** migrate legacy e2e suites to 1 CLI + 1 Desktop hard cap, 6 h
  night, double-ack gates; add providers/workbench/mesh/drafts e2e; run in
  graphical env; capture screenshots.
- **WB8b:** live provider spikes in temp homes (OpenCode, Kilo, Antigravity,
  Junie Lite offer, Hermes ACP) with dated notes in `docs/spikes/`.
- **WB9 (optional):** per-slot model preference editor and subtle mesh unread
  indicator; never auto-inject Freebuff. Keep small and optional.
- **WB-B1:** future ChatGPT/Codex slot; blocked until user asks.

## Card template

Every new card must state **Owns**, **Reads**, **Do not touch**,
**Deliverable** in one observable sentence, **Acceptance** command with
expected result, **Size**, **Depends**, **Status**, and **Evidence** (date,
files, command, exit code, what was not verified).

## Board update ritual

1. **Before a wave:** read AGENTS.md + TASKS + board; snapshot `git status`.
2. **Per card:** set IN PROGRESS; record files; run narrow acceptance; record
   exact command and exit code.
3. **Integrate:** check files on disk; rerun combined `cargo check` and
   `cargo test --quiet`; fix seams.
4. **Close a card:** DONE only with evidence; update current cycle, decisions,
   board, and docs; commit and push.
5. **Keep history:** archive completed waves; never delete goals, decisions,
   or risks. Update context before ending a cycle.

Status values: **DONE**, **READY**, **NEXT**, **IN PROGRESS**, **BLOCKED**,
**BACKLOG**, **DROPPED**. Evidence beats reports.
