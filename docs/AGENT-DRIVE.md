# Drive BuffDeck from cold: the agent view and `buffy ctl`

[Agent mail and project handoffs](FLEET-CORE.md) use `buffdeck ctl talk ask`, `inbox`, `reply` and `read`. Check only the relevant project at a handoff. No agent starts automatically.

Any Buffy can drive BuffDeck from cold with one entry point: `buffy ctl`
(short wrapper) or `buffdeck-msg ctl`. One action = one typed command. Each
answer is one plain line: `ok: ...` or `fail: <reason>` (exit 0 ok, 1 fail,
2 usage). Nothing is silent and a bad name gets a plain reason. The same
command twice changes nothing and says so.

## Entry point

Date: 2026-12-27. One typed command door from Buffy's chat to the running
BuffDeck on the ASUS PC. One call sends one command, waits for the app's
answer, and prints it. No window opens and focus does not change.

```sh
buffy ctl <command>
```

`buffy` is a small wrapper installed by BuffDeck next to `buffdeck-msg`
(`%USERPROFILE%\.config\buffdeck\bin\buffy.cmd`,
`%USERPROFILE%\.config\buffdeck\bin\buffy`, and `~/.local/bin/buffy`). It
forwards `buffy ctl <args>` to `buffdeck ctl <args>`, the same typed door as
`buffdeck-msg ctl <args>`. Any other first word prints the usage line and
exits 2.

The simpler choice: keep the existing `buffdeck-msg ctl` subcommand and add
only a thin `buffy` wrapper. No new binary, no copy of the dispatch code.

## Read state (works with BuffDeck closed)

- `buffy ctl state` / `buffdeck-msg ctl state` — one short state block (app,
  updated, view, project, selected, running_now, needs_you, next; see below).
- `buffy ctl state --full` — the whole `state.md` in plain words: updated,
  loop, running, project, layout, screen, agents, unknown_sources, needs_you.
- `buffdeck-msg ctl state --json` / `buffy ctl state --json` — the same as
  JSON; it carries `agent_view`: counts, agents, chart, unknown_sources.
- `buffdeck-msg ctl info [--json]` — plain summary of app, view, project,
  board, loop, or the same JSON snapshot.
- `buffdeck-msg ctl help` — every command, one per line: command, works/needs,
  example, answer.

Drive the running app (each one is idempotent):

| Command | What it does |
| --- | --- |
| `buffy ctl home` | Show the ONE HOME screen. |
| `buffy ctl board` | Show the ONE BOARD screen. |
| `buffy ctl team` | Show the ONE TEAM screen. |
| `buffy ctl settings` | Show the ONE SETTINGS screen. |
| `buffy ctl one` / `old` | Switch to the ONE layout / back to the old screens. |
| `buffy ctl select <card>` | Select a board card (for example `select 002`). |

Loop-folder commands (work with BuffDeck open or closed): `refresh`,
`open <project>`, `start <idea>`, `queue <item>`, `start next`, `stop`,
`ask <text>`, `note <text>`, `park <text>`, `answer <id> <choice>`,
`needs`, `workers list`, `workers send <slot> <job text|job file>`,
`get_work_queue`, `get_night_work_queue`.

## The agent view (`agents.json` in the loop folder)

- `buffdeck-msg ctl agents refresh` — rebuild `agents.json` now; returns only after the file shows the new tick: `ok: agents.json updated · 12 -> 13 agents · added: ... · working 1 -> 2 · at <tick>`. A re-run with nothing new writes nothing: `ok: nothing changed · ...`.
- `buffdeck-msg ctl agents list` — the counts line (`2 working · 3 waiting · 3 blocked · 17 done today`), then one line per agent: `- name | kind | pc | state | since HH:MM | detail`, then `unknown sources: ...` when a source is missing. A missing source reads unknown, never zero.
- `buffdeck-msg ctl agents json` — the raw `agents.json` (at, counts, agents, chart, unknown_sources).
- `buffdeck-msg ctl "show agents"` — open the AGENTS screen in the running app (`ok: view changed: HOME -> AGENTS`).
- `buffdeck-msg ctl agents` or `agents --json` — the P3 lane stats the board shows.

## Folded agent view in the app (2 January 2027)

The AGENTS screen in the ONE layout is now the folded agent view, built from
BuffDeck's own snapshot and doors (not the Python page on port 8797). It opens
from the rail, HOME's Agents link or `buffdeck-msg ctl "show agents"`.

