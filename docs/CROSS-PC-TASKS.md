# Cross-PC tasks and any-account control (design notes)

Status: design notes from 2026-12-18; AM9 (multi-PC task board, task
board events, claims on the board, and signed remote assign) is implemented
as of 2026-12-19. The wider flow below (remote chat execution, task-result,
offline assign outbox, portable coordinator) is still design. This builds on
`docs/AUTONOMY.md` (local task list `tasks.json`, memory `memory.json`),
`docs/CROSS-PC.md` (auto-pair, signed LAN), and `docs/NIGHT-MODE.md`.

Goal: the user manages work on both PCs from either PC, and any signed-in
assistant account on either PC can be the one in control.

## The model in one picture

```
        +-------------------------- Linux PC --------------------------+
        |  Brain account (any slot)  --lease-->  Coordinator role      |
        |  tasks it owns:  home = linux                                |
        |  workers: a1, a2, a3 (local chats)                           |
        +--------------------------------------------------------------+
                      signed LAN (bus, mail, task events)
        +-------------------------- Windows PC ------------------------+
        |  Brain account (any slot)  --lease-->  Coordinator role      |
        |  tasks it owns:  home = windows                              |
        |  workers: a1, a2 (local chats)                               |
        +--------------------------------------------------------------+
```

There is one shared task board and one coordinator at a time. Any agent
account can be promoted to coordinator. The other PC keeps its own accounts
and files; nothing moves between PCs unless a task asks for it.

## 1. One board, one home per task

- Every task has a `home` PC (where its project files live) and an `id` that
  includes the home PC name, for example `win-0007`. Ids are never reused.
- Both PCs hold a copy of the board. The home PC is the only writer of the
  task's state. Other PCs send change requests as events; the home PC
  applies them and publishes the new state.
- Rationale: two writers on one JSON file across a LAN need locking, clocks
  and conflict rules. One writer per task needs none of that. The board copy
  is a cache that can always be rebuilt from the home PC's reply.
- Sync is event based and resumable: each PC keeps a sequence number. On
  reconnect it sends everything after the peer's last seen sequence. Today
  `/bus` only pushes; adding a pull/replay call gives store-and-forward.
- Offline rule: a task change sent to an offline PC stays in the local
  outbox with its id. When the PC returns, it is delivered once. The
  receiver ignores a duplicate id. This is the same duplicate rule the bus
  already uses.

## 2. Task states and how a task runs

`pending -> claimed -> running -> done | failed | blocked`

- `claimed` names the worker (PC + account) and holds a lease with an
  expiry (for example 5 minutes, renewed by a heartbeat while the chat
  works).
- A lease expiry with no heartbeat returns the task to `pending` (tries + 1).
  After 3 tries it becomes `failed` and needs a human or the brain's review.
- `blocked` carries a one-line question for the user. The brain moves on to
  the next task instead of waiting.
- Idempotency: a worker never starts a task whose id it already ran on that
  PC. Each start is logged as an event with (task id, PC, account, time).

## 3. Any account can be the brain

- The brain is a role, not a fixed slot. Any signed-in account on either PC
  can take it. Today brain mode already picks a slot in the app; the next
  step is to make the role portable across PCs.
- Coordinator lease: the brain holds a lease record on the shared bus
  (`coordinator = <pc>/<account>`, `until = now + 30 s`). It renews every
  10 s. Exactly one brain acts as coordinator at a time.
- Handover: when the user switches the brain, or the lease expires, the next
  brain reads the board, the memory notes and the outbox, then continues.
  Nothing important lives only in the old chat's context.
- Standby brain (optional): one more signed-in account watches the lease.
  If the coordinator dies, the standby takes over after the lease expires.
  This costs one idle chat, no tokens until it acts.
- What the brain reads on wake: open tasks, overdue replies, unread mail,
  new bus events since its cursor, recent memory notes. One compact prompt.
- Any account can be told "you are in control". The app never assumes slot
  1 is the boss. The current brain slot is just the account holding the
  lease.

## 4. Sending work to the other PC

- `buffdeck-msg task assign <id> <PC>/aN` asks the home PC to put task
  `<id>` on worker `<PC>/aN`. The requester needs the peer trust level
  `agent` (see below), not `control`.
