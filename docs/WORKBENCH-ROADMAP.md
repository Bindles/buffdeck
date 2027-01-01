# WORKBENCH roadmap: multi-provider workbench, caps, and sidebar

**1 January 2027 UTC · Home and distribution** — [F1 progress](tickets/finish-F1.md) covers local flock history, the ONE tour, visible shortcut routing and temporary phone sessions. [Linux captures](screens/finish-home/README.md). Release staging includes both platforms. No tag or public release.

**Finish integration · 1 January 2027 UTC** — Astra took ownership after a225f33. [Placement](tickets/finish-E1.md), [local evidence checks](tickets/finish-E2.md) and [message correlation](tickets/finish-E3.md) are data-layer work. Live dispatch, history collection and review screens remain open. Resume with D journal integration before F1.

**31 December · [Product finish and Lead Buffy handoff](BUFFDECK-FINISH.md)** — C1–C3 implemented (Midnight, Buffy shortcut, current activity). Lead Buffy starts D1. History, routing and review remain planned.

**31 December 2026 · Dashboard** Shipped linked Home summaries, guided decision navigation, shared quota bars and missing-report states. [Desktop and narrow captures](screens/dashboard/README.md).


**2026-12-31 · Astra** — [ONE visual pass](LOOK.md) opens on Home for new profiles. Explicit choices and access to the older workbench remain available. A later pass can measure the animated board on physical PCs.

[Fleet pass](FLEET-CORE.md) — Local round trip verified. Still open are a supported Buffy trigger, physical PC recovery, phone reachability and old laptop measurements.

Status date: **2026-12-20**. **WB1–WB7 and WB9 core are implemented** (commits
`e07a3a2`, `5cb9204`, audit fixes, plus the WB9 commit) with 590 passed + 5
ignored main unit tests (595 total) and 10 helper tests green (PD2 wave added
AM6 autonomy limits, DP-B2 safe CODE editing, DP-B3 shortcut remapping, and
DP-B4 DECK launcher polish; PD3 wave adds DP6 local-only CODE preview, DP7
per-turn snapshots and UNDO TURN, and AM10 goal-to-project; GT wave added goal
templates; PO wave added AM-B2–B4 autonomy notifications, adaptive brain
ticks, board filters/history, and caches; NX wave added remote-aware adaptive
ticks, `/ctl/task-board` HTTP coverage, and filter-chip/history UI click
checks; PD4 wave adds LAN mesh push/pull + `mesh sync`, remote worker dispatch (`worker send --pc`, `/worker-send`), CODE OPEN IN BROWSER for loopback HTTP/HTTPS, WB8b provider spike harness + dated notes, and WORKBENCH hover cards via GPUI `on_hover`; PD5 wave adds remote `worker status --pc` / `worker cancel --pc` (`/worker-list`, `/worker-cancel`), the 0600 `mesh-outbox.json` offline outbox flushed on the next app run, and 420x800 narrow project-chip hover cards). **WB8a is DONE:** legacy e2e suites are migrated to the 1 CLI +
1 Desktop hard cap and `./scripts/e2e.sh all` passes all 30 suites in headless
sway (WSL Ubuntu 24.04). **WB10 is DONE:** hosted zero-price Studio, build
queue, `ask-free` CLI, `phone` forced command, and the `hosted/` browser
workbench. **WB11 is DONE (this wave, user direction 2026-12-19):** Freebuff is
the center workflow again (default WORKBENCH Chat pane is the Freebuff center;
hosted Studio opens only under ASK as a text-only helper with no computer
use), the Free-only PTY guard is removed, and iPhone support is finished
(`help` in `buffdeck-msg phone`, `scripts/iphone-ssh-setup.sh`,
`docs/IPHONE.md`, Home Screen support for `hosted/`). **WB12 is DONE (this
wave, 2026-12-19):** the computer-use handoff queue lets hosted replies
(**Hand to Freebuff**), provider terminals (`buffdeck-msg handoff send`), and
the iPhone (`handoff <text>`) ask Freebuff to use the computer; the Freebuff
center lists handoffs and **Use in Freebuff** loads the text into the Freebuff
chat composer; `docs/COMPUTER-USE.md` records the workflow and the
alternatives. **PD-W1 is DONE (2026-12-19):** parallel provider-worker
delivery (`plan_tick`, multi-slot auto-launch, one job per ready slot per tick,
1.8 s per-slot pacing). **RD-W4 (WB9 polish, 2026-12-19) is DONE:** the
selected project shows a `branch · age · computer` details line, and a violet
`MESH n` pill appears in the sidebar FREEBUFF row and Freebuff center header
when the local `freebuff` alias has unread mesh notes. **PD4 (2026-12-19) is
DONE:** hover cards for project/session rows, LAN mesh push/pull with
`mesh sync`, and remote worker dispatch (`worker send --pc`) landed. **PD5
(2026-12-19) is DONE:** remote worker status/cancel, the mesh offline outbox,
and 420x800 narrow project-chip hover cards landed; still open: WB8b live
provider login/quota/terms verification, narrow session-row hover, and the R5
release gate (user OK, tag, push, CI, real OS builds). **WB9-R (2026-12-19) is DONE:** away/night/autonomy
auto-dispatch and task dispatch route to enabled non-Freebuff worker slots
with Freebuff acks off while the Freebuff brain loop stays blocked. **K wave
(2026-12-20) is DONE:** native Windows port (all 20 gaps in
[WINDOWS-PORT.md](WINDOWS-PORT.md) handled; ProjMap on Windows via `projmap-win`,
headless `scripts/smoke-windows.ps1` 9/9, Windows unit suite 661 passed / 0
failed / 7 ignored), native tool calling + opt-in computer-use bridge
(`buffdeck-msg tool|computer`), workflow presets (`freebuff_center`,
`desktop_models`, `desktop_cli_same_account`) with preset-aware worker routing
and `buffdeck-msg workflow status|set`, Flowkit video completion (`flow-arch`,
`improve-architecture`, `PR.md`, context hygiene), Studio/context/token cost
caps and updated effort policy. Board: [KANBAN.md](KANBAN.md); evidence:
TASKS.md K1–K12 and K0. This board owns the
workbench pass; the master index, goals, guardrails, and decision log are in
[TASKS.md](../TASKS.md). Architecture and Astra 6.3 handoff notes live in
[PROJECT-CONTEXT.md](PROJECT-CONTEXT.md) and [AGENTS.md](../AGENTS.md); the
plain user guide is [USING-PROVIDERS.md](USING-PROVIDERS.md). Checked provider
evidence and sources are in [PROVIDER-RESEARCH.md](PROVIDER-RESEARCH.md). The
future paid ChatGPT plan is [CONNECT-CHATGPT.md](CONNECT-CHATGPT.md) (plan
only; no slot now).

## North star

One daily app that feels like a simpler, more elegant Freebuff Desktop:
grouped project sidebar on the left, Chat/Code switch at the top, and the
workbench in the main pane. It runs the official CLIs of several providers,
keeps Freebuff use strictly within its rules, shows the state of every slot at
a glance, and keeps BuffDeck's existing strengths (Fleet, history, CODE
workspace, automation for non-Freebuff providers, safety).

## Normalized brief (what the user asked for)

| ID | Requirement | Notes |
| --- | --- | --- |
| R1 | Expand from 4 profiles to **8 provider account slots** max | Freebuff 2 + four free providers + Local/BYOK + reserved slot |
| R2 | Add **OpenCode, Kilo Code, Antigravity CLI, Junie Lite (GPT-6 Luna)**, plus Local/BYOK; support 3 heavy models | Antigravity replaces consumer Gemini CLI; Qwen Code, consumer Gemini CLI, and OmniRush are excluded from free slots |
| R3 | **Fair-use cap and warning on Freebuff** | Hard 1 CLI + 1 Desktop per PC; required fair-use checkbox before Freebuff sign-in; CAP EXCEEDED message if Desktop has >1 account; never sign out Desktop automatically |
| R4 | **Easy, simple way to manage providers** | Compact Accounts manager, per-slot status/actions, advanced options folded; no secrets shown |
| R5 | **Hook up paid ChatGPT without using usage yet** | Plan only now: no slot, no login, no network, no credential read; [CONNECT-CHATGPT.md](CONNECT-CHATGPT.md) |
| R6 | **Workbench with Freebuff-Desktop-like grouped sidebar** | New default WORKBENCH: grouped project sidebar + Chat/Code switch + main pane; DECK kept |
| R7 | **No automatic Freebuff usage** | Block away/night, queue auto-dispatch, Fleet remote prompts, and build auto-dispatch for Freebuff slots; manual human-started prompts only; other providers keep automation |
| R8 | **Model roles** | 3 named heavy roles + support choices; configurable model preference per slot; live model shown; never hard-code one volatile model ID as the only option |
| R9 | **Hermes harness decision** | Trial Hermes only for non-Freebuff providers that support ACP (OpenCode/Kilo); Freebuff stays direct official PTY; disabled by default; stop/fallback to direct ACP if Hermes cannot drive them |
| R10 | **Chat-to-project organization** | Sidebar groups by project, with Working/Settled groups, counts, collapse/expand, hover details, Map pinned like the screenshot |
| R11 | **Hermes harness decision (research)** | Separated from R9; see [PROVIDER-RESEARCH.md](PROVIDER-RESEARCH.md) |
| R12 | **Easy migration from current 4-profile setups** | Existing chats/history/targets remain reachable; extra Freebuff credentials are held, not deleted |
| R13 | **Keep the bigger picture tracked** | TASKS.md index + this board + research doc + decision log + update ritual |
| R14 | **Documentation and UI stay honest** | Status labels reflect real checks; no secret values in logs/docs/tests; after implementation README/CHANGELOG updated and e2e screenshots captured |
| R15 | **Per-provider cap** | Every non-Freebuff provider: max 1 slot per PC; Freebuff: max 2 accounts per PC (1 CLI + 1 Desktop, hard cap); total 8 slots |

Traceability: R1→WB1/WB2; R2→WB6.1–6.4/WB6.7; R3→WB2/WB3/WB8;
R4→WB3; R5→CONNECT-CHATGPT.md/WB-B1; R6→WB4/WB5; R7→WB6.6/WB7;
R8→WB4; R9→WB6.7; R10→WB4/WB5; R11→research; R12→WB1/WB7/WB8;
R13→TASKS.md/WB0; R14→all cards + WB8; R15→WB1/WB2/WB7.

## LLM best-practice guardrails

1. **Contract-first; no cross-card sibling dependencies.** Fix providers,
   limits, roles, and slot ids before parallel work. Parallel cards use only
   the provider contract and existing code.
2. **One owner per file per wave.** `app.rs`, `actions.rs`, `ui_state.rs`,
   `main.rs`, `pty_session.rs`, and `login.rs` are serial seams. Never fan out
   two cards onto one file.
3. **Evidence over claims.** Every card records files changed, exact command
   with exit code, result, and what was not verified. Integrator checks the
   tree delta before the next wave.
4. **Falsifiable acceptance.** Each card has one narrow, runnable command; no
   "should work" reports.
5. **Small slices, single main change.** Add icon-safe glyphs and fallbacks
   before UI copy; no unrequested new dependencies; keep existing screens
   reachable.
6. **Stop on blockers; no invented decisions.** A blocked card reports the
   blocker; the integrator decides or asks the user.
7. **Safety by construction for parked/reserved states.** Unavailable slots
   cannot spawn processes, touch sockets, or read credential files. Tests use
   temp homes and fake binaries; never touch real `~/.config/freebuff-desktop`,
   `~/.config/manicode`, `~/.config/buffdeck`, `~/.local`, or `~/.codex`.
8. **Build only what was asked.** No extra pages, sign-in systems, backend, or
   telemetry. Keep existing behavior unless a card requires the change.
9. **Docs follow verified behavior.** Do not put numbers in docs before a
   check confirms them. Keep TASKS/WORKBENCH in sync.

## Decisions (canonical log lives in TASKS.md)

All decisions D1–D12 are **ACCEPTED** (D11 DONE). Summary:

- **8 slots:** Freebuff CLI, Freebuff Desktop, OpenCode, Kilo Code,
  Antigravity CLI, Junie Lite (GPT-6 Luna), Local/BYOK, Reserved future slot.
- **Caps:** Freebuff 1 CLI + 1 Desktop hard cap (max 2 accounts per PC, no
  second Desktop); every other provider max 1 slot per PC; total ceiling 8.
- **Fair use:** warning + required checkbox before Freebuff sign-in; no bypass;
  never edit Freebuff Desktop sign-in files.
- **Freebuff automation:** all automatic sends blocked; manual prompts only;
  other providers keep automation.