- **Top to bottom**: result line when an action just ran; **Needs queue** with
the exact question, source, sender, `waited`, options / `Write reply` /
read-only reason; **Agents** summary with Working, Waiting, Stale, Off and
Unknown (all `Unknown` when no real observation exists, `Reading agents…`
before the first snapshot); then one card per PC in desk order (ASUS, AW,
Legion, others), each with one PC line and its agent rows.
- **Rows**: one row per agent with state pill, name, `kind · detail · since`,
right-side age or `last seen <since>` for stale rows, and the last line with
its source tag (`cli-chat`, `chat-title`, `lane-state`, `side-agent-log`, ...).
Desktop chats keep no message text: the row shows the detail in muted text.
- **Row detail**: click a row (or Enter) to open inline Name, Detail, Since,
State file, Last line and Job or file. Chat rows get the send box (`chat-send`
door, one confirm retry when `needs_confirm` is true); a running side agent
gets two-step `Stop…` → `Stop now` (`side_agents::stop`). Refusals show as
returned. Keys: `Esc` cancels confirm/composer or closes detail, `r` refreshes
now; rows refresh every 2 s while AGENTS is open.
- **Answers**: option buttons use `needs_answer_by_id`; `Write reply` appears
only when the item takes typed text; read-only items show why and no reply
path. The view never edits a source file.
- **Missing data**: no `agents.json` or no observations shows Unknown counts
and an unknown-sources line; a missing needs read shows `Reading questions…`;
a confirmed empty queue says `Nothing needs you`. Nothing is ever shown as 0
when its source is missing.
- **Debug open**: `BUFFDECK_DEV_AGENT_VIEW=1` starts a debug build on AGENTS.
Pictures: `docs/screens/agentview-fold/`.

## Start and stop side agents (`ctl agents start`, `ctl agents stop`)

- `buffdeck-msg ctl agents start <lane> <job-file>` — start one hidden side agent for a job file. The lane is a worker lane name: `kilo` (the free Kilo CLI lane) is the startable lane on this PC; it runs `kilo run --model kilo/kilo-auto/free <prompt>` with no window and no `--auto`, so the job cannot change files without approval. The job file is the same one `workers send` reads (JSON `title`/`folder`/`prompt`, or plain text: first line title, full text prompt). Answer: `ok: started kilo-1 · Kilo · "<job title>" · pid 1234 · hidden · side agents up: 0 -> 1 · log <path>`. One run per lane at a time: a lane that is busy gets `fail: lane Kilo is busy: side agent kilo-1 is up ("<title>") · stop it first: buffdeck-msg ctl agents stop kilo-1`. A freecode lane (`j-22`), a PC lane (`asus`), a Freebuff chat or an unknown name each get `fail: <reason>` and nothing is started. `agents start` is under a second.
- `buffdeck-msg ctl agents stop <name>` — stop one side agent by its run name (`kilo-1`), or by lane name when one run is up on that lane; it kills the runner and its CLI child and removes the run: `ok: stopped kilo-1 · kilo · "<job title>" · ran 12 s · pid 1234 stopped · side agents up: 1 -> 0`. A name that is not up: `fail: no side agent named kilo-1 is up · up now: none`; a run that already ended: `fail: side agent kilo-1 is not up: it already finished · up now: ...`. `agents stop` is under a second.
- **Rows and counts**: each run is one row in `agents.json`, kind `cli`, name `kilo-1`, `kilo-2` ...; while it is up the row is `working` with detail `side agent on Kilo · <job title>` and the counts line counts it once (the fixed `Kilo` CLI row steps aside while its runs are listed, so one run is never counted twice). When the CLI exits the row becomes `done` (exit 0) or `failed` (`exit <code>`, or `process gone` if the runner vanished); a stopped run is removed again. Runs live in `<loop>/side-agents.json`, logs in `<loop>/side-agents/<name>.log`; finished runs from an earlier day are dropped.
- The run is carried out by the same exe in runner mode (`buffdeck __side-run <spec>`): it starts the CLI hidden, sends stdout and stderr to the log, waits and writes the exit code and state back.

## Exact output format

`state` prints eight lines, always in this order (`-` when a value is
unknown):

```
app: running (pid 12345)
updated: 2026-12-27 10:00:00
view: one · home
project: misc2 (C:\Users\B1NDL\Projects\misc2)
selected: 002
running_now: 1 running · 0 waiting
needs_you: nothing waiting
next: BUILD (card 001)
```

`app` is `running (pid N)` when a live BuffDeck wrote `info.json`, else
`closed`. `updated` is the time of the last `state.md` write (the app writes
it on every poll tick; a heavy source scan can stretch one tick to a second
or two).

A drive command prints one result line:

```
- c-20261227-100501 | 2026-12-27 10:05:01 | ok: view changed: HOME -> BOARD · took 12 ms (live)
- c-20261227-100502 | 2026-12-27 10:05:02 | ok: already on BOARD (nothing changed) · took 9 ms (live)
```

- `ok: <what changed>` means the app did the command and read `state.md`
  back to confirm it.
- `ok: already ... (nothing changed)` means the command was already true.
- `fail: <plain reason>` means the app refused it (for example
  `card not found: 999`).
- The ` · took <N> ms (live)` tail is the app-side time on the live door.

