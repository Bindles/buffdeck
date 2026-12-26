# Drive BuffDeck from cold: the agent view and `ctl`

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

## Drive the app (needs BuffDeck running)

- `buffdeck-msg ctl board` (or `home`, `team`, `settings`, `needs`, `one`, `old`, or `"show agents"`) — open a screen.
- `buffdeck-msg ctl "ask what is next?"` — ask in the assistant panel; the answer is in the reply.
- `buffdeck-msg ctl needs` — list waiting NEEDS YOU items; `buffdeck-msg ctl answer <id> <choice>` answers one.
- `buffdeck-msg ctl workers list` — worker slots; `buffdeck-msg ctl workers send <slot> <job text|job file>` sends a job (no run started).

## Round trip check (temp loop folder)

1. `agents refresh` writes `agents.json`; `state` shows `agents:` and `unknown_sources:`; `agents list` shows the counts line and rows from that file.
2. `"show agents"` switches the screen; state.md shows `screen: agents`; showing it again says `already on AGENTS (nothing changed)`.
3. `workers send <slot> <text>` writes the job file; `needs` lists the item; `answer <id> <choice>` clears it; a bad command gives `fail: <reason>`.
4. `state --json` shows `agent_view.counts`; `agents json` matches the file.
