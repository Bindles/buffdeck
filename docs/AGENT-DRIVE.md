# Agent drive: `buffy ctl <command>`

Date: 2026-12-27. One typed command door from Buffy's chat to the running
BuffDeck on the ASUS PC. One call sends one command, waits for the app's
answer, and prints it. No window opens and focus does not change.

## Entry point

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

## Commands

Read:

| Command | What it prints |
| --- | --- |
| `buffy ctl state` | One short block of current state (see below). |
| `buffy ctl state --json` | The full JSON snapshot (`info.json` shape). |
| `buffy ctl state --full` | The whole `state.md` file. |
| `buffy ctl info [--json]` | Plain summary of app, view, project, board, loop. |
| `buffy ctl help` | Usage and the full command list. |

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
it on every poll tick, about every 250 ms).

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
   and normally well under a second; there is no 15 s wait loop.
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
