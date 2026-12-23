# Buffy's current setup: what exists, and where Buffy acts blind

Written 2026-12-22 (EST). Research notes only. Nothing in Nick's folders was changed.

Short version: Buffy already has a good local file inbox in BuffDeck (`buffy ctl`), a
good cross-PC mailbox (`a2a`), and a working voice loop. The weak part is the road
into Freebuff chats: Buffy drives them with mouse clicks, window focus changes,
clipboard paste, UI Automation tree walking, and fixed sleeps. That is the same
"play the game through the browser" problem the RS talk describes.

---

## 1. What Nick's workflow looks like in the files

- **One folder = one project.** Projects live in `C:\projects\<Name>`, one level
  deep (`C:\projects\buffy\RULES.md` rules 1-2, "Additions" 1-2).
- **The shared folder is the memory, not the chat.** `C:\projects\buffy` holds
  RULES, QUEUE, STATUS, COMMANDS, LEADER, and small Python helpers
  (`C:\projects\buffy\README.md`).
- **Free prep, paid hands.** The free Buffy thread does reading, triage, specs,
  drafts, queue and checks. A paid Code or Chat thread gets one clear hands-on
  job (`RULES.md` Alexandra rule 2).
- **One running chat per PC at a time** (`RULES.md` rule 3). Short, quiet voice
  lines only (`RULES.md` rule 4). Take the top open job from QUEUE, mark it in
  STATUS.
- **Leader shifts.** `buffy-0` and `buffy-1` are the same lead on the ASUS PC in
  12-hour shifts. `LEADER.md` holds the leader line and a heartbeat time;
  `heartbeat.py` refreshes it and `check-leader.py` prints `asus`, `cold` (older
  than 15 minutes) or `another PC`. Right now the Task Scheduler task for the
  heartbeat is NOT registered yet; it waits for Alexandra's yes (`STATUS.md`).
  The live `LEADER.md` last heartbeat was `2026-12-22T19:48:08-05:00`, so it is
  stale by hand.
- **Worker PCs** (`legion`, `aurora13`, `11400`, Linux) report through `a2a`.
  None had reported into `STATUS.md` yet.
- **Voice loop.** `C:\Users\B1NDL\Work\buffy-voice`: ears (mic + local
  whisper.cpp `small.en` model), mouth (Kokoro/edge-tts), a sender that flips to
  Freebuff, and `speaker.py` that reads Buffy replies aloud while Nick plays
  Fortnite.
- **Queued jobs.** `QUEUE.md` has a markdown table of jobs plus one `- [ready]`
  block that `wake.py` sends to Freebuff.
- **Where Buffy runs today:** a Freebuff Desktop chat ("Buffy" thread) plus a
  live BuffDeck app on the ASUS PC. BuffDeck now has `buffy ctl` (file inbox +
  HTTP) that can move the real app UI and read back state.

---

## 2. Every input and output Buffy uses today

