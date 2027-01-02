# BuffDeck ONE — the simple, unified, agent-driven app

**2 January 2027 · Folded agent view** — The Python agent view is now the native `AGENTS` screen beside HOME (`src/agent_drive.rs`, `src/views_one/agent_drive.rs`). It keeps the ONE shell, rail, header and Midnight cards, and reads BuffDeck's own data and control doors: needs queue on top (exact question, waited time, options and typed reply), counts that never show unknown as zero, one card per PC with one PC line and one row per agent with its last line, stale rows with `last seen`, and inline detail with send, answer and two-step stop. A missing source shows Unknown or an honest closed/empty note. The first snapshot opens in under a second. Debug hook: `BUFFDECK_DEV_AGENT_VIEW=1`. The old page on port 8797 is left as-is. Before and after pictures: `docs/screens/agentview-fold/`. The look pass can start.

**31 December · [Product finish and Lead Buffy handoff](BUFFDECK-FINISH.md)** — C1–C3 implemented (Midnight, Buffy shortcut, current activity). Lead Buffy starts D1. History, routing and review remain planned.

**31 December 2026 · Dashboard** Read dashboard.json schema 1 for display. Unknown counts and missing history are null. A shared recommendation requires a reply path, explicit assistance and a unique matching choice. Alex sends replies. [Data formats](LOOK.md#shared-dashboard).


### 31 December 2026 · Astra presentation update

This section supersedes earlier layout defaults. New profiles start on ONE Home in Midnight. Explicit saved preferences still apply. Home starts with the live PC board, agent totals and project tiles. Board remains the selected folder’s project workflow. The seven destinations share a rail, title bar, surfaces and control treatment. Advanced tools remain reachable from Settings and the project workbench. The code visualization card is outside this change.

Use trusted live CPU for workload, keep stale or missing readings unknown, and display the existing leader flag separately. Agents groups the full published roster by PC and charts local completion hours. The wide status line can identify a speaking channel. Needs you keeps queue order, identifies each decision group and explains the selected question inline. The Retry suggestion is presentation only. Existing keys, permissions, source files, dispatch, transport and control commands are unchanged.

See the [design guide and wording](LOOK.md) and [picture comparison](screens/astra/index.html) for layout, fallback states and sample data limits.

Status: **spec v5 (2026-12-22, fifth pass)** — v4 plus the user's follow-up:
the app must sustain free APIs so the user never worries about running out;
control other PCs with one click; never overwhelm the user with the number
of projects; make the start obvious (one box, one button — no "how do I
start a project?"); and give the project directory itself much more power
(the directory is the unit of work: start, run, move, archive, usage).
Everything in v4 stays: directory = source of truth, one thin slice first,
lead + companion + two fallbacks, reasoning only if it pays.
Defaults D1–D18 are **approved** (N1, 2026-12-22). Slice S0 contracts +
fixtures are on `main`. **START-1 + CALM-1 are built (2026-12-22):** the ONE
layout is the **default** (`one_ui` default ON; old screens behind SETTINGS →
Advanced), HOME opens on the `What do you want to build?` box with **Start**
(creates `~/Projects/<slug>`, brain files, card 001 in GRILLING) and shows at
most 4 projects from `Settings.known_dirs` plus one search line. Tests 819/0/7.
**v6.1 vision pass (2026-12-22):** every worker works together as one team;
the directory is the one source of truth; simple, elegant, 1970s Unix style;
full featured without cluttering the stage — one simple elegant loop in a
crowded area is fine for now. Built in VISION-1: new **Unix 1970s** theme
(phosphor green/amber on near-black, now the default), square flat ONE
panels with `-- TITLE --` bars, `[STATE]` tags, `$` prompts and `->` steps,
inverse video on the current loop step; BOARD shows one `DIR` line and one
`TEAM` line (Buffy leads, lead builds, companion reviews and backs up,
fallbacks ready); TEAM shows a ONE TEAM table with every worker's job. Tests
832/0/7.

**v6 correction (2026-12-22, sixth pass):** the old screens are the
**default** again (`Settings.one_ui` default OFF). All old features stay. The
new core features sit up front: a bright **ONE** button in the top bar opens
the 4-button layout from any old screen, and the ONE screens are full, not
stubs — HOME = start box + up to 4 factories (pin, status, this PC) + search
line + Assistant panel (`oneask`); BOARD = flow ribbon, one main next-action
button, 7 columns, ticket detail, note composer (writes `context.md`),
Archive/Unarchive, Open old workbench; TEAM = Buffy and Assistant model
picks, live crew rows from real local data, free supply count, START NEXT,
switches (factories in motion, auto model fallback with both acks, training
consent), home PCs line; SETTINGS = Accounts, Privacy & consent, Appearance,
Advanced, Models. `SUPPLY-1` includes paired-PC engine lending. Tests
823/0/7.

Board and cards: [ONE-KANBAN.md](ONE-KANBAN.md). Core direction:
[CORE-SPEC.md](../CORE-SPEC.md). Dual-OS stages: [DUAL-OS-ROADMAP.md](DUAL-OS-ROADMAP.md).

## 1. The promise in one line

**Your project directory is the one source of truth and the unit of work: one
folder = one project, and every chat, ticket, spec, run and token count
belongs_to that directory. Open BuffDeck and you see one box: "What do you
want to build?" — type it, press Start, and a folder, a board and a first step
exist. You never pick a provider, and you never run out: Buffy (the manager)
and your Assistant run the show with a companion and two fallbacks alongside,
and the free supply moves to the next free source by itself (never a paid
plan). Your home screen shows at most 4 projects — your factories, pinned or
hot from recent token use — so a hundred folders never feel like a hundred
tabs. Any of those projects runs on any of your paired PCs with one click on
its `Runs on <PC>` chip. Every model and fallback lives in one place: TEAM.
Prove the simplicity first with one thin slice; then decide what else is
worth building.**

## 2. User direction

### 2026-12-22 (vision pass — v6.1)

- "It needs to reflect our vision: Every worker works together as a team.
  The directory is the one source of truth. Simple, elegant, 1970s Unix
  style. Full featured, without cluttering the stage, ONE SIMPLE ELEGANT LOOP
  in a crowded area is ok for now."

What this changes: §5.0 1970s Unix style rules; D24; the default theme is
**Unix 1970s**; ONE HOME/BOARD/TEAM/SETTINGS use square flat panels, mono
text, `[STATE]` tags and `$` prompts; BOARD has one `DIR` line and one `TEAM`
line; TEAM has a ONE TEAM table (manager, helper, lead, companion, fallbacks,
working). Old screens stay full featured.

### 2026-12-22 (sixth pass — v6 correction)

- "You simplified it way too much. It seems like you got rid of everything.
  Let's make it simple and elegant while still full-featured and not completely
  gutted. Let's revisit these decisions and ask clarifiers."
- Answers: keep **all old features**, with the new core features up front and
  easy to see, and old features still there where they make sense; **keep the
  old layout as the default**; HOME = Start + 4 factories + search + Assistant;
  restore full features in the ONE screens first; `SUPPLY-1` adds paired-PC
  borrowing.

What this changes: `Settings.one_ui` is opt-in again (top bar ONE button or
CONFIG → ONE LAYOUT); D8 and D22 are updated; the ONE screens are full
features, not stubs; old screens are the default and stay reachable always.

### 2026-12-22 (fifth pass — the reason for v5)

- "It needs to be completely able to sustain free APIs without the user ever
  worrying about running out."
- "Control his or her other PCs with ease, and not feel overwhelmed by the
  number of projects."
- "Layout is way too complex — I don't even know how to start a project."
- "But that's a new thing too: dir is source of truth — we will give much more
  power to the directory systems themselves."

What this changes: §5.10 one start and at most 4 projects on HOME; §5.11
other PCs with one click; §8 free supply guarantee (refill, rotate,
auto-resume, never paid); §5.8 the directory as the unit of work; new
decisions D19–D23.

### 2026-12-22 (fourth pass — the reason for v4)

- "Lets make project directory much much more important, the ultimate source
  of truth, each chat and project belongs_to one; this should be simple,
  elegant and efficient."
- "Before building all 23 cards, prove the simplicity with one thin slice
  first: BOARD with 4 rail buttons, the folder walk test, and the picker
  fallback. Then decide what else is worth building."
- "Make sure the roadmap is fully planned and revised, and the new folder
  structure, usage token, and multiplatform never running out; don't lean on
  Freebuff — model is fully in place, locked and loaded."
- "I should never have to get this screenshot" (Freebuff CLI: "Your paid
  session is in use elsewhere. Take over to move it here and stop its current
  instance. Enter: take over / Esc: back to draft"). "It should be having a
  2nd agent working alongside me at all times plus a fallback model plus
  another, and automatically select the right one."
- "If it could change the reasoning it would be more efficient and not just
  cost more tokens overall — medium reasoning navigating code, max reasoning
  implementing code or something similar. Use /pd to find the best reasoning
  solutions. ONLY IMPLEMENT IT IF IT'S WORTH THE COST."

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
| Identity of a project | project name / per-screen path strings; chats and projects linked by name | **one canonical directory root**; every chat and project `belongs_to` it (`folder::directory_of`, `directory_of_chat`); no project record keyed by name | tests + e2e `one-dir` |
| Delivery order | 25 cards up front | **Slice S0 first**: 4 rail buttons + BOARD from the folder, walk test, picker fallback; then the user decides what else is worth building | slice tests + user try |
| Live options at all times | 1 working agent | **lead + companion + 2 fallbacks** (≥ 3 engines when ready, zero Freebuff needed); auto model select on limit, picker or busy; the busy-session screen is detected and never blocks | tests `crew_plan`, `detect_blocker` |
| Reasoning effort | one fixed default | **only if worth it**: medium default, high for implement/retry, never max; no per-turn re-picking; `SPIKE-EFFORT` decides (§15) | `docs/REASONING-ONE.md` |
| Projects kept in motion | **0** (nothing runs unless you drive it) | **4 factory slots**, filled by pinned projects (≤ 4) + hot projects (recent use > lite tokens, §5.7); each ready factory has a ticket BUILDING or queued; extra hot projects wait on Next up | e2e `one-factories` |
| Where a project runs | not defined (open the folder on whichever PC) | **1 home PC per factory** (auto: the PC with the most recent token use); never 2 PCs on one factory | e2e `one-home-pc` |
| Blocks on a screen by default | not defined (dashboards of cards and tabs) | **≤ 3**; extra panels only when needed (work pane after a card is selected, digest after an away trip, consent only when required) | screen audit |
| Engine kinds the user must know | 4 (Freebuff CLI, freecode CLI, hosted helper, provider slots 0–7) + aliases + presets | **0** (crew rows on TEAM, optional to look) | TEAM screen audit |
| Terminal tabs to manage | 9 (8 provider slots + freecode) | **0** (one work pane; raw terminal behind "Show terminal") | e2e |
| FLOWKIT buttons to run | 10 | **0** (Buffy runs steps) | e2e |
| Palette actions in default use | 50 | **≤ 12** visible; rest under Advanced | palette audit |
| Settings fields the user sees by default | 45 settings fields across CONFIG | **≤ 8 controls** (4 rows); rest under **Advanced** | default SETTINGS screen audit |
| Inputs/forms with fixed ids | 76 | not removed in v3 (hidden, not deleted) | `INPUT_IDS` stays 76 |
| Concepts the user must hold in mind | ~15 (slot, alias, preset, ack, handoff, lane, queue, dry-run, brain, night, a2a, mesh, fleet, stats, prompts) | **6**: Project (Directory = Factory), Idea/Ticket, Buffy (manager), Assistant, Team (crew), Takeover | `ONE-GUIDE.md` glossary (6 entries) |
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

**1970s Unix style (v6.1, D24):** simple, flat, legible, full featured. Square
panels with one thin border and a `-- TITLE --` bar, mono text everywhere,
`[STATE]` tags, `$` input prompts, `->` arrows and inverse video for the
current loop step; one phosphor green/amber palette on a near-black screen
(theme `unix`, default) with calm olive surfaces. The ONE screens show the
vision in one line each: `DIR` (the folder is the one source of truth) and
`TEAM` (Buffy leads, one engine builds, another reviews and backs up, the rest
are fallbacks). The **one simple elegant loop** is BOARD's flow ribbon
`[1 IDEA] -> [2 PLAN] -> [3 BUILD] -> [4 REVIEW] -> [DONE]` with one main
action button; extra detail appears only when a card is picked. A crowded
area is fine for now when the loop stays one clear line.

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
- **Start a new project (first block, v5)**: one box, `What do you want to
  build?`, an optional name, and a folder (default `~/Projects/<name>`). Press
  **Start** (the only primary button on first run). BuffDeck creates the
  folder and the brain files, adds the first card from your sentence, and
  starts the first step. **No provider, model, engine or workflow question.**
  The crew is picked silently (TEAM settings, free first). With no projects
  yet, HOME is just this box, one `Open folder…` line and the Assistant (§5.10).
- **Open a project**: one line under the start box `Open folder…`, plus one
  `+N more · Find a project` line under the factory slots. Both open the one
  searchable All projects list (§5.10), never a full list on HOME. An existing
  folder gets the brain files added if missing (nothing is overwritten); the
  board is built from its docs/tickets/specs; old Flowkit docs still read.
- **Factories in motion** (4 slots; §5.7): one compact row per slot — project
  name, state (`Building ticket 2 of 5`, `Queued`, `Needs you: 1 question`,
  `Waiting`), a **pin** toggle, and a home PC chip (`this PC` or `Runs on
  <PC>`, a one-click menu; §5.11). Below: one line `+N next up` (opens the
  rest of the hot list) and `Find a project`. The 4 slots come first (pinned,
  then hottest); this area replaces the old recent list, so it is not a new
  screen, and HOME never lists more than 4 projects.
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

The rail label is **BOARD** in the thin slice; this is that screen.

- Top: project name, one small **pin** toggle, the home PC chip (`Runs on
  <PC>`: one click to run this project on another paired PC, open its board
there or bring it back; §5.11), and a plain **flow ribbon**: `1 Idea → 2
  Plan → 3 Build → 4 Review → Done`. The current step is lit. The one primary button on this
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

**Hot list (new `src/factory.rs`, FACT-1 — built 2026-12-23).**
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
  ready ticket), `Empty`. Built 2026-12-23: `factory::hot_projects`,
  `hot_projects_from_roots`, `factory_slots`, `slot_state`, `home_pc_for`
  and `motion_order` are in `src/factory.rs` with 21 tests; usage rows from
  `src/usage.rs` feed the hot list.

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

Built 2026-12-23 (FACT-WIRE): `src/app/tick/factories.rs` adds the tick
scheduler (`plan_factories`, `ensure_lease`, `release_if_ours`,
`peer_uses_from_snapshots`, `tick_one_factories`) and `src/app/tick/mod.rs`
calls it each tick. It starts at most 4 runs, one per factory, round-robin
after the last started, on the home PC only, while present (focused window,
not brain-away) or `Settings.takeover_when_away` is ON (default OFF; TEAM
shows the switch and `Away after [10] min`, `Settings.away_after_mins`
default 10). A ticket in BUILDING/REVIEW or a started run on the same ready
ticket holds the run; when the ticket changes, the next ready ticket starts in
the same tick cycle. A live lease of another PC blocks that factory; this PC
renews its own 30 s lease each tick and releases it when the run ends. Signed
`/factory-action` commands `open`, `stop` and `run` are applied in the tick;
`lease` is handled by the route. 10 `app::tick::factories` tests. The tick
claims the lease and records the selected run; the engine execution step still
stays outside this card.

**Home PC (keep the right project on the right PC).**
- Each factory has exactly **one home PC**. Default: the PC with the most
  recent token use for that project (local token estimate first; peer fleet
  snapshot for other PCs); a pinned project with no token history defaults
  to this PC. The user can change it on the factory row or PROJECT header
  (  `Settings.factory_home_pc`: project root → PC name). Built 2026-12-23
  (REMOTE-1a): `Settings.factory_home_pc` stores canonical root → PC;
  `move_home_pc` pins on a move to another PC; `one run --pc <PC>` changes
  the home PC and waits on an offline PC; the local run writes
  `<root>/.buffdeck/factory-lease.json` (30 s TTL).
- Buffy starts runs for a factory **only on its home PC**. Another paired PC
  shows the factory as `Runs on <PC>` and cannot start it. A per-factory
  lease (signed fleet call, renewed every tick) guarantees that two PCs
  never run the same factory at once; the lease ends when the run ends.
- The folder stays portable: git syncs it. The home PC is a placement rule,
  not a file in the project.

### 5.8 Project directory = the one source of truth (v4)

One folder = one project = one **directory**. A directory is the only top-level
identity in the app; everything else `belongs_to` it.

**v5 — the directory is the unit of work.** The directory gets more power,
not just an identity:

- **Every action targets a directory root**: start, continue, run, stop, move
  home PC, pin/unpin, archive/unarchive, lint, open, read board, read usage.
  UI and CLI call the same directory API (`src/folder.rs` + `src/msg_cli/
  one.rs`): `buffdeck-msg one start <dir> "<idea>"`, `one open <dir>`,
  `one list [--all]`, `one archive <dir>`, `one unarchive <dir>`,
  `one run <dir> [--pc <PC>]`. Built 2026-12-23: `one start|open|list|archive|
  unarchive|run` run with the app closed against `Settings.known_dirs`; `one
  run` writes the local lease marker before a local run and waits on an
  offline PC instead of moving silently (REMOTE-1a).
- **A directory is self-contained and portable**: its brain files, tickets,
  specs, reviews, run logs, takeover digest and usage rows travel with the
  folder (copy it or git-sync it to another PC and the whole project comes
  with it). `.buffdeck/` holds caches, runs, usage and the lease marker only;
  deleting it loses nothing.
- **One small directory registry** (`Settings.known_dirs`: root, last used,
  archived flag) lets the app list and search projects without a full disk
  walk; the board, usage and state always come from the directory itself. A
  folder found in `~/Projects` joins on first sight; a moved folder
  re-resolves to its new root.
- **No orphan data**: a chat, run or usage row whose directory is gone stays
  under that directory's `missing` group (path kept), never in another
  project.

- **Identity**: `folder::directory_of(path)` = canonical absolute folder path
  (Windows `\\?\` prefix stripped) + folder name. The board, tickets, specs,
  runs, walk test, token usage, factory pin and home PC are all keyed by that
  root. No table, screen or feature links projects by display name.
- **Chats belong_to one directory**: `folder::directory_of_chat(chat)` =
  `chat.project_root`, else `chat.project` when it is an absolute path. A chat
  with neither is a loose chat: it stays in History and is not on any board.
- **Files are the truth**: tickets (`docs/tickets/*.md`), specs, reviews and
  run logs live in the directory; `.buffdeck/` holds caches and evidence only.
  Deleting `.buffdeck/board.json` loses nothing (`board_from_folder` rebuilds
  from the tickets). `ensure_layout` adds missing brain files and never
  overwrites a user file.
- **The walk test** (`folder::walktest`) is the entry gate: start here
  (`AGENTS.md` ≤ 60 lines), current state (`context.md`), tickets readable,
  prompts catalog (`.agents/README.md` + sequence), evidence
  (`.buffdeck/runs/`). Report: `Walk test: N of 5 checks passed` + one line
  per check.
- **Efficiency**: one pure lookup per chat/board build; the UI opens a
  directory once (`Settings.last_cwd`) and reads its board from files; no
  per-screen project index.
- **Where per-PC choices live**: model picks, pins, home PC, consent and
  `last_cwd` stay in `Settings` (per PC), never in the project folder.
- **Token usage is per directory**: `ChatSummary.prompt_tokens` grouped by
  `directory_of_chat` root (the grouping behind `projects_rank` and the hot
  list, §5.7); later usage rows go under `<root>/.buffdeck/` so every PC sees
  the same numbers per directory. Built 2026-12-23: `src/usage.rs` appends
  and reads `<root>/.buffdeck/usage.jsonl` (`ts, dir_root, chat, model,
  engine, prompt_tokens, tool_calls`), skips corrupt lines, drops unknown
  fields, merges local and peer rows by canonical root, counts unique chats,
  and keeps the `estimated` label; since FACT-1 (2026-12-23) `factory::`
  reads these rows for the hot list.

### 5.9 Always a team alongside: lead + companion + 2 fallbacks (v4)

The screenshot the user never wants to see again: the Freebuff CLI says
"Your paid session is in use elsewhere. Take over to move it here and stop its
current instance. Enter: take over / Esc: back to draft". It is a dead end for
the user. The rule: **someone else is always working, and the next free model
is picked automatically.**

- **Crew plan** (`engine::crew_plan(step, engines, preset, now)`): returns
  `[lead, companion, fallback_1, fallback_2]`.
  - **Lead**: the first ready crew member for the step (free first).
  - **Companion**: a second, different crew member working *alongside* at all
    times (different engine when one is ready): reviews, prepares the next
    ticket, or takes over the moment the lead stalls. Benchmarks show agent
    teams cost 1.8–5.1× a single agent with rare gains, so the companion does
    a distinct job (review + prep + failover), never a duplicate build.
  - **Fallback 1 and 2**: two more ordered options from other engines, so
    there are always at least 3 live choices (zero Freebuff needed).
- **Auto-select** (`engine::next_crew`): on limit, a picker with no free row,
  `SessionBusy`, or a stopped run, the ticket moves to the next member of the
  plan with no question and no dead screen; the card shows
  `moved to <crew> (<reason>)`. When every option is out: NEEDS YOU with the
  reset time when known.
- **The busy-session screen is a blocker, not a question**
  (`fallback::detect_blocker` → `BlockerKind::SessionBusy` → `BlockerAction::
  Reroute`): BuffDeck never auto-presses `Enter: take over`, because that
  stops another live instance (maybe the user's Desktop or the other PC). It
  marks that engine `Busy`, keeps the session where it is, and reroutes to the
  companion/fallback. Only the user may move the session by hand.
- **Locked and loaded**: on app start `team::boot_crew()` resolves Buffy, the
  Assistant, lead, companion and both fallbacks from `Settings` + `engine::
  discover`; the first ticket can start with no setup screen. The crew order
  works with **zero Freebuff accounts** (freecode + hosted + enabled
  providers); Freebuff is an optional extra only with its acks and switch.
- **Multiplatform never running out**: Windows and Linux run the same rules;
  the crew plan draws from every ready engine on the home PC, and paired PCs
  can lend an idle engine through the factory lease (§5.7); usage per account
  (`today_tokens`) feeds account choice so the lowest-used ready account goes
  first.

### 5.10 One start, few projects — never overwhelmed (v5)

The user said: "layout is way too complex — I don't even know how to start a
project", and "not feel overwhelmed by the number of projects".

- **One start, no maze.** HOME's first block is the start box `What do you
  want to build?` with the one primary button **Start**. On first run HOME is
  only that box, one `Open folder…` line and the Assistant: 2 blocks, no
  counts, no cards, no settings. Nothing about providers, models, engines or
  workflows appears.
- **Start creates everything.** A name (from the sentence when no name is
  typed), folder `~/Projects/<slug>` (the user can type another path),
  `folder::ensure_layout`, the first ticket `docs/tickets/001-*.md` from the
  sentence, `board_from_folder`, and the first step (grill unless the sentence
  is a quick fix). The crew is picked silently from TEAM (free first). The
  new project opens on BOARD at that step.
- **At most 4 projects on HOME.** HOME lists the 4 factory slots only (§5.7)
  and one line `+N more · Find a project`. No all-project counts, no
  ALL ENGINES list on HOME.
- **All projects: one list, one search.** `Find a project` and `Open folder…`
  open the same list: directories, newest use first, search by folder name,
  at most 8 rows; `Older (archive)` folds projects not used for 30 days or
  archived; selecting one opens its directory.
- **Archive, never delete.** `Archive` (in PROJECT's `…` menu) hides a project
  from slots, next-up and recent lists; the folder and all its files stay;
  `Unarchive` brings it back.
- **Default layout.** The ONE layout (HOME, BOARD, TEAM, SETTINGS) is the
  default in the next release (M1 beta, D8); the old screens live behind
  SETTINGS → Advanced for 2 releases (D4). There is no hidden ONE LAYOUT
  switch to find. (Built in START-1: `Settings.one_ui` defaults ON; the old
  screens are behind SETTINGS → Advanced → OPEN OLD SCREENS.)
- **Budgets**: HOME ≤ 3 blocks / ≤ 12 controls (first run 2 blocks); BOARD
  shows the ribbon, the board and one primary button until a card is picked.

### 5.11 Other PCs with one click (v5)

The user said: "control his or her other PCs with ease". Remote control here
means running and steering your BuffDeck projects on your paired PCs — start,
stop, move a project, open its board there. It is never arbitrary shell
control of another PC, and never a change to that PC's settings, accounts or
models.

- **`Runs on <PC>` chip = the menu.** Every factory row (HOME) and PROJECT
  header shows the chip: `this PC` or `Runs on <PC>`. One click opens a short
  menu: this PC, each paired PC with its state (`<PC> · online`,
  `<PC> · offline`), then `Open on <PC>`, `Stop`, `Take over here`.
- **One click moves the factory.** Choosing another PC sets
  `Settings.factory_home_pc[dir] = pc` (and pins the factory if it was not
  pinned), sends one signed peer call with the directory root; that PC's app
  claims the factory lease and starts the first ready ticket there within a
  tick. This PC shows `Runs on <PC>` and does not start it (§5.7).
- **Plain-word remote controls**: `Run on <PC>`, `Open on <PC>` (opens the
  project's BOARD in that PC's app window), `Stop` (this factory stops on its
  home PC), `Take over here` (moves the home PC back to this PC and
  continues; the other PC stops after its current run ends).
- **Offline is safe and plain**: the chip reads `Runs on <PC> · offline`; the
  factory waits there — no silent move. HOME's primary button says `Wait for
  <PC>` or `Run here instead`.
- **What you never type**: no IPs, ports, keys, SSH or terminals. Pairing
  happens once (SETTINGS → Advanced → Devices; a code shown on both PCs).
  With no paired PC the chip shows `this PC` only; no PC list appears on
  HOME, BOARD or TEAM beyond that chip.
- **Signed and small**: all remote actions use the existing signed peer calls
  (agent/control trust, rate-limited). The receiver accepts only factory
  actions on a directory root (run, stop, lease, open board); it refuses
  remote model, provider, account or settings changes. Built 2026-12-23:
  REMOTE-1a adds the `one run` CLI, `Settings.factory_home_pc`, pin-on-move
  and the lease marker; REMOTE-1b adds the signed `/factory-action` route and
  client call for `run`, `stop`, `lease`, `open` (agent/control trust,
  30/min rate limit, lease required before run, one signed call per move,
  offline waits with no silent move). Built 2026-12-23 (FACT-UI):
  `src/views_one/factories.rs` adds the shared chip label (`this PC` /
  `Runs on <PC>` / `Runs on <PC> · offline`), the chip menu (this PC, paired
  PCs with online/offline state, `Open on <PC>`, `Stop`, `Take over here`),
  the HOME 4-row factory strip (pinned first, hottest, then recent; pin; state;
  chip; `+N next up` line) and the PROJECT header pin + chip. Moving a factory
  sets `factory_home_pc` and pins it on a move to another PC, sends one signed
  `/factory-action` `lease` call so that PC claims the lease and runs it;
  an offline PC stays the home PC with a plain message and no silent move.
  The signed `open` and `stop` calls back `Open on <PC>`, `Stop` and
  `Take over here`. 6 `views_one::factories` tests; e2e `one-factories`,
  `one-home-pc` and `one-remote` are not run yet.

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
   `flowkit/` stays as the standalone kit). `src/one/prompts.rs` (BRAIN-2)
   reads `.agents/sequence/<step>.md` (`AGENTS.md` for Guide, `quickfix.md`
   for QuickFix) and writes grill answers, the spec and ticket files back into
   the folder.
5. **Shared factory, one home PC.** Git syncs the folder; each factory has
   one home PC that runs its crew (§5.7), so another PC's crew never runs the
   same factory at the same time; the Linux stage build reads the same layout.
6. **Opening an old project** adds missing brain files and never overwrites
   a user file; existing `docs/specs`, `docs/tickets` and Flowkit files are
   read as they are.

## 8. Never run out: free supply guarantee (v5)

The user screenshot (Freebuff CLI terminal after a limit) shows:
`working… choose model · Enter select · Esc cancel`, paid options on top
(`Claude Haiku 5.5 · Paid plan`, `Muse Ember · Paid plan`, `GPT-6.1 Terra ·
Paid plan`), then `STANDARD · Free and low-cost models` (`DeepSeek V4.1 Flash
Efficient`, `> Beam 1.0` selected, `Nemotron 3.5 Lightning`, `Flint 1.1`,
`Glyph Cluster`), and the footer `Beam 1.0 · ~/Work · /model to change`.

**Answer: yes, this can be automated.** The free supply guarantee (below)
plus two layers make "run out" a non-event for the user. All switches live on
TEAM.

### Free supply guarantee (v5)

The user must never worry about running out of free capacity. "Run out" is a
non-event handled by the app, not a message for the user:

- **One free pool**: at boot and on every tick, `engine::free_pool` counts
  the ready free sources across engines and paired PCs: freecode CLI, hosted
  free models (zero-price catalog only: Kilo free gateway, AI Horde), enabled
  free provider slots, and Freebuff only when its acks + switch are on.
  Target: **at least 3 ready sources on different engines** when the PC and
  paired PCs are online; with fewer, Buffy falls back to `Built-in rules` and
  the pool keeps probing.
- **Refill before the user notices**: when a source goes `Limit` or
  `Cooling`, the pool asks that engine for its next free option (Layer 1
  picker auto-pick, free catalog refresh, next ready account by lowest
  `today_tokens`) and can borrow an idle engine from a paired PC through the
  factory lease (§5.7, §5.11). One activity line only: "Buffy moved to
  another free source."
- **Rotate in the same tick**: a run that hits a limit moves its ticket to
  the next pool member at once (Layer 2); the engine is marked `Cooling`
  with its reset time and skipped until then.
- **Auto-resume**: when every source is out, the ticket goes to NEEDS YOU
  with the earliest reset time, and Buffy resumes it **by itself** when a
  free source returns (`Cooling → Ready`). No click is needed to continue.
- **Never spend money**: no `Paid plan` row is ever picked; no card or
  credits API exists in the app. Default screens never mention running out
  and never ask the user to pick a model; the only model view is TEAM.
- **Honest limits**: automation cannot create quota. The guarantee is that
  every free source the user has (on both PCs) is used, in order, without the
  user doing anything; if everything is truly out, the app shows one plain
  line with the reset time and resumes by itself.

Built 2026-12-23 (SUPPLY-1): `src/engine.rs` has the pure free pool
(`free_pool`, `distinct_engines`, `select_source`, `advance_after_limit`,
`resume_due`, `auto_resume`, `pool_line`, `pool_from_statuses`) with 13 tests:
ready free sources only, zero-Freebuff pool of 3 engines, Freebuff only with
both acks + switch, limit moves to the next source in one tick, cooling with
reset time, all-out NEEDS YOU with earliest reset and auto-resume, paid rows
never picked, and a paired-PC leased source that can take over. TEAM shows the
pool line. App tick factory scheduling stays in FACT-WIRE; the signed factory
lease is in `/factory-action` (REMOTE-1b).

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

### Blocker 2 — "session is in use elsewhere" (v4)

The Freebuff CLI can show `Your paid session is in use elsewhere. Take over to
move it here and stop its current instance. Enter: take over · Esc: back to
draft`. `fallback::detect_blocker(text)` detects it (`session is in use
elsewhere` + `take over`/`back to draft`) and returns
`SessionBlocker { kind: SessionBusy, signature }`; `blocker_action` is always
`Reroute`. BuffDeck never types `Enter` (take over) by itself: that stops
another live instance and can break the other chat. Instead the engine is
marked `Busy` and Layer 2 moves the ticket to the companion / next fallback
(§5.9). Covered by fixture `tests/fixtures/one/picker_session_busy.txt` and
`cargo test --bin buffdeck fallback::`.

### Layer 2 — engine fallback (Buffy, `src/engine.rs` + `src/team.rs` + `src/one/plan.rs`)

- When an engine's free capacity is gone (picker has no free row, Crew state
  is `Limit`, or the session is busy elsewhere), Buffy re-queues the current
  ticket to the next crew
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
- **No Freebuff dependency (v4):** the model layer — Buffy, the Assistant,
  the lead, the companion and two fallbacks — is complete and loaded without
  Freebuff (freecode + hosted + enabled providers; Linux + Windows). Freebuff
  stays an optional extra behind its acks and switch.
- **Never auto-press "take over" on a busy session.** Detect it, mark the
  engine `Busy`, reroute to the companion/fallback; only the user moves a live
  session by hand.
- **Free supply is automatic (v5):** the free pool refills, rotates and
  resumes without the user; no action spends money; no paid row is picked;
  the default screens never ask the user to choose a model.
- **The directory is the unit of work (v5):** every UI and CLI action names a
  directory root; no duplicate project state outside the directory; archive
  never deletes.
- **Remote PC control is one click and signed (v5):** remote actions are
  factory actions (run, stop, move home PC, open, take over here) over the
  signed peer calls; never remote settings, accounts, models or arbitrary
  shell.
- **Reasoning effort is cost-gated:** no per-turn effort re-picking; see §15
  and `docs/REASONING-ONE.md`.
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
| D8 | ONE UI rollout | `Settings.one_ui` flag; default **OFF** (v6 correction, 2026-12-22): old screens are the default; the top bar **ONE** button or CONFIG → ONE LAYOUT opens the 4-screen layout; SETTINGS → Advanced → OPEN OLD SCREENS goes back |
| D9 | Four screens | HOME (default), PROJECT, TEAM, SETTINGS |
| D10 | Buffy (manager) default model | `Auto — free first`; `Built-in rules (no model)` if nothing is free; her model and fallbacks are set on TEAM only |
| D11 | Assistant default model | `Auto — free first`, a different model from Buffy when one is ready; set on TEAM only |
| D12 | Hot list + 4 factory slots | Window 72 h; lite = 50,000 estimated prompt tokens; up to 4 pins (5th refused); slots = pinned first, then hottest; rest on Next up |
| D13 | Factories in motion | ON while present (up to 4 runs, one per factory, round-robin); away only with the Takeover switch (D1); TEAM switch to turn motion off; gates and Freebuff acks unchanged |
| D14 | Home PC | One per factory; auto = PC with the most recent token use; pinned/cold defaults to this PC; changeable; second PC shows `Runs on <PC>` and cannot start it |
| D15 | Directory identity | One folder = one project; the canonical root is the only project key; every chat and project belongs_to it; loose chats (no absolute path) stay off boards |
| D16 | Always a team alongside | Lead + companion + 2 fallbacks (≥ 3 engines when ready, zero Freebuff needed); auto model select; `SessionBusy` → reroute, never auto "take over"; Freebuff optional |
| D17 | Reasoning effort | Step map only if the cost is worth it: medium default, high for implement + first retry, never max; `SPIKE-EFFORT` first; `adaptive_reasoning` default OFF; no per-turn re-picking |
| D18 | Delivery order | Thin slice S0 first (4 rail buttons + BOARD, walk test, picker fallback); after the user tries it, decide what else is worth building (`ONE-KANBAN` §2 parked streams) |
| D19 | Free supply guarantee (v5) | One free pool across engines + paired PCs; target ≥ 3 ready sources on different engines (zero Freebuff); refill, rotate in the same tick, `Cooling` with reset time, auto-resume when a source returns; never a paid row; no "ran out" question on default screens |
| D20 | Other PCs with one click (v5) | `Runs on <PC>` chip on every factory row and PROJECT header: menu of this PC + paired PCs; one click moves the home PC and runs there; `Open on <PC>`, `Stop`, `Take over here`; signed peer actions only; an offline PC waits, no silent move |
| D21 | Never overwhelmed by projects (v5) | HOME lists ≤ 4 factory slots + one `+N more · Find a project` line; all projects live in one searchable list (≤ 8 rows, `Older (archive)` fold); `Archive` hides without deleting |
| D22 | Obvious start (v5, v6) | ONE HOME's first block is `What do you want to build?` + **Start**; Start creates the folder (`~/Projects/<name>`), brain files, first card and first step; the ONE layout is one click away from every old screen (top bar **ONE** button); old screens are the default |
| D23 | Directory power (v5) | The directory is the unit of work: start/open/list/archive/unarchive/run are directory-root actions in UI and CLI; portable folder; small `Settings.known_dirs` registry for listing only; archive never deletes |
| D24 | Vision & style (v6.1) | Every worker works together as one team (manager, helper, lead, companion, fallbacks); the directory is the one source of truth; simple, elegant, 1970s Unix style (default theme `unix`, square flat mono panels, `$` prompts, `[STATE]` tags, one phosphor palette); full featured without cluttering the stage; ONE simple elegant loop (BOARD ribbon + one main button) is fine for now |

## 14. Acceptance

### 14.1 Slice S0 — walk this FIRST (the proof)

1. The app opens on the old screens (default again, v6 correction). The top
   bar **ONE** button opens the ONE layout: the rail shows exactly **4 buttons**
   — HOME, BOARD, TEAM, SETTINGS — and HOME opens on the `What do you want to
   build?` box. No setup wizard, no provider question. (Back to the old
   screens: SETTINGS → Advanced → OPEN OLD SCREENS; CONFIG → ONE LAYOUT turns
   ONE on too.)
2. HOME: type `tests/fixtures/one/demo-app` in the Open folder line and press
   **OPEN FOLDER** (or click a project row). Missing brain files are added;
   existing files are untouched. One click opens the **BOARD**. For a new
   project, type an idea and press **START**: `~/Projects/<slug>` appears with
   the brain files and card 001 in GRILLING.
3. BOARD: 4 tickets appear in the right columns from the folder files; the
   `NEEDS YOU` ticket is marked; click a card to see its spec/engine detail.
   Press **LINT FOLDER**: `Walk test: 5 of 5 checks passed` with one line per
   check. (CLI: `buffdeck-msg one walktest <dir>`, `buffdeck-msg one board
   <dir>`.)
4. Picker fallback: `buffdeck-msg one fallback --dry
   tests/fixtures/one/picker_freebuff_limit.txt` prints the current model,
   the next free pick (never a Paid plan) and the keys (`Up Enter`, dry run);
   the session-busy screenshot prints `reroute ... never auto-press take
   over`. Unit tests cover paid rows, training consent, cooling, blockers.
5. SETTINGS → Advanced → **OPEN OLD SCREENS** returns to the old screens;
   CONFIG → **ONE LAYOUT** or the top bar **ONE** button opens ONE again (the
   choice is saved). TEAM shows live crew rows, model picks and the switches.
6. **Then stop and decide:** tell me which parked streams (ONE-KANBAN §2) are
   worth building next. Nothing else is built until you choose.

### 14.2 Full ONE v4 — only the streams kept after S0

1. TEAM is the only place with agents, models and fallbacks: Buffy, the
   Assistant, crew rows, lead + companion + two fallbacks locked and loaded at
   start; zero Freebuff needed. Elsewhere you never choose a provider.
2. Always a team alongside: with one engine limited, one picker out of free
   rows, or the "session is in use elsewhere" screen, the ticket keeps moving
   to the companion or a fallback; you never see a dead screen and the app
   never presses "take over" for you.
3. PROJECT ("BOARD") shows the ribbon `Idea → Plan → Build → Review → Done`,
   one primary button, the board, and the work pane hidden until a card is
   picked. The agent sizes the idea, asks 1–5 questions, writes the spec; you
   click **Approve spec**; the crew builds in fresh contexts; a second crew
   member reviews; you click **Review OK**.
4. Factories in motion (§5.7): HOME shows up to 4 slots (pinned, then hot from
   recent tokens), the rest `+N next up`; 4 in motion = all 4 in development;
   each factory has one home PC; the 5th pin is refused with a plain message.
5. Walk away with the TEAM switch on: Buffy (takeover) finishes the approved
   tickets; you come back to **While you were gone** on HOME and the digest.
6. Accounts: add a 2nd Freebuff account; the app says it is held (not logged
   in); switch to it and CLI + Desktop both use it at once.
7. Reasoning effort (`adaptive_reasoning`) exists only if `SPIKE-EFFORT` shows
   a real cost win on our own tickets; if it is built, the card shows the
   effort used and it never defaults to max.
8. Verdict: the user says "this is simpler; I can focus on DEV — it feels like
a real team, and my 4 factories keep moving".
9. Simplicity scorecard (§4) all green; perf budgets (§10) hit.
10. Start (v5): with no project open, HOME shows the start box first; type "a
todo app" → **Start** → the folder exists with the brain files, 1 card and
    the first step running; no provider, model or engine question appeared.
11. Never overwhelmed (v5): with 30+ known folders HOME still shows ≤ 4
    factories and one `+N more · Find a project` line; the full list opens in
    one search; an archived project leaves the lists and returns on Unarchive.
12. Control another PC (v5): on a paired online PC pick it on the factory's
    `Runs on <PC>` chip → that PC starts the factory within one tick; this PC
    shows `Runs on <PC>`; `Take over here` moves it back; an offline PC waits
    with a plain line.
13. Never run out (v5): with one engine limited and the picker out of free
    rows (or the busy-session screen), the ticket moves to the
    companion/fallback in the same tick; with all sources out, the card shows
    the reset time and resumes by itself when capacity returns; no paid row
    is ever picked.
14. Directory power (v5): `buffdeck-msg one start|open|list|archive|unarchive|
    run <dir>` works with the app closed and drives the same state as the UI.

## 15. Reasoning effort: is changing it worth the cost? (v4)

User question: could the team change reasoning by step — medium for
navigating code, max for implementing — so it is *more efficient overall and
not just more tokens*? "Only implement it if it's worth the cost." Evidence
gathered with `/pd` is in [docs/REASONING-ONE.md](REASONING-ONE.md); short
version:

- **Max is not insurance.** In an 820-run coding benchmark, max effort was
  worst or tied-worst for 5 of 7 models, often by timing out, at 1.6×–13.9×
  the cost of the cheapest effort that solved within one task of the best
  (OptiFlume, 2026-11). Lower effort was never significantly worse in 63
  paired comparisons.
- **Medium is the safe default.** Vals AI: lowering effort cuts cost much more
  than score (e.g. 16–18% of leaderboard cost for 86–88% of the score on some
  models). A production study found high → medium cut cost 17–40%.
- **Laddering pays: start lower, escalate on failure.** Starting at a lower
  effort and retrying higher on failure matched or improved success over fixed
  top effort and saved ~15.5% on SWE-Bench Pro (25–41% on math), including
  retry cost (arXiv 2610.34491).
- **Per-turn effort re-picking and prompt-level model downgrades did not pay**
  — a production coding agent measured both and turned them off (arXiv
  2612.11850). So do NOT build dynamic per-turn reasoning machinery.
- **Teams cost 1.8–5.1× for rare gains** (Vals AI, multi-agent bench) → the
  companion must do a distinct job (review, prep, failover), never a duplicate
  build.

**Decision (D17):** the policy is a tiny static map, not an engine:
`effort_for(step, attempt)`: `medium` for everything (navigate, read, grill,
plan, review); `high` for `Implement` and for a first retry after a failed
check; escalate one level after a second failure; **never max by default**.
Apply only where the engine/CLI exposes an effort control (provider CLIs /
API models); official freecode/Freebuff CLIs keep their own defaults. Gate:
card `SPIKE-EFFORT` first measures cost per solved ticket on our own logs and
10 real tickets; only if it shows ≥ 15% lower cost per solved ticket with no
success drop does `EFFORT-1` ship (a pure `effort_for` + one switch,
`Settings.adaptive_reasoning`, default OFF). Otherwise the answer is "not
worth the cost" and nothing is built.

- F1 VIS-TOKENS · ONE now maps the active theme to named colors in `src/views_one/style.rs`. Spacing uses 4, 8, 12, 16 and 24 px. Type runs from 10 to 20 px with 18 and 28 px line heights. The Unix palette stays the default. Normalizing the old fractional sizes makes headings and labels larger.

- F2 VIS-HEADER · ONE gives the wordmark, layout switch, machine, live status, command menu, night control, bell and clock a shared baseline. Hover over a shortened PC name for its full text. The wider rail marks keyboard focus in amber.

- F3 VIS-HOME · Projects lead HOME. Four slots share a row at 980 px and above, two at 600–979 px and one below 600 px. Hover for the directory. Search, folder opening, Start, Assistant, both worker panels and chat activity follow in reading order.

- F4 VIS-BOARD · Seven columns fit from 1024 px. The ticket list scrolls beneath its column heading. Each card shows title, stage, time since the file changed and ID. Select a ticket to see the project detail and note composer above the board.

- F5 VIS-TEAM · Crew and Freecode come first. Worker and queue totals separate failures from completions. Failed jobs show the available error after redaction. Free sources list their state and local reset time, or “Reset unknown” when no time is available.

- F6 VIS-POLISH · Tab and Shift+Tab move between ONE controls. Amber marks keyboard focus. Pressed and hover feedback is immediate, including with reduced motion. Night mode uses Midnight without changing the saved theme. Windows check with temporary data and window messages, 1280×720 to 1024×640, minimize, restore and back. TEAM retained the scrolled Roles and Models section. Daylight and Midnight HOME and TEAM captures checked. No live overnight jobs started.

- F7 VIS-DOCS · [ONE look guide and six release captures](LOOK.md) at 1360×900 with sample folders and workers. Windows release build passed with two existing tray warnings. Clippy passed with warnings denied. Full tests passed 1,114 with 7 ignored. Repository formatting still flags the original call at src/project/projmap.rs line 139. Group F left that protected file alone.

## 16. NEEDS YOU (P2, 2026-12-23)

One view for anything that waits for Alexandra. Open it from the rail or with
`Ctrl+Shift+N`. The rail shows a count badge while items wait.

- **Queue items**: each item shows the source (project, chat or task title, PC),
  one plain question, the options as buttons and the time it arrived.
- **Sources**: an open a2a `ask` for this agent, a pending remote approval and a
  blocked autonomy task. No source, no item.
- **Keys**: `1..9` pick an option, `Enter` confirms, `Esc` dismisses, `↑`/`↓`
  change the selected item. One click on an option answers at once.
- **Answer path**: an answered item leaves the view and its answer goes back
  through the existing path: a2a reply/receipt for the chat that asked,
  `resolve_remote_request` for an approval, `handle_task_reopen` /
  `handle_task_remove` for a blocked job, and `ctl answer <id> <choice>` for
  the Buffy loop. A second answer is refused (`already answered`).
- **Empty state**: one calm line, `Nothing needs you.`, and nothing else.
- **Toast and cue**: a new item shows a toast with the source name, one line of
  the question and an OPEN button that opens NEEDS YOU on that item. The cue is
  the red panel, one short beep and the blinking title `● NEEDS YOU (N) ·
  BuffDeck` until the view is read. One cue per new item, no spam.
- **Limits**: nothing is answered without a key or click. No auto-answer.
- **Files**: `src/needs_you.rs`, `src/views_one/needs_you.rs`,
  `src/app/tick/needs.rs`, `src/views_one/mod.rs`, `src/app/render/topbar.rs`,
  `src/buffy_ctl.rs`.

## 17. LIVE AGENTS (P3, 2026-12-25)

The ONE BOARD has a `Live agents` card that reads real agent and lane state.
No number is invented: a source that is missing reads as `unknown`, never 0.

- **Sources** (read-only): Freebuff chat state (`freebuff_queue::scan`), the
  freecode lane state files in the workers snapshot, local CLIs from PATH and
  the process list, and the flock jobs ledger `home/jobs/ledger.md` in the
  flock folder when it is present. The a2a reply/receipt path and `ctl answer`
  stay the answer path for NEEDS YOU items.
- **Counts line**: plain words, for example `3 running · 0 waiting · 9 blocked
  · 26 done today (unknown: Local CLIs)`. A missing source shows `running
  unknown` and the like. A per-lane line follows (`Freebuff chats: 0 running ·
  0 waiting · 17 done today · ...`).
- **Who is working now**: running chats, busy freecode lanes, busy local CLIs
  and running flock jobs, each as `lane · work`.
- **Stuck or blocked**: blocked and parked flock jobs with their reason,
  failed lane runs, lanes waiting to start with their attempt, chats waiting
  for an answer and CLI jobs not started yet. The card shows the first five
  and `+N more stuck · buffdeck ctl agents`; the command prints the full list.
- **Finished today**: done chats, lane runs and flock jobs with a timestamp
  today (local day). Local CLIs keep no run history, so their finished count
  is `unknown` and the chart names them under `No finish times from:`.
- **Chart**: one small 24-bar chart of today's completions per local hour,
  scaled to the busiest hour, with hour marks 00, 06, 12, 18, 23. Its total
  equals `done today`; `unknown` when no source keeps finish times.
- **NEEDS YOU cue**: when items wait, a red row at the top of the card shows
  `NEEDS YOU · N`, `N waiting · <first question>` and an `OPEN NEEDS YOU`
  button that opens the queue and marks it read. The row is absent when
  nothing waits.
- **State file and ctl door**: the tick reads the real sources (2 s source
  cache), writes `agent_stats.json` in the control folder every tick (the P4
  agent view uses `agents.json`, see §18) and writes `working_now:`, `stuck:`
  and `done_chart:` lines into `state.md`; the BOARD and TEAM views read
  `agent_stats.json` (fresh read when it is missing), and the
  tick repaints only when the state text changed. `buffdeck ctl agents`
  prints the current state (counts, lanes, working now, stuck, done today and
  chart, needs you) from that state file while the app runs and from a fresh
  read when it is closed; `--json` prints the same data. `ctl state --json`
  carries the same `agents` object.
- **Look**: ONE layout, the shared style tokens and the active theme; the day
  and night screenshots are in `docs/screens/2026-12-25/` (`agents-board-day.png`
  in Daylight and `agents-board-night.png` in Midnight).
- **Files**: `src/agent_stats.rs`, `src/views_one/mod.rs`,
  `src/app/tick/buffy.rs`, `src/app/view.rs`, `src/app/boot.rs`,
  `src/buffy_ctl.rs`, `src/msg_cli/help.rs`.

## 18. AGENT VIEW (P4, 2026-12-25)

One screen (`AGENTS`, the 7th rail entry) and one state file `agents.json` show
every worker BuffDeck knows about, every tick, from real sources only. The
drive guide is [docs/AGENT-DRIVE.md](AGENT-DRIVE.md); the P3 lane-stats state
file is now `agent_stats.json`.

- **One state file `agents.json`**: written in the control loop folder every
  tick: `at` (RFC 3339 local with offset), `counts` (`working`, `waiting`,
  `blocked`, `done_today`), `agents` (one row each: `name`, `kind` chat/lane/
  cli/worker/twin, `pc`, `state` working/waiting/blocked/done/failed/unknown,
  `since`, `detail`), `chart` (24 buckets `00`..`23` with `done`) and
  `unknown_sources`. A source that is missing reads `unknown` on its rows and
  is named in `unknown_sources`, never zero.
- **Sources** (read-only): Freebuff chats (`freebuff_queue::scan`), freecode
  lanes (workers snapshot lane state), local CLIs opencode, kilo, antigravity,
  grok, copilot, cursor, kiro and ollama from `<flock home>/services/state.md`
  plus the active process list, and the flock shared home (`workers/*.md`
  name/pc/account/twin of, `jobs/ledger.md`, `answers/`, `notices.md`, `pcs/`,
  `leader`). Twins with no worker file yet show as `twin` rows, state unknown.
  NEEDS YOU stays the cue only.
- **Counts and chart**: `counts` come from the rows; `done_today` counts `done`
  rows finished today (a `HH:MM` since time up to now) and the 24 chart
  buckets use the same rule, so the chart total equals `done_today`.
- **Screen**: counts line in plain words on top, unknown sources line, a
  `BLOCKED OR FAILED` list, a small 280 px column with `DONE TODAY`, `N done
  today` and 24 bars (marks 00, 06, 12, 18, 23; one line naming the hours with
  finishes), then all rows grouped by PC in desk order (ASUS, AW, Legion, then
  others), long names truncated, each with a state pill, age and `kind ·
  detail`. Empty state: `No agents yet.`. A click on a row opens `AGENT
  DETAIL` with the row fields plus STATE FILE, LAST LINE and JOB OR FILE.
- **ctl**: `buffdeck-msg ctl agents list` prints the counts line and one plain
  line per row read straight from `agents.json` (plus `unknown sources: ...`);
  `agents json` prints the file; `agents refresh` rebuilds from the sources and
  returns only after the file shows the new tick, says before -> after (`N ->
  M agents · added: ... · removed: ... · changed rows: N · working a -> b ... ·
  at <tick>`), and a re-run with nothing new writes nothing and says `ok:
  nothing changed`. `ctl state --full` (the `state.md` text) carries `agents:`
  and `unknown_sources:`, and `ctl state --json` carries the JSON `agent_view`
  {counts, agents, chart, unknown_sources}; the short `ctl state` block prints
  app, updated, view, project, selected, running_now, needs_you and next, and
  works with BuffDeck closed; `ctl help` lists every command on one line with
  an example and the answer shape; a bad name or command gives `fail:
  <reason>`. `ctl agents` and `--json` keep the P3 lane stats.
- **Drive guide**: [docs/AGENT-DRIVE.md](AGENT-DRIVE.md) is the cold-start
  guide: state, list, open a screen, send, answer, verify.
- **Saved for Astra (not built here)**: the final layout and hierarchy of the
  agent view, any new chart shape, and any board or rail redesign. This card
  keeps the ONE tokens, the current look and one small chart in the P3 shape.
- **Folded view (2 January 2027)**: AGENTS now renders `render_one_agent_drive`
  from `src/agent_drive.rs` + `src/views_one/agent_drive.rs`: Needs queue on
  top, Agents summary tiles, then one card per PC (desk order) with one PC
  line and one row per agent (state, kind/detail/since, age or `last seen`,
  last line with its source). A selected row opens inline detail (Name,
  Detail, Since, State file, Last line, Job or file) with the chat send box,
  two-step Stop confirm and result line. Answer and stop use the existing
  BuffDeck doors; stop refusal and closed-gate text are shown as returned.
  The old `views_one/agents.rs` helpers, `agents.json`, the ctl doors and the
  old 8797 page stay as they are. Look pass is open: the view keeps the ONE
  tokens and Midnight colours only. Pictures in
  `docs/screens/agentview-fold/`.
- **Look**: ONE layout, shared style tokens and the active theme; day and
  night screenshots in `docs/screens/2026-12-25/` (`agents-view-day.png` in
  Daylight and `agents-view-night.png` in Midnight).
- **Files**: `src/agent_view.rs`, `src/views_one/agents.rs`,
  `src/views_one/mod.rs`, `src/agent_stats.rs`, `src/app/tick/buffy.rs`,
  `src/app/view.rs`, `src/app/boot.rs`, `src/buffy_ctl.rs`,
  `src/msg_cli/help.rs`, `docs/AGENT-DRIVE.md`.
## 19. SIDE AGENTS AND THE POLISH CARD (2026-12-26)

The polish card runs on top of the P4 agent view: agents drive BuffDeck first
(start and stop real side agents from the one door), then every ONE screen is
walked in day and night from the real app and made clean. No new features
beyond start and stop; the style tokens and the P4 row format stay.

- **`ctl agents start <lane> <job-file>`**: starts one hidden side agent for a
  job file (`workers::parse_job_file`: JSON `title`/`folder`/`prompt` or plain
  text) in a worker lane. The startable lane on this PC is `kilo` (aliases
  `Kilo`, `kilocode`, `kilo-code`): the run is `kilo run --model
  kilo/kilo-auto/free <prompt>` with no window and no `--auto`, so the job
  cannot change files without approval. One run per lane at a time. A busy lane
  (`lane Kilo is busy: side agent kilo-1 is up ("<title>") · stop it first:
  buffdeck-msg ctl agents stop kilo-1`), a freecode lane (`j-22`: paused
  freecode terminal), a PC lane (`asus`), a Freebuff chat, an unknown lane, a
  missing or empty job file, a missing job folder and a lane that is not
  installed each get `fail: <reason>` (exit 1) and start nothing. Answer:
  `ok: started kilo-1 · Kilo · "<job title>" · pid 1234 · hidden · side agents
  up: 0 -> 1 · log <path>` in well under a second.
- **`ctl agents stop <name>`**: stops one run by its name (`kilo-1`), or by
  lane name when one run is up on that lane: kills the runner and its CLI child
  (`taskkill /F /T` on Windows), waits until the process is gone, removes the
  run and answers `ok: stopped kilo-1 · kilo · "<job title>" · ran 12 s · pid
  1234 stopped · side agents up: 1 -> 0`. A name that is not up gives `fail: no
  side agent named kilo-1 is up · up now: none`; a finished run gives `fail:
  side agent kilo-1 is not up: it already finished · up now: ...`. Under a
  second.
- **Runs and rows**: `src/side_agents.rs` keeps runs in `<loop>/side-agents.json`
  (name, lane, cli, title, job_file, folder, prompt, pid, log, state up/done/
  failed, exit, started_ms, ended_ms); runner specs and logs live in
  `<loop>/side-agents/<name>.run.json` and `<name>.log`. The run is carried out
  by the same exe in runner mode (`buffdeck __side-run <spec>`): it starts the
  CLI hidden with stdout and stderr to the log, waits, and writes the exit code
  and state back (`done` on exit 0, `failed` with `exit <code>`, `-1` when the
  program did not start). A run marked `up` whose runner is gone reads `failed`
  (`process gone`); runs that ended on an earlier day are dropped. Each run is
  one row in `agents.json`: name `kilo-1`, kind `cli`, pc this PC, state
  `working` while it is up (`detail: side agent on Kilo · <job title>`), `done`
  or `failed` after, `since` the start time. While a CLI has side-agent runs
  listed, its fixed CLI row steps aside, so one run is counted once in the
  counts line and the `done today` chart bucket. A stopped run is removed and
  the fixed CLI row comes back.
- **PATH fix (WORKERS screen)**: the workers snapshot now splits PATH on `;`
  and drops quotes (`workers::path_dirs_from`), so a PATH value with one quoted
  run of folders still finds `kilo.exe` in `~/.bun/bin` and `opencode` in the
  pnpm shim folder; `WORKERS` no longer says `NOT INSTALLED` for an installed
  CLI. `side_agents::find_program` uses the same split, accepts Git Bash
  `/c/...` entries and also checks the bun, npm and pnpm bin folders.
- **Polish pass on every ONE screen** (real app on the real home and loop,
  release build, window 1134x1100; day in the Daylight theme, night with
  NIGHT MODE on so the ONE frame uses Midnight without changing the saved
  theme; one PNG each under `docs/screens/2026-12-26/`: `<screen>-day.png` and
  `<screen>-night.png`): `home`, `chats` (HOME scrolled to the Freebuff Chats
  and Freecode Workers cards), `queue` (HOME scrolled to the Freecode worker
  rows), `needs-you`, `team`, `board` (the demo-app folder with 4 tickets),
  `project` (BOARD with card #002 selected), `workers`, `settings`, `agents`;
  plus `agents-side-agent-day.png` (AGENTS while a real `kilo-1` side agent is
  up, at the top of the ASUS group, 4 working). The demo-app board is the
  repo fixture folder opened through `ctl open demo-app`; the rest is the real
  misc2 project and the real flock, lane and CLI sources. Fixes from the pass: AGENTS groups keep working rows first inside
  each PC group (a side agent that is up is at the top of its group, done chats
  last; `views_one::agents::grouped`), the NEEDS YOU footer shows key help only
  while items wait and one calm hint when empty (`needs_you::footer_hint`), the
  WORKERS installed labels are true, and the AGENTS counts line names the
  working count that includes side agents. The AGENTS detail panel, chart,
  blocked list, empty states and tokens are unchanged.
- **First 3 seconds and basics** (release build, real app): window opens and
  paints in under a second with a stable size (no flash or jump); resize,
  minimize and restore, Ctrl+K command palette, night mode toggle and the ctl
  screen switches were checked on the running window.
- **Saved for Astra (not built here)**: the final layout and hierarchy of the
  agent view, any new chart shape (the 24-bar chart stays the P3 shape), any
  board or rail redesign, the narrow-column agent badge on BOARD cards
  (`AGENT · FREECODE LANES · RUNNING` wraps in a 7-column board), the NEEDS
  YOU empty-panel composition, the topbar toast pill in night mode (a short
  `ONE · <SCREEN>.` toast can wrap onto two lines when the BRAIN and NIGHT
  pills share the bar) and the full list of old-screen polish.
- **Files**: `src/side_agents.rs`, `src/agent_view.rs`, `src/workers.rs`,
  `src/views_one/agents.rs`, `src/views_one/needs_you.rs`, `src/main.rs`,
  `src/buffy_ctl.rs`, `src/msg_cli/help.rs`, `docs/AGENT-DRIVE.md`,
  `docs/screens/2026-12-26/`.
