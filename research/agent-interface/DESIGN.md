# DESIGN: the agentview interface for BuffDeck (one state, two doors)

Date: 2026-12-23. Research and prototype notes only. No BuffDeck app code was changed.

Sources: `findings/video-merged.md` (three full watches of Max Bittker's "RuneScape Bench: MMOs for Agents"), `findings/repo-compare.md` (rs-sdk; rs-rdm was not found on this PC), `findings/buffy-current.md` (what Buffy has today and where it acts blind), `findings/design-notes.md` (working notes).

---

## 1. The idea, in plain words

The talk's lesson: the agents did not get better because they got smarter. They got better because Max built an interface made for them. He turned the game from pixels and clicks into plain structured state plus small named actions that return ok or an error. Then agents that clicked outside the house could play well.

Buffy has the same problem today. Buffy reads markdown files by hand and drives Freebuff chats with mouse clicks, window focus changes, clipboard paste and fixed sleeps (`findings/buffy-current.md` §3). BuffDeck already knows its own state and can already move its own screens. So we do not change the agent. We add a door made for the agent.

**Same BuffDeck state, two doors:**

- **humanview**: the current BuffDeck screens (old UI and ONE layout). Untouched. Great for Nick. No panel removed, no button moved, no new clutter.
- **agentview**: a new, small, local, plain interface for Buffy. Fast, safe, and efficient.

Both doors open onto the same state. When Buffy acts through agentview, the real app moves, so Nick sees it. When Nick clicks in humanview, the next agentview read shows it. There is one truth, not a copy.

**agentview rules:**

- No HTML. No screenshots. No mouse. No UI Automation. No clicking or pasting into windows.
- Local only. Plain JSON and plain text. No network, no paid model calls.
- Fast: one call returns the whole state. Later calls return only what changed since a cursor.
- Safe: dry-run first for anything that changes, confirm for destructive actions, permission levels, leases so Buffy and Nick never fight over a chat.
- Proof: an action says `ok` only after the app reads the state back and sees the effect. A raw "sent" is not "worked".

This mirrors rs-sdk directly: `sdk.getState()` one JSON state (like our `view`), `bot.chopTree()` awaited high-level action with a result (our `do`), `sdk.send*` raw action that only says "sent" (our `do --raw` if ever needed), `learnings/` and `CLAUDE.md` (our one short Buffy guide), `sdk.bugReport()` (our `buffdeck agent report-bug`).

---

## 2. What state to expose

One snapshot document. One writer (the BuffDeck app tick). Buffy only reads it.

```json
{
  "seq": 431,
  "cursor": "c-431",
  "time": "2026-12-23 01:10:02",
  "app": {"state": "running", "pid": 29564, "layout": "old", "screen": "board"},
  "project": {"id": "p-misc2", "name": "misc2", "path": "C:\\projects\\misc2"},
  "projects": [
    {"id": "p-misc2", "name": "misc2", "cards": 3, "pinned": true, "current": true}
  ],
  "board": {
    "columns": [{"stage": "grilling", "cards": ["001"]}],
    "cards": [
      {"id": "001", "title": "Answer questions", "stage": "grilling",
       "needs_you": true, "engine": null, "depends_on": [], "next": true}
    ],
    "next": {"label": "ANSWER QUESTIONS", "card": "001"}
  },
  "queue": [
    {"id": "q-2", "n": 2, "title": "contrib folder, map INDEX", "state": "open", "ready": false}
  ],
  "chats": [
    {"id": "ch-buffy", "title": "Buffy thread", "project": null, "running": false, "last_reply_at": "2026-12-22 19:27:31"}
  ],
  "pcs": [{"id": "asus", "role": "lead", "heartbeat_age_s": 42, "state": "ok"}],
  "team": {"lead": "buffy-0", "engines": [{"id": "freebuff-cli", "state": "ready"}]},
  "voice": {"mute": false, "speaking": false, "send_target": "buffy"},
  "asks": [{"id": "a-12", "from": "nick", "text": "move job 2 to done", "time": "..."}],
  "leases": [{"id": "l-ch-buffy", "owner": "buffy-0", "what": "chat:ch-buffy", "expires": "..."}],
  "gate": {"plan_mode": false, "freebuff_ack": true, "freebuff_auto_ack": false, "can_write": true}
}
```

Rules for the shape (from rs-sdk and the talk):

- **Short stable ids.** Cards keep their existing folder id (`001`). Projects get `p-<name>`. Chats, queue rows, asks, and leases get short ids that never change. Buffy should not need full paths or long titles to name a thing.
- **Freshness is visible.** `seq` goes up on every change. `cursor` is where this snapshot stopped. `state_age_s` tells how old the app-written file is; when the app is closed, `app.state` is `closed` and the snapshot is built from disk in one pass.
- **Stable shape.** Lists are always lists, never missing. Optional fields are `null`, not absent. Buffy can parse the same shape every time.
- **Size options** (from rs-sdk `world: brief|full|none`): `view` (full), `view --brief`, `view --section board|queue|chats|pcs`, `view --text` (short plain text for voice or a small model).
- **Where it lives:** `C:\Users\B1NDL\Work\loop\agent\view.json` beside the existing `info.json`. `state.md` stays for humans and voice. Nothing in humanview changes.

---

## 3. Reads: fast, and changes only

```sh
buffdeck agent view                          # whole snapshot, one JSON read of one local file
buffdeck agent view --text                   # same data, short plain text
buffdeck agent changes --since c-431         # only events after seq 431 (empty = nothing new)
buffdeck agent wait --since c-431 --timeout 60   # block until something changes; exit 0 new, 3 timeout
```

- `view` is one local file read. Target: under 1 ms when the app is open (the app keeps it fresh every 1 s and on change). When the app is closed, build it from disk in one pass.
- `changes` reads the append-only event log (`agent/events.jsonl`) with a cursor. No lost lines, no double reads. Buffy keeps its cursor in its own place.
- `wait` replaces `sleep` polling. Buffy is told when something changes.
- No HTML, no markdown parsing in Buffy, no screen reading.

---

## 4. Actions: one action per call, ok or error in the same result

```sh
buffdeck agent do open --project misc2
# {"ok":true,"id":"act-1712-0007","did":"open misc2","proof":{"seq":432,"project":"misc2"},"cursor":"c-432"}

buffdeck agent do open --project nope
# {"ok":false,"id":"act-1712-0008","error":"project not found: nope","hint":"call: buffdeck agent view"}
```

### 4.1 Small verbs

Short verbs, each mapped to an effect the app already has in `src/app/tick/buffy.rs` or `src/buffy_ctl.rs`:

| Verb | Level | What it does |
| --- | --- | --- |
| `view`, `changes`, `wait`, `log` | read | read state and events |
| `open --project P` | write | open a project |
| `home`, `board`, `team`, `settings`, `one`, `old` | write | show a screen or layout |
| `select --card ID` | write | open a ticket's detail |
| `note --project P --text T` | write | write `context.md` in the project |
| `park --text T` | write | park an idea |
| `ask --text T` | write | ask Buffy/Nick a question (saved in asks/answers) |
| `start --idea T` | write | make a new project folder from an idea |
| `start-next` | write | start the next action on the board |
| `stop` | write | stop the current run (needs confirm if a turn is live) |
| `queue-take --id q-2`, `queue-done --id q-2` | write | mark a job in QUEUE.md through one strict updater |
| `card-move --card 003 --to done` | write | move a card (dry-run first) |
| `card-add --project P --title T` | write | add a card |
| `report-bug --text T` | write | file a tool-gap report (rs-sdk `bugReport` idea) |
| `voice-say --text T` | write | say one short line (uses the existing speaker, no clicks) |
| `card-delete`, `project-archive`, `chat-send`, `chat-stop` | destructive | needs confirm token; `chat-send` also needs the Freebuff auto-ack gate |

### 4.2 Every action obeys these rules

1. **Dry-run first for anything that changes files or moves a card.** `--dry-run` returns `{"ok":true,"dry_run":true,"would":"move card 003 grilling -> done","needs_confirm":false}` and changes nothing. `buffdeck agent do` without `--commit` can even default to dry-run for destructive verbs.
2. **Confirm for destructive actions.** A destructive verb without `--confirm` returns `{"ok":false,"needs_confirm":true,"confirm_token":"k-93ab","expires_s":60}`. The call repeats with `--confirm k-93ab`. Tokens are single use and expire in 60 s.
3. **Idempotency keys.** Every action takes `--key <text>`. If Buffy retries after a crash or timeout with the same key, the app returns the first stored result and does not run the action twice. Default key may be a hash of verb + args + time bucket, but Buffy should pass its own.
4. **Permission levels.** `read` always allowed. `write` allowed when the app is running and `gate.can_write` is true. `destructive` needs confirm, a standing yes from Nick for that kind of action, and never runs from the offline fallback. Read and dry-run work offline; write and destructive fail with `<verb> needs BuffDeck running`, as today.
5. **Proof, not timers.** `ok` only after the app reads state back and sees the effect, the same way `tick_buffy` checks `state.md` today. `proof` names the fact that changed and the new `seq`. A win that is only "sent" is never reported as `ok`.
6. **Batch.** `buffdeck agent do --batch --file plan.json` runs steps in order. Each step has its own `--key`. The batch stops at the first `needs_confirm` or error and still returns the results so far. Example plan:

```json
[
  {"verb": "open", "args": {"project": "misc2"}, "key": "b-1"},
  {"verb": "select", "args": {"card": "001"}, "key": "b-2"},
  {"verb": "note", "args": {"project": "misc2", "text": "started job 2"}, "key": "b-3"}
]
```
7. **Leases (soft locks between Buffy and Nick).** `buffdeck agent lease take --what chat:buffy --ttl 120` returns a lease id or `held by buffy-1 until 01:12`. `lease release --id l-42`. Leases are small files with an owner and an expiry; they expire on their own so a crash never locks the PC. If Nick is typing in that chat (voice/UI activity in the last few seconds), `take` refuses. No lease, no chat drive. This replaces `wake.py`'s "skip if any key was pressed anywhere" rule that starves jobs.
8. **Raw and porcelain layers.** `do` is porcelain: it waits for the effect. A later `do --raw` can dispatch a screen move and return immediately with `{"ok":true,"raw":true,"sent":true}` and no proof, for loops that do their own waiting. Keep both, like rs-sdk `sdk.send*` and `bot.*`.

---

## 5. Events and wake (no blind polling)

Append-only file `agent/events.jsonl`, one JSON object per line:

```json
{"seq":431,"time":"2026-12-23 01:10:02","kind":"ask","id":"a-12","text":"move job 2 to done"}
{"seq":432,"time":"2026-12-23 01:10:05","kind":"state","what":"project","id":"p-misc2"}
{"seq":433,"time":"2026-12-23 01:10:09","kind":"card","id":"003","what":"moved","to":"done"}
{"seq":434,"time":"2026-12-23 01:10:12","kind":"chat","id":"ch-buffy","what":"turn_done"}
{"seq":435,"time":"2026-12-23 01:10:20","kind":"voice","what":"spoken","text":"..."}
```

Kinds: `ask` (Nick wants something), `queue` (job changed), `card`, `chat` (started / turn_done / failed), `lead` (leader or heartbeat changed), `voice` (from `speaker.log` / `chat_activity`, read-only), `action` (Buffy's own action, from the ledger), `error`. Rotate at about 5 MB to `events.1.jsonl`. Keep the last 10,000 seq for cursor checks.

Buffy flow: `wait --since <cursor> --timeout 60`, then act, then use `cursor` from the action result. No `sleep`, no repeated full reads. Voice fits here too: `speaker.py` and `chat_activity` become `voice` events, so Buffy knows what Nick heard without opening the voice folder.

---

## 6. Action ledger (observability)

Append-only file `agent/ledger.jsonl`:

```json
{"id":"act-1712-0007","key":"open-misc2","time":"2026-12-23 01:10:05","who":"buffy-0","level":"write","verb":"open","args":{"project":"misc2"},"ok":true,"proof":{"seq":432},"ms":14}
```

- Every action from agentview writes one line: ok, fail, dry-run, confirm, lease take/release.
- `buffdeck agent log --last 20` prints recent lines as short text.
- No secrets in args or proof. Reuse the repo's existing secret redaction.
- This is the proof for "what changed while Nick was away", and the base for measuring outcomes (jobs done, time per job, failed actions) instead of counting clicks.

---

## 7. Hard rules (what agentview must never do)

1. No HTML, no screenshots, no mouse, no clipboard, no UI Automation, no window focus changes in agentview.
2. humanview stays the default old screens with the ONE button. No panel removed, no key changed, no layout shift.
3. Freebuff stays human-started. `chat-send` is destructive and stays behind the existing double-ack gate; by default agentview only opens, selects, and writes notes/asks. It never types credentials or bypasses the ack gates.
4. The `buffdeck ctl` commands, the loop folder files (`state.md`, `info.json`, `commands.md`, `results.md`), and `wake.py` keep working. `agent` is a new, cleaner layer beside them, not a replacement.
5. Local files only: zero network, zero paid calls. Read-only on Nick's project folders except the note/queue/card writes that are already allowed rules.
6. Destructive or outward-facing things (public posts, deletes, archive of pinned repos, money, pushing code) still go to Nick, always. "Sometimes say no" to a request that wants one button to do Nick's whole job.

---

## 8. Mapping to BuffDeck code (for the later build)

| Piece | Where |
| --- | --- |
| Snapshot builder, verbs table, leases, ledger, cursor, event log (pure functions + tests) | new `src/buffy_agent.rs`, beside `src/buffy_ctl.rs` |
| Write `agent/view.json`, append events, apply verbs, verify effects | `src/app/tick/buffy.rs` (`tick_buffy`; reuse `info_json`, `apply_buffy_command`, the verify-then-ok pattern) |
| CLI | `src/main.rs`: `buffdeck agent view|changes|wait|do|lease|log|report-bug`; `buffdeck-msg agent` alias |
| HTTP | `src/control/http/routes_local.rs`: `GET /ctl/agent/view?since=`, `POST /ctl/agent/do`, same token auth as `/ctl/buffy-info` |
| State sources | existing board/ticket readers (`src/folder.rs`, `src/board.rs`), `chat_activity::scan`, `src/freecode.rs` read-only, a small strict QUEUE.md/STATUS.md/LEADER.md reader, voice state files (`target.json`, `read.json`, `speaker.log`) |
| Files | loop folder `agent/` (`view.json`, `events.jsonl`, `ledger.jsonl`, `leases/`) |
| Docs | `docs/AGENTVIEW.md`, an AGENTS.md block, and one short Buffy guide `C:\projects\buffy\AGENTVIEW.md` |

No change to existing screens or to `state.md` / `info.json`. New files live beside them.

---

## 9. Ordered build plan (agent part in BuffDeck)

### The smallest first step Nick can try (one evening)

1. In `tick_buffy`, take the existing `info_json` output and add `seq`, `cursor`, `time`, short ids, and the `queue`/`pcs`/`voice`/`gate` blocks. Write it to `agent/view.json` beside `info.json`.
2. Add `buffdeck agent view [--text]` that prints that file. When the app is closed, build the same JSON from disk.
3. Done check: with the app open, `buffdeck agent view` returns the full snapshot in one call, and `seq` goes up after Nick clicks a card or after `buffdeck ctl "open misc2"`. Buffy can read the whole state without touching markdown or the screen.

### Then, in order

| Step | What | Done check |
| --- | --- | --- |
| 1 | `agent/view.json` + `buffdeck agent view [--text] [--brief] [--section]` | Whole snapshot in one call; `seq` rises on any change; older "state is fresh" check via `state_age_s` |
| 2 | `agent/events.jsonl` + `agent changes --since <cursor>` + `agent wait` | After open -> select, `changes` returns only new lines; `wait` exits 0 on a new line, 3 on timeout |
| 3 | `agent do <verb>` for the existing 15 commands, JSON ok/error results with `proof` | `do open --project misc2` returns ok and the real app opens misc2; a bad name returns `ok:false` with a reason |
| 4 | `--dry-run` on all write verbs; `--key` idempotency; `agent/ledger.jsonl` + `agent log` | Same key twice runs once; dry-run changes nothing and writes `dry_run:true`; ledger shows one line; retry returns the stored result |
| 5 | Permission levels (`read`/`write`/`destructive`) + confirm tokens for destructive verbs | Destructive verb without token returns `needs_confirm`; token works once and expires in 60 s |
| 6 | Leases (`lease take/release`, `leases` in view) | Second take fails while held; take works after expiry; take refuses while Nick typed in the last few seconds |
| 7 | Queue, leader, PCs, voice in the snapshot (strict readers for `QUEUE.md`, `STATUS.md`, `LEADER.md`, `target.json`, `read.json`, `speaker.log`) | `view` shows open jobs, leader age, voice state; one QUEUE.md change makes a `queue` event; a bad file is reported in `errors`, never crashes |
| 8 | Chats in the snapshot from files (no UI Automation) + `chat-send` behind confirm AND the Freebuff auto-ack gate | `view.chats` shows running true/false without a screenshot; `chat-send` without both gates returns `needs_confirm`/refused |
| 9 | `--batch`, `report-bug`, `do --raw` | Batch of three stops at a destructive step and returns the first two results; bug report lands in `agent/bugs.jsonl`; raw call returns at once with no proof |
| 10 | HTTP `GET /ctl/agent/view` + `POST /ctl/agent/do`, `buffdeck-msg agent` alias | Same results as CLI with the control token; no token returns 401/403 |
| 11 | Docs + Buffy guide + outcome check: `agent stats` (jobs done, actions ok/fail, time per job) from the ledger | Buffy reads one page and drives open -> select -> note -> ask -> queue-done with no sleeps and no clicks; stats show the real numbers before/after |
| 12 | Then (later): a click-free chat path using Freebuff CLI / freecode data, and replacing `wake.py`'s desktop send with `agent lease take` + `chat-send` once the gates are agreed | A job wakes Buffy and gets marked sent without bringing a window to the front |

Why this order: steps 1-2 give Buffy eyes that are fast and fresh. Steps 3-6 give it hands that are safe and provable. Steps 7-9 add the rest of Nick's workflow (queue, leader, chats, batch). Step 10-11 open it to scripts and measure it. Step 12 removes the remaining click path from the routine loop.

---

## 10. Open questions for Nick

1. One PC or many first? Start with the ASUS lead, then add a `pc` field and merge worker reports from a2a.
2. May `chat-send` be in agentview at all, or stay human-only until the Freebuff double-ack wording is clear?
3. Where should agentview files live long term: the loop folder (`C:\Users\B1NDL\Work\loop\agent\`), `C:\projects\buffy\`, or both (loop writes, buffy folder mirrors events)?
4. Should `queue-take`/`queue-done` edit `QUEUE.md` directly through one strict updater, or mark jobs in the loop folder and let a small script rewrite `QUEUE.md`?
5. Default lease length: 120 s for a type/send, or longer for a whole job?
6. About the talk: the "10000x+" number is not in this video (see `findings/video-merged.md`). Do you want the real numbers used in our docs (about 5x less code; 13x/17x score gains; 40-100x cheaper runs on the benchmark)?

---

## What was not verified

- Nothing is built, so all speed claims are targets: `view` under 1 ms when the app is open, no click latency. Measure after step 1.
- The exact shape of the strict `QUEUE.md` / `STATUS.md` / `LEADER.md` readers is not written. The files are hand-edited markdown tables and lists; the reader must be small and strict and report parse errors in the snapshot.
- Whether Freebuff CLI or freecode can report running chat state without UI Automation was not checked. Step 8/12 assumes loop and voice files are enough for a first version.
- rs-rdm was not found on this PC (searched `C:\projects`, `C:\projects\contrib`, `C:\Project`, `C:\Users\B1NDL` incl. hidden `.config` and all `freebuff-desktop/local-projects`, the a2a mailbox, and GitHub `Bindles` repos). So there is no rs-rdm vs rs-sdk compare and no reports were copied into an rs-rdm folder.
