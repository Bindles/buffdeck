# Buffy guide: drive BuffDeck with `buffdeck agent`

One short page for an outside agent (Buffy) that drives BuffDeck. Use this
door instead of screens, clicks or the human UI. It is local only: no
network, no paid calls, no HTML, no screenshots, no mouse.

- CLI: `buffdeck agent <cmd> ...` or the alias `buffdeck-msg agent ...` (same
  args, same exit code). Works with BuffDeck open or closed.
- Loop folder: `C:\Users\B1NDL\Work\loop` (`BUFFDECK_LOOP_DIR` overrides it).
  All state is under `agent/` there: `view.json`, `events.jsonl`,
  `ledger.jsonl`, `leases/`, `chat-outbox.jsonl`, `bugs.jsonl`.
- Full reference: `docs/AGENTVIEW.md`. Run `buffdeck agent help` for usage.
- Read `view` first. Use `cursor` (`c-<seq>`) with `changes` or `wait` to
  follow changes without polling.

## Read-only verbs (no token)

These never change BuffDeck or any file. They work with the app closed.

| Command | What it gives | Exit |
| --- | --- | --- |
| `agent view [--text] [--brief] [--section NAME]` | whole snapshot as one compact JSON line; `--text` short text; `--brief` shorter lists; `--section gate` one top-level block | 0, 1 bad section, 2 usage |
| `agent changes [--since c-N]` | event lines with `seq > N`, one JSON object per line | 0 |
| `agent wait [--since c-N] [--timeout S]` | new event lines when they appear (default timeout 60 s) | 0 new, 3 timeout |
| `agent log [--last N]` | recent ledger lines as short text (default 20) | 0 |
| `agent stats [--days N]` | compact JSON counts from the ledger (see below) | 0 |
| `agent view --batch --file plan.json` | read-only calls in order, one JSON result line per call | 0 all ok, 1 any error line, 2 bad plan |

Batch plan: a JSON list of `{"verb": ..., "args": {...}}` with verbs `view`
(`text`, `brief`, `section`), `changes` (`since`), `wait` (`since`,
`timeout` max 60), `log` (`last`). Caps: 64 KB file, 50 calls. A destructive
or other non-read verb gets its own error line (`destructive verb not allowed
in a batch: <verb>`, nothing sent) and the batch keeps going; a bad call also
gets an error line and the batch keeps going.

## Write and destructive verbs (`agent do`, no token except destructive)

`agent do <verb> [flags...]` prints one JSON object. Writes need the app
gate: BuffDeck running, `gate.can_write` true, PLAN mode off. Refused calls
return `ok:false` with `error` and `hint` and send nothing.

- **Write verbs** (no confirm token): `open --project P`, `home`, `board`,
  `team`, `settings`, `one`, `old`, `select --card ID`, `note --text T
  [--project P]`, `park --text T`, `ask --text T`, `start --idea T`,
  `start-next`, `stop` (only when no run is live), `refresh`,
  `report-bug --title T --body B [--where W]`.
- **Destructive verbs** (need a confirm token, 60 s, single use):
  `chat-send --chat CHAT --text T` (also needs both Freebuff acks, no live
  turn, and Nick not active in chat) and `stop` while `running:true`.
  `card-delete`, `project-archive` and `chat-stop` are reserved destructive
  verbs, not built yet.
- **Confirm flow:** call the destructive verb without `--confirm`. You get
  `ok:false, needs_confirm:true, confirm_token:"k-xxxx", expires_s:60` and
  nothing is sent. Call again with the same arguments plus `--confirm
  k-xxxx`. Tokens never work offline.
- **Flags:** `--dry-run` returns `would` + `dry_run:true`, changes nothing,
  works closed. `--key K` (1..120 chars) makes a retry return the first
  stored result with `replayed:true` and send no second command. `--raw`
  sends a ctl verb and returns at once with `raw:true, sent:true` and no
  `proof`. `--timeout S` (1..120, default 5) is the wait for the app tick.
- `report-bug` writes only `agent/bugs.jsonl` (no token, app gate still
  applies). `chat-send` writes `agent/chat-outbox.jsonl`; it types into no
  window. The app tick then delivers pending outbox lines to the live
  Freebuff CLI tab through the normal prompt injection path (same gates:
  both Freebuff acks, no live turn in that chat, Nick not active in chat in
  the last 8 s, tab ready, tab shows that chat). Delivery status is appended
  per line to `agent/chat-outbox-status.jsonl` (`delivered`, `failed` with
  `reason`, or `pending` with the reason it waits); it is never rewritten.
  A delivered line is never sent twice and a failed line is never retried.
  A line for a Freebuff Desktop chat is marked failed with reason `no send
  interface for Freebuff Desktop`.
- Leases (`agent lease take --what chat:buffy --ttl 120`,
  `agent lease release --id l-42`) work closed. A second take on a held
  `what` fails with `held by <owner> until HH:MM`; a `chat:` take is refused
  while Nick typed in chat in the last 8 s.

## JSON shapes

- `view`: `{v, seq, cursor, time, state_age_s, app, project, projects,
  running, board, queue, chats, outbox, pcs, team, leader, voice, asks,
  answers, leases, gate, last_results, errors, park}`. `outbox`: `{pending,
  failed, delivered, pending_count, failed_count}` (lists capped at 50
  newest; counts are totals). `gate`: `{can_write,
  freebuff_ack, freebuff_auto_ack, plan_mode}`. `app`: `{state, pid}`;
  `state` is `running` or `closed`.
