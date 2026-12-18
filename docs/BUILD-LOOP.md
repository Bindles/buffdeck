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
   back to `pending` with the error in the next prompt, up to 3 tries; after
   that the task is `failed`.
4. **REVIEW** — When all build tasks are closed (or failed), BuffDeck creates a
   `review` task (or `Recover` when tasks failed). The reviewer checks the goal
   and verify command, fixes small gaps, or adds follow-up build tasks. Review
   rounds are capped (`--rounds`, default 2, max 5). When no follow-up work is
   left, the build becomes `done` or `failed`, writes a `status` memory note,
   and posts a `builds` line on the shared bus.

The loop runs while **away** or **night** mode is on with **AUTO-DISPATCH** on
(the brain tick calls one build step). A human or agent can also drive one step
at a time with `buffdeck-msg build step`. Verify commands run when a task is
closed, even outside away mode. A paused build holds its pending tasks and
verify runs until resume; a cancelled build closes its open tasks as failed.

## Files

- `src/build.rs` — durable builds (`builds.json`), state machine, progress, and
  the safe verify runner.
- `src/autopilot.rs` — tasks gain `build_id`, `stage`, `folder`, `verify`,
  `depends_on`, `source`, `check_state`, `check`, `verified_at`. Tasks with
  unmet dependencies are not ready and cannot be claimed.
- `src/control.rs` — `/ctl/build-*` endpoints, extended `/ctl/task-add`, and
  the build step that runs one verify at a time.
- `src/msg_cli.rs` — `buffdeck-msg build ...` and new `task add` flags.
- `src/brain.rs` — playbook, work line, and away tick mention active builds.
- `src/views_overview.rs` — **BUILD LOOP** card in VISUAL OVERVIEW.
- `src/a2a.rs` + `src/views_a2a.rs` — bridge: open a2a asks/tasks can become
  autopilot tasks (deduped by `source = a2a:<id>`), and task results reply and
  mark the a2a thread done.

## CLI contract (`buffdeck-msg`)

```text
buffdeck-msg build create <title> [--goal <text>] [--folder <path>]
        [--project P] [--verify <cmd>] [--rounds N] [--no-review]
buffdeck-msg build list [--status active|paused|done|failed|cancelled]
buffdeck-msg build status <id>
buffdeck-msg build step [<id>]
buffdeck-msg build pause|resume|cancel <id>
buffdeck-msg task add <title> [--detail <text>] [--project P]
        [--priority high|normal|low] [--build <id>] [--stage plan|build|review]
        [--folder <path>] [--verify <cmd>] [--after <id,id>]
```

`task list` rows show build/stage, dependency wait, and verify state.
`task done` prints `(verify pending)` when a verify command will run.

## Control API contract

- `POST /ctl/build-create` — `{title, goal, folder, project?, verify, rounds?,
  review?, from_slot?}` → `{ok, build, task}`.
- `POST /ctl/build-list` — `{status?}` → `{ok, builds: [Build + progress]}`.
- `POST /ctl/build-status` — `{id}` → `{ok, build, progress, tasks}`.
- `POST /ctl/build-set` — `{id, action: pause|resume|cancel}` → `{ok, build}`.
- `POST /ctl/build-step` — `{id?}` → `{ok, action, events, build?, task?,
  output?}`. Actions: `verified`, `verify_failed`, `review`, `done`, `failed`,
  `idle`.
- `POST /ctl/task-add` also accepts `build_id`, `stage`, `folder`, `verify`,
  `after` (comma-separated ids), and `source`.
- `POST /ctl/a2a-import` — `{}` → `{ok, imported, tasks}` imports open a2a
  asks/tasks for this agent into autopilot tasks.
- `POST /ctl/a2a-publish` — `{id}` → `{ok, result}` publishes a finished
  task result to its a2a thread.

Rust methods on `Control` (views call these directly):
`handle_build_create(&self, title, goal, folder, project, verify, rounds,
review, from_slot) -> Value`, `handle_build_list(&self, status) -> Value`,
`handle_build_status(&self, id) -> Value`, `handle_build_set(&self, id, action)
-> Value`, `handle_build_step(&self) -> Value`, and
`build_step_in_background(self: &Arc<Self>) -> bool`. The background step
throttles itself (about 1.5 s) and only spawns one thread at a time.

`a2a` bridge functions in `src/a2a.rs`:
`import_open_work_from(&Snapshot, at) -> Result<Vec<Task>, String>`,
`import_open_work(at) -> Result<Vec<Task>, String>`,
`publish_task_result(&Task) -> Result<Option<String>, String>`, and
`publish_task_result_async(Task)`.

## UI contract

- VISUAL OVERVIEW **BUILD LOOP** card lists active/recent builds with title,
  folder, phase/status pill, progress (`done/total`, `verifying`, `failed`),
  current task, and buttons **STEP**, **PAUSE**/**RESUME**, **CANCEL** (two
  clicks). It has a small input to start a build (title, folder) with
  **START BUILD**.
- AGENTS header shows open asks/tasks that can be imported and an
  **IMPORT TO TASKS** button. The thread detail shows an **IN TASKS** pill when
  a task was created from it.

## Safety limits

- Verify commands are optional, run only inside the task's existing folder,
  have a 60 s timeout, kill the child on timeout, write raw output to a private
  (0600) temp log, cap output at 1200 chars, and redact secrets before saving or
  returning it. A failed plan or review task fails the build.
- Verification is not async across builds yet: one verify run at a time.
- No build command changes account login, fleet sharing, pairing, trust, or
  remote-control settings. No `git push`, `git reset`, or deploy.
- Full a2a publish uses the installed `a2a` CLI. If it is missing or fails, the
  local task result stays saved and the failure is logged; it never blocks the
  task from closing locally.

## Test contract

- `cargo test build::` — create/validate, pass/review/done flow, verify retry and
  failure, dependency gating, pause/cancel task handling, review follow-up
  rounds, failed plan/review, verify runner.
- `cargo test autopilot::` — task fields, dependency readiness, verify states.
- `cargo test` — full unit suite.
- `scripts/e2e.sh build` — CLI flow with temporary folder: create build, plan
  task, add build task with `--verify`, claim/done, `build step` verify pass,
  review task close, build done; failing verify reopens with output; 420 px
  overview screenshot.
