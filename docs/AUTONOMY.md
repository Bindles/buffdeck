# Autonomy guide: how Buffy runs the command center

BuffDeck lets one signed-in CLI account run as the **brain** (Buffy). With the
task list, shared memory, mail, and the agent bus, Buffy can keep the whole
command center moving with little or no human input. The human stays in
charge of goals, caps, and risky decisions.

No new LLM backend, API key, or daemon is added. The brain is a normal chat in
the account the user already signed in, using `buffdeck-msg` on PATH.

## 0. Autonomous mode: one switch

**AUTONOMOUS MODE** is the easy, hands-free switch. It joins the brain, away
ticks, auto-dispatch, the build loop, and a2a import into one runtime mode.
The kanban plan for the next autonomy work is
[AUTONOMY-ROADMAP.md](AUTONOMY-ROADMAP.md).

- **Start it:** click **START AUTONOMOUS** on the first **AUTONOMOUS MODE** card
  in VISUAL OVERVIEW, use the **AUTONOMY** button in the brain dialog, or run
  `buffdeck-msg autonomy on` (aliases `autonomous` and `auto`). If no brain is
  set, or its slot is locked or off, BuffDeck picks an eligible signed-in
  account with the lowest usage today and turns the brain on. It turns on away
  mode first, then **AUTO-DISPATCH**, and turns on a2a **AUTO-IMPORT** only
  when an a2a hub exists. If no account is signed in and no non-Freebuff
  provider is enabled, the mode refuses to start, says why, and saves no new
  auto-dispatch or auto-import setting. With an enabled non-Freebuff provider
  and Freebuff acks off (or no usable signed-in account), AUTONOMOUS MODE runs
  workers-only: no Freebuff brain chat or instruction starts, and ready tasks
  go to the provider worker queue.
- **What runs:** the brain takes away ticks and wakes on new work; ready tasks
  go to idle signed-in worker accounts or an idle enabled non-Freebuff worker
  slot via the worker queue; every app tick advances the build loop (verify,
  review, close); and open a2a asks/tasks import when AUTO-IMPORT is on. The
  top-bar brain chip shows **AUTO** while the mode is active.
- **Scheduled hours:** `buffdeck-msg autonomy schedule 22:00 07:00` sets a
  local-time window (overnight works; `buffdeck-msg autonomy schedule off`
  clears it). The next app tick starts AUTONOMOUS MODE when the window opens and
  a signed-in, unlocked account can be the brain; if none is available it tries
  again in a minute. At window end the mode stops and writes the digest with
  reason `Schedule window ended`. A scheduled stop only ends a run the schedule
  started; a mode you started by hand keeps running. Any manual off inside a
  window (STOP, brain off, away off, night mode off, or closing the brain chat)
  suppresses the schedule until that window ends; status then shows
  `next: none`, and an overdue schedule-owned run shows `next: stop at now`
  until the next tick stops it. Clearing the schedule never stops a running
  mode. The card shows a `SCHEDULE …` line and a `SCHEDULED` pill;
  `autonomy status` prints
  `  schedule: 22:00 → 07:00 · outside window · next: start at 22:00` (or
  `  schedule: off`). The control route accepts
  `{"action":"schedule","start":"22:00","end":"07:00"}` (send both fields
  empty or `off` to clear; missing fields are refused, and a bare
  `buffdeck-msg autonomy schedule` prints the usage error). The schedule never
  changes login or pairing.
- **RUN NOW:** runs one manual cycle at once: a build step, an a2a import when
  auto-import is on, a wake of the brain tick when away mode is on, and
  dispatch of one ready task. Use it when the board is quiet or after you add
  work.
- **Stop it:** click **STOP AUTONOMOUS**, the **AUTONOMY** button in the brain
  dialog, or run `buffdeck-msg autonomy off`. STOP ends away mode (and night
  mode if it is on) so no new ticks or automatic dispatch start. The brain chat
  stays open as a normal chat, and the mode is runtime only: it is off after
  every app restart. STOP writes a short `AUTONOMY.md` digest in the brain
  folder (`<buffdeck-home>/brain/AUTONOMY.md`): mode state, runs, last action,
  board counts, blockers, and the next step. The card shows the digest path,
  and `buffdeck-msg autonomy status` prints `digest: <path>`.
