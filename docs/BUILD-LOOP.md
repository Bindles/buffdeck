# Build loop: software that builds itself

Status: delivered (2026-12-18). This guide defines the build loop and the
shared contract between the app, the `buffdeck-msg` helper, the brain, and the
AGENTS screen.

## What it does

A **build** turns one goal into an autonomous software loop:

1. **PLAN** — BuffDeck creates a `plan` task. An agent reads the goal and folder,
   then adds 1–5 concrete `build` tasks with `--build <id>`, `--folder <dir>`,
   optional `--verify "<command>"`, and optional `--after <task-id>` ordering.
2. **BUILD** — Auto-dispatch sends only **ready** tasks (all `--after`
   dependencies done and verified) to idle signed-in worker accounts. Each
   prompt carries the goal, folder, memory, last verify failure, and exact
   `buffdeck-msg task done` / `task fail` commands.
3. **VERIFY** — When a worker closes a task with `task done` and the task has a
   verify command, the task enters `verifying`. BuffDeck runs the command inside
   the task folder with a 60 s timeout and redacted output. A pass closes the
   task (`done`, check `passed`). A fail stores the output and sends the task
   back to `pending` with the error in the next prompt, up to 3 tries. At 3
   tries (`MAX_TASK_TRIES`) one capped recovery pass runs (AM7): on the first
   exhaustion per task and per build per day, BuffDeck writes a `recovery`
   memory note, reopens the task with fresh tries, and reactivates the build;
   when the daily cap holds, the task is `failed`. A task reopened this way
   shows a **RECOVERED** pill on the task board, and manual **RETRY** still
   works. Every run is kept in `task.checks` (last 8) as evidence for reports
   and the UI.
4. **REVIEW** — When all build tasks are closed (or failed), BuffDeck creates a
   `review` task (or `Recover` when tasks failed). The reviewer checks the goal
   and verify command, fixes small gaps, or adds follow-up build tasks. Review
   rounds are capped (`--rounds`, default 2, max 5). When no follow-up work is
   left, the build becomes `done` or `failed`, writes a `status` memory note,
   posts a `builds` line on the shared bus, and saves a Markdown report.

