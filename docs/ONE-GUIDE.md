# ONE — one-page guide

ONE is the simple layout: **HOME, BOARD, TEAM, SETTINGS**. One folder is
the truth. Old screens stay under **SETTINGS → Advanced → OPEN OLD SCREENS**;
top bar **ONE** returns to ONE. Old screens are the default until you switch.

## The 6 words

| Word | Means |
| --- | --- |
| Project (Directory = Factory) | One folder on disk = one project = one factory. Its board, tickets, specs, runs and usage live in that folder. |
| Idea/Ticket | One sentence from you becomes a card. A ticket moves `IDEA → PLAN → BUILD → REVIEW → DONE`. |
| Buffy (manager) | Runs the loop: sizes the idea, assigns tickets, checks reviews, and moves work when a model runs out. |
| Assistant | Your helper. It starts and opens projects, explains a step, and tells you what happened. It does not edit code or change a spec. |
| Team (crew) | Buffy, the Assistant, the lead, the companion and two fallbacks. TEAM is the only place for agents, models and fallbacks. |
| Takeover | You type directly to the agent on a card. Automatic takeover is OFF until you switch it on in TEAM. |

## The 2 files you need

- `AGENTS.md` — where to start and the rules for a fresh reader (60 lines max).
- `context.md` — goal, decisions and current state.
- Everything else is the model's job; `.buffdeck/` holds caches, runs and usage only, and deleting it loses nothing.

## Start, open, continue

- **Start:** HOME box `$ what do you want to build?` + **START** (Enter works).
  BuffDeck makes `~/Projects/<slug>`, the brain files, card `001` in GRILLING, and opens BOARD with no provider/model/engine question.
- **Open:** HOME search line `$ find a project by folder name`, the
  `$ open folder <path>` line + **OPEN FOLDER**, or **Find a project**.
- **Continue:** click a project row or **GO TO HOME** from an empty BOARD.
- **Few projects:** HOME shows at most 4 factories (pinned first); the rest
  stay behind one search line (at most 8 rows).
- **Archive, never delete:** BOARD **ARCHIVE** / **UNARCHIVE** hides or
  restores the folder. Folder and files always stay.

## The 4 screens

- **HOME:** start box, at most 4 factories, project search, `Open folder…`,
  and the Assistant (`$ ask the assistant — start, open, explain, digest` + **ASK**).
- **BOARD:** ribbon `1 IDEA → 2 PLAN → 3 BUILD → 4 REVIEW → DONE`, one main
  action (**ANSWER QUESTIONS**, **APPROVE SPEC**, **START BUILDING**,
  **WATCH BUILDING**, **REVIEW & FINISH**, **ADD AN IDEA**, **ALL DONE**),
  7 columns plus **NEEDS YOU**. Pick a card for the work pane. Note box +
  **SAVE NOTE** writes `context.md`. **ARCHIVE** / **UNARCHIVE** and
  **OPEN OLD WORKBENCH** sit on BOARD.
- **TEAM:** Buffy and Assistant model picks (**AUTO — FREE FIRST** or
  **BUILT-IN RULES**), live crew rows, free supply count, **REFRESH**,
  **START NEXT**, and switches: **Keep 4 factories in motion**, **Takeover
  when I'm away**, **Auto model fallback** (both Freebuff acks; never paid),
  and free training-notice consent.
- **SETTINGS:** **Accounts** (1–2 accounts, **OPEN ACCOUNTS IN CONFIG**),
  **Privacy & consent** (**OPEN PRIVACY IN CONFIG**), **Appearance** (theme,
  reduce motion), **Advanced** (**OPEN OLD SCREENS**), and **Models**
  (**OPEN TEAM**). No model picker lives outside TEAM.

## Walk test

**LINT FOLDER** on BOARD runs the folder walk test. A fresh reader must
answer: where do I start, what is next, what state is each ticket in, where
is the evidence. It prints `Walk test: N of 5 checks passed` and one line per
check. Terminal (works closed): `buffdeck-msg one walktest <dir>` and `one board <dir>`.

## When a model runs out

- A Freebuff picker picks the next **free** row and sends `Up Enter`; a
  **Paid plan** row is never picked. A training-notice row needs consent.
- A busy session writes zero bytes and moves the card to the next crew
  member (companion or fallback). It never presses "take over" for you.
- Dry run: `buffdeck-msg one fallback --dry tests/fixtures/one/picker_freebuff_limit.txt`.
- TEAM switches gate live fallback: both Freebuff fair-use acks and **Auto
  model fallback** must be on.

## Team alongside you

The crew plan starts with a lead, a companion and two fallbacks. The companion
reviews the next ticket, preps the next step, or takes over on a stall; it
never runs a duplicate build. Buffy picks the next step from ready crew rows;
zero Freebuff engines are needed. A factory has one home PC; another PC shows
`Runs on <PC>`.

## Factories, accounts, and undo

Up to 4 factories stay in motion (pinned first, then hot from recent token
use). The 5th pin is refused: "4 factories max — unpin one first." Usage per
directory is an estimate (`~N tokens (estimated)`), not a bill. Accounts
switch both platforms at once from old CONFIG (1–2 accounts; a 2nd is held,
not logged in). Archive never deletes; the old local spelling fix keeps its
free undo in the old screens.

## Terminal directory actions (BuffDeck closed)

`buffdeck-msg one start <dir> "<idea>"`, `one open <dir>`, `one list [--all]`,
`one archive <dir>`, `one unarchive <dir>` change the same `known_dirs` and
`last_cwd` state as the UI. `one run <dir> [--pc <PC>]` waits on REMOTE-1.

## Where to look

- Spec: [ONE-SPEC.md](ONE-SPEC.md) · build board: [ONE-KANBAN.md](ONE-KANBAN.md)
- Code: `src/views_one/` (screens), `src/folder.rs` (directory), `src/board.rs`
  (tickets), `src/fallback.rs` (picker), `src/msg_cli/one.rs` (CLI).