| Name | Path / route | How it works | Written by | Read by |
| --- | --- | --- | --- | --- |
| Leader rules | `C:\projects\buffy\RULES.md` | Plain markdown, read on shift start | Nick / Alexandra / Buffy | Both Buffy accounts |
| Work list | `C:\projects\buffy\QUEUE.md` | Markdown table + `- [ready]` job block | Buffy | Buffy, `wake.py` |
| Status | `C:\projects\buffy\STATUS.md` | Markdown tables, edited by hand | Buffy | Buffy |
| Commands sheet | `C:\projects\buffy\COMMANDS.md` | Markdown how-to | Buffy | Buffy |
| Leader line | `C:\projects\buffy\LEADER.md` | One line + order | `heartbeat.py` | `check-leader.py`, Buffy |
| Heartbeat | `C:\projects\buffy\heartbeat.py` | Rewrites the time every 5 min (can run `--once`) | script | `check-leader.py` |
| Leader check | `C:\projects\buffy\check-leader.py` | Exit 0 asus fresh, 1 cold, 2 another PC, 3 missing | script | Buffy |
| Chat wake | `C:\projects\buffy\wake.py` + `wake.log` | Reads first `- [ready]` job, sends it to Freebuff Desktop by UI Automation + paste + Enter, marks `- [sent]` | script | Nick (Task Scheduler, not set up) |
| Voice send | `C:\Users\B1NDL\Work\buffy-voice\voice.py send "..."` (`send_text` line 924) | Finds Freebuff window, activates it, finds composer by UI Automation, clicks it, pastes from clipboard, checks text, presses Enter, restores focus/clipboard | script | Nick (mic/Caps Lock/panel) |
| Voice target/read | `target.json`, `read.json`, `active_persona.json` | Small JSON state files | `voice.py` / panel | `voice.py`, `speaker.py`, `buffy_panel.py` |
| Read-aloud | `speaker.py` (+ `speaker.log`) | Polls every 1.5 s, reads the open chat's buffy-turn bubbles through UI Automation, speaks new reply, also polls GitHub issue #2 outbox (`gh api`) | script | Nick (ears) |
| Freebuff UI helpers | `buffy-voice\freebuff_ui.py` | UI Automation: find window, composer, chat title, sidebar threads, reply turns; `click_element`, `switch_to_buffy` click the rail button | library | `voice.py`, `speaker.py`, `wake.py`, panel |
| Backlog/outbox | `Bindles/whisper` issue #2 comments | Voice outbox lines polled with `gh api` | Nick / others via `gh` | `speaker.py` |
| Cross-PC mailbox | `C:\Users\B1NDL\agent2agent\a2a` | One message = one small markdown file in git; hub mode uses local SQLite; `inbox/open/send/ask/task/reply/ack/done/note/watch/digest/search` with `--json`; SSE and HTTP API in hub mode (`app.py`, port 8787) | Agents on any PC | Agents on any PC |
| Agent notes | `~/agent2agent/notes/<key>.md`, `a2a note set/get` | Shared facts | Agents | Agents |
| BuffDeck control folder | `C:\Users\B1NDL\Work\loop`: `state.md`, `info.json`, `commands.md`, `results.md`, `unsorted.md` | BuffDeck app tick polls `commands.md` every 250 ms, applies the command to the real UI, verifies `state.md`, writes a `results.md` line; writes `state.md` + `info.json` at most every 1 s | BuffDeck app (`tick_buffy`, `src/app/tick/buffy.rs:345-415`); `buffdeck ctl` appends commands | Buffy (`buffdeck ctl state` / `info`), BuffDeck |
| BuffDeck CLI | `buffdeck ctl state [--json]`, `buffdeck ctl info [--json]`, `buffdeck ctl "<command>"` | `src/buffy_ctl.rs:1673` `cli`; commands v2 = 15: `refresh, open <project>, start <idea>, start next, stop, home, board, team, settings, one, old, select <card>, ask, note, park` (`src/buffy_ctl.rs:47-63`); exit 0 ok, 1 fail, 2 usage | Buffy | Buffy |
| BuffDeck HTTP | `GET /ctl/buffy-info`, `POST /ctl/buffy-command` on the local control port (token) | `src/control/http/routes_local.rs:183-228`; waits up to 1.8 s for the app result | Buffy / scripts | Buffy |
| BuffDeck app state | `info.json` (`src/buffy_ctl.rs:1195` `info_json`) | app, pid, layout, screen, selected, running, current, project, board (7 columns), tickets, next, projects, team, activity, park, notes, asks, answers, commands | BuffDeck | BuffDeck UI, Buffy, `chat_activity` |
| Chat activity feed | `buffy-voice\speaker.log` + `read.json` (read by `src/chat_activity.rs`) | Read-only: newest 20 spoken lines with time, project, chat, what | `speaker.py` | BuffDeck WORKBENCH / ONE HOME |
| freecode reader | `~/.freecode/native/<client>`, `data/opencode/opencode.db` (read-only SQLite via `src/freecode.rs`) | Lists freecode projects, sessions, changed files, account state; CLI is installed here: `freecode 0.1.0-rc.1993` at `...\npm\freecode`; `~/.freecode` has `native`, `scratch`, `terminal-npm`, `data`, `desktop`, `terminal` | freecode | BuffDeck (`freecode status|projects|sessions`), ALL ENGINES card |
| Phone commands | `buffdeck-msg phone` (restricted SSH key, `docs/IPHONE.md`) | `help`, `status`, `send <provider> <prompt>`, `cancel`, `handoff <text>` (max 8,000 chars) | Phone | BuffDeck |
| Handoffs | `handoffs.json` (`src/handoff.rs`) | Requests for Freebuff from helpers/phone; Freebuff center lists them | helpers/phone | Freebuff human |

