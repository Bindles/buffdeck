# BuffDeck core spec: many free agents, one unified workflow

**1 January 2027 UTC · Home and distribution** — [F1 progress](docs/tickets/finish-F1.md) covers local flock history, the ONE tour, visible shortcut routing and temporary phone sessions. [Linux captures](docs/screens/finish-home/README.md). Release staging includes both platforms. No tag or public release.

**Finish integration · 1 January 2027 UTC** — Astra took ownership after a225f33. [Placement](docs/tickets/finish-E1.md), [local evidence checks](docs/tickets/finish-E2.md) and [message correlation](docs/tickets/finish-E3.md) are data-layer work. Live dispatch, history collection and review screens remain open. Resume with D journal integration before F1.

**31 December · [Product finish and Lead Buffy handoff](docs/BUFFDECK-FINISH.md)** — C1–C3 implemented (Midnight, Buffy shortcut, current activity). Lead Buffy starts D1. History, routing and review remain planned.

**31 December 2026 · Dashboard** ONE uses a shared dashboard snapshot for display. Project folders and live action checks remain authoritative. An installed provider alone gives no evidence of remaining quota.


**2026-12-31 presentation update** — [ONE](docs/ONE-SPEC.md) starts new profiles on the Home live board in Midnight. [Design guide](docs/LOOK.md). The project folder stays authoritative. Existing provider and human-presence rules still apply.

Status: **v2 (2026-12-21, user answers recorded)**. This file is the **core direction** of BuffDeck.
Read it first, then [TASKS.md](TASKS.md),
[docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md) and
[docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md).

**ONE (2026-12-22, current direction on top of this core):**
[docs/ONE-SPEC.md](docs/ONE-SPEC.md) and
[docs/ONE-KANBAN.md](docs/ONE-KANBAN.md) make BuffDeck at least 60%
simpler (v4): **the project directory is the one source of truth** — one
folder = one project, and every chat, ticket, run and token count
`belongs_to` that directory (ONE-SPEC §5.8); prove the simplicity first with
**one thin slice** — 4 rail buttons (HOME / BOARD / TEAM / SETTINGS), BOARD
read from `docs/tickets/`, the folder walk test, and the picker fallback —
then the user decides what else is worth building (ONE-KANBAN §2.3 parked
streams). The target stays: 4 screens with one job, one primary button, ≤ 3
blocks and ≤ 12 controls each; HOME = Start / Open / Continue + Assistant +
4 factories in motion; PROJECT (rail label BOARD) = flow ribbon + board +
work pane; TEAM = the only place for agents, models and fallbacks (Buffy the
manager + an Assistant, free-first; crew = engines); **lead + companion + two
fallbacks** work alongside the user at all times, auto-selected, with **zero
Freebuff dependence** — the Freebuff "paid session is in use elsewhere /
take over" screen is detected and rerouted, never auto-pressed (§5.9);
**factories in motion** (hot list from token use, pin ≤ 4, one home PC per
project); one unified engine layer; a folder-first brain (idea -> grill ->
spec -> tickets -> fresh-context implement -> two-axis review, on `AGENTS.md`
+ `.agents/` + `docs/` with a walk test), "Takeover when I'm away", automatic
picker fallback, and reasoning effort only if `SPIKE-EFFORT` shows a real
cost win (`docs/REASONING-ONE.md`). **Slice S0 is built** on `main`
(`src/folder.rs`, `src/board.rs`, `src/fallback.rs`, `src/views_one/`,
`buffdeck-msg one ...`); defaults D1–D18 are **approved** (2026-12-22), and
`one_ui` defaults **OFF** (the old screens stay the default; CONFIG → ONE
LAYOUT turns the slice on). The rest is parked until the user tries it. The
rules in this file (Freebuff human-started and gated, no wrappers) still
hold, except the account caps now follow the new flow below.