Every app tick runs a throttled build step (verify a closed task, create a
review, or close the build), even with the brain off. Ready task dispatch runs
while **AUTONOMOUS MODE** is on (or **away**/**night** mode with
**AUTO-DISPATCH** on); otherwise run `buffdeck-msg task dispatch` or send the
task yourself. **AUTONOMOUS MODE** in VISUAL OVERVIEW is the one-switch start
for the hands-free loop: brain, away ticks, auto-dispatch, and a2a auto-import
when a hub exists. A human or agent can also drive one step at a time with
`buffdeck-msg build step`. A paused build holds its pending tasks and verify
runs until resume; a cancelled build closes its open tasks as failed.
Dispatch and claim skip tasks of non-active builds.

## Reports and evidence

- Each verify run appends a `CheckRun { at, ok, output }` to the task
  (`checks`, max 8, oldest dropped first). `check_state`, `check`, and
  `verified_at` keep the latest result.
- `build::report_markdown(&Build, &[Task])` renders a Markdown report with
  metadata, goal, progress, a task table, and per-task verify/review evidence
  (all check runs, latest output, results).
- On close (done, failed, or cancelled), the build state machine writes
  `<buffdeck_home>/builds/<id>.md` (0600, redacted, max 12,000 chars). Long
  reports keep the head (title, tasks) and tail (verify/review evidence)
  around a truncation marker.
- `buffdeck-msg build report <id>` prints the report and refreshes the file.

## Builds from a2a

- An open `ask` or `task` message addressed to this agent can become a linked
  build: `buffdeck-msg build from-a2a <message-id> --folder <path>
  [--verify <cmd>] [--rounds N] [--no-review]` (or
  `POST /ctl/a2a-build`). The build stores `source = a2a:<message id>`; only
  one active or paused build may use one source.
- One a2a message is one work item: import (manual or automatic) skips
  messages that already have a task or a linked build. Creating a build for a
  fresh pending imported task replaces that task; a task already claimed,
  verifying, or finished blocks the build with a clear error.
- The build title uses the message subject (or body preview), the goal uses
  the message body, and the plan task uses the build folder and the optional
  verify command.
- When a linked build finishes (done, failed, or cancelled), BuffDeck replies
  in the a2a thread with a short result summary. A done build adds a `done`
  receipt. The AGENTS thread detail shows the linked build status.
- **AUTO-IMPORT** toggle in the AGENTS screen (`settings.a2a_auto_import`,
  default off): while away or night mode is active with **AUTO-DISPATCH** and
  the brain on, BuffDeck imports open asks/tasks in the background (throttled,
  deduped by `source = a2a:<id>`) so ready work dispatches and replies by
  itself. The brain open-a2a count uses the same handled check and is cached
  for 5 s, so status ticks do not rescan a large mailbox every 250 ms.

## Files

- `src/build.rs` — durable builds (`builds.json`), state machine, progress,
  reports, and the safe verify runner.
- `src/autopilot.rs` — tasks with `build_id`, `stage`, `folder`, `verify`,
  `depends_on`, `source`, verify state, and `checks`. Tasks with unmet
  dependencies are not ready and cannot be claimed.
- `src/control.rs` — `/ctl/build-*`, `/ctl/a2a-*` endpoints, extended
  `/ctl/task-add`, build step, report writing, and a2a auto-import.
- `src/msg_cli/build.rs` (RF wave split) — `buffdeck-msg build ...`, `build report`,
  `build from-a2a`, `buffdeck-msg a2a import|publish`, and task flags.
- `src/brain.rs` — playbook, work line, away tick, and auto-import trigger.
- `src/views_overview.rs` — **BUILD LOOP** card in VISUAL OVERVIEW, with
  expandable task details.
- `src/a2a.rs` + `src/views_a2a.rs` — import open work, turn a message into a
  build, publish task/build results, link builds in threads, and the
  **AUTO-IMPORT** toggle.

## CLI contract (`buffdeck-msg`)

```text
buffdeck-msg build create <title> --folder <path> [--goal <text>]
        [--project P] [--verify <cmd>] [--rounds N] [--no-review]
buffdeck-msg build from-a2a <message-id> --folder <path> [--verify <cmd>]
        [--rounds N] [--no-review]
buffdeck-msg build list [--status active|paused|done|failed|cancelled]
buffdeck-msg build status <id>
buffdeck-msg build report <id>
buffdeck-msg build step [<id>]
buffdeck-msg build pause|resume|cancel <id>
buffdeck-msg task add <title> [--detail <text>] [--project P]
        [--priority high|normal|low] [--build <id>] [--stage plan|build|review]
        [--folder <path>] [--verify <cmd>] [--after <id,id>]
buffdeck-msg a2a import
buffdeck-msg a2a publish <task-or-build-id>
```

`task list` rows show build/stage, dependency wait, verify state, and check
count. `task done` prints `(verify pending)` when a verify command will run.

## Control API contract

- `POST /ctl/build-create` — `{title, goal, folder, project?, verify, rounds?,
  review?, from_slot?}` → `{ok, build, task}`.
- `POST /ctl/build-list` — `{status?}` → `{ok, builds: [Build + progress]}`.
- `POST /ctl/build-status` — `{id}` → `{ok, build, progress, tasks}`.
- `POST /ctl/build-report` — `{id}` → `{ok, markdown, path}`.
- `POST /ctl/build-set` — `{id, action: pause|resume|cancel}` → `{ok, build}`.
- `POST /ctl/build-step` — `{id?}` → `{ok, action, events, build?, task?,
  output?}`. Actions: `verified`, `verify_failed`, `review`, `done`, `failed`,
  `idle`. Steps are serialized across CLI, UI, and background ticks.
- `POST /ctl/task-add` also accepts `build_id`, `stage`, `folder`, `verify`,
  `after` (comma-separated ids), and `source`.
- `POST /ctl/a2a-import` — `{}` → `{ok, imported, tasks}` imports open a2a
  asks/tasks for this agent into autopilot tasks.
- `POST /ctl/a2a-publish` — `{id}` → `{ok, result}` publishes a finished
  task or linked build result to its a2a thread. An unfinished id or one with
  no a2a source returns an error, not a false success.
- `POST /ctl/a2a-build` — `{id, folder, verify?, rounds?, review?}` → `{ok,
  build, task}` turns an open a2a message into a linked build.

Rust methods on `Control` (views call these directly):
`handle_build_create(&self, title, goal, folder, project, verify, rounds,
review, from_slot) -> Value`, `handle_build_list(&self, status) -> Value`,
`handle_build_status(&self, id) -> Value`, `handle_build_report(&self, id) ->
Value`, `handle_build_set(&self, id, action) -> Value`,
`handle_build_step(&self) -> Value`,
`build_step_in_background(self: &Arc<Self>) -> bool`,
`handle_a2a_build(&self, msg_id, folder, verify, rounds, review) -> Value`,
and `a2a_import_in_background(self: &Arc<Self>) -> bool`. Background steps
throttle themselves and allow only one thread at a time.

`a2a` bridge functions in `src/a2a.rs`:
`import_open_work_from(&Snapshot, at) -> Result<Vec<Task>, String>`,
`import_open_work(at) -> Result<Vec<Task>, String>`,
`publish_task_result(&Task) -> Result<Option<String>, String>`,
`publish_task_result_async(Task)`,
`open_direct_count(&Snapshot) -> usize`,
`create_build_from_message(msg_id, folder, verify, rounds, review, at) ->
Result<(Build, Task), String>`,
`publish_build_result(&Build, &[Task]) -> Result<Option<String>, String>`,
`publish_build_result_async(Build, Vec<Task>)`, and
`build_for_thread(&Snapshot, selected) -> Option<Build>`.

## UI contract

- VISUAL OVERVIEW **AUTONOMOUS MODE** card sits first: **START AUTONOMOUS** /
  **STOP AUTONOMOUS**, **RUN NOW**, blockers, next step, and the **TASK BOARD**
  with **WAITING**, **RUNNING**, **NEEDS YOU**, and **DONE** columns.
  **NEEDS YOU** cards have **RETRY** (reopen with fresh tries). The **BUILD
  LOOP** card follows it. It lists active/recent builds
  with an **A2A** pill for linked builds, status/phase and progress pills,
  current task, and buttons **STEP**, **PAUSE**/**RESUME**, **CANCEL** (two
  clicks), and **TASKS** to expand/collapse the build's task list (stage,
  status, tries, verify state, latest check output, check count). The title and
  folder inputs start a build with **START BUILD**.