- **ChatGPT:** plan only ([CONNECT-CHATGPT.md](CONNECT-CHATGPT.md)); no slot.
- **Hermes:** limited trial only for non-Freebuff ACP providers
  (OpenCode/Kilo); disabled by default; Freebuff stays direct PTY.
- **Workbench:** new default WORKBENCH; left sidebar grouped by project folder
  with Working/Settled groups, collapse/expand, search, New chat, Map, and
  provider sessions grouped under their folder (project/session hover cards
  since PD4); Chat/Code switch; keep DECK.

## Proposed 8-slot map (canonical)

| # | Slot | Provider / role | Free or paid | Default | Cap (per PC) and notes |
| --- | --- | --- | --- | --- | --- |
| 1 | Freebuff CLI | Freebuff; **Heavy (human-started)** | Free ad-funded | On | Hard max 1 CLI account; official CLI in PTY; no auto sends |
| 2 | Freebuff Desktop | Freebuff; Monitor / extra slot | Free | On | Hard max 1 Desktop account; same account as CLI intended; read-only monitor; never edit Desktop login files |
| 3 | OpenCode | OpenCode; Support / BYOK-local | Free promotional roster or BYOK/local | On | Max 1 slot; official CLI only; verify PTY-host rule before enabling free Zen (else BYOK/local) |
| 4 | Kilo Code | Kilo; **Heavy** | Kilo Auto Free | On | Max 1 slot; data-use warning for free routing |
| 5 | Antigravity CLI | Google Antigravity; **Heavy** | Free personal tier (quota unpublished) | On after spike | Max 1 slot; verify current install/login/terms in temp HOME |
| 6 | Junie Lite (GPT-6 Luna) | JetBrains Junie; Support / Heavy candidate | Free Lite tier (verify end date) | On after spike | Max 1 slot; interactive only; show expiry/availability warning |
| 7 | Local / BYOK | Ollama, llama.cpp, OpenAI-compatible endpoint | Free local or user's own key | Optional | Max 1 slot; keys managed by user/OpenCode provider config, never stored in BuffDeck logs/UI |
| 8 | Reserved | Disabled future slot | — | Off | No ChatGPT slot now; no Qwen Code / consumer Gemini CLI / OmniRush free slot; enable only with a new verified decision |

**How the 8 slots add up:** 2 Freebuff + 4 added providers + Local/BYOK + 1
reserved slot = 8. If the user later fills the reserved slot, it still counts
inside the 8 ceiling and must respect 1 slot per provider. Slot 2 stays empty
if Freebuff Desktop is not signed in. If more than one Desktop sign-in email is
found, show **CAP EXCEEDED** and block launch/promotion; the user must sign out
in Freebuff Desktop itself.

## Model roles

GPT-6 Luna is free through Junie Lite; paid ChatGPT/Codex is not in the slot
map now (future plan only). Heavy and Support roles route by provider + model
preference; roles are configurable because free rosters and quotas are
volatile.

| Role | Provider(s) | Default model preference | How it is used |
| --- | --- | --- | --- |
| Heavy (human-started) | Freebuff CLI | Freebuff top current model (Freebuff Ultra; discovered labels) | Default first pick when CLI slot available and human is present |
| Heavy 2 | Kilo Code | Kilo Auto Free | Free hosted fallback for big tasks; warn about free-tier data use |
| Heavy 3 | Antigravity CLI | Antigravity Gemini 4 Hydrogen | Heavy fallback after spike confirms live model/quota; verify model label at launch |
| Support | OpenCode | OpenCode live free-roster model (DeepSeek Flash, Muse Spark, Mimo, Nemotron at research; refresh live) | Default light task; fallback to local; 1 slot |
| Support | Junie Lite | GPT-6 Luna | Secondary support while free Lite offer lasts |
| Support | Local / BYOK | Local model or user's BYOK endpoint | Offline/fallback; no vendor quota |
| Future (plan only) | ChatGPT / Codex | — | No slot; see [CONNECT-CHATGPT.md](CONNECT-CHATGPT.md) |

Rules:
- The role label names the role, not a permanent model. Show the model picked
  at launch and its last-verified time.
- Never route to a slot that is Off, Reserved, missing a binary, missing auth,
  or over cap. Given a role, try the next eligible provider and report which
  one was picked, or return "no eligible slot for role".
- User can override the model per slot in the future slot settings; once a
  custom model is set, the workbench does not silently switch it.
- Do not call a provider API to discover models. Use local metadata, provider
  config hints, and the user's configured preference.
- Cost-efficiency effort policy (`src/effort.rs`): medium reasoning by default
  and for code exploration, high only for deep tasks, max/ultra reserved for
  rare hardest work. Provider model hints and `/reasoning` hints show it;
  never default to high or max/ultra.
- Flowkit workflow: the standalone kit lives in `flowkit/` (the Matt Pocock
  video loop: grill with docs → glossary + ADRs → spec → tickets → fresh-session
  worktree implement → two-axis review → retro) and `src/flowkit.rs` embeds and
  runs it. The WORKBENCH Freebuff center shows a `WORKFLOW · FLOWKIT` card with
  the `wbflow` text box and INIT, GRILL, GLOSSARY, ADR, SPEC, TICKETS,
  IMPLEMENT, REVIEW, RETRO buttons; the command palette has the same nine
  `flow-*` actions (group Workflow, no default keys). Prompt steps load the
  prompt into a fresh Freebuff chat composer (human presses Enter; never
  auto-sent; clipboard fallback if Freebuff is not ready); the composer shows
  one clipped line and the full prompt copy is saved under
  `<home>/flow-prompts/<project>-<step>.md`; IMPLEMENT opens the fresh chat in
  the ticket worktree; `buffdeck-msg flow` runs the kit locally with BuffDeck
  closed. Evidence: the `flow` e2e suite (31st suite) passes on its own in WSL
  with `flow-strip.png`, `flow-grill.png`, and `flow-implement.png` screenshots
  reviewed in a headless Linux window. See [WORKFLOW.md](WORKFLOW.md).

## Milestones and dependency-free waves

| Milestone | Cards | Exit check |
| --- | --- | --- |
| M0 Plan + contract | PLAN-1..3, WB0, WB1 | Plan docs updated; decisions recorded; contract compiles and its unit tests pass |
| M1 Parallel core | WB2, WB3, WB4, WB6.1, WB6.2 | Caps, Accounts UI, workbench model, OpenCode/Kilo adapters compile and pass unit tests; no real credential paths touched |
| M2 Workbench, launch, rest of adapters | WB5, WB6.0, WB6.3, WB6.4, WB6.6, WB6.7 | WORKBENCH renders grouped sidebar + Chat/Code; launch gate works; spikes recorded; Freebuff guard tests pass |
| M3 Integration across app | WB7 | Full `cargo test` green; CLI help shows 8 slots; Freebuff auto-send guards wired at all call sites |
| M4 Proof and docs | WB8 | e2e `providers`/`workbench` suites pass; fmt/check/test/build green; README/docs updated. DONE: legacy suite migration + full `all` run, hover tooltip details (PD4-W4); still open: live provider login/quota/terms verification (WB8b harness DONE) |

Rules for waves:
- Flat waves only (subagents cannot spawn subagents); width ≤ 6.
- **W0 (done):** PLAN-1..3 + WB0.
- **W1:** WB1 alone (contract first).
- **W2:** WB2, WB3, WB4, WB6.1, WB6.2.
- **W3:** WB5, WB6.0, WB6.3, WB6.4, WB6.6, WB6.7 (6 cards). WB5 owns
  `app.rs`/`actions.rs`/`ui_state.rs`/`main.rs`; WB6.0 owns
  `pty_session.rs`/`login.rs`; provider adapters own only their new files.
- **W4:** WB7 alone (serial across slots/CLI/control/brain/fleet).
- **W5:** WB8 alone (e2e/docs).
- Integrate after every wave (snapshot `git status --porcelain=v1`, check owned
  files, rerun acceptance). WB5 runs in W3 after WB3/WB4 complete and reads
  their files on disk; if an expected sibling file or helper is missing or
  mismatched, report the blocker to the integrator rather than editing a
  sibling-owned file.

## Cards

### WB0 — Lock decisions and boards (S) — DONE

- **Owns:** `TASKS.md`, `docs/WORKBENCH-ROADMAP.md`,
  `docs/PROVIDER-RESEARCH.md`, `docs/CONNECT-CHATGPT.md`, `README.md`,
  `docs/ROADMAP-1.0.md`, `docs/DESKTOP-PARITY.md`
- **Reads:** all source, the screenshot
- **Deliverable:** Decisions D1–D12 recorded; answers Q1–Q8 recorded; roadmap
  and research docs written; links verified; ChatGPT plan written; no code.
- **Acceptance:** Local links resolve; `git diff --check` clean; decisions and
  slot map agree across TASKS and WORKBENCH.
- **Do not touch:** `src/**`, `scripts/**`.
- **Evidence (2026-12-18):** user answers recorded in TASKS; local link check
  reported `none`; `git diff --check` exit 0. One audit ran; fixes applied and
  verified by reading/checks.

### WB1 — Provider registry and 8-slot contract (M) — DONE

- **Owns:** `src/providers/` (new dir: `mod.rs` and one stub per provider),
  `src/config.rs`, `src/main.rs`
- **Reads:** `src/app.rs`, `src/account_limits.rs`, `src/control.rs`,
  `src/msg_cli.rs`, `src/brain.rs`, `src/views_settings.rs`,
  `docs/PROVIDER-RESEARCH.md`, `docs/WORKBENCH-ROADMAP.md`
- **Deliverable:** New provider module with pure types/constants and an 8-slot
  config shape:
  - `ProviderId` = FreebuffCli, FreebuffDesktop, OpenCode, Kilo, Antigravity,
    JunieLite, LocalByok, Reserved (Reserved is disabled and never launches).
  - `SlotRole` = Heavy, Support, Monitor, Parked; `LaunchKind` = Pty,
    ReadOnlyDesktop, Parked; `ProviderSlot { id, label, provider, role,
    model_preference, enabled }` with no tokens/cookies/secrets.
  - `LaunchSpec { program, args, env, warnings }` with a constructors contract
    all adapters use; `LaunchDecision` = Launch(LaunchSpec) | Parked |
    Refused(reason).
  - Constants `MAX_SLOTS = 8`, `MAX_FREEBUFF_CLI = 1`,
    `MAX_FREEBUFF_DESKTOP = 1`, `MAX_FREEBUFF_ACCOUNTS = 2`,
    `NON_FREEBUFF_SLOT_CAP = 1`; input ids `slot0..slot7` fixed; stable slot
    ids: 0=Freebuff CLI, 1=Freebuff Desktop, 2=OpenCode, 3=Kilo,
    4=Antigravity, 5=Junie Lite, 6=Local/BYOK, 7=Reserved.
  - Pure shared helpers fixed here so parallel cards do not depend on each
    other: `DesktopCapState { WithinCap, Exceeded }` +
    `desktop_cap_state(desktop_emails: &[String])` (counts distinct emails
    case-insensitively, no file I/O); `freebuff_account_count(slots)`;
    `provider_slot_ok(slots, provider)` (max 1 per non-Freebuff provider; max
    2 Freebuff accounts: 1 CLI + 1 Desktop); `freebuff_ack` boolean setting
    (default false).
  - 8-slot defaults; legacy config migration maps old profiles to Freebuff CLI
    ids `slot0` (+ held extras) and keeps old chats/history readable; extra
    credentials are never deleted. Existing Freebuff flows keep their behavior
    where not contradicted by caps.
  - Adapter stubs have impl-only placeholder `fn launch(_slot) ->
    LaunchDecision` that returns Refused("adapter not implemented") so the
    contract compiles; each real adapter card replaces only its own stub file.
- **Acceptance:** `cargo test providers:: && cargo test config:: && cargo check`
  pass; pack of 8 slots round-trips; legacy config migrates without deleting
  files; mismatch >1 CLI/total caps rejected by helpers; no real home touched.
- **Do not touch:** other `src/*.rs` implementation files, views, docs.
- **Status:** READY (W1).

### WB2 — Caps, fair-use gate, account limits (M) — DONE

- **Owns:** `src/account_limits.rs`
- **Reads:** `src/providers/mod.rs`, `src/config.rs`, `src/pty_session.rs`,
  `src/login.rs`, `src/onboarding.rs`
