# Flowkit

Flowkit is a standalone AI coding workflow kit. It turns one idea into shipped,
reviewed work:

**grill with docs → spec → tickets → implement each ticket in a fresh session
in its own git worktree → two-axis review → retro**, plus a scheduled
**architecture pass** (deep modules, one approved refactor per PR).

It lives outside BuffDeck on purpose: a folder of Markdown skills, Markdown
templates, and one Python 3 script with no third-party dependencies. Use it
from any agent CLI, any editor, or a terminal. BuffDeck adds buttons and
commands that launch the same kit.

The workflow follows Matt Pocock's skills method as shown in NetworkChuck's
video *How to Actually Code with AI (ft. Matt Pocock)*
(https://www.youtube.com/watch?v=mU8WKII1gpk, see also
https://github.com/mattpocock/skills). The skills and templates here are
original summaries written for Flowkit.

## What is in the kit

```
flowkit/
  flow.py                 the CLI (Python 3 standard library only)
  flow                    POSIX launcher (python3 flow.py "$@")
  flow.cmd                Windows launcher (python "%~dp0flow.py" %*)
  skills/
    grill-with-docs/      align before code: frontier questions, glossary, ADRs
    domain-modeling/      GLOSSARY.md format and the three ADR tests
    to-spec/              write docs/specs/<slug>.md (no second interview)
    to-tickets/           cut the spec into vertical tickets with blocked-by edges
    implement/            build one ticket in a fresh worktree session, TDD, review
    implement-spec/       drive the whole ticket graph with fresh implementers
    code-review/          automated checks first, two axes: Standards + Spec, merge danger, PR body
    retro/                improve the agent environment, one approved change at a time
    improve-architecture/ deep modules: find shallow modules, propose one refactor per PR
  templates/
    GLOSSARY.md  ADR.md  SPEC.md  TICKET.md  CODING_STANDARDS.md
    REVIEW.md  RETRO.md  ARCH-REVIEW.md  PR.md  AGENTS-BLOCK.md
  test_flow.py            unit tests for flow.py
```

## Requirements

- Python 3.8 or newer (no packages).
- `git` on PATH for worktrees (`implement` and `worktree rm`).
- An agent CLI (Freebuff CLI, Claude Code, Codex, OpenCode, Kilo, …).

## Quick start (standalone)

From your project folder:

```sh
python /path/to/flowkit/flow.py init --install
```

`init --install` creates the project docs (never overwriting existing files):

- `GLOSSARY.md`
- `docs/CODING_STANDARDS.md`
- `docs/adr/`, `docs/specs/`, `docs/tickets/`, `docs/reviews/`, `docs/retros/`
- an AGENTS.md block that points agents at those docs
- `.agents/skills/flow-*/SKILL.md` installed skills

Then launch each step. `prompt` prints a complete kickoff prompt for a fresh
agent session (the skill and templates are inlined, so it works even if your
CLI does not discover skills):

```sh
python /path/to/flowkit/flow.py prompt grill --idea "improve the teleprompter"
python /path/to/flowkit/flow.py prompt glossary --idea "teleprompter"
python /path/to/flowkit/flow.py prompt adr --idea "store segments in SQLite"
python /path/to/flowkit/flow.py prompt spec --idea "Teleprompter scrolling"
python /path/to/flowkit/flow.py prompt tickets --feature teleprompter-scrolling
python /path/to/flowkit/flow.py implement            # next ready ticket
python /path/to/flowkit/flow.py prompt review teleprompter-scrolling/01
python /path/to/flowkit/flow.py prompt retro teleprompter-scrolling
python /path/to/flowkit/flow.py prompt arch --idea "workbench module"
```

`implement <feature>/<NN>` is the fresh-session worktree step:

1. It checks the ticket is not blocked (blockers must be `done`) and not
   `done` (`--force` overrides both), then makes sure it is ready or in progress.
2. It creates a git worktree in `<worktrees base>/<repo>-<feature>-<NN>-<slug>`
   on branch `flow/<feature>-<NN>` (a new branch, or attaching to an existing
   branch kept by `worktree rm`), or reuses the worktree if it already exists.
3. It sets the ticket **Status** to `in-progress`.
4. It prints the worktree, branch, and the implement prompt. The prompt names
   the base commit SHA for `git diff <sha>...HEAD`, the absolute kit command
   for `ticket set <feature>/<NN> --status review`, and the main checkout's
   ticket path. Start a **fresh agent session in the worktree folder** and
   give it that prompt.

When the ticket is finished, `worktree rm <feature>/<NN>` removes the clean
worktree (the branch stays until you merge it). Set the ticket to `done` after
merge:

```sh
python /path/to/flowkit/flow.py ticket set teleprompter-scrolling/01 --status done
```

## Small vs large work

- **Small change** (fits in the same session as the grill, roughly under 150k
  tokens): `prompt grill` → implement directly with the `implement` skill on the
  current branch → two-axis review → retro.
- **Larger change**: `prompt grill` → `prompt spec` → `prompt tickets` →
  `implement` each ready ticket in a fresh worktree session (or use the
  `implement-spec` skill to drive the whole graph) → `prompt review` → retro.

Keep context in the smart zone: one ticket fits about 150k tokens of work, broad
exploration goes to fresh sub-agents, and a new session starts when context is
full. Automated checks (types, tests, linters) are the gate; every review and
PR body records exact commands, exit codes, and test counts, plus merge danger
(one-way or two-way door, blast radius).

Default reasoning effort is **medium**, also for code exploration. Use **high**
only for deep work (research, debugging, performance, verification); keep
**max/ultra** reserved.

## Architecture pass (deep modules)

`flow.py prompt arch [--idea SCOPE]` builds an `improve-architecture` prompt
(skill + `ARCH-REVIEW.md` template + `PR.md` template). The agent finds shallow
modules (interfaces almost as complex as their implementation), writes a ranked
report to `docs/reviews/arch-<date>-<scope>.md`, and recommends **one** refactor.
No code changes in the review pass. After the human approves a finding, the
refactor ships as one small PR with tests at the new seam, execution evidence,
and merge danger. Run it as a daily scheduled job that opens at most one small
PR per run, skips while a previous PR is open, and never merges or deploys.

```sh
python /path/to/flowkit/flow.py prompt arch --idea "billing module"
```

## Project files

| Path | Purpose |
| --- | --- |
| `GLOSSARY.md` | Domain language for the project |
| `docs/adr/NNNN-slug.md` | Architectural decision records (numbered from 0001) |
| `docs/specs/<slug>.md` | Specifications (Problem, Solution, User Stories, Decisions, Testing, Out of Scope) |
| `docs/tickets/<feature>/NN-slug.md` | Tickets with `What to build`, `Blocked by`, `Status`, acceptance criteria |
| `docs/reviews/` | Two-axis review reports (checks, Standards + Spec, merge danger) and architecture review reports |
| `docs/retros/` | Short retro notes (what changed in the environment) |
| `docs/CODING_STANDARDS.md` | Rules the Standards review checks |
| `.agents/skills/flow-*/SKILL.md` | Installed skills for skill-capable agents |
| `AGENTS.md` | Navigation block between `flowkit:start` and `flowkit:end` |

Ticket statuses: `ready-for-agent`, `in-progress`, `review`, `done`, `blocked`.
A ticket is on the **frontier** when its status is `ready-for-agent` and every
`Blocked by` ticket is `done`.

## Command reference

Every command accepts `--project DIR` (default: current folder) and `--json`
(one JSON object on stdout: `{"ok": true, "summary": "...", ...}`, or
`{"ok": false, "error": "..."}` with exit code 1).

| Command | What it does |
| --- | --- |
| `init [--install] [--force]` | Create missing Flowkit docs and the AGENTS.md block; `--install` also installs skills |
| `install [--force]` | Copy skills to `.agents/skills/flow-<name>/SKILL.md` (existing files skipped unless `--force`) |
| `status` | Glossary terms, ADRs, specs, tickets, frontier, next ticket |
| `glossary add <term> --definition TEXT [--avoid TEXT] [--update]` | Add or update one glossary term |
| `glossary list` | List glossary terms |
| `adr new <title> [--status accepted]` | Write the next numbered ADR |
| `adr list` | List ADRs |
| `spec new <slug> [--title TEXT]` | Create a spec file from the template |
| `spec list` | List specs |
| `tickets [--feature SLUG]` | List tickets, blockers, ready frontier, next ticket |
| `ticket add <feature> <slug> --title T [--what TEXT] [--blocked-by "01,02"]` | Create a ticket file |
| `ticket set <feature>/<NN> --status S` | Set one ticket's status |
| `prompt <step> [--idea TEXT] [--feature SLUG] [REF] [--base REF]` | Print a complete kickoff prompt: `grill`, `glossary`, `adr`, `spec`, `tickets`, `review`, `retro`, `arch` (`--idea` is the optional focus or scope) |
| `implement [REF] [--force] [--base REF] [--worktrees DIR]` | Create or reuse the ticket worktree, mark it `in-progress`, print its prompt |
| `worktree rm <feature>/<NN> [--force]` | Remove a clean ticket worktree (keeps the branch) |

`REF` is `feature` or `feature/<NN>` (also `feature/<NN>-slug`).

## Environment variables

| Variable | Meaning |
| --- | --- |
| `FLOWKIT_HOME` | Kit home for worktrees (default `~/.flowkit`) |
| `FLOWKIT_WORKTREES` | Override just the worktree base folder (default `$FLOWKIT_HOME/worktrees`) |
| `FLOWKIT_DIR` | BuffDeck only: run a specific `flowkit/` folder instead of its embedded or source copy |
| `FLOWKIT_PYTHON` | BuffDeck only: Python command to use (for example `py -3`) |

## How BuffDeck launches Flowkit

BuffDeck embeds this folder and runs it for three kinds of actions:

- **WORKBENCH → WORKFLOW · FLOWKIT** strip: an optional text box (`idea ·
  feature slug · feature/01`) and buttons `INIT`, `GRILL`, `GLOSSARY`, `ADR`,
  `SPEC`, `TICKETS`, `IMPLEMENT`, `REVIEW`, `RETRO`, `ARCH`.
- **Command palette** (Ctrl+K) → **Workflow** actions: the same ten steps
  (`flow-init` … `flow-arch`).
- **`buffdeck-msg flow <command> [args...]`**: runs `flow.py` locally, even
  when BuffDeck is closed.

BuffDeck actions run in the selected WORKBENCH project. `INIT` runs `init
--install`; every other step runs `init --install` first (idempotent), then
builds the step. Prompt steps open a **fresh Freebuff chat** in the project
folder with the prompt loaded into the composer; **IMPLEMENT** opens the fresh
chat in the ticket's worktree. The composer is one line high, so BuffDeck also
saves a readable copy of the full prompt at
`<buffdeck-home>/flow-prompts/<project>-<step>.md` for you to check before
pressing Enter. The human presses Enter — BuffDeck never sends to Freebuff by
itself. If Freebuff is off or no chat tab is free, BuffDeck copies the prompt
to the clipboard instead.

The kit is found in this order: `FLOWKIT_DIR` (if it has `flow.py`), the
source `flowkit/` folder, an installed copy next to the binary
(`../share/buffdeck/flowkit` or `flowkit/`), then an embedded copy unpacked to
`<buffdeck-home>/flowkit`.

## Limits

- Flowkit writes docs and prompts; it does not call a model. You or BuffDeck
  start the agent session.
- Worktrees are local git worktrees. There is no GitHub API, no issue-tracker
  sync, and no automatic merge, deploy, or hook install. The architecture loop
  opens a PR only after the human approves a finding, using the agent CLI you
  already use (the Flowkit CLI itself never talks to GitHub).
- The installed skills are a convenience for agents that discover
  `.agents/skills/`; `flow.py prompt` is the portable path and includes the
  skill text inline.