- Remote worker flow:
  1. Coordinator sends `task-assign` (signed `POST` to the peer).
  2. Peer checks trust, account is signed in and not busy, and the task is
     for its PC or has a clear instruction with paths. It accepts and
     replies with the worker and lease.
  3. Peer opens a chat in the task's project folder (by `.freebuff/project-id`
     when present, not by path) or uses the project path given in the task.
  4. When the turn ends, the peer sends `task-result` with the summary and
     status. The coordinator records it on the home board and in memory.
- If the peer is offline, the assign stays in the outbox. When it comes
  back, the assign is delivered and the coordinator is told.
- Safety: the remote prompt is plain text from the coordinator, typed into
  a local chat. It cannot change account, pairing, trust or firewall
  settings. Commands that change settings stay human-only.

## 5. Trust levels for bots

Today trust has `status`, `messages`, `control`, and remote control asks for
approval each time. For autonomous work add one level, `agent`, that allows:

- task assign, task result, mail, bus events
- start a chat in a known project folder and type a prompt

It does not allow stop, restart, unpair, trust changes or account changes.
Every accepted request is logged as one row (peer, action, task id, result).
A per-peer rate limit and a daily cap keep a loop from flooding the other
PC. The human can drop a peer back to `messages` at any time.

## 6. What the human sees

One board in BuffDeck (Overview, and later a TASKS screen):

- Columns or chips: waiting, running, needs you, done, failed.
- Each row: title, home PC, worker account, age, last result line.
- **NEEDS YOU** rows show the one-line question from `blocked`.
- One-click actions: take over, reassign to another account or PC, retry,
  cancel. No raw JSON, ids or paths unless copied on purpose.

The user should never need to know which PC holds which file. The board
says "on Windows · a2 · running 2m" or "waiting for Linux to come back".

## 7. Smallest useful first slices

1. **Pull sync for the bus and task board.** Add `GET /bus?since=N` on the
   signed fleet server and a per-peer cursor. Then both PCs can rebuild the
   board after downtime.
2. **Home-PC task events.** Two new bus event types, `task-update` and
   `task-request`, with the home PC as single writer. The local `tasks.json`
   stays the source of truth on the home PC.
3. **Coordinator lease.** A lease record on the bus plus renew/expire in
   the app tick. The existing brain picks up the lease instead of being a
   local-only switch.
4. **`agent` trust and `task-assign` / `task-result`.** Signed peer routes,
   audit rows, offline outbox.
5. **Board view.** A TASKS card in Overview grouped by PC and status, with
   NEEDS YOU on top.

Each slice is small, testable with two local instances under headless sway
(like the `lan` and `autonomy` e2e suites), and keeps both PCs usable when
the other is off.

## 8. AM9 implementation (2026-12-19)

What is on disk now:

- **Home PC and events.** `src/autonomy/` (`remote.rs`) defines `TaskBoardEvent` and
  `RemoteTask`. The home PC is the only writer of its tasks: it publishes a
  compact JSON event on bus topic `task-board` (`home`, `id`, `title`,
  `project`, `status`, `account`, `priority`, `tries`, `build_id`, `stage`,
  short `result`/`check`, timestamps, `deleted`) when a local task changes
  or is removed. `Control::sync_local_task_board` diffs local `tasks.json`
  against `<home>/task_board_published.json` (0600), publishes changed/new
  tasks and tombstones, and pushes the event over signed `/bus` to paired
  PCs. The UI card also calls `ensure_task_board_sync` every 4 s (paired PCs
  only) to publish missed local changes and pull peer events with `/bus-pull`
  (the same pull as `/ctl/bus-pull`); `buffdeck-msg task board` pulls
  explicitly. Every event is normalized field-by-field on the home PC
  (`TaskBoardEvent::normalized`: redact secrets, collapse whitespace, byte-cap
  fields) and serialized with `task_board_event_json` (hard cap
  `MAX_TASK_EVENT_BYTES` = 1900, below the 2000-byte bus line), so a long
  result/check or a secret-looking title can neither overflow the bus line nor
  be truncated into invalid JSON. `/bus` and `/bus-pull` parse and sanitize
  `task-board` text with `sanitize_task_board_text` instead of free-text
  redaction over the JSON envelope; malformed push text is refused and a bad
  pulled event is skipped without stopping later events.