- **Deliverable:** Enforce caps against account state using WB1 helpers:
  - Freebuff CLI hard max 1 account (even with paid/`more_accounts`); legacy
    extra signed-in CLI profiles are held, never deleted.
  - Freebuff Desktop: hard max 1 distinct sign-in email (`desktop_cap_state`);
    if 2+ emails are signed in, return Exceeded with the message to sign out
    extra accounts in Freebuff Desktop; never write/sign out Desktop files.
  - Fair-use gate: before a Freebuff sign-in flow, require
    `freebuff_ack == true`; the UI text must say one account per person, extra
    free usage is unfair and against Freebuff's terms, and accounts can be
    suspended. No bypass for paid or "more accounts". Provide ack get/set
    helpers.
  - Other providers: max 1 slot per provider per PC; total 8 slots.
  - If a non-secret CLI email is already available without reading tokens,
    compare with Desktop email and flag a mismatch warning (same account in
    both is desired).
  - Status/warning text helpers for UI cards. Never read token/cookie files.
- **Acceptance:** `cargo test account_limits:: && cargo check`; tests for 8-slot
  ceiling, 1 CLI hard cap, 1 Desktop hard cap/2+ emails Exceeded, fair-use ack
  required, non-Freebuff 1-per-provider cap, legacy hold without deletion,
  mismatch warning; no real home/config touched.
- **Do not touch:** `src/providers/*`, `config.rs` (report gap to integrator),
  `app.rs`, views.

### WB3 — Simple Accounts manager UI (M) — DONE

- **Owns:** `src/views_accounts.rs` (new), `src/views_settings.rs`
- **Reads:** `src/providers/mod.rs`, `src/widgets.rs`, `src/theme.rs`,
  `src/views_common.rs` (parallel with WB2: do not compile against new
  `account_limits.rs` functions; use the helper types fixed in WB1)
- **Deliverable:** A compact Accounts manager rendered in CONFIG and reusable
  by WORKBENCH, showing the 8 slots as rows:
  - Freebuff CLI and Desktop rows (hard caps; fair-use notice and required
    checkbox in the Freebuff sign-in flow; CAP EXCEEDED state when >1 Desktop
    email is signed in; no second Desktop row/option; never offer to sign out
    Desktop for the user — tell them to do it in Desktop).
  - OpenCode, Kilo, Antigravity, Junie Lite, Local/BYOK rows: status, role,
    live model, primary action (Set up/Connect/Launch), `c` configure,
    `p` provider info/terms; inline warnings for free-tier data use, quota
    unpublished, Lite offer expiry.
  - Reserved slot 8: disabled "Reserved for a future provider" row; no connect
    action; no ChatGPT row.
  - One primary action per row; secondary buttons fold below; no secrets
    displayed; narrow width (420 px) stacks actions vertically.
  - Update `views_settings.rs` for 8 slots/providers; if provider status
    helpers are not committed by W2, render from the WB1 slot list and report
    the missing helper to the integrator.
- **Acceptance:** `cargo test views_accounts:: && cargo check` (pure helpers
  for slot rows/status labels/warning gating); no secret values displayed;
  e2e `ui`/`workbench` captures at 1280×720 and 420×800 are owned by WB8.
- **Do not touch:** `src/views_workbench.rs`, `src/app.rs`, `src/config.rs`,
  `src/providers/*`, `src/account_limits.rs`.

### WB4 — Workbench grouping and model-role model (M) — DONE

- **Owns:** `src/workbench.rs` (new)
- **Reads:** `src/providers/mod.rs`, `src/config.rs`, `src/history.rs`,
  `src/code.rs`, `src/views_code.rs`, `docs/WORKBENCH-ROADMAP.md`
- **Deliverable:** Pure, testable data model for the workbench:
  - Sidebar tree: groups by project, then Working vs Settled sections with
    counts, collapsed state, urgency/recent ordering, and row display fields
    (title, project, provider badge, age, status dot, hover details: project,
    branch, computer, age). Include New chat, New project, Search, Map actions.
  - Chat rows come from existing chat tabs/history only; no new chat store or
    database; terminals stay in existing DECK data, shown in the Code view.
  - Role targets: `default_heavy_target`, `default_support_target`,
    `target_for_role(role, slots)` choose eligible enabled slots with
    `model_preference`; never pick Reserved/Parked/Off; skip unavailable
    adapters and report which provider was chosen or "no eligible slot for
    role". Manual override accepted; no provider network calls.
  - Chat/Code view state modeled purely (no drawing in this card).
- **Acceptance:** `cargo test workbench:: && cargo check`; tests for grouping,
  Working/Settled counting, collapse, hover fields, role target order and
  fallback with fake slots; no new deps; no filesystem/network.
- **Do not touch:** `src/app.rs`, `src/actions.rs`, `src/ui_state.rs`,
  `src/views_*.rs`, `src/config.rs`, `src/providers/*`.

### WB5 — WORKBENCH screen with grouped sidebar (L) — DONE (sidebar detail UI completed in WB9)

- **Owns:** `src/views_workbench.rs` (new), `src/actions.rs`,
  `src/ui_state.rs`, `src/app.rs`, `src/main.rs`
- **Reads:** `src/workbench.rs`, `src/views_accounts.rs`,
  `src/providers/mod.rs`, `src/views_deck.rs`, `src/views_code.rs`,
  `src/views_common.rs`, `src/theme.rs`, `src/widgets.rs`
- **Deliverable:** New default screen (selected at startup) that matches the
  Freebuff Desktop feel the user asked for, kept simpler:
  - Left sidebar (about 36–42 cols): utility icons rail; New chat, New project,
    Search; Map "Central Map of All Projects" pinned; project sections (e.g.
    Misc, filesys, contribx, RustXPort, make-my-github-nice, Bdo-Vision) with
    Working (n) and Settled (n) groups, counts, collapse, status dot, age, and
    hover/details view; selection highlight.
  - Top of main pane: Chat/Code switch and project/chat title; Chat shows the
    active terminal/chat area; Code shows the existing code/terminal/workspace
    view (reusing CODE/DECK rendering, not rewriting it).
  - Empty state with New chat and Manage providers → CONFIG Accounts; status
    footer with active slot/model and usage summary only when configured.
  - Keyboard keys shown in footer help and actions registered for New chat,
    New project, Search, Map, switch Chat/Code, switch project group;
    navigation stays reachable from existing screens.
  - Screenshot check (side-by-side with the user's screenshot at 1280×720 and
    narrow 420×800). Keep DECK and all existing screens and their tests intact.
  - If WB3/WB4 files are not available when this card runs, report the blocker
    (do not edit sibling-owned files). W5 owns final e2e screenshots.
- **Acceptance:** `cargo test views_workbench:: && cargo test actions:: &&
  cargo test ui_state:: && cargo check`; snapshot tests confirm sidebar groups,
  Chat/Code toggle, and 420×800 no clipping; all existing tests still list
  (run full `cargo test` at integration).
- **Do not touch:** `src/views_accounts.rs`, `src/views_settings.rs`,
  `src/workbench.rs`, `src/providers/*`, `src/pty_session.rs`, `src/login.rs`,
  `src/account_limits.rs`, `src/config.rs`, `src/control.rs`, `src/brain.rs`.

### WB6.0 — Provider launch and slot gate (M) — DONE

- **Owns:** `src/pty_session.rs`, `src/login.rs`
- **Reads:** `src/providers/mod.rs`, `src/providers/*.rs`,
  `src/account_limits.rs`, `src/config.rs`, `src/workbench.rs`
- **Deliverable:** Wire provider `LaunchDecision`s into the PTY spawn path.
  Non-Freebuff providers launch their official CLI with the adapter's
  `LaunchSpec` program/args/env and isolated per-slot config folder; Freebuff
  keeps its existing CLI behavior. `login.rs` runs Freebuff login only for
  Freebuff slots, only after the fair-use ack gate passes from `account_limits`,
  and never runs provider login automatically; other providers show manual
  instructions or official device flow. Refuse to spawn for Parked,
  ReadOnlyDesktop, Reserved, missing binary, missing auth, or limit errors;
  report the reason clearly. No credential contents read/logged. Existing
  Freebuff PTY tests stay green.
- **Acceptance:** `cargo test pty_session:: && cargo test login:: && cargo check`
  pass; fake-CLI tests launch a non-Freebuff PTY and a parked/desktop/refused
  case; ack gate blocks Freebuff login until acknowledged; no real home/config
  paths are touched.
- **Do not touch:** `src/providers/*.rs`, `src/account_limits.rs`,
  `src/config.rs`, `src/app.rs`, `src/views_*.rs`.

### WB6.1 — OpenCode adapter (M) — DONE (unit-tested)

- **Owns:** `src/providers/opencode.rs` (new; replaces WB1 stub)
- **Reads:** `src/providers/mod.rs`, `docs/PROVIDER-RESEARCH.md`
- **Deliverable:** Detect the official `opencode` binary/version and
  non-secret login state; return a `LaunchDecision` with a `LaunchSpec` using
  an isolated per-slot provider config folder; expose model/local-provider
  hints and warnings (promotional free roster, data retention, no direct free
  API); fail clearly when the binary is missing. Before enabling free Zen,
  confirm in the spike note whether the official CLI inside a third-party PTY
  host is acceptable under OpenCode's free client rule; if unclear, keep free
  Zen disabled by default and report the blocker (BYOK/local remains the
  path). Never call the free Zen API directly or proxy it.
- **Acceptance:** `cargo test providers::opencode && cargo check` with fake
  binaries and temp homes; no network call in detection; no credential file
  read.
- **Do not touch:** other provider files, `config.rs`, `app.rs`, views,
  `pty_session.rs`.

### WB6.2 — Kilo Code adapter (M) — DONE (unit-tested)

- **Owns:** `src/providers/kilo.rs` (new; replaces WB1 stub)
- **Reads:** `src/providers/mod.rs`, `docs/PROVIDER-RESEARCH.md`
- **Deliverable:** Detect official Kilo CLI (`kilo`/`kilocode` as verified) and
  return a `LaunchSpec` for the Auto Free / free model routing mode, with an
  isolated per-slot config folder. Expose the free-tier data-use warning and
  model list hints from local config only. Missing binary/unknown state gives
  a clear setup hint. Spike records real signed-in free-model availability and
  data-routing notices with date/source in the card report (integrator records
  it in docs).
- **Acceptance:** `cargo test providers::kilo && cargo check` with fake
  binary/temp home; no network in detection; no credential read.
- **Do not touch:** other provider files, `config.rs`, `app.rs`, views.

### WB6.3 — Antigravity CLI adapter (M) — DONE (unit-tested; live spike pending)

- **Owns:** `src/providers/antigravity.rs` (new; replaces WB1 stub),
  `docs/spikes/antigravity.md` (new)
- **Reads:** `src/providers/mod.rs`, `docs/PROVIDER-RESEARCH.md`
- **Deliverable:** First verify current install/login/terms in a temp HOME;
  record method, quota wording, checked date, and source URLs in
  `docs/spikes/antigravity.md`. If allowed, ship detection + `LaunchSpec` +
  missing-binary state + quota-unpublished warning (heavy role, Gemini 4
  Hydrogen label verified at launch). If terms block wrapper/PTY use, record
  that and stop; do not ship.
- **Acceptance:** spike note exists with URLs/date; `cargo test
  providers::antigravity && cargo check`; fake-binary and missing-binary tests.
- **Do not touch:** other provider files, `config.rs`, `app.rs`, views,
  `PROVIDER-RESEARCH.md`.

### WB6.4 — Junie Lite / GPT-6 Luna adapter (M) — DONE (unit-tested; live spike pending)

- **Owns:** `src/providers/junie.rs` (new; replaces WB1 stub),
  `docs/spikes/junie.md` (new)
- **Reads:** `src/providers/mod.rs`, `docs/PROVIDER-RESEARCH.md`
- **Deliverable:** Verify free Lite access and offer end date in a temp HOME;
  record method, status, checked date, and URLs in `docs/spikes/junie.md`.
  Detect official Junie CLI and return `LaunchSpec` using the Lite preset (no
  API-key/headless promise); show expiry/availability warning when unverified
  or expired. Stop and report if free Lite is unavailable.
- **Acceptance:** spike note exists with URLs/date; `cargo test providers::junie
  && cargo check`; fake-binary and missing-binary tests.
- **Do not touch:** other provider files, `config.rs`, `app.rs`, views,
  `PROVIDER-RESEARCH.md`.

### WB6.6 — Freebuff adapter and human-in-loop guard (M) — DONE

- **Owns:** `src/providers/freebuff.rs` (new; replaces WB1 stub),
  `src/autonomy.rs`
- **Reads:** `src/providers/mod.rs`, `src/account_limits.rs`, `src/brain.rs`,
  `src/autopilot.rs`, `src/queue.rs`, `src/control.rs`, `src/msg_cli.rs`
