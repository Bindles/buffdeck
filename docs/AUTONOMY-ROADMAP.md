# Autonomous mode roadmap: kanban cards

Status: active board (2026-12-19; AM1–AM10 and AM-B1–AM-B4 are DONE; no open cards in this board). This is the post-1.0 plan for one clear
Autonomous Mode in BuffDeck. Use it with
[ROADMAP-1.0.md](ROADMAP-1.0.md), [AUTONOMY.md](AUTONOMY.md),
[BUILD-LOOP.md](BUILD-LOOP.md), [NIGHT-MODE.md](NIGHT-MODE.md), and
[CROSS-PC-TASKS.md](CROSS-PC-TASKS.md).

## Board rules

- One card is one small deliverable with one owner file set. Do not start a
  card while another open card owns the same file.
- A card moves to DONE only when its acceptance check passes on the combined
  tree and its docs match the code.
- Keep the human in charge of goals, caps, and risky choices. The mode must
  never change account login, fleet sharing, pairing, trust, or remote
  control. It never approves remote requests and never reads, prints, or saves
  secrets, tokens, cookies, credentials, pairing codes, or personal data.
- Do not run `git push`, `git reset`, or deploy from automation. Tag and push
  wait for the user's OK (R5 in ROADMAP-1.0).
- If a card is blocked or unclear, stop and write the blocker on the card. Do
  not invent a risky decision.

## Definition of done

- The named files are on disk and match the deliverable.
- The acceptance command passes on the combined tree (or the card states the
  read-through check for docs).
- Unit tests cover new pure logic; an end-to-end check covers user-visible
  behavior where a temporary test setup can run.
- Docs and CLI help use plain words and list limits honestly.
- No new secret path, no new login or trust change from automation.

## DONE (this pass)

### AM1 — Autonomy core and one switch (M)

- **Owns:** `src/autonomy.rs`, `src/brain.rs`, `src/app.rs`, `src/night.rs`
- **Reads:** `src/autopilot.rs`, `src/build.rs`, `src/control.rs`,
  `docs/AUTONOMY.md`
- **Do not touch:** `src/msg_cli.rs`, `src/views_autonomy.rs`,
  `scripts/e2e.sh`
- **Deliverable:** `AUTONOMOUS MODE` is a runtime mode for brain + away +
  auto-dispatch + a2a import. START auto-picks an on, unlocked, signed-in brain
  account when needed (replacing a locked or off slot), turns on the brain,
  away mode, and AUTO-DISPATCH only after away mode succeeds, and turns on a2a
  auto-import only when an a2a hub exists. STOP ends away/night auto work. RUN
  NOW runs a build step, imports a2a when auto-import is on, wakes the brain
  tick when away mode is on, and dispatches one task. The brain status includes
  the autonomy snapshot and the top-bar chip shows AUTO while the mode is
  active (even when night mode is also on).
- **Acceptance:** `cargo test autonomy::` passes (board, blockers, next step);
  `cargo test` passes on the combined tree; a locked or off brain slot with
  another signed-in account still starts the mode, and a failed start saves no
  new auto-dispatch or auto-import setting.
- **Status:** [x] delivered in work tree (final combined check by integrator).

### AM2 — Autonomy control API and CLI (M)

- **Owns:** `src/control.rs`, `src/msg_cli.rs`
- **Reads:** `src/autonomy.rs`, `src/app.rs`, `src/brain.rs`, `README.md`
- **Do not touch:** `src/views_autonomy.rs`, `scripts/e2e.sh`
- **Deliverable:** `POST /ctl/autonomy` accepts
  `{"action":"status"|"on"|"off"|"run"}` (aliases `start`/`enable`,
  `stop`/`disable`, `now`). Status returns `ok`, `on`, `ready`, `since_ms`,
  `last_action`, `runs`, `brain`, `away`, `night`, `sleeping`, `auto_dispatch`,
  `a2a_auto_import`, `a2a_hub`, `brain_account_label`, `brain_account_name`,
  `idle_workers`, `idle_labels`, `waiting`, `running`, `needs_you`, `done`,
  `builds_active`, `builds_paused`, `builds_failed`, `blockers`, and
  `next_step`. CLI: `buffdeck-msg autonomy [status|on|off|run]` with aliases
  `autonomous` and `auto`; status prints the same state in short lines,
  including brain on/off with its account label and name.
