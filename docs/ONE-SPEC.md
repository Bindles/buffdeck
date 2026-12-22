# BuffDeck ONE — the simple, unified, agent-driven app

Status: **spec v3 (2026-12-22, third pass)** — v2 plus the user's follow-up:
factories in motion (a hot list from recent token use, pin up to 4, those 4
always in development), one home PC per project, and less UI (≤ 3 blocks per
screen). Ready for review; wave W0 (contracts) can start now.
Board and cards: [ONE-KANBAN.md](ONE-KANBAN.md). Core direction:
[CORE-SPEC.md](../CORE-SPEC.md). Dual-OS stages: [DUAL-OS-ROADMAP.md](DUAL-OS-ROADMAP.md).

## 1. The promise in one line

**Open BuffDeck. Start or continue a project with one click. Say what you
want. Buffy (the manager) and your Assistant run the show with a crew of free
agents. You never pick a provider to start; every model and fallback lives in
one place: TEAM. Up to 4 projects — your factories, pinned or hot from recent
token use — stay in development on their home PC.**

## 2. User direction

### 2026-12-22 (third pass — the reason for v3)

- "Start putting any tools that have incurred recent > lite token usage on a
  list to expect they want to be worked on constantly. Can also pin ur 4
  factories."
- "UI is way too complex. Abstract more stuff away."
- "Heavy tool usage to us know to keep certain projects on certain PCs: oh
  there's a screen that estimates token usage and stuff like that — use that
  to know that projects that have recently used tokens should be staying in
  motion. If 4 projects are in motion, those 4 should always be in
  development."

### 2026-12-22 (second pass — the reason for v2)

- "Make it much easier to start or continue a project."
- "It should be easy to just start or open a project, not worry about provider.
  The only time you ever worry about your agents is in one place where you set
  up all your models and fallbacks — this is mostly abstracted away (you can
  check which)."
- "It is so hard to figure out the layout / flow."
- "You should be able to have Buffy or another model — or preferably a
  free-ish limited model — manage everything, and another agent as your
  assistant. Make it easy to use and fun. Like you have a real team: fun +
  productive overall."

### 2026-12-22 (first pass — the anchors of v1)

- "it should be at LEAST 60% simpler, while remaining intuitive and elegant."
- "anything that can be abstracted away should be, allowing me to focus on DEV."
- "run them all as one unified app, blazing fast and native. with agent behind
  the wheel. takeover when im gone. i dont have to know about much of it."
- "make sure these concepts show strongly, VERY STRONGLY INTERTWINED"
  (the two reference videos, §3).
- "when u run out in freebuff terminal it tells u to pick another model … can
  we automate this so it never actually runs out" (§8).
- New account flow (§11): 1–2 accounts per PC; a login goes to one platform or
  both if available; Freebuff logs in on both; a 2nd account is **held** and
  the user is told; switching turns both on at once.
- Standing rules: native Windows first, Linux built only at stage gates from
  `main` via agent2agent; WSL is the Linux test runner only; Freebuff stays
  human-started and gated; no wrappers, proxies or credential import; no
  secrets in logs, notes or commits.

## 3. The two talks, distilled — and where each shows in ONE

### Talk A — Matt Pocock, "A complete AI coding workflow, end-to-end"

<https://www.youtube.com/watch?v=M6mYodf0dJM> (mattpocock/skills).

| Concept from the talk | What it says | Where it shows in ONE (visible, not buried) |
| --- | --- | --- |
| `grill with docs` | The agent interviews you until the problem is clear, and writes what it learns into project docs | First move on any idea: card enters **GRILLING**; Buffy asks 1–5 questions; answers go to `docs/specs/NNN-*.md` + `docs/adr/` |
| Idea → ship, sized | Small change: implement now. Multi-session change: spec, then tickets. `Ask Matt` / the workflow guide picks the step | **Buffy** sizes the idea: **Quick fix** or **Plan** (grill → spec → tickets) or **Prototype**; the PROJECT ribbon shows where you are |
| "The spec is the destination … tickets describe how to get there" | Two artefacts, two jobs | **SPEC** and **TICKETS** columns; the user approves the spec once, not the tickets |
| Ticket = one smart zone, fresh context | Each ticket fits one context window; clear context between tickets | One ticket = one run card = a **fresh agent context**; no long dead chat; the folder is the memory |
| Two-axis review | Review against the original spec AND the project's standards docs; a different agent reviews | **REVIEW** gate: one crew member writes, another (or a fresh context) checks **Spec** and **Standards** before **DONE**; notes are files in `docs/reviews/` |
| Prototype detour | When a question needs a runnable answer | **PROTOTYPE** action on a grilling card; result under `docs/prototypes/` |
| ADRs, `context.md`, issue tracker | Decisions and context live in the repo; tickets are tracked | `context.md` + `docs/adr/` in the folder; the board IS the issue tracker (tickets are files) |

