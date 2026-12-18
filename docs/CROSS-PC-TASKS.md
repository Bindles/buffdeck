# Cross-PC tasks and any-account control (design notes)

Status: thought exercise, 2026-12-18. No code yet. This builds on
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