**Accounts (2026-12-22, user direction):** 1–2 Freebuff accounts per PC. A
login goes to one platform or both if available; Freebuff signs in on both
CLI and Desktop. Only one account is active (signed in on both platforms). A
2nd account is **held** — not logged in — and the user is told so; switching
holds the current account and turns the other on in both platforms at once.
Never 2 live Desktop accounts. See [docs/ONE-SPEC.md](docs/ONE-SPEC.md) §11
and card ACCT-1 in [docs/ONE-KANBAN.md](docs/ONE-KANBAN.md).

Author: BuffDeck agent. Based on the user's directions of 2026-12-21.

## 1. The goal

BuffDeck must keep AI coding work going all day without leaning on one free
service.

- Freebuff is the main free coding agent and stays human-started. It needs a
  person present; there is no local unattended trigger and no exception.
  A free Buffy schedule can run at most once every 15 minutes.
- **freecode.sh** (the freecode Desktop app, CLI and web workspace by Freecode
  Inc.) is a second free coding agent. The user runs its Desktop app now to
  build a game. Freebuff + freecode.sh should give close to **100% uptime**.
- BuffDeck's own free models (native tool loop + computer bridge) are the
  third engine: many free models, with vision and tools so they can use the
  computer, with fallback between them.
- All of them must feel like **one desk**: one project list, one "what
  changed" view, one activity timeline, one task board, one way to send work.

Freebuff stays the center workflow (D20) and stays human-started. A person
starts Freebuff tabs and stays present; there is no local unattended trigger
and no exception. A free scheduled worker with the OpenCode model answered a
job with nobody logged in (job 0009, answer 64 at 23:22:41 on 2026-12-27).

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
  - Freebuff: human-started and person-present; limit status unknown unless
    shown. Freebuff has no local unattended trigger and no exception. A free
    Buffy schedule can run at most once every 15 minutes; a free scheduled
    OpenCode worker answered a job with nobody logged in.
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
  - **Unified account rule for Freebuff and freecode.sh (user direction
    2026-12-21):** at most **2 accounts total** per product: **1 account
    logged in** and **1 account held**. The logged-in account is the same on
    every surface (Desktop, CLI, web; Freebuff Desktop + CLI) — never one
    account on Desktop and a different one on CLI. Switch to the held account
    one at a time; never both live. Never share credentials between
    products. BuffDeck never signs out or edits vendor sign-in files.
  - freecode.sh has its own account (separate company). Its account helpers
    use the same rule once its login data is read (read-only).
- **R4 · Vendor apps.** Freebuff CLI stays human-started: nothing types into
  its terminal tabs; handoffs only load the composer and the human presses
  Enter. **freecode.sh automatic sends are allowed** (user direction
  2026-12-21): use its official interactive CLI in a real PTY (its docs say
  piping input or scripting it is unsupported) or its composer as a human-like
  terminal session, never a wrapper or API proxy. Before sending sensitive
  code, check its session-licensing setting: freecode's terms let it license
  eligible coding sessions to AI-training partners, on by default in some
  locations once accepted (verify in its current terms and privacy page).
  **CORE-9 implements this:** the official interactive `freecode` CLI runs in
  a WORKBENCH terminal tab (a virtual slot outside the fixed 8 slots, real
  freecode account, no isolated config, `BUFFDECK_FREECODE_BIN` override);
  `worker send freecode` auto-launches it, waits for the prompt, then types
  the text and Enter; handoffs with `--to freecode` get **Use in freecode**,
  which types the text into the freecode terminal without Enter so the human
  checks it and presses Enter. Away/night auto-dispatch never picks freecode.
  The real CLI needs `freecode login` first (device link
  `https://freecode.sh/activate?user_code=...`, same account as Desktop);
  without sign-in it exits after Enter and creates no session. Real check on
  Windows (2026-12-21): after sign-in, `worker send freecode` reached the real
  CLI and it answered `OK` in a new session.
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
  Screenshots go to the model provider. While PC ACCESS is on, the agent may
  click and type on vendor desktop app windows (Freebuff Desktop, freecode
  Desktop) — user direction 2026-12-21. It never auto-types into Freebuff CLI
  terminal tabs; Freebuff CLI stays human-started.
- **R8 · No shortcuts, tell the truth.** No wrappers, API proxies, headless
  automation or account rotation for providers that forbid them. No new crates
  without a reason. Tests use temp homes and fake data. A status may say
  "unknown" or "not tested"; it must not show a green result that was not seen.