### Talk B — Jake Van Clief, "Stop Building AI Agents. One Folder…"

<https://www.youtube.com/watch?v=KLRIjQHptxo> (the 12:52 point is
<https://www.youtube.com/watch?v=KLRIjQHptxo&t=772s>).

| Concept from the talk | What it says | Where it shows in ONE (visible, not buried) |
| --- | --- | --- |
| "You don't want the prompts to go to the model, you want the model to navigate the prompts" | Stop hard-coding which prompt goes where; let the model read the folder | BuffDeck stops injecting hard-coded step prompts. The project has `.agents/sequence/`, `.agents/shelf/`, `.agents/catalog/`; every crew member reads the map and opens what it needs |
| `AGENTS.md` is a map, never a wall | The entry file stays short and points to everything else | `AGENTS.md` hard cap **60 lines**, generated and checked by BuffDeck |
| ICM: sequence, shelf, catalog, walk test | Files as the system: steps in order, knowledge on a shelf, a catalog of when to open what; a cold reader must orient, act and report status from the files alone | Folder layout in §7; product test `walktest`: a fresh reader must answer "where do I start, what is next, what state is each ticket in, where is the evidence" |
| "Software factory" folder, shared | One shared folder runs the work; people and models read and write it | A project is a **factory**. Up to 4 factories are in motion (§5.7); git syncs the folder; one home PC runs it; board state is derived from files |
| Model navigates; connectors, not custom agents | Prefer the folder + the real tool over a stack of custom agents | One generic crew layer wraps the official CLIs; no per-provider UI in the app |
| Human judgment and taste matter | More agents do not replace the person's opinion at key moments | Explicit gates: grill answers, spec approval, review taste, push. Buffy queues these; she never invents the user's opinion |
| Augmenting human intellect (Engelbart) | The tool should amplify the person, not add chores | Everything mechanical is hidden: 4 screens, 1 primary button per screen, 1 composer, 1 team page |

### How the two talks are intertwined (one loop, not two features)

```
              what do you want to build?  (HOME: Start / Open / Continue)
                     │
          ┌──────────▼──────────┐
          │  Buffy  (Talk A)    │  sizes it: quick fix | plan (grill→spec→tickets) | prototype
          │  + Assistant        │  Assistant explains, starts/opens projects, drafts cards
          └──────────┬──────────┘
                     │ reads/writes only files
   ┌─────────────────▼──────────────────────┐
   │        PROJECT FOLDER (Talk B)         │   AGENTS.md map (≤60 lines)
   │  .agents/{sequence,shelf,catalog}      │   context.md shelf
   │  docs/{specs,tickets,adr,reviews}      │   .buffdeck/runs (evidence)
   └─────────────────┬──────────────────────┘
                     │ the model navigates the prompts; Buffy picks the crew
   ┌─────────────────▼──────────────────────┐
   │  TEAM (the only place models live)     │   Buffy = manager (free-first model or rules)
   │  Buffy · Assistant · Crew (engines)    │   Assistant = helper (free-first model)
   │  one engine behind: freebuff →         │   auto model fallback (§8): never dead-ends
   │  freecode → providers → hosted         │   on "run out"
   └─────────────────┬──────────────────────┘
                     │ every stage is a column on the PROJECT board
   INBOX → GRILLING → SPEC → TICKETS → BUILDING → REVIEW → DONE   (+ NEEDS YOU lane)
                     │
          ┌──────────▼──────────┐
          │  THE PERSON (gates) │  answers · spec OK · review taste · push
          │  TAKEOVER (away)    │  Buffy continues approved tickets, queues gates
          └─────────────────────┘
```

The loop (Talk A) runs ON the folder (Talk B). The board is a view of the
folder. **Buffy** is the manager who runs the loop. The **Assistant** is the
helper who talks to you on HOME. The crew are the engines. Neither talk is a
separate screen or a card: they are the app.

## 4. The 60% simplicity contract (measurable)

"60% simpler" is a budget, not a slogan. Every number has a check.

