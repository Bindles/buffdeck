# agentview: the agent door for BuffDeck (DESIGN steps 1–12, built)

Date: 2026-12-23. Design: `research/agent-interface/DESIGN.md`.

BuffDeck has one state and two doors:

- **humanview**: the old screens and the ONE layout. Unchanged.
- **agentview**: one compact JSON snapshot and small actions for Buffy.
  Local only, no HTML, no screenshots, no mouse, no UI Automation, no
  network, no paid calls.

Short guide for an outside agent (1-2 pages):
[docs/BUFFY-GUIDE.md](BUFFY-GUIDE.md).

## Command

```sh
buffdeck agent view                          # whole snapshot, one compact JSON line
buffdeck agent view --text                   # same facts, short plain text
buffdeck agent view --brief                  # cut long lists and verbose fields
buffdeck agent view --section board          # one top-level block as JSON
buffdeck agent view --section gate
buffdeck agent view --batch --file plan.json  # read-only batch: one JSON result line per call, in order
buffdeck agent changes --since c-431      # event lines newer than the cursor, exit 0
buffdeck agent wait --since c-431 --timeout 60   # block until a newer event; exit 0 new, 3 timeout
buffdeck agent do open --project misc2      # one action, one JSON result (ok/error)
buffdeck agent do select --card 001
buffdeck agent do open --project misc2 --dry-run    # would + dry_run:true, changes nothing
buffdeck agent do open --project misc2 --key open-misc2  # retry returns the first result
buffdeck agent do stop                       # destructive while a run is live: needs_confirm
buffdeck agent do stop --confirm k-93ab      # single-use token, 60 s, online only
buffdeck agent do chat-send --chat ch-buffy --text "ping"   # destructive: token + both Freebuff acks + idle chat
buffdeck agent do chat-send --chat ch-buffy --text "ping" --confirm k-93ab
buffdeck agent do report-bug --title T --body B [--where W]   # append agent/bugs.jsonl, no token
buffdeck agent do --raw open --project misc2  # send and return at once (raw:true, sent:true, no proof)
buffdeck agent log --last 20               # recent action ledger lines as short text
buffdeck agent stats [--days N]            # compact JSON counts from the ledger
buffdeck agent lease take --what chat:buffy --ttl 120   # soft lock, refused while held
buffdeck agent lease release --id l-42     # release a lease you own
buffdeck agent help
```

`buffdeck-msg agent <args>` is an alias: it passes the same arguments to
`buffdeck agent <args>` and exits with the same code. The command works with
BuffDeck closed (the snapshot is then built from disk in one pass and
`app.state` is `closed`). Run it from the repo as
`cargo run --quiet -- agent view` or `target/debug/buffdeck.exe agent view`.

HTTP on the loopback control port (`127.0.0.1` only, header
`x-buffdeck-token` from `ctl.env`, same token as `/ctl/buffy-info`):

```sh
curl -s -H "x-buffdeck-token: $TOKEN" "http://127.0.0.1:$PORT/ctl/agent/view"
curl -s -H "x-buffdeck-token: $TOKEN" "http://127.0.0.1:$PORT/ctl/agent/view?section=gate"
curl -s -H "x-buffdeck-token: $TOKEN" -H "Content-Type: application/json" \
  -d '{"verb":"open","project":"misc2"}' "http://127.0.0.1:$PORT/ctl/agent/do"
curl -s -H "x-buffdeck-token: $TOKEN" -H "Content-Type: application/json" \
  -d '{"verb":"stop","confirm":"k-93ab"}' "http://127.0.0.1:$PORT/ctl/agent/do"
```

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
  "queue_ready": {"chat": "Buffy thread", "text": "wake.py test: reply with pong."},
  "chats": [{"id": "ch-buffy", "title": "Buffy", "project": null, "running": true, "state": "running", "last_reply_at": "19:27:31"}],
  "pcs": [{"id": "asus", "name": "asus", "role": "Lead (12 h shifts)", "note": "Shared folder ready.", "heartbeat": "2026-12-22T20:29:13-05:00", "heartbeat_age_s": 42, "online": true, "current_job": "#2."}],
  "leader": {"name": "asus", "since": "2026-12-22T18:39:21-05:00", "heartbeat": "2026-12-22T20:29:13-05:00", "age_s": 42, "cold": false, "order": ["asus", "legion", "aurora13"]},
  "team": {"lead": "auto", "assistant": "auto", "engines": [{"id": "freebuff-cli", "label": "Freebuff CLI", "state": "ready", "action": "launch", "detail": "ok"}]},
  "voice": {"mute": false, "speaking": false, "send_target": "buffy", "mode": "buffy", "chat": "", "length": "full", "last": "read: spoken via kokoro:alex", "last_at": "2026-12-22 21:29:29"},
  "asks": [{"id": "a-1", "from": "nick", "time": "...", "text": "..."}],
  "answers": ["c-1 | ... => ..."],
  "leases": [{"id": "l-1", "owner": "buffy-0", "what": "chat:buffy", "expires": "01:12", "expires_at": 1766...}],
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
- Chats come from files, never from clicks: the chat activity feed
  (`speaker.log`) gives the recent chat rows (`ch-<slug>`, title, project,
  `last_reply_at`), and the Freebuff Desktop/CLI files (`freebuff_queue::scan`:
  thread `turn_state`/queue items, CLI `run-state.json`) match each title to a
  chat `state` (`running`, `waiting`, `done`, `idle`, or `null` when no
  Freebuff chat has that title). `running` is true only when `state` is
  `running`.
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
| `queue` | `added` / `changed` / `retitled` / `ready` / `removed` | queue id (`q-N`); `state`/`title`, `from`/`to`, `ready`; `ready` with `id:null` is the `- [ready]` block (`text`) |
| `chat` | `opened` / `reply` / `running` / `state` / `closed` | chat id (`ch-...`); `title`, `at`; `running`: `running`, `state`; `state`: `state` |
| `ask` | `asked` | ask id (`a-N`), `from`, `text` |
| `lead` | `lead` / `leader` / `pcs` / `engine` | model lead or engine id, `state`; `leader`: name, `heartbeat`, `cold`; `pcs`: `id:null` |
| `voice` | `voice` | `mute`, `send_target` |
| `action` | `result` | ctl result id, `ok`, `status` |
| `error` | `error` | result id or `null`, `error` |

