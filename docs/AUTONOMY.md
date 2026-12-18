# Autonomy guide: how Buffy runs the command center

BuffDeck lets one signed-in CLI account run as the **brain** (Buffy). With the
task list, shared memory, mail, and the agent bus, Buffy can keep the whole
command center moving with little or no human input. The human stays in
charge of goals, caps, and risky decisions.

No new LLM backend, API key, or daemon is added. The brain is a normal chat in
the account the user already signed in, using `buffdeck-msg` on PATH.

## 1. What Buffy can do alone

- Read the task list, claim the next pending task, and dispatch it.
- Send work to an idle signed-in account (`buffdeck-msg send` / `ask`) or open
  a project folder (`buffdeck-msg open-folder <folder>`).
- Create a simple project (`buffdeck-msg new-project <name> --idea "..."`).
- Check and leave passive mail (`buffdeck-msg mail ...`) and read or post on
  the shared agent bus (`buffdeck-msg bus ...`).
- Record what was decided or done in shared memory (`buffdeck-msg memory ...`).
- Queue prompts for a tab (`buffdeck-msg queue add ...`) and shape a rough
  prompt with `buffdeck-msg queue assist`.
- Start and drive builds (`buffdeck-msg build create|list|status|step|pause|
  resume|cancel`), and import open a2a asks/tasks as autopilot tasks from the
  AGENTS screen. See [BUILD-LOOP.md](BUILD-LOOP.md).
- Go quiet with `buffdeck-msg brain idle`, and wake on the next ask or tick.

The brain needs a human for: adding new goals to the task list, answering
risky or unclear decisions, account login and plan changes, pairing and
remote-control approval, and anything that needs a secret.

## 2. The loop

Buffy works one step per turn (away tick, night tick, or a direct ask):

1. Read mail: `buffdeck-msg mail read` (and `bus read` for new bus events).
2. Read memory for the project: `buffdeck-msg memory read --project <name>`
   or `memory search <words>`.
3. Check builds: `buffdeck-msg build list` and `buffdeck-msg build step` run
   one verify, review creation, or completion step. Builds add their own plan
   and review tasks; do not duplicate them.
4. Claim the next ready task: `buffdeck-msg task next` (or pick one from
   `task list --status pending`). Tasks waiting on `--after` dependencies are
   skipped until every dependency is done and verified.
5. Do the task, or dispatch it to an idle account with `ask` / `send`, and
   wait for the answer when needed.
6. Record the outcome: `task done <id> <result>` or `task fail <id> <why>`,
   then `memory add <kind> <text> --project <name>` for what others need.
   With a `--verify` command, `task done` moves the task to `verifying`;
   BuffDeck runs the check and either closes the task or reopens it with the
   failure output for another try.
7. When nothing useful is left, run `buffdeck-msg brain idle`.

Away mode sends a tick while the brain is idle. Night mode keeps the PC awake
and rechecks after `brain idle`. See [NIGHT-MODE.md](NIGHT-MODE.md).

Each tick prompt carries a compact `Work:` block (pending and claimed tasks,
the next task, unread mail, queued prompts, idle accounts, recent memory), so
the brain starts with the current state. The tick points at tasks first, then
mail, then the general next step.

A sleeping brain (`brain idle`) wakes by itself when new work arrives: a new
pending task, unread mail for its account, or a new bus message. When night
mode ends without a fresh `MORNING.md`, BuffDeck writes a simple report from
the task list and recent memory so there is always a summary to read.

The brain dialog shows the same work state with **WAKE BRAIN**, **PAUSE**,
**RUN NEXT TASK** and **AUTO-DISPATCH** buttons; `buffdeck-msg brain status`
prints the work line too.

Auto-dispatch: while away mode or night mode is on, BuffDeck sends the next
pending task to the best idle signed-in worker account on its own, at most
once every 15 seconds. The enabled brain account is never treated as a
worker. It skips tasks that used all 3 tries (`MAX_TASK_TRIES`). The prompt
names the task, up to 3 ranked memory notes for its project (decisions and
handoffs first), and the `task done` / `task fail` commands. A skipped or
failed dispatch backs off for 2 seconds instead of waiting the full gap. Turn
it off with `buffdeck-msg brain auto-dispatch off` or the **AUTO-DISPATCH**
button in the brain dialog.