- **Task board:** the same card holds a kanban board with **WAITING**,
  **RUNNING**, **NEEDS YOU**, and **DONE** columns (up to 2 cards per column,
  with a count for more). Cards show project, build/stage, worker, tries,
  verify state, check count, and A2A pill. **NEEDS YOU** holds failed tasks
  and pending tasks that used all 3 tries; those cards also show the latest
  check or result line, and **RETRY** reopens the task with a fresh try budget
  through the same build-state gate as the CLI. A task reopened by the
  automatic recovery pass shows a **RECOVERED** pill, and the card shows the
  daily recovery-cap hint. Cards from a paused, failed, or cancelled build
  show **BUILD NOT ACTIVE** instead of **RETRY**. Finished cards leave
  **DONE** after 24 hours. With paired PCs, the same four columns also show
  tasks from those PCs over signed `agent` trust: each remote card carries a
  `HOME <PC>` pill and its worker as `<PC>/<account>` (no local RETRY button),
  and the card starts a throttled (4 s) publish/pull sync while paired peers
  exist. Active file claims from this PC and paired PCs appear on a `CLAIMS`
  row. The home PC is the only writer of its tasks; `messages`-only peers stay
  passive, duplicates and older events are ignored, conflicts are refused,
  and local tasks win an id collision. Task-board events are redacted and
  byte-capped before they go on the bus and sanitized as structured JSON on
  receive; remote claims are pulled and replayed from the local bus before a
  local claim is checked. With BuffDeck running on both PCs, mesh notes sync
  over signed peer `/bus` push/pull (`mesh sync` pulls on demand), and
  `worker send --pc <peer>` (or signed `/worker-send`, agent/control trust,
  20/min) enqueues a job in the target PC's local worker queue; remote
  `worker status --pc <peer>` and `worker cancel --pc <peer> <id>` use signed
  `/worker-list` and `/worker-cancel` (agent/control trust, separate 30/min,
  newest 20 jobs, pending cancel only); the queue is still per-PC. Notes
  queued by `mesh send` while the sender app is closed wait in the 0600
  `mesh-outbox.json` outbox and flush when the app runs and all paired peers
  accept. See
  [CROSS-PC-TASKS.md](CROSS-PC-TASKS.md) for the rules and limits.
- **Status and blockers:** the card and `buffdeck-msg autonomy status` show
  board counts, active/paused/failed builds, idle workers, blockers (no signed
  in brain, failed or stuck tasks, failed or paused builds, no worker), the
  next step, the last action, and the manual run count. The CLI takes
  `status|on|off|run|schedule <HH:MM> <HH:MM>|schedule off`; the control route is `POST /ctl/autonomy`.
- **Safety:** the mode uses existing CLI logins and never changes account
  login, fleet sharing, pairing, trust, or remote control. It never approves a
  remote request and never stores secrets in tasks, memory, notes, logs, or
  messages. Verify commands keep the build guard (60 s timeout, redacted
  output, blocked push/reset/commit/deploy/publish/sudo/delete patterns; this
  is a guard, not a sandbox).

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
**RUN NEXT TASK**, **AUTO-DISPATCH**, and **AUTONOMY** buttons;
`buffdeck-msg brain status` prints the work line too.

Auto-dispatch: while away mode or night mode is on, BuffDeck sends the next
pending task to the best idle signed-in worker account on its own, at most
once every 15 seconds. The enabled brain account is never treated as a
worker. When Freebuff automation is off or no idle signed-in worker exists,
it routes the task to an idle enabled non-Freebuff worker slot (Heavy before
Support; busy aliases skipped) through the durable worker queue, and Freebuff
never receives automation while acks are off. It skips tasks that used all 3
tries (`MAX_TASK_TRIES`). The prompt
names the task, up to 3 ranked memory notes for its project (decisions and
handoffs first), and the `task done` / `task fail` commands. A skipped or
failed dispatch backs off for 2 seconds instead of waiting the full gap. Turn
it off with `buffdeck-msg brain auto-dispatch off` or the **AUTO-DISPATCH**
button in the brain dialog. `buffdeck-msg task dispatch [--to <aN|alias|heavy|support>]`
uses the same routing; explicit provider targets refuse a busy alias.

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
   the task back to `pending` so the next worker sees the error. At 3 tries
   (`MAX_TASK_TRIES`) BuffDeck runs one capped recovery pass: on the first
   exhaustion per task and per build per day it writes a `recovery` memory
   note, reopens the task with fresh tries, and reactivates the build. When
   the daily cap holds, the task becomes `failed`. Every verify run is also
   appended to `task.checks` (last 8 runs) as evidence.