| Dimension | Today (2026-12-22, counted) | ONE v2 target | How it is checked |
| --- | --- | --- | --- |
| Destinations on the rail | **11** (7 primary + 4 under MORE) | **4**: HOME, PROJECT, TEAM, SETTINGS | `Nav::ONE.len() == 4`; old keys only through Ctrl+K |
| Screen destinations ever shown by default | 11 | 4 | UI audit / e2e |
| Screens with model/provider choices | many (CONFIG providers, WORKBENCH, DECK, providers screen, workflow pills, presets) | **1** (TEAM); elsewhere ≤ 1 read-only chip "who is working" | e2e `one-team-only` |
| Primary buttons per screen | not defined | **exactly 1** on HOME, PROJECT, TEAM, SETTINGS | e2e `one-primary-button` |
| Steps to start a project | pick project, pick folder, worry about providers, pick workflow, open a chat | **Start → type one sentence → Go** (no provider question) | e2e `one-start` |
| Clicks to continue | open app, find project, find the right screen, find the right tab | **1** (HOME → Continue) | e2e `one-home` |
| Projects kept in motion | **0** (nothing runs unless you drive it) | **4 factory slots**, filled by pinned projects (≤ 4) + hot projects (recent use > lite tokens, §5.7); each ready factory has a ticket BUILDING or queued; extra hot projects wait on Next up | e2e `one-factories` |
| Where a project runs | not defined (open the folder on whichever PC) | **1 home PC per factory** (auto: the PC with the most recent token use); never 2 PCs on one factory | e2e `one-home-pc` |
| Blocks on a screen by default | not defined (dashboards of cards and tabs) | **≤ 3**; extra panels only when needed (work pane after a card is selected, digest after an away trip, consent only when required) | screen audit |
| Engine kinds the user must know | 4 (Freebuff CLI, freecode CLI, hosted helper, provider slots 0–7) + aliases + presets | **0** (crew rows on TEAM, optional to look) | TEAM screen audit |
| Terminal tabs to manage | 9 (8 provider slots + freecode) | **0** (one work pane; raw terminal behind "Show terminal") | e2e |
| FLOWKIT buttons to run | 10 | **0** (Buffy runs steps) | e2e |
| Palette actions in default use | 50 | **≤ 12** visible; rest under Advanced | palette audit |
| Settings fields the user sees by default | 45 settings fields across CONFIG | **≤ 8 controls** (4 rows); rest under **Advanced** | default SETTINGS screen audit |
| Inputs/forms with fixed ids | 76 | not removed in v3 (hidden, not deleted) | `INPUT_IDS` stays 76 |
| Concepts the user must hold in mind | ~15 (slot, alias, preset, ack, handoff, lane, queue, dry-run, brain, night, a2a, mesh, fleet, stats, prompts) | **6**: Project (Factory), Idea/Ticket, Buffy (manager), Assistant, Team (crew), Takeover | `ONE-GUIDE.md` glossary (6 entries) |
| Files the user must know | many | **2** (`AGENTS.md`, `context.md`); everything else is the model's job | `ONE-GUIDE.md` |

Removal plan: old screens (DECK, CODE, AGENTS, HISTORY, MORE, STATS, MESSAGES,
PROMPTS, VISUAL, WORKBENCH grid) stay reachable through **Advanced** and
Ctrl+K for two releases; a deprecation note names each screen's replacement.
They are deleted in W5 after the user signs off. Model/provider settings move
to TEAM in one place; no duplicate model controls stay in SETTINGS.

## 5. What the user sees: 4 screens, one job each

**The layout rule:** each screen answers one question. Each screen has ONE
primary button. Model and provider words appear only on TEAM (plus a small
read-only "who is working" chip you can click to open TEAM).

**Less on screen (v3):** each screen shows at most **3 blocks** by default.
Extra panels appear only when needed: the work pane after you select a card,
the digest after an away trip, fallback switches after you open a crew row, a
consent prompt only when a model needs it. No stats, counts or IDs on default
screens. Everything else is one click away under `…` or **Advanced**.

### 5.1 HOME — "What do I do now?" (default screen)

- **Continue `<last project>`**: one big card with the single next action,
  written in plain words: `Answer 2 questions`, `Approve the spec`,
  `Building ticket 2 of 5 — watch`, `Review the finished work`, `All done`.
  One click opens PROJECT at that spot. This is the 1-click continue.
- **Start a new project**: one box, `What do you want to build?`, an optional
  name, and a folder (default `~/Projects/<name>`). Press **Go**. BuffDeck
  creates the folder and the brain files, adds the first card from your
  sentence, and starts the first step. **No provider, model, engine or
  workflow question.** The crew is picked silently (TEAM settings, free first).
- **Open a project**: `Choose folder…` or any row in **Factories in motion**
  below. An existing folder gets the brain files added if missing (nothing is
  overwritten); the board is built from its docs/tickets/specs; old Flowkit
  docs still read.
- **Factories in motion** (4 slots; §5.7): one compact row per slot — project
  name, state (`Building ticket 2 of 5`, `Queued`, `Needs you: 1 question`,
  `Waiting`), a **pin** toggle, and a home PC chip (`this PC` or `Runs on
  <PC>`). Below: one line `+N next up` (opens the rest of the hot list) and
  `Start a new project`. The 4 slots come first (pinned, then hottest); this
  area replaces the old recent list, so it is not a new screen.
