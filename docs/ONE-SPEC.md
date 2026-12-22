# BuffDeck ONE — the simple, unified, agent-driven app

Status: **spec v1 (2026-12-22)**, written from the user's direction of
2026-12-22. Ready for review; wave W0 (contracts) can start now.
Board and cards: [ONE-KANBAN.md](ONE-KANBAN.md). Core direction:
[CORE-SPEC.md](../CORE-SPEC.md). Dual-OS stages: [DUAL-OS-ROADMAP.md](DUAL-OS-ROADMAP.md).

## 1. The promise in one line

**Tell BuffDeck what to change. It keeps the folder, the plan, the tickets and
the engines. An agent takes the wheel and stops only when your judgment is
needed.**

## 2. User direction (2026-12-22, the anchors of this spec)

- "it should be at LEAST 60% simpler, while remaining intuitive and elegant."
- "anything that can be abstracted away should be, allowing me to focus on DEV."
- "run them all as one unified app, blazing fast and native. with agent behind
  the wheel. takeover when im gone. i dont have to know about much of it."
- "make sure these concepts show strongly, VERY STRONGLY INTERTWINED"
  (the two reference videos, §3).
- "when u run out in freebuff terminal it tells u to pick another model … can
  we automate this so it never actually runs out" (§8).
- Standing rules: native Windows first, Linux built only at stage gates from
  `main` via agent2agent; WSL is the Linux test runner only; Freebuff stays
  human-started and gated; no wrappers, proxies or credential import; account
  caps per §11; no secrets in logs, notes or commits.
- New account flow (2026-12-22, §11): 1–2 accounts per PC; a login goes to one
  platform or both if available; Freebuff logs in on both; a 2nd account is
  **held** and the user is told; switching turns both on at once.

## 3. The two talks, distilled — and where each shows in ONE

### Talk A — Matt Pocock, "A complete AI coding workflow, end-to-end"

<https://www.youtube.com/watch?v=M6mYodf0dJM> (mattpocock/skills).