`changes --since c-N` prints every event with `seq > N` (one compact JSON
line each, exit 0; empty output means nothing new). `wait --since c-N
--timeout SECS` blocks (polls every 50 ms) until a newer event appears,
prints it and exits 0; on timeout it prints nothing and exits 3. Default
timeout is 60 s; max 3600 s. `--since` defaults to `c-0` for both. A corrupt
event line is skipped, never a crash.

## Actions: `do <verb>` (DESIGN step 3, built)

```sh
buffdeck agent do open --project misc2
# {"ok":true,"id":"act-0112-0001","did":"open misc2","proof":{"seq":432,"project":"misc2"},"cursor":"c-432"}
buffdeck agent do open --project nope
# {"ok":false,"id":"act-0112-0002","error":"project not found: nope","hint":"call: buffdeck agent view"}
```

One call, one action, one compact JSON line on stdout. Exit 0 when `ok` is
true, 1 for a failed or refused action, 2 for a usage error. The 15 verbs
map to the existing `buffdeck ctl` commands:

| Verb | Arguments | ctl command |
| --- | --- | --- |
| `open` | `--project P` (or `P`) | `open P` |
| `home` `board` `team` `settings` `one` `old` | none | same word |
| `select` | `--card ID` (or `ID`) | `select ID` |
| `note` | `--text T` (or words), optional `--project P` | `note T` |
| `park` | `--text T` (or words) | `park T` |
| `ask` | `--text T` (or words) | `ask T` |
| `start` | `--idea T` (or words) | `start T` |
| `start-next` | none | `start next` |
| `stop` | none | `stop` |
| `refresh` | none | `refresh` |

Flags may be written `--name value` or `--name=value`. `--timeout SECS`
(default 5, max 120) sets how long to wait for the app tick's result.

How one call works:

1. **Gate first.** `do` reads the current snapshot. A write needs
   `app.state == "running"` and `gate.can_write`; PLAN mode refuses writes
   too. A refused call returns `ok:false`, `id:null`, `error`, `hint`, and
   sends nothing.
2. **Short id.** `act-<HHMM>-<nnnn>` (stored in `agent/actions.json`).
3. **Same path as ctl.** The mapped command line is appended to
   `commands.md` with that id. The app tick applies it and writes `ok` to
   `results.md` only after reading `state.md` back (verify-then-ok).
4. **Proof.** `ok` is true only when the app tick wrote an `ok` result.
   `proof` has the new `seq` plus the fact that changed (`project`, `layout`
   and `screen`, `card`, `note`, `park`, `ask` and `answer`, `running` and
   `next`), and `cursor` is `c-<seq>`. No result in time is an error, never
   an `ok`. A failed ctl result becomes `ok:false` with the reason.
5. `note --project P` writes `context.md` in the open project only; another
   project is refused with a hint to open it first.

## Dry-run, keys, ledger: DESIGN step 4 (built)