- **Acceptance:** `cargo test control::tests::autonomy` passes; `cargo test
  control::` and `cargo test msg_cli` pass; the `autonomy-mode` e2e suite
  covers on/status/run/off and asserts brain off/on.
- **Status:** [x] delivered in work tree (final combined check by integrator).

### AM3 — Autonomous Mode card and kanban task board (M)

- **Owns:** `src/views_autonomy.rs`, `src/views_overview.rs`,
  `src/views_deck.rs`
- **Reads:** `src/autonomy.rs`, `src/autopilot.rs`, `src/build.rs`,
  `src/control.rs`, `docs/AUTONOMY.md`
- **Do not touch:** `src/msg_cli.rs`, `src/app.rs`, `scripts/e2e.sh`
- **Deliverable:** VISUAL OVERVIEW first card is **AUTONOMOUS MODE** with
  **START AUTONOMOUS** / **STOP AUTONOMOUS** (`autonomy-toggle`), **RUN NOW**
  (`autonomy-run-now`), live board counts, blockers, and next step. The card
  holds a **TASK BOARD** with columns **WAITING**, **RUNNING**, **NEEDS YOU**,
  and **DONE**; up to 2 cards per column, with a count for more. Cards show
  title, project, build/stage, worker, tries, verify state, check count, and
  A2A pill. **NEEDS YOU** cards also show the latest check or result line and
  **RETRY**, which goes through the control reopen gate so paused, failed, or
  cancelled build tasks refuse with a toast (the button is replaced by **BUILD
  NOT ACTIVE** when the build is not active). The brain dialog has an
  **AUTONOMY** button, and the Build Loop card follows the mode card.
- **Acceptance:** `cargo check` passes; `scripts/e2e.sh autonomy-mode` takes a
  1280x720 VISUAL OVERVIEW screenshot and `scripts/e2e.sh build` still passes;
  integrator checks the screenshots.
- **Status:** [x] delivered in work tree (final combined check by integrator).

### AM4 — Roadmap, docs, and e2e (S)

- **Owns:** `docs/AUTONOMY-ROADMAP.md`, `docs/AUTONOMY.md`,
  `docs/ROADMAP-1.0.md`, `docs/BUILD-LOOP.md`, `README.md`, `CHANGELOG.md`,
  `scripts/e2e.sh`
- **Reads:** `src/autonomy.rs`, `src/views_autonomy.rs`, `src/control.rs`,
  `src/msg_cli.rs`, `src/views_overview.rs`, `src/views_deck.rs`
- **Do not touch:** `src/autonomy.rs`, `src/views_autonomy.rs`,
  `src/control.rs`, `src/msg_cli.rs`
- **Deliverable:** This kanban board plus updates to the autonomy guide, build
  loop guide, roadmap link, README feature/CLI list, and changelog. New
  `autonomy-mode` e2e suite starts the mode, checks auto-import and dispatch,
  runs one manual cycle, stops the mode, takes a 1280x720 screenshot, clicks
  START/STOP on the card, and checks a locked brain slot switches to another
  signed-in account without enabling a2a import when no hub exists.
- **Acceptance:** `bash -n scripts/e2e.sh` passes; the suite is in the script
  dispatch and `all` list; read-through of the docs matches the contract.
  Integrator runs `scripts/e2e.sh autonomy-mode` on the combined tree.
- **Status:** [x] delivered in work tree (final e2e run by integrator).

## NEXT (ready cards)

Cards that share an owned path land in separate serial passes; never run two of
them in one parallel wave. Every card lists what it may write, what it reads
only, and the sibling paths it must not touch.

### AM5 — Scheduled autonomy hours (M) — DONE (2026-12-19)

- **Owns:** `src/config.rs`, `src/autonomy.rs`, `src/night.rs`,
  `src/views_autonomy.rs`, `src/control.rs`, `src/msg_cli.rs`, `scripts/e2e.sh`
- **Reads:** `src/brain.rs`, `src/app.rs`, `docs/NIGHT-MODE.md`,
  `docs/AUTONOMY.md`
- **Do not touch:** `src/views_deck.rs`, `src/views_overview.rs`,
  `src/build.rs`
- **Deliverable:** A local-time window (for example 22:00 → 07:00) that starts
  AUTONOMOUS MODE when a signed-in account is available and stops it at the end,
  shown on the autonomy card and CLI status. It never changes login or pairing.
- **Acceptance:** unit tests for the window helper and settings round trip;
  `cargo test autonomy:: night::` passes; CLI status shows the window and the
  next action; e2e checks a forced window boundary.