| Concept from the talk | What it says | Where it shows in ONE (visible, not buried) |
| --- | --- | --- |
| `grill with docs` | The agent interviews you until the problem is clear, and writes what it learns into project docs | First move on any idea: card enters **GRILLING**; the agent asks 1–5 questions; answers go to `docs/specs/NNN-*.md` + `docs/adr/` |
| Idea → ship, sized | Small change: implement now. Multi-session change: spec, then tickets. `Ask Matt` / the workflow guide picks the step | **GUIDE** step (the composer's only button): sizes the idea as **Quick fix** or **Plan** (grill → spec → tickets) or **Prototype** |
| "The spec is the destination … tickets describe how to get there" | Two artefacts, two jobs | **SPEC** column (destination + acceptance) and **TICKETS** column (how); the user approves the spec once, not the tickets |
| Ticket = one smart zone, fresh context | Each ticket fits one context window; clear context between tickets | One ticket = one run card = a **fresh agent context**; no long dead chat; the folder is the memory |
| Two-axis review | Review against the original spec AND the project's standards docs; a different agent reviews | **REVIEW** gate: one engine writes, another engine (or a fresh context) checks **Spec** and **Standards** before **DONE**; both notes are files in `docs/reviews/` |
| Prototype detour | When a question needs a runnable answer | **PROTOTYPE** action on a grilling card; result is a throwaway file under `docs/prototypes/` |
| ADRs, `context.md`, issue tracker | Decisions and context live in the repo; tickets are tracked | `context.md` + `docs/adr/` in the folder; the board IS the issue tracker (tickets are files) |

### Talk B — Jake Van Clief, "Stop Building AI Agents. One Folder…"

<https://www.youtube.com/watch?v=KLRIjQHptxo> (the 12:52 point is
<https://www.youtube.com/watch?v=KLRIjQHptxo&t=772s>).

| Concept from the talk | What it says | Where it shows in ONE (visible, not buried) |
| --- | --- | --- |
| "You don't want the prompts to go to the model, you want the model to navigate the prompts" | Stop hard-coding which prompt goes where; let the model read the folder | BuffDeck stops injecting hard-coded step prompts. The project has `.agents/sequence/`, `.agents/shelf/`, `.agents/catalog/`; every engine reads the map and opens what it needs |
| `AGENTS.md` is a map, never a wall | The entry file stays short and points to everything else | `AGENTS.md` hard cap **60 lines**, generated and checked by BuffDeck; it only lists "start here" links |
| ICM: sequence, shelf, catalog, walk test | Files as the system: steps in order, knowledge on a shelf, a catalog of when to open what; a cold reader must orient, act and report status from the files alone | Folder layout in §7; product test `walktest`: a fresh reader must answer "where do I start, what is next, what state is each ticket in, where is the evidence" |
| "Software factory" folder, shared | One shared folder runs the work; people and models read and write it | One folder per project works on both PCs; git syncs it; the Linux stage build and Windows share the same brain; board state is derived from files |
| Model navigates; use connectors, not custom agents | Prefer the folder + the real tool over a stack of custom agents | One generic **Engine** layer wraps the official CLIs; no per-provider UI or bespoke agent code in the app |
| Human judgment and taste matter | More agents do not replace the person's opinion at key moments | Explicit gates: grill answers, spec approval, review taste, push. Takeover queues these; it never invents the user's opinion |
| Augmenting human intellect (Engelbart) | The tool should amplify the person, not add chores | Everything mechanical is hidden: 4 screens, 1 composer, 1 switch ("Takeover when I'm away") |

### How the two talks are intertwined (one loop, not two features)

```
              idea: "change X"
                     │
          ┌──────────▼──────────┐
          │  GUIDE  (Talk A)    │  sizes it: quick fix | plan (grill→spec→tickets) | prototype
          └──────────┬──────────┘
                     │ reads/writes only files
   ┌─────────────────▼──────────────────────┐
   │        PROJECT FOLDER (Talk B)         │   AGENTS.md map (≤60 lines)
   │  .agents/{sequence,shelf,catalog}      │   context.md shelf
   │  docs/{specs,tickets,adr,reviews}      │   .buffdeck/runs (evidence)
   └─────────────────┬──────────────────────┘
                     │ model navigates the prompts; engine is auto-picked
   ┌─────────────────▼──────────────────────┐
   │  ONE ENGINE: freebuff → freecode →     │   auto model fallback on "choose model"
   │  providers → hosted; capacity-aware    │   (§8); never dead-ends on "run out"
   └─────────────────┬──────────────────────┘
                     │ every stage is a column on the ONE board
   INBOX → GRILLING → SPEC → TICKETS → BUILDING → REVIEW → DONE   (+ NEEDS YOU lane)
                     │
          ┌──────────▼──────────┐
          │  THE PERSON (gates) │  answers · spec OK · review taste · push
          │  TAKEOVER (away)    │  agent continues approved tickets, queues gates
          └─────────────────────┘
```

The loop (Talk A) runs ON the folder (Talk B). The board is a view of the
folder. The agent is the only actor that runs steps; the user only answers
gates. Neither talk is a separate screen or a card: they are the app.

## 4. The 60% simplicity contract (measurable)

"60% simpler" is a budget, not a slogan. Every number has a check.

| Dimension | Today (2026-12-22, counted) | ONE v1 target | How it is checked |
| --- | --- | --- | --- |
| Destinations on the rail | **11** (7 primary + 4 under MORE) | **4** (BOARD, ROOM, FLEET, SETTINGS) | `Nav::ONE.len() == 4`; old keys only open through Ctrl+K |
| Screen destinations ever shown by default | 11 | 4 | UI audit / e2e |
| Engine kinds the user must know | 4 (Freebuff CLI, freecode CLI, hosted helper, provider slots 0–7) + aliases + presets | **1** ("Engine", auto-picked) | settings screen audit |
| Terminal tabs to manage | 9 (8 provider slots + freecode) | **0** (one run pane; raw terminal behind "Show terminal") | e2e |
| FLOWKIT buttons to run | 10 | **0** (the GUIDE/agent runs steps) | e2e |
| Palette actions in default use | 50 | **≤ 12** visible; rest under Advanced | `ACTIONS` groups / palette audit |
| Settings fields the user sees by default | 45 settings fields across CONFIG | **≤ 8 controls** (4 rows); rest under **Advanced** | default SETTINGS screen audit |
| Inputs/forms with fixed ids | 76 | not removed in v1 (hidden, not deleted); old screens behind Advanced | `INPUT_IDS` stays 76 |
| Concepts the user must hold in mind | ~15 (slot, alias, preset, ack, handoff, lane, queue, dry-run, brain, night, a2a, mesh, fleet, stats, prompts) | **7**: Project, Idea/Ticket, Engine, Run, Folder, Agent, Takeover | `ONE-GUIDE.md` glossary (7 entries) |
| Clicks from a new idea to the agent working | 3+ (open WORKBENCH, pick project, type, then click a flow step) | **1** (type in the composer, press Enter) | e2e `one-composer` |
| Files the user must know | many (`~/.config/buffdeck/*`, flow prompts, handoffs) | **2** (`AGENTS.md`, `context.md`); everything else is the model's job | `ONE-GUIDE.md` |

Removal/notification plan: old screens (DECK, CODE, AGENTS, HISTORY, MORE,
STATS, MESSAGES, PROMPTS, VISUAL, WORKBENCH grid) stay reachable through
**Advanced** and Ctrl+K for two releases; a deprecation note names each
screen's replacement. They are deleted in W5 after the user signs off.

## 5. What the user sees: 4 screens

### 5.1 BOARD (default)

- Left: projects (folders). Center: kanban with 7 columns
  `INBOX · GRILLING · SPEC · TICKETS · BUILDING · REVIEW · DONE`, plus a
  pinned **NEEDS YOU** lane at the top right (questions, spec approvals,
  review verdicts, blocked tickets).
- Top: one composer: **"What do you want to change?"** with mode chips
  `Auto` (default) / `Plan` / `Ask`, and one button `Go`. `Auto` lets the
  agent drive; `Plan` stops after the spec is approved; `Ask` is chat only.
- One live line under the composer: the activity feed (what the agent is
  doing, on which engine, which ticket). This replaces MESSAGES, PROMPTS,
  HISTORY and STATS for daily use.
- A card shows: title, column, engine dot, one-line status, elapsed time, and
  a `NEEDS YOU` mark when it waits for the user. Click a card → ROOM.
- The Guide (Talk A): when the idea is small, the card moves straight to
  BUILDING as a Quick fix; otherwise GRILLING → SPEC → TICKETS. The user sees
  which path the agent chose and can switch it on the card.

### 5.2 ROOM (the workbench for the active card)

- One pane, tabs chosen by the agent: `Chat/Terminal` (the live official CLI
  or hosted chat), `Files`, `Diff`, `Checks`, `Review`.
- One engine chip (auto; click to change), `Stop`, and `Take over` (the user
  types to the engine directly; takeover pauses while here).
- `Show terminal` reveals the real CLI PTY for power users. Provider slots,
  freecode, Freebuff and hosted are all the same pane here.
- Replaces the WORKBENCH grid, DECK terminal grid, CODE tabs and ALL ENGINES.

### 5.3 FLEET (PCs and engines)

- Rows: **This PC**, then paired PCs; under it, one line per engine:
  `freebuff CLI · Ready/Working/Cooling/Limit/Unknown · signed in · last used`
  using `src/uptime.rs` (`build_statuses`, `pick_next_engine`), the freecode
  reader and the account readers. One action per row: `Sign in` / `Start`.
- **Takeover when I'm away** switch (default OFF), `Away after [10] min`,
  and the **While you were gone** digest (§9).
- Replaces FLEET, AGENTS and STATS. Pairing, trust and LAN keys move to
  SETTINGS → Advanced → Devices.

### 5.4 SETTINGS (tiny by default, deep under Advanced)

- Default view = 4 rows: **Engines** (order + auto-fallback switches),
  **Accounts**, **Privacy & consent** (freecode terms reminder, training
  notice consent, Freebuff acks), **Appearance**. Plus one search box.
- **Advanced** (collapsed) holds everything that exists today: provider
  slots, workflow presets, ack switches, rules, budgets, templates, backup,
  notify switches, phone/SSH, LAN, agents, experiments, and the old screens.
- A search box (`Find a setting`) jumps to any advanced row.

### 5.5 What is abstracted away (and never shown by default)

Provider slots and aliases, workflow presets, fair-use acknowledgements
(asked once when needed, inline), handoff queues (become NEEDS YOU cards),
prompt queues and recovery (become the activity line), brain/night settings
(become Takeover), uptime cards (become FLEET rows), ALL ENGINES (becomes the
project list + peer chip), the hosted roster (becomes "Ask any model" in
ROOM), flowkit step buttons (become the GUIDE), and the MESSAGES/PROMPTS/
HISTORY/STATS screens (become the ticket history and activity line).

## 6. Unified engine layer ("run them all as one app")

New `src/engine.rs` is the only code that knows about engines. It wraps what
exists; nothing is rewritten.

- `EngineId { Freebuff, Freecode, Hosted, Provider(u8) }`.
- `EngineInfo { id, label, state: EngineState, signed_in, detail }` —
  `discover(&Settings, now)` merges `uptime::build_statuses`,
  `freecode::read_freecode_accounts` and `provider_slots`.
- `order_for(step, &[EngineInfo], preset) -> Vec<EngineId>` — capacity-aware
  order per step: reuse `uptime::pick_next_engine` and
  `providers::role_order`; a **quick fix** prefers hosted/own free models;
  **implement** prefers freecode/Freebuff when allowed; **review** must pick
  a different engine than the one that wrote the change when one is ready.
- `start(engine, cwd)`, `send(run, text)`, `snapshot(run)`, `stop(run)` route
  to the existing launches (Freebuff CLI DECK tab, `wb_launch_freecode`,
  `wb_spawn_provider_pty`, hosted helper).
- Freebuff stays human-started: `start(Freebuff)` only types when
  `freebuff_ack && freebuff_automation_ack` and the takeover/auto-fallback
  switch allows it; otherwise Freebuff is listed as "manual" in FLEET and the
  order skips it.
- The user sees one word, **Engine**, with a colored dot. Slot numbers, NPM
  shims, XPIs and acks never appear in the default flow.

## 7. Folder-first brain (the contract with Talk B)

Every project gets this layout. BuffDeck writes only `AGENTS.md`,
`context.md`, `docs/{adr,specs,tickets,reviews,retros,prototypes}/`,
`.agents/` and `.buffdeck/`. Code edits are the agents' job, per ticket.

```
<project>/
  AGENTS.md                  # MAP, hard cap 60 lines: "start here" + links only
  context.md                 # SHELF: goal, glossary, decisions, current state
  docs/
    CODING_STANDARDS.md      # standards axis for review (seeded from flowkit)
    adr/NNN-*.md             # one decision per page
    specs/NNN-*.md           # destination + acceptance criteria
    tickets/NNN-*.md         # one bounded unit; frontmatter: id, title, stage,
                             #   spec, depends_on, engine, run, attempts, needs_human
    reviews/NNN-*.md         # two-axis review: SPEC axis + STANDARDS axis
    prototypes/, retros/
  .agents/
    README.md                # CATALOG: when to open which file (model navigates this)
    sequence/{grill,spec,tickets,implement,review,quickfix,prototype}.md
    shelf/{standards,glossary,domain}.md
  .buffdeck/
    board.json               # CACHE ONLY (rebuilt from docs/tickets/*.md + runs)
    runs/<id>.md             # run log, engine, checks, evidence
    takeover.md              # "While you were gone" digest
```

Rules:

1. **Files are the source of truth.** The board is derived by
   `board_from_folder()`; deleting `.buffdeck/board.json` loses nothing.
2. **The map stays small.** `AGENTS.md` > 60 lines fails the walk test.
3. **Walk test** (`folder::walktest`): a cold reader with only the folder
   must answer: where do I start; what is the next step; what is each
   ticket's stage; where is the acceptance and the evidence. BuffDeck runs it
   on `Lint folder` (one click on BOARD) and in unit tests + CLI
   (`buffdeck-msg one walktest <dir>`).
4. **The model navigates the prompts.** Step instructions live in
   `.agents/`; BuffDeck passes only the map path and the ticket. No hard-coded
   prompt text per step in the UI code (flowkit becomes the seed for
   `.agents/`, and `flowkit/` stays as the standalone kit).
5. **Shared factory.** Git syncs the folder; one PC's agent can pick up a
   ticket another PC's agent left; the Linux stage build reads the same
   layout.

## 8. Never run out: auto model fallback from the "choose model" picker

The user screenshot (Freebuff CLI terminal after a limit) shows:
`working… choose model · Enter select · Esc cancel`, paid options on top
(`Claude Haiku 5.5 · Paid plan`, `Muse Ember · Paid plan`, `GPT-6.1 Terra ·
Paid plan`), then `STANDARD · Free and low-cost models` (`DeepSeek V4.1 Flash
Efficient`, `> Beam 1.0` selected, `Nemotron 3.5 Lightning`, `Flint 1.1`,
`Glyph Cluster`), and the footer `Beam 1.0 · ~/Work · /model to change`.

**Answer: yes, this can be automated.** Two layers make "run out" a
non-event for the user.

### Layer 1 — model picker auto-pick (new `src/fallback.rs` + UI-FALLBACK tick)

- **Detect** (`detect_model_picker(text: &str) -> Option<ModelPicker>`),
  pure, on the terminal snapshot text (`ScreenSnapshot.text`): trigger when
  the text has the picker header (`choose model` + `Enter select` +
  `Esc cancel`, case-insensitive) and at least two option rows. Parse each
  row: `name` (before the first `·`), `selected` (the `>` row), `paid`
  (contains `Paid plan`), `training` (contains `May use data for AI
  training`), `promo` (`New`, `Promotional`), `section` (`STANDARD · Free
  and low-cost models` marks free rows). `current` comes from the footer
  (`<model> · <cwd> · /model to change`).
- **Choose** (`pick_fallback(&ModelPicker, &FallbackPolicy) -> PickAction`):
  - Never pick a `Paid plan` row. Spending is never automatic.
  - Skip the model that just ran out (`current`) and any model in the
    session blocklist (a model that re-opened the picker within 60 s).
  - `training` rows are allowed only when `Settings.allow_training_free_models`
    is true. If the only free rows carry the training notice and consent is
    off → `Stop` and show one prompt: "Free models may use data for AI
    training. Allow auto-pick?" [Allow] [No]. Consent is saved once.
  - Preference: free + no training + no promo → free + no training → free +
    training (with consent). List order breaks ties.
  - `Pick { index, name }` = press `Down` × distance (from the `>` row) then
    `Enter` in the same PTY. Throttle: one action per picker signature; max
    6 picks per hour; log `[fallback] model picker: <from> -> <to>
    (reason: limit)` to `<home>/fallback_log.jsonl`. After `Enter`, confirm
    the picker closed; if it re-opens, blocklist that model and pick the
    next; when no free row remains → `Stop` + a NEEDS YOU card.
- **Gates (per engine, never bypassed):**
  - freecode CLI: allowed (same rule as CORE-9 worker sends; real CLI PTY).
  - Freebuff CLI: only when `freebuff_ack && freebuff_automation_ack &&
    Settings.auto_model_fallback` (default **OFF**; the switch text says it
    types keys into the Freebuff CLI).
  - Hosted/own free models: allowed (free catalog only).
  - Provider CLIs: only when that provider slot is already enabled and the
    user turned auto-fallback on for it.
- **Honesty:** the picker only appears when the CLI offers it. If the CLI
  shows a plain limit message instead, Layer 2 handles it. No automation can
  create quota; it can only use the next free option.

### Layer 2 — engine fallback (orchestrator, `src/engine.rs` + `src/one/plan.rs`)

- When an engine's free capacity is gone (picker has no free row, or FLEET
  state is `Limit`), the orchestrator re-queues the current ticket to the
  next engine in `engine::order_for`, with the same folder (the folder is the
  memory, so a fresh context loses nothing). The card shows `moved to
  freecode (freebuff limit)`. Freebuff is skipped unless its gates are on.