Every `do` call accepts two more flags:

- `--dry-run`: return `{"ok":true,"dry_run":true,"id":null,"would":"open
  project misc2","needs_confirm":false,"cursor":"c-431"}` and change
  nothing. No command line is sent. Dry-run works offline (gate closed).
  `would` is short text: `open project P`, `show board`, `select card ID`,
  `write note in P: T`, `park: T`, `ask: T`, `start new project from idea:
  T`, `start the next action`, `stop the current run`, `refresh the
  project list`. `note --project P` still refuses another open project.
- `--key K` (1..120 chars, one line): idempotency key. If the ledger already
  holds a non-dry-run result for `K`, `do` returns that first stored result
  with `"replayed":true` and adds no command line and no ledger line. A
  timeout is stored too, so a retry with the same key returns the timeout
  and never sends a second command. A dry-run line does not count for a key.
  Keys are checked before the gate, so a retry works even with the app closed.

Every call writes one line to `agent/ledger.jsonl` (append-only):

```json
{"id":"act-0112-0007","key":"open-misc2","time":"2026-12-23 01:10:05","who":"buffy-0","level":"write","verb":"open","args":{"project":"misc2"},"dry_run":false,"ok":true,"proof":{"seq":432,"project":"misc2"},"error":null,"would":null,"ms":14,"result":{"ok":true,"id":"act-0112-0007","did":"open misc2","proof":{"seq":432,"project":"misc2"},"cursor":"c-432"}}
```

- ok, fail, timeout, refusal (`id:null`) and dry-run each get one line.
- `result` is the exact JSON printed by the call, so `--key` can replay it.
- No secrets: every string in `args`, `proof`, `error`, `would` and `result`
  goes through `control::redact_secrets` before the line is written.
- `buffdeck agent log [--last N]` prints the last N lines (default 20) as
  short text, e.g. `2026-12-23 01:10:05 act-0112-0007 ok write open
  project=misc2 key=open-misc2 proof={"seq":432,"project":"misc2"} 14ms`.
  An empty ledger prints `no actions yet` and exits 0.

## Permission levels and confirm tokens: DESIGN step 5 (built)

Every verb has a level:

- `read`: `view`, `changes`, `wait`, `log` (always allowed); `stats` and
  `help` also only read and print.
- `write`: the 15 `do` verbs (`open`, `home`/`board`/`team`/`settings`/`one`/
  `old`, `select`, `note`, `park`, `ask`, `start`, `start-next`, `stop`,
  `refresh`), the plain `do` verb `report-bug` (no confirm token), and the
  leases (`lease take`, `lease release`). Allowed when the app runs and
  `gate.can_write` is true and PLAN mode is off (`check_gate`).
- `destructive`: `chat-send` (built, step 8), `card-delete`,
  `project-archive` and `chat-stop` (level ready; verbs not built yet), and
  `stop` while a run is live (`running: true`). `stop` is `write` when no run
  is live. `verb_level(verb)` is the static level; `action_level(verb, view)`
  adds the live-run rule for `stop`.

A destructive call follows these rules:

1. Gate first. If the app is not running (or `can_write` is false), the call
   returns `<verb> needs BuffDeck running` and sends nothing. A confirm token
   never works offline and is not consumed.
2. Without `--confirm` it returns `ok:false`, `id:null`,
   `needs_confirm:true`, `confirm_token:"k-<4 hex>"`, `expires_s:60`, a short
   `error` and a `hint`. Nothing is sent. The token is stored in
   `<loop>/agent/confirm.json` with the verb, the ctl text, `created`,
   `expires` (created + 60 s) and `used:false`.
3. Repeat the same call with `--confirm <token>`. The token must exist, be
   unused, not expired, and match the same verb and ctl text (so a token for
   `stop` cannot confirm another action). On success it is marked `used`
   before the command is sent, so the action applies once.
4. A second use of the same token returns `ok:false`, `id:null`, `error:
   "confirm token already used: k-..."`. An expired token returns `confirm
   token expired: k-... (60 s limit)`. An unknown token returns `confirm
   token not found: k-...`. Each has a hint to call again without
   `--confirm`.
5. `--key` cannot be used to skip the confirm step: a `needs_confirm` result
   is stored in the ledger but is not a stored key result, so the confirmed
   retry with the same key still runs. After it succeeds, a retry with that
   key returns the applied result with `replayed:true`.
6. `--dry-run` on a destructive verb only returns `would`; it never issues or
   consumes a token and changes nothing.

The ledger records the level of every call (`write` or `destructive`) and
`confirm:true|false` (true when the call carried `--confirm`). The token
itself is never written to the ledger or to `commands.md`.