4. **REVIEW** — when all build tasks are closed (or failed), BuffDeck creates a
   `review` task (or `Recover` if some failed). The reviewer checks the goal
   and verify command, fixes small gaps, or adds follow-up tasks. Review rounds
   are capped (`--rounds`, default 2, max 5; `--no-review` turns it off). With
   no follow-up work left, the build becomes `done` or `failed`, writes a
   `status` memory note, posts a line on the shared `builds` bus topic, and
   saves a redacted Markdown report to `<buffdeck_home>/builds/<id>.md`.
   `buffdeck-msg build report <id>` prints the report (metadata, goal,
   progress, task table, and per-task verify runs and results) and refreshes
   the saved file.

Every app tick runs a throttled build step to verify closed tasks and advance
reviews, even when the brain is off. Sending ready tasks needs away or night
mode with **AUTO-DISPATCH** on; without it, use `buffdeck-msg task dispatch`.
A human or agent can also run one step by hand with `buffdeck-msg build step
[<id>]`, or use **STEP** on the **BUILD LOOP** card in VISUAL OVERVIEW. The card
also shows progress and has **PAUSE** / **RESUME**, **CANCEL** (two clicks),
**TASKS** to expand the build's task list (stage, status, tries, verify state,
latest check output, check count), and title + folder inputs with **START
BUILD**. Linked a2a builds show an **A2A** pill. Pausing holds the build's
tasks and verify runs; cancelling closes its open tasks as failed. Finished
a2a tasks show a **PUBLISH** button for a manual retry, and the WORK QUEUE
shows failed verify tries and check counts.

A2A bridge: open `ask` / `task` messages addressed to this agent on the
AGENTS screen can be imported with **IMPORT TO TASKS** or `buffdeck-msg a2a
import` (`POST /ctl/a2a-import`). Each imported task has `source = a2a:<message
id>`, so the same ask never makes duplicates; import also skips messages that
already have a linked build, and a message with a pending imported task is
upgraded (task replaced) when a build is created. When the task closes, BuffDeck
replies in the a2a thread with the result and adds a `done` receipt for a
completed task; a failed task sends the failure reply and stays open.
**AUTO-IMPORT** in the AGENTS header (`settings.a2a_auto_import`, default off)
imports open asks/tasks in the background while away or night mode is active
with **AUTO-DISPATCH** and the brain on; the brain work line shows the open
unhandled a2a count (cached for 5 s). If the `a2a` CLI or hub is missing, the local result is still
saved and the publish error is logged; a finished a2a task shows **PUBLISH**
in VISUAL OVERVIEW for a manual retry (`POST /ctl/a2a-publish` or
`buffdeck-msg a2a publish <id>`).

A2A-linked builds: turn an open ask or task for this agent into a build with
`buffdeck-msg build from-a2a <message-id> --folder <path> [--verify <cmd>]
[--rounds N] [--no-review]` (`POST /ctl/a2a-build`). The build stores `source =
a2a:<message id>`; one active or paused build may use one source, and a
fresh pending imported task for that message is replaced by the build. The title
comes from the message subject (or body preview), the goal from the body, and
the plan task uses the folder and optional verify command. When the build
closes (done, failed, or cancelled), BuffDeck replies in the thread with a
short summary; a done build also adds a `done` receipt, while failed or
cancelled builds reply only and leave the thread open for follow-up. The
AGENTS thread shows a **BUILD** pill with the build status, or a CLI hint for
open asks. Manual retry works with `buffdeck-msg a2a publish
<task-or-build-id>` and reports an error when the task or build is unfinished
or has no a2a source.

```text
buffdeck-msg build report <id>
buffdeck-msg build from-a2a <message-id> --folder <path> [--verify <cmd>] [--rounds N] [--no-review]
buffdeck-msg a2a import
buffdeck-msg a2a publish <task-or-build-id>
```