- When every free engine is out: the ticket moves to **NEEDS YOU** with the
  reset time when known, and Takeover pauses.

## 9. Agent behind the wheel + "takeover when I'm gone"

`src/one/plan.rs` (step planner) + `src/takeover.rs` (presence and driving).

- **Step machine per ticket** (Talk A): `Guide → Grill → Spec → Tickets →
  Implement → Checks → Review → Done`; `QuickFix` skips to `Implement`.
  Two-axis review: `Review` writes `docs/reviews/NNN-*.md` with a `SPEC` axis
  and a `STANDARDS` axis and passes only if both pass. Every transition
  writes the ticket file (`stage:`), a run file (`.buffdeck/runs/<id>.md`)
  and a board cache refresh.
- **Gates** the agent cannot pass alone: grill answers, spec approval,
  review taste verdict, push outside the standing commit/push rule, anything
  that changes settings/accounts/secrets. An unanswered gate = the card
  sits in NEEDS YOU; the agent continues other approved tickets.
- **Presence:** last key/mouse in the BuffDeck window + OS idle time
  (Windows `GetLastInputInfo`; Linux idle in the desktop session) +
  window hidden/minimized. `Away` when there is no input for
  `Settings.takeover_after_min` (default 10) or after the `Take over now`
  button.
- **Takeover** (`Settings.takeover_enabled`, default OFF; the FLEET switch):
  - May: continue tickets whose spec is approved (TICKETS/BUILDING/REVIEW),
    retry a failed check up to 3 attempts, move tickets between stages,
    commit locally, push per the standing request, write the morning digest.
  - May not: change a spec, answer grill questions, enable engines or acks,
    pick paid models, use engines with gates off (Freebuff unless both acks
    + auto switch), touch accounts or secrets, start work not on the board.
  - Caps: 6 hours max (`NIGHT_MAX_MS` reused), 1 ticket at a time (2 with
    the existing parallel limit), stop after 2 identical failures and move
    the card to NEEDS YOU, stop on any gate.
  - Evidence: every run appends `.buffdeck/runs/<id>.md`; on return the
    digest is written to `.buffdeck/takeover.md`.