## Leases: DESIGN step 6 (built)

Soft locks between Buffy and Nick, so they never fight over one chat. Local
files only; leases work offline.

```sh
buffdeck agent lease take --what chat:buffy --ttl 120 [--owner NAME]
# {"ok":true,"id":"l-1","what":"chat:buffy","owner":"buffy-0","expires":"01:12","expires_at":1766...,"ttl_s":120}
buffdeck agent lease take --what chat:buffy --ttl 120
# {"ok":false,"id":null,"error":"held by buffy-0 until 01:12","hint":"wait until 01:12 or release it: buffdeck agent lease release --id l-1","held_by":"buffy-0","until":"01:12","held_id":"l-1"}
buffdeck agent lease release --id l-1 [--owner NAME]
# {"ok":true,"id":"l-1","released":true,"what":"chat:buffy","owner":"buffy-0"}
```

- `<loop>/agent/leases/l-<n>.json` holds one lease: `id`, `owner` (default
  `buffy-0`), `what`, `created`, `expires_at` (unix seconds), `expires`
  (`HH:MM` local) and `ttl_s`. `--ttl` default 120, range 1..3600 (clamped
  5..3600 in the file). Lease ids count up in `agent/lease-id.json`.
- `view.leases` lists only live leases (`expires_at > now`), with `id`,
  `owner`, `what`, `expires` and `expires_at`. Expired files are skipped by
  `view`; `lease take` removes an expired file on the same `what` and then
  takes it again.
- A second take fails while a live lease holds the same `what` (`held by
  <owner> until HH:MM`). Another `what` can be taken at the same time.
- Release needs the same owner (`--owner` to name it). A wrong owner gets
  `lease l-1 is held by <owner>`; a missing one `lease not found: l-1`; a
  bad id (only `l-<digits>` is accepted) `bad lease id ...`.
- **Typing guard:** `chat:` leases are refused while Nick was active in
  voice/chat in the last 8 s (`TYPING_WINDOW_SECS`). No keyboard hook exists
  in BuffDeck, so the signal is the newest write time of the voice/chat
  state files in `BUFFY_VOICE_DIR` (`speaker.log`, `read.json`,
  `target.json`, `active_persona.json`). A refusal returns `ok:false`,
  `error:"Nick was active in chat N s ago; wait M s"` and `retry_in_s`. An
  empty or missing voice folder has no signal and never blocks. Non-chat
  leases are not blocked.
- Every take and release writes one ledger line (`verb:"lease take"` or
  `"lease release"`, `level:"write"`, args `what`/`ttl`/`owner` or
  `id`/`owner`, `ok`, `error`, `result`).

## Fleet readers: DESIGN step 7 (built)

Strict readers for the shared fleet files and the voice files. Every reader
skips bad lines with a warning in `view.errors`; none of them can break the
snapshot.

Where the files are (`fleet_dir`): `BUFFDECK_FLEET_DIR` when set, else
`<work_root>/buffy`; the ASUS shared folder `C:\projects\buffy` is used only
for the real loop (no `BUFFDECK_LOOP_DIR` override, default loop dir).

- **`QUEUE.md`**: the `| # | Job | State |` table and `Next job: #N` (rows
  `q-N`, `ready` on the next open job), plus the `- [ready]` block in
  `queue_ready: {chat, text}`. A ready block with no text warns
  `queue: ready block has no text`; a second one warns and is ignored.
- **`LEADER.md`**: `leader: <pc> | since: <iso> | heartbeat: <iso>` and
  `order: a, b, c` become `leader: {name, since, heartbeat, age_s, cold,
  order}`. `cold` is true when `age_s > 900` (15 min, same as
  `check-leader.py`). Bad lines, an unknown field, a bad heartbeat time or
  a missing heartbeat give warnings; the rest still parses. No leader line
  gives `leader:null` and `leader: no leader line`.
- **`STATUS.md`**: the `## PCs` table (`| PC | Role | State right now |`)
  gives `pcs` rows `{id, name, role, note, heartbeat, heartbeat_age_s,
  online, current_job}`. `id` is the first word of the PC cell (lowercase
  slug: `asus`, `11400`, `linux`). `STATUS-<id>.md` (`- machine:`, `- local
  time:`, `- heartbeat:`, `- current job:`) fills the heartbeat fields;
  `online` is true when the heartbeat is newer than 15 min (null when no
  heartbeat). A row with fewer than 3 cells warns `status: bad pc row`; a
  line without `:` warns `status: bad line`; a bad or empty known field
  warns too. Tables outside `## PCs` are ignored. Other bullets such as
  `- open PRs:` are ignored.