- **Assistant panel**: your helper, always on HOME (and one click away on
  PROJECT). You can type plain words: "start a project for my todo app",
  "what happened while I was away?", "what does this step mean?", "make a
  card for dark mode", "open the last project". The Assistant can: start or
  open a project, add an idea card, explain any step or file, open a screen,
  summarize the digest. It cannot edit code or change a spec; it hands work
  to Buffy.
- **First run**: no wizard. The Assistant says one line: what is ready and
  what it will use ("Free models are ready. Buffy will manage; I will help.").
  If nothing is ready, one button **Set up agents** opens TEAM; hosted free
  models can start right away. The user never has to pass a setup gate to
  open or continue a project.
- The recent list and the last project come from Settings (`last_cwd`,
  project index); no new account or provider is needed to read them.

### 5.2 PROJECT — "What is happening, and what do I do next?" (board + work in one screen)

- Top: project name, one small **pin** toggle, a home PC chip (`Runs on
  <PC>`), and a plain **flow ribbon**: `1 Idea → 2 Plan → 3 Build → 4
  Review → Done`. The current step is lit. The one primary button on this
  screen is the next action of the whole project (`Answer questions`,
  `Approve spec`, `Start building`, `Review & finish`), the same action HOME
  shows on Continue.
- Board: `INBOX · GRILLING · SPEC · TICKETS · BUILDING · REVIEW · DONE`, with
  a pinned **NEEDS YOU** lane. A card shows: title, column, a "who is
  working" chip, one-line status, elapsed time, and a `NEEDS YOU` mark.
- Work pane (hidden until a card is selected): the live agent on that ticket —
  chat/terminal, `Files`, `Diff`, `Checks`, `Review`, `Stop`, `Take over`
  (you type directly to the agent; takeover pauses while you do), and `Show
  terminal` for the raw official CLI. This merges the old WORKBENCH, DECK
  grid, CODE tabs and ALL ENGINES into one place.
- Composer: one box, `What do you want to change?` + `Go`; the mode chip
  `Auto` (default) / `Plan` / `Ask` sits inside the box menu. `Plan` stops
  after the spec is approved; `Ask` is chat only.
- `Why?` (one sentence from the Assistant) and `Lint folder` (walk test in
  plain words) sit in one `…` menu, not on the board.
- No model or provider controls here. The only "who" hint is a read-only
  chip ("Buffy assigned this to a free worker"); clicking it opens TEAM.

### 5.3 TEAM — "Who is on my team, and which models do they use?" (the ONLY place for agents, models and fallbacks)

- **Buffy — Manager**: "Buffy runs the project: she picks the next step,
  puts tickets in the right hands, checks the reviews, and moves to a free
  model when one runs out." Row shows: model picker (`Auto — free first`
  default; or any available model, a free-ish limited model is fine;
  `Built-in rules (no model)` as a zero-cost choice), an ordered fallback
  list, status (`Ready` / `Working` / `Cooling` / `Limit`), and the switch
  **Takeover when I'm away** with `Away after [10] min`.
- **Assistant — Your helper**: "The Assistant answers your questions, starts
  and opens projects, explains what happened, and makes cards from your
  notes." Row shows: model picker (`Auto — free first` default; pick another
  model if you like — it should differ from Buffy's when one is ready), a
  fallback list, status.
