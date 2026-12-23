# Design notes: the agent door for BuffDeck (agentview)

Written 2026-12-23 by the `buffy-design` card. Source read: `C:/projects/buffy/*`, `C:/Users/B1NDL/Work/buffy-voice/README.md`, the local `rs-sdk` clone (`README.md`, `CLAUDE.md`), `buffdeck` `src/buffy_ctl.rs`, `src/app/tick/buffy.rs`, `src/control/http/routes_local.rs`, and the live loop folder `C:/Users/B1NDL/Work/loop/` (`state.md`, `info.json`).

This file gives the idea and the shape. The final merged design is `DESIGN.md` one level up.

---

## 1. The idea: one state, two doors

Like the RuneScape talk, the fix is not a smarter agent. The fix is an interface made for the agent.

BuffDeck already has one truth: the app state, the open project folder, `docs/tickets/`, and the loop folder. Today it has one door:

- **humanview** = the current screens (old UI and ONE). Great for Nick. We do not touch it. No layout change, no removed buttons, no new panels.

We add a second door on the same state:

- **agentview** = a small, fast, plain interface for Buffy.

Rules for agentview:

- No HTML. No screenshots. No mouse. No UI Automation. No clicking or pasting into windows.
- Local only. Plain JSON and plain text. No network, no paid calls.
- Fast: one call gives the whole state. Later calls give only the changes.
- Safe: every action says what it will do first (dry-run), and destructive actions need a confirm word.
- Same state: an action from agentview moves the real app, so Nick sees it. An action Nick does in humanview shows up in the next agentview read.

Why this works (from rs-sdk):

- The agent sees the world as one state object (`sdk.getState()`), not a pile of files.
- The agent acts with a small set of named actions (`bot.chopTree(tree)`), not clicks.
- A high-level action checks the effect. A low-level send only says "sent", not "worked". BuffDeck must do the same: `ok` only after reading the state back.
- The agent has one short guide and checked examples, plus a log of what it did.

---

## 2. What state to expose (one snapshot)

Everything Buffy needs for Nick's workflow in one JSON document:

```
{
  "seq": 431,                        // goes up every time anything changes
  "time": "2026-12-23 01:10:02",
  "app": {"state": "running", "pid": 29564, "layout": "one", "screen": "board"},
  "cursor": "c-431",                 // pass this to "changes" next time
  "project": {"id": "p-misc2", "name": "misc2", "path": "C:\\projects\\misc2", "open": "misc2"},
  "projects": [
    {"id": "p-misc2", "name": "misc2", "path": "...", "cards": 3, "pinned": true, "archived": false, "current": true}
  ],
  "board": {
    "cards": [
      {"id": "001", "title": "Answer questions", "stage": "grilling", "needs_you": true,
       "engine": null, "depends_on": [], "next": true}
    ],
    "columns": [{"stage": "grilling", "cards": ["001"]}],
    "next": {"label": "ANSWER QUESTIONS", "card": "001"}
  },
  "queue": [                         // from C:\projects\buffy\QUEUE.md
    {"id": "q-2", "n": 2, "title": "contrib folder, map INDEX", "state": "open", "ready": false}
  ],
  "chats": [                         // live chats, read from files, not from clicks
    {"id": "ch-buffy", "title": "Buffy thread", "project": null, "running": true, "last_reply_at": "..."}
  ],
  "pcs": [{"id": "asus", "role": "lead", "heartbeat_age_s": 42, "state": "ok"}],
  "team": {"lead": "buffy-0", "engines": [{"id": "freebuff-cli", "state": "ready"}]},
  "voice": {"mute": false, "speaking": false, "send_target": "buffy"},
  "asks": [{"id": "a-12", "from": "nick", "text": "...", "time": "..."}],
  "leases": [{"id": "l-ch-buffy", "owner": "buffy-0", "what": "chat:ch-buffy", "expires": "..."}],
  "gate": {"mode": "build", "layout": "one", "can_write": true}
}
```

Notes:

- **Short stable ids.** Cards use their existing id (`001`). Projects get `p-<name>`. Chats, queue rows, asks, and leases get short ids that never change. Buffy should not need full paths or long titles to name a thing.
- **Freshness.** `seq` goes up on any change. `cursor` is where this snapshot stopped. Buffy can tell stale data from fresh data.
- **One writer.** The app writes the snapshot each tick (it already writes `info.json` every 1 s and on change). Buffy reads it. Buffy never edits the snapshot.
- **Where it lives.** `C:/Users/B1NDL/Work/loop/agent/view.json` (or `info.json` extended). Keep `state.md` for humans and voice; add the new file for agents.

---

## 3. Reads that are fast

```
buffdeck agent view                 # the whole snapshot, one JSON line or pretty
buffdeck agent view --text          # same data, short plain text for voice/small models
buffdeck agent changes --since c-431  # only what changed since the cursor (empty = nothing new)
buffdeck agent wait --since c-431 --timeout 60   # block until something changes or timeout
```

- `view` is one local file read. Target: under 1 ms when the app is running (the app keeps it fresh). When the app is closed, build a snapshot from disk in one pass, the same way `info_for_cli` does now.
- `changes` returns the events log lines after the cursor (see section 5). It is the same data in small pieces.
- No polling loops with `sleep 2`. Buffy calls `wait` (or reads the events file with a cursor) so it wakes on change.
- Add `--section board|queue|chats|pcs` to cut the output when Buffy only needs one part. Default is the full snapshot, under about 4 KB for a normal PC.

---

## 4. Actions

One action per call. The result is `ok` or an error, in the same reply.

```
buffdeck agent do open --project misc2
# {"ok": true, "id": "act-1712-0007", "did": "open misc2", "proof": {"seq": 432, "project": "misc2"}, "cursor": "c-432"}

buffdeck agent do open --project nope
# {"ok": false, "id": "act-1712-0008", "error": "project not found: nope", "hint": "call: buffdeck agent view"}
```

Action rules:

1. **Small verbs.** Keep verbs short: `open`, `select`, `note`, `park`, `ask`, `start-next`, `stop`, `queue-take`, `queue-done`, `card-move`, `voice-say`. Each verb maps to one existing effect in `src/app/tick/buffy.rs` or `src/buffy_ctl.rs`.
2. **Dry-run first for anything that changes files or moves a card.**
   ```
   buffdeck agent do card-move --card 003 --to done --dry-run
   # {"ok": true, "dry_run": true, "would": "move card 003 grilling -> done", "needs_confirm": false}
   ```
3. **Confirm for destructive actions.** Delete a card, archive a project, send to a chat, stop a running turn, or write outside the loop folder. Such an action returns `{"ok": false, "needs_confirm": true, "confirm_token": "k-93ab"}`. Buffy repeats the call with `--confirm k-93ab`. The token expires in 60 s.
4. **Idempotency key.** Every action takes `--key <text>`. If Buffy retries after a crash or a timeout with the same key, the app returns the first result and does not run the action twice. Default key can be the action line hash. The result id `act-...` and the key are stored in the ledger.
5. **Permission levels.** Each verb has a level:
   - `read` (view, changes, wait): always allowed.
   - `write` (open, select, note, park, ask, start-next, stop, queue-take, queue-done): allowed when the app is running and the gate is open.
   - `destructive` (card-delete, project-archive, chat-send, chat-stop, file-write outside loop): needs confirm AND Nick's standing yes for that kind of action. Destructive never runs from an offline fallback.
6. **Batch.** One call for several actions:
   ```
   buffdeck agent do --batch --file plan.json
   # [{"ok":true,"id":"act-...","did":"open misc2"}, {"ok":false,"id":"act-...","error":"card not found: 999"}]
   ```
   Batch runs in order, stops at the first `needs_confirm` or `destructive` error, and still returns the results so far. Each step carries its own `--key`.
7. **Proof.** `ok` only after the app reads the state back and sees the effect, as `tick_buffy` does today with `verify_state`. `proof` names the fact that changed and the new `seq`.
8. **Leases (locks).** Before Buffy drives a chat or a card, it takes a short lease:
   ```
   buffdeck agent lease take --what chat:buffy --ttl 120
   buffdeck agent lease release --id l-42
   ```
   A lease is a small JSON file in the loop folder with an owner and an expiry. If Nick is typing or another Buffy account holds the lease, `take` fails with `held by buffy-1 until 01:12`. No lease, no chat drive. Leases expire on their own so a crash cannot lock the PC.