- **Deliverable:** Official Freebuff CLI `LaunchDecision` with one CLI slot
  (and read-only Desktop monitor); pure helpers
  `freebuff_automation_allowed(slot, settings)` and
  `freebuff_remote_allowed(slot, settings)` that return false for Freebuff free
  slots (human-started only). Apply the guard in `autonomy.rs` so Freebuff
  slots are excluded from away/night/auto-dispatch and build auto-dispatch.
  Document in the card report the exact call sites in queue auto-send, brain
  selection, Fleet/remote control, and msg_cli that WB7 must guard. Terms
  caveat: a third-party PTY host may itself be considered a wrapper; keep
  BuffDeck a passive terminal for human-started sessions, never submit
  automatically, and state this limit honestly. Never proxy or call Freebuff
  APIs.
- **Acceptance:** `cargo test providers::freebuff && cargo test autonomy:: &&
  cargo check`; tests prove Freebuff slots are denied automation and helpers
  cause no login changes.
- **Do not touch:** other provider files, `config.rs`, `account_limits.rs`,
  `app.rs`, views, `queue.rs`, `control.rs`, `msg_cli.rs`.

### WB6.7 — Hermes ACP trial for non-Freebuff providers (M) — DONE (helper only; live spike pending)

- **Owns:** `docs/spikes/hermes-acp.md` (new), `src/providers/hermes_acp.rs`
  (new, disabled-by-default helper; not a new slot/provider)
- **Reads:** `src/providers/mod.rs`, `src/providers/opencode.rs`,
  `src/providers/kilo.rs`, `docs/PROVIDER-RESEARCH.md`
- **Deliverable:** Trial Hermes Agent only for non-Freebuff providers that
  support ACP (OpenCode/Kilo). First verify in a temp HOME whether Nous
  Hermes Agent can be installed and actually drive `opencode acp` / `kilo acp`
  as an ACP client. Research shows Hermes has an ACP server and a
  Copilot-specific ACP client; multi-agent ACP orchestration is still an open
  proposal. If Hermes cannot drive them, record the blocker and stop
  (recommend a direct ACP client card as fallback). If workable, implement a
  pure eligibility helper + disabled-by-default launch-plan helper for
  OpenCode/Kilo only; never route Freebuff, Local/BYOK without ACP, or any
  provider that lacks ACP. No auto-login, no credential read, no automatic
  sends in the trial, no new dependencies in this card (spike may use a temp
  venv outside the project).
- **Acceptance:** `docs/spikes/hermes-acp.md` records commands, results, URLs,
  date, and whether Hermes can drive ACP; `cargo test providers::hermes_acp &&
  cargo check`; eligibility tests reject Freebuff and non-ACP providers, accept
  OpenCode/Kilo, and confirm default-off.
- **Do not touch:** other provider files, `pty_session.rs`, `login.rs`,
  `config.rs`, `app.rs`, views, `Cargo.toml`/lockfile.

### WB7 — Slots across app, CLI, control, brain, fleet (L) — DONE (provider worker queue added in WB9)

- **Owns:** `src/app.rs`, `src/control.rs`, `src/msg_cli.rs`, `src/brain.rs`,
  `src/mail.rs`, `src/stats.rs`, `src/checks.rs`, `src/views_history.rs`,
  `src/views_deck.rs`, `src/views_overview.rs`, `src/views_stats.rs`,
  `src/views_fleet.rs`, `src/theme.rs`, `src/onboarding.rs`
- **Reads:** `src/providers/mod.rs`, `src/config.rs`, `src/account_limits.rs`,
  `src/workbench.rs`, `src/views_workbench.rs`, `src/views_accounts.rs`,
  `src/views_settings.rs`
- **Deliverable:** Remove remaining 4-slot assumptions across the app:
  expand `MAX_CHAT_TABS`/`tab_account`/chat tab ids for 8 slots and migrate
  `PROFILE_INPUT_IDS`, `enabled_accounts`, `locked_account`, `brain_account`,
  and `DESKTOP_SLOT` checks to provider-aware helpers (fix `slot >=
  MAX_PROFILES` desktop checks in stats/theme/views). Update target
  parsing/labels, brain/brain-account pick, message routing, stats, checks,
  history theme mapping, onboarding, and CLI help to the 8-slot model.
  Preserve legacy `a1..a4` chat/history compatibility via explicit mapping;
  provider-aware capability checks (Off/Reserved/ReadOnlyDesktop cannot receive
  CLI targets; paywalled/future slots refused with a clear message); default
  heavy-role selection in dispatch. Wire the WB6.6 Freebuff guard into every
  automatic path: queue auto-send, brain/away/night selection, Fleet/remote
  control, and msg_cli — Freebuff slots accept only human-started prompts;
  manual prompts work. Enforce one slot per non-Freebuff provider and the
  Freebuff 1 CLI + 1 Desktop cap via the account helpers.
- **Acceptance:** `cargo test && cargo check` pass; `cargo build &&
  ./target/debug/buffdeck msg help` shows the new slot list and compatibility
  note; migration fixture keeps old chats/history accessible; tests cover the
  Freebuff guard at queue, brain, control, and msg_cli call sites;
  `git diff --name-only` matches only owned files (plus integrator seams).
- **Do not touch:** `src/views_workbench.rs`, `src/views_accounts.rs`,
  `src/views_settings.rs`, `src/providers/*.rs`, `src/config.rs`,
  `src/account_limits.rs`, `src/pty_session.rs`, `src/login.rs` (report
  contract gaps to integrator).

### WB8 — e2e, docs, and migration proof (M) — DONE for WB8a (legacy migration + `all` run); WB8b live spikes open

- **WB8a result (2026-12-19):** `scripts/e2e.sh` legacy fixtures now seed one
  signed-in CLI account, use `BUFFDECK_DEV_START=none` where no tab must start,
  wait for the debounced `ui_state.json` (`wait_ui_screen`), and use the new
  1280×720 rail coordinates (WORK/DECK/CODE/FLEET/AGENTS/HISTORY/CONFIG + MORE;
  MORE opens at y=490, STATS at y=499, MESSAGES 548, PROMPTS 597, VISUAL 647),
  the brain dialog CLOSE (913,566), DECK USE THIS SLOT (721,423) and desktop
  history checks seeded through `ui_state.json`. Autonomy/autopilot/build tests
  now assert the real 1-account behavior (brain holds the only CLI account, so
  Freebuff auto-dispatch claims nothing; manual task claims use a1). `coord`
  owner race fixed in `src/control.rs` (`local_actor_label` falls back to the
  saved machine name until routes sync). Evidence: `./scripts/e2e.sh all` =
  `e2e: all 30 suites passed in 317.6s` in WSL Ubuntu 24.04; screenshots
  `more-open.png`, `bell.png`, `brain-open.png`, `history-click.png` inspected.
- **WB8b partial (2026-12-24):** spike notes for OpenCode and Kilo added at
  [spikes/opencode.md](spikes/opencode.md) and [spikes/kilo.md](spikes/kilo.md)
  with checked date, URLs, temp-home local checks and limits. Live sign-in,
  quota and terms checks were NOT RUN and still need Nick (on the ASUS the
  OpenCode pnpm shim fails its postinstall and Kilo is not installed). Harness
  report: [spikes/2026-12-19-provider-spikes.md](spikes/2026-12-19-provider-spikes.md).
  Still open: live CLI spikes for Antigravity, Junie Lite and Hermes ACP, and a
  live check of the hosted endpoints (ignored `studio::tests::live_review`, temp
  home).
- **Also not verified:** `cargo clippy --all-targets -- -D warnings` (component
  missing in the WSL toolchain); look of every refreshed screenshot by hand
  beyond the ones listed.

- **Owns:** `scripts/e2e.sh`, `README.md`, `CHANGELOG.md`,
  `docs/ACCOUNT-GUARDRAILS.md`, `docs/USING-PROVIDERS.md` (new)
- **Reads:** all source, `docs/PROVIDER-RESEARCH.md`,
  `docs/WORKBENCH-ROADMAP.md`, `docs/CONNECT-CHATGPT.md`, `TASKS.md`
- **Deliverable:** New `providers` and `workbench` e2e suites using temp homes
  and fake provider binaries: 8-slot Accounts render; Freebuff 1 CLI + 1
  Desktop hard caps; fair-use checkbox required before Freebuff login; second
  Desktop sign-in produces CAP EXCEEDED; one-slot-per-provider cap; reserved
  slot 8 disabled; no ChatGPT slot exists; Freebuff automatic sends blocked;
  Hermes trial off by default and non-Freebuff-only; sidebar project groups,
  Working/Settled collapse, Chat/Code toggle; legacy migration fixture;
  1280×720 and 420×800 screenshots. Update README, CHANGELOG,
  ACCOUNT-GUARDRAILS, a plain-language provider guide (including excluded
  providers, Freebuff PTY-host terms caveat, and the future ChatGPT plan link),
  and test/suite counts. Do not change TASKS.md or board statuses (integrator
  owns those); report evidence to integrator.
- **Acceptance:** `cargo fmt --check`, `cargo clippy --all-targets -- -D
  warnings`, `cargo test`, `cargo build --release`, `./scripts/e2e.sh all`
  (includes the new suites) pass, and README/docs claims match the tree.
- **Do not touch:** `src/**`, `TASKS.md`, `docs/WORKBENCH-ROADMAP.md`.

## Implementation notes and evidence (2026-12-18, commit e07a3a2)

- **Delivered in code:** `src/providers/` registry + 7 adapters + disabled
  Hermes helper; `src/agent_mesh.rs` and `buffdeck-msg mesh` CLI; `src/drafts.rs`
  durable drafts; `src/workbench.rs` grouping/rows/roles; `src/views_workbench.rs`
  default WORKBENCH screen with provider PTY and `wbprompt`; `src/views_accounts.rs`
  Providers & Fair Use card; hard 1 CLI + 1 Desktop caps on every plan; 6 h night;
  double-ack Freebuff automation guards; app-level draft autosave/restore and
  slot editing. `cargo check` clean (no warnings); `cargo test --quiet` 460
  passed, 3 ignored (main) + 10 passed (helper).
- **Latest user additions folded in:** seamless mostly-hidden agent
  communication via zero-token mesh; 6 h night ceiling; 1 CLI + 1 Desktop
  simultaneous warning and non-default workflow; Desktop off by default; 2
  Desktop never; durable prompt drafts; repo roadmap/context update ritual and
  Astra 6.3 handoff docs.
- **Audit follow-up (2026-12-18):** added the Freebuff gate to plain-login
  tabs; Freebuff CLI OFF now blocks Deck/WORKBENCH/login; `LOG OUT ALL` resets
  one enabled account; provider PTYs stop in `shutdown()` and have a STOP
  button; draft saves are coalesced (250 ms) and flushed on tick/shutdown, and
  `.bak` is never overwritten by a corrupt main; non-Freebuff slots default
  OFF; stale paid-uplift messages removed; README/docs corrected so sidebar,
  mesh locality, and unattended-provider limits match the code.
- **Not verified yet:** live GUI look of WORKBENCH/Accounts card; real CLI
  spikes for OpenCode/Kilo/Antigravity/Junie/Hermes; legacy `scripts/e2e.sh`
  suites (they still assume 4 CLI accounts and 10 h night) were not migrated or
  run; screenshots not captured. These remain in WB8.
- **WB9 next:** provider-worker automation (role-based dispatch/queue/away for
  non-Freebuff PTYs, gating only Freebuff targets) and the remaining sidebar
  detail UI (Working/Settled groups, collapse, hover, Map/Search). Hover cards
  and LAN mesh/worker dispatch are DONE since PD4-W1/W4; PD5 adds remote
  `worker status --pc`/`worker cancel --pc` and the offline mesh outbox
  (`mesh-outbox.json` flushed by the next running app); narrow 420x800 project
  hover landed in PD5-W2 (narrow session rows still untested).

## Backlog

### WB9 — Provider workers + sidebar detail UI (L) — DONE (core; follow-ups noted below)

- **Deliverable:** make provider slots first-class workers: central session
  lifecycle for provider PTYs; route role-based dispatch, prompt queue, away,
  and remote work to enabled non-Freebuff providers while Freebuff automation
  remains gated by the double ack and never receives auto-injected prompts;
  add Working/Settled grouping, collapse, hover details, and Map/Search to the
  WORKBENCH sidebar; optional LAN mesh sync.
- **Acceptance:** tests prove non-Freebuff targets receive queued/dispatched
  work with acks off while Freebuff targets stay blocked; sidebar tests cover
  Working/Settled counts, collapse, hover fields; no credential reads; full
  tests + visual check.