When BuffDeck is not running, a UI command (`home`, `board`, `team`,
`settings`, `one`, `old`, `select`, `answer`) prints:

```
BuffDeck is not running. Nothing changed.
```

and writes nothing to the loop folder.

Exit codes: `0` ok, `1` fail or not running, `2` usage error.

## Drive the app (needs BuffDeck running)

- `buffdeck-msg ctl board` (or `home`, `team`, `settings`, `needs`, `one`, `old`, or `"show agents"`) — open a screen.
- `buffdeck-msg ctl "ask what is next?"` — ask in the assistant panel; the answer is in the reply.
- `buffdeck-msg ctl needs` — list waiting NEEDS YOU items; `buffdeck-msg ctl answer <id> <choice>` answers one.
- `buffdeck-msg ctl workers list` — worker slots; `buffdeck-msg ctl workers send <slot> <job text|job file>` sends a job (no run started).

## Round trip check on the real app

The loop folder is the real one (`C:\Users\B1NDL\Work\loop`), BuffDeck is running
on the real home (`C:\Users\B1NDL\.config\buffdeck`). Each step is one ctl call
and each answer is normally under a second (the live door waits up to 3 s when
a tick source scan holds the UI thread).

1. `ctl help`, `ctl state --json`, `ctl agents list`, `ctl agents json` — read only, work with the app closed or running.
2. `ctl agents refresh` — first run writes `agents.json` (`ok: agents.json created ...` or `ok: agents.json updated · ...`); a re-run says `ok: nothing changed · ...`.
3. `ctl "show agents"` — `ok: view changed: <SCREEN> -> AGENTS · took <ms> ms (live)`; showing it again says `ok: already on AGENTS (nothing changed)`.
4. Write a small job file (`jobs/pong.md`: `Reply with the single word: pong`) and run `ctl agents start kilo jobs/pong.md` — `ok: started kilo-1 ... · side agents up: 0 -> 1 ...`.
5. `ctl agents refresh` and `ctl agents list` — a row `- kilo-1 | cli | ASUS | working | since HH:MM | side agent on Kilo · ...` and `working` up by one; on AGENTS the `kilo-1` row is up.
6. `ctl agents stop kilo-1` — `ok: stopped kilo-1 ... · side agents up: 1 -> 0`; `ctl agents refresh` shows the row gone and `working` back where it was. If the job already answered before the stop, the row is `done` and the stop says `fail: side agent kilo-1 is not up: it already finished ...` (start another small job to test the stop).
7. `ctl agents bogus` — `fail: unknown agents command: bogus (list, json, refresh, start, stop)`, exit 1.

## How the bridge works

1. The wrapper runs the `buffdeck` binary as a hidden CLI process. It opens
   one short TCP connection to the app's loopback control port
   (`127.0.0.1` only) with the token from
   `%USERPROFILE%\.config\buffdeck\ctl.env`. No window, no focus change.
2. `POST /ctl/buffy-command` pushes the command into the app's live door
   (`src/control/live.rs`). One foreground task in the app UI thread waits
   on that door and is woken at once.
3. The UI thread applies the command to the real window, verifies it in
   `state.md`, rewrites `state.md` + `info.json`, repaints, and sends the
   reply back on the same TCP connection. The whole round trip is one call
   and normally well under a second; there is no 15 s wait loop. The door
   waits up to 3 s for the app's answer, so a tick source scan that holds the
   UI thread for a second or two does not turn an applied command into a
   false `BuffDeck did not answer` failure.
4. If the control port is not reachable, the CLI runs the command on the
   loop folder directly. UI commands stop at the closed-app check above.

The app tick rewrites `state.md` every poll tick, so `buffy ctl state`
always shows the screen BuffDeck is on, even after a human click.

## How Buffy drives it

```sh
buffy ctl state                 # see app, view, project, card, running, next
buffy ctl home                  # go to HOME; prints what changed or no change
buffy ctl board                 # go to BOARD
buffy ctl select 002            # select card 002 on BOARD
buffy ctl state                 # confirm the new view and selected card
```

Read the result line. Do not sleep or poll: the answer is in the same call.
If the first line is `BuffDeck is not running. Nothing changed.`, tell
Alexandra the app must be open and stop.

## Files

- `C:\Users\B1NDL\Work\loop\state.md` - state written by the app each tick.
- `C:\Users\B1NDL\Work\loop\info.json` - JSON snapshot (`state --json`).
- `C:\Users\B1NDL\Work\loop\commands.md` / `results.md` - append-only log of
  commands and results.
- `src/buffy_ctl.rs` - command parsing, CLI and live-door client.
- `src/control/live.rs` - the in-app live door.
- `src/app/tick/buffy.rs` - the UI-thread handler and `state.md` writer.
- `src/control/helper.rs` - installs the `buffy` and `buffdeck-msg` wrappers.