Safety: verify commands are optional, run only inside the task's existing
folder (build tasks must stay inside the build folder), have a 60 s timeout
that kills the process group, cap output at 1200 chars, write raw output to a
private temp log, and redact secrets before saving or returning it. Reports are
redacted, capped at 12,000 characters, and stored under the BuffDeck home
folder, never inside the project folder. One verify runs at a time. BuffDeck rejects verify commands that match known `git push`,
`git reset`, commit, deploy, publish, sudo, and destructive delete patterns,
but this is a guard, not a sandbox: only add verify commands you trust. A
build never changes account login, fleet sharing, pairing, trust, or
remote-control settings.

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
- `task board [--json] [--project P] [--build ID] [--history]` pulls peer bus
  events and prints the merged WAITING / RUNNING / NEEDS YOU / DONE board
  (local + paired PCs, each row's home PC, worker `<PC>/<account>`, and active
  claims from every PC). `--project` and `--build` filter by exact
  (case-insensitive) project or build id and print `FILTER: ...`; a missing or
  empty value is refused (`--project needs a project name` / `--build needs a
  build id`). `--history` adds the `HISTORY · 24H+ (n)` list of finished builds
  (done, failed, cancelled) older than 24 hours from `<home>/builds/*.md`
  reports, filtered by the same project/build filter; JSON output adds
  `filter` (only when set), `history`, and `history_total`. The VISUAL
  autonomy card has matching `FILTER` chips (`ALL`, project/build chips,
  `CLEAR FILTER`) and an `OLDER REPORTS · 24H+` pill row.
- `task assign <id> <PC>/aN` assigns a task to a worker. A local task can be
  claimed for a local account. A task on another PC goes as a signed
  `POST /task-assign` to its home PC; both sides need peer trust `agent` (or
  `control`), the receiver allows at most 10 assigns per peer per minute,
  and the worker PC must be the task's home PC. The home PC claims it for a
  local account through the same signed-in, idle, not-brain, and build/deps
  checks. It never changes login, pairing, trust, or settings.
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

- **Autonomy limits:** two caps guard hands-free dispatch. The maximum parallel
  workers defaults to **4** (range 1–4) and the daily dispatch cap defaults to
  **100** (range 1–999); settings are `autonomy_max_parallel` and
  `autonomy_daily_cap`. Set or print them with
  `buffdeck-msg autonomy limits [--parallel 1..4] [--daily 1..999]` (status
  prints `limits: X/Y workers · A/B dispatches today (YYYY-MM-DD)` and adds
  `· BLOCKED: ...` when capped). The daily count lives in the durable 0600
  local-day ledger `<home>/autonomy_limits.json`; a corrupt file reads as zero
  and a new local day resets the count. Busy workers are unique busy CLI slots
  plus unique owners of `claimed` or `verifying` tasks (Freebuff slots and
  provider aliases). When a cap is reached, automatic dispatch, RUN NOW, and
  DISPATCH NEXT stop, pending tasks stay pending, and BuffDeck shows one
  blocker line on the VISUAL card (`NEEDS YOU / BLOCKED ...`), one toast, and
  one `limits stop:` log line (`WORKER CAP x/x workers busy` or
  `DAILY CAP x/x dispatches today`). Raising the cap or the next local day
  clears the blocker and resumes work; a second attempt while capped does not
  repeat the log line. The VISUAL card shows the cached blocker line only while
  AUTONOMOUS MODE is active and AUTO-DISPATCH is on; turning AUTO-DISPATCH off
  clears it, while RUN NOW and DISPATCH NEXT still check the caps live. The
  VISUAL card has a `LIMITS:` line, `autolimpar` /
  `autolimdaily` inputs, and SAVE LIMITS; `POST /ctl/autonomy` accepts
  `limits` (aliases `parallel` / `daily`). Explicit human `task dispatch` is
  not capped, and manual dispatches do not increment the ledger.

- **Notifications (AM-B2):** CONFIG has an `AUTONOMY` notification switch
  (`notify_autonomy`, default on) next to the other bell/desktop switches.
  While autonomy or night mode is active, a task that newly reaches NEEDS YOU
  sends one generic notice (`Needs you: N tasks need you.`), and a cap stop
  sends one `Auto-dispatch paused: <reason>` notice; neither contains task
  titles or other task text. Alerts go to the bell and existing desktop
  notifier, and clicking the bell event opens VISUAL OVERVIEW. The first tick
  after autonomy/night turns on records the failures already on the board, so
  old failures are never replayed as new alerts; turning both modes off clears
  that record. Limits: one notice per newly failed task set and per distinct
  cap stop; the notice target is not pointer-clicked in e2e.