- **WB9 core + WB8 proof (2026-12-19):**
  - **Provider workers:** `src/worker_queue.rs` durable `worker_jobs.json`
    (0600, lock, max 32 pending, 8 KB one-line text, 40 finished kept);
    `buffdeck-msg worker send <alias|heavy|support> <text>|status|cancel <id>|clear`
    works with the app closed. App tick `deliver_worker_jobs` resolves the
    target, auto-launches an enabled non-Freebuff PTY via shared
    `wb_spawn_provider_pty`, waits 1.5 s, delivers, and paces each slot 1.8 s.
    Freebuff/Desktop/Reserved/all are refused; role targets use
    `target_for_role(..., false)`; Freebuff acks are not needed and no Freebuff
    process is ever launched or typed into. Disabled/missing providers become
    job errors. WORKBENCH PROVIDERS header shows pending count.
  - **Sidebar:** `WbGroup` has Working/Settled lists, `total`, `matches`;
    provider sessions grouped by cwd; sidebar renders collapse chevrons,
    Working/Settled sections with counts and 5-row caps, selected-project path
    + W/S counts, `wbsearch` input (INPUT_IDS is 61), NEW/CHAT/MAP buttons.
    Narrow (<980 px) replaces sidebar with compact PROJECTS strip (search, MAP,
    clickable chips), wraps provider strip; terminal header wraps and composer
    hides the draft badge at 420 px. Sidebar cap is 24 with live/provider
    folders before root folders.
  - **Fixes:** ProviderId serde aliases; partial `provider_slots` JSON entries
    normalize to the provider's own label/role/model; CONFIG account wording
    states the hard cap on every plan; legacy 4-account/10-hour migration test.
  - **Audit hardening (after single audit pass):** worker text now strips
    terminal control bytes and redacts common secrets before storage/status;
    lock files carry the owner pid and dead/old locks are reclaimed; corrupt
    `worker_jobs.json` is quarantined; `begin_send` marks `sending` before
    typing and `finish` returns a `Result` so failed status writes cannot
    duplicate prompts; queue reads throttle to 250 ms when idle; narrow
    PROJECTS strip; tests now cover control/secret cleaning, stale lock,
    corrupt quarantine, and begin/finish idempotency.
  - **Evidence:** `cargo fmt --check`, `cargo check` (0 warnings),
    `cargo test --quiet` = 467 passed + 3 ignored (main) + 10 passed (helper),
    `cargo build`; `./scripts/e2e.sh providers` PASS (1280×720 workbench +
    config screenshots); `./scripts/e2e.sh workbench` PASS (1280×720 and
    420×800 non-blank screenshots); screenshots inspected (fixed narrow
    clipping). **Not done:** legacy e2e migration and `./scripts/e2e.sh all`;
    live provider CLI spikes; away/night/brain auto-dispatch on non-Freebuff
    workers; hover tooltip fields; LAN mesh/job sync (hover cards, LAN
    sync, remote worker admin, and the offline outbox were closed later by
    PD4-W1/W4 and PD5; narrow project hover landed in PD5-W2; live provider
    spikes remain open).
    Legacy suite `write_settings` still sets ack flags for old fixtures.

- **WB9 polish (RD-W4, 2026-12-19):**
  - `workbench.rs`: `ProjectDetails`, `parse_git_head`, `git_branch`,
    `compact_age`, and `project_details` read `<project>/.git/HEAD` (gitdir
    files are followed), show `detached <7>` or `no git`, an age of `now`,
    `5m`, `2h`, or `3d` from the folder mtime, and the computer from
    `settings.machine_name` or `this PC`. `wb_poll` computes the details on
    selection change and at most every 2 s into `WorkbenchUi.details`, and
    `views_workbench.rs` shows `branch · age · computer` under the selected
    project path from that cache (no file I/O on every repaint). Hover
    tooltips were not rendered at RD time; PD4-W4 later added real GPUI
    `on_hover` hover cards.
  - `agent_mesh.rs`: `unread_count(alias)` peeks at unread notes without
    moving the cursor (invalid, read-only, or missing bus → 0).
    `WorkbenchUi.mesh_unread` is refreshed at most every 2 s by `wb_poll` for
    the local `freebuff` alias; a small violet `MESH n` pill shows only when
    n > 0 in the sidebar FREEBUFF row and the Freebuff center header.
  - Evidence: `cargo test` workbench (6) and agent_mesh (6); the `workbench`
    e2e seeds `.git/HEAD` (`ref: refs/heads/wb-main`) and a mesh note, passes
    at 1280×720 and 420×800, and the refreshed screenshots show
    `wb-main · now · WB-PC` and `MESH 1`. The per-slot model preference editor
    already exists in CONFIG (`views_accounts.rs` `SLOT_INPUT_IDS`), so it was
    not duplicated.

### WB9-R — Away/night/remote worker routing (S) — DONE (2026-12-19)

- **Owns:** `src/worker_queue.rs`, `src/control.rs`, `src/brain.rs`,
  `src/autonomy.rs`, `src/night.rs`, `src/app.rs`, `src/msg_cli.rs`,
  `scripts/e2e.sh`.
- **Why:** the WB9 follow-up left away/night/brain auto-dispatch on Freebuff
  tabs only, which the hard 1 CLI + 1 Desktop cap blocks whenever the brain
  holds the only Freebuff account. Provider slots must receive unattended work
  while Freebuff automation stays double-ack gated.
- **Deliverable:** `worker_queue::pick_auto_worker` picks one idle enabled
  non-Freebuff Heavy/Support slot (skips Freebuff, Desktop, Reserved, Monitor,
  disabled, and busy aliases). `Control::handle_task_dispatch` routes
  `task dispatch` / `/ctl/task-dispatch` and auto-dispatch to a provider
  worker via the durable queue when Freebuff automation is off or has no idle
  signed-in account; explicit `--to <alias|heavy|support>` works and refuses a
  busy alias. `tick_auto_dispatch`, `brain_set_away`, `autonomy_enable`,
  `night_set`, and `tick_brain` allow provider-only away/night/autonomy with
  acks off, skip the Freebuff brain loop while automation is blocked, and
  keep provider-owned tasks leased while their PTY is alive.
- **Acceptance / evidence:** new unit tests
  `pick_auto_worker_skips_freebuff_disabled_monitor_and_busy_slots` and
  `task_dispatch_routes_to_enabled_provider_and_keeps_freebuff_acked`;
  `cargo fmt --check`, `cargo check`, `cargo test --quiet` = 521 + 5 ignored
  (main) + 10 helper; `providers` e2e PASS 12.6s (`brain_enabled: true`, acks
  off, `worker-away` to Kilo, `worker-night` to OpenCode, no Freebuff start or
  turns); `autonomy-mode` e2e PASS 6.3s; full `./scripts/e2e.sh all` =
  `all 30 suites passed in 344.3s`. **Not verified:** live provider CLIs, LAN queue sync, real
  provider `task done` round trip, and remote peer calls to
  `/ctl/task-dispatch` (PD4-W1 later added LAN mesh sync and remote worker
  dispatch; live provider checks remain unverified).

### WB10 — Hosted Studio workbench + build queue + phone + hosted web app (L) — DONE (2026-12-19; Studio is the ASK helper only and the Free-only guard is removed since WB11)

- **Owns:** `src/studio.rs`, `src/studio/builds.rs`, `src/views_studio.rs`,
  `src/phone.rs`, `src/views_workbench.rs`, `src/views_code.rs`, `src/theme.rs`,
  `src/pty_session.rs`, `src/msg_cli.rs`, `hosted/*`, `scripts/e2e.sh`
- **Deliverable:** the WORKBENCH Chat pane is a hosted, zero-price Studio with
  nine agents (Kilo AI Gateway free models + AI Horde Qwen), zero-price catalog
  check before each Kilo prompt, model-identity check on replies, peer review
  by a second model, local `studio.sqlite3` history, bounded build queue (max
  24 queued, 12,000 chars per task, files saved under `<home>/builds/`),
  `buffdeck-msg ask-free <agent> <text>`, the `buffdeck-msg phone` SSH forced
  command (only `status`, `send <provider> <prompt>`, `cancel <id>`), the
  `hosted/` browser workbench with Node tests, the Free-only PTY guard
  (`check_provider_binary`), CODE preview **Add to draft**, and the NEON palette
  refresh. Guardrails kept: no user keys, no credentials, no shell for hosted
  agents, no automatic tool calls; untrusted replies are data, never commands.
- **Acceptance / evidence:** `cargo fmt --check` clean; `cargo test --quiet` =
  473 passed, 5 ignored (main) + 10 passed (helper); `node --test
  hosted/providers.test.mjs` = 2 passed; `./scripts/e2e.sh all` = 30 suites
  pass (includes new `studio`, `phone`, `providers`, `workbench`); screenshots
  `docs/screenshots/studio-wide.png`, `studio-narrow.png`,
  `workbench-1280x720.png`, `workbench-420x800.png` captured. Not verified:
  live public inference in this pass (the ignored `live_review` test needs a
  temp `BUFFDECK_HOME` and network); the real endpoint prices/logging can
  change.
- **Risks:** third-party free endpoints rate-limit or change pricing (blocked by
  the zero-price check, but availability can break); prompts to hosted models
  may be logged by the provider (UI notice shown).

### WB11 — Freebuff center workflow + iPhone support (M) — DONE (2026-12-19)

- **Owns:** `src/views_workbench.rs`, `src/views_studio.rs`, `src/pty_session.rs`,
  `src/phone.rs`, `src/app.rs` (dev hook), `scripts/iphone-ssh-setup.sh`,
  `docs/IPHONE.md`, `hosted/*`, `scripts/e2e.sh`
- **Why:** the user asked to get iPhone support working and to make Freebuff
  the center workflow until another AI that can really use the computer is
  found (the hosted agents do not do the trick). Recorded as D20/D21.
- **Deliverable:** WORKBENCH Chat defaults to the Freebuff center panel
  (`wb_freebuff_panel`: state card with Open Freebuff CLI / Open CONFIG, open
  Freebuff tabs that jump to DECK, Ask hosted helper). Sidebar has a FREEBUFF
  launcher block and PROVIDERS rows with the pending-worker count. Hosted
  Studio opens only under ASK (`wb_ui.hosted_open`; roster click, `fb-ask`,
  narrow ASK HOSTED chip, or `BUFFDECK_DEV_WB_ASK=1`), is labeled
  "HELPER · NO COMPUTER USE", and has a Freebuff back button. The Free-only PTY
  guard (`check_provider_binary`) is removed so real Freebuff CLI and provider
  CLIs launch again. iPhone: `buffdeck-msg phone` accepts `help`;
  `scripts/iphone-ssh-setup.sh --print|--key|--uninstall` installs one
  restricted key line (`command="…buffdeck-msg phone",restrict`) and refuses
  malformed or existing unrestricted keys; `docs/IPHONE.md` covers sshd, WSL2,
  Shortcuts and limits; `hosted/` gets `manifest.webmanifest`, 180/192/512 PNG
  icons, safe-area CSS, and helper wording.
- **Acceptance / evidence:** `cargo fmt --check` clean; `cargo test --quiet` =
  473 passed, 5 ignored (main) + 10 passed (helper); `node --test
  hosted/providers.test.mjs` = 2 passed; `phone` and `studio` e2e suites pass.
  `studio` renders the Freebuff center and ASK helper at 1366×800 and 420×800,
  then clicks **Ask hosted helper** and **Freebuff** with a real pointer at
  1280×720 and requires the screenshot to change each time. `phone` covers
  `help`, the setup script (install, idempotent re-run, malformed-key refusal,
  unrestricted-duplicate refusal, uninstall) and runs the installed forced
  command. `./scripts/e2e.sh all` = `all 30 suites passed in 321.4s` (WSL
  Ubuntu 24.04, headless sway, 2026-12-19).
- **Not verified:** the iPhone Shortcuts connection and a real `sshd` login
  (no iPhone and no sshd in the WSL loop; the script and forced-command line
  are tested directly), live Freebuff/provider CLI launch on the user's real
  account, and publishing `hosted/` to the remote `gh-pages` branch (no push
  without user OK).

### WB12 — Computer-use handoffs + alternatives record (M) — DONE (2026-12-19)

- **Owns:** `src/handoff.rs`, `src/msg_cli.rs`, `src/phone.rs`, `src/app.rs`
  (dev hook), `src/views_workbench.rs`, `src/views_studio.rs`,
  `docs/COMPUTER-USE.md`, `docs/IPHONE.md`, `docs/USING-PROVIDERS.md`,
  `scripts/e2e.sh`
- **Why:** the user asked for one place to manage everything, and either one
  good computer-use alternative or delegation back to Freebuff (D22). No
  computer-use alternative is wired yet, so other agents delegate to Freebuff.