- **Voice** (`BUFFY_VOICE_DIR`): `target.json` (`send_target`),
  `read.json` (`mode`, `chat`, `length`) and `speaker.log` (`last_at`,
  `last`, `speaking`). `speaking` is true when the newest `speak (` line
  has no `spoken`/`dropped` line after it. A bad JSON file warns (`voice:
  bad read.json`, `voice: bad target.json`) and its fields are null.
- **Events**: a queue state change (`queue/changed`), a job title change
  (`queue/retitled`), a removed job (`queue/removed`), a ready-block change
  (`queue/ready`, `id:null`, `text`), a leader or heartbeat change
  (`lead/leader`, `id`, `heartbeat`, `cold`) and a PC row change
  (`lead/pcs`) each append an event when `seq` rises.
- `view --text` adds `leader:`, `pcs:` and `voice:` lines.

## Chats and chat-send: DESIGN step 8 (built)

**Chats from files.** `view.chats` rows have `id` (`ch-<slug>`), `title`,
`project`, `running`, `state` and `last_reply_at`. `state` comes from the
read-only Freebuff files: Desktop thread `turn_state` / queue items (SQLite,
read-only) and CLI `run-state.json`; a matching title is looked up
case-insensitively (a running chat wins over other states). `state` is one of
`running`, `waiting`, `done`, `idle`, or `null` when no Freebuff chat has that
title. `running` is true only for `state: "running"`. No screenshot, click or
UI Automation is used. `view --text` prints the state (`ch-buffy "Buffy" running
last 19:27:31`), `view --brief` keeps `state`. Events: `chat/running` carries
`running` and `state`; a state change without a running change is
`chat/state`.

**`chat-send`.**

```sh
buffdeck agent do chat-send --chat ch-buffy --text "ping" [--confirm k-93ab] [--key K] [--dry-run]
```

`--chat` takes the chat id (`ch-buffy`), the slug (`buffy`) or the exact title
(`Buffy`, case-insensitive). `chat-send` is `destructive`. The checks run in
this order, and every refusal writes one ledger line, sends nothing and does
not consume a confirm token:

1. **App gate** (`check_gate`): the app must run, `can_write` true, PLAN off.
2. **Freebuff auto-ack gate**: `gate.freebuff_ack` and
   `gate.freebuff_auto_ack` must both be true. Otherwise
   `error: "chat-send needs the Freebuff auto-ack gate (<which is off>)"` and
   no confirm token is issued.
3. **Known chat**: unknown id/title gives `chat not found: <name>` with a hint
   to call `buffdeck agent view --section chats`.
4. **No live turn**: if any chat in `view.chats` has `running: true`, the call
   is refused with `chat <id> has a live turn; wait until it ends`.
5. **Nick not active**: if the newest mtime of `speaker.log` / `read.json` /
   `target.json` / `active_persona.json` in `BUFFY_VOICE_DIR` is under 8 s
   (`TYPING_WINDOW_SECS`), the call is refused with `Nick was active in chat N
   s ago; wait M s` and `retry_in_s`.
6. **Chat lease**: a live lease on the chat (`chat:<slug>`, e.g.
   `chat:buffy`; `chat:<chat-id>` is accepted too) held by another owner
   refuses the call with `chat ch-buffy is leased by <owner> until HH:MM`
   (plus `held_by`, `until`, `held_id`) and a hint to wait or release it.
   No token is issued and nothing is sent.
7. **Confirm token**: without `--confirm` the call returns `needs_confirm:
   true` with a `k-<4 hex>` token (60 s, single use, bound to verb + chat +
   text). The retry with `--confirm T` consumes the token.

After the token is consumed, the sender must hold a live lease on the chat:
a live lease owned by `buffy-0` is reused, otherwise one is taken for 120 s
(`agent/leases/l-<n>.json`, one ledger line `lease take`, refused while Nick
was active in chat). Then the message is written as one JSON line to
`<loop>/agent/chat-outbox.jsonl` (`id`, `time`, `who`, `chat`, `title`,
`text`, `lease`) and read back. The `lease` field is the lease id (`l-<n>`).
The result is `{"ok":true,"id":"act-...","did":"send to chat ch-buffy:
ping","sent":true,"chat":"ch-buffy","title":"Buffy","outbox":
"chat-outbox.jsonl","lease":{"id":"l-1","what":"chat:buffy","owner":
"buffy-0","expires":"01:12","expires_at":1766...},"proof":{"chat":
"ch-buffy","outbox":"chat-outbox.jsonl","line":"act-...","lease":
"l-1"},"cursor":"c-<seq>"}`. `sent:true` means the line is in the outbox;
it does not mean Freebuff has replied. Agentview types into no window, calls
no `wake.py` and uses no ctl command line. The app tick hands outbox lines
to the live Freebuff CLI tab later (DESIGN step 12, below). `--dry-run`
returns `would: "send to chat CHAT: TEXT"`, works offline, writes no outbox
line and takes no lease. `--key` replays the first confirmed result. The
ledger records `level: "destructive"`, `confirm:true|false`, args `chat`
and `text`, and redacts secrets.

