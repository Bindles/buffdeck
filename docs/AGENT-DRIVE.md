# Drive BuffDeck from cold: the agent view and `ctl`

[Agent mail and project handoffs](FLEET-CORE.md) use `buffdeck ctl talk ask`, `inbox`, `reply` and `read`. Check only the relevant project at a handoff. No agent starts automatically.

Any Buffy can drive BuffDeck from cold with one entry point: `buffdeck-msg ctl`.
One action = one typed command. Each answer is one plain line: `ok: ...` or
`fail: <reason>` (exit 0 ok, 1 fail, 2 usage). Nothing is silent and a bad name
gets a plain reason. The same command twice changes nothing and says so.

## Read state (works with BuffDeck closed)

- `buffdeck-msg ctl state` — `state.md` in plain words: updated, loop, running, project, layout, screen, agents, unknown_sources, needs_you.
- `buffdeck-msg ctl state --json` — the same as JSON; it carries `agent_view`: counts, agents, chart, unknown_sources.
- `buffdeck-msg ctl help` — every command, one per line: command, works/needs, example, answer.

## The agent view (`agents.json` in the loop folder)

- `buffdeck-msg ctl agents refresh` — rebuild `agents.json` now; returns only after the file shows the new tick: `ok: agents.json updated · 12 -> 13 agents · added: ... · working 1 -> 2 · at <tick>`. A re-run with nothing new writes nothing: `ok: nothing changed · ...`.
- `buffdeck-msg ctl agents list` — the counts line (`2 working · 3 waiting · 3 blocked · 17 done today`), then one line per agent: `- name | kind | pc | state | since HH:MM | detail`, then `unknown sources: ...` when a source is missing. A missing source reads unknown, never zero.
- `buffdeck-msg ctl agents json` — the raw `agents.json` (at, counts, agents, chart, unknown_sources).
- `buffdeck-msg ctl "show agents"` — open the AGENTS screen in the running app (`ok: view changed: HOME -> AGENTS`).
- `buffdeck-msg ctl agents` or `agents --json` — the P3 lane stats the board shows.

## Start and stop side agents (`ctl agents start`, `ctl agents stop`)

- `buffdeck-msg ctl agents start <lane> <job-file>` — start one hidden side agent for a job file. The lane is a worker lane name: `kilo` (the free Kilo CLI lane) is the startable lane on this PC; it runs `kilo run --model kilo/kilo-auto/free <prompt>` with no window and no `--auto`, so the job cannot change files without approval. The job file is the same one `workers send` reads (JSON `title`/`folder`/`prompt`, or plain text: first line title, full text prompt). Answer: `ok: started kilo-1 · Kilo · "<job title>" · pid 1234 · hidden · side agents up: 0 -> 1 · log <path>`. One run per lane at a time: a lane that is busy gets `fail: lane Kilo is busy: side agent kilo-1 is up ("<title>") · stop it first: buffdeck-msg ctl agents stop kilo-1`. A freecode lane (`j-22`), a PC lane (`asus`), a Freebuff chat or an unknown name each get `fail: <reason>` and nothing is started. `agents start` is under a second.
- `buffdeck-msg ctl agents stop <name>` — stop one side agent by its run name (`kilo-1`), or by lane name when one run is up on that lane; it kills the runner and its CLI child and removes the run: `ok: stopped kilo-1 · kilo · "<job title>" · ran 12 s · pid 1234 stopped · side agents up: 1 -> 0`. A name that is not up: `fail: no side agent named kilo-1 is up · up now: none`; a run that already ended: `fail: side agent kilo-1 is not up: it already finished · up now: ...`. `agents stop` is under a second.
- **Rows and counts**: each run is one row in `agents.json`, kind `cli`, name `kilo-1`, `kilo-2` ...; while it is up the row is `working` with detail `side agent on Kilo · <job title>` and the counts line counts it once (the fixed `Kilo` CLI row steps aside while its runs are listed, so one run is never counted twice). When the CLI exits the row becomes `done` (exit 0) or `failed` (`exit <code>`, or `process gone` if the runner vanished); a stopped run is removed again. Runs live in `<loop>/side-agents.json`, logs in `<loop>/side-agents/<name>.log`; finished runs from an earlier day are dropped.
- The run is carried out by the same exe in runner mode (`buffdeck __side-run <spec>`): it starts the CLI hidden, sends stdout and stderr to the log, waits and writes the exit code and state back.

## Drive the app (needs BuffDeck running)

- `buffdeck-msg ctl board` (or `home`, `team`, `settings`, `needs`, `one`, `old`, or `"show agents"`) — open a screen.
- `buffdeck-msg ctl "ask what is next?"` — ask in the assistant panel; the answer is in the reply.
- `buffdeck-msg ctl needs` — list waiting NEEDS YOU items; `buffdeck-msg ctl answer <id> <choice>` answers one.
- `buffdeck-msg ctl workers list` — worker slots; `buffdeck-msg ctl workers send <slot> <job text|job file>` sends a job (no run started).

## Round trip check on the real app

The loop folder is the real one (`C:\Users\B1NDL\Work\loop`), BuffDeck is running
on the real home (`C:\Users\B1NDL\.config\buffdeck`). Each step is one ctl call
and each answer is under a second.

1. `ctl help`, `ctl state --json`, `ctl agents list`, `ctl agents json` — read only, work with the app closed or running.
2. `ctl agents refresh` — first run writes `agents.json` (`ok: agents.json created ...` or `ok: agents.json updated · ...`); a re-run says `ok: nothing changed · ...`.
3. `ctl "show agents"` — `ok: view changed: <SCREEN> -> AGENTS · took <ms> ms (live)`; showing it again says `ok: already on AGENTS (nothing changed)`.
4. Write a small job file (`jobs/pong.md`: `Reply with the single word: pong`) and run `ctl agents start kilo jobs/pong.md` — `ok: started kilo-1 ... · side agents up: 0 -> 1 ...`.
5. `ctl agents refresh` and `ctl agents list` — a row `- kilo-1 | cli | ASUS | working | since HH:MM | side agent on Kilo · ...` and `working` up by one; on AGENTS the `kilo-1` row is up.
6. `ctl agents stop kilo-1` — `ok: stopped kilo-1 ... · side agents up: 1 -> 0`; `ctl agents refresh` shows the row gone and `working` back where it was. If the job already answered before the stop, the row is `done` and the stop says `fail: side agent kilo-1 is not up: it already finished ...` (start another small job to test the stop).
7. `ctl agents bogus` — `fail: unknown agents command: bogus (list, json, refresh, start, stop)`, exit 1.