- **Status (2026-12-19):** DONE. `Settings.autonomy_schedule_start` /
  `autonomy_schedule_end` (serde default, empty = off; round-trip test);
  `ScheduledAutonomy`, `scheduled_autonomy_action`, `AutonomyScheduleInfo` /
  `autonomy_schedule_info` in `src/autonomy.rs` (overnight windows supported,
  end-exclusive, `Stop` only when the schedule owns the run);
  `autonomy_schedule_tick` runs from `night_tick` at most once a minute, needs
  `autonomy_ready()` and `brain_auto_candidate()`, sets `autonomy_sched_owned`,
  and logs/toasts start and stop; status JSON adds
  `schedule_on/start/end/in_window/next/next_at/owned`; `POST /ctl/autonomy`
  accepts `schedule` with `start`/`end` (both empty/off clears; missing fields
  or invalid pairs refused); `buffdeck-msg autonomy schedule HH:MM HH:MM` and
  `schedule off` (a bare `schedule` prints the usage error);
  `autonomy status` prints
  `  schedule: 22:00 → 07:00 · outside window · next: start at 22:00` (or
  `  schedule: off`); the VISUAL card shows a `SCHEDULE …` line and a
  `SCHEDULED` pill. Any manual off inside a window (STOP, brain/away/night off,
  brain chat close) suppresses the schedule until the window ends
  (`autonomy_sched_suppressed`); status shows `next: none` while suppressed and
  `stop at now` for an overdue owned run; clearing the schedule leaves a
  running mode on; login and pairing are untouched. Unit tests in `autonomy`,
  `night`, and `config`; the `autonomy-mode` e2e sets a window around the
  current local minute, checks the next tick starts autonomy (`autonomy: on`,
  schedule line, `scheduled autonomy started` log), moves the window away, and
  checks the next tick stops it (`autonomy: off`, `scheduled autonomy ended`
  log), then clears the schedule (`autonomy-sched`). **Limit:** the forced
  boundary uses the real local clock plus the command's retry-timer reset
  rather than a clock override, and the suppression flag is runtime-only and
  not driven by e2e.

### AM6 — Autonomy limits (M) — DONE (2026-12-19)

- **Owns:** `src/config.rs`, `src/autonomy.rs`, `src/brain.rs`,
  `src/control.rs`, `src/msg_cli.rs`, `src/views_autonomy.rs`, `scripts/e2e.sh`
- **Reads:** `src/autopilot.rs`, `src/night.rs`, `src/app.rs`, `docs/AUTONOMY.md`
- **Do not touch:** `src/build.rs`, `src/views_overview.rs`, `src/views_deck.rs`
- **Deliverable:** Two clear caps: maximum parallel workers (1–4) and a daily
  dispatch cap. Reaching a cap sets a visible blocker and stops dispatch with
  one toast and one log line; raising the cap or the next day resumes work.
- **Acceptance:** unit tests for the cap checks and day reset; status JSON and
  CLI print the limits and current counts; e2e shows the cap stop and resume.
- **Status (2026-12-19):** DONE. Settings `autonomy_max_parallel` (default 4,
  range 1–4) and `autonomy_daily_cap` (default 100, range 1–999) sanitize and
  clamp in `src/config.rs`. `src/autonomy.rs` keeps a durable 0600 local-day
  ledger `<home>/autonomy_limits.json` (a corrupt file reads as zero),
  computes `limits_block_reason` (daily cap first, then `WORKER CAP x/y workers
  busy`), counts busy workers with `busy_worker_count` (unique busy CLI slots
  plus unique `claimed`/`verifying` task owners: Freebuff slots and provider
  aliases), and provides `limits_status`, `AutonomyLimitsInfo`,
  `record_dispatch`, `autonomy_limits_check`, `autonomy_note_dispatch`, and
  `autonomy_limits_save`. Caps guard the autonomous paths
  (`tick_auto_dispatch` and `brain_dispatch_next` used by RUN NOW / DISPATCH
  NEXT); reaching a cap sets `autonomy_cap_block` and shows one toast and one
  `limits stop:` log line per distinct reason; raising the cap or a new local
  day clears the blocker and resumes work. Explicit human `task dispatch` is
  not capped. Status JSON adds a `limits` object and blockers; the CLI prints
  `limits: 1/2 workers · 2/10 dispatches today (YYYY-MM-DD)` with
  ` · BLOCKED: ...` when capped; `POST /ctl/autonomy` accepts `limits`
  (aliases `parallel` / `daily`); `buffdeck-msg autonomy limits [--parallel
  1..4] [--daily 1..999]` sets or prints caps. The VISUAL card shows a `LIMITS:`
  line, NEEDS YOU / BLOCKED line, `autolimpar` / `autolimdaily` inputs, and
  SAVE LIMITS. Unit tests cover clamping, cap reasons, busy-worker dedup, day
  reset, and the ledger. The `autonomy` e2e enables Kilo + OpenCode with acks
  off: `--parallel 1` lets task one claim Kilo, blocks task two with
  `BLOCKED: WORKER CAP 1/1 workers busy` and one log line, a second RUN NOW
  stays a no-op, `--parallel 2` clears the blocker and dispatches task two to
  OpenCode (`2/2 workers · 2/10 dispatches today`), and both fake providers
  receive their prompt. **Limits:** the ledger counts autonomous dispatches
  only (manual `task dispatch` is uncapped and unrecorded); busy workers come
  from live CLI slots and claimed/verifying task owners, not provider PTY
  status; the VISUAL inputs and SAVE LIMITS button are not pointer-clicked in
  e2e.