- Finished a2a tasks show an **A2A** pill and **PUBLISH** in the WORK QUEUE for
  a manual retry.
- AGENTS header shows open asks/tasks, **AUTO-IMPORT** toggle, and **IMPORT TO
  TASKS**. The strip shows a **HANDLED** pill for messages that already have a
  task or linked build. Thread detail shows an **IN TASKS** pill for imported
  tasks, a **BUILD** pill with status for a linked build, and a CLI hint for
  turning an unhandled open ask into a build.

## Safety limits

- Verify commands are optional, run only inside the task's existing folder,
  have a 60 s timeout that kills the process group, write raw output to a
  private (0600) temp log, cap output at 1200 chars, and redact secrets before
  saving or returning it. Build task folders must stay inside the build folder.
  A failed plan or review task fails the build; cancel closes open tasks.
- `verify_block_reason` rejects commands matching `git push`, `git reset`,
  `git clean`, `git rebase`, `git checkout`, `git commit`, `git tag`, deploy or
  publish commands, `sudo`, `rm -rf`, `mkfs`, `dd if=`, shutdown/reboot,
  `kubectl`, `terraform apply`, `chmod -R 777`, and fork bombs. This is a guard
  against obvious accidents, not a sandbox: only add verify commands you trust.
- Reports are redacted and capped; they are stored under the BuffDeck home
  folder, never inside the project folder.
- Verification is not async across builds yet: one verify run at a time, and
  build steps are serialized.
- No build command changes account login, fleet sharing, pairing, trust, or
  remote-control settings.
- Full a2a publish uses the installed `a2a` CLI. If it is missing or fails, the
  local task or build result stays saved and the failure is logged; it never
  blocks local closing. Retry from VISUAL OVERVIEW **PUBLISH**, `POST
  /ctl/a2a-publish`, or `buffdeck-msg a2a publish <task-or-build-id>`.

## Test contract

- `cargo test build::` — create/validate, pass/review/done flow, verify retry and
  failure, dependency gating, pause/cancel task handling, review follow-up
  rounds, failed plan/review, verify safety guard and timeout, reports, source
  links.
- `cargo test autopilot::` — task fields, dependency readiness, verify states
  and check history.
- `cargo test a2a::` — a2a import/publish, build from message, build result
  publishing, thread links.
- `cargo test` — full unit suite.
- `scripts/e2e.sh build` — CLI flow with temporary folder: report, verify
  history, a2a import/build, linked build close publishing a reply and done
  receipt (fake `a2a` CLI), duplicate import skip, review/done, failing verify,
  1280x720 and 420x800 VISUAL OVERVIEW screenshots, and the expanded TASKS
  detail click. `scripts/e2e.sh ui` clicks the AGENTS **AUTO-IMPORT** toggle
  and checks `settings.json`. `scripts/e2e.sh autonomy-mode` checks
  `autonomy status|on|run|off`, auto-import and auto-dispatch, and a 1280x720
  VISUAL OVERVIEW screenshot of the AUTONOMOUS MODE card and task board.