- **Remote cache rules.** `apply_remote_task_event` stores remote rows in
  `<home>/remote_tasks.json` (0600, at most 200 rows and 400 recent event
  ids). The event `home` must match the authenticated peer; a task id belongs
  to exactly one home PC; the newest `updated_at` from that home wins; older
  events are stale; duplicate event ids and identical state are no-ops;
  two different states at the same `updated_at` are refused; tombstones hide
  removed tasks so an older replay cannot revive them. Local tasks win if a
  remote row uses the same id on this PC's board. Side effects only run when
  the peer trust is `agent` or `control`; `messages` trust stays passive.
  Duplicate `/bus` events re-run the side effect under current trust, so an
  event first stored while the peer was at `messages` trust applies after the
  human upgrades the peer; duplicate task and claim events stay idempotent.
- **One board, same columns.** `board_entries` / `board_snapshot_json` merge
  local tasks (home = this PC) and remote cached tasks into the same
  WAITING / RUNNING / NEEDS YOU / DONE columns with the same sorting and
  done-window rules. `views_autonomy.rs` renders remote cards with a
  `HOME <PC>` pill, worker as `<PC>/<account>`, and no local RETRY button;
  active claims from this PC and paired PCs appear on a `CLAIMS` row.
  `POST /ctl/task-board` and `buffdeck-msg task board [--json]` return the
  same snapshot with `home`, `remote`, `worker`, columns, counts, and claims.
  `handle_claims` / `active_claims` merge local claims with remote claims
  mirrored on bus topic `claims`. `handle_claim_from` and `handle_claims`
  pull peer bus events first and replay local `claims` bus events (only from
  paired peers with `agent`/`control` trust) so a claim survives restart and
  offline time before a local claim is checked.
- **Signed remote assign.** `buffdeck-msg task assign <id> <PC>/aN` calls
  local `POST /ctl/task-assign`; a task on another PC goes as a signed
  `POST /task-assign` to that home PC. Both sides require peer trust `agent`
  (or `control`); the receiver rate-limits `/task-assign` to 10 requests per
  peer per minute (`429` with `rate_limited`). The worker PC must be the
  task's home PC, and the home PC claims the task for a local account through
  the existing `handle_task_claim` checks (signed in, idle, not the brain,
  build/PLAN/dependency gates). Accepted and refused requests are logged as
  one audit row (peer, task id, worker, reason). There is no new remote
  settings path: unsigned `/task-assign` is `403` and `/settings` is `404`;
  trust changes stay human-only in CONFIG / `peers.json`.
- **Evidence.** Unit tests cover duplicate event ids/state, stale/older
  events, same-timestamp conflicts, home mismatch, one home per task id,
  local home winning a board id collision, column placement, trust refusal,
  remote claim merge, and remote assign rate limit
  (`autonomy::tests::remote_task_events_dedupe_stale_and_conflict_rules`,
  `autonomy::tests::board_entries_merge_homes_keep_one_home_for_local_ids_and_use_columns`,
  `control::tests::remote_task_board_sync_trust_conflict_and_assign_rate_limit`),
  plus long/secret event transport and redaction under the bus line
  (`autonomy::tests::task_board_event_json_fits_bus_limit_and_redacts_fields`)
  and structured `/bus` sanitization, duplicate replay after trust upgrade,
  and remote-claim replay after restart
  (`control::tests::remote_task_board_bus_keeps_json_on_long_and_secret_tasks_and_replays_claims`).
  The `link` e2e creates one task on each PC, checks both boards show both
  homes in WAITING, checks a claim crosses and blocks a conflicting claim,
  assigns LINK-B's task to `LINK-B/a1` from LINK-A, and checks both boards
  move it to RUNNING with home `LINK-B` and worker `LINK-B/a1`.

Limits of this slice (honest):

- Remote rows are cache copies; the home PC's `tasks.json` stays the source
  of truth. Task ids are still the existing local ids rather than
  home-prefixed ids; the remote cache refuses a second home for the same id
  and the board hides a remote row that collides with a local task id.
- Remote assign only claims a task for a local worker account on its home
  PC. It does not yet open a remote chat, type a prompt, send `task-result`,
  or keep an offline assign outbox (the bus task events themselves replay
  through `/bus-pull` with the per-peer cursor).
- Remote claims live in the control memory cache and are rebuilt from the
  `claims` bus topic (pull, push, and a local-bus replay after restart), not
  a separate persisted lease store; local claims stay in `claims.json`.
- Task-board events are accepted only directly from the task's home PC;
  a third PC relaying another PC's task-board event is ignored.
- The board UI refreshes on the next app tick after a remote event; the
  remote board and claims row are checked by CLI/control e2e and unit tests,
  not by pointer clicks on a two-PC sway screen.