### AM7 — Auto-recovery reviewer (M) — DONE (2026-12-19)

- **Owns:** `src/autonomy.rs`, `src/brain.rs`, `src/autopilot.rs`,
  `src/build.rs`, `src/views_autonomy.rs`, `scripts/e2e.sh`
- **Reads:** `src/control.rs`, `src/config.rs`, `docs/BUILD-LOOP.md`,
  `docs/AUTONOMY.md`
- **Do not touch:** `src/msg_cli.rs`, `src/views_overview.rs`, `src/views_deck.rs`
- **Deliverable:** When a task uses all tries or a build fails, one capped
  recovery pass can reopen the task with fresh tries after writing a memory
  note. The attempt is capped (one per task/build per day) and shows as
  **RECOVERED** on the board; the user can still press **RETRY** by hand.
- **Acceptance:** unit tests for the once-per-day cap and fresh tries; e2e
  fails a verify check to the limit, sees one recovery pass, and sees the cap
  hold on the second failure.
- **Status (2026-12-19):** DONE. `reserve_recovery` / `recover_failed_task`
  in `src/autonomy.rs` keep the capped `<home>/recovery.json` (0600, atomic)
  and write one `recovery` memory note; `autopilot::reopen_recovered` resets
  tries, and `verify_fail` calls it when a task reaches `MAX_TASK_TRIES`.
  `build::try_recover_failed_build` runs after every failed finalize for the
  build (`build:<id>`) and each task (`task:<id>`), reactivating the build;
  the stale-lease reclaim in `brain.rs` recovers too. A failed reopen drops
  its reservation (`release_recovery`), and a corrupt `recovery.json` is
  quarantined as `recovery.json.corrupt-<ms>`. The task board shows a
  **RECOVERED** pill and a daily-cap hint; manual **RETRY** is unchanged.
  New unit tests in `autopilot`, `autonomy`, and `build`; the `build` e2e
  claims a failing verify task three times, checks `pending` with one
  `recovery` note, claims it three more times, and checks the same-day cap
  holds (`failed`, still one note).

### AM8 — Autonomy digest (S) — DONE (2026-12-19)

- **Owns:** `src/autonomy.rs`, `src/brain.rs`, `src/views_overview.rs`,
  `src/msg_cli.rs`, `scripts/e2e.sh`
- **Reads:** `src/night.rs`, `src/app.rs`, `docs/NIGHT-MODE.md`,
  `docs/AUTONOMY.md`
- **Do not touch:** `src/views_autonomy.rs`, `src/control.rs`, `src/build.rs`
- **Deliverable:** STOP or a mode summary writes `AUTONOMY.md` in the brain
  folder with what ran, board counts, blockers, and the next step, like the
  night `MORNING.md` report outside night mode. The card links the last digest.
- **Acceptance:** unit test for digest text; e2e stops the mode and checks the
  file in the temp brain folder; docs updated.
- **Status (2026-12-19):** DONE. `digest_text` / `write_autonomy_digest` in
  `src/autonomy.rs` write `<home>/brain/AUTONOMY.md` on STOP and when a mode
  end clears an active mode; 2 unit tests; `autonomy-mode` e2e checks the file
  and the `digest:` status line; the card shows `DIGEST: <path>`.