- **Deliverable:** `src/handoff.rs` durable queue (`<home>/handoffs.json`,
  0600, cross-process lock, max 32 open, 8,000 chars, line breaks kept,
  control bytes stripped, common secrets redacted, corrupt file quarantined).
  **Hand to Freebuff** button on every ASK reply (`handoff-{idx}`);
  `buffdeck-msg handoff send [--from NAME] <text>|status|list|done <id>|cancel
  <id>|clear`; phone `handoff <text>` (max 8,000 chars; never echoed; `status`
  adds `N handoffs for Freebuff`). Freebuff center adds the **HANDOFFS · FOR
  FREEBUFF** section (status pill, sender, one-line task preview, **Use in
  Freebuff** / **Done** / **Cancel**), header pills for handoffs and provider
  jobs, and a handoff count in the sidebar FREEBUFF block. **Use in Freebuff**
  opens VISUAL → CHAT for a live Freebuff tab (running the normal Freebuff gate
  when none is alive), adds the text to the chat composer, marks the handoff
  `loaded` with its tab, and leaves Enter to the human; tabs stay
  human-started. `BUFFDECK_DEV_HANDOFF=<id>` presses it at startup for e2e.
  `docs/COMPUTER-USE.md` records the workflow and the researched alternatives
  (Open Interpreter = best next candidate; UI-TARS Desktop, Agent S3, Browser
  Use, Cua, Midscene, and the paid Gemini/OpenAI/Claude computer-use APIs).
- **Acceptance / evidence:** `cargo fmt --check` clean; `cargo check` clean;
  `cargo test --quiet` = 479 passed + 5 ignored (main, 6 new handoff tests) and
  10 passed (helper); `phone` suite covers phone handoff, the privacy rule,
  the handoff CLI (`send --from`, `list`, `done`, `cancel`, `clear`) and the
  installed forced command; `studio` seeds a handoff for the center render,
  keeps the real-click Ask ↔ Freebuff round trip, and checks the handoff →
  `loaded tab 0` → chat draft → VISUAL CHAT screenshot flow at 1280×720;
  `./scripts/e2e.sh all` = `all 30 suites passed in 319.1s`. Screenshots:
  `docs/screenshots/freebuff-wide.png`, `freebuff-narrow.png` (with a handoff
  row) and `handoff-chat.png` (composer loaded in VISUAL → CHAT).
- **Not verified:** Open Interpreter or any other alternative was not
  installed or tested (it stays a documented candidate); a real iPhone
  `handoff` run was not made (no iPhone/sshd here).

### PD-W1 — Parallel provider-worker delivery (S) — DONE (2026-12-19)

- **Owns:** `src/worker_queue.rs`, `src/views_workbench.rs`.
- **Deliverable:** `worker_queue::plan_tick(jobs, resolve, slot_ready)` returns
  at most one pending job per provider slot per tick in queue order;
  `deliver_worker_jobs` auto-launches every stopped enabled non-Freebuff slot
  with a pending job in the same tick (once per slot) and delivers one job per
  ready slot in parallel, keeping the 1.5 s startup grace, 1.8 s per-slot
  pacing, `begin_send`-before-typing, and the Freebuff/Desktop/Reserved
  refusals.
- **Evidence:** new unit test `plan_tick_gives_one_job_per_ready_slot_in_queue_order`
  (two slots in one tick, same-slot hold, busy slot skipped, refused/unknown
  target skipped); `cargo test --quiet worker_queue::` = 7 passed;
  `./scripts/e2e.sh providers` PASS with Freebuff acks off; combined `all` run
  in TASKS.md. The `deliver_worker_jobs` loop is covered by compile + the
  `providers` e2e, not by a new multi-launch e2e assertion.

### WB-B1 — Future ChatGPT/Codex slot (blocked until user enables)

- **Status:** BACKLOG. Plan only now in
  [CONNECT-CHATGPT.md](CONNECT-CHATGPT.md). No slot, no login, no network, no
  credential read, no plan usage until the user explicitly asks later. When
  enabled: official Codex CLI login or SIWC with explicit plan scope, owner-only
  secret storage, disabled-by-default prompts, parked no-op sentinel tests, and
  a new slot-cap decision so the total stays ≤ 8.

### K wave — Windows port, native tools, workflow presets, video workflow, cost (L) — DONE (2026-12-20)

- **Owns:** two `/pd` waves of file-disjoint cards plus integration (see
  [KANBAN.md](KANBAN.md); TASKS.md K1–K12, K0).
- **Deliverable:** fully working Windows port (path prefix, test isolation,
  CODE shell, CLI discovery, ProjMap discovery/launch/focus, notifications,
  taskkill, worker liveness, external CLI detection, npm installer, doctor,
  helper `.cmd`, fonts, smoke script); native tool loop + computer bridge
  (`src/toolcall.rs`, `src/computer.rs`, `hosted/tool_agent.mjs`,
  `buffdeck-msg tool|computer`); workflow presets (`WorkflowPreset`,
  `ProviderCaps`, `role_order`, `target_for_role_for`,
  `freebuff_account_warning_for`, CONFIG → PROVIDERS → WORKFLOW selector,
  preset-aware worker routing, `buffdeck-msg workflow`); Flowkit video gaps
  (`arch` step / `flow-arch`, `improve-architecture` skill,
  `ARCH-REVIEW.md`, `PR.md`, automated checks first in review, context
  hygiene, effort policy, video map); Studio Node lookup + history trim +
  2048/3072 token caps; hosted `trimMessages`/`tokenCap`; `docs/COST.md`;
  Windows handoff lock race fix; `open_projmap` Windows focus hardening
  (exact `ProjMap` title first, console/untitled/tool/tiny windows skipped,
  ~1 s wait for a starting window, PowerShell `AppActivate(<pid>)` fallback,
  Ok note when focus fails).
- **Evidence:** Windows 2026-12-20 — `cargo check --all-targets` exit 0 (2
  pre-existing `snapshots.rs` warnings); `cargo test --bin buffdeck` 661
  passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` exit 0;
  `scripts/smoke-windows.ps1` 9 passed, 0 failed; `projmap-win` tests 29
  passed (launch arg builders included); `python flowkit/test_flow.py` 31 OK; `node --test
  hosted/tool_agent.test.mjs` 7 pass; `node --test hosted/providers.test.mjs`
  6 pass; CLI smoke with temp home for `workflow`, `tool list`, `computer
  status`. WSL `./scripts/e2e.sh flow` PASS 8.4 s after W1; `./scripts/e2e.sh
  all` (31 suites) re-run after W2 is recorded in TASKS.md (K0).
- **Not verified:** Windows GUI not viewed by eye (WORKBENCH, CODE terminal
  tab, CONFIG workflow pills, ARCH button, fonts); real ProjMap launch/focus;
  real notification/taskkill/external CLI detection; real `npm install -g
  freebuff`; real ConPTY shell; night sleep-inhibit power effect; live model
  call or real computer input through the tool loop.
- **VISION-1 (2026-12-20) follow-up, DONE:** multimodal screenshot reading
  in the native tool loop. With `--allow-computer`, `computer_screenshot` saves
  a PNG and `src/toolcall.rs` attaches it as an `image_url` part
  (`screenshot_attachment`, PNG check, 2,000,000-byte limit, `fit_screenshot`
  downscale loop on Windows via `computer::shrink_png` / hidden PowerShell
  System.Drawing at scales 0.75, 0.5, 0.33, 0.25, 0.15, newest 2 images per
  request via `trim_old_images`; images go after all tool results of a step;
  `screenshot_extra_message` sends a short note when the file cannot be
  attached). `hosted/tool_agent.mjs` adds `supportsVision`,
  `pickFreeToolModel(catalog, needVision)`, `hasImageContent`, and
  `limitImages` (newest 2; `null`/bad caps fall back to 2): an empty `--model`
  with computer use prefers a zero-price vision+tool model (text tool fallback
  only before a screenshot exists), an image in the conversation requires a
  vision-capable free model, an explicit free model with no image input is
  refused once a screenshot is attached, and BYOK endpoints pass images
  through. `src/msg_cli.rs` `TOOL_HELP` and `tool run` usage state that
  `--allow-computer` sends screenshots to the model provider. Evidence:
  `toolcall::` 13 pass (+3, including a `node_transport` round trip through
  the embedded Node runner against a local fake server), `computer::` 11 pass
  on Windows (+2, including a synthetic 64x32 → 32x16 resize with real hidden
  PowerShell), `node --test hosted/tool_agent.test.mjs` 9 pass (+2), `node
  --check` pass, `cargo check` exit 0; full `cargo test --bin buffdeck` 667
  passed, 1 failed (pre-existing timing-flaky `report_history` cache test,
  passes alone), 7 ignored. Not verified: live vision model call, real
  screen capture; image support is decided from catalog metadata; no
  downscale step on Linux (oversized PNG not attached).
- **PW wave (2026-12-20) follow-up, DONE:** five file-disjoint cards plus
  integration. `src/notify.rs` tries a native Windows toast first (WinRT
  `Windows.UI.Notifications`, `ToastText02` XML with escaped title/body,
  PowerShell AppId, `BD_NOTIFY_DRY=1` prints `toast-ok`/`toast-fail:<reason>`
  without calling `Show`) and falls back to the hidden WinForms balloon tip;
  headless dry run on this PC: PowerShell 5.1 `toast-ok`, PowerShell 7
  `toast-fail:Unable to find type ...` (normal runs then use the balloon
  fallback).   `src/workbench.rs`/`src/views_workbench.rs` add the per-slot provider
  hover card (`provider_hover_key`, `provider_hover_card` with
  STATUS/ROLE/MODEL/CAPS lines, `wb_provider_row` shared by the wide
  `PROVIDERS` rows and the narrow `wb-narrow-prov-<idx>` chips,
  `wb_hover_provider`, `provider:<idx>` keys kept by the sidebar hover
  validation; the narrow card is bottom-anchored via `wb_hover_card_bottom`
  so it never covers the hovered chip) and the `workbench` e2e checks
  `wb-hover-prov` + `wb-hover-prov-clear` (pointer at 185,567, Kilo Code row)
  and `wb-hover-narrow-prov` + `wb-hover-narrow-prov-clear` (pointer at 266,290,
  narrow KILO CODE chip; `hover-prov-420x800.png` viewed).
  `src/toolcall.rs` is split into `src/toolcall/{mod,tools,tests}.rs` with the
  same public API (`ToolTransport` alias added). `scripts/smoke-windows.ps1`
  adds 4 checks (workflow set/status, `tool list` 9 tools, `tool help` privacy
  + `tool run` usage, `computer status`) for 13 passed, 0 failed on PowerShell
  5.1 and 7. `.github/workflows/ci.yml` adds Node 22 plus
  `hosted/providers.test.mjs`, `hosted/tool_agent.test.mjs` and
  `flowkit/test_flow.py` steps to the `ci` and `windows` jobs. Integrator:
  `cargo fmt --check` clean, `cargo clippy --all-targets -- -D warnings` exit 0
  on Windows and in WSL (clippy component added to the WSL toolchain; it
  found one Linux-only `needless_return` in `computer.rs`), Linux `cargo check
  --all-targets` zero warnings (cfg_attr allows for Windows-only helpers),
  full Windows suite and WSL `./scripts/e2e.sh all` recorded in TASKS.md PW-0.
  Audit fixes: narrow provider chips + bottom-anchored card, `wb_provider_row`
  helper, `BD_NOTIFY_DRY` cleared for real notifications, hex-decode guard,
  hidden PowerShell dry-run test (`notify::` 6). Not verified: a real shown
  toast, a GitHub Actions run, a wide-sidebar provider hover screenshot (wide
  is log-checked only; narrow `hover-prov-420x800.png` was viewed).
- **SP3 wave (2026-12-21, after WIN-E2E-DRAW; user direction "/pd continue
  tasklist"):** five file-disjoint second-pass splits inside the SP2 module
  directories with the same public API, ids, labels, tests and comments (no
  behavior change): `src/views_a2a/` 7 -> 12 files (`render.rs` 914 -> 133
  lines: `header.rs`, `compose.rs`, `list.rs`, `detail.rs`, `thread_rows.rs`),
  `src/views_chat/` 7 -> 11 files (`render.rs` 949 -> 145 lines: `top_bar.rs`,
  `timeline.rs`, `composer.rs`, `empty.rs`), `src/snapshots/` 9 -> 13 files
  (`limits.rs`, `manifest.rs`, `diff.rs`, `restore.rs`), `src/config/` 10 -> 12
  files (`layout.rs`, `sanitize.rs`), `src/views_prompts/` 8 -> 12 files
  (`tab_rows.rs`, `list_rows.rs`, `batch_rows.rs`, `recovery_actions.rs`).
  0 out-of-bounds writes; public items, `#[test]`, `#[cfg]` and `unsafe`
  counts identical; string-literal and `.id(...)` multisets identical. Combined
  tree: fmt/check/clippy clean on Windows and WSL, `cargo test --bin buffdeck`
  676 passed, 0 failed, 7 ignored, Windows e2e `scripts/e2e-windows.ps1`
  15/0/0 on the fresh debug binary; WSL `./scripts/e2e.sh all` not re-run (last
  clean run on the SP2 tree, 31/31 in 403.9 s). Evidence in TASKS.md SP3-0.