---

## 5. Event stream and wake

An append-only file `C:/Users/B1NDL/Work/loop/agent/events.jsonl`. One JSON object per line:

```
{"seq":431,"time":"2026-12-23 01:10:02","kind":"ask","id":"a-12","text":"move job 2 to done"}
{"seq":432,"time":"2026-12-23 01:10:05","kind":"state","what":"project","id":"p-misc2"}
{"seq":433,"time":"2026-12-23 01:10:09","kind":"card","id":"003","what":"moved","to":"done"}
{"seq":434,"time":"2026-12-23 01:10:12","kind":"chat","id":"ch-buffy","what":"turn_done"}
{"seq":435,"time":"2026-12-23 01:10:20","kind":"voice","what":"spoken","text":"..."}
```

- Kinds: `ask` (Nick wants something), `queue` (a job changed), `card`, `chat` (started / turn_done / failed), `lead` (leader or heartbeat changed), `voice`, `action` (Buffy's own actions, from the ledger), `error`.
- Buffy keeps its cursor. `changes --since c-433` prints lines with `seq > 433`. No lost events, no double reads.
- Rotate the file at about 5 MB; keep the old one as `events.1.jsonl`. Keep the last 10,000 seq in memory or in a small `cursor.json`.
- `buffdeck agent wait --since c-433 --timeout 60` blocks until a new line appears or the timeout passes. Exit 0 with new lines, exit 3 on timeout. This replaces `sleep` polling.
- Voice: the speaker log (`speaker.log`) already feeds `chat_activity`. It becomes `voice` events. Buffy can see "reply read aloud" without opening the voice folder.

---

## 6. Action ledger (observability)

An append-only file `C:/Users/B1NDL/Work/loop/agent/ledger.jsonl`:

```
{"id":"act-1712-0007","key":"open-misc2","time":"...","who":"buffy-0","level":"write","action":"open","args":{"project":"misc2"},"ok":true,"proof":{"seq":432},"ms":14}
```

- Every action from agentview (ok, fail, dry-run, confirm, lease) writes one line.
- `buffdeck agent log --last 20` shows the recent lines as text.
- Nick can read it to see everything Buffy did. The ledger is the proof for "what changed while I was away".
- Never put secrets in args or proof. Use the same secret redaction the repo already uses for queue text.

---

## 7. What must NOT change

- **humanview** stays the default old screens with the ONE button. No panel removed, no key changed.
- No mouse, no clicks, no clipboard paste, no UI Automation in agentview. Chat control should use the Buffy loop files and the app tick, not desk clicks. Voice send stays the human path for now; the fix to that is a later card.
- Freebuff chats are human-started. agentview can `open` a chat, `select` a card, and send a note to the loop files; it must not auto-send to Freebuff unless Nick's existing double-ack gate is on. The `gate` block in the snapshot tells Buffy which is true.
- The offline fallback keeps working: when BuffDeck is closed, `view` and `changes` still work from disk, and `do --dry-run` shows what would happen. Write and destructive verbs fail with `<verb> needs BuffDeck running`, as today.
- The existing `buffdeck ctl` commands and the loop folder files keep working. `agent` is a new, cleaner layer beside them, not a replacement.

---

## 8. Mapping to buffdeck code

| Piece | Where |
| --- | --- |
| Snapshot, verbs, leases, ledger, cursor, event log | new `src/buffy_agent.rs` (pure functions + tests, like `buffy_ctl.rs`) |
| Write `agent/view.json` + append events in the app tick | `src/app/tick/buffy.rs` (`tick_buffy`, every 1 s and on change; reuse `buffy_facts`, `buffy_view`, `info_json`) |
| Apply verbs to the real app | `src/app/tick/buffy.rs` (`apply_buffy_command` extended; same verify-then-ok pattern) |
| CLI | `src/main.rs` dispatch for `buffdeck agent view|changes|wait|do|lease|log` and the `buffdeck-msg agent` alias |
| HTTP | `src/control/http/routes_local.rs`: `GET /ctl/agent/view?since=`, `POST /ctl/agent/do` (same token auth as `/ctl/buffy-info`) |
| State sources | `board_from_folder`, `read_tickets` (`src/folder.rs`, `src/board.rs`), `chat_activity::scan`, `src/queue`/QUEUE.md parser (new small one), `peers`/leader file, voice state files |
| Files | loop folder `agent/` (`view.json`, `events.jsonl`, `ledger.jsonl`, `leases/`) |

Keep `state.md` and `info.json` as they are. Add the new files beside them.

---

## 9. Smallest first step, then the ordered plan

**First step Nick can try (one evening):**

1. Build `agent/view.json` from what the app already has: in `tick_buffy`, call `info_json` and add `seq`, `time`, `cursor`, and short ids. Write `agent/view.json` next to `info.json`.
2. Add `buffdeck agent view [--text]` that prints it.
3. Done check: with the app open, `buffdeck agent view` returns the full snapshot in one call, and `seq` goes up after Nick clicks a card or Buffy sends `open misc2` through the old `ctl` line.

Then in order:

| Step | What | Done check |
| --- | --- | --- |
| 1 | `agent/view.json` + `buffdeck agent view` | View returns the whole snapshot in under 1 ms when the app is open; `seq` goes up on a change |
| 2 | `agent/events.jsonl` + `buffdeck agent changes --since <cursor>` + `wait` | After open -> select, changes returns only the new lines; wait exits 0 on a new line, 3 on timeout |
| 3 | `buffdeck agent do <verb> [--dry-run]` for the existing 15 commands, with JSON results and `proof` | `do open --project misc2` returns ok and the real app opens misc2; a bad name returns `ok:false` with a reason |
| 4 | `--key` idempotency + `agent/ledger.jsonl` + `buffdeck agent log` | The same key twice runs once; the ledger shows one line; a dry-run is marked `dry_run:true` |
| 5 | Leases (`lease take|release`) and the `leases` block in view | A second take fails while held; after expiry the take works |
| 6 | Queue and asks in the snapshot (parse `C:\projects\buffy\QUEUE.md` and `STATUS.md`, leader heartbeat) | `view` shows the jobs, which is open, and the leader age; one change in QUEUE.md makes a `queue` event |
| 7 | Chats in the snapshot from files (Buffy thread running state from the loop/voice files, not clicks) and `chat-send` behind confirm + the Freebuff double-ack gate | `view.chats` shows running true/false without a screenshot; `chat-send` without ack returns `needs_confirm` |
| 8 | `--batch`, confirm tokens for destructive verbs, and the `gate` block | A batch of three stops at a destructive step and returns the first two results; confirm runs once, token expires after 60 s |
| 9 | HTTP `GET /ctl/agent/view` + `POST /ctl/agent/do`, and the `buffdeck-msg agent` alias | Same results as CLI with the control token; no token returns 401/403 |
| 10 | Docs: `docs/AGENTVIEW.md`, an AGENTS.md block, and a short `agentview` guide Buffy reads first | Buffy reads one page and can drive open -> select -> note -> ask -> done with no sleeps and no clicks |

---

## 10. Open questions for Nick

1. One PC or many first? The queue and leader files are shared across PCs (`C:\projects\buffy`). Start with the ASUS lead, then add `pc` fields for workers.
2. May `chat-send` be in agentview at all, or stay human-only until the double-ack gate and the Freebuff rules are clearly worded?
3. Where should agentview files live long term: the loop folder (`C:\Users\B1NDL\Work\loop\agent\`), `C:\projects\buffy\`, or both (loop writes, buffy folder mirrors the events)?
4. Should `queue-take` edit `QUEUE.md` directly, or only mark a job in the loop folder and let a small script rewrite `QUEUE.md`?
5. How long may a chat lease last by default: 120 s for a type/send, or longer for a whole job?

---

## What I could not verify

- The live timing of `view` (under 1 ms) is a target, not measured; nothing is built yet.
- The exact shape of `QUEUE.md`, `STATUS.md` parsers is not written; the files are markdown tables and lists, so parsing needs a small, strict reader.
- Whether the Freebuff CLI can report a running chat without UI Automation was not checked; step 7 assumes the loop and voice files are enough for a first version.
