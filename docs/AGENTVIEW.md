# agentview: the agent door for BuffDeck (slice 1: view)

Date: 2026-12-23. Design: `research/agent-interface/DESIGN.md`.

BuffDeck has one state and two doors:

- **humanview**: the old screens and the ONE layout. Unchanged.
- **agentview**: one compact JSON snapshot for Buffy. Local only, read-only
  in this slice, no HTML, no screenshots, no mouse, no UI Automation, no
  network, no paid calls.

## Command

```sh
buffdeck agent view                          # whole snapshot, one compact JSON line
buffdeck agent view --text                   # same facts, short plain text
buffdeck agent view --brief                  # cut long lists and verbose fields
buffdeck agent view --section board          # one top-level block as JSON
buffdeck agent view --section gate
buffdeck agent changes --since c-431      # event lines newer than the cursor, exit 0
buffdeck agent wait --since c-431 --timeout 60   # block until a newer event; exit 0 new, 3 timeout
buffdeck agent help
```

`buffdeck-msg agent view ...` is an alias. The command works with BuffDeck
closed (the snapshot is then built from disk in one pass and
`app.state` is `closed`). Run it from the repo as
`cargo run --quiet -- agent view` or `target/debug/buffdeck.exe agent view`.

## Where it lives

- `C:\Users\B1NDL\Work\loop\agent\view.json` (loop folder,
  `BUFFDECK_LOOP_DIR` overrides it). The running app writes it from
  `tick_buffy` each write tick (at most every 1 s and on change), from the
  same `info` value that feeds `info.json`.
- `C:\Users\B1NDL\Work\loop\agent\seq.json`: writer state for `seq`
  (`{"seq": N, "hash": "..."}`). Same data keeps the same `seq`; new data
  raises it by one. A missing or corrupt file starts at 1.
- `C:\Users\B1NDL\Work\loop\agent\events.jsonl`: append-only event log, one
  compact JSON object per line. The app appends events when `seq` rises
  (a diff of the old and new snapshot), and rotates the file to
  `events.1.jsonl` at 5 MB.
- `state.md`, `info.json`, `commands.md`, `results.md` and `buffdeck ctl`
  keep working unchanged.

`buffdeck agent view` reads `agent/view.json` in one local file read when the
app is running (the pid inside must be alive). When the app is closed it
builds the same shape from disk and keeps the last known `seq`.

## Snapshot shape

```json
{
  "seq": 431,
  "cursor": "c-431",
  "time": "2026-12-23 01:10:02",
  "state_age_s": 0,
  "app": {"state": "running", "pid": 29564, "layout": "old", "screen": "board"},
  "project": {"id": "p-misc2", "name": "misc2", "path": "..."},
  "projects": [{"id": "p-misc2", "name": "misc2", "path": "...", "cards": 3, "pinned": true, "archived": false, "current": true}],
  "running": false,
  "board": {
    "columns": [{"stage": "grilling", "cards": ["001"]}],
    "cards": [{"id": "001", "title": "Answer questions", "stage": "grilling", "needs_you": true, "engine": null, "depends_on": [], "next": true}],
    "next": {"label": "ANSWER QUESTIONS", "card": "001"}
  },
  "queue": [{"id": "q-2", "n": 2, "title": "contrib folder, map INDEX", "state": "open", "ready": true}],
  "chats": [{"id": "ch-buffy", "title": "Buffy", "project": null, "running": false, "last_reply_at": "19:27:31"}],
  "pcs": [],
  "team": {"lead": "auto", "assistant": "auto", "engines": [{"id": "freebuff-cli", "label": "Freebuff CLI", "state": "ready", "action": "launch", "detail": "ok"}]},
  "voice": {"mute": false, "speaking": false, "send_target": "buffy"},
  "asks": [{"id": "a-1", "from": "nick", "time": "...", "text": "..."}],
  "answers": ["c-1 | ... => ..."],
  "leases": [{"id": "l-ch-buffy", "owner": "buffy-0", "what": "chat:ch-buffy", "expires": "..."}],
  "gate": {"plan_mode": false, "freebuff_ack": true, "freebuff_auto_ack": false, "can_write": true},
  "last_results": [{"id": "c-8", "time": "...", "ok": true, "status": "ok"}],
  "errors": [{"id": "c-9", "time": "...", "error": "project not found: nope"}],
  "park": ["..."]
}
```

Rules:

- Lists are always lists; optional fields are `null`, never absent.
- Short stable ids: cards keep their folder id (`001`), projects `p-<name>`,
  chats `ch-<slug>`, queue rows `q-<n>`, asks `a-<n>`, leases from the lease
  file.