## Batch, report-bug and raw: DESIGN step 9 (built)

**Read-only batch.** `buffdeck agent view --batch --file plan.json` runs a
JSON list of read-only calls against one snapshot and prints one compact JSON
result per call, in order, one per line:

```json
[
  {"verb": "view", "args": {"section": "gate"}},
  {"verb": "changes", "args": {"since": "c-0"}},
  {"verb": "log", "args": {"last": 5}},
  {"verb": "wait", "args": {"since": "c-0", "timeout": 0}}
]
```

- Allowed verbs: `view` (`args`: `text`, `brief`, `section`), `changes`
  (`args`: `since`), `wait` (`args`: `since`, `timeout` max 60 s), `log`
  (`args`: `last` 1..10000). All other verbs are refused.
- Each result line is `{"ok":true,"index":i,"verb":"view","result":...}`
  or `{"ok":false,"index":i,"verb":...,"error":...,"hint":...}`. `view`
  result is the snapshot (or brief / section / text string); `changes` and
  `wait` result is the event list; `log` result is a list of short text lines.
- A destructive verb (`card-delete`, `project-archive`, `chat-send`,
  `chat-stop`, and `stop` while `running:true`) gets its own error line
  `destructive verb not allowed in a batch: <verb>` with a hint to run it
  alone with `do` and `--confirm`. Other non-read verbs get
  `not a read verb for view --batch: <verb>`. Nothing is sent, nothing is
  written (no outbox, bugs, ledger, confirm token or ctl line), and the rest
  of the batch still runs.
- A bad call (not an object, missing verb, bad args, unknown section, bad
  cursor) gets an error line and the batch keeps going too.
- Caps: the file must be at most 64 KB (`BATCH_MAX_BYTES`) and hold at most
  50 calls (`BATCH_MAX_CALLS`). A missing file, bad JSON, a non-list, a file
  that is too large or too many calls prints one JSON error line and exits 2.
  `--batch` cannot be combined with `--text`, `--brief` or `--section`.
- Exit code: 0 when every call is `ok:true`, 1 when any line is `ok:false`,
  2 for a plan or usage error.

**`report-bug`.** 

```sh
buffdeck agent do report-bug --title T --body B [--where W] [--key K] [--dry-run]
```

Writes one line `{id, time, title, body, where, commit}` to
`<loop>/agent/bugs.jsonl`, reads it back, and prints it with `ok:true`:
`{"ok":true,"id":"act-...","did":"report bug: T","time":"...",
"title":"T","body":"B","where":"W","commit":"abc1234",
"proof":{"bug":"act-...","file":"bugs.jsonl"},"cursor":"c-<seq>"}`.
`--title` (max 200 chars) and `--body` (max 8000 chars) are required;
`--where` (max 120 chars) is optional and reads as `null` when left out.
`commit` is the short git commit of the BuffDeck source, or `null` when git
cannot be read. It is a plain write verb: it needs the app gate (app running,
`can_write`, PLAN off), takes no confirm token, writes only `bugs.jsonl`
(no ctl line), redacts secrets in title/body/where, works with `--dry-run`
(`would: "file bug: T"`) and `--key`, and writes one ledger line.

**`do --raw`.** `buffdeck agent do --raw VERB ...` (or `VERB ... --raw`) sends
the ctl line to `commands.md` and returns at once with the bare JSON result
`{"ok":true,"raw":true,"sent":true,"id":...,"did":...,"cursor":...}`
and no `proof`. `ok:true` only means the ctl line was written; the caller
waits for the app tick itself. Dry-run, `--key`, the app gate and the confirm
token for destructive verbs still apply. `--raw` does not change
`chat-send` or `report-bug` (both already return after their local write).

## HTTP and the alias: DESIGN step 10 (built)

**Routes** live in `src/control/http/routes_local.rs` beside the Buffy Loop
routes, on the same loopback control server. The server binds `127.0.0.1`
only. Every request needs the control token in the `x-buffdeck-token` header;
a missing or wrong token gets 403 `{"ok":false,"error":"bad token"}` before
any route runs. `POST` bodies must be JSON (the body is parsed as JSON
regardless of the content type header), and the same origin rules as the
other control routes apply.

