# BuffDeck core spec: many free agents, one unified workflow

Status: **v1 (2026-12-21)**. This file is the **core direction** of BuffDeck.
Read it first, then [TASKS.md](TASKS.md),
[docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md) and
[docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md).

Author: BuffDeck agent. Based on the user's directions of 2026-12-21.

## 1. The goal

BuffDeck must keep AI coding work going all day without leaning on one free
service.

- Freebuff is the main free coding agent, but it can carry about **60%** of a
  full day before usage limits stop it (user report, 2026-12-21).
- **freecode.sh** (the freecode Desktop app, CLI and web workspace by Freecode
  Inc.) is a second free coding agent. The user runs its Desktop app now to
  build a game. Freebuff + freecode.sh should give close to **100% uptime**.
- BuffDeck's own free models (native tool loop + computer bridge) are the
  third engine: many free models, with vision and tools so they can use the
  computer, with fallback between them.
- All of them must feel like **one desk**: one project list, one "what
  changed" view, one activity timeline, one task board, one way to send work.

Freebuff stays the center workflow (D20) and stays human-started. This spec
does not remove that rule.

## 2. User directions (2026-12-21)

1. Start the in-app computer-use agent ("yes please start that").
2. Use the skills in <https://github.com/Bindles/skills>
   (`parallel-delivery`, `agent2agent`, `pd`).
3. freecode.sh is a second free agent. The user wrote "freebuff.sh" and
   "Freecode.sh"; the product is **freecode** at <https://freecode.sh>
   (a separate product from Freebuff, not affiliated).
4. **Account rule correction:** Freebuff Desktop + Freebuff CLI on the **same
   account** is fine and needs **no warning**. Using a **different account on
   each platform** is risky and must warn.
5. Urgent needs:
   - track projects and **what changed**;
   - read **Freebuff Desktop + Freebuff CLI + freecode.sh in one place**;
   - manage **other PCs**, their projects and workflows as **one unified
     workflow**.
6. Make this an additional spec that is pointed at as core (this file).

## 3. Core rules

- **R1 · Many free engines, one desk.** Freebuff Desktop, Freebuff CLI,
  freecode.sh (Desktop / CLI / web) and BuffDeck's own free tool-loop models
  are first-class engines. They feed one project list, one change view, one
  timeline and one board. No engine is a bolt-on screen.
- **R2 · 100% uptime by limit-aware work movement.** Show the state of each
  engine: ready, working, cooling, limit reached, or unknown. Move work to an
  engine that has headroom. Never invent a limit that the vendor does not
  publish: show "limit status unknown" when it is not readable.
  - Freebuff: about 60% of a day before limits (user report).
  - freecode.sh: a signed-in daily model window starts at the first request
    and lasts 24 h; Gemini Helium has a separate 7-day window; guests get 3
    prompts and a midnight UTC network reset (official docs, read 2026-12-21).
  - BuffDeck native models: verified zero-price models on the Kilo gateway,
    checked before every request.
- **R3 · Account rules.** One account per platform is normal.
  - Freebuff Desktop + Freebuff CLI on the **same account**: fine, no warning.
  - Freebuff Desktop + Freebuff CLI on **different accounts**:
    `ACCOUNT_MISMATCH_WARNING`.
  - Two Freebuff Desktop accounts: never allowed (`TWO_DESKTOP_WARNING`, launch
    blocked). Hard caps stay 1 CLI + 1 Desktop on every plan.
  - freecode.sh has its own account (separate company): use one freecode
    account across its web, Desktop and CLI. Never share credentials between
    products. BuffDeck never signs out or edits vendor sign-in files.
- **R4 · Human-started vendor apps.** Freebuff stays human-started: nothing
  types into it, handoffs only load the composer and the human presses Enter.
  freecode.sh starts as a **read-only monitor** plus handoff; no automatic
  sends until its terms are checked and a live test passes. Before sending
  sensitive code, check its session-licensing setting: freecode's terms let it
  license eligible coding sessions to AI-training partners, on by default in
  some locations once accepted (verify in its current terms and privacy page).
- **R5 · One project, many engines, many PCs.** A project is a folder on a PC.
  BuffDeck shows which engines work on it, on which PC, and what changed last.
  Every PC keeps its own accounts and files; shared views are caches of the
  home PC's truth and say "waiting for <PC>" when it is offline.
- **R6 · Read-only vendor data, least privilege.** Read vendor app state
  read-only. Never touch sign-in files, tokens or cookies. Redact secrets.
  BuffDeck's own state stays under the BuffDeck home folder (0600 files).
- **R7 · Opt-in computer use.** The in-app "Use this PC" agent is OFF by
  default. Each run needs the explicit **PC ACCESS** switch (write and shell
  are separate switches). Models come only from verified zero-price
  vision+tool models, with fallback. Caps: 24 steps (max 40), 10 minutes,
  newest 2 screenshots, 2 MB per image. STOP is always visible while running.
  Screenshots go to the model provider. This agent never drives Freebuff.