- Event line: `{seq, time, kind, what, id, ...facts}` (kinds `state`, `card`,
  `queue`, `chat`, `ask`, `lead`, `voice`, `action`, `error`).
- `do` result, ok: `{ok:true, id, did, proof, cursor}`. Failure:
  `{ok:false, id, error, hint}` (`id` is `null` when nothing was sent).
  Dry-run: `{ok:true, dry_run:true, id:null, would, needs_confirm:false,
  cursor}`. Needs confirm: `{ok:false, id:null, needs_confirm:true,
  confirm_token, expires_s:60, error, hint}`. Raw: `{ok:true, raw:true,
  sent:true, id, did, cursor}`.
- Batch line: `{ok:true, index, verb, result}` or `{ok:false, index, verb,
  error, hint}`.
- `stats`: `{ok:true, days, calls, succeeded, failed, dry_runs, by_verb,
  refusals, destructive_confirmed, last_call, outbox, outbox_pending,
  outbox_delivered, outbox_failed, bugs, ledger_lines}`.
  `days` is `null` without `--days` (1..3650). `refusals` counts failed
  lines by reason: `needs_confirm`, `gate`, `confirm`, `timeout`, `guard`,
  `other`. `destructive_confirmed` counts destructive verbs that succeeded
  with a token, by verb. `outbox` and `bugs` are the line counts of
  `agent/chat-outbox.jsonl` and `agent/bugs.jsonl`; `outbox_pending`,
  `outbox_delivered` and `outbox_failed` count outbox lines by their latest
  delivery status. `view --section outbox` prints the `outbox` block alone. A
  missing or corrupt ledger gives zeros, not an error.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | ok; `wait` saw a new event; `changes`/`log`/`stats` printed |
| 1 | refusal or failure (`ok:false`), bad section, any failed batch line |
| 2 | usage error: bad or missing option, unknown command, bad plan file |
| 3 | `wait` timeout |

## HTTP (loopback control port, needs the control token)

The server listens on `127.0.0.1` only. Send the token from `ctl.env`
(`BUFFDECK_CTL_PORT`, `BUFFDECK_CTL_TOKEN`) in the `x-buffdeck-token` header.
A missing or wrong token gets 403 `{"ok":false,"error":"bad token"}`.

- `GET /ctl/agent/view[?section=NAME]` returns the same JSON as `agent view`
  (or `agent view --section NAME`). 200 ok, 400 unknown section.
- `POST /ctl/agent/do` body is one JSON object: `verb` plus the flag names
  (`project`, `card`, `chat`, `text`, `idea`, `title`, `body`, `where`,
  `key`, `confirm`, `timeout`, `dry_run`, `raw`). The reply is the same JSON
  object the CLI prints: 200 when `ok:true`, 400 when `ok:false` (same
  `error` and `hint` as the CLI), 413 when the body is over 48 KB.
- HTTP has no batch; use the CLI `view --batch` for that.

## Copy-paste examples

```sh
# Read the state, then follow changes from its cursor.
buffdeck agent view --brief
buffdeck agent view --section gate
buffdeck agent changes --since c-431
buffdeck agent wait --since c-431 --timeout 30

# Open a project, select a card, leave a note, then prove it happened.
buffdeck agent do open --project misc2
buffdeck agent do select --card 001
buffdeck agent do note --text "check the queue reader" --key note-001
buffdeck agent log --last 5

# Dry-run and retry-safe send.
buffdeck agent do open --project misc2 --dry-run
buffdeck agent do --raw refresh        # sent, no proof; poll view/changes

# Destructive verb: ask for a token, then confirm with the same arguments.
buffdeck agent do stop
buffdeck agent do stop --confirm k-93ab

# File a bug (no token) and read the counts.
buffdeck agent do report-bug --title "queue stuck" --body "queue-take never clears" --where agentview
buffdeck agent stats --days 7

# Batch: read gate, changes and log in one call.
cat > plan.json <<'EOF'
[
  {"verb": "view", "args": {"section": "gate"}},
  {"verb": "changes", "args": {"since": "c-0"}},
  {"verb": "log", "args": {"last": 5}}
]
EOF
buffdeck agent view --batch --file plan.json
```

```sh
# HTTP: view a section and run a write verb with the control token.
TOKEN=$(grep BUFFDECK_CTL_TOKEN "$HOME/.buffdeck/ctl.env" | cut -d= -f2)
PORT=$(grep BUFFDECK_CTL_PORT "$HOME/.buffdeck/ctl.env" | cut -d= -f2)
curl -s -H "x-buffdeck-token: $TOKEN" "http://127.0.0.1:$PORT/ctl/agent/view?section=gate"
curl -s -H "x-buffdeck-token: $TOKEN" -H "Content-Type: application/json" \
  -d '{"verb":"open","project":"misc2"}' "http://127.0.0.1:$PORT/ctl/agent/do"
```

## Rules for Buffy

- Destructive or outward-facing things go to Nick. Ask for a confirm token
  only when the job needs one.
- Read before you write: `view` or `changes` first, then one verb, then check
  the result (`proof`, `cursor`, or `changes --since`).
- Use `--key` for any retry you might repeat, so a second call cannot run
  twice.
- A `needs_confirm` or `ok:false` answer means nothing was sent. Do not loop
  on it without reading `error` and `hint`.