### AM9 — Multi-PC task board (L) — DONE (2026-12-19)

- **Owns:** `src/autonomy.rs`, `src/claims.rs`, `src/fleet.rs`,
  `src/views_autonomy.rs`, `src/control.rs`, `docs/CROSS-PC-TASKS.md`,
  `scripts/e2e.sh`
- **Reads:** `src/peers.rs`, `src/bus.rs`, `src/views_a2a.rs`, `src/build.rs`
- **Do not touch:** `src/brain.rs`, `src/views_deck.rs`, `src/autopilot.rs`
- **Deliverable:** The board shows tasks and claims from paired PCs over the
  signed agent trust level, one home PC per task, with the same WAITING /
  RUNNING / NEEDS YOU / DONE columns. Remote assign stays signed and rate
  limited; trust changes stay human-only.
- **Acceptance:** `scripts/e2e.sh link` shows a task from both PCs in the right
  columns; unit tests cover conflict and duplicate events; no new remote
  settings path.
- **Status (2026-12-19):** DONE. `src/autonomy.rs` adds `TaskBoardEvent`,
  `RemoteTask`, `apply_remote_task_event`, `board_entries`, and
  `board_snapshot_json`; `<home>/remote_tasks.json` (0600, 200 rows, 400 seen
  event ids) caches remote rows. The event `home` must match the signed peer,
  a task id belongs to one home PC, the newest `updated_at` wins, stale,
  duplicate event id, and duplicate state are no-ops, same-timestamp conflicts
  are refused, tombstones stop replay resurrection, and a local task id wins
  over a remote row on this PC's board. `Control::sync_local_task_board`
  publishes compact events on bus topic `task-board` (and tombstones) with
  `/bus` push plus `/bus-pull` replay and per-peer cursors; side effects need
  `agent`/`control` trust, while `messages` stays passive. Events are
  normalized, redacted field-by-field, and byte-capped on the home PC before
  serialization (`TaskBoardEvent::normalized`, `task_board_event_json`, hard
  cap 1900 bytes under the 2000-byte bus line); `/bus` and `/bus-pull` parse
  and sanitize structured `task-board` JSON with `sanitize_task_board_text`
  instead of plain-text redaction over the JSON envelope, refusing malformed
  push text and skipping bad pulled events. Duplicate `/bus` events re-run
  side effects under current trust (so a `messages`-trust event applies after
  a human upgrade), and `handle_claim_from` / `handle_claims` pull peer bus
  events and replay local `claims` events before checking local claims.
  `POST /ctl/task-board` and `buffdeck-msg task board [--json]` return the
  merged WAITING / RUNNING / NEEDS YOU / DONE columns with each row's home PC,
  remote flag, and worker `<PC>/<account>`, plus local and remote claims.
  `views_autonomy.rs` shows remote cards with a `HOME <PC>` pill, a worker
  PC/account pill, no local RETRY button, a `CLAIMS` row, and a `FROM PEERS`
  count; the card starts a throttled (4 s) background publish/pull while
  paired PCs exist and remote events trigger a redraw on the next app tick.
  `buffdeck-msg task assign <id> <PC>/aN` sends a signed `POST /task-assign`
  from the requester to the task's home PC; both sides require `agent` trust,
  the receiver limits it to 10 requests per peer per minute, the worker PC
  must be the task home PC, and the home PC claims the task for a local
  account through the existing `handle_task_claim` checks. Requests are
  audited; `/task-assign` rejects unsigned calls with 403 and `/settings` is
  404; trust changes stay human-only. Five new unit tests cover duplicate,
  stale, conflict, wrong-home, one-home, local-wins, column merge, trust
  refusal, remote claims, the assign rate limit, long/secret event transport
  and redaction under the bus limit, duplicate replay after a trust upgrade,
  and claim replay after restart. The `link` e2e creates one task
  on each PC, checks both boards see both homes in WAITING, crosses a claim
  and blocks a conflicting one, assigns LINK-B's task to `LINK-B/a1` from
  LINK-A, and checks both boards move it to RUNNING with home `LINK-B` and
  worker `LINK-B/a1`, plus the signature/settings gates. **Limits:** remote
  rows are cache copies; task ids are not home-prefixed; remote assign claims
  only a home-PC local account (no remote chat launch, `task-result`, or
  offline assign outbox yet); remote claims are a memory cache rebuilt from
  `claims` bus events (pulled before local claims and replayed after restart),
  not a separate lease store; task-board events are accepted only directly
  from the home PC (no multi-hop relay); the two-PC board UI is not
  pointer-clicked in sway.