Closing or reclaiming a task (`task done`, `task fail`, lease reclaim) writes
a `status` note to shared memory on its own, so the brain and other accounts
see the outcome without a separate `memory add`. The task list also has a
revision counter: when it changes (for example a task closes), a sleeping
brain wakes with the reason `task update`. Build changes also count as work,
and the awake work line shows active builds and the next build title.

## 3. Build loop: software that builds itself

The build loop is a small autonomous software team inside BuffDeck. One goal
becomes a task graph with verify checks and a capped review pass:

1. **PLAN** — `buffdeck-msg build create <title> --goal <text> --folder <path>
   [--verify <cmd>]` creates a build and a `plan` task. The planner agent reads
   the goal and folder, then adds 1–5 build tasks with `--build <id>`,
   `--folder <dir>`, optional `--verify "<command>"`, and optional `--after
   <task-id>` ordering. Then it closes the plan task.
2. **BUILD** — only ready tasks (all `--after` dependencies done and verified)
   dispatch to idle signed-in worker accounts. Each prompt names the folder,
   the verify command, up to 3 memory notes, the last verify failure (if any),
   and the exact `task done` / `task fail` commands. The build stays in sync
   with `builds.json`; every task keeps its `build_id` and `stage`.
3. **VERIFY** — when a worker runs `task done` on a task with `--verify`, the
   task becomes `verifying`. BuffDeck runs the command inside `--folder` with a
   60 s timeout and redacted output. Exit 0 closes the task (`done`, check
   `passed`). A failure stores the output, sets `check_state=failed`, and puts
   the task back to `pending` so the next worker sees the error; after 3 tries
   the task becomes `failed`.
4. **REVIEW** — when all build tasks are closed (or failed), BuffDeck creates a
   `review` task (or `Recover` if some failed). The reviewer checks the goal
   and verify command, fixes small gaps, or adds follow-up tasks. Review rounds
   are capped (`--rounds`, default 2, max 5; `--no-review` turns it off). With
   no follow-up work left, the build becomes `done` or `failed`, writes a
   `status` memory note, and posts a line on the shared `builds` bus topic.

Auto-dispatch runs one build step on each brain tick while away or night mode
is on and **AUTO-DISPATCH** is on. A human or agent can also run one step by
hand with `buffdeck-msg build step [<id>]`, or use **STEP** on the **BUILD LOOP**
card in VISUAL OVERVIEW. The card also shows progress and has **PAUSE** /
**RESUME**, **CANCEL** (two clicks), and **NEW BUILD** (title + folder).

A2A bridge: open `ask` / `task` messages addressed to this agent on the
AGENTS screen can be imported with **IMPORT TO TASKS** (`POST /ctl/a2a-import`).
Each imported task has `source = a2a:<message id>`, so the same ask never makes
duplicates. When the task closes, BuffDeck replies in the a2a thread with the
result and adds a `done` receipt for a completed task; a failed task sends the
failure reply and stays open. If the `a2a` CLI or hub is missing, the local
result is still saved and the publish error is logged.

Safety: verify commands are optional, run only inside the task's existing
folder, have a 60 s timeout, cap output at 1200 chars, and redact secrets
before saving or returning it. One verify runs at a time. A build never changes
account login, fleet sharing, pairing, trust, or remote-control settings, and
never runs `git push`, `git reset`, or a deploy.

## 4. Tasks: one line from the human, closed by Buffy

File: `<buffdeck_home>/tasks.json`. Status values: `pending`, `claimed`,
`verifying`, `done`, `failed`.