- `GET /ctl/agent/view[?section=NAME]` returns the same compact JSON as
  `buffdeck agent view` (or `buffdeck agent view --section NAME` for a
  section). Status 200 on success; 400 with
  `{"ok":false,"error":"no section: NAME (...)","hint":...}` for an unknown
  section. Read-only: it works even when the app gate is off.
- `POST /ctl/agent/do` takes one JSON object: `verb` plus the CLI flag names
  as fields: `project`, `card`, `chat`, `text`, `idea`, `title`, `body`,
  `where`, `key`, `confirm` (strings), `timeout` (seconds), `dry_run` and
  `raw` (true/false). The fields are turned into the same arguments as the
  CLI and go through the same parser and runner, so the reply JSON is the
  same object the CLI prints: 200 when `ok:true`; 400 for a usage error, an
  unknown verb or field, a gate refusal (app not running, `can_write` false,
  PLAN mode on), a `needs_confirm` answer, a refusal or a failure, with the
  same `error` and `hint` text as the CLI. A destructive verb without a
  valid `confirm` token is refused with `needs_confirm:true` and nothing is
  sent.
- **Body cap.** `POST /ctl/agent/do` reads at most 48 KB
  (`AGENT_HTTP_MAX_BODY`); a larger `Content-Length` gets 413
  `{"ok":false,"id":null,"error":"request body is too large (max 49152
  bytes)","hint":...}` and the body is never read or parsed. Other control
  routes keep the 64 KB cap, which now also answers 413 JSON instead of
  closing the connection.
- `POST /ctl/agent/do` never takes a batch; use the CLI `view --batch` for
  that. HTTP `do` waits for the app tick like the CLI (default 5 s, `timeout`
  in the body up to 120 s) unless `raw` or `dry_run` is set.

**Alias.** `buffdeck-msg agent <args>` (and `buffdeck msg agent <args>`) goes
straight to `buffy_agent::cli` with the same arguments and exits with the
same code. The exit codes are the CLI ones: 0 ok, 1 failed or refused, 2
usage error, 3 `wait` timeout.

**Tests for tokens.** `agent_http_view_matches_cli_json_and_section` covers
`GET /ctl/agent/view` with a good token (whole view and `?section=`), with
no token and with a wrong token. `agent_http_routes_need_good_token` covers
`GET /ctl/agent/view` and `POST /ctl/agent/do` with no token and with a
wrong token (403 `{"ok":false,"error":"bad token"}`, nothing written), and
`POST /ctl/agent/do` with the good token (200, one bug line).

**Next step number:** 13. Steps 1–12 are built; DESIGN has no step 13 yet.

## Counts and guide: DESIGN step 11 (built)

**`buffdeck agent stats [--days N]`** prints one compact JSON object with
counts from the ctl ledger (`<loop>/agent/ledger.jsonl`):

```json
{"ok":true,"days":7,"calls":11,"succeeded":5,"failed":6,"dry_runs":1,
 "by_verb":{"open":3,"select":1,"stop":3,"chat-send":2,"home":1,"refresh":1},
 "refusals":{"needs_confirm":1,"gate":2,"confirm":1,"timeout":1,"guard":1},
 "destructive_confirmed":{"stop":1,"chat-send":1},
 "last_call":"2026-12-22 09:07:00","outbox":2,"outbox_pending":1,
 "outbox_delivered":1,"outbox_failed":0,"bugs":3,"ledger_lines":11}
```

- `calls` = ledger lines in the window; `succeeded` = `ok:true` lines
  (dry-runs count as succeeded); `failed` = `ok:false` lines; `dry_runs` =
  lines with `dry_run:true`.