### AM10 — Auto-create a project from a goal (M) — DONE (2026-12-19)

- **Owns:** `src/project.rs`, `src/autonomy.rs`, `src/control.rs`,
  `src/msg_cli.rs`, `src/views_autonomy.rs`, `scripts/e2e.sh`
- **Reads:** `src/views_overview.rs`, `src/config.rs`, `docs/AUTONOMY.md`
- **Do not touch:** `src/brain.rs`, `src/build.rs`, `src/views_deck.rs`
- **Deliverable:** A goal on the autonomy card can make a simple project folder
  (the existing `new-project --idea` path), then start a build in it with a
  plan task. It refuses bad names and never writes outside the chosen projects
  root.
- **Acceptance:** unit tests for the preflight and folder path; e2e starts a
  build from a goal and finds the plan task and project folder; docs updated.
- **Status (2026-12-19):** DONE. `src/project.rs` adds `GOAL_MAX_CHARS`
  (1,000), `GoalProject`, `prepare_goal_project` (validates the name and short
  goal with the existing `validate_name`/`preflight`, refuses traversal,
  existing folders, symlinks, empty/too-long goals, and creates one direct
  child folder under the projects root through the `new-project` simple path
  with a `.projmap.json` entry), and `rollback_created_project`. A missing
  projects root is created only when its own parent exists; a root that is a
  symlink or non-folder, or whose parent is missing, is refused, so nothing
  above the chosen root is created. `Control::handle_goal_project` /
  `handle_goal_project_in` check the PLAN gate, hold a process-wide goal lock
  (so two concurrent requests for one name cannot both pass), make the
  folder, call the existing `handle_build_create` (active build with its
  pending `plan` task), and roll back the folder and map entry if the build
  cannot start. `POST /ctl/autonomy` accepts
  `{"action":"goal","name":"...","idea":"..."}` (alias `project`,
  `goal` field) synchronously; `buffdeck-msg autonomy goal <name> --idea
  "<short goal>"` prints the folder, build, and plan task ids; the VISUAL
  AUTONOMY card has a wrapping `GOAL → PROJECT` row (`autonomy-goal-name`,
  `autonomy-goal-text`, `autonomy-goal-start`). Unit tests cover validation,
  creation, root-parent rule, concurrent duplicate requests, build-failure
  rollback, control JSON, and CLI parsing; the `autonomy` e2e creates
  `goal-demo` under a temp projects root and checks the folder,
  `.projmap.json`, active build, pending plan task, plus traversal and
  duplicate refusals. **Limits:** goal is plain short text (no goals store or
  templates at AM10; AM-B1 below adds saved goal templates); the UI row is not
  pointer-clicked in e2e; the duplicate/refusal and build paths run through
  the CLI/control route.