```text
buffdeck-msg task add <title> [--detail <text>] [--project <name>] [--priority high|normal|low]
        [--build <id>] [--stage plan|build|review] [--folder <path>]
        [--verify <command>] [--after <id,id>]
buffdeck-msg task list [--status pending|claimed|verifying|done|failed] [--project P]
buffdeck-msg task next
buffdeck-msg task dispatch [--to aN]
buffdeck-msg task done <id> [result]
buffdeck-msg task fail <id> [result]
buffdeck-msg task reopen <id>
buffdeck-msg task rm <id>
```

- A new task starts `pending`. `claim` moves a pending task to `claimed`,
  sets its account, and raises its try count.
- `priority` is `high`, `normal` (default) or `low`. `task next` and `task
  dispatch` pick high first, then normal, then low; oldest first inside the
  same priority. `task list` marks non-normal tasks with `[high]` or `[low]`.
- `task next` claims the next pending task for an idle signed-in account
  and prints it. See section 6 for how the account is picked.
- `task dispatch [--to aN]` claims the next pending task and sends it to the
  best idle signed-in account (or `aN`) as a prompt that names the task and
  the `task done` / `task fail` commands. If the send fails, the task goes
  back to `pending`. Tasks with 3 tries (`MAX_TASK_TRIES`) are skipped and
  stay pending for a human.
- `task done` / `task fail` close a claimed or pending task with a short one
  line result. The helper sends the caller's slot (`BUFFDECK_SLOT`); only the
  task's owner, the enabled brain account, or a slot-less caller may close it.
  `task reopen` puts it back to `pending` and clears account and result.
- `task claim <id> <aN>` checks that `aN` is signed in, idle and not the
  enabled brain account.
- Lease: a claimed task has a 60-minute lease (`TASK_LEASE_MS`). BuffDeck
  checks every 30 seconds; when the lease ran out and the owner has no
  working chat, the task goes back to `pending` (with its tries kept). If it
  already used 3 tries it becomes `failed` with `lease expired`. Each reclaim
  writes a `status` memory note.
- If `task dispatch` cannot send the prompt, the task returns to `pending`
  without using a try (`reopen_after_failed_send`).
- Task and memory events are mirrored as short lines on the shared bus topics
  `tasks` and `memory` (sender `<pc>/buffdeck`), so other accounts and paired
  PCs see them. The mirror is best effort.
- Limits: 500 tasks kept (oldest finished tasks drop first), title up to 200
  characters, detail and result up to 2000 characters, one line each.

## 5. Memory: what humans and agents forget

File: `<buffdeck_home>/memory.json`. Kinds: `note`, `decision`, `status`,
`handoff`, or any lowercase token (`a-z`, `0-9`, `-`, up to 24 chars; anything
invalid becomes `note`).

```text
buffdeck-msg memory add <kind> <text> [--project <name>]
buffdeck-msg memory read [--project P] [--kind K] [--limit N]
buffdeck-msg memory search <words> [--project P]
buffdeck-msg memory rm <id>
buffdeck-msg memory prune [--kind K] [--keep N]
```

- `read` shows notes newest last; `--limit N` keeps the newest N. `search`
  needs every word to match (case-insensitive) in text, project, kind or
  sender, and ranks decisions and handoffs first, then text hits, then
  newest.
- `memory rm <id>` deletes one note. `memory prune [--kind K] [--keep N]`
  keeps the newest N notes (default 50, at least 1) of one kind, or of all
  notes when `--kind` is empty, and deletes the rest.
- The brain prompt and task prompts get ranked memory for the next task's
  project: project decisions and handoffs first, then other project notes,
  then global decisions and handoffs. In VISUAL OVERVIEW each remembered note
  has a **FORGET** button.
- Limits: one line, 2000 characters, 1000 notes kept (oldest dropped).
- Memory is local to this PC. It is a file write: no chat start, no prompt,
  no LLM call, no tokens.

Store: decisions and why, current status of a project, handoffs to the next
account or the next day, project facts and setup steps, links between tasks.

Never store: passwords, tokens, cookies, credentials, pairing codes, or
personal data. Memory is not encrypted and can be read by any account on
this PC.

## 6. Multi-account abstraction

The human does not need to track which of the four accounts is free. Buffy
asks BuffDeck to choose:

- Candidates are `(slot, logged_in, busy, tokens_today)` for each CLI slot.
  `tokens_today` is the real prompt-token use today from Stats
  (`stats::today_tokens_by_slot`), filled into each route account on refresh.
- `pick_account` chooses a **signed-in, not-busy** worker slot with the
  **lowest tokens used today**. Ties go to the lowest slot. `None` when every
  worker account is offline or busy. The enabled brain account is skipped.
- `task next` and `task dispatch` return a `why` field (for example
  `lowest usage today (1200 tokens)`).
- Brain failover: when the quota guard sees a quota or rate-limit error on the
  brain twice in a row, BuffDeck first switches the brain to another signed-in
  idle account with the lowest usage today (`pick_failover_account`), keeps
  away/night mode on, asks the new brain to continue, and records a `status`
  memory note. Up to 3 failovers per away session (`BRAIN_MAX_FAILOVERS`);
  when no account is left, the quota guard stops away/night ticks as before.
  The quota guard reads only the last 12 non-empty screen lines, so prompt
  text cannot trigger it.
- Account states: signed in and idle (usable), signed in and busy (skip),
  logged out or held (skip; see [ACCOUNT-GUARDRAILS.md](ACCOUNT-GUARDRAILS.md)).
- To give work to an account: `buffdeck-msg ask aN "<task>"` or
  `buffdeck-msg send aN "<task>"`. To start a project instead of a prompt:
  `buffdeck-msg open-folder <folder>`.

The brain itself uses the reserved chat tab of its account, so its primary
chat stays free for messages and routing. Free plan caps are 2 signed-in CLI
accounts and 1 desktop account; paid opt-in allows 4 CLI and 2 desktop.

## 7. Safety limits and hard stops

- No secrets in prompts, mail, bus events, memory notes, logs, messages, or
  commits. Never print or copy tokens, credentials, cookies, or pairing codes.
- Never change account login, fleet sharing, pairing, trust, or remote-control
  settings from automation. Never approve remote control.
- Never edit or delete files inside `held-accounts/`, vendor folders
  (`~/.config/freebuff-desktop`, Freebuff Desktop data), or BuffDeck's own
  config files.
- Never run `git push`, `git reset`, or deploy from automation.
- Stay inside the task list and the folders named by the task. Ask the human
  for risky or unclear decisions; in away mode, leave a note and pick the
  safe option.
- Passive mail, the bus, memory, and tasks never start a chat, type a prompt,
  or spend tokens on another account.
- Never send a pairing code in a message, mail, bus event, note, or log.
- Verify commands from tasks run inside the task folder only, with a 60 s
  timeout and redacted output. Do not put secrets in task details, verify
  commands, or memory notes.

## 8. Quick examples

Add work in one line:

```bash
buffdeck-msg task add "Fix the login retry toast" --detail "Repro: toggle login on a1 while away" --project buffdeck
```

Buffy's turn:

```bash
buffdeck-msg mail read
buffdeck-msg memory read --project buffdeck --limit 5
buffdeck-msg task next
# ... do the task or send it with: buffdeck-msg ask a2 "Fix the login retry toast in <folder>"
buffdeck-msg task done t12ab34cd "Fixed; tests pass"
buffdeck-msg memory add decision "Login retry toast now waits for the CLI prompt" --project buffdeck
buffdeck-msg brain idle
```

Check status as a human:

```bash
buffdeck-msg task list
buffdeck-msg build list
buffdeck-msg memory search login
buffdeck-msg mail status
buffdeck-msg bus status
```

## Related docs

- [BUILD-LOOP.md](BUILD-LOOP.md) — build loop contract, CLI, control API, and UI.
- [NIGHT-MODE.md](NIGHT-MODE.md) — opt-in night mode for the brain.
- [NIGHT-TASKS.md](NIGHT-TASKS.md) — the night task list.
- [CROSS-PC.md](CROSS-PC.md) — LAN pairing, mail, and bus across PCs.
- [ACCOUNT-GUARDRAILS.md](ACCOUNT-GUARDRAILS.md) — account caps and held logins.