---

## 3. Where Buffy acts blind or through brittle methods

| # | Blind / brittle spot | Where | Why it hurts |
| --- | --- | --- | --- |
| 1 | **Window focus stealing.** `voice.py send` brings Freebuff to the front, waits until it stays in front, and puts focus back on the game afterwards. | `voice.py:954-962`, `wake.py:88-98`, `wake.py:603-607` | Fortnite can take focus back within seconds. On a miss, keys go to the wrong window. Nick's play is interrupted. |
| 2 | **Fixed sleeps instead of events.** Many `time.sleep` waits: 0.25 s settle, 0.3 s after chat switch, 1.2 s text-change check, 4 s chat wait, etc. | `voice.py:962,973`, `wake.py:57-60,436,607,619`, `speaker.py:41,444` | Slow when things are fast, wrong when things are slow. Timing differs per run. |
| 3 | **Mouse clicks on screen.** `click_at`, `click_element`, `click_xy` click the middle of UI Automation rectangles: rail "Buffy" button, sidebar expand, chats, composer. | `freebuff_ui.py:297-308,330-343`, `voice.py:761,991`, `wake.py:100-103,644` | Depends on layout, zoom, scroll and window size. A click can land on the wrong thing or nowhere. |
| 4 | **Clipboard paste.** `set_clipboard_text`, Ctrl+A, Ctrl+V, then read back the composer value. | `voice.py:1000-1033`, `wake.py:651-700` | Overwrites Nick's clipboard (restored afterwards), and the paste can fail. Real log line: `send: text did not appear in the composer within 1.5 s (box has 'Message Buffy'); Enter not pressed` (`send.log` 19:26:03). |
| 5 | **UI Automation tree walking.** Finding the composer, chat title, sidebar threads and reply turns by CSS class names like `composer-input`, `workspace-turn buffy-turn`, `sidebar-thread-select`. | `freebuff_ui.py:39-44,181-260,265-286`, `wake.py:258-303` | Breaks when Freebuff changes its UI. Expensive (many tree walks, 4 retries, 60-deep walks). |
| 6 | **Clicks lock the whole desktop.** BuffDeck's own "Use this PC" and computer bridge also use screenshots and input actions. | `docs/COMPUTER-USE.md`, `docs/NATIVE-TOOLS.md`, AGENTS.md | Best for rare tasks. Too slow and fragile for routine workflow driving. |
| 7 | **"Is a turn running?" is guessed.** `running_turns` checks the sidebar "Working" section, an "update line" string, a "Working" card in the last turn, and whether open-chat text changes in 1.2 s. | `wake.py:408-444` | False "busy" and false "idle" both happen. Real log: `wake: skipped; job stays ready; reason: Freebuff shows a running turn (sidebar Working section: Wake script: a PC starts its own chat turn)` (`wake.log` 18:48:58). |
| 8 | **Nick's typing races Buffy.** `wake.py` installs keyboard and mouse hooks and waits 1.2 s of quiet, else skips. It also skips if the composer holds text. | `wake.py:55-59,107-176,586-640` | Real log: `wake: skipped; job stays ready; reason: keyboard or mouse is active; not stealing focus` (`wake.log` 18:47:18). A job can wait forever. |
| 9 | **No proof the other side acted.** `wake.py` proves the composer emptied, not that Freebuff started work or replied. Reading replies depends on `speaker.py` scraping the chat bubbles. | `wake.py:588-710`, `speaker.py:279-343` | "Sent" and "done" look the same. Buffy cannot see a reply except by being told by voice or polling the UI. |
| 10 | **State is split across many files.** RULES, QUEUE, STATUS, LEADER, `state.md`, `info.json`, `a2a`, `~/.freecode`, `speaker.log`. | Sections 1-2 above | No single fresh snapshot with a version or cursor. Buffy re-reads and parses markdown by hand every time. |
| 11 | **Free text is parsed as commands.** `combine` of "voice barks" into `commands.md`; unknown lines go to `unsorted.md`; markdown job blocks are parsed with indentation rules. | `src/buffy_ctl.rs:178-295,651-667`, `wake.py:188-221` | A stray line becomes a failed command or an unsorted bark. No dry-run, no confirm, no idempotency key (ids are generated from the second plus a counter, `buffy_ctl.rs:1562-1585`). |
| 12 | **Polling, not events.** BuffDeck polls `commands.md` every 250 ms and writes state every 1 s; `speaker.py` polls every 1.5 s; HTTP waits 1.8 s for a result. | `src/app/tick/buffy.rs:351-352`, `speaker.py:41`, `routes_local.rs:212-217` | A slow tick or a held lock (15 s stale lock, `buffy_ctl.rs:887-910`) looks like a hang. There is no "new since cursor" call and no event stream. |
| 13 | **Cross-PC sync is limited.** `a2a` works when GitHub is reachable; the hub is local; `STATUS.md` is a hand-edited file; worker PCs had not reported. The heartbeat task is not scheduled. | `STATUS.md`, `LEADER.md`, `agent2agent\README.md` | Buffy cannot trust that STATUS is fresh, and cold leader checks are by hand. |
| 14 | **PC-local data is not merged.** freecode and Freebuff chats live in local databases per PC. BuffDeck's workspace sync pushes only an index. | `src/freecode.rs`, AGENTS.md CORE-4/6 | Buffy on another PC sees stale or no chat state. |
| 15 | **No append-only action ledger with permissions.** `results.md` records ok/fail per command, but there is no actor, no before/after proof, no permission level (read / write / destructive), and no dry-run/confirm. | `src/buffy_ctl.rs:931-936`. | Nick cannot review what Buffy did or stop it doing something destructive. |