- **AM-B1 — Goal templates (DONE 2026-12-19, with DP-B5).** `src/goal_templates.rs`
  stores saved goals and task lists in local `<home>/goal_templates.json`
  (0600, atomic temp+rename, process lock; max 50 templates, id <= 32
  `[a-z0-9][a-z0-9_-]*`, name <= 60, goal <= 1,000, up to 12 task titles x 120
  chars; whitespace collapse, case-insensitive task de-duplication, secret
  redaction before the length checks so save and load always agree;
  corrupt/missing file reads empty and invalid/duplicate entries are dropped;
  updates keep `created_at`; new ids are refused at the cap while updates
  still work). `buffdeck-msg goal template list [--json] | save <id> [--name
  <label>] --goal "<text>" [--task "<title>"]... | rm <id>` works when
  BuffDeck is closed; `POST /ctl/goal-templates` exposes list,
  save/add/upsert/set, and rm/remove/delete. `autonomy goal <name> --template
  <id>` (and `POST /ctl/autonomy` with `template`) makes the new project
  folder, uses the template goal when `--idea` is empty (explicit idea wins),
  and adds each template task as a pending `stage:"build"` task on the build
  via `handle_task_add_full` with detail `From goal template <name> (<id>)`,
  source `goal-template:<id>:<build>:<n>`, folder, project, and `depends_on`
  set to the build's plan task so template work stays blocked until the plan
  is done and verified; a missing or bad template is refused before any
  folder exists, and the folder rollback on build-create failure is unchanged.
  `handle_build_from_template` and `build create --template` do the same in an
  existing folder (project from the canonical folder; `from_slot` forwarded;
  a missing, empty, or invalid template id is refused by the CLI). The VISUAL
  AUTONOMY card adds a wrapping `GOAL TEMPLATES` row after `GOAL → PROJECT`:
  a button for every saved template (`autonomy-goal-tpl-<id>`) fills the goal
  input and prefills the project name when empty (or still the previous
  template id), START FROM GOAL applies the selected template, and CLEAR
  TEMPLATE (`autonomy-goal-template-clear`) drops the selection and stays
  visible with a `<id> MISSING` pill when the saved template was removed; an
  empty store shows the save command hint. Evidence: seven new unit tests
  (store validation/redaction including a redaction-before-limits disk round
  trip, save/update/remove/cap + 0600, corrupt/partial load, control
  save/list/apply/override/build-from-template/PLAN refusal plus template
  tasks blocked until the plan is done, the `/ctl/goal-templates` HTTP route,
  and CLI/autonomy parsing); `autonomy` e2e saves, lists (text + JSON),
  applies `notes` to `tpl-demo` (checks folder, build goal, plan task, 2
  pending build tasks chained after the plan task, log `template=notes
  template_tasks=2`), runs `build create --template notes` in a second folder
  (2 chained tasks, goal/project checked), refuses missing/bad templates and
  a bare `--template`, updates, removes, and checks store mode 0600; `code`
  e2e exercises `code_goal_template_use` via
  `BUFFDECK_DEV_CODE_GOAL_TEMPLATE` (build, plan task, 2 pending tasks chained
  after the plan task, screenshot viewed); `autonomy-mode` visual check
  passed. **Audit hardening (after one audit pass):** redaction before store
  limits, plan-task dependency for template tasks, stale-selection MISSING
  pill + always-visible CLEAR TEMPLATE, all templates listed in both UI rows
  (no 6-template cutoff), `build create --template` value/id validation,
  canonical project derivation, `from_slot` forwarding, and the HTTP route
  test. **Limits:** UI template buttons are driven by the dev hook/render
  checks, not pointer-clicked; templates are authored through the CLI or
  `/ctl/goal-templates` (no in-card editor); CODE starts builds only in the
  already-open folder; templates are local to this PC with no LAN sync; task
  entries are titles only; if a template task add fails after the build
  exists (disk error), the build stays and an error naming the build is
  returned.

- **AM-B2 — Notification hooks (DONE 2026-12-19, PO wave).**
  `EventKind::Autonomy`, `NotifyPrefs.autonomy`, `Settings.notify_autonomy`
  (default true; CONFIG switch `notify-autonomy`: `autonomy stops on a cap or
  a task reaches NEEDS YOU`), `EventTarget::visual()` (bell click opens
  VISUAL) and `AppView::autonomy_notice` (`[autonomy] notify: <text>` log plus
  bell/desktop event). Text is generic and never contains task titles: cap
  stops emit `Auto-dispatch paused: <reason>` once per distinct blocked state
  from `autonomy_limits_check`; newly NEEDS YOU tasks emit `Needs you: 1 task
  needs you.` or `Needs you: N tasks need you.` from
  `autonomy_needs_you_tick` in `app::tick`. Arming is lazy: the first active
  tick of an autonomy or night spell seeds the board, so enabling either mode
  never replays existing failures; leaving both clears the state. Old
  `settings.json` files get the default via `#[serde(default)]`. Evidence:
  unit coverage in `notify.rs` (pref allowed/disabled + visual target) and
  autonomy needs-you helpers; `autonomy-mode` e2e fails a task and waits for
  `[autonomy] notify: Needs you: 1 task needs you.`; `autonomy` e2e checks one
  `[autonomy] notify: Auto-dispatch paused: WORKER CAP 1/1 workers busy` line.
  **Limits:** the bell panel click target "visual" is not pointer-clicked in
  e2e; desktop notifications follow the existing notifier/quiet rules.