- **When the user comes back** (any input, or the window regains focus):
  takeover pauses at once, the ROOM shows **While you were gone**: tickets
  done, commits made, checks, cards that need a decision with one-click
  `Retry` / `Discard` / `Answer`, and one button `Keep going`. This is the
  only "morning report" in the app.

## 10. Blazing fast and native: budgets

Measured values are from the release exe unless noted. Every budget has a
probe; numbers are recorded in `docs/PERF-ONE.md` (new, PERF-1).

| Metric | Seen (2026-12-21) | Budget | Probe |
| --- | --- | --- | --- |
| Cold start → window opened | **312 ms** (merged release) | ≤ 500 ms | log pair `starting (pid…` / `window opened` |
| Idle CPU, BOARD visible, no run | **1.0 s per 10 s** (≈10% of one core) — too high | ≤ 0.10 s per 10 s (≤ 1%) | `scripts/perf-windows.ps1` |
| Idle CPU, window hidden/minimized | not measured | ≤ 0.02 s per 10 s | same |
| Click → visible change | not measured | ≤ 100 ms (frame ≤ 16 ms) | same |
| Memory steady | 86–89 MB | ≤ 120 MB | process RSS |
| Binary the user runs | release `buffdeck.exe` 39.5 MB | release only | `target/release/buffdeck.exe` |
| Runtime platform | native Windows (Rust + GPUI, windows-sys); no WebView, no Electron, no WSL | unchanged | process audit |