- **R8 · No shortcuts, tell the truth.** No wrappers, API proxies, headless
  automation or account rotation for providers that forbid them. No new crates
  without a reason. Tests use temp homes and fake data. A status may say
  "unknown" or "not tested"; it must not show a green result that was not seen.
- **R9 · How work is done.** Independent parts run as file-disjoint cards in
  flat waves with `parallel-delivery` (<https://github.com/Bindles/skills>);
  one integrator checks the combined tree. Cross-PC agent notes use the
  `agent2agent` mailbox (<https://github.com/Bindles/agent2agent>).

## 4. The urgent needs, turned into work

| ID | Need (user words) | First concrete result | State 2026-12-21 |
| --- | --- | --- | --- |
| N1 | Track projects and what changed | Project index: folder, PC, engines, git branch, dirty files, last commit, files touched by the last turn/session (read-only for vendor apps) | NOT STARTED |
| N2 | Read Freebuff Desktop + Freebuff CLI + freecode.sh in one place | One timeline screen with filters: project, PC, engine, status, time | PARTIAL: Freebuff CLI + Desktop read in History/VISUAL; freecode.sh missing |
| N3 | Manage other PCs, their projects and workflows as one workflow | Project index + timeline summaries + task board synced over signed LAN; `HOME <PC>` on every row | PARTIAL: task board + workers cross-PC (AM9); projects/timeline not yet |
| N4 | Many free models that can use the computer | "Use this PC" panel: free vision+tool roster with fallback, 24 steps / 10 min, STOP, opt-in | BUILT (panel + backend + tests); live run not done |
| N5 | Careful way to manage Freebuff + freecode.sh at once | Uptime strip: per-engine state (ready / cooling / limit / unknown) and one place to start the next task on an engine with headroom | NOT STARTED |

## 5. Engines (facts checked 2026-12-21)

| Engine | What it is | In BuffDeck today | Limits and notes |
| --- | --- | --- | --- |
| Freebuff CLI | Free, ad-funded coding agent in the terminal (`freebuff`) | PTY tabs, human-started; chats read in History/VISUAL; handoffs load the composer | 1 CLI account per PC; about 60% of a full day before limits (user report); never auto-typed |
| Freebuff Desktop | Freebuff's desktop app (Electron) | Read-only monitor: project/thread data read from its state, never written; Desktop slot off by default | 1 Desktop account; never launched or signed out by BuffDeck; same account as CLI is fine |
| freecode.sh (freecode) | Separate free coding agent by Freecode Inc.: web app, Desktop app (macOS Apple silicon, Windows x64, Linux x64), CLI `freecode` (`npm install -g freecode-sh`) | **Not integrated yet** | No API key or card; sponsor/ads-funded; daily 24 h window, separate 7-day Gemini Helium window, guests 3 prompts; local folder projects or cloud projects; Desktop has "Ask for approval" / "Full access"; terms license eligible sessions to AI-training partners (check before sensitive code) |
| BuffDeck native tool loop | `src/toolcall/` + `src/computer/` + `hosted/tool_agent.mjs` on verified zero-price Kilo models | CLI: `buffdeck-msg tool run --allow-computer ...` (6 steps). In-app: "Use this PC" panel (24 steps, 10 min, STOP, model picker + fallback) | Free vision+tool models found in the live catalog on 2026-12-21: `nvidia/nemotron-3.5-super-vl:free`, `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`; no live run yet |
| Studio / ASK | 9 free hosted text agents (Kilo + AI Horde) | ASK helper, text only | No tools, no screen, no computer use |
| Provider slots | OpenCode, Kilo Code, Antigravity CLI, Junie Lite, Local/BYOK | Interactive PTYs, worker queue | Not computer-use agents |

freecode.sh local data paths are not known yet: on this Windows PC there is
no freecode folder in `%APPDATA%`, `%LOCALAPPDATA%`, `%LOCALAPPDATA%\Programs`
or `~/.config`, and no `freecode` command on PATH. The user runs the app
somewhere else, or on another PC. Finding the data is card CORE-3.

## 6. Built today (2026-12-21)

- **Use this PC panel (N4 first slice).** WORKBENCH → Freebuff center header
  → **Use this PC** (`fb-use-pc`) opens an opt-in computer-use agent panel
  (`src/use_pc.rs`, `src/views_workbench/pc_agent.rs`).
  - Switches: `pc-access` (PC ACCESS, default OFF, required to start),
    `pc-write`, `pc-shell` (both default OFF).
  - Model: `pc-model` cycles AUTO and the verified free vision+tool models;
    `pc-models-refresh` reloads the list; AUTO falls back across up to 4
    candidates per step.
  - Task: `pctask` input (Enter or `pc-start` runs); `pc-stop` stops at the
    next check point; `pc-back` returns to the Freebuff center.
  - Caps: 24 steps (hard limit 40), 10 minutes, 8,000-char task, newest 2
    screenshots, 2 MB each. Log rows stream live; final answer and error show
    in the panel.
  - Tests: `use_pc::` 8, `toolcall::` 16, `node --test
    hosted/tool_agent.test.mjs` 11. Not verified: the panel on screen, a live
    vision model run, real mouse/keyboard input.
- **Account policy correction.** Same Freebuff account on Desktop + CLI shows
  no warning in any preset; different accounts show
  `ACCOUNT_MISMATCH_WARNING`; 2 Desktop accounts still show CAP EXCEEDED.
  `freebuff_identity_warning(cli_email, desktop_emails)` compares trimmed,
  case-insensitive emails. CONFIG shows the warning and a neutral same-account
  note. Tests: `providers::` 13, `account_limits::` 14, `workbench::` 13.
- **This core spec** and its pointers (AGENTS.md, README, TASKS, KANBAN,
  PROJECT-CONTEXT, WORKBENCH-ROADMAP).

## 7. Work plan (next cards)

| Card | Deliverable | Blocked by |
| --- | --- | --- |
| CORE-3 freecode reader | Read-only adapter: find freecode local data, list projects and chats, read changed files per turn; one engine module with tests on fake data | User answers: which PC, which surfaces, data folder |
| CORE-4 project index | `buffdeck-msg projects [--json]` + shared model: folder, PC, engines, branch, dirty files, last commit, last change summary (git + snapshots + engine readers) | CORE-3 for freecode rows |
| CORE-5 unified timeline | One screen: Freebuff Desktop threads + Freebuff CLI chats + freecode.sh sessions + BuffDeck agent runs; filters project / PC / engine / status / time | CORE-3, CORE-4 |
| CORE-6 multi-PC sync | Signed LAN share of project index and timeline summaries (reuse `/bus`, `/bus-pull`, task board); `HOME <PC>` pills; offline cache + "waiting for <PC>" | CORE-4 |
| CORE-7 uptime strip | Per-engine state (ready / working / cooling / limit / unknown) and "start next task on an engine with headroom"; Freebuff ↔ freecode.sh ↔ BuffDeck free models | CORE-3, CORE-4 |
| CORE-8 live computer-use test | One supervised real task on the user's desktop with a free vision+tool model: screenshot → read → one safe click/type → STOP | User says the desktop is free |
| CORE-9 freecode handoff | Load a prompt into freecode's composer for the human to press Enter (same rule as Freebuff handoffs); check its terms first | CORE-3, user answers |
| CORE-10 Open Interpreter | Optional slot 7 after a supervised live test (see docs/COMPUTER-USE.md) | Not scheduled |

## 8. Open questions for the user (asked 2026-12-21)

1. Where does freecode.sh run? Which parts do you use: Desktop, CLI, web?
   Is it on this Windows PC, the Linux PC, or another PC?
2. What should BuffDeck read from freecode.sh first: project list, chats,
   changed files, usage/allowance, all of them?
3. Account check: should BuffDeck compare the freecode Desktop and CLI
   signed-in emails the same way as Freebuff (no warning when same, warning
   when different)?
4. Human-started rule for freecode.sh: read-only monitor only; load prompts
   into its composer for you to press Enter; or automatic sends (only if its
   terms allow it)?
5. Which urgent need comes first: track changes, one reading place, or
   multi-PC?
6. Desktop apps: should BuffDeck never launch them (like Freebuff Desktop
   today), or may it show/focus them beside BuffDeck?
7. Confirm the skills to use: `parallel-delivery` for work waves and
   `agent2agent` for notes between PCs?
8. When may I run the first supervised computer-use task on this PC?

Answers go into this file as v2.

## 9. Pointers

- Skills: <https://github.com/Bindles/skills> (`parallel-delivery`,
  `agent2agent`, `pd`).
- Existing unified desk spec: [UNIFIED-WORKSPACE-SPEC.md](UNIFIED-WORKSPACE-SPEC.md).
- Computer use: [docs/COMPUTER-USE.md](docs/COMPUTER-USE.md),
  [docs/NATIVE-TOOLS.md](docs/NATIVE-TOOLS.md).
- Accounts: [docs/ACCOUNT-GUARDRAILS.md](docs/ACCOUNT-GUARDRAILS.md),
  [docs/WORKFLOW-PRESETS.md](docs/WORKFLOW-PRESETS.md).
- Cross-PC: [docs/CROSS-PC.md](docs/CROSS-PC.md),
  [docs/CROSS-PC-TASKS.md](docs/CROSS-PC-TASKS.md).
- Task board: [TASKS.md](TASKS.md); board: [docs/KANBAN.md](docs/KANBAN.md).