- `by_verb` = calls per verb. `refusals` = failed lines by reason:
  `needs_confirm` (`result.needs_confirm:true`), `gate` ("needs BuffDeck
  running" or "PLAN mode is on"), `confirm` ("confirm token ..."),
  `timeout` ("no result from BuffDeck ..."), `guard` (destructive guard:
  "is destructive", Freebuff acks, live turn, Nick active in chat, chat not
  found, note on another project), `other`.
- `destructive_confirmed` = destructive verbs that succeeded with a confirm
  token (`level:"destructive"`, `confirm:true`, `ok:true`), by verb.
- `last_call` = newest `time` in the window, or `null`.
- `outbox` and `bugs` = line counts of `agent/chat-outbox.jsonl` and
  `agent/bugs.jsonl` (whole files, not limited by `--days`).
- `--days N` (1..3650, or `--days=N`) keeps lines whose `time` is at most N
  days before now; a line with no readable time is left out of a window.
  `days` is `null` without the flag. `--days` bad value or unknown option:
  exit 2.
- A missing or corrupt ledger (or corrupt lines inside it) gives zeros and
  empty objects, never an error. Exit code is 0.

**Guide.** `docs/BUFFY-GUIDE.md` is the short 1-2 page guide for an outside
agent: read-only vs write vs destructive verbs, confirm tokens, the JSON
shapes, exit codes, HTTP, and copy-paste examples. Linked from this file and
from `AGENTS.md`.

## Outbox delivery: DESIGN step 12 (built)

The app tick delivers `agent/chat-outbox.jsonl` lines to Freebuff through the
existing Freebuff CLI prompt injection path (`Control::inject_agent_text` →
`deliver_injections` in `src/app/queues/inject.rs` → `sess.send_text` +
`\r`). Nothing new types into a window; no UI Automation, no clicks, no
network.

- **Deliverer** (`deliver_outbox` in `src/buffy_agent.rs`, called from
  `tick_buffy` each poll when the loop lock is held): pending lines oldest
  first. Gates, in order: both Freebuff acks on (`freebuff_auto_allowed`),
  a live lease on the chat held by the line's `who` (`chat:<slug>` or
  `chat:<chat-id>`; otherwise the line stays pending with reason `no live
  lease for chat <title>`), no live turn in that chat (chat state `running`
  or the CLI tab working), Nick not active in chat in the last 8 s (voice
  state file mtime), the live normal Freebuff CLI tab (slot 0, not
  incognito) shows that chat, and that tab is ready for input by the same
  `delivery_action` check the injection queue uses. The oldest line that
  passes all gates is handed to the injection queue once; the pass then
  stops (one delivery per tick).
- **Desktop or unknown chats** are terminal failures: a line whose only
  Freebuff chat is a Desktop chat is marked failed with reason `no send
  interface for Freebuff Desktop`; a line with no Freebuff chat of that
  title is marked failed with `no Freebuff chat named <title>`.
- **Status is append-only** in `<loop>/agent/chat-outbox-status.jsonl`: one
  record per change, `{id, status, time, reason?}` with status `delivered`,
  `failed` or `pending`. `chat-outbox.jsonl` is never rewritten. A pending
  record is appended only when a line stays pending for a new reason, so the
  log does not grow each tick. `delivered` and `failed` are terminal: a
  delivered line is never sent twice and a failed line is never retried (one
  attempt, no retry loop). An injector error marks the line failed with that
  reason (secrets redacted).
- **View**: `view.outbox` (also `agent view --section outbox`) is
  `{pending, failed, delivered, pending_count, failed_count}`. Each pending
  row is `{id, time, chat, title, text, reason}`; each failed row adds
  `failed_at`. Both lists keep the newest `OUTBOX_VIEW_MAX` (50) rows; the
  counts are totals.
- **Stats**: `agent stats` adds `outbox_pending`, `outbox_delivered` and
  `outbox_failed` (by latest status per line); `outbox` stays the total line
  count.
- **Not proven:** unit tests use a fake injector and a fake `OutboxCli`;
  a real send through a live Freebuff CLI tab was not run in this session.

## Hooks for the next steps (not built yet)

- `gate` carries `can_write` (app running), `freebuff_ack`,
  `freebuff_auto_ack` and `plan_mode`; `check_gate` enforces them for `do`.
- `card-delete`, `project-archive` and `chat-stop` have the `destructive`
  level ready for when they are built.

## What DESIGN still has after step 12

- All DESIGN steps 1–12 are built. Outbox delivery to Freebuff exists only
  through the Freebuff CLI tab; Freebuff Desktop has no send interface.
  Outbox delivery has not yet been exercised against a live CLI tab.
- The click-free chat path is in place: a confirmed `chat-send` takes (or
  reuses) a chat lease and writes the outbox line with the lease id, and the
  tick delivers the line only while that lease is live. No `wake.py` call is
  made. Tests cover a full send to a fake Freebuff inbox (a fake injector)
  with the outbox and the lease, and prove the lease gate blocks delivery.
- **Tree counts (2026-12-23, after card B1):** `buffy_agent::tests` 55 passed;
  full `cargo test --bin buffdeck` 925 passed / 0 failed / 7 ignored; `cargo
  fmt --check` and `cargo clippy --all-targets -- -D warnings` clean.

## Hard rules kept

- No HTML, screenshots, mouse, clipboard, UI Automation or window focus in
  agentview.
- humanview is untouched.
- Agentview writes only through the gated verbs above (app gate, PLAN off,
  Freebuff acks, confirm tokens, 127.0.0.1 + token for HTTP).
- Local files only; zero network, zero paid calls.