- **Crew & factories — Who builds**: one row per engine (freecode, Freebuff
  CLI, free providers, hosted free models) with state `Ready` / `Working` /
  `Cooling` / `Limit` / `Unknown`, the active account line, and an on/off
  switch. Opening a row shows its fallback switches: auto model fallback
  (never picks a `Paid plan`; a training-notice model asks for consent once),
  engine re-queue when every free model of one engine is out, and — for the
  Freebuff row only — the switch that lets Buffy type keys into the Freebuff
  CLI (still needs both Freebuff acks; default OFF). At the bottom of this
  block: one line **Keep 4 factories in motion** with a switch (default ON),
  the rule in plain words ("Projects that used more than lite tokens in the
  last 3 days join automatically; pin any project to keep it"), and the list
  of home PCs. Buffy assigns each ticket from this list; the two-axis review
  always uses a different crew member when one is ready. Slot numbers,
  aliases and acks are folded under `Advanced` and never appear here by
  default.
- **While you were gone** (only when a digest exists): the digest card (done,
  commits, waiting items, `Retry` / `Discard` / `Keep going`).
- One live line at the top: "Buffy: ticket 3 is with freecode; review by
  hosted. 2 waiting for you."
- This screen is the single source of truth for model choices. Choices are
  per PC (`Settings`), never in the project folder. SETTINGS has no model
  controls (only a link "Models and agents live on TEAM").

### 5.4 SETTINGS — "Accounts and the few things I own"

- Default view = 4 rows: **Accounts** (the 1–2 account flow: active on both
  platforms / held, switch both at once), **Privacy & consent** (freecode
  terms reminder, the consent summary; switches themselves live on TEAM),
  **Appearance**, **Advanced** (old CONFIG rows, devices, backup, old
  screens). Plus one search box `Find a setting`. ≤ 8 controls visible; one
  primary button is `Advanced` (open/close) — the rest are switches/links.

### 5.5 What is abstracted away (and never shown by default)

Provider slots and aliases, workflow presets, fair-use acknowledgements
(asked once when needed, inline on TEAM), handoff queues (become NEEDS YOU
cards), prompt queues and recovery (become the activity line), uptime cards
(become Crew rows on TEAM), ALL ENGINES (becomes the 4 factory slots on
HOME), the hosted roster (becomes Crew rows and "Ask any model" on TEAM),
flowkit step buttons (become Buffy + the ribbon), device/fleet lists (become
the home PC chip on a factory), and the MESSAGES / PROMPTS / HISTORY / STATS
screens. **STATS is no longer a destination**: its token estimate becomes the
hot list behind the 4 factory slots (§5.7); its charts stay under Advanced.

### 5.6 The team: roles, models and rules

| Who | Job | Default model | May do | Never does |
| --- | --- | --- | --- | --- |
| **Buffy** (manager) | Runs the loop: sizes ideas, assigns tickets to the crew, runs reviews, handles fallbacks, drives takeover | `Auto — free first` (a free-ish limited model is fine; `Built-in rules` = no model) | Pick the next step, assign tickets, move models when one runs out, continue approved tickets while you are away, write the digest | Change a spec, answer grill questions for you, pick a Paid plan, enable engines or acks, touch accounts/secrets |
| **Assistant** (helper) | Talks to you in plain words on HOME; makes the app easy | `Auto — free first`; a different model from Buffy when one is ready | Start/open a project, add an idea card, explain a step or file, open a screen, summarize what happened | Edit code, change specs, assign tickets, use a terminal |
| **Crew** (engines) | Do the actual coding work | Free first: freecode, Freebuff CLI (gated), free providers, hosted free models | Build tickets in fresh contexts, run checks, write reviews | Act on their own outside the board |

- The **flow is always shown in three places only**: HOME's Continue card
  ("what next"), PROJECT's ribbon (where am I), and the primary button (do
  it). Nothing else needs to be learned.
- **Factories keep the team busy**: up to 4 projects in motion at once
  (pinned or hot); Buffy gives each one a ready ticket, round-robin, and
  never lets a runnable slot sit idle while a ready ticket exists (§5.7).
- **Fun but calm**: team cards with names and one-line roles; live activity
  in short present-tense lines; a small win line when a ticket or a project
  finishes ("Ticket 3 of 5 done — review passed"). No confetti, no noise, no
  emoji walls. The "While you were gone" digest reads like a short standup
  note from Buffy.
- **Free-ish by default**: both Buffy and the Assistant prefer the app's free
  models and free gateways; if no model is free or ready, Buffy falls back to
  `Built-in rules` (the flow still works) and the Assistant says so plainly.

### 5.7 Factories in motion: hot list, 4 slots, home PC

A **factory** is a project that stays in development. The app keeps **4
factory slots**. A slot is filled by a **pinned** project (you pin it, up to
4) or a **hot** project (it used more than lite tokens recently). The user
sees this as one strip on HOME; there is no new screen and no new word to
learn beyond "factory".

**Where the numbers come from (no new measuring).** The token estimate that
the old STATS screen already shows (`stats::compute_stats`: per-project
`projects_rank`, and `ChatSummary.prompt_tokens` + `updated_at` per
`project_root`) is the source. Other paired PCs add a coarse signal from the
fleet snapshot (`MachineSnapshot`: account `today_tokens` + `project`,
`desktop.active_project`). Desktop chats show 0 local tokens and never make a
project hot on their own.

**Hot list (new `src/factory.rs`, FACT-1).**
- Defaults: window **72 h**, lite threshold **50,000** estimated prompt
  tokens. A project is **hot** when the chats updated in the window sum to
  more than `LITE_TOKENS`; it leaves the list when its window use drops to
  lite or below. A project at or below the threshold is **cold**.
- `hot_projects(uses, pins, now)` returns every hot project plus every pinned
  project, hottest first (tokens, then last use). Pins are added even when
  cold: a pin is a promise that the factory keeps its slot.
- **Pin up to 4** (`toggle_pin`): the 5th pin is refused with a plain
  message: "4 factories max — unpin one first." Pins live in
  `Settings.factory_pins` (per PC, never in the project folder).