- **AM-B3 — Adaptive brain sleep (DONE 2026-12-19, PO wave).** Pure
  `BrainTickState { Verifying, Active, Quiet }`, `board_tick_state` (verifying
  wins; pending/claimed active; done/failed-only quiet) and
  `adaptive_interval_ms` (verifying = half base with 100 ms floor, active =
  base, quiet = 4x base capped at 4 h) in `src/brain.rs`. The gap is used when
  queueing an away tick and after a user instruction; when active or verifying
  work appears while waiting on a long quiet gap, `tick_brain` pulls the next
  tick forward to the shorter gap. `brain_status_json` adds `tick_state` and
  `tick_gap_ms`; `buffdeck-msg brain status` prints `tick gap: Ns (state)`.
  The quota guard, failover, sleep/wake rules and night restart budget are
  unchanged. Evidence: `brain::tests::adaptive_tick_state_and_gap_follow_board_activity`;
  `brain` e2e asserts the `tick gap:` line format; `autonomy-mode` log shows
  an adapted gap (`away tick queued; next gap ... ms`). **NX hardening
  (2026-12-19):** `board_tick_state_merged(local, remote)` now includes cached
  remote tasks from paired PCs, so remote pending/claimed work uses the active
  gap and remote verifying work uses the verifying gap (done/failed-only
  remote rows stay quiet); `autonomy::load_remote_file` uses `TextCache` so
  repeated reads skip the JSON parse while bytes are unchanged; unit coverage
  extended. **Limits:** adaptive state reads local tasks + the cached remote
  board; the 4 h cap keeps quiet boards responsive.
- **AM-B4 — Board filters and history (DONE 2026-12-19, PO wave).**
  `BoardFilter { project, build }` (case-insensitive exact match, empty field
  = all), `filter_board_view`, and `board_snapshot_json_filtered` (adds
  `filter` only when set). `handle_task_board_filtered` serves `POST
  /ctl/task-board` with `project`, `build`, and `history`; with `history` it
  adds `history` + `history_total` from `build::report_history`: saved
  `*.md` reports under `<home>/builds` with finished statuses (done, failed,
  cancelled) older than 24 h, newest first, filtered by the same project/build
  filter before the 6-row display limit. Reports are read head-only (8 KiB,
  regular files only, symlinks skipped, up to 200 files) and cached by
  directory path + mtime, so the temp+rename report writes invalidate it at
  once (an in-place edit does not). CLI: `buffdeck-msg task board [--json]
  [--project P] [--build ID] [--history]`, with `--project needs a project
  name` / `--build needs a build id` errors and `FILTER:` + `HISTORY · 24H+
  (n)` text lines. VISUAL card: wrapping `FILTER` row with `ALL`, up to 4
  project and 4 build chips (from current board tasks and old reports),
  `CLEAR FILTER`, plus an `OLDER REPORTS · 24H+` pill row filtered by the
  active filter. Evidence: `autonomy::tests::board_filter_matches_project_build_reports_and_snapshot`,
  `build::tests::report_history_lists_old_finished_builds_and_cache_sees_new_files`,
  and `autonomy` e2e `board-filter` (project/build filters, combined filter,
  history by build, `--history` JSON and text, filtered history, missing-value
  errors). **NX hardening (2026-12-19):** the `/ctl/task-board` POST route now
  goes through `handle_task_board_http` with a control unit test
  (  `task_board_http_route_filters_projects_builds_and_old_history`) covering
  project/build/combined/history/default/invalid types/malformed JSON;
  `autonomy-mode` seeds an old report, clicks `P · E2E` before the 1280x720
  screenshot (viewed: FILTER chips + OLDER REPORTS pill), then pointer-clicks
  `ALL`, `B · OLD-SHIP`, `ALL`, `P · E2E` and `CLEAR FILTER` with
  `[autonomy] board filter:` log checks; filter chip actions log one-line
  trimmed `project=... build=...` values. **Limits:** UI chips show at most 4
  options per kind (CLI has no option cap); history only shows saved reports
  (no separate archive store); report cache still assumes temp+rename report
  writes; remote-tick wiring is unit-tested (no e2e seeds `remote_tasks.json`).

## BACKLOG (later)

No open autonomy cards. Future ideas stay out of this board until the user
names one (for example a saved-report archive or multi-hop remote boards).

## Links

- [ROADMAP-1.0.md](ROADMAP-1.0.md) — release gate R5 and delivered 1.0 cards.
- [AUTONOMY.md](AUTONOMY.md) — mode guide, loop, task board, and safety.
- [BUILD-LOOP.md](BUILD-LOOP.md) — build state machine, reports, and a2a builds.
- [NIGHT-MODE.md](NIGHT-MODE.md) — night mode, keep-awake, and `MORNING.md`.
- [CROSS-PC-TASKS.md](CROSS-PC-TASKS.md) — shared board and coordinator design.