- **Adaptive brain sleep (AM-B3):** while away, the brain tick gap follows the
  merged task board (local tasks plus cached remote tasks from paired PCs):
  quiet (no pending/claimed/verifying work) uses 4x the base gap capped at 4
  hours, active uses the base gap, and verifying uses half the base gap with a
  100 ms floor. New active or verifying work pulls a long quiet gap forward to
  the shorter gap. `buffdeck-msg brain status` prints `tick gap: Ns
  (quiet|active|verifying)` and the status JSON adds `tick_state` and
  `tick_gap_ms`. The quota stop, failover, sleep/wake rules and night restart
  budget are unchanged.

- **Board filters and history (AM-B4):** the VISUAL task board has a `FILTER`
  row with `ALL`, up to 4 project and 4 build chips (taken from board tasks
  and older reports), and `CLEAR FILTER`; filtered columns and counts show
  only matching tasks. An `OLDER REPORTS · 24H+` row lists up to 6 finished
  builds (done, failed, cancelled) older than 24 hours from saved reports in
  `<home>/builds/*.md`, filtered by the active filter. Reports are read
  head-only (8 KiB, regular files, symlinks skipped) with a directory-mtime
  cache; the CLI equivalent is `buffdeck-msg task board [--json] [--project P]
  [--build ID] [--history]`. Limits: finished cards older than 24 hours come
  from   saved report files only, not a separate archive; UI chips are capped at 4
  options per kind (the CLI has no option cap); `autonomy-mode` pointer-clicks
  the ALL, project and CLEAR FILTER chips and views the chips + history row
  in the 1280x720 screenshot.

- **Goal → project:** `buffdeck-msg autonomy goal <name> --idea "<short goal>"
  [--template <id>]` (aliases `--goal`, `--name`, `-t`; `POST /ctl/autonomy`
  with `{"action":"goal","name":"...","idea":"...","template":"..."}`)
  creates a simple project folder under the chosen projects root (the existing
  `new-project` simple path, with `.projmap.json`), then starts a build in
  that folder with a pending `plan` task. The VISUAL AUTONOMY card has a
  `GOAL → PROJECT` row (`autonomy-goal-name`, `autonomy-goal-text`,
  `autonomy-goal-start`) for the same action. Names use the existing project
  rules; bad names, traversal, existing folders, empty or too-long goals (max
  1,000 chars), missing/bad templates, and PLAN mode are refused. If the build
  cannot start, the new folder and map entry are removed. Nothing is written
  outside the projects root, and the action never changes login, pairing, or
  trust.

- **Goal templates:** saved short goals with optional task titles live in
  `<home>/goal_templates.json` (mode 0600, local to this PC, atomic write;
  max 50 templates, up to 12 task titles x 120 chars; text is secret-redacted
  before length checks). `buffdeck-msg goal template list [--json]`,
  `buffdeck-msg goal template save <id> [--name "<label>"] --goal "<text>"
  [--task "<title>"]...`, and `buffdeck-msg goal template rm <id>` work even
  when BuffDeck is closed; `POST /ctl/goal-templates` exposes the same
  list/save/rm actions. Use a template with `buffdeck-msg autonomy goal <name>
  --template <id>` (`--idea` overrides the saved goal), `buffdeck-msg build
  create <title> --folder <path> --template <id>` in an existing folder, or
  the VISUAL AUTONOMY card's `GOAL TEMPLATES` row (a button for every saved
  template; one click fills the goal input and project name when empty, and
  START FROM GOAL applies the template; CLEAR TEMPLATE drops the selection and
  stays visible with a `<id> MISSING` pill if that template was removed).
  CODE → FILES has a bottom `GOAL TEMPLATES` row that starts a build in the
  open folder from a template. The build gets its plan task plus each template
  task as a pending `stage:"build"` task tied to the build, folder, and
  project, with source `goal-template:<id>:<build>:<n>` and `depends_on` set
  to the plan task, so template tasks stay blocked until the plan task is done
  and verified. A missing or bad template is refused before any folder is
  created, and `build create --template` refuses a missing, empty, or invalid
  id. Templates are authored through the CLI or `/ctl/goal-templates` (no
  in-card editor), are local only (no LAN sync), and never change login,
  pairing, trust, or remote settings.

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