- **WIN-E2E-DRAW (2026-12-21, after the SP2 wave):** `scripts/e2e-windows.ps1`
  captures the real BuffDeck and ProjMap windows with `PrintWindow`
  (`PW_RENDERFULLCONTENT` into a top-down 32-bit DIB; pure GDI, works on
  PowerShell 5.1 and 7) and adds two checks: `window-draw` and `projmap-draw`.
  Each capture must be the size of the window rect (>= 600x400 BuffDeck, >=
  1000x600 ProjMap) and the client area must not be blank (>= 64 colors, >=
  16 quantized colors, >= 5% pixels that differ from the dominant color);
  captures are saved as BMP under the temp root with `-KeepTemp`. PowerShell
  5.1 and 7: 15 passed, 0 failed, 0 skipped, exit 0. Evidence in TASKS.md
  WIN-E2E-DRAW.
- **SP5 wave (2026-12-21, after the E2E-CLICK fix):** the seven next
  backlog files split into deep modules with the same public API, tests and
  comments: `src/control/messages.rs` (6 files), `src/control/http.rs` (9),
  `src/app/mod.rs` (8), `src/providers/mod.rs` (8; 13 tests), `src/views_messages/`
  (5), `src/computer/` (8; 11 tests) and `src/views_terminal.rs` +
  `src/views_terminal/` (6; 3 tests). Integrator fixes: `QueueRowState`/
  `QueueEditorSnapshot` fields `pub(super)` in `src/app/view.rs`;
  `#[allow(unused_imports)]` on `pub use windows::*` in `src/computer/mod.rs`.
  e2e: the `desktop` bell check compares a crop of the top-right region
  `860,92 400x160` (new `png_size`/`shot_region_once`/`take_region`/
  `click_region_open_round`/`click_region_close_round`, replacing
  `click_shot_back_round`) so a toast or card update cannot confuse the toggle;
  slow-start hardening in `threads` (ask/followup timeouts 30 s), `restart`
  (retry only the `unknown target 'a1'` answer), `link` (8 s outbox clear
  poll), `clicks` HISTORY (drawn first frame) and `click_screen_round` (5 s).
  WSL `./scripts/e2e.sh all`: all 31 suites passed in 390.4 s. Evidence in
  TASKS.md SP5-0. SP5 polish (audit of `53260fd`): the two `→` mojibake
  characters restored, `shot_region_once` now takes a real crop (`grim -g`
  without `-o`; `bell-panel` `33926 -> 17885 -> 33926` bytes), the `windows`
  glob allow is `cfg_attr(not(windows))`, doc claims/paths fixed; clean WSL
  `./scripts/e2e.sh all` 31/31 in 427.7 s (TASKS.md SP5-P).