Rules: no polling loop faster than 250 ms while idle; timers and repaints
stop when the window is hidden; the idle audit is a release blocker for M1.

## 11. Accounts: the 1–2 account flow (Freebuff signs in on both)

User direction, 2026-12-22 (this replaces the old "1 CLI + 1 Desktop"
wording; the old rule "2 live Desktop accounts are never allowed" stays):

1. **1 or 2 accounts per PC.** Not more. A 3rd sign-in is refused with a
   plain message: remove an account first.
2. **One account = one login on every available platform.** When you sign
   in, BuffDeck signs that account in on one platform, or on **both** if both
   are available. For Freebuff it signs in on both: the Freebuff CLI and the
   Freebuff Desktop app use the same account.
3. **Only one account is active at a time.** The active account is signed in
   on both platforms (CLI + Desktop).
4. **The 2nd account is held, not logged in.** When a 2nd account is added,
   BuffDeck saves its login in the private held store, signs it out of both
   platforms, and tells the user plainly: "<name> is held. It is not logged
   in. Switch to it to use it on CLI and Desktop." The UI marks it **HELD**.
5. **Switch = both platforms at once.** One action ("Switch to <name>") holds
   the current account on both platforms and restores the target on both
   platforms together: CLI login file + Desktop session. After the switch the
   active account is signed in on CLI and Desktop, and the other account is
   held. There is never a state with account A on CLI and account B on
   Desktop.