- **R9 · How work is done.** Independent parts run as file-disjoint cards in
  flat waves with `parallel-delivery` (<https://github.com/Bindles/skills>);
  one integrator checks the combined tree. `agent2agent`
  (<https://github.com/bindles/agent2agent>) is on again for the dual-OS
  Windows + Omarchy Linux build loop (user direction 2026-12-21): this PC is
  `windows-buffy`, the Omarchy agent is `linux-buffy`, and the shared plan is
  note `buffdeck-dual-os-2026-12-21`.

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
| Freebuff CLI | Free, ad-funded coding agent in the terminal (`freebuff`) | PTY tabs, human-started; chats read in History/VISUAL; handoffs load the composer | 1 CLI account per PC; human-started, needs a person present, no local unattended trigger or exception; limit status unknown unless shown; never auto-typed |
| Freebuff Desktop | Freebuff's desktop app (Electron) | Read-only monitor: project/thread data read from its state, never written; Desktop slot off by default | 1 Desktop account; never launched or signed out by BuffDeck; same account as CLI is fine |
| freecode.sh (freecode) | Separate free coding agent by Freecode Inc.: web app, Desktop app (macOS Apple silicon, Windows x64, Linux x64), CLI `freecode` (`npm install -g freecode-sh`) | Installed on this Windows PC 2026-12-21: CLI `freecode 0.1.0-rc.1993` (npm) and Desktop `0.1.0-rc.2027` (`%LOCALAPPDATA%\Programs\freecode`, NSIS silent `/S`). Not signed in yet; reader is wired (`src/freecode.rs`, read-only SQLite) | No API key or card; sponsor/ads-funded; daily 24 h window, separate 7-day Gemini Helium window, guests 3 prompts; local folder projects or cloud projects; Desktop has "Ask for approval" / "Full access"; CLI is interactive only (docs: piping input or scripting unsupported; commands: `freecode [folder]`, `freecode chat`, `freecode -s <ID>`, `freecode login|logout|update`); automatic sends allowed per user, through a real PTY; terms license eligible sessions to AI-training partners (check before sensitive code) |
| BuffDeck native tool loop | `src/toolcall/` + `src/computer/` + `hosted/tool_agent.mjs` on verified zero-price Kilo models | CLI: `buffdeck-msg tool run --allow-computer ...` (6 steps). In-app: "Use this PC" panel (24 steps, 10 min, STOP, model picker + fallback) | Free vision+tool models found in the live catalog on 2026-12-21: `nvidia/nemotron-3.5-super-vl:free`, `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`; no live run yet |
| Studio / ASK | 9 free hosted text agents (Kilo + AI Horde) | ASK helper, text only | No tools, no screen, no computer use |
| Provider slots | OpenCode, Kilo Code, Antigravity CLI, Junie Lite, Local/BYOK | Interactive PTYs, worker queue | Not computer-use agents |

freecode.sh data: the Linux PC is already set up (user answer). On this
Windows PC the CLI and Desktop were installed on 2026-12-21 but nobody is
signed in yet, so no freecode config folder exists there yet (checked
`~/.config`, `%APPDATA%`, `%LOCALAPPDATA%` right after install). Finding the
real data layout on the Linux PC and on this PC after sign-in is card CORE-3.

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
- **CORE-7 uptime strip (Linux, 2026-12-21).** WORKBENCH → Freebuff center
  shows an **UPTIME · NEXT TASK** card: Freebuff CLI, freecode, Use this PC
  and Freebuff Desktop each show Ready / Working / Cooling / Limit / Unknown
  from real local data only (quota guard, live tabs, the Use this PC model
  list, the freecode reader incl. `freecode login` CLI sign-in). REFRESH
  reloads every 8 s; START NEXT opens the first ready engine with a start
  action (the fullest Freebuff CLI account tab, the freecode CLI terminal via
  `wb_launch_freecode`, the Use this PC panel, or Freebuff Desktop). Unknown
  engines say why (for example `fair-use acknowledgement off`, `CLI not
  signed in`, `model list not loaded`, `not found on this PC`). Code:
  `src/uptime.rs` (states + pick logic, 6 tests), `src/views_workbench/uptime.rs`
  (card, 8 s refresh). Not verified: a live cooling or limit state on a real
  account (only Ready/Working/Unknown were seen on screen).
- **Linux CORE-9 integration + sync timeout (Linux, 2026-12-21).** Linux now
  uses the same CORE-9 code as Windows: freecode CLI terminal tab at virtual
  slot 8 (`WB_TERM_SLOTS = 9`), `worker send freecode`, handoff `--to freecode`
  and **Use in freecode**. The duplicate Linux-only freecode PTY module and the
  `freecode send`/queue CLI commands were removed. The Linux e2e `freecode`
  suite uses the same commands with `scripts/fake-freecode-cli` (logs `DRAFT:`
  per key, `SENT:` on Enter): worker job `-> freecode · sent freecode terminal
  · sent to freecode CLI`; handoff typed without Enter (`DRAFT:` full line, no
  `SENT:`, `loaded freecode`); three screenshots checked (uptime strip on the
  tall WORKBENCH capture, freecode terminal with the sent prompt, handoff text
  in the freecode composer). `freecode::cli_binary` now skips the Linux
  Desktop bundle `/usr/bin/freecode -> /opt/freecode/freecode`;
  `cli_present()` is `cli_binary().is_some()`. Fixed the Windows CORE-9 test
  `cli_binary_prefers_override_and_skips_desktop_binaries` to build the npm
  path with `join` so it also passes on Linux. The freecode reader was fixed
  for the real rc2027 DB schema (`session_v2` / `session_message` /
  `session_part`) and dedupes projects. `workspace_sync::SYNC_TIMEOUT_MS` is
  now 20 s: the signed `POST /workspace-index` on the Windows peer answered in
  12.6 s from Linux (86 projects, 96 timeline rows) and the old 2.5 s timeout
  blocked live two-PC sync. Verified on the real Linux desktop: once the
  Windows peer answered on 10.0.0.184:8791, `~/.config/buffdeck/workspace_peers.json`
  was written with `ASUS-TUF-Z790` (87 projects, 96 timeline rows).
- **This core spec** and its pointers (AGENTS.md, README, TASKS, KANBAN,
  PROJECT-CONTEXT, WORKBENCH-ROADMAP).

## 7. Work plan (next cards)

**Status after CORE wave 2 (2026-12-21):** CORE-3, CORE-4, CORE-5 and CORE-6
shipped a first working slice (freecode reader + CLI, project index, ALL
ENGINES card in the WORKBENCH Freebuff center, signed `/workspace-index` peer
sync with cache). CORE-8 ran one supervised live test: a real screenshot and a
free vision model call worked, but the screenshot was not attached because of
a size pre-check bug (now fixed and tested). On the rebuilt app (PID 9712,
2026-12-21) the ALL ENGINES card was viewed on screen: `ALL ENGINES · HOME
ASUS-TUF-Z790 · 86 projects · 96 activity`, REFRESH, and project rows tagged
DESKTOP / CLI / FREECODE with branch, dirty state and changed files
(`buffdeck` clean at `84e293e`, `vision-workspace-rc4i` dirty, a freecode
project, UUID desktop rows, `BINDL`). `buffdeck-msg freecode status` now finds
data (`2 project(s)`, `0 session(s)`, `4 file(s)`, CLI on PATH, signed in, email
unknown). The CORE-8 rerun is blocked by the provider: both zero-price Nvidia
vision models (`nemotron-3.5-super-vl:free`,
`nemotron-3-nano-omni-30b-a3b-reasoning:free`) return 503 `content safety
screening is temporarily unavailable` for every request with the attached
screenshot (text-only calls to the same model succeed); the screenshot step
works and saves 0.6-3.3 MB PNGs. freecode account state in CONFIG is built:
CONFIG → PROVIDERS & FAIR USE bottom **FREECODE · ACCOUNT STATE** block
(desktop / CLI / web lines + unified-rule warning, never compared with
Freebuff; `account_dirs`, `read_freecode_accounts`, `accounts_warning` in
`src/freecode.rs`; `buffdeck-msg freecode status` adds `accounts` and
`account_warning`). Windows real freecode data: Desktop signed in, email
unknown (DPAPI), 2 projects, 0 sessions. CORE-9 is built on Windows
(2026-12-21): a freecode CLI WORKBENCH terminal tab outside the 8 slots
starts the official interactive `freecode` CLI in the real freecode account;
`worker send freecode` auto-launches it, waits for its prompt, then types the
text + Enter; handoffs support `--to freecode` and **Use in freecode** (types
the text without Enter; the human presses Enter). Checks: fmt/check/clippy
clean, `cargo test --bin buffdeck` 739 passed / 0 failed / 7 ignored, node
17/0, Windows smoke 13/0/0, Windows e2e 17/0/0 with a fake interactive CLI
(`freecode-worker`, `freecode-handoff`); a real launch smoke showed the
`freecode CLI started` log line and the `freecode.cmd` + node bootstrap
processes. Real-CLI test on 2026-12-21 after restarting BuffDeck on the new
build: the CLI was signed in with `freecode login` (device link approved in
the browser; `cli: signed in`); `worker send freecode "Reply with the single
word OK."` started the real interactive CLI (`freecode CLI started in ...`),
typed the prompt, and the CLI answered `OK` in a new session
(`C:/Users/B1NDL/Projects/misc2`, `session_v2`). Known gap: freecode
0.1.0-rc.1993 uses `session_v2` / `session_message` / `session_part`, so the
Windows reader still shows 0 sessions (schema fallback on linux-buffy's
branch not merged). Cold-start fix (2026-12-21): the fresh CLI takes ~4 s to
boot its engine, so early bytes can be dropped; worker and handoff type-in now
wait for 4 s age + 1.5 s quiet output (cap 15 s, `freecode_prompt_ready`).
Re-tested on the real CLI after a fresh BuffDeck start: new session got the
prompt and answered `OK`.
Next: CORE-7 (uptime strip), screens/live sync
checks, Linux integration of the dual-OS branch, and the CORE-8 rerun when
Nvidia image screening is back.
Linux integration is done (2026-12-21): CORE-7 uptime strip is built and
viewed on screen; CORE-9 is unified on the Windows implementation and passes
the Linux e2e `freecode` suite with a fake CLI; unit tests 752 passed / 0
failed / 6 ignored (4 duplicate-module tests went away with the removed
Linux-only module), node 11/0, clippy/fmt clean, full Linux e2e `all` 32/32
suites in 416.1 s (see TASKS.md for the exact checks). The Linux branch also
carries the `session_v2` reader fallback, so merging `linux/core-wave2`
closes the Windows reader gap noted above. Live two-PC sync is verified
(2026-12-21 19:14): the Linux app wrote `workspace_peers.json` with peer
`ASUS-TUF-Z790` (87 projects, 96 timeline rows) through the 20 s timeout, and
the Windows peer pulls the Linux index (log: `remote workspace index
peer=ASUS-TUF-Z790 projects=55 timeline=119`). Next: a real freecode CLI
prompt on Linux (this PC has only the Desktop bundle; needs `freecode
login`), the ALL ENGINES card viewed with the live peer rows, and the CORE-8
rerun when Nvidia image screening is back.
The dual-OS loop is live on the a2a hub: note `buffdeck-dual-os-2026-12-21`
has the split (Linux: Omarchy e2e, real freecode data, CORE-7, CORE-9, live
two-PC sync; Windows: rebuild/restart, smoke/e2e, CORE-8 rerun, freecode
CONFIG account state, integration to main).

| Card | Deliverable | Blocked by |
| --- | --- | --- |
| CORE-3 freecode reader | Read-only adapter: find freecode local data, list projects and chats, read changed files per turn; one engine module with tests on fake data | User answers: which PC, which surfaces, data folder |
| CORE-4 project index | `buffdeck-msg projects [--json]` + shared model: folder, PC, engines, branch, dirty files, last commit, last change summary (git + snapshots + engine readers) | CORE-3 for freecode rows |
| CORE-5 unified timeline | One screen: Freebuff Desktop threads + Freebuff CLI chats + freecode.sh sessions + BuffDeck agent runs; filters project / PC / engine / status / time | CORE-3, CORE-4 |
| CORE-6 multi-PC sync | Signed LAN share of project index and timeline summaries (reuse `/bus`, `/bus-pull`, task board); `HOME <PC>` pills; offline cache + "waiting for <PC>" | CORE-4 |
| CORE-7 uptime strip | Per-engine state (ready / working / cooling / limit / unknown) and "start next task on an engine with headroom"; Freebuff ↔ freecode.sh ↔ BuffDeck free models | DONE 2026-12-21 (Linux: `src/uptime.rs` 6 tests + `views_workbench/uptime.rs` card viewed on screen; live cooling/limit not seen) |
| CORE-8 live computer-use test | One supervised real task on the user's desktop with a free vision+tool model: screenshot → read → one safe click/type → STOP | User says the desktop is free |
| CORE-9 freecode sends + handoff | Official interactive freecode CLI in a WORKBENCH terminal tab (outside the 8 slots): `worker send freecode` auto-launches, waits for the prompt, types text + Enter; handoff `--to freecode` + **Use in freecode** types text without Enter for the human. Check its terms and session-licensing first | DONE 2026-12-21 (Windows + Linux: unit tests, Windows e2e and Linux e2e with a fake CLI; real CLI prompt answered `OK` on Windows after `freecode login`; `session_v2` reader fallback on `linux/core-wave2`) |
| CORE-10 Open Interpreter | Optional slot 7 after a supervised live test (see docs/COMPUTER-USE.md) | Not scheduled |

## 8. User answers (recorded 2026-12-21, v2)

| Question | Answer | Consequence |
| --- | --- | --- |
| Which freecode parts are used? | **All three: Desktop, CLI, web** | Reader, timeline and account rule cover all three surfaces; web/cloud projects are read where the account exposes them. |
| Which PC runs freecode? | **The Linux PC is set up. This Windows PC needs the Desktop client and the CLI client.** | Installed on Windows 2026-12-21 (CLI `0.1.0-rc.1993`, Desktop `0.1.0-rc.2027`). Linux side is the first real data source for CORE-3. |
| What to read from freecode? | **All of them**: projects + changed files, chats, usage/allowance | CORE-3 must cover projects, changes, chats and usage when readable; show "unknown" where a value is not exposed. |
| May BuffDeck type into freecode? | **Automatic sends allowed** | Through the official interactive CLI in a real PTY (or its composer), never a wrapper/API proxy; check terms and session-licensing before sensitive code. |
| Freecode account rule? | **Unified with Freebuff**: 1 account logged in at a time, 1 account held at a time, max 2 accounts total per product; the same account on every surface (never Desktop account A + CLI account B); switch the held account in one at a time, in unison across platforms | Apply to freecode account helpers; keep the Freebuff same-account rule; document where each product's sign-in state lives. |
| First urgent need? | **All three in one wave** | One wave with file-disjoint cards: project index + change log, unified timeline (Freebuff Desktop + CLI + freecode), multi-PC sharing. |
| Vendor desktop apps? | **The Use this PC agent may click them** | While PC ACCESS is on, Use this PC may click/type on Freebuff Desktop and freecode Desktop windows. Freebuff CLI terminal tabs stay human-started. |
| Skills? | **parallel-delivery only** (same-day update: **agent2agent back on** for the dual-OS workflow) | Cards in flat waves + a2a hub for Windows + Omarchy Linux coordination (note `buffdeck-dual-os-2026-12-21`). |
| Live Use this PC test? | **Next turn; user keeps hands off** | Run one short supervised test: real screenshot, free vision model reads it, one safe action, STOP. |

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
- Dual-OS runbook: [docs/DUAL-OS-WORKFLOW.md](docs/DUAL-OS-WORKFLOW.md).
- Task board: [TASKS.md](TASKS.md); board: [docs/KANBAN.md](docs/KANBAN.md).