- **SP6 wave (2026-12-21, /pd: polish then next backlog):** eight more
  file-disjoint deep-module splits with the same public API, tests and
  comments: `src/control/mod.rs` (6 files: root + `types`, `state`,
  `delivery`, `helper`, `runtime`), `src/control/tasks.rs` (6 files),
  `src/app/render.rs` (5 files: `mod`, `bell`, `palette`, `topbar`, `rail`),
  `src/views_code/render.rs` (3 files: `mod`, `files`, `changes`),
  `src/app/queues.rs` (4 files: `mod`, `inject`, `commands`, `edit`),
  `src/workbench.rs` (5 files; 10 tests), `src/views_fleet/render.rs`
  (4 files: `mod`, `offline`, `desktop`, `machine`) and
  `src/msg_cli/dispatch.rs` (4 files: `mod`, `messaging`, `setup`, `brain`).
  A runner restart cancelled the `msg_cli.dispatch` card after it wrote its
  files; the integrator fixed the `&env` borrows in the match arms. Counts
  equal baseline in all 8 groups, literals equal; `cargo test --bin buffdeck`
  676/0/7; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`:
  all 31 suites passed in 406.0 s; evidence in TASKS.md SP6-0.
- **SP8 wave (2026-12-21, /pd continue with the next wave):** eight more
  file-disjoint deep-module splits with the same public API, tests and
  comments: `src/msg_cli/autonomy.rs` (5 files: `mod`, `limits`, `goal`, `run`,
  `night`), `src/scan.rs` (5 files; 5 tests), `src/night.rs` (6 files; 9 tests),
  `src/app/sessions.rs` (6 files: `mod`, `spawn`, `login`, `close`, `restore`,
  `keys`), `src/views_autonomy.rs` (4 files: `mod`, `board`, `inputs`, `render`),
  `src/views_deck/panels_live.rs` (4 files: `mod`, `now`, `agents`, `pulse`),
  `src/desktop_pane/win.rs` (5 files: `mod`, `model`, `winapi`, `actions`,
  `tests`; 5 tests) and `src/views_overview/cards.rs` (4 files: `mod`,
  `window`, `account`, `recent`). Counts equal baseline in all 8 groups,
  literals equal except the moved `include_str!` path in `night/report.rs`;
  `cargo test --bin buffdeck` 676/0/7; Windows smoke 13/0/0;
  Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 415.0 s;
  evidence in TASKS.md SP8-0.
- **SP7 wave (2026-12-21, /pd continue):** eight more file-disjoint
  deep-module splits with the same public API, tests and comments:
  `src/autonomy/runtime.rs` (7 files), `src/peers.rs` (5 files; 13 tests),
  `src/app/tick.rs` (7 files; `tick` calls phase helpers in the old order),
  `src/account_limits.rs` (5 files; 14 tests), `src/views_deck/terminal.rs`
  (6 files), `src/views_deck/panels_message.rs` (7 files; six block helpers in
  the old order), `src/control/remote.rs` (6 files) and `src/desktop.rs`
  (6 files; 5 tests). Counts equal baseline in all 8 groups, every string
  literal equal, `.id(`/`.on_click(` equal; `cargo test --bin buffdeck`
  676/0/7; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`:
  all 31 suites passed in 397.3 s; evidence in TASKS.md SP7-0.
- **E2E-CLICK (2026-12-21, after the SP4 wave):** `scripts/e2e.sh` click and
  capture fix so long `all` runs do not lose clicks or capture blank frames in
  `ui`, `clicks`, `desktop`, `narrow` and `code`. `vptr serve` keeps one
  persistent virtual pointer per sway and size (started lazily by
  `ensure_vptr`, commands `click X Y` and `move X Y`, stopped by `start_sway`
  and `stop_all_procs`), so the app keeps one `wl_pointer` and button events
  no longer race the per-click pointer creation; the one-shot `vptr X Y [move]`
  form stays. `take_shot` retries a small PNG up to about 15 s (60 x 0.25 s)
  to at least `min_bytes` (default 10000; `studio` 12000) instead of 6 x 0.25 s
  at 4000. `png_delta`, `click_screen_round`, `click_shot_round` and
  `click_shot_back_round` add state or screenshot-confirmed click retries to
  the raw clicks of `ui` (AUTO-IMPORT), `desktop` (bell open/close with a
  4000-byte delta check so the NOTIFICATIONS panel cannot stay over HISTORY,
  HISTORY, DECK, feed row), `clicks` (brain CLOSE, FLEET, first HOLD without
  the SKIP fallback, DECK, FIND HISTORY, MORE and NIGHT MODE polls), `code`
  (CHANGES/RUN/WORKTREES/MCP tabs, MCP ADD/CONFIRM/REMOVE/CONFIRM, TERMINAL
  tab), `build` (TASKS details) and `studio` (Ask hosted helper/Freebuff).
  WSL: `desktop` PASS 27.3 s and 24.2 s, `code` 27.1 s, `clicks` 34.1 s, `ui`
  57.4 s, `narrow` 20.7 s; full `./scripts/e2e.sh all`: all 31 suites passed in
  399.7 s. Evidence in TASKS.md E2E-CLICK.
- **E2E-RETRY (2026-12-21, after the SP2 wave):** `scripts/e2e.sh` has one
  `retry_until <tries> <delay_secs> <cmd> [args...]` helper (exit 0 wins, exit 1
  retries after the delay, any other exit code stops at once, try number in
  `RETRY_TRY`) for the retry and poll loops of `ui`, `clicks`, `code` and
  `workbench` and their shared helpers (`take_shot`, `hover_until`, the eight
  `wait_*` helpers), with the same clicks, delays, try counts, state checks
  and failure messages. WSL: `clicks` PASS 35.7 s, `workbench` PASS 18.8 s,
  `code` PASS 28.4 s, `ui` PASS 54.6 s. Evidence in TASKS.md E2E-RETRY.
- **SP2 wave (2026-12-21, after the SP wave; user direction "/pd continue
  tasklist"):** six file-disjoint deep-module splits with the same public API,
  test names and comments: `src/views_a2a/` (7 files), `src/views_chat/`
  (7 files, 1 test), `src/snapshots/` (9 files, 10 tests), `src/config/`
  (10 files, 15 tests), `src/views_prompts/` (8 files), `src/autopilot/`
  (8 files, 10 tests). A runner restart cancelled the `snapshots` and
  `views_prompts` cards after they wrote their files; the integrator finished
  them (missing `pal()` bindings, `Stateful<Div>` right-pane helpers, two
  clippy fixes in `views_prompts/list.rs`). 0 out-of-bounds writes; test,
  `#[cfg]` and `unsafe` counts kept; 0 code tokens or comments lost after the
  audit restored one section separator in `views_prompts/detail.rs` (two
  `as_deref()` calls removed by clippy in `views_prompts/list.rs`).
  Combined tree: fmt/check/clippy clean on Windows and WSL, `cargo test --bin
  buffdeck` 676 passed, 0 failed, 7 ignored, `cargo build` exit 0, Windows e2e
  `scripts/e2e-windows.ps1` 13/0/0; WSL `./scripts/e2e.sh all`: all 31 suites
  passed in 403.9 s. Evidence in TASKS.md SP2-0.
- **SP wave (2026-12-21, after the BR wave; user direction "/pd continue
  tasklist"):** six file-disjoint deep-module splits with the same public API,
  test names and comments: `src/build/` (7 files, 12 tests), `src/code/`
  (10 files, 17 tests), `src/project/` (6 files, 19 tests), `src/preview/`
  (9 files, 10 tests), `src/a2a/` (10 files, 8 tests), `src/pty_session/`
  (9 files; tests `portable_tests`, `win_probe`, `tests`). One flat wave in one
  working tree, no out-of-bounds writes; public item sets, `#[cfg]` counts,
  `#[test]` counts and comment lines kept (0 lost); internal helpers shared by
  submodules are `pub(super)`. Combined tree: fmt/check/clippy clean on Windows
  and WSL, `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored,
  `cargo build` exit 0, Windows e2e `scripts/e2e-windows.ps1` 13/0/0, WSL
  `./scripts/e2e.sh all`: all 31 suites passed in 402.0 s. Evidence in
  TASKS.md SP-0.
- **BR wave (2026-12-20, after the AR wave):** deep-module splits of five
  more large modules with the same public API and test names: `src/brain/`
  (8 files, 17 tests), `src/views_history/` (7 files, 9 tests),
  `src/views_overview/` (4 files), `src/views_fleet/` (6 files), `src/history/`
  (8 files, 11 tests). All comment lines kept (0 missing). e2e polish: `clicks`
  NIGHT MODE/USE THIS SLOT/HOLD retries, `autopilot` night schedule poll, third
  `scale` attempt, `workbench` hover retries. Evidence in TASKS.md BR-0; WSL
  `./scripts/e2e.sh all`: all 31 suites passed in 400.1 s.
- **AR wave (2026-12-20, after the RF wave):** deep-module splits of five
  large modules with the same public API and test names: `src/control/` (13
  files), `src/app/` (18 files), `src/views_code/` (8 files),
  `src/views_workbench/` (8 files), `src/desktop_pane/` (6 files). Three cards
  (control, app, desktop_pane) were cancelled mid-run by a runner restart; the
  integrator finished them (visibility, unused imports, 179 split warnings to
  zero). Two flaky tests fixed: `reports_in_dir` cache key = sorted report file
  list with length + mtime; `TextCache` retries transient Windows read errors.
  Evidence in TASKS.md AR-0; clean WSL `./scripts/e2e.sh all` = all 31 suites
  passed in 429.9 s.
- **RF wave (2026-12-20, after the PW wave):** deep-module refactors of four
  large modules with the same public API and test counts: `src/msg_cli/` (17
  files: `mod.rs`, `dispatch.rs`, `common.rs`, `help.rs`, `autonomy.rs`,
  `bus.rs`, `queue.rs`, `task.rs`, `worker.rs`, `code.rs`, `build.rs`,
  `tool.rs`, `mesh.rs`, `mail.rs`, `workflow.rs`, `flow.rs`, `team.rs`),
  `src/views_deck/` (11 files: `mod.rs`, `banners.rs`, `topbar.rs`,
  `dialogs.rs`, `terminal.rs`, `launcher.rs`, `sidebar.rs`,
  `panels_queue.rs`, `panels_message.rs`, `panels_live.rs`, `actions.rs`),
  `src/views_settings/` (11 files: `mod.rs`, `engine.rs`, `cards.rs`,
  `fleet.rs`, `appearance.rs`, `about.rs`, `catalog.rs`, `templates.rs`,
  `budgets.rs`, `rules.rs`, `backup.rs`), `src/autonomy/` (10 files: `mod.rs`,
  `schedule.rs`, `limits.rs`, `runtime.rs`, `board.rs`, `remote.rs`,
  `view.rs`, `digest.rs`, `recovery.rs`, `tests.rs`). `scripts/e2e.sh`: `ui`
  PLAN/BUILD gate confirmed by refused/allowed `build create` probes (bounded
  click retries; non-blank/diff screenshots; 20 s wrapped-prompt wait),
  `clicks` MORE->STATS and LOG OUT clicks retry with state checks, `scale`
  gives every screen a fresh sway and retries a dead/blank capture. Polish
  pass: `clicks` MORE->STATS checks the rail capture each round (re-opens MORE
  only when closed), `code` OPEN IN BROWSER HTTP/HTTPS clicks retry; clean WSL
  `./scripts/e2e.sh all` = all 31 suites passed in 400.5 s. Evidence in
  TASKS.md RF-0.
- **Still open (backlog):** Open Interpreter slot;
  further architecture refactors (`src/control/messages.rs`,
  `src/control/http.rs`, `src/app/mod.rs`, `src/providers/mod.rs`,
  `src/views_messages.rs`, `src/computer.rs` and `src/views_terminal.rs`
  split in the SP5 wave on 2026-12-21; next candidates `src/control/mod.rs`,
  `src/control/tasks.rs`, `src/app/render.rs`, `src/views_code/render.rs`,
  `src/app/queues.rs`, `src/workbench.rs`, `src/views_fleet/render.rs` and
  `src/msg_cli/dispatch.rs` split in the SP6 wave on 2026-12-21;
  `src/autonomy/runtime.rs`, `src/peers.rs`, `src/app/tick.rs`,
  `src/account_limits.rs`, `src/views_deck/terminal.rs`,
  `src/views_deck/panels_message.rs`, `src/control/remote.rs` and
  `src/desktop.rs` split in the SP7 wave on 2026-12-21;
  `src/msg_cli/autonomy.rs`, `src/scan.rs`, `src/night.rs`,
  `src/app/sessions.rs`, `src/views_autonomy.rs`,
  `src/views_deck/panels_live.rs`, `src/desktop_pane/win.rs` and
  `src/views_overview/cards.rs` split in the SP8 wave on 2026-12-21; next
  candidates `src/worker_queue.rs`, `src/views_stats.rs`, `src/queue.rs`,
  `src/fleet.rs`, `src/control/builds.rs`, `src/toolcall/tools.rs`,
  `src/agent_mesh.rs`, `src/views_deck/dialogs.rs` wait for separate
  `flow-arch` tickets;
  `src/toolcall/`, `src/msg_cli/`, `src/views_deck/`, `src/views_settings/`,
  `src/autonomy/`, `src/control/`, `src/app/`, `src/views_code/`,
  `src/views_workbench/`, `src/desktop_pane/`, `src/brain/`,
  `src/views_history/`, `src/views_overview/`, `src/views_fleet/`,
  `src/history/`, `src/build/`, `src/code/`, `src/project/`, `src/preview/`,
  `src/a2a/`, `src/pty_session/`, `src/views_a2a/`, `src/views_chat/`,
  `src/snapshots/`, `src/config/`, `src/views_prompts/`, and
  `src/autopilot/` are split; `src/views_a2a/`, `src/views_chat/`,
  `src/snapshots/`, `src/config/` and `src/views_prompts/` split one level
  deeper in the SP3 wave); the `src/views_chat/` and `src/views_a2a/` render
  shells split one more level in the SP4 wave (2026-12-21; new `status.rs`
  and `select.rs`, and `ChatSendPlan`/`chat_send_plan` moved to `send.rs`
  with `pub use`). The Windows tray icon option
  shipped in the WIN-TRAY wave (2026-12-21). The visual Windows GUI check
  closed in the WIN-VISUAL wave (2026-12-21): WORKBENCH, CODE terminal, CONFIG
  WORKFLOW pills and ProjMap were viewed from `-ShotDir` captures
  (`docs/screenshots/windows-*.png`) and the clipped CONFIG fair-use text was
  fixed (`src/views_accounts.rs`).

- **Core spec + CORE wave (2026-12-21, user direction: start the in-app
  computer-use agent and record the core spec):** new root
  [CORE-SPEC.md](../CORE-SPEC.md) is the core direction (many free agents, one
  unified workflow: Freebuff ~60% before limits + freecode.sh for 100%
  uptime, BuffDeck free vision+tool models; urgent needs: project and change
  tracking, one reading place for Freebuff Desktop + Freebuff CLI +
  freecode.sh, multi-PC projects and workflows). CORE-1: **Use this PC**
  panel in WORKBENCH (`src/use_pc.rs`, `src/views_workbench/pc_agent.rs`,
  opt-in PC ACCESS / WRITE / SHELL, model picker + fallback over verified
  free vision+tool models, 24 steps / 10 min, STOP, `pctask` input,
  `INPUT_IDS` 76). CORE-2: account rule: same Freebuff account on Desktop +
  CLI shows no warning in every preset; different accounts show
  `ACCOUNT_MISMATCH_WARNING`; 2 Desktop still CAP EXCEEDED. Evidence in
  TASKS.md CORE-0; next cards CORE-3…CORE-10 wait for user answers recorded
  in CORE-SPEC.md §8.
- **CORE wave 2 (2026-12-21, user answers, "all three in one wave"):**
  CORE-SPEC.md v2 records the answers. CORE-3: freecode reader (`src/freecode.rs`,
  read-only SQLite `opencode.db` via existing `rusqlite`, `buffdeck-msg freecode
  status|projects|sessions [--json]`); CORE-4: project + change index
  (`src/project_index.rs`); CORE-5: WORKBENCH **ALL ENGINES** card
  (`src/views_workbench/all_engines.rs`, HOME PC pill, projects + timeline,
  cached every 8 s); CORE-6: signed `POST /workspace-index` + 30 s peer sync +
  0600 `workspace_peers.json` (`src/workspace_sync.rs`,
  `src/control/remote/workspace.rs`); CORE-8: live screenshot + free vision
  model test found the 2 MB pre-check that skipped `fit_screenshot`; fixed and
  tested. Freecode CLI + Desktop installed on Windows. Checks: fmt/check/
  clippy 0, 734 tests passed / 7 ignored, node 11/11. Next: CORE-7 uptime
  strip, CORE-9 freecode PTY automatic sends + handoff, show freecode account
  state in CONFIG, verify ALL ENGINES on screen and across two PCs.

- **Dual-OS agent workflow (2026-12-21):** a2a hub mailbox re-enabled for a
  complete Windows + Omarchy Linux build loop (agent `windows-buffy`;
  shared note `buffdeck-dual-os-2026-12-21`; tasks sent to `linux-buffy`
  and `windows-buffy-03`; stale Lan Mouse asks closed; AGENTS.md Agent
  mailbox section). Windows owns rebuild/restart, smoke/e2e, CORE-8 rerun,
  freecode CONFIG account state and integration to `origin/main`; Linux owns
  Omarchy e2e, real freecode data test, CORE-7 uptime strip, CORE-9 freecode
  PTY sends and the Linux half of live two-PC index sync.

## Risks and open questions

| Risk | Mitigation | Owner |
| --- | --- | --- |
| Freebuff terms violation (extra accounts, wrappers, automated sessions; a third-party PTY host may itself be viewed as a wrapper) | Hard 1 CLI + 1 Desktop; fair-use checkbox; no automatic sends; passive human-started PTY; state the caveat honestly | WB2, WB6.6, WB7 |
| Desktop sign-ins exceed cap outside the app | Read-only count; CAP EXCEEDED message; block launch/promote; user signs out in Desktop; never edit Desktop files | WB2, WB3, WB8 |
| Free tiers/terms change (Antigravity, Junie Lite, Kilo, OpenCode roster) | Spike first; record checked date/source in `docs/spikes/`; disable-able slot; roles not hard-coded | WB6.1–6.4 |
| Hermes ACP trial fails or adds risk | Disabled by default; non-Freebuff ACP providers only; temp HOME spike; stop or use direct ACP if Hermes cannot drive `opencode acp`/`kilo acp` | WB6.7 |
| Expanding 4 slots to 8 breaks history, targets, Fleet, brain | Contract first; legacy aliases; migration fixtures; held credentials kept | WB1, WB3, WB7, WB8 |
| Shared-file collisions (`app.rs`, `config.rs`, `control.rs`) | One owner per file; serial waves; integration pass between waves | integrator |
| UI overwhelm | Compact Accounts manager; advanced folded; only relevant states; 420×800 e2e | WB3, WB5, WB8 |
| Future ChatGPT plan accidentally consumes usage | No slot now; plan-only doc; explicit user enable + official login later | WB-B1 |

Open questions: none block WB1. Deferred: when to fill the reserved 8th slot;
when/whether to enable paid ChatGPT later; Hermes trial outcome from WB6.7.

## Links

- Core direction: [CORE-SPEC.md](../CORE-SPEC.md)
- Master board: [TASKS.md](../TASKS.md)
- Provider research and sources:
  [PROVIDER-RESEARCH.md](PROVIDER-RESEARCH.md)
- Future ChatGPT plan: [CONNECT-CHATGPT.md](CONNECT-CHATGPT.md)
- 1.0 roadmap: [ROADMAP-1.0.md](ROADMAP-1.0.md)
- Desktop parity board: [DESKTOP-PARITY.md](DESKTOP-PARITY.md)
- Autonomy board: [AUTONOMY-ROADMAP.md](AUTONOMY-ROADMAP.md)
- Archived old task list: [archive/TASKS-0.2.md](archive/TASKS-0.2.md)

- F1 VIS-TOKENS · ONE now maps the active theme to named colors in `src/views_one/style.rs`. Spacing uses 4, 8, 12, 16 and 24 px. Type runs from 10 to 20 px with 18 and 28 px line heights. The Unix palette stays the default. Normalizing the old fractional sizes makes headings and labels larger.

- F2 VIS-HEADER · ONE gives the wordmark, layout switch, machine, live status, command menu, night control, bell and clock a shared baseline. Hover over a shortened PC name for its full text. The wider rail marks keyboard focus in amber.

- F3 VIS-HOME · Projects lead HOME. Four slots share a row at 980 px and above, two at 600–979 px and one below 600 px. Hover for the directory. Search, folder opening, Start, Assistant, both worker panels and chat activity follow in reading order.

- F4 VIS-BOARD · Seven columns fit from 1024 px. The ticket list scrolls beneath its column heading. Each card shows title, stage, time since the file changed and ID. Select a ticket to see the project detail and note composer above the board.

- F5 VIS-TEAM · Crew and Freecode come first. Worker and queue totals separate failures from completions. Failed jobs show the available error after redaction. Free sources list their state and local reset time, or “Reset unknown” when no time is available.

- F6 VIS-POLISH · Tab and Shift+Tab move between ONE controls. Amber marks keyboard focus. Pressed and hover feedback is immediate, including with reduced motion. Night mode uses Midnight without changing the saved theme. Windows check with temporary data and window messages, 1280×720 to 1024×640, minimize, restore and back. TEAM retained the scrolled Roles and Models section. Daylight and Midnight HOME and TEAM captures checked. No live overnight jobs started.

- F7 VIS-DOCS · [ONE look guide and six release captures](LOOK.md) at 1360×900 with sample folders and workers. Windows release build passed with two existing tray warnings. Clippy passed with warnings denied. Full tests passed 1,114 with 7 ignored. Repository formatting still flags the original call at src/project/projmap.rs line 139. Group F left that protected file alone.
