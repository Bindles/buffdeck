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

## Hooks for the next steps (not built yet)

- `buffy_agent::events_path` = `agent/events.jsonl`: append-only events for
  `changes --since <cursor>` and `wait --since <cursor> --timeout N`.
- `buffy_agent::parse_cursor` reads `c-<n>`.
- `buffy_agent::ledger_path` = `agent/ledger.jsonl` and `leases_dir` =
  `agent/leases/` are already read into the `leases` block when files exist.
- `gate` carries `can_write` (app running), `freebuff_ack`,
  `freebuff_auto_ack` and `plan_mode` for `do <verb>` permission checks.
- Unknown or planned verbs (`changes`, `wait`, `do`, `lease`, `log`,
  `report-bug`, `stats`) exit 2 with a clear message today.

## Next step (DESIGN step 2)

Write `agent/events.jsonl` from the app tick when `seq` rises (kinds:
`state`, `card`, `queue`, `chat`, `ask`, `voice`, `action`, `error`) and add
`buffdeck agent changes --since c-N` and `buffdeck agent wait --since c-N
--timeout 60` (exit 0 on new lines, 3 on timeout). Then step 3: `buffdeck
agent do <verb>` for the existing 15 ctl commands with `ok`/`error` and
`proof`.

## Hard rules kept

- No HTML, screenshots, mouse, clipboard, UI Automation or window focus in
  agentview.
- humanview is untouched.
- Freebuff stays human-started; agentview is read-only in this slice.
- Local files only; zero network, zero paid calls.