6. **What never changes:** never 2 live Desktop accounts; never 2 live CLI
   accounts; only the active account is live. Held logins are never restored
   automatically, never logged, never synced to another PC. Held storage stays
   private (0700 folders, 0600 files) under
   `<buffdeck-home>/held-accounts/account-N/` (CLI credentials file + Desktop
   session snapshot). Tests use temp homes only.

What the user sees: one accounts list; the active account has a green
**ACTIVE · CLI + DESKTOP** pill; the other (if any) has an amber **HELD · NOT
LOGGED IN** pill and one button **Switch to <name>**; adding a 2nd account
shows the held message. In the ONE app this sits in SETTINGS → Accounts (and
FLEET shows which account is active).

Today's code (gap to close, card **ACCT-1** in W3): the CLI side already holds
extra logins and swaps them on `USE THIS SLOT`; the Desktop side is read-only
today (`desktop_signed_in_emails`; `desktop_accounts_to_hold` has no caller
yet), so a Desktop switch and a paired two-platform switch do not exist yet.
This direction also replaces the old rule "BuffDeck never edits Desktop
sign-in files": for the switch, BuffDeck backs up the Desktop `state.json`
(0600, never logged), swaps the session for the two accounts, and verifies.

## 12. Rules that do not change

- Freebuff is human-started by default; automatic keys (sends, auto model
  fallback) only with `freebuff_ack` + `freebuff_automation_ack` + the named
  switch. Accounts follow §11 (at most 2 saved: 1 active on both platforms +
  1 held; switch turns both on at once; never 2 live Desktop logins). No
  account rotation beyond the held switch; no credential import; no wrappers
  or API proxies.