- `cursor` is `c-<seq>`, the cursor to pass to `changes --since` later.
- `state_age_s` is the age of the app-written `view.json` file.
- `errors` holds result failures (`fail: <reason>` from `results.md`) plus
  strict-reader problems (bad queue row, bad lease file).
- Queue source: `<work>/buffy/QUEUE.md` table (`| # | Job | State |`, plus
  `Next job: #N`; that open job is `ready`), else `<loop>/queue.md`
  checkboxes (`- [ ]` / `- [x]`).
- Chats come from the read-only chat activity feed (newest first), not from
  clicks. `running` is `false` in this slice.
- `pcs` is empty in this slice; `voice.speaking` is `false` until voice
  events exist.

## Events (DESIGN step 2, built)

When `seq` rises, the app tick appends one event line per change to
`agent/events.jsonl`. Each line is compact JSON:

```json
{"seq":432,"time":"2026-12-23 01:10:05","kind":"state","what":"screen","id":"p-misc2","layout":"old","screen":"board"}
{"seq":433,"time":"2026-12-23 01:10:09","kind":"card","what":"moved","id":"003","from":"grilling","to":"done"}
{"seq":434,"time":"2026-12-23 01:10:12","kind":"chat","what":"reply","id":"ch-buffy","at":"01:10:12"}
{"seq":435,"time":"2026-12-23 01:10:20","kind":"ask","what":"asked","id":"a-12","from":"nick","text":"move job 2 to done"}
```

Every event has `seq`, `time`, `kind`, `what` and `id` (a short stable id,
or `null`), plus the small facts that changed (`from`/`to`, `stage`,
`state`, `ok`, ...). Kinds and `what` values:

| kind | what | ids and facts |
| --- | --- | --- |
| `state` | `init` | first write: project id |
| `state` | `screen` | project id, `layout`, `screen` |
| `state` | `project` | project id |
| `state` | `running` | project id, `on` |
| `state` | `gate` | `can_write`, `plan_mode` |
| `state` | `lease` / `lease_end` | lease id |
| `card` | `added` / `moved` / `needs_you` / `next` / `removed` | card id; `stage`/`title`, `from`/`to`, `needs_you`, `next` |
| `queue` | `added` / `changed` / `ready` / `removed` | queue id (`q-N`); `state`/`title`, `from`/`to`, `ready` |
| `chat` | `opened` / `reply` / `running` / `closed` | chat id (`ch-...`); `title`, `at`, `running` |
| `ask` | `asked` | ask id (`a-N`), `from`, `text` |
| `lead` | `lead` / `engine` | lead or engine id, `state` |
| `voice` | `voice` | `mute`, `send_target` |
| `action` | `result` | ctl result id, `ok`, `status` |
| `error` | `error` | result id or `null`, `error` |

`changes --since c-N` prints every event with `seq > N` (one compact JSON
line each, exit 0; empty output means nothing new). `wait --since c-N
--timeout SECS` blocks (polls every 50 ms) until a newer event appears,
prints it and exits 0; on timeout it prints nothing and exits 3. Default
timeout is 60 s; max 3600 s. `--since` defaults to `c-0` for both. A corrupt
event line is skipped, never a crash.

## Hooks for the next steps (not built yet)

- `buffy_agent::ledger_path` = `agent/ledger.jsonl` and `leases_dir` =
  `agent/leases/` are already read into the `leases` block when files exist.
- `gate` carries `can_write` (app running), `freebuff_ack`,
  `freebuff_auto_ack` and `plan_mode` for `do <verb>` permission checks.
- Unknown or planned verbs (`do`, `lease`, `log`, `report-bug`, `stats`) exit
  2 with a clear message today.

## Next step (DESIGN step 3)

Add `buffdeck agent do <verb>` for the existing 15 ctl commands (`open`,
`home`/`board`/`team`/`settings`/`one`/`old`, `select`, `note`, `park`,
`ask`, `start`, `start-next`, `stop`, `refresh`) with one JSON result per
call (`ok`, `id`, `did`, `proof`, `cursor` or `error`, `hint`), applied by
the app tick through the same verify-then-ok path as `tick_buffy`. Then step
4: `--dry-run`, `--key` idempotency and `agent/ledger.jsonl` + `agent log`.

## Hard rules kept

- No HTML, screenshots, mouse, clipboard, UI Automation or window focus in
  agentview.
- humanview is untouched.
- Freebuff stays human-started; agentview is read-only in this slice.
- Local files only; zero network, zero paid calls.