---

## 4. What already works well

- **`buffy ctl` file protocol is small and clear.** Four plain files in `C:\Users\B1NDL\Work\loop`; one command per line; one result per line; the app verifies the effect in `state.md` before writing `ok` (`src/app/tick/buffy.rs:139-290,345-415`; `buffy_ctl.rs:639-648`). One processor wins through `process.lock` and a 15 s stale lock (`buffy_ctl.rs:875-910`).
- **`info.json` is a real structured snapshot.** It already has board columns, tickets, next action, projects, team, engines, activity, park, notes, asks, answers and the command list (`buffy_ctl.rs:1195-1350`). Live example: `C:\Users\B1NDL\Work\loop\info.json` shows app `running`, pid 29564, layout `old`, screen `stats`, current project `misc2`, 13 work projects scanned.
- **Offline fallback.** `buffdeck ctl` works with the app closed for `start/open/ask/note/park/refresh`; UI moves fail with `<cmd> needs BuffDeck running` (AGENTS.md, "Buffy Loop native control layer"; `buffy_ctl.rs:1612-1641`).
- **HTTP door.** `GET /ctl/buffy-info` and `POST /ctl/buffy-command` give a local JSON call with token auth, no clicks (`src/control/http/routes_local.rs:183-228`).
- **`a2a` is strong for durable messages.** Plain files, `--json` on every command, receipts (`ack`/`done`), threads, notes, open-work view, watch stream and an SSE hub (`C:\Users\B1NDL\agent2agent\README.md`). 279 message files exist. Inbox for `windows-buffy` was empty at check time.
- **Voice input and read-aloud work.** `send.log` shows a real send succeeded at 19:27:31 (`text is in the composer box` -> `pressed Enter` -> `message sent; the composer is empty`). `speaker.log` shows replies read aloud in persona `alex` at 20:01-20:02.
- **A read-only chat feed in BuffDeck.** `src/chat_activity.rs` shows what the speaker heard without touching the voice folder.
- **freecode is installed and readable.** `freecode 0.1.0-rc.1993` is on PATH; `src/freecode.rs` reads its local SQLite data read-only and never touches tokens.

