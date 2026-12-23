# Repo compare: rs-rdm vs rs-sdk

Date: 2026-12-23. Card: repo-compare.

## 1. Where is rs-rdm?

**Not found on this PC.** I looked in these places and found no folder or repo
named `rs-rdm` (or any RuneScape repo other than `rs-sdk`):

- `C:/projects` (only `MusicTabRadar`, `_template`, `buffy`, `contrib`, `map`, `tools`)
- `C:/projects/contrib` (`ARTEX`, `bufferx`, `rust-anything`, `steam_api`)
- `C:/Project` (same folder as `C:/projects` on Windows — old project folder)
- `C:/Users/B1NDL` (top level, `Projects`, `Work`, `Documents`, `Desktop`, `OneDrive`, `Downloads`)
- `C:/Users/B1NDL/.config` and every git repo under
  `C:/Users/B1NDL/.config/freebuff-desktop/local-projects/*` (I checked every
  `git remote get-url origin`; the only RuneScape repo is
  `rs-sdk -> https://github.com/MaxBittker/rs-sdk.git`)
- `C:/projects/map/INDEX.md`, `C:/projects/INVENTORY.md`, the `a2a` mailbox
  (`C:/Users/B1NDL/agent2agent/messages`, `notes`)
- GitHub: `Bindles` has no repo named `rs-rdm`; `gh search repos rs-rdm` and
  `gh search code rs-rdm` show no such project; `MaxBittker/rs-rdm` does not exist.

Commands used: `ls`, `find ... -iname "*rdm*"`, `grep -ril`, `gh api users/Bindles/repos`,
`gh search repos`, `gh repo view`.

**So this file only covers rs-sdk.** If rs-rdm is on another PC, another
account, or a private repo, point me at it and I will add the compare.

## 2. rs-sdk: where and what

Path: `C:/Users/B1NDL/.config/freebuff-desktop/local-projects/747770a6-e83f-441d-a2c5-3c4c71a3bfd2/rs-sdk`
Remote: origin `https://github.com/MaxBittker/rs-sdk.git`, fork
`https://github.com/Bindles/rs-sdk.git`, branch `fix/good-first-issues` (HEAD `a99beed`).
The local clone is shallow: 5 commits on the branch, 9 commits across all
branches (`main` `5995c8f`), so git history here cannot show where the idea
started.

rs-sdk is Max Bittker's "Research-oriented starter kit for runescape-style
bots, including a typescript sdk, agent documentation and bindings, and a
server emulator" (README.md). It is a fork of the LostCity 2004scape
server/client. It runs a local game server, a web game client (`botclient`),
a headless `lite` client, and a WebSocket gateway that connects a bot to a
client.

## 3. What the rs-sdk interface gives an agent