- freecode runs its real official CLI with the real account (unified rule);
  its training/licensing notice stays visible where relevant.
- No secret, token or cookie in logs, notes, messages or commits.
- Linux builds only at stage gates from `main` via agent2agent; WSL never
  runs the app.
- Every automatic action writes a plain-language line the user can find
  (activity feed + log + folder run file).

## 13. Open decisions (defaults chosen; veto any with one line)

| # | Decision | Default in this spec |
| --- | --- | --- |
| D1 | Takeover default | OFF; user turns on the FLEET switch; away after 10 min |
| D2 | Freebuff CLI auto model fallback | OFF until both acks + the named switch; freecode CLI ON; hosted ON |
| D3 | Free models with "May use data for AI training" | OFF until one-time consent; then allowed |
| D4 | Old screens | Behind Advanced for 2 releases, then deleted |
| D5 | Folder layout | `.agents/` (sequence, shelf, catalog) + `docs/` artifacts + `.buffdeck/` state; existing flowkit docs still read |
| D6 | Board columns | 7 + NEEDS YOU lane |
| D7 | Reviewer engine | Different engine when one is ready; else fresh context with only spec + standards + diff |
| D8 | ONE UI rollout | `Settings.one_ui` flag; default OFF during W1–W2, default ON in the M1 beta build |

## 14. Acceptance for "ONE v1" (what the user will do)

1. Open the app: **4 rail buttons**; BOARD opens; engines are already
   detected; no setup wizard.
2. Type one idea, press Enter. The agent sizes it, asks 1–5 questions,
   writes the spec; you click **Approve spec**.
3. Tickets appear; the agent implements them one by one in fresh contexts,
   runs checks, gets a second-engine review, commits; you see one activity
   line and only click **Review OK** at the end.
4. Walk away with the FLEET switch on: takeover finishes the approved
   tickets; you come back to **While you were gone**.
5. Let a CLI run out: the picker picks the next free model by itself (or the
   ticket moves to the next engine); you never pick from a model list unless
   you want to.
6. Simplicity scorecard (§4) all green; perf budgets (§10) hit; the user
   says "this is simpler" after using it for a day.
7. Accounts (§11): add a 2nd Freebuff account; the app says it is held (not
   logged in); switch to it and CLI + Desktop both use it at once; the first
   account becomes held.