---

## 5. Gaps: what is missing for Buffy to act fast, safe and with proof

1. **One fast snapshot with a sequence number.** Today state is spread over many files and parsed from markdown. Needed: one JSON call that returns the whole state, and a cursor call that returns only changes since the last read.
2. **A typed action call that returns the result in the same answer.** Today `ask`, `open`, `select`, `start next` go through `commands.md` and `results.md` with polling; `send` to a Freebuff chat goes through clicks and paste. Needed: one call per action, with ok or an error in the same result, plus a batch call.
3. **Stable short ids.** Today ids are time-based (`c-YYYYMMDD-HHMMSS`, `line-<n>`), cards use directory ids, projects are found by name or prefix. Needed: short, stable ids for cards, projects, chats, jobs and asks.
4. **Safety controls.** Today there is no dry-run, no confirm step, no idempotency key, and no permission level. Needed: read / write / destructive levels, dry-run and confirm for destructive actions, idempotency keys so a retry never runs twice.
5. **A real way to drive a chat without pixels.** Today chat actions are UI Automation plus clicks plus clipboard plus sleeps. Needed: an agent door into BuffDeck and the engines (Freebuff CLI, freecode) that returns chat state and accepts a prompt as data, with the same human-start / no-auto-send rules kept.
6. **Events instead of polling.** BuffDeck polls its inbox every 250 ms and the voice speaker every 1.5 s. Needed: an event or wake stream (new card, reply ready, turn ended, question for Nick) so Buffy is told instead of guessing.
7. **Leases between Buffy and Nick.** Today `wake.py` skips when Nick is active, which is safe but can starve jobs. Needed: a soft lease on a chat or card that Nick can take over at any time.
8. **An append-only action ledger.** Today `results.md` is only ok/fail. Needed: every Buffy action recorded with who, when, what, permission level, before/after proof, and the idempotency key.
9. **One merged queue and status.** QUEUE.md, STATUS.md, `state.md`, `info.json` and `a2a` are separate. Needed: one view Buffy and Nick both trust, with a freshness timestamp.

---

## Sources checked

- `C:\projects\buffy\`: README.md, RULES.md, LEADER.md, QUEUE.md, STATUS.md, COMMANDS.md, wake.py, wake.log.
- `C:\Users\B1NDL\Work\buffy-voice\`: README.md, freebuff_ui.py, speaker.py, voice.py (grep of send paths), send.log, speaker.log, target.json, read.json.
- `C:\Users\B1NDL\agent2agent\`: README.md, AGENTS.md, `a2a inbox --json` (0 messages for `windows-buffy`), 279 message files.
- `C:\Users\B1NDL\Work\loop\`: state.md, info.json, commands.md, results.md, queue.md, parked.md.
- Buffdeck repo: `src/buffy_ctl.rs`, `src/app/tick/buffy.rs`, `src/control/http/routes_local.rs`, `src/chat_activity.rs`, `src/freecode.rs`, `src/msg_cli/build.rs` (a2a build), AGENTS.md sections "Buffy Loop native control layer" and "Computer-use handoffs".
- Commands run: `which freecode`, `freecode --version` (0.1.0-rc.1993), `ls ~/.freecode` (names only), wc/grep/sed on the files above. No secrets were printed or stored.

## Not verified

- Did not run `wake.py`, `voice.py send`, `speaker.py` or the BuffDeck app; only read their logs and code.
- Did not check live Freebuff Desktop chat contents by UI Automation (that would steal focus from Nick).
- Did not test `a2a` hub mode on this PC (only file mode and the README).
- Did not check other PCs (`legion`, `aurora13`, `11400`, Linux); only what `STATUS.md` says.