| Part | What it gives the agent | Evidence |
| --- | --- | --- |
| MCP tools | Only 4 tools: `execute_code(bot_name, code, args, world, script)`, `list_bots`, `disconnect_bot`, `get_market`. The big power is `execute_code`: run TypeScript with `bot` and `sdk` as globals. | `mcp/README.md`, `mcp/server.ts` lines 100-160 |
| Two-layer actions | `sdk.send*` = low-level, returns when the browser client accepted the packet. `bot.*` = high-level ("porcelain"), waits until it sees the effect (XP, inventory, dialog, position). Example: `bot.chopTree()` waits for logs. | `sdk/README.md` "Two-Layer API", `sdk/API.md` "Execution model" |
| State view | One JSON state snapshot: `sdk.getState()` -> player, position, skills, inventory, equipment, dialog, modal, nearby NPCs/locs/items, messages, `opFeedback.opRejectedCount`. `getStateAge()` tells how fresh it is. `waitForCondition(pred)`, `waitForTicks(n)`. | `CLAUDE.md` "State Access", `sdk/API.md` § Result and state types |
| State size control | `execute_code` has `world: "brief" | "full" | "none"` so a loop call can skip state. Nearby lists are always `{total, items}` and capped, so the shape is stable. | `mcp/README.md` |
| One call, one result | `execute_code` returns `{ok, result, logs, error:{kind,message}, elapsedMs, world}`. `error.kind` is one of `exception`, `timeout`, `superseded`, `cancelled`, `not_connected`, `invalid_input`, `unserializable_result`. | `mcp/README.md` |
| Safety of control | One bot runs one execution at a time; a new call cancels the old one (`superseded`). A read-only `observe` mode can read state and send chat but never takes control of the bot. Timeouts stop further waits and action packets. Credentials are redacted from logs and results. | `mcp/README.md`, `CLAUDE.md` "Chatting Without Taking Control", `sdk/redact.ts` |
| Feedback and proof | Agents are told: a `send*` success only means the client wrote bytes. The server can silently drop an action. Check `opFeedback.opRejectedCount` and gate loops on an observed effect, not on a timer. `bot.*` returns `{success, reason/message}`. | `sdk/learnings/README.md`, `CLAUDE.md` "Everything succeeds and nothing happens" |
| Limits and small steps | Start with 10 s scripts, then 30 s, then 5 min. "Fail fast and start simple." Actions have timeouts (default 30 s, `walkTo` 120 s), refusal on stale state, abort on death. | `CLAUDE.md` "Script Duration Guidelines", `sdk/API.md` |
| Docs written for agents | `CLAUDE.md` (symlinked as `AGENTS.md`) is the agent guide: setup, tools, quick reference, silent failure modes, troubleshooting. `sdk/API.md` is 1,114 lines, auto-generated from source, and CI fails if it drifts. `sdk/MARKET.md`, `mcp/README.md`. | `CLAUDE.md`, `sdk/API.md` line 3, root README "Development checks" |
| Learned knowledge | `learnings/` has 14 short guides (banking, walking, combat, fishing, mining, ...) with copyable snippets. `wiki/` is a generated game database: 1,692 items, 956 NPCs, plus skills, shops, quests. | `learnings/`, `wiki/` |
| Self-reporting bugs | `bun sdk/bug-report.ts "text"` files an SDK bug report with one command, no auth, so the agent reports and keeps going. | `sdk/README.md` "Reporting SDK Bugs" |
| Observability and bench | `sdk/cli.ts <user> <pass>` dumps world state as text; `sdk/chat.ts --watch` tails chat. `server/webclient/src/lite/bench.ts` and `bench-browser.ts` exist. The public leaderboard ranks bots by highest total level per lowest playtime; a separate `rs-bench` repo compares models. | `sdk/README.md`, root README, `server/webclient/src/lite/` |
| Eval rules | Demo server tweaks make bot testing easier: faster XP curve, infinite run energy, no random events, adjustable tick rate (`NODE_TICKRATE`, or `::speed` in game). | root README "Gameplay Modifications", "Running the server locally" |

## 4. Where rs-rdm would differ

I cannot say, because rs-rdm was not found. If the user means a different
local repo name (for example a RuneScape bot project under a different name),
I did not find it under the names `rdm`, `rune`, or `rs-` in the places above.

## 5. Where the idea came from

- rs-sdk README states its own goal directly: a test environment for
  "goal-directed program synthesis techniques (Ralph loops, etc)" and for
  research into agent collaboration and competition. It points to the talk
  speaker's bench repo `https://github.com/MaxBittker/rs-bench` for model
  comparisons. So the "interface for agents" is the author's own point of
  departure, not copied from another repo.
- The server is a fork of LostCity (2004scape). The `sdk/` and `mcp/` layers
  and the agent docs (`CLAUDE.md`, `learnings/`, `wiki/`) are rs-sdk additions.
- Local git history (shallow, 9 commits) does not show the early commits that
  added MCP or the SDK. The public repo history online would be needed for that.

## 6. Lessons for Buffy's interface

1. **One tool, a big surface.** rs-sdk gives agents only 4 MCP tools, and
   almost all power sits in `execute_code`. For Buffy, a few simple verbs
   that return the full result beat many narrow endpoints.
2. **Two layers: raw and "porcelain".** Raw calls say what was dispatched;
   high-level calls wait until the effect is seen. Buffy needs both, and must
   know which one it is calling.
3. **Proof, not timers.** Every result should say whether the effect was
   observed. Loops should wait on a change, not on `sleep`.
4. **Silent failures are the main trap.** rs-sdk documents two: the client
   drops the action (`cant_reach`) and the server discards it. Buffy's
   current `wake.py` has the same class of trap: text in the box does not
   prove the turn started. The interface should expose a reject counter and a
   state-age value.
5. **State size and shape are options.** `brief` / `full` / `none` with stable
   shapes makes fast loops cheap.
6. **One owner at a time, read-only observers.** `control` vs `observe` mode
   maps directly to Buffy and Nick sharing Freebuff: Buffy should usually be
   an observer, and take control only by an explicit lease.
7. **Docs, snippets, and a database for agents.** `CLAUDE.md`, generated
   `API.md`, `learnings/`, and `wiki/` give the agent what it needs without
   guessing. Buffy needs the same: one guide, one command reference, and
   small "how to" notes.
8. **A one-command bug report** lets the agent log a tool gap and keep going.
9. **Eval by outcome.** The leaderboard measures the goal (level per playtime),
   not clicks. Buffy's interface should report finished jobs and time spent,
   so we can measure if it really gets faster.