- **4 slots** (`factory_slots`): pinned projects first (in pin order), then
  the hottest projects, up to 4. Any other hot project is **Next up**, shown
  as `+N next up` on HOME and worked when a slot is not in motion.
- Slot state, from the project's board and `team::project_next`: `Building`
  (a ticket is in BUILDING or REVIEW), `Queued` (a ready ticket exists),
  `NeedsYou` (the board needs you and nothing is building), `Waiting` (no
  ready ticket), `Empty`.

**Always in development.** While the app is open and the user is present
(the normal Auto mode), Buffy keeps every runnable factory moving:
- one live run per factory, **4 runs max** (parallel cap 4), round-robin over
  runnable slots so no factory starves;
- when a ticket finishes, the next ready ticket of that factory starts in
  the same tick cycle; no runnable slot sits idle while a ready ticket
  exists in any factory;
- a factory at a gate (`Needs you`) does not block the others: Buffy starts
  the next ready ticket, or the next Next-up factory, in the free run;
- gates, Freebuff acks, paid-model bans and the account rules are unchanged;
  a factory never answers a gate for the user;
- **Away:** motion stops starting new runs when the user is away, unless
  **Takeover when I'm away** is ON (D1, default OFF; §9). With takeover ON,
  Buffy keeps the same 4 slots moving while away;
- **Off switch:** TEAM → Crew & factories → **Keep 4 factories in motion**
  (`Settings.factories_in_motion`, default ON). OFF = the board only (the old
  manual way).

**Home PC (keep the right project on the right PC).**
- Each factory has exactly **one home PC**. Default: the PC with the most
  recent token use for that project (local token estimate first; peer fleet
  snapshot for other PCs); a pinned project with no token history defaults
  to this PC. The user can change it on the factory row or PROJECT header
  (`Settings.factory_home_pc`: project root → PC name).
- Buffy starts runs for a factory **only on its home PC**. Another paired PC
  shows the factory as `Runs on <PC>` and cannot start it. A per-factory
  lease (signed fleet call, renewed every tick) guarantees that two PCs
  never run the same factory at once; the lease ends when the run ends.
- The folder stays portable: git syncs it. The home PC is a placement rule,
  not a file in the project.

## 6. Unified engine layer ("run them all as one app")

New `src/engine.rs` is the only code that knows about engines. The user sees
the word **Crew** on TEAM; nothing else in the app names an engine.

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
  `freebuff_ack && freebuff_automation_ack` and the TEAM switch allows it;
  otherwise Freebuff is listed as "manual" in Crew and the order skips it.
- Motion (§5.7) runs `order_for` once per runnable factory (max 4 runs, one
  per factory) and only on the factory's home PC.

## 7. Folder-first brain (the contract with Talk B)

Every project gets this layout. BuffDeck writes only `AGENTS.md`,
`context.md`, `docs/{adr,specs,tickets,reviews,retros,prototypes}/`,
`.agents/` and `.buffdeck/`. Code edits are the crew's job, per ticket.
Model choices are per PC (`Settings`), never in the project folder.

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

1. **Files are the source of truth.** The board is derived; deleting
   `.buffdeck/board.json` loses nothing.
2. **The map stays small.** `AGENTS.md` > 60 lines fails the walk test.
3. **Walk test** (`folder::walktest`): a cold reader with only the folder
   must answer: where do I start; what is the next step; what is each
   ticket's stage; where is the acceptance and the evidence. BuffDeck runs it
   on `Lint folder` (PROJECT) and in unit tests + CLI
   (`buffdeck-msg one walktest <dir>`).
4. **The model navigates the prompts.** Step instructions live in
   `.agents/`; Buffy passes only the map path and the ticket. No hard-coded
   prompt text per step in UI code (flowkit becomes the seed for `.agents/`;
   `flowkit/` stays as the standalone kit).
5. **Shared factory, one home PC.** Git syncs the folder; each factory has
   one home PC that runs its crew (§5.7), so another PC's crew never runs the
   same factory at the same time; the Linux stage build reads the same layout.
6. **Opening an old project** adds missing brain files and never overwrites
   a user file; existing `docs/specs`, `docs/tickets` and Flowkit files are
   read as they are.

## 8. Never run out: auto model fallback from the "choose model" picker

The user screenshot (Freebuff CLI terminal after a limit) shows:
`working… choose model · Enter select · Esc cancel`, paid options on top
(`Claude Haiku 5.5 · Paid plan`, `Muse Ember · Paid plan`, `GPT-6.1 Terra ·
Paid plan`), then `STANDARD · Free and low-cost models` (`DeepSeek V4.1 Flash
Efficient`, `> Beam 1.0` selected, `Nemotron 3.5 Lightning`, `Flint 1.1`,
`Glyph Cluster`), and the footer `Beam 1.0 · ~/Work · /model to change`.

