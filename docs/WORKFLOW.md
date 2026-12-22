# Flowkit workflow

## Work split (free Buffy chat vs BuffDeck Code chat)

- The **free Buffy chat** does reading, triage, specs, drafts and the queue.
  It explores the repo, checks history, writes or updates specs and tickets,
  and queues work in a calm order. It does not push code.
- A **BuffDeck Code chat** gets **one clear hands-on job**: code, tests,
  checks and push for that job. It owns its files, keeps its commits
  separate, and reports short results (what changed, checks run, what is
  left).
- One job per Code chat. If a job needs a second part, the Buffy chat queues
  it as the next separate job instead of widening the current one.
- Parallel Code chats stay file-disjoint where possible. Each rebases on the
  latest `main` before push and never overwrites another chat's work.


Flowkit is the standalone version of the workflow from NetworkChuck's video
*How to Actually Code with AI (ft. Matt Pocock)*
(<https://www.youtube.com/watch?v=mU8WKII1gpk>). It turns one idea into shipped,
reviewed work:

**grill with docs → spec → tickets → implement each ticket in a fresh session in
its own git worktree → two-axis review → retro**, plus a scheduled
**architecture pass** (deep modules, one approved refactor per PR)

The kit lives in the top-level [`flowkit/`](../flowkit) folder, separate from the
BuffDeck app. It is a folder of Markdown skills, Markdown templates, and one
Python 3 script with no third-party packages. It works without BuffDeck in any
agent CLI, editor, or terminal. BuffDeck embeds a copy, runs the same CLI, and
adds WORKBENCH buttons, command palette actions, and `buffdeck-msg flow`.

The skills and templates are original summaries written for Flowkit, not copied
text from Matt Pocock's skills repository
(<https://github.com/mattpocock/skills>); see
[`flowkit/README.md`](../flowkit/README.md) for the kit's own guide. The K wave
board is [KANBAN.md](KANBAN.md); the app-wide cost and effort policy is
[COST.md](COST.md).

## What is in the kit

| Path | What it is |
| --- | --- |
| `flowkit/flow.py` | Flowkit CLI (Python 3 standard library only) |
| `flowkit/flow`, `flowkit/flow.cmd` | POSIX and Windows launchers |
| `flowkit/skills/grill-with-docs/SKILL.md` | Align before code: frontier questions, glossary, ADRs |
| `flowkit/skills/domain-modeling/SKILL.md` | `GLOSSARY.md` format and the three ADR tests |
| `flowkit/skills/to-spec/SKILL.md` | Write `docs/specs/<slug>.md` without a second interview |
| `flowkit/skills/to-tickets/SKILL.md` | Cut the spec into vertical tickets with `Blocked by` edges |
| `flowkit/skills/implement/SKILL.md` | Build one ticket in a fresh worktree session: TDD, checks, review |
| `flowkit/skills/implement-spec/SKILL.md` | Drive the whole ticket graph with fresh implementers |
| `flowkit/skills/code-review/SKILL.md` | Automated checks first, two axes: Standards + Spec, merge danger, PR body |
| `flowkit/skills/retro/SKILL.md` | Improve the agent environment, one approved change at a time |
| `flowkit/skills/improve-architecture/SKILL.md` | Deep modules: find shallow modules, tests at the seam, one refactor per PR, daily loop |
| `flowkit/templates/` | `GLOSSARY`, `ADR`, `SPEC`, `TICKET`, `CODING_STANDARDS`, `REVIEW`, `RETRO`, `ARCH-REVIEW`, `PR`, `AGENTS-BLOCK` |
| `flowkit/test_flow.py` | 31 unit tests for the kit CLI |
| `flowkit/README.md` | Standalone kit guide |

## What Flowkit writes in your project

All workflow files live in the project folder, so they are visible in git and in
CODE.

| Path | Purpose |
| --- | --- |
| `GLOSSARY.md` | Domain language for the project |
| `docs/adr/NNNN-slug.md` | Architectural decision records, numbered from `0001` |
| `docs/specs/<slug>.md` | Specifications (Problem, Solution, User Stories, Decisions, Testing, Out of Scope, Further Notes) |
| `docs/tickets/<feature>/NN-slug.md` | Tickets with `What to build`, `Blocked by`, `Status`, acceptance criteria |
| `docs/reviews/` | Two-axis review reports (checks, Standards + Spec, merge danger) and architecture reviews (`arch-<date>-<scope>.md`) |
| `docs/retros/` | Short notes on what changed in the agent environment |
| `docs/CODING_STANDARDS.md` | Rules the Standards review checks |
| `.agents/skills/flow-<name>/SKILL.md` | Installed skills for agents that discover `.agents/skills/` |
| `AGENTS.md` | A short navigation block between `<!-- flowkit:start -->` and `<!-- flowkit:end -->` |

`init` never overwrites an existing file. If `AGENTS.md` already exists, the
block is appended and the rest of the file is kept.

Ticket statuses are `ready-for-agent`, `in-progress`, `review`, `done`, and
`blocked`. A ticket is on the **frontier** when its status is `ready-for-agent`
and every ticket listed in its `Blocked by` line is `done`.

## Standalone use

Requirements: Python 3.8 or newer, `git` on PATH for worktrees, and any agent
CLI.

From your project folder:

```sh
python /path/to/flowkit/flow.py init --install
```

Then start each step. `prompt` prints a complete kickoff prompt for a fresh
agent session. The skill text and templates are inlined, so it works even when
the CLI does not discover `.agents/skills/`.

```sh
# 1. Grill with docs (align before code; optional idea text)
python /path/to/flowkit/flow.py prompt grill --idea "improve the teleprompter"

# Glossary terms and ADRs (the grill updates GLOSSARY.md and writes qualifying ADRs)
python /path/to/flowkit/flow.py glossary add Teleprompter --definition "Scrolling on-screen text for the presenter" --avoid "cue card"
python /path/to/flowkit/flow.py prompt glossary --idea "teleprompter"
python /path/to/flowkit/flow.py adr new "Use SQLite for local state"
python /path/to/flowkit/flow.py prompt adr --idea "store segments in SQLite"

# 2. Small change: implement directly in the same session (use the implement skill).

# 3. Larger change: spec, then tickets
python /path/to/flowkit/flow.py prompt spec --idea "Teleprompter speed control"
python /path/to/flowkit/flow.py spec new teleprompter --title "Teleprompter improvements"
python /path/to/flowkit/flow.py prompt tickets --feature teleprompter
python /path/to/flowkit/flow.py ticket add teleprompter script-scroll --title "Scroll script at reading speed"
python /path/to/flowkit/flow.py ticket add teleprompter speed-control --title "Adjust scroll speed live" --blocked-by "01"

# 4. Fresh-session worktree implement (next ready ticket, or a feature / feature/NN)
python /path/to/flowkit/flow.py implement
python /path/to/flowkit/flow.py implement teleprompter/02

# 5. Two-axis review, retro, and architecture pass
python /path/to/flowkit/flow.py prompt review teleprompter/01
python /path/to/flowkit/flow.py prompt retro teleprompter
python /path/to/flowkit/flow.py prompt arch --idea "workbench module"

# 6. Finish a ticket: remove its clean worktree, then mark it done after merge
python /path/to/flowkit/flow.py worktree rm teleprompter/01
python /path/to/flowkit/flow.py ticket set teleprompter/01 --status done
```

### The steps

- **Grill with docs.** The agent explores the codebase, reads `GLOSSARY.md`,
  `docs/adr/`, and `docs/CODING_STANDARDS.md`, and uses the project's words. It
  asks only the current frontier of questions (questions whose prerequisites
  are settled), in numbered rounds with a recommended answer for each:

  ```text
  ❓ Q1 - <question title>: <question body>

  ➡️ <your recommended answer>
  ```

  It waits for your answers before the next round, adds settled terms to
  `GLOSSARY.md`, and offers an ADR only for a choice that is hard to reverse,
  surprising without context, and a real trade-off (all three must hold).
  Small work (fits in the same session, roughly under 150k tokens) goes straight
  to implement. Larger work goes to spec and tickets.
- **Spec.** Synthesize what is already decided; do not run another interview.
  Use glossary terms, respect ADRs, confirm the test seams, and write
  `docs/specs/<slug>.md`. Describe behavior, not file paths or code snippets
  (a decision-rich prototype snippet is the exception). Name what is out of
  scope.
- **Tickets.** Split the spec into user-approved, agent-sized **vertical
  tracer-bullet** tickets: each ticket is a complete, independently demoable
  path through the layers, not a layer-only task. Put prefactoring first, state
  the `Blocked by` edges, and write `docs/tickets/<feature>/NN-<slug>.md` with
  `Status: ready-for-agent` and acceptance criteria. Each ticket must fit one
  fresh session (about 150k tokens of context and work); split anything bigger.
  For a wide mechanical refactor, use expand → migrate in blast-radius batches →
  contract instead of forcing fake vertical slices.
- **Fresh-session worktree implement.** `implement` checks the ticket is not
  done and not blocked (blockers must be `done`; `--force` overrides). It
  creates or reuses a git worktree at
  `<base>/<repo>-<feature>-<NN>-<slug>` on a new branch `flow/<feature>-<NN>`,
  where `<base>` is `--worktrees`, then `FLOWKIT_WORKTREES`, then
  `$FLOWKIT_HOME/worktrees`, then `~/.flowkit/worktrees`. It sets the ticket
  `Status` to `in-progress` and prints the implement prompt. Start a **fresh
  agent session in that worktree folder** with the prompt. The prompt names the
  base commit as a SHA and asks for the two-axis review on `git diff
  <sha>...HEAD`, so the self-review sees the ticket's commits. It also prints
  the absolute kit command to set the ticket to `review`. The prompt asks for
  TDD at the agreed seams, focused checks while working, the full suite before
  handoff, a clear commit on the ticket branch, and no unrelated refactors.
  The human sets `done` after merge. If `worktree rm` removed the worktree but
  the branch `flow/<feature>-<NN>` remains, `implement` attaches a new worktree
  to that branch; a `done` ticket is refused unless `--force` is given. Review
  and retro reports are always written in the main project's `docs/reviews/`
  or `docs/retros/` folder, not in the worktree.
- **Two-axis review.** `prompt review <ref>` reviews the diff from a fixed
  point (default: merge-base with `main` or `master`). It runs two separate
  reviews in parallel and reports them **side by side**, never blended or
  reranked:

  | Axis | Question | Checks |
  | --- | --- | --- |
  | **Standards** | Is it built right? | Repo standards, `docs/CODING_STANDARDS.md`, and a smell baseline (duplication, long functions, primitive obsession, unclear names, hard-coded secrets, missing tests); cites the rule or smell and the hunk |
  | **Spec** | Is it the right thing? | Missing or partial requirements, scope creep, wrong implementation; cites the spec line |

  Automated checks (types, tests, linters, formatter) run **first**; each exact
  command, exit code, and test count is recorded. The report gives the worst
  issue per axis and writes `docs/reviews/`. Human triage uses **merge danger**,
  not diff size: **Door** (one-way or two-way: can a revert undo the
  consequences?) and **Blast radius** (how severe and wide is the impact if it
  goes wrong?). A two-way door with a small blast radius can get a lighter
  review; a one-way door with a large blast radius needs close scrutiny. The
  report ends with the PR-ready body from `PR.md`: visual summary (before/after),
  execution evidence (commands, exit codes, test counts), merge danger,
  rollback, and the human review note.
- **Retro.** Look at the session and its diff for struggles. Propose
  improvements to the agent's **environment**, rank them, and wait for the user
  to pick one before changing anything. Route by kind: a navigation pointer in
  a file the agent already reads, a deterministic check (lint, type, test,
  pre-commit, CI), an adjustment to `docs/CODING_STANDARDS.md`, or moving
  steering out of oversized `AGENTS.md`/`CLAUDE.md` files into standards,
  checks, and pointers. Prefer a check over prose for mechanical rules. Retro
  never fixes code and never installs hooks by itself.
- **Architecture pass (deep modules).** `prompt arch [--idea SCOPE]` builds an
  `improve-architecture` prompt (skill + `ARCH-REVIEW.md` + `PR.md`). It finds
  **shallow modules** (interfaces almost as complex as their implementation)
  and proposes **deep modules** (small interface over a large hidden
  implementation), with tests at the new seam. The review pass writes at most
  three ranked findings to `docs/reviews/arch-<date>-<scope>.md` and recommends
  one refactor; it edits no code. After the human approves one finding, the
  refactor ships as one small PR (expand → migrate → contract, no behavior
  changes) with execution evidence and merge danger. Run it as a daily
  scheduled job: at most one small PR per run, only after approval, skipped
  while the previous PR is open, and never merged or deployed by the agent.

### Context hygiene, checks, and effort

- **Smart zone.** Keep one session under roughly 150k tokens. Tickets are sized
  to fit one fresh session. Broad exploration goes to fresh sub-agents or a
  separate exploration session; only findings come back. Start a new session
  when context is full or the task changes.
- **Verification.** Automated checks (types, tests, linters, formatter) are the
  gate; paste exact commands, exit codes, and test counts as execution
  evidence. Prefer a check over prose when a rule can be enforced mechanically.
- **Effort policy.** Default reasoning effort follows the BuffDeck cost policy
  (`src/effort.rs`): **medium** by default and for code exploration, **high**
  only for deep work (research, debugging, performance, verification), and
  **max/ultra** reserved for rare, hardest work.

### Video workflow map

Every part of the video *How to Actually Code with AI (ft. Matt Pocock)* maps to
a Flowkit file and a BuffDeck tie-in:

| Video step | Flowkit (standalone) | BuffDeck tie-in |
| --- | --- | --- |
| Shared language | `GLOSSARY.md`, `domain-modeling` skill, `glossary` command | `prompt glossary` action, `flow-glossary` |
| Grill with docs | `prompt grill`, `grill-with-docs` skill | `GRILL` / `flow-grill` loads the prompt into a fresh Freebuff chat |
| ADRs | `adr new`/`prompt adr`, `domain-modeling` skill, `ADR.md` | `ADR` / `flow-adr` |
| Small = implement now; large = spec → tickets | grill stops at ~150k-token fit; `prompt spec`, `prompt tickets`, `SPEC.md`, `TICKET.md` | `SPEC`, `TICKETS` actions (`flow-spec`, `flow-tickets`) |
| Smart/dumb zone + sub-agents | Context hygiene in `implement`, `implement-spec`, `to-tickets`; fresh session per ticket | `IMPLEMENT` opens the fresh chat in the ticket worktree |
| Effort: medium default, high deep work, max/ultra reserved | Every prompt, skill, and the `AGENTS.md` block | `src/effort.rs` hints in CONFIG, DECK, WORKBENCH |
| Verification + automated checks | `implement` TDD/checks; `code-review` automated checks first; `REVIEW.md` evidence table | logs and `prompt_file=` copy in `<buffdeck-home>/flow-prompts/` |
| Parallel agents in worktrees | `implement`, `implement-spec`, `worktree rm` | `flow-implement` creates the worktree and opens the chat there |
| Two-pass review + PR evidence + merge danger | `code-review` skill (Standards + Spec), `REVIEW.md`, `PR.md` | `REVIEW` / `flow-review` prompt |
| Human review by merge danger | `Merge danger` section (Door, Blast radius) + Triage | The human reads `flow-prompts/<project>-review.md` before pressing Enter |
| Retro | `retro` skill, `RETRO.md`, `prompt retro` | `RETRO` / `flow-retro` |
| Deep modules + `improve-codebase-architecture` daily PR loop | `improve-architecture` skill, `ARCH-REVIEW.md`, `PR.md`, `prompt arch` | `ARCH` / `flow-arch`; schedule it with `buffdeck-msg flow prompt arch` from a daily job or conductor |
| Trust ladder + deterministic CI/CD | Reports first, PR after approval; checks gate; no auto-merge | Freebuff stays human-started; BuffDeck never sends prompts or merges by itself |
| Merge and deploy | Left to the human | Human presses Enter, opens the PR, merges, deploys |

### Command reference

Every command accepts `--project DIR` (default: current folder) and `--json`.
With `--json`, stdout is one JSON object: `{"ok": true, "summary": "...", ...}`,
or `{"ok": false, "error": "..."}` with exit code 1.

| Command | What it does |
| --- | --- |
| `init [--install] [--force]` | Create missing Flowkit docs and the `AGENTS.md` block; `--install` also installs skills |
| `install [--force]` | Copy skills to `.agents/skills/flow-<name>/SKILL.md` (existing files are skipped unless `--force`) |
| `status` | Glossary terms, ADRs, specs, tickets, frontier, next ticket |
| `glossary add <term> --definition TEXT [--avoid TEXT] [--update]` | Add or update one glossary term |
| `glossary list` | List glossary terms |
| `adr new <title> [--status accepted]` | Write the next numbered ADR |
| `adr list` | List ADRs |
| `spec new <slug> [--title TEXT]` | Create a spec file from the template |
| `spec list` | List specs |
| `tickets [--feature SLUG]` | List tickets, blockers, ready frontier, next ticket |
| `ticket add <feature> <slug> --title T [--what TEXT] [--blocked-by "01,02"]` | Create a ticket file |
| `ticket set <feature>/<NN> --status S` | Set one ticket's status (`ready-for-agent`, `in-progress`, `review`, `done`, `blocked`) |
| `prompt <step> [--idea TEXT] [--feature SLUG] [REF] [--base REF]` | Print a complete kickoff prompt for `grill`, `glossary`, `adr`, `spec`, `tickets`, `review`, `retro`, or `arch` (`--idea` is the optional focus or scope) |
| `implement [REF] [--force] [--base REF] [--worktrees DIR]` | Create or reuse the ticket worktree, mark it `in-progress`, and print its prompt |
| `worktree rm <feature>/<NN> [--force]` | Remove a clean ticket worktree (the branch stays) |

`REF` is `feature` or `feature/<NN>` (also `feature/<NN>-slug`).

### Environment variables

| Variable | Meaning |
| --- | --- |
| `FLOWKIT_HOME` | Kit home for worktrees (default `~/.flowkit`) |
| `FLOWKIT_WORKTREES` | Override just the worktree base folder (default `$FLOWKIT_HOME/worktrees`) |
| `FLOWKIT_DIR` | BuffDeck only: run a specific `flowkit/` folder instead of the source, installed, or embedded copy |
| `FLOWKIT_PYTHON` | BuffDeck only: Python command to use (for example `py -3`) |

## BuffDeck actions

BuffDeck only launches the standalone kit. It does not keep a second copy of the
workflow logic.

### WORKBENCH strip

The WORKBENCH **Freebuff center** has a **WORKFLOW · FLOWKIT** card. It has one
text box, `wbflow` (placeholder
`idea · feature slug · feature/01 (optional)`), and ten buttons:

`INIT` · `GRILL` · `GLOSSARY` · `ADR` · `SPEC` · `TICKETS` · `IMPLEMENT` ·
`REVIEW` · `RETRO` · `ARCH`

Actions run in the selected WORKBENCH project folder. Every step except `INIT`
first runs `init --install` in that folder, so a new project gets the docs, the
`AGENTS.md` block, and the skills automatically. `INIT` only sets up the project
and shows a toast.

| Action | Text box (`wbflow`) | What happens |
| --- | --- | --- |
| `INIT` (`flow-init`) | ignored | Runs `init --install`; shows the summary toast |
| `GRILL` (`flow-grill`) | optional idea | `prompt grill [--idea TEXT]`; loads the prompt into a fresh Freebuff chat in the project |
| `GLOSSARY` (`flow-glossary`) | optional term or focus | `prompt glossary [--idea TEXT]`; loads the prompt into a fresh Freebuff chat |
| `ADR` (`flow-adr`) | optional decision | `prompt adr [--idea TEXT]`; loads the prompt into a fresh Freebuff chat |
| `SPEC` (`flow-spec`) | required: idea or feature slug | `prompt spec --idea TEXT`; loads the prompt into a fresh Freebuff chat and names the target spec file |
| `TICKETS` (`flow-tickets`) | optional feature slug (default: newest spec) | `prompt tickets [--feature SLUG]`; loads the prompt into a fresh Freebuff chat |
| `IMPLEMENT` (`flow-implement`) | optional `feature` or `feature/NN` (default: next ready ticket) | Runs `implement`; creates or reuses the ticket worktree, marks it `in-progress`, and opens the fresh Freebuff chat **in the worktree** with the prompt |
| `REVIEW` (`flow-review`) | optional `feature` or `feature/NN` | `prompt review [REF]`; loads the two-axis review prompt into a fresh Freebuff chat |
| `RETRO` (`flow-retro`) | optional `feature` or `feature/NN` | `prompt retro [REF]`; loads the retro prompt into a fresh Freebuff chat |
| `ARCH` (`flow-arch`) | optional scope or module name | `prompt arch [--idea TEXT]`; loads the deep-modules architecture prompt into a fresh Freebuff chat and names the report file |

`SPEC` needs text in the WORKFLOW box first (an idea or a feature slug). A
Flowkit error (for example "blocked by …", missing spec) shows as a toast and
in the log.

### How a prompt reaches Freebuff

1. The action runs the kit CLI and gets the prompt from its JSON output.
2. BuffDeck checks the normal Freebuff gates: the Freebuff CLI slot is on, the
   fair-use acknowledgement is set, and the 2 Desktop account rule passes. It
   also needs a free normal chat tab; incognito tabs are never reused.
3. BuffDeck opens a fresh Freebuff chat in the project folder (or the ticket
   worktree for `IMPLEMENT`) and opens VISUAL → CHAT with the prompt loaded in
   the composer (`chat`). The composer is one line high, so BuffDeck also saves
   a readable copy of the full prompt at
   `<buffdeck-home>/flow-prompts/<project>-<step>.md` (the log line includes
   `prompt_file=`). Open that copy after the step runs to read the whole prompt
   before you press Enter.
4. **The human checks the prompt and presses Enter.** BuffDeck never sends a
   Flowkit prompt to Freebuff by itself. This is the same rule as computer-use
   handoffs.

If Freebuff is off, the acknowledgement is missing, no normal tab is free, or
the chat does not open, BuffDeck copies the prompt to the clipboard and shows a
toast that says why. Worktrees and docs are already written at that point, and
the prompt can also be printed again with `buffdeck-msg flow prompt <step>`
(for `IMPLEMENT`, run `buffdeck-msg flow implement <ref>` or click the action
again).

### Command palette actions

The command palette (Ctrl+K) has ten actions in the **Workflow** group, all on
the Workbench screen and with no default keys:

`flow-init`, `flow-grill`, `flow-glossary`, `flow-adr`, `flow-spec`,
`flow-tickets`, `flow-implement`, `flow-review`, `flow-retro`, `flow-arch`.

They call the same handler as the strip buttons, so they use the same `wbflow`
text and the same project folder. You can assign keys to them in CONFIG →
SHORTCUTS like any other action.

### `buffdeck-msg flow`

`buffdeck-msg flow <command> [args...]` runs `flow.py` locally in the current
folder. It works when BuffDeck is closed. With no arguments it prints the kit
help.

```sh
buffdeck-msg flow status --json
buffdeck-msg flow prompt grill --idea "improve teleprompter" --project ~/Projects/demo
buffdeck-msg flow implement teleprompter/01 --project ~/Projects/demo
```

`--json` output is passed through untouched. A `--json` error keeps the kit's
JSON error object on stdout and exits 1, so scripts can parse it. Other errors
go to stderr as `buffdeck-msg: <message>` with exit 1.

## Architecture and code map

| Piece | Where |
| --- | --- |
| Standalone kit (source of truth) | `flowkit/` (skills, templates, `flow.py`, tests, README) |
| Rust bridge | `src/flowkit.rs`: `FLOW_STEPS`, `KIT_FILES` (23 embedded files), `FlowOut`, `kit_dir`, `install_kit_to`, `python_command`, `run_flow`, `run_flow_cli_status`, `save_prompt_copy` |
| WORKBENCH actions and strip | `wb_flow_action`, `wb_flow_open_session`, `flow_action_args`, and the `WORKFLOW · FLOWKIT` card in `src/views_workbench/` |
| Action registry | `src/actions.rs` (group `Workflow`, ids `flow-*`) and the `flow-*` arm in `AppView::run_action` (`src/app/`) |
| Input and startup hook | `wbflow` in `INPUT_IDS` (`src/app/`, now 75 entries); `BUFFDECK_DEV_WB_FLOW` / `BUFFDECK_DEV_WB_FLOW_ARG` in debug builds |
| Local helper CLI | `buffdeck-msg flow` in `src/msg_cli/flow.rs` (`FLOW_HELP`, `flow_cli`) (RF wave split) |

How the bridge finds the kit:

1. `FLOWKIT_DIR` when set and it contains `flow.py`.
2. The source checkout's `flowkit/` folder (development builds).
3. An installed copy next to the binary: `<exe-dir>/flowkit/`,
   `<exe-dir>/../share/buffdeck/flowkit/`, or `<exe-dir>/../share/flowkit/`.
4. Otherwise it writes the embedded copy to `<buffdeck-home>/flowkit` and runs
   that. Files are rewritten only when their bytes differ.

Python is found through `FLOWKIT_PYTHON`, then `python3`, then `python`, and
`py -3` on Windows. On Windows the child process uses `CREATE_NO_WINDOW` so no
console window flashes. The bridge sets `PYTHONIOENCODING=utf-8` and
`PYTHONUTF8=1`.

`run_flow(project, args)` adds `--project <dir> --json` and returns a parsed
`FlowOut` (`ok`, `error`, `summary`, `step`, `feature`, `ticket`, `title`,
`file`, `worktree`, `branch`, `status`, `prompt`, `base`, `reused`). Any
`ok: false` result or non-JSON failure becomes an `Err` with the kit's message.
`run_flow_cli_status(args)` returns `(success, stdout, stderr)` for
`buffdeck-msg flow`.

The embedded copy means an installed BuffDeck binary can still launch Flowkit
when the `flowkit/` folder is not beside it. The `flowkit/` folder next to the
source stays the single place to edit skills, templates, and CLI behavior.

### Development hook

Debug builds accept `BUFFDECK_DEV_WB_FLOW=<step>` (and optional
`BUFFDECK_DEV_WB_FLOW_ARG=<text>`) at startup. It fills `wbflow` and runs one
workflow action, like a click on a strip button. The e2e `flow` suite uses it.
The log prints lines in the `workflow` area, for example:

```text
[workflow] flow action: step=grill project=... ticket=- worktree=... tab=0 composer_chars=5312 prompt_file=.../flow-prompts/grill-app-grill.md
[workflow] flow action: step=implement project=... ticket=teleprompter/01 worktree=... tab=0 composer_chars=7258 prompt_file=.../flow-prompts/impl-app-implement.md
```

## Safety and limits

- Flowkit writes docs, prompts, and git worktrees. It does not call a model. You
  or BuffDeck start the agent session.
- The chat composer is one line high and clips long text. BuffDeck saves a
  readable copy of every loaded prompt at
  `<buffdeck-home>/flow-prompts/<project>-<step>.md`; open it to check the whole
  prompt before you press Enter in Freebuff.
- BuffDeck never auto-sends Flowkit prompts to Freebuff. The prompt waits in the
  composer for you to check and press Enter. Freebuff fair-use gates and the
  1 CLI + 1 Desktop hard cap still apply, and incognito tabs are never used.
- Worktrees are local git worktrees. There is no GitHub API, no issue-tracker
  sync, no automatic merge, and no automatic hook install.
- The installed skills are a convenience for agents that discover
  `.agents/skills/`. `flow.py prompt` is the portable path and includes the
  skill and template text inline.
- The prompt is guidance only: Flowkit and BuffDeck never change a CLI's
  reasoning effort. The effort policy (medium default and code exploration,
  high only for deep tasks, max/ultra reserved) is text in the skills and
  prompts; see [USING-PROVIDERS.md](USING-PROVIDERS.md#reasoning-effort-and-cost).
- `worktree rm` refuses dirty worktrees unless `--force` is given, keeps the
  branch, and never removes the main worktree.
- Tested on Windows (`python flowkit/test_flow.py`, 31 passed; `cargo test`).
  The earlier WSL Ubuntu run passed 30 before the `arch` step was added. The
  `flow.cmd` wrapper is a two-line launcher and was not run under `cmd.exe`.

## Tests

| Check | What it covers |
| --- | --- |
| `python flowkit/test_flow.py` | 31 kit tests: init/install (9 skills including `improve-architecture`), glossary, ADR numbering, specs, ticket parsing (including bulleted Status / Blocked by) and frontier, blocked/done implement guards, worktree create/reuse/remove and reattach, base-SHA implement prompt and absolute ticket command, prompts for every step (including `arch` deep-modules prompt and PR evidence in review), report paths, status, JSON errors |
| `cargo test --bin buffdeck flowkit::` | 7 bridge tests: `FlowOut` JSON parsing, `KIT_FILES` (including a drift check against the source `flowkit/` folder), embedded install and refresh, `FLOWKIT_DIR`, the readable prompt copy name and file, and a real `init` + `prompt grill` run when Python is available |
| `cargo test --bin buffdeck actions::` | 9 action tests, including one `flow-<step>` action for every `FLOW_STEPS` entry |
| `cargo test --bin buffdeck flow_action` | 4 tests for the step-to-CLI argument mapping in `views_workbench` (including `arch`) |
| `cargo test --bin buffdeck flow_cli_tests` | 4 tests for `buffdeck-msg flow` help, argument handling, newline handling, and JSON errors on stdout |
| `./scripts/e2e.sh flow` | The `flow` e2e suite (31st suite): kit CLI flow on a temp git repo plus the WORKBENCH actions loaded into a fake Freebuff composer with no auto-send; `flow-strip.png` (WORKBENCH workflow card), `flow-grill.png`, and `flow-implement.png` screenshot checks |

The `flow` suite was added with this feature and passes on its own in WSL
Ubuntu (`./scripts/e2e.sh flow`, 6 checks: `flow-kit`, `flow-grill`,
`flow-implement`, `flow-init`, `flow-strip`, `flow-cli`). Its screenshots were
reviewed before `arch` was added: the WORKFLOW · FLOWKIT card showed the input
and its buttons, and the chat composer showed one clipped line of the prompt
with no overflow. That review was in a headless Linux window, not in a native
Windows window. The `ARCH` button and the card's new description line were
compile-checked and unit-tested only; the e2e screenshot was not retaken for
this card. A full `./scripts/e2e.sh all` run after adding the suite was not
recorded.