**Answer: yes, this can be automated.** Two layers make "run out" a
non-event for the user. All switches live on TEAM.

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
    off → `Stop` and show one prompt on TEAM: "Free models may use data for
    AI training. Allow auto-pick?" [Allow] [No]. Consent is saved once.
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
    Settings.auto_model_fallback` (default **OFF**; the TEAM switch text says
    it types keys into the Freebuff CLI).
  - Hosted/own free models: allowed (free catalog only).
  - Provider CLIs: only when that provider slot is already enabled and the
    user turned auto-fallback on for it (TEAM → Crew → Advanced).
- **Honesty:** the picker only appears when the CLI offers it. If the CLI
  shows a plain limit message instead, Layer 2 handles it. No automation can
  create quota; it can only use the next free option.

### Layer 2 — engine fallback (Buffy, `src/engine.rs` + `src/team.rs` + `src/one/plan.rs`)

- When an engine's free capacity is gone (picker has no free row, or Crew
  state is `Limit`), Buffy re-queues the current ticket to the next crew
  member in `engine::order_for`, with the same folder (the folder is the
  memory, so a fresh context loses nothing). The card shows `moved to
  freecode (freebuff limit)`. Freebuff is skipped unless its gates are on.
- When every free crew member is out: the ticket moves to **NEEDS YOU** with
  the reset time when known, Buffy pauses, and the digest says so.

## 9. Agent behind the wheel + "takeover when I'm gone"

`src/one/plan.rs` (step planner) + `src/team.rs` (roles, model picks, next
action) + `src/takeover.rs` (presence and driving).

- **Step machine per ticket** (Talk A): `Guide → Grill → Spec → Tickets →
  Implement → Checks → Review → Done`; `QuickFix` skips to `Implement`.
  Two-axis review writes `docs/reviews/NNN-*.md` with a `SPEC` axis and a
  `STANDARDS` axis and passes only if both pass. Every transition writes the
  ticket file (`stage:`), a run file (`.buffdeck/runs/<id>.md`) and a board
  cache refresh.
- **Gates** the team cannot pass alone: grill answers, spec approval, review
  taste verdict, push outside the standing commit/push rule, anything that
  changes settings/accounts/secrets. An unanswered gate = the card sits in
  NEEDS YOU; Buffy continues other approved tickets.
- **Presence:** last key/mouse in the BuffDeck window + OS idle time
  (Windows `GetLastInputInfo`; Linux idle in the desktop session) +
  window hidden/minimized. `Away` when there is no input for
  `Settings.takeover_after_min` (default 10) or after the `Take over now`
  button.
- **Takeover** (`Settings.takeover_enabled`, default OFF; the TEAM switch):
  - May: continue tickets whose spec is approved (TICKETS/BUILDING/REVIEW),
    retry a failed check up to 3 attempts, move tickets between stages,
    commit locally, push per the standing request, write the morning digest.
  - May not: change a spec, answer grill questions, enable engines or acks,
    pick paid models, use engines with gates off (Freebuff unless both acks
    + the TEAM switch), touch accounts or secrets, start work not on the
    board.
  - Caps: 6 hours max (`NIGHT_MAX_MS` reused), 4 runs max (one per factory
    slot, §5.7), stop after 2 identical failures and move the card to NEEDS
    YOU, stop on any gate.
  - Evidence: every run appends `.buffdeck/runs/<id>.md`; on return the
    digest is written to `.buffdeck/takeover.md` and shown on TEAM.
- **When the user comes back** (any input, or the window regains focus):
  takeover pauses at once. HOME shows a one-line banner **While you were
  gone** with the count ("3 tickets done, 1 needs your answer") → one click
  opens the digest card on TEAM. `Retry` / `Discard` / `Keep going` are
  there; **Keep going** resumes driving.

## 10. Blazing fast and native: budgets

Measured values are from the release exe unless noted. Every budget has a
probe; numbers are recorded in `docs/PERF-ONE.md` (new, PERF-1).

| Metric | Seen (2026-12-21) | Budget | Probe |
| --- | --- | --- | --- |
| Cold start → window opened | **312 ms** (merged release) | ≤ 500 ms | log pair `starting (pid…` / `window opened` |
| Idle CPU, HOME or PROJECT visible, no run | **1.0 s per 10 s** (≈10% of one core) — too high | ≤ 0.10 s per 10 s (≤ 1%) | `scripts/perf-windows.ps1` |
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

What the user sees: one accounts list in **SETTINGS → Accounts**; the active
account has a green **ACTIVE · CLI + DESKTOP** pill; the other (if any) has an
amber **HELD · NOT LOGGED IN** pill and one button **Switch to <name>**; adding
a 2nd account shows the held message. TEAM shows one line: which account is
active.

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
  (activity feed, log, folder run file).
- The team prefers free models; Buffy's and the Assistant's model choices are
  replaceable and never hard-coded; no action of Buffy, the Assistant or the
  crew can spend money.

## 13. Open decisions (defaults chosen; veto any with one line)

| # | Decision | Default in this spec |
| --- | --- | --- |
| D1 | Takeover default | OFF; user turns on the TEAM switch; away after 10 min |
| D2 | Freebuff CLI auto model fallback | OFF until both acks + the TEAM switch; freecode CLI ON; hosted ON |
| D3 | Free models with "May use data for AI training" | OFF until one-time consent; then allowed |
| D4 | Old screens | Behind Advanced for 2 releases, then deleted |
| D5 | Folder layout | `.agents/` (sequence, shelf, catalog) + `docs/` artifacts + `.buffdeck/` state; existing flowkit docs still read |
| D6 | Board columns | 7 + NEEDS YOU lane |
| D7 | Reviewer engine | Different crew member when one is ready; else fresh context with only spec + standards + diff |
| D8 | ONE UI rollout | `Settings.one_ui` flag; default OFF during W1–W2, default ON in the M1 beta build |
| D9 | Four screens | HOME (default), PROJECT, TEAM, SETTINGS |
| D10 | Buffy (manager) default model | `Auto — free first`; `Built-in rules (no model)` if nothing is free; her model and fallbacks are set on TEAM only |
| D11 | Assistant default model | `Auto — free first`, a different model from Buffy when one is ready; set on TEAM only |
| D12 | Hot list + 4 factory slots | Window 72 h; lite = 50,000 estimated prompt tokens; up to 4 pins (5th refused); slots = pinned first, then hottest; rest on Next up |
| D13 | Factories in motion | ON while present (up to 4 runs, one per factory, round-robin); away only with the Takeover switch (D1); TEAM switch to turn motion off; gates and Freebuff acks unchanged |
| D14 | Home PC | One per factory; auto = PC with the most recent token use; pinned/cold defaults to this PC; changeable; second PC shows `Runs on <PC>` and cannot start it |

## 14. Acceptance for "ONE v3" (what the user will do)

1. Open the app: **4 rail buttons** (HOME, PROJECT, TEAM, SETTINGS); HOME
   shows **Start a new project**, **Open a project**, and **Continue** when a
   project exists. No setup wizard, no provider question.
2. Start: click **Start a new project**, type one sentence, press Go. The
   folder and first card appear and the first step starts; the provider was
   never asked. Open: pick a recent project or a folder; its board appears
   from the files. Continue: one click on the HOME card.
3. PROJECT shows the ribbon `Idea → Plan → Build → Review → Done`, one
   primary button, the board, and the work pane for the selected card (the
   pane stays hidden until a card is picked). You always know the next step.
4. **Factories in motion:** HOME shows up to 4 factory slots with state, pin
   and home PC chip. Use more than 4 projects so that at least 5 used recent
   tokens: the hottest 4 are in the slots and in development (a ticket
   BUILDING each, or the next step running); the rest show as `+N next up`.
   `one-factories` check passes.
5. **Pin + home PC:** pin a cold project; it takes a slot and stays. The 5th
   pin is refused with the plain message. Each factory shows one home PC; a
   second paired PC shows `Runs on <PC>` and does not start it.
   `one-home-pc` check passes.
6. The agent sizes the idea, asks 1–5 questions, writes the spec; you click
   **Approve spec**. Tickets appear; the crew builds them in fresh contexts,
   checks run, a second crew member reviews, the work commits; you click
   **Review OK**. One activity line; no logs to read.
7. TEAM is the only place with agents, models and fallbacks: Buffy (manager)
   and the Assistant are free-first and can be pinned to other models; Crew
   rows show readiness; fallback switches and the training consent live here.
   Elsewhere you never choose a provider.
8. Walk away with the TEAM switch on: Buffy (takeover) finishes the approved
   tickets; you come back to **While you were gone** on HOME and the digest
   on TEAM.
9. Let a CLI run out: the picker picks the next free model by itself, or
   Buffy moves the ticket to the next crew member; you never pick from a
   model list unless you want to.
10. Accounts: add a 2nd Freebuff account; the app says it is held (not logged
   in); switch to it and CLI + Desktop both use it at once; the first account
   becomes held.
11. Verdict: the user says "this is simpler; I can focus on DEV — and it feels
   like a real team, and my 4 factories keep moving".
12. Simplicity scorecard (§4) all green; perf budgets (§10) hit.
