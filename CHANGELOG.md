# Changelog

All notable changes to BuffDeck are listed in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
release tags use semantic versioning (`vX.Y.Z`).

## [Unreleased]

### Added

- **PD5 wave (parallel delivery, 2026-12-19):** closes the three PD4 limits. **Remote worker admin:** signed `POST /worker-list` and `POST /worker-cancel` are allowed in fleet, require agent/control trust (`messages` is 403), share a separate 30/min per-peer admin limiter, return at most the newest 20 jobs with 200-char text previews, and audit without prompt text; `POST /ctl/worker-list` and `POST /ctl/worker-cancel` accept an optional `peer`, sign the peer request, and preserve 403/429 errors; `buffdeck-msg worker status [--pc NAME]` and `worker cancel [--pc NAME] <id>` add remote status and pending-job cancel (options parse only before the positional; local behavior is unchanged without the app). **Mesh offline outbox:** when the sender app is closed, `mesh send` stores the note in a 0600 atomic `mesh-outbox.json` (max 100, duplicate event ids replace earlier entries, corrupt-file quarantine on read/write, cross-process `mesh-outbox.lock`) and prints `queued for LAN sync when BuffDeck starts`; the running app flushes the outbox before every bus pull (4 s background tick and `mesh sync`), removes an entry only when every paired peer accepts the signed `/bus` push (a paired peer with no current route keeps it), and keeps it when there are no paired peers or a push fails. **Narrow 420x800 hover cards:** `views_workbench.rs` extracts shared `wb_hover_card_el`; narrow `wb-nproj-*` chips use GPUI `on_hover`, `main_col` is relative, and the narrow overlay renders at top 96 with left/right 8 while hovered (wide stays top 146). Tests: 590 passed + 5 ignored (main, 595 total) and 10 helper; `link` e2e adds remote status, remote pending cancel, unsigned `/worker-list` + `/worker-cancel` 403 (four missing-signature checks), and offline send -> restart -> automatic 4 s tick flush -> clear; `workbench` e2e adds the 420x800 hover check and viewed `hover-420x800.png` (`docs/screenshots/workbench-hover-420x800.png`); focused `link` and `workbench` pass; full `./scripts/e2e.sh all` = `all 30 suites passed in 387.3s`. After the single audit pass: the outbox requires an acknowledgement from every paired peer (a route-less paired peer keeps the entry), uses the shared cross-process file lock, and quarantines corrupt JSON on read and write; the `link` outbox check waits for the automatic 4 s tick flush; `VPTR_W`/`VPTR_H` are local to the workbench suite; docs state event-id dedupe and that the narrow overlay covers the provider controls below the chip. **Limits:** remote list is bounded to the newest 20 jobs; remote admin needs both apps and agent/control trust; cancel applies to pending jobs only; the outbox needs every paired peer reachable to clear (`mesh sync` itself still only pulls); e2e covers one reachable peer (missing-route/dead-route/no-peer and concurrent enqueue are unit-tested); narrow hover is checked for a project chip only (narrow session rows and per-slot tooltips untested).
- **PD4 wave (parallel delivery, 2026-12-19):** four cards landed together. **LAN mesh sync + remote worker dispatch:** `agent_mesh::messages_for` excludes only this PC's own posts, so remote notes from another PC with the same alias stay visible; `POST /ctl/mesh-send` stores the note and pushes a signed `/bus` event to paired peers, `buffdeck-msg mesh send` tries the app endpoint first and falls back to local-only when the app is closed, `buffdeck-msg mesh sync [<peer>]` pulls on demand, and the app tick runs the existing 4 s peer bus sync. Signed `POST /worker-send` requires agent/control trust (`messages` is 403), allows 20 requests per peer per minute, and calls `worker_queue::enqueue` (Freebuff/Desktop/Reserved refusal, redaction, 8 KB one-line, queue caps unchanged); local `POST /ctl/worker-send` + `buffdeck-msg worker send --pc <peer> <target> <text>` dispatch from a running app and never fall back to a local job. Unsigned `/worker-send` and `/task-assign` return 403, `/settings` stays 404. **CODE preview OPEN IN BROWSER:** `preview::validate_browser_url` accepts loopback HTTP/HTTPS only; `browser_open_command` builds the system opener (Linux `xdg-open`, macOS `open`, Windows `rundll32.exe url.dll,FileProtocolHandler`, no shell); `open_in_browser` spawns detached with null stdio and a `BUFFDECK_PREVIEW_BROWSER` test override; the `code-preview-open` button hands the URL to the browser, shows a note, and logs `[code] preview open in browser ok=... url=... err=...`; embedded readable preview stays HTTP-only text and points HTTPS users to the browser button. **WB8b provider spike harness:** `scripts/provider-spikes.sh` checks documented binary candidates in fresh temp homes, runs only `--version` under `timeout 10s env -i` (temp HOME/XDG/TMPDIR, `TERM=dumb`), strips ANSI/control bytes from output, records absent CLIs and NOT RUN live status, supports `--out`/`--date`/`--force`, refuses overwrite/invalid dates, and writes dated Markdown with manual steps and the ignored `studio::tests::live_review` command; `docs/spikes/2026-12-19-provider-spikes.md` records OpenCode 1.19.6 and Kilo 7.10.0 found, Antigravity/Junie/Hermes missing, and Freebuff WSL launcher failing because `node` is missing. **WORKBENCH hover cards:** `workbench.rs` adds `HoverCard` + safe project/session card builders; `views_workbench.rs` uses GPUI `on_hover` on project/working/settled rows and shows `wb-hover-card` (title, path/project, `W n · S n`, status, details), clears stale hover, and logs `[workbench] hover: <kind> · <title>` / `hover: clear`. Tests: 585 passed + 5 ignored (main, 590 total) and 10 helper; focused `link`, `code`, `workbench` e2e pass; full `./scripts/e2e.sh all` = `all 30 suites passed in 387.3s`. After the single audit pass: `worker send` parses `--pc`/`-p` only before the target so prompt text keeps such words (unit test); `open_in_browser` reaps the opener child on a background thread and the CODE note says `Sent to your browser` (spawn success only, exit status not checked); the provider harness runs `env -i` in fresh temp homes, strips ANSI/control bytes, and states that `--version` is not sandboxed; the `login` e2e fallback fixture waits 1.5 s (was 300 ms, shorter than one app tick) and polls 15 s for its fallback URL to remove a full-run race. **Limits:** `worker status`/cancel stay local to the target PC; mesh send with the sender app closed stays local (no offline outbox; `mesh sync` only pulls); OPEN IN BROWSER is not an embedded webview, spawn success is not proof the browser opened, and it was exercised with a fake browser in WSL/Linux only (real Windows/macOS launch not run); the provider harness makes no network calls itself, and live provider login/quota/terms/pricing checks were not run; hover was checked on the wide 1280x720 workbench only (420x800 hover untested).
- **NX hardening wave (tasklist follow-up):** remote-aware adaptive brain sleep now uses the merged board (local tasks + cached remote tasks) for `tick_state`/`tick_gap_ms`, the away gap, and quiet-gap pull-in (`board_tick_state_merged`, unit-tested for remote pending/claimed/verifying/done cases). `autonomy::load_remote_file` now uses `TextCache` so repeated remote board reads skip the JSON parse while bytes are unchanged. `POST /ctl/task-board` now goes through `handle_task_board_http` with a control unit test for project/build/combined/history filters, default shape, wrong types, and malformed JSON; `autonomy` e2e adds combined filter and history-by-build checks. The VISUAL board filter/history UI is now exercised: `autonomy-mode` seeds an old e2e report, clicks `P · E2E`, views the 1280x720 screenshot (`FILTER` chips + `OLDER REPORTS · 24H+` pill), and pointer-clicks `ALL`, `B · OLD-SHIP`, `ALL`, `P · E2E`, and `CLEAR FILTER` with one-line sanitized `[autonomy] board filter:` log checks. Tests: 576 passed + 5 ignored (main) and 10 helper; focused `autonomy`, `autonomy-mode`, `brain` pass; full `./scripts/e2e.sh all` = `all 30 suites passed in 378.7s`. Docs and board status/counts refreshed; the bell `visual` target and CONFIG `AUTONOMY` switch remain unclicked, remote adaptive ticks are unit-tested without an e2e `remote_tasks.json` fixture, and WB8b live spikes, LAN mesh/job sync, webview/HTTPS preview, and R5 release steps stay open.
- **Autonomy polish wave (AM-B2, AM-B3, AM-B4 + caches):** closes the optional autonomy backlog. **AM-B2 notifications:** `EventKind::Autonomy`, `Settings.notify_autonomy` (default true), the CONFIG `AUTONOMY` switch, and `EventTarget::visual()` (bell click opens VISUAL) send one generic bell/desktop notice for a cap stop (`Auto-dispatch paused: <reason>`) or newly NEEDS YOU tasks (`Needs you: N task(s) need you.`), never task titles. NEEDS YOU arming is lazy on the first active autonomy/night tick, so old failures are not replayed; turning both modes off clears it. **AM-B3 adaptive sleep:** `BrainTickState`/`board_tick_state`/`adaptive_interval_ms` set away tick gaps to 4x base (capped at 4 h) when the local board is quiet, half base (100 ms floor) when verifying, and base when active; new active work pulls a quiet gap forward; `brain status` shows `tick gap: Ns (state)` and JSON adds `tick_state`/`tick_gap_ms`; the quota stop is unchanged. **AM-B4 board filters and history:** `BoardFilter` narrows the kanban board by exact project/build in the VISUAL card (`FILTER` chips with `ALL`/`CLEAR FILTER`) and in `buffdeck-msg task board [--json] [--project P] [--build ID] [--history]` and `POST /ctl/task-board`; `--history` (and the card's `OLDER REPORTS · 24H+` row) lists finished builds older than 24 h from head-only reads of `<home>/builds/*.md` (regular files, up to 200 per scan, newest 6 shown, filtered before limiting) with a directory-mtime cache. `task board` refuses missing/empty flag values. **Caches:** `goal_templates::load_from` caches the parsed list through `TextCache` while still re-reading file text. Tests: 575 passed + 5 ignored (main) and 10 helper; focused `autonomy`, `autonomy-mode`, `brain`, `code` e2e; full `./scripts/e2e.sh all` = `all 30 suites passed in 372.1s`. Limits: report cache assumes temp+rename report writes; the new filter chips and history row are not pointer-clicked or visually inspected in e2e.
- **Goal templates (AM-B1 / DP-B5):** saved short goals now prefill a build and its task list from the autonomy card, CLI, or CODE. `src/goal_templates.rs` stores `GoalTemplate { id, name, goal, tasks, created_at, updated_at }` in local `<home>/goal_templates.json` (0600, atomic temp+rename, process lock; max 50 templates, id <= 32 chars `[a-z0-9][a-z0-9_-]*`, name <= 60, goal <= 1,000, up to 12 task titles x 120 chars; whitespace collapsed, task titles de-duplicated case-insensitively, all text secret-redacted before the length checks so a saved template always reloads; missing/corrupt files read empty and invalid/duplicate entries are dropped; updates keep `created_at`, and new ids are refused at the cap while updates still work). `buffdeck-msg goal template list [--json]`, `save <id> [--name <label>] --goal "<text>" [--task "<title>"]...`, and `rm <id>` edit the file directly so they work with BuffDeck closed; `POST /ctl/goal-templates` exposes list, save/add/upsert/set, and rm/remove/delete. `buffdeck-msg autonomy goal <name> --template <id>` (goal optional, `--idea` overrides the template goal) and `POST /ctl/autonomy` with `template` create the project folder and build, then add each template task as a pending `stage:"build"` task tied to the build, folder, and project with detail `From goal template <name> (<id>)`, unique source `goal-template:<id>:<build>:<n>`, and `depends_on` set to the build's plan task so template work stays blocked until the plan is done and verified; a missing or bad template is refused before any folder exists. `build create --template <id>` and `handle_build_from_template` do the same in an existing folder (title defaults to the template name, project to the folder name). The VISUAL autonomy card adds a `GOAL TEMPLATES` row after `GOAL → PROJECT` (a button for every saved template fills the goal/project inputs, START FROM GOAL applies the template, CLEAR TEMPLATE drops the selection and stays visible with a `<id> MISSING` pill if that template was removed; an empty store shows the save command), and CODE → FILES adds a bottom `GOAL TEMPLATES` row when templates exist that starts a build with a plan task and the template tasks in the open folder (`code_goal_template_use`). `build create --template` refuses a missing, empty, or invalid id in the CLI. Seven new unit tests cover store validation/redaction including a redaction-before-limits disk round trip, save/update/remove/caps and mode 0600, corrupt/partial load, control save/list/apply/override/build-from-template/PLAN refusal plus template tasks blocked until the plan is done, the `/ctl/goal-templates` HTTP route, and CLI parsing; the `autonomy` e2e saves/lists/applies/updates/removes a template, runs `build create --template` in a second folder, checks plan-task dependencies and refusals plus mode 0600, `autonomy-mode` checks the card render, and the `code` e2e starts a template build from the open folder via `BUFFDECK_DEV_CODE_GOAL_TEMPLATE`, checks plan-task dependencies, and screenshots the row. Goal templates are local only and no trust, login, pairing, or remote settings path changed.
- **Multi-PC task board (AM9):** paired PCs now share one task board over signed `agent` trust, with the same WAITING / RUNNING / NEEDS YOU / DONE columns. `src/autonomy.rs` adds compact `TaskBoardEvent` / `RemoteTask` events on bus topic `task-board`, a 0600 `<home>/remote_tasks.json` cache (200 rows, 400 seen event ids), and `board_entries` / `board_snapshot_json` merge helpers. The event `home` must match the authenticated peer, a task id belongs to one home PC, the newest `updated_at` from the home PC wins, stale/duplicate events are no-ops, same-timestamp conflicts are refused, tombstones stop replay resurrection, and local tasks win a board id collision. `Control::sync_local_task_board` publishes changed tasks and tombstones with signed `/bus` push plus `/bus-pull` replay and cursors; side effects require `agent`/`control` trust (`messages` stays passive). `POST /ctl/task-board` and `buffdeck-msg task board [--json]` return the merged columns with each row's home PC, remote flag, worker `<PC>/<account>`, and active local + remote claims; the VISUAL autonomy card shows remote cards with a `HOME <PC>` pill, no local RETRY button, a `CLAIMS` row, a `FROM PEERS` count, and a throttled 4 s background sync. `buffdeck-msg task assign <id> <PC>/aN` sends a signed `POST /task-assign` to the task's home PC; both sides require `agent` trust, the receiver allows 10 assigns per peer per minute, the worker PC must be the home PC, and the home PC claims the task for a local account through existing `handle_task_claim` checks, with an audit log row. Unsigned `/task-assign` is 403 and no remote settings route was added; trust changes stay human-only. The home PC normalizes, redacts, and byte-caps every event field before serialization (`task_board_event_json`, 1900-byte cap, below the 2000-byte bus line), and `/bus` / `/bus-pull` parse and sanitize `task-board` JSON with `sanitize_task_board_text` instead of plain-text redaction over the JSON envelope, so long or secret-looking results and titles cannot corrupt or vanish from an event; malformed event JSON is refused (push) or skipped (pull). Duplicate `/bus` events re-run side effects under current trust, so an event stored while the peer was `messages` applies after the human upgrades it. Remote file claims are replayed from local `claims` bus events after restart and pulled before local claim checks (`handle_claim_from`, `handle_claims`). Five new unit tests cover duplicate/stale/conflict/wrong-home/one-home/local-wins/trust/rate-limit rules, long/secret event transport and redaction, duplicate replay after a trust upgrade, and claim replay after restart; the `link` e2e checks a task from both PCs in WAITING, a cross-PC claim + refusal, signed remote assign moving the task to RUNNING on both boards, and the signature/settings gates. Limits: remote rows are cache copies; ids are not home-prefixed; remote assign claims only a home-PC local worker (no remote chat launch, `task-result`, or offline assign outbox yet); remote claims are a memory cache rebuilt from `claims` bus events (pulled before local claims and replayed after restart).
- **Embedded local-only CODE preview (DP6, PD3):** CODE has a **PREVIEW** tab (`code-tab-preview`) with a target input (`codepreview`), **RELOAD** (`code-preview-reload`), a candidate row from local HTML files, `package.json` scripts, and common local ports, a status line, a clear error when the server is down, and a scrollable readable-text view. `src/preview.rs` accepts only loopback `http://127.0.0.1`, `localhost`, and `[::1]` URLs or local paths inside the project folder; it uses a raw `TcpStream` HTTP/1.1 GET with a 1.5 s overall deadline per request (connect, write, and the whole read), 256 KiB body cap, 32 KiB header cap, and loopback-only redirects (max 3); a 3xx response without a `Location` is an error. Local files over 512 KiB are cut to 512 KiB and marked truncated. Scripts/styles are stripped and common entities decoded. Remote hosts, credentials, HTTPS, non-local files, symlinks, skipped folders, and binary local files are refused; nothing is sent off the PC. There is no webview, so JavaScript, CSS layout, and images do not run. Six preview tests cover URL refusal/loopback acceptance, paths, redirects, no-location 3xx, total read deadline, HTML text, and candidates. `BUFFDECK_DEV_CODE_PREVIEW=<target-or-url>` loads the tab and logs `dev preview evidence:`; the `code` e2e serves a temp page on a loopback port (`HTTP 200`, `LocalPreview`) and checks a server-down launch (`Server is not running`).
- **Per-turn snapshots and UNDO TURN (DP7, PD3):** before a prompt is typed from CHAT or the prompt queue, `src/snapshots.rs` saves a capped snapshot of git-listed project files under `<home>/turn_snapshots/<turn-id>/` (manifest + blobs, 0600 files, atomic manifest; max 200 files, 2 MiB per file, 20 MiB stored including baseline and result data, 20 snapshots kept; up to 10,000 git-listed paths, 200 changed entries, and 400 skipped rows; larger projects skip snapshots with a note). Every capture stores all baseline paths, so a file skipped at capture (binary, oversized, conflicted, symlinked) is never misreported as created or removed by UNDO. It skips binary/non-UTF-8 files, symlinks, conflicted paths, and build folders; corrupt manifests are ignored without panic. When the turn ends, the CHAT view shows a TURN SNAPSHOT panel with changed files (`M`/`A`/`D`), skipped files, and **UNDO TURN** (`chat-undo-turn`). Undo restores modified/deleted files and removes created files only when the bytes on disk exactly match the turn result; files changed by hand (including a much larger replacement, checked by size before reading), binary, oversized, conflicted, or symlinked files are skipped and reported, not forced. A follow-up prompt sent while the CLI is still working keeps the active baseline instead of replacing it mid-turn. Restore is per-file atomic temp+rename and never runs `git reset`, `git checkout`, or `git clean`. Ten snapshot tests cover caps, skip rules, changed lists, inverse restore, manual-change refusal, skipped-baseline classification, changed/total result caps, bounded undo reads, mid-turn send policy, prune, corrupt input, and path safety. `BUFFDECK_DEV_CHAT_UNDO=1` exercises the real undo path in e2e: a fake turn edits two files, a manual edit to `b.txt` after the turn stays, and `a.txt` is restored.
- **Goal → project (AM10, PD3):** the VISUAL AUTONOMY card has a wrapping `GOAL → PROJECT` row (`autonomy-goal-name`, `autonomy-goal-text`, `autonomy-goal-start`) and `buffdeck-msg autonomy goal <name> --idea "<short goal>"` (aliases `--goal`, `--name`; also `POST /ctl/autonomy` with `{"action":"goal","name":"...","idea":"..."}`). It validates the name and short goal (max 1,000 chars, whitespace collapsed), creates a simple project folder under the chosen projects root through the `new-project` simple path with a `.projmap.json` entry, then starts an active build with its pending plan task through the existing build-create path. Bad names, traversal, existing folders, empty/too-long goals, and PLAN mode are refused; a missing projects root is created only when its own parent already exists, and no parent above the chosen root is created or followed through a symlink. Goal creation is single-flight per process, so concurrent requests for one name cannot both pass. If build creation fails, the just-created folder and map entry are rolled back. The action is synchronous so the CLI returns the folder/build/task ids, and logs `goal project: created ...` or `goal project failed: ...`. The `autonomy` e2e creates `goal-demo` under a temp projects root, checks the folder/map/build/plan task, and checks traversal and duplicate refusals.
- **Autonomy limits (AM6, PD2):** `buffdeck-msg autonomy limits [--parallel 1..4] [--daily 1..999]` (no args prints status) sets the maximum parallel workers (default 4) and daily dispatch cap (default 100). Reaching a cap sets a visible blocker in VISUAL OVERVIEW and `autonomy status` (`BLOCKED: WORKER CAP ...` / `DAILY CAP ...`), pauses automatic dispatch / RUN NOW / DISPATCH NEXT with one toast and one `limits stop:` log line, and resumes when the cap is raised or the local day rolls over. The durable local-day ledger is `<home>/autonomy_limits.json` (0600, corrupt reads as zero); explicit human `task dispatch` is not capped. The VISUAL card shows `LIMITS:` with inputs and SAVE LIMITS; settings keys are `autonomy_max_parallel` and `autonomy_daily_cap`; `POST /ctl/autonomy` accepts `limits`; tests cover caps, busiest-worker dedup, ledger day reset, and corrupt files; the `autonomy` e2e proves cap stop and resume to Kilo/OpenCode.
- **Safe CODE file editing (DP-B2, PD2):** the CODE FILES tab can edit and create plain-text files in the project folder. EDIT opens the selected UTF-8 regular file (up to 200 KiB) in a multiline editor with SAVE, CANCEL, and RELOAD DISK; save writes atomically only when the file on disk still matches the opened snapshot (external changes show a SAVE REFUSED message), and NEW FILE creates a new file without overwriting. Paths never leave the project folder; symlinks, binary files, and skipped build folders are refused, including case-insensitive aliases such as `.GIT` or `Target`. An `UNSAVED` pill marks a changed buffer, and switching files, creating a file, or changing/closing the folder is blocked until SAVE or CANCEL. Four tests cover load/save/create and guards; the `code` e2e saves README.md through the dev hook and takes `edit.png`.
- **Shortcut remapping (DP-B3, PD2):** CONFIG → ABOUT & SHORTCUTS shows each action that has a shortcut with its effective key, plus REMAP, RESET, and RESET ALL; REMAP captures the next key combination, refuses conflicts and invalid keys, and saves overrides to `<home>/keymap.json` (0600, atomic). Saving and reloading keeps a key takeover (for example `go-code=Ctrl+K` while `open-palette` moves to `Ctrl+Alt+P`), and RESET re-resolves the remaining overrides so two actions never share a key. The palette, shortcut sheet, and keyboard handling all read the effective keys; the startup hook `BUFFDECK_DEV_KEYMAP_REMAP="action=key"` exercises remap and conflict refusal in the `ui` e2e and saves a tall CONFIG `shortcuts.png`.
- **DECK launcher polish (DP-B4, PD2):** the DECK launcher lists RECENT PROJECTS from recent chats (existing project folders, max 5) with the git branch, a `WT` pill for linked worktrees, and a CODE button; pinned and recent chat rows and VISUAL OVERVIEW recent cards also get CODE buttons that open the folder in CODE. Workbench helper tests cover worktree detection (a linked worktree must have a `commondir` admin file, so submodules do not get the `WT` pill) and recent-project ordering; the `workbench` e2e seeds a linked worktree and recent chats, asserts the `dev launcher evidence:` log line (`recent_projects=2 worktrees=1` with both branches), then checks `launcher.png`.
- **Provider worker auto-dispatch and task routing (WB9 follow-up):** away/night/autonomy auto-dispatch and `buffdeck-msg task dispatch` route ready tasks to an idle enabled non-Freebuff worker slot (Heavy before Support; busy aliases skipped; explicit `--to <alias|heavy|support>` supported) through the worker queue when Freebuff automation is off or no idle signed-in Freebuff account exists. Freebuff still requires both acknowledgements and its brain loop is skipped while blocked; provider-only away and night start with Freebuff acks off. Provider tasks stay leased while their PTY is alive and explicit busy targets are refused. Focused e2e adds `worker-away` and `worker-night` checks with Freebuff acks off.
- **Scheduled autonomy hours (AM5, PF-W1):** `buffdeck-msg autonomy schedule 22:00 07:00` (and `schedule off`) stores a local-time window (overnight windows work) that starts AUTONOMOUS MODE when a signed-in brain account is available and stops it at window end. `autonomy status`, the status JSON (`schedule_on/start/end/in_window/next/next_at/owned`), and the VISUAL card show the window and next action; `POST /ctl/autonomy` accepts `{"action":"schedule","start":"22:00","end":"07:00"}`. Any manual off inside a window (STOP, brain/away/night off, brain chat close) suppresses the schedule until the window ends; clearing the schedule never stops a running mode; login and pairing are untouched.
- **Incognito chats (DP9, PF-W2):** DECK **NEW INCOGNITO** opens a tab marked `INCOGNITO` that is left out of recent chats, History, prompt queues, stats, Fleet/routes (`buffdeck-msg list`), Workbench tab lists, brain prompts, handoff targets, and the restore offer while it is open. Closing the tab drops BuffDeck's mark; the CLI's own chat files are unchanged and stay on disk (stated limit: they can appear in History again after the tab closes or the app restarts). The queue panel notes that incognito tabs have no queue, and the helper and VISUAL composer both refuse to queue into them.
- **CODE project-wide search (DP-B1, PF-W3):** the CODE FILES tab has a search row with hit counts, matching lines, and click-to-open; `code::search_tree` reuses the tree skip rules, skips symlinks, binary/non-UTF-8 files, and files over 1 MiB, and caps results at 100 files / 500 hits with a `CAPPED` pill; the cap counts matching files only and long-line previews keep the match visible.
- **Auto-recovery reviewer (AM7, RD-W1):** when a task uses all 3 tries, or a build fails its finalize, BuffDeck makes one capped recovery pass per task and per build per day: it writes a `recovery` memory note (`<home>/recovery.json`, 0600, atomic), reopens the task with fresh tries, and reactivates the build. The task board shows a **RECOVERED** pill and a cap hint; when the cap holds the task and build stay `failed`, and manual **RETRY** still works. A failed reopen releases its reservation, and a corrupt `recovery.json` is quarantined as `recovery.json.corrupt-<ms>`.
- **PLAN / BUILD mode guard (DP8, RD-W2):** the chat composer has a PLAN/BUILD switch. PLAN prefixes each prompt with a read-only instruction (`src/plan.rs`), shows a PLAN badge, notice, and `SEND PLAN` label, and blocks BuffDeck build writes and verify runs (build create/set/step, a2a build, build task writes, task next/dispatch) through an atomic control gate until you switch to BUILD. Plain tasks and lists still work. The DECK MESSAGE box and queue drain apply the chat's current PLAN prefix at send time (prompts queued in BUILD, including `/ctl/queue` entries, are wrapped when sent during PLAN), closing a chat clears its mode, and the gate unlocks when no chat or chat screen is shown. It is a rule-based guard, not a sandbox; the DECK queue composer pauses in PLAN, prompts queued in PLAN keep their prefix after a switch to BUILD, and chats start in BUILD.
- **Embedded shell terminal tabs (DP11, RD-W3):** CODE has a **TERMINAL** tab after MCP that opens a real `$SHELL` login shell in the project folder (`src/views_terminal.rs`), with shell chips, `+ NEW SHELL`, `COPY` of the visible screen text, `CLOSE`, scrollback, and an ended state. At most 4 live shells are kept; the least recently used unattached shell closes first. Shells run as your user, not in a sandbox, and stop on app shutdown or when the workspace folder is cleared. Wheel and PageUp/PageDown scrolling use the same direction as the DECK terminal, and selecting a shell resyncs its PTY size to the screen grid.
- **Workbench project details and mesh unread pill (RD-W4):** the selected WORKBENCH project shows `branch · age · computer` under its path (git branch from `.git/HEAD`, folder age, and the configured computer name or `this PC`), and a small violet `MESH n` pill shows in the sidebar FREEBUFF row and Freebuff center header when the local `freebuff` alias has unread mesh notes (peek-only, checked at most every 2 s). Project details are computed in `wb_poll` on selection change and at most every 2 s, not in the sidebar render path.
- **Parallel provider-worker delivery (PD-W1):** queued worker jobs for different non-Freebuff providers now launch and deliver in parallel in the same tick (`worker_queue::plan_tick`, one job per ready slot per tick), while each provider keeps its 1.8 s pacing and 1.5 s startup grace; Freebuff stays refused.
- **Autonomy digest (AM8):** STOP (or any mode end that clears an active mode) writes `<home>/brain/AUTONOMY.md` with mode state, runs, last action, board counts, blockers, and the next step. `buffdeck-msg autonomy status` shows `digest: <path>` and the VISUAL OVERVIEW card shows `DIGEST: <path>`.
- **MCP server manager (DP10):** the CODE screen has an **MCP** tab that lists `.agents/mcp.json` (project) and `<home>/mcp.json` (user, read-only) MCP servers with command, enabled state, and env variable names only; project servers can be added or removed after a confirm click. It never starts a server and never shows env values.
- **Packaging and installers (DP12):** `scripts/package.sh` builds `buffdeck-<version>-x86_64-linux.tar.gz` (+ `.sha256`), an optional `.deb` when `dpkg-deb` is installed, and a Windows zip from a supplied `.exe`. `docs/PACKAGING.md` documents the outputs and limits; CI checks package contents on Linux and Windows without publishing; `release.yml` stages the release archive with the script.
- **Computer-use handoffs for Freebuff (WB12):** hosted helpers, provider terminals, and the iPhone cannot use this PC, so they ask Freebuff. **Hand to Freebuff** on any ASK reply, `buffdeck-msg handoff send [--from NAME] <text>`, or the phone `handoff <text>` saves a request in `<home>/handoffs.json` (0600, locked, 8,000 chars, line breaks kept, control bytes stripped, secrets redacted, 32 open, corrupt-file quarantine). The Freebuff center lists them in **HANDOFFS · FOR FREEBUFF** with **Use in Freebuff** (opens VISUAL → CHAT for a live Freebuff tab and loads the text into the Freebuff chat composer; you press Enter), **Done**, and **Cancel**; the header shows handoff and provider-job counts and the sidebar FREEBUFF block shows waiting handoffs. `buffdeck-msg handoff status|done <id>|cancel <id>|clear` works from the CLI. Freebuff tabs stay human-started.
- **Computer-use alternatives record (WB12):** `docs/COMPUTER-USE.md` explains the one-place workflow and compares computer-use options (Open Interpreter is the best next candidate; UI-TARS Desktop, Agent S3, Browser Use, Cua, Midscene, and the paid Gemini/OpenAI/Claude computer-use APIs). None is wired yet.
- **Phone handoffs (WB12):** `buffdeck-msg phone` also accepts `handoff <text>` (max 8,000 chars; reply and status never echo the text) and `status` adds `N handoffs for Freebuff`.
- **Freebuff center workflow (WB11):** the default WORKBENCH Chat pane is the Freebuff center again (state card, **Open Freebuff CLI**, open Freebuff tabs that jump to DECK, **Ask hosted helper**). A **FREEBUFF** block at the top of the sidebar launches Freebuff; **PROVIDERS** rows focus enabled/running provider slots and show the pending worker count. The hosted Studio opens only under **ASK** as a text-only helper labeled **HELPER · NO COMPUTER USE**, with a **Freebuff** back button. Freebuff stays the center until another AI with real computer use is found (D20).
- **iPhone support (WB11):** `scripts/iphone-ssh-setup.sh` (`--print`, `--key`, `--uninstall`) installs one restricted `authorized_keys` line that can only run `buffdeck-msg phone`; `docs/IPHONE.md` covers sshd, WSL2 reachability, Shortcuts recipes and limits. `buffdeck-msg phone` adds `help`. `hosted/` gains a web manifest, 180/192/512 icons and safe-area CSS so it can be added to the iPhone Home Screen.
- **Hosted Studio (WB10, now the ASK helper):** nine agents (Ultra, Super, Lightning, Nano on Kilo AI Gateway free models; Qwen on AI Horde; Flint, Solar, Glyph, Liquid). Every Kilo prompt first checks the live catalog for explicit zero prompt/completion rates and the reply must come from the chosen model; Qwen polls an AI Horde text job. **Peer review** sends the draft to a second model. Prompts are capped at 16,000 characters and history stays in `<home>/studio.sqlite3`. A bounded **build queue** (max 24 queued, 12,000-char tasks) saves generated files under `<home>/builds/`. `buffdeck-msg ask-free <agent> <text>` calls the same helper from the CLI. The CODE preview adds **Add to draft** for text files. `hosted/` holds a small browser workbench with the same roster and Node tests (`node --test hosted/providers.test.mjs`). The NEON palette is refreshed (graphite/teal) and the WORKBENCH rail item is labeled **WORK**.
- **Phone command:** `buffdeck-msg phone` is an SSH forced command that reads `SSH_ORIGINAL_COMMAND` as data and accepts only `status`, `send <provider> <prompt>` and `cancel <id>`; prompts are never echoed in replies.
- **Removed in WB11:** the Free-only PTY guard (`check_provider_binary`). Real Freebuff CLI and provider CLI launches work again; the fair-use acknowledgement, 1 CLI + 1 Desktop hard cap, and the double-ack gate for automatic sends still apply.
- **Provider worker queue (WB9):**

### Changed

- **Perf wave (2026-12-19):** HISTORY and list redraws, MESSAGES, WORKBENCH, DECK and the tick do less per-frame work. `views_history.rs` filters into borrowed index rows (one key build per chat, precomputed pin flags, selected chat cloned only) and `history.rs` checks answer text with `util::contains_ci` before splitting lines; `util::one_line` collapses whitespace in one pass; `history_meta.rs` shares a parsed `Arc<HistoryMeta>` cache. `filter_chat_hits` benchmark (`cargo test --quiet bench_history_render_search -- --ignored --nocapture`, ignored, test profile, 1200 chats): answer-only query 4.90 -> 2.45–3.02 ms/render (~1.6–2.0x), empty query + pins 3.37 -> 0.15–0.18 ms/render (~19–23x); GPUI row elements are outside the timer. `Control::threads_arc` caches grouped threads by revision and MESSAGES filters indices instead of cloning rows; History caches another terminal's owner pid for 1 s per chat; WORKBENCH shares `Arc<Vec<WbGroup>>` and borrows sidebar/chip groups; tick teams sync is limited to 1 Hz, `sync_msg_target` is skipped while routes/tab and target are unchanged, sender context setters compare in place before allocating, the MESSAGES/DECK composers read the in-memory teams copy, the settings tick uses `catalog_at` without cloning, the rules tick skips clock/event work with no rules, DECK and CODE TERMINAL runs use `CellRun.cols` and `CellRun.blank`, and the desktop card uses `desktop::today_threads`. Tests: 595 passed + 6 ignored (main, 601 total) and 10 helper; full `./scripts/e2e.sh all` (includes `workbench`, `clicks`, `desktop`, `studio`, `ui`) = `all 30 suites passed in 388.1s`. Limits: the benchmark is test-profile filter timing on one PC (no release build, no frame-rate or memory measurement), teams in the MESSAGES/DECK pickers follow the 1 s tick copy, and the external-owner pid can be up to 1 s stale after a takeover.
- **Release archive name (DP12):** the Linux archive is now versioned (`buffdeck-<version>-x86_64-linux.tar.gz`) and includes the `buffdeck-msg` wrapper and `docs/PACKAGING.md`; README install steps match.
- **E2E migration (WB8a):** `scripts/e2e.sh` suites now seed one signed-in Freebuff CLI account, use `BUFFDECK_DEV_START=none` where no tab must start, wait for the debounced `ui_state.json` (`wait_ui_screen`), and use the 1280×720 rail coordinates for the seven primary items plus MORE (STATS at y=499) and the current brain dialog and DECK held-account buttons. Autonomy/autopilot/build suites assert the real 1-account behavior (the brain holds the only CLI account, so Freebuff auto-dispatch claims nothing). Added `studio` and `phone` suites. `./scripts/e2e.sh all` passes all 30 suites in headless sway (WSL Ubuntu 24.04).

### Fixed

- Coordinator owner label no longer changes between claim and renew when the control server answers before the app pushes its route table (`local_actor_label` falls back to the saved machine name).

### Added (older entries in this release)

- **Provider worker queue (WB9):** `buffdeck-msg worker send <alias|heavy|support> <text>`
  queues durable jobs in `worker_jobs.json` (0600, locked, max 32 pending, 8 KB
  one-line text, control bytes stripped, common secrets redacted, stale-lock
  recovery and corrupt-file quarantine) that work with the app closed; `worker status|cancel <id>|clear`
  inspect or edit them. The app tick auto-launches enabled non-Freebuff provider
  PTYs in their isolated profiles and delivers after a 1.5 s startup grace with
  1.8 s per-slot pacing; missing/disabled slots become clear job errors.
  Freebuff, Desktop, Reserved and broadcast targets are refused before launch,
  role targets skip Freebuff, and Freebuff acks are not needed for non-Freebuff
  jobs. WORKBENCH shows the pending job count.
- **WORKBENCH sidebar detail UI (WB9):** Working/Settled session groups per
  project with counts, collapse/expand chevrons, selected-project path + W/S
  counts, `wbsearch` case-insensitive search, NEW, CHAT, and MAP (ProjMap)
  controls; Freebuff tabs and provider sessions are grouped under their cwd
  folder; narrow layout replaces the sidebar with a compact PROJECTS strip
  (search, MAP, clickable project chips), wraps the provider strip and
  terminal actions, and keeps the composer on one line at 420×800.
- **E2E `providers` and `workbench` suites + `scripts/fake-provider`:** fake
  official provider CLI for headless sway tests; covers worker delivery with
  Freebuff acks OFF, role-target selection, Freebuff/Desktop/Reserved/all
  refusal, disabled-slot errors, no Freebuff launch, CONFIG screen render, and
  1280×720 / 420×800 WORKBENCH screenshots (dimension/non-blank checks; look
  inspected by hand). Legacy suites are not migrated yet;
  `./scripts/e2e.sh all` is not claimed to pass.
- **Legacy settings migration coverage:** loading old 4-account/10-hour/paid
  fixtures keeps one CLI account, pads the 8 provider slots, keeps Desktop and
  Reserved off, and honours partial provider entries such as
  `{"provider":"kilo","enabled":true}` with that provider's own label, role,
  and model hint.
- Multi-provider 8-slot workbench:- Multi-provider 8-slot workbench: `src/providers/` registry and adapters for
  Freebuff CLI, Freebuff Desktop (read-only monitor), OpenCode, Kilo Code,
  Antigravity CLI, Junie Lite (GPT-6 Luna), Local/BYOK, and one reserved slot;
  every non-Freebuff provider max 1 slot per PC. New default **WORKBENCH**
  screen with grouped project sidebar, Chat/Code switch, provider strip and
  built-in provider PTY, and autosaved `wbprompt` composer. CONFIG gains a
  **PROVIDERS & FAIR USE** card with the 8-slot toggles, role targets, and
  warnings. Hermes ACP trial helper for non-Freebuff ACP providers only,
  disabled by default (not wired to launch).
- **ProviderId JSON aliases:** settings `provider_slots` accepts short aliases
  (`opencode`, `oc`, `freebuff`, `cli`, `desktop`, `junie`, `luna`, `local`,
  `byok`, `ollama`) as well as the existing snake_case names.
- Zero-token **agent mesh**: `buffdeck-msg mesh send <to|all> <text>`,
  `inbox [--peek]`, `wait [--timeout N]`, `list`, `whoami`, `status` on shared
  bus topics `agent.<alias>` / `agent.all` with per-agent cursors, own-note
  exclusion, no prompt injection, and no app required. `/ctl/bus-post` accepts
  `from_agent`; provider PTY tabs set `BUFFDECK_AGENT`.
- **Durable prompt drafts**: atomic `drafts.json` (0600) + `.bak` + flushed
  `drafts.journal`; restores 15 prompt/notes inputs at startup; clears only
  after a successful send; preserves multiline paste and long prompts.
- Hard Freebuff caps on every plan: max **1 CLI + 1 Desktop** account per PC;
  `more_accounts`/paid uplift ignored; extra CLI logins held, never deleted,
  never auto-restored; **2 Desktop accounts NEVER**; CLI + Desktop together
  warns and is not the default workflow; Desktop monitor off by default.
  Freebuff launch/sign-in requires `freebuff_ack`; all automatic sends need
  both `freebuff_ack` and `freebuff_automation_ack` (default off). Night mode
  maximum reduced to **6 hours**.
- Repo context and roadmap records: `AGENTS.md`, `docs/PROJECT-CONTEXT.md`,
  `docs/USING-PROVIDERS.md`; `TASKS.md`, `docs/WORKBENCH-ROADMAP.md`, README,
  night docs, and account guardrails updated for the 8-slot state and Astra
  6.3 handoff. Unit tests: 460 passed + 3 ignored (main) and 10 passed
  (helper).
- Code workspace: a tenth screen, **CODE** (`Ctrl+0`, rail item after DECK),
  follows the project folder and shows a sorted file tree with a read-only
  preview (line numbers, 200 KB cap, binary notice, path-safe reads), git branch
  and working-tree status with a colored per-file diff viewer (including
  untracked files), a background command runner (60 s timeout, 64 KB output
  cap, exit status and duration, nothing logged), and parallel git worktrees
  (`<buffdeck_home>/worktrees/<repo>-<name>` on branch `buffdeck/<name>`, with
  non-forced removal that refuses dirty, main, or current worktrees; removal
  keeps the branch). Git status uses NUL-separated paths so spaces, non-ASCII
  names, renames, untracked folders, and repository subfolders work; diffs
  compare against `HEAD` so staged and unstaged edits show together; status is
  capped at 400 rows. The command runner stops leftover background children
  after the shell exits so it cannot stay stuck on RUNNING. The viewer never
  stages, commits, resets, or restores files; commands run as the user and are
  not a sandbox. New local helper commands work with or without a
  running app: `buffdeck-msg code status|files|diff <file> [folder]` and
  `buffdeck-msg worktree list|new <name>|rm <path> [folder]`. New
  `docs/DESKTOP-PARITY.md` is a kanban roadmap with DONE cards DP1–DP5 and NEXT
  cards DP6–DP12 (browser preview, per-turn undo, Plan mode, incognito chats,
  MCP server manager, shell tabs, packaging); the README, `ROADMAP-1.0.md`, and
  the `ui` suite (ten screens) are updated. New `scripts/e2e.sh code` suite
  checks code status/files/diff, worktree create and remove, the CODE screen
  at 1280x720 and 420x800, real clicks on the CHANGES/RUN/WORKTREES tabs and a
  changed-file diff, and a UI RUN command that writes and prints a marker file
  in the project folder.
- Autonomous Mode: one runtime switch for the hands-free pipeline. The first
  card in VISUAL OVERVIEW has **START AUTONOMOUS** / **STOP AUTONOMOUS** and
  **RUN NOW**; START auto-picks a signed-in brain account when needed, turns on
  the brain, away mode, and AUTO-DISPATCH, and turns on a2a AUTO-IMPORT when an
  a2a hub exists. STOP ends away/night automatic work. RUN NOW runs a build
  step, imports a2a when auto-import is on, wakes the brain tick when away
  mode is on, and dispatches one task. The same card holds a kanban **TASK
  BOARD** with WAITING / RUNNING / NEEDS YOU / DONE columns (title, project,
  build/stage, worker, tries, verify state, checks, and A2A pill; needs-you
  cards add the check or result line and **RETRY** to reopen with fresh tries
  through the control gate, or **BUILD NOT ACTIVE** when the build cannot take
  work), plus blockers, next step, and run count. START replaces a locked or
  off brain slot with another eligible signed-in account and saves no new auto
  setting if it cannot start.
  The brain dialog adds an **AUTONOMY** button, the top-bar brain chip shows
  **AUTO** while active, and the mode is runtime only (off after restart).
  New `POST /ctl/autonomy` returns the status snapshot and queues on/off/run;
  `buffdeck-msg autonomy [status|on|off|run]` (aliases `autonomous`, `auto`)
  exposes it from a shell. New `docs/AUTONOMY-ROADMAP.md` is a kanban card
  board for delivered cards AM1–AM4 and next cards AM5–AM10; the autonomy,
  build loop, and README guides are updated. New `scripts/e2e.sh autonomy-mode`
  suite covers status/on/auto-import/dispatch/run/off, START/STOP card clicks,
  a locked-brain fallback without a hub, and a 1280x720 VISUAL OVERVIEW
  screenshot.
- Build Loop v2: evidence, reports, and a2a builds. Every verify run is kept
  in `task.checks` (last 8); closing a build writes a redacted Markdown report
  to `<buffdeck_home>/builds/<id>.md`, and `buffdeck-msg build report <id>`
  (with `/ctl/build-report`) prints it. An open a2a ask/task can become a
  linked build with `buffdeck-msg build from-a2a <message-id> --folder <path>
  [--verify <cmd>]` (`/ctl/a2a-build`, `source = a2a:<id>`); closing it replies
  in the thread, adding a `done` receipt for done builds (failed or cancelled
  reply only and leave the thread open). AGENTS shows a **BUILD** pill and
  adds an **AUTO-IMPORT** toggle (`settings.a2a_auto_import`, default off) that
  imports open asks/tasks in the background while away/night mode runs with
  **AUTO-DISPATCH** and the brain; `buffdeck-msg a2a import|publish` exposes
  import and retry from a shell (`/ctl/a2a-publish` accepts a task or build
  id). VISUAL OVERVIEW adds a **TASKS** expander with per-task stage, status,
  tries, verify state, latest check output, and check count, an **A2A** pill
  on linked builds, and failed-try/check-count pills in the WORK QUEUE.
  `scripts/e2e.sh build` now checks reports, a2a import, and linked builds.
- Build Loop (software that builds itself): `buffdeck-msg build create <title>
  --goal <text> --folder <path> [--verify <cmd>]` creates a build in
  `builds.json` with a `plan` task; the planner adds ordered build tasks with
  `task add --build <id> --folder <dir> --verify <cmd> --after <task-id>`.
  Auto-dispatch sends only ready tasks (all `--after` dependencies done and
  verified). When a worker closes a task with `--verify`, the task becomes
  `verifying`; BuffDeck runs the command inside its folder with a 60 s timeout
  and redacted output, closes it on pass, or returns it to `pending` with
  `check_state=failed` and the error for the next try (after 3 tries it becomes
  `failed`). A capped `review` task (or `Recover` when tasks failed) can fix
  gaps or add follow-up tasks (`--rounds`, default 2, max 5; `--no-review`).
  Completed builds write a `status` memory note and a `builds` bus line.
  VISUAL OVERVIEW puts the **BUILD LOOP** card first, with progress, **STEP**,
  **PAUSE**/**RESUME**, two-click **CANCEL**, and title + folder inputs with
  **START BUILD**. The AGENTS screen has **IMPORT TO TASKS** for open a2a
  asks/tasks (deduped by `source = a2a:<id>`, marked **IN TASKS** in the
  thread) and task results reply in the a2a thread with a `done` receipt
  (failed tasks send the failure reply and stay open). Finished a2a tasks show
  **PUBLISH** in VISUAL OVERVIEW for a manual retry. New control endpoints:
  `/ctl/build-create`, `/ctl/build-list`, `/ctl/build-status`, `/ctl/build-set`,
  `/ctl/build-step`, `/ctl/a2a-import`, `/ctl/a2a-publish`; extended
  `/ctl/task-add` fields (`build_id`, `stage`, `folder`, `verify`, `after`,
  `source`). Brain prompts and away ticks include active builds; every app tick
  runs a throttled build step to verify closed tasks and advance reviews, and
  away/night mode with **AUTO-DISPATCH** on also sends ready tasks. Build
  tasks must stay inside the build folder; paused and finished build tasks are
  not dispatched or claimed; verify rejects push/reset/commit, deploy, publish,
  sudo, and destructive delete patterns, runs in its own process group, and
  kills the group on timeout. New `scripts/e2e.sh build` suite covers the pass
  and failed-verify paths plus 1280x720 and 420x800 VISUAL OVERVIEW
  screenshots. See `docs/BUILD-LOOP.md`.
- Freebuff Desktop activity in DECK: a blue **DESKTOP** card shows the desktop
  status (`N WORKING` / `IDLE`), signed-in email, thread counts, and recent
  desktop thread events (up to 3 rows, 2 on narrow windows) with a **DESKTOP**
  pill, event pill (**NEW**, **STARTED**, **FINISHED**, **FAILED**, **STOPPED**,
  **ENDED**), project, age, and **NEW** mark. Activity arrives in the bell as
  blue **DESKTOP ACTIVITY** events (`DESKTOP · <project>` source) with a blue
  toast, and as desktop notifications when the window is not focused.
  **CONFIG → NOTIFICATIONS** has a **DESKTOP ACTIVITY** switch. Clicking a
  row, bell entry, or **HISTORY** opens History filtered to **DESKTOP** with
  the thread selected; desktop rows show **NEW** until opened, and the detail
  pane has **OPEN DESKTOP WINDOW** for when you prefer the desktop app. The
  first scan sets a baseline so old threads do not notify. The scan timer runs
  faster while desktop threads work (2.2 s) or exist (3.5 s). The background
  scan now merges desktop threads into History, Stats, and Visual instead of
  dropping them after the first scan, and Visual Overview uses the same blue
  desktop accent. Full desktop chat text stays cloud-only and is not local.
- Agents screen (`Ctrl+9`, primary rail): native viewer and composer for the
  shared `agent2agent` (`a2a`) git mailbox. Reads hub messages, receipts, state,
  and notes directly on a background thread; shows threads oldest-first with
  reply, ACK, and DONE; composes messages, asks, and tasks with kind and
  priority; shows open-for-me work, shared notes, agent activity, runs
  **MARK ALL READ** (`a2a inbox`), and syncs through the `a2a` CLI. Missing
  hubs show setup steps instead of errors. The compose card has clickable
  **TO** agent chips plus **ALL** to fill the target. Message parsing accepts
  CRLF checkouts, and future queue/recovery file versions (even with a changed
  schema) are never overwritten or deleted.
- Account logout and clear: CONFIG → CLI ENGINE & ACCOUNTS has per-slot
  **LOG OUT** / **CONFIRM LOG OUT** for logged-in or held slots (deletes the
  live and held credentials files, turns the slot off), **LOG OUT ALL** /
  **CONFIRM LOG OUT ALL** in LOGIN LIMITS (refuses live chats, clears every
  CLI login and held copy, resets enabled slots), and the DECK launcher has
  **USE THIS SLOT** and **LOG OUT** for held slots and **LOG OUT** for
  logged-in slots. Any armed logout resets when an account is held, used,
  turned on or off, or locked; a partial file-removal failure refreshes the
  real state and reports it instead of claiming success. LOGIN LIMITS lists
  signed-in Freebuff Desktop emails with the Settings → Account sign-out step;
  BuffDeck never changes desktop sign-in files. Account help copy now explains
  HOLD versus LOG OUT without the old "never 4" wording.
- Discoverability: the top bar has a **COMMAND** chip that opens the `Ctrl+K`
  palette (Search icon only on narrow windows). The top-bar toast now shrinks
  in the middle slot so it never pushes COMMAND, NIGHT, bell, or the clock off
  the bar. CONFIG account rows stack their buttons under the account info on
  windows narrower than 900 px. The old 0.2 plan moved to
  `docs/archive/ROADMAP-0.2.md`; `docs/ROADMAP-1.0.md` and
  `docs/ACCOUNT-GUARDRAILS.md` now match the app.
- UI polish: the MORE rail stays collapsed once closed while keeping the active
  extra screen visible; VISUAL OVERVIEW lists pending and claimed tasks before
  finished ones and asks for a second click before forgetting a note; CHECKUP
  moved to CONFIG → ADVANCED and REDUCE MOTION copy now matches the sample dot;
  overlays and dialogs fit narrow windows and scroll on small heights; future
  queue and recovery file versions are never overwritten.
- Usage-aware task routing: `RouteAccount.tokens_today` is filled from today's
  real token use, so `task next` and `task dispatch` pick the worker with the
  lowest use instead of always the lowest slot. The enabled brain account is
  never a worker; both return a `why` field.
- Task leases: claimed tasks expire after 60 minutes (`TASK_LEASE_MS`) when
  the owner has no working chat and go back to `pending` (or `failed` after 3
  tries) with a `status` memory note. A failed send no longer uses a try, and
  auto-dispatch backs off 2 seconds after a skip.
- Task ownership: `task done` / `task fail` are checked against the caller's
  slot (owner, brain, or slot-less caller only); `task claim` checks that the
  slot is signed in, idle and not the brain.
- Brain failover: on a repeated quota or rate-limit error, the brain switches
  to another signed-in idle account (up to 3 per away session), keeps
  away/night mode on, asks the new brain to continue, and records a memory
  note. The quota guard reads only the last 12 screen lines.
- Memory hygiene: `memory rm <id>`, `memory prune [--kind K] [--keep N]`, a
  **FORGET** button per note in VISUAL OVERVIEW, multi-word ranked `memory
  search`, and ranked memory context for the brain and task prompts.
- Task and memory events are mirrored on the shared bus topics `tasks` and
  `memory`. The task revision wakes a sleeping brain with `task update`.
- Night mode: `night_end_reason` shown in `night status` and the fallback
  report; invalid `night schedule` pairs are refused; night mode rolls back
  if its first instruction cannot be queued; the recheck queues a tick; the
  restart budget resets after a working tick; report freshness checks mtime.
- Cross-PC hardening and polish: peer trust adds **AGENT** (chat prompts,
  coordinator leases, file claims; default for new pairs, and old `messages`
  rows load once as AGENT) while **MESSAGES** is passive only (mail and bus);
  remote `/msg` prompts are limited to 10 per peer per minute; remote claims
  are mirrored on bus topic `claims` so another PC's active claim blocks the
  same path; bus pull stops at the first event it cannot store and keeps the
  cursor before it; pairing, unpairing and pairing codes over the loopback
  port require `"human": true`; secrets (Bearer tokens, API keys, `token=...`,
  pairing codes) are redacted from mail, bus, messages, tasks and memory;
  brain quota errors pause task dispatch to that account for 15 minutes;
  new installs hide prompts and titles on `/fleet` by default; task rows
  record why an account was picked.

### Changed

- Freebuff caps are now hard 1 CLI + 1 Desktop on every plan; the paid
  "more accounts" uplift is ignored. Night mode auto-off is 6 hours (was 10).
- Freebuff away/night/auto-dispatch/queue/injection automation is off by
  default and requires explicit fair-use and automation acknowledgements.
- Default screen is WORKBENCH; existing screens remain reachable and `DECK`
  is kept.
- Audit follow-up: Freebuff fair-use/2-Desktop gate now also covers plain-login
  tabs; turning the Freebuff CLI slot off blocks Deck/WORKBENCH/login paths;
  `LOG OUT ALL` resets one enabled account; provider PTY sessions stop on app
  shutdown and have a STOP control; draft saves are coalesced (250 ms) and
  flushed on tick/shutdown, and `.bak` is never overwritten by a corrupt main;
  non-Freebuff slots default OFF; stale paid-uplift messages removed; docs
  corrected for actual sidebar scope, local-only mesh notes, and the WB9
  provider-worker automation gap.

### Fixed

- Partial `provider_slots` JSON entries no longer inherit Freebuff CLI
  placeholder labels/roles/model hints; CONFIG account wording now states the
  hard cap on every plan instead of stale paid-plan/free-plan uplift text.
- WORKBENCH at 420×800 no longer clips STOP/RELAUNCH or overlaps the composer
  draft badge (terminal header wraps; draft badge hidden on narrow windows),
  and project access stays available through the compact PROJECTS strip.
- Audit hardening for worker jobs: strip terminal control bytes and redact
  common secrets before storing/printing prompts; reclaim stale/dead-owner
  locks and quarantine corrupt queue files; mark a job `sending` before typing
  so a failed status write cannot retype it; throttle idle queue reads.
- Task routing ignored token use because every candidate was passed 0.
- A claimed task could stay stuck forever after a worker crash.
- A task could be closed by an account that did not own it.

## [1.0.0] - 2026-12-18

### Added

- Windows port merged into main: platform layer (`src/platform.rs`), Win32
tiler, `DESK 2`, and portable PTY, notify and instance shims. CI runs
`cargo check` and `cargo test` on Windows.
- Account guardrails: accounts 1–2 on by default, 3–4 opt-in (`TURN ON`), at
most 2 on at once, optional `LOCK`, and `enforce_cli_in_on` holds off-account
logins first.
- Any-slot accounts: `HOLD` / `USE` / `SIGN IN` swap any slot under the count
cap; the cap is on signed-in accounts, not slot numbers.
- Night mode: auto-picks a signed-in lead agent, restarts a dead brain chat up
to 3 times, writes `MORNING.md`, and stops away/night ticks after repeated
quota or rate-limit errors. Deck shows a MORNING REPORT banner.
- Autopilot task list and shared memory store with CLI (`buffdeck-msg task`,
`memory`) and control routes; brain playbook and prompts use them.
- Simpler layout: rail shows 4 main screens plus MORE; narrow windows hide
secondary buttons and keep account tabs visible; CONFIG folds templates,
budgets, rules, backup, checkup and shortcuts behind ADVANCED.
- `link` e2e suite: LAN mail, shared bus and `/pair/auto` route between two
paired loopback instances.

### Changed

- `scripts/e2e.sh` chats and brain suites run with the two default on accounts
(a1, a2).
- README limits, account guardrails docs and the 1.0 roadmap updated.

### Added

- Design pass: the top bar shows a quiet **BRAIN** chip on every screen while
  the brain is on or night mode is active (state, account, pending tasks and
  unread mail; click opens the brain dialog); History shows one calm empty
  state when there are no chats yet; the rail labels are larger and easier to
  read; the app background has a soft vertical wash.
- Fixed CONFIG cards being clipped in the scroll area (cards and page headers
  no longer shrink in flex columns).
- Autonomous powerhouse wave: away and night mode auto-dispatch pending tasks
  to idle signed-in accounts (at most once per 15 s, skips tasks with 3
  tries, prompt includes recent project memory); closing a task writes a
  `status` note to shared memory; scheduled night mode (`buffdeck-msg night
  schedule 23:00 07:00|off`) starts and stops night mode from the local clock;
  `buffdeck-msg brain auto-dispatch on|off` and an **AUTO-DISPATCH** button in
  the brain dialog; the dialog shows the night schedule.
- Brain power wave: tick prompts carry a compact `Work:` block (tasks, next
  task, unread mail, queue, idle accounts, recent memory) and point at tasks
  or mail first; a sleeping brain wakes on a new task, unread mail, or a new
  bus message; night mode writes a fallback `MORNING.md` from tasks and memory
  when the brain did not; the brain dialog shows the work state with **WAKE
  BRAIN** and **RUN NEXT TASK**; `buffdeck-msg brain status` prints the work
  line.
- Task priority and dispatch: `task add --priority high|normal|low`, priority
  order in `task next`, and `buffdeck-msg task dispatch [--to aN]`
  (`POST /ctl/task-dispatch`) that claims the next task and sends it to an
  idle signed-in account with the `task done` / `task fail` commands.
- Prompt recovery for lost or removed queues: prompts that leave a queue without
  being sent (CLEAR, DELETE, tab close, STOP) are saved in
  `prompt_queue_recovery.json` and can be restored. The **PROMPTS** screen
  (`Ctrl+7`) is a History-like manager for saved queues and recovered batches
  with search, full text, copy, edit, reorder, restore, dismiss, and clear.
- The recovered Freebuff Desktop queue for `bindles2@gmail.com` (4 prompts from
  3 chats) is exported to `~/.config/buffdeck/recovered_desktop_queue.json` and
  `~/Desktop/recovered-freebuff-desktop-queues.json`, and seeded into the
  recovered list.
- **VISUAL OVERVIEW** screen (`Ctrl+8`): a desktop-style control room with KPI
  tiles, saved-prompt strip, live window cards (status, model, folder, last
  prompt, last answer, context bar, queue badge, actions), account launchers,
  and recent chats. Deck is unchanged.
- Graphical **CHAT** mode in Visual Overview: rich timeline with user bubbles,
  agent cards, thinking blocks, tool pills, completion/credits, context use,
  and a composer. Enter follows the prompt mode (BuffDeck queue when on, CLI
  text when off); Alt+Enter or **BYPASS** sends ESC CR to skip the queue.
- One-step Linux install: `scripts/install.sh` copies `buffdeck` and the
  `buffdeck-msg` wrapper to `~/.local/bin` (or `--prefix DIR`), installs
  `buffdeck.desktop` and the `buffdeck.svg` icon, and refreshes the desktop and
  icon caches. It works from a release archive or a source checkout.
- `buffdeck --version` prints `buffdeck <version>` and exits.
- `packaging/buffdeck.desktop`, `packaging/buffdeck.svg`, and an MIT `LICENSE`.
- End-to-end test harness: `scripts/e2e.sh [tabs|ui|threads|restart|lan|lifecycle|all]`
  drives the real debug binary under a headless sway compositor, with
  `scripts/fake-freebuff` as a stand-in CLI and `grim` for screenshots. The
  suites cover tabs and auto-replies, all eight screens (MESSAGES with a seeded
  thread; PROMPTS and VISUAL seeded, plus a live CHAT transcript turn),
  threads/follow-ups/teams (including a cancelled message, its retry,
  and the final answer in one thread timeline), restart and retry, two-instance
  LAN messaging on one PC (including a broadcast with one live and one offline
  target that exits 2), and lifecycle (single instance, window close cleanup,
  restore session, stale lock, SIGTERM).
- CI workflow (`.github/workflows/ci.yml`): on every push and pull request, runs
  `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`,
  `cargo build --release`, and the E2E suites.
- Release workflow (`.github/workflows/release.yml`): a `v*` tag builds and
  uploads `buffdeck-x86_64-linux.tar.gz` with a `.sha256` file, takes the
  release notes from this file, and publishes a GitHub Release.
- LAN discovery test seams: `BUFFDECK_DISCOVERY_PORT` overrides UDP port 8790
  and `BUFFDECK_NO_DISCOVERY=1` turns discovery beacons off.
- Background scan engine (`src/scan.rs`): one worker thread does history and
  desktop scans with an incremental chat cache and a desktop SQLite cache keyed
  by file modification time and size, returns generation-tagged `Arc` results,
  and serves live-tab lookups from the same cache. Startup opens the window
  first; History, Stats, and Fleet show a scanning state until the first result.
- `buffdeck --scan-bench [N]` synthetic history benchmark (default 500 chats)
  reporting cold, cached, one-chat-change, live-lookup, and stats-recompute
  timings.
- Window bounds, last screen, and active account tab are saved in
  `ui_state.json` and restored on start, clamped to a connected display
  (`src/ui_state.rs`).
- Single-instance lock (`src/instance.rs`): `instance.lock` holds the PID and
  process start time; a second launch prints `BuffDeck is already running
  (pid N)` and exits 0 without touching `ctl.env`; stale locks are replaced.
- One clean shutdown path for window close, SIGTERM, and SIGINT: stops every tab
  (SIGTERM, then SIGKILL after up to 0.7 s), settles pending messages as
  dropped with reason `BuffDeck closed before a reply arrived`, removes
  `ctl.env` and `instance.lock`, and flushes `ui_state.json`.
- Session restore (`src/restore.rs`): a clean exit saves the running tabs
  (account, folder, chat ID) in `restore.json`; the next start shows a
  **RESTORE SESSION** banner on Deck with **RESTORE SESSION** and **DISMISS**,
  and resumed tabs start in their saved folder, with `--continue <chat-id>`
  when the tab had a chat. The offer stays when no tab can start or when you
  close BuffDeck without choosing. `BUFFDECK_DEV_RESTORE=1` debug hook.
- Signed LAN messages and pairing (`src/peers.rs`): per-peer pairing with a
  6-digit one-time code (5-minute expiry) in CONFIG → FLEET or with
  `buffdeck-msg pair-show` / `pair <pc> <code>`; `peers.json` (mode 0600)
  stores the 256-bit keys. Every `/msg` and `/msg-reply` is signed with
  HMAC-SHA256 over method, path, timestamp, nonce, and body; missing or wrong
  signatures, timestamps over 60 s off, reused nonces (2-minute window), and
  unpaired peers get HTTP 403. `/fleet` stays readable; **HIDE PROMPTS AND
  TITLES ON /fleet** removes prompts, chat titles, and agent tasks from the
  snapshot. Old `msg_key` values migrate once to the paired peer `legacy` and
  are removed from `settings.json`.
- Offline mailbox (`src/mailbox.rs`): outgoing LAN messages carry a delivery
  state (`queued`, `sent`, `delivered`, `answered`, `dropped`, `expired`) with
  attempt count and last error saved in `messages.json`. A message to a peer that
  cannot be reached retries with backoff (5 s, 15 s, 45 s, 2 min, then every
  5 min) until `--hold N` (default 60 minutes) and drops with
  `no answer within N minutes`; it is sent at once when the peer is back.
  Queued messages with hold time left resume after a clean restart, and keep
  their thread id and broadcast id when delivered. Failed reply and drop-notice
  forwards retry too. `buffdeck-msg send-now <id>`, and the FLEET card shows
  QUEUED rows with SEND NOW and CANCEL.
- Message threads and the MESSAGES screen (`src/threads.rs`,
  `src/views_messages.rs`): every message carries a thread id; replies,
  retries, and `buffdeck-msg followup <id> "<text>"` stay in the same thread,
  and `--new` starts a new one. `ask` and `send` print `#<id> thread <tid>`;
  `buffdeck-msg list --thread <tid>` prints the ordered timeline. The MESSAGES
  rail screen (also `Ctrl+6`, the command palette, and last-screen restore)
  lists threads by participants and state (waiting, answered, dropped), groups
  broadcast threads, filters by state, participant, and text, and opens a
  timeline of prompts, attempts, drops, retries, answers, follow-ups, and
  cancellations. Actions: compose a new message or `@team`, reply/follow up in
  the thread, `COPY ID`, `EXPORT MD` (writes `exports/<tid>.md` and copies it),
  and two-step `CLEAR OLD` (keeps waiting messages). Answers to messages sent
  from the screen stay in the log and thread (no dropped row). The broadcast
  detail shows target, state, latest answer, and thread id in columns.
  `--with-context` adds a short single-line handoff block (`[BuffDeck context]
  sender: … · folder: … · title: … · last prompt: … · last reply: …`, capped at
  600 characters) from the sending tab's live chat.
- Named teams and broadcasts (`src/teams.rs`): `buffdeck-msg team list|add|rm`
  stores teams in `settings.json` (1–12 targets, name letters/digits/`_`/`-`).
  A team or comma list sends one broadcast with one broadcast id, one thread
  per target, and at most 12 targets. `ask` and `send` accept `@name` anywhere
  a target is accepted (including the MESSAGES compose card and comma lists).
  `ask @team` waits and prints one summary
  (`broadcast <id>: X answered, Y pending, Z failed`) with one line per target,
  and exits 0 only when every target answered (else 2; refused requests exit
  1). The MESSAGES compose card shows team chips, the DECK message box shows
  team chips, and the FLEET card's `+N more` opens MESSAGES.
- Terminal scrollback, search, selection copy, and wheel/PageUp scrolling on
  Deck, with up to 5000 vt100 scrollback lines kept in memory per session.
- History answer search, account/desktop/date/TOOLS filters, pins, tags, and
  notes saved in `history_meta.json`, and Markdown export to
  `<buffdeck_home>/exports/` (default).
- Deck **GET STARTED** checklist, **PINNED CHATS** strip, persistent
  **AGENT MESSAGE** panel conversations with **FOLLOW UP** and **CANCEL**,
  **COMPARE** mode across several targets, and prompt templates with a fill-in
  form.
- CONFIG **TEMPLATES**, **BUDGETS**, **RULES**, **BACKUP & RESET**, and
  **CHECKUP** cards; real CLI version detection, **UPDATE**, **ROLL BACK**, and
  the **DAILY UPDATE CHECK** switch; UI scale presets (90/100/110/125%) and
  **REDUCE MOTION** in **APPEARANCE**. UI scale covers buttons, pills, inputs,
  icons, page headers, and the terminal font and cells.
- Rules refuse an unknown template or one with `{{field}}` fields when added,
  report refusals in the card with a throttled toast and desktop notice, and
  write an action row for start-session runs.
- Stats range pills (7D/14D/30D), **TODAY DIGEST** card with **COPY DIGEST**,
  budget bars, and a credits trend chart.
- Attachments: `buffdeck-msg --file`, inbox copies (mode 0600, 7-day cleanup),
  signed `/msg-file` fetch, and a **FILES** block with **COPY PATH**.
- Prompt templates on the helper CLI: `buffdeck-msg --template <name> key=value`.
- Remote control on trusted peers: per-peer trust strip, **START**, **RESTART**,
  and **STOP** on CONTROL peers, signed `POST /ctl-action`, approval strip,
  5 s per-peer rate limit, and a `LogState::Action` row in the message log.
  New requests toast from the app tick and add to the FLEET rail badge; sent
  actions run on a worker thread; APPROVE re-checks CONTROL trust and login.
- Unit tests for terminal scrollback, history filters/pins/notes/export,
  templates, budgets, rules, backup/reset, CLI release checks, onboarding,
  digest, compare, attachments, and remote control (213 tests in total, plus
  the ignored `snapshot_bench`).
- Threads E2E suite covers `--template` (fill, missing field, unknown name) and
  `--file` (inbox copy, mode 0600, thread file line, missing file, 6-file cap).
- Unit tests for threads, follow-ups, broadcast groups, handoff context, and
  CLEAR OLD (`control::tests`), plus the threads and teams modules, the
  instance lock (7), the restore file (3), the delivery mailbox (9), delivery
  decisions, typed log states, and small-log PID lookups.
- LAN auto-pair (`POST /pair/auto`): two online PCs with sharing on pair
  without a code when both firewalls allow the ports. The PC with the lower
  beacon id offers a fresh key; the receiver checks the sender through `/fleet`
  and the TCP source IP. **AUTO-PAIR ON/OFF** on the Fleet sharing strip;
  **UNPAIR** adds the PC to `removed_peers`; `auto_pair` defaults to on.
- Passive cross-account mail (`src/mail.rs`): `buffdeck-msg mail send/read/status`,
  `/ctl/mail-send`, `/ctl/mail-read`, `/ctl/mail-status`, and signed `POST /mail`
  from paired PCs. One-line text (2000 chars), 30 sends per minute per sender,
  100 unread per slot, 500 saved; no chat start, no prompt, no LLM call.
- Shared agent bus (`src/bus.rs`): an append-only topic log shared by every
  account and synced to paired PCs over signed `POST /bus`. Commands:
  `buffdeck-msg bus post/read/wait/status`; `bus wait` blocks until a new event
  arrives (exit 2 on timeout). Topics `a-z 0-9 . _ -` up to 32 chars; 2000
  chars per event, 60 posts per minute per sender, 1000 saved events.
- Night mode (`src/night.rs`, `docs/NIGHT-MODE.md`, `docs/NIGHT-TASKS.md`):
  the **NIGHT MODE** top-bar chip and `buffdeck-msg night on/off/status` turn
  on the brain with away mode, send the night task list, keep the PC awake with
  `systemd-inhibit`, wake an idle brain after 10 minutes, and end after 10
  hours or when the brain is turned off.
- FLEET **QUICK PROMPT** card for any local or online paired account, with
  fallback to the first available target when the chosen chat goes offline,
  a waiting row with **CANCEL**, and a **PAIR A PC** card whose **PAIR** button
  needs a PC name and a 6-digit code. Fleet also shows unread mail per account,
  the last auto-pair result, and the LAN ports.
- History **FIND CURRENT CHAT**: clears filters, selects the open chat, sorts
  open chats first, and shows an amber hint when the open chat is not indexed
  yet.
- Account login caps (`src/account_limits.rs`, `docs/ACCOUNT-GUARDRAILS.md`):
  the free plan keeps at most 2 CLI and 1 desktop account signed in; extra CLI
  credentials are held in `<buffdeck-home>/held-accounts/account-N/credentials.json`
  (mode 0600) and restored only when a paid plan is detected
  (`BUFFDECK_PAID_PLAN=1` or `<buffdeck-home>/paid_plan`) and **ALLOW MORE
  ACCOUNTS** is on. The control is greyed with an inline hint on the free plan.
- Prompt queue **AI ASSIST**: the deck queue panel and
  `buffdeck-msg queue assist [--tab N] <text>` ask the brain to shape a rough
  prompt into up to 3 queued prompts; the button now says inline why it is off
  when no brain account is signed in.
- Autopilot task list (`src/autopilot.rs`): `<buffdeck-home>/tasks.json` with
  status values `pending`, `claimed`, `done`, `failed`. Commands:
  `buffdeck-msg task add <title> [--detail <text>] [--project <name>]`,
  `task list [--status S] [--project P]`, `task next` (claims the oldest
  pending task for the idle signed-in account with the lowest tokens used
  today), `task claim <id> <aN>`, `task done|fail <id> [result]`,
  `task reopen <id>`, `task rm <id>`. Routes: `/ctl/task-*`. Limits: 500
  tasks, 200-char title, 2000-char detail and result; local file, no tokens.
- Shared memory store (`src/memory.rs`): `<buffdeck-home>/memory.json` for
  decisions, status, handoffs, and notes. Commands:
  `buffdeck-msg memory add <kind> <text> [--project P]`,
  `memory read [--project P] [--kind K] [--limit N]`, `memory search <words>
  [--project P]`. Routes: `/ctl/memory-*`. Limits: one line, 2000 chars, 1000
  notes kept, kinds lowercase up to 24 chars; local file, no tokens.
- `docs/AUTONOMY.md`: how Buffy uses tasks, memory, mail, and the bus to run
  the command center with little or no human input, and how idle account
  work is routed across signed-in accounts.
- `docs/CROSS-PC.md`: LAN ports, Linux and Windows firewall commands,
  auto-pair and manual pairing, mail and bus, and the cross-PC build flow.

### Changed

- Notifications: a bell in the top bar keeps the last 50 events (replies, dropped
  messages, turn ended, saved peer offline) with an unread count; opening the
  list marks them read. Desktop notifications use `gdbus` or
  `BUFFDECK_NOTIFY_CMD` and fire only when the window is not focused. Each kind
  has a switch in CONFIG → NOTIFICATIONS.
- Command palette (`Ctrl+K`) with search over one action registry; global
  shortcuts `Ctrl+1`…`Ctrl+6`, `Alt+1`…`Alt+4`, `Ctrl+Shift+M`, and `F1` work
  from any focus; the F1 shortcut sheet and CONFIG → ABOUT & SHORTCUTS read the
  same registry.

- The installed `buffdeck-msg` wrapper now finds `buffdeck` through
  `BUFFDECK_BIN` or `PATH` first (the binary that installed it is only a last
  resort), so moving the binary does not break the helper.
- The tree is formatted with `cargo fmt`, and all clippy warnings are fixed.
- Terminal snapshots are cached per output byte count, grid size, and cursor
  focus and returned as `Arc<ScreenSnapshot>`; rebuilding no longer allocates
  per cell, and `render_terminal` skips blank trailing rows and uses
  `SharedString` runs. On the dev PC the cached call costs about 30 ns and a
  rebuild about 105 µs (down from about 178 µs).
- `run-state.json` is streamed with a typed reader that ignores unknown keys;
  `chat-messages.json` and `log.jsonl` use typed readers with a JSON value
  fallback. With `--scan-bench 500`, a cached full scan takes about 2.7 ms
  against about 70 ms for the cold scan (25×), and a one-chat change about
  4.7 ms.
- Palette contrast pass: `muted` and `faint` are raised in all three themes and
  Daylight accents are darker, so every text role and accent color reaches at
  least 4.5:1 on `bg`, `bg_deep`, `panel`, `panel_hi`, and `card`.
- Ghost button borders and hover fills are stronger, and the input focus
  border is more visible.
- History shows **NO CHATS YET** with an empty or missing history and **NO
  CHATS MATCH** only when a search or filter hides results.
- The Deck account heading shows `ACCOUNT N` alone for default profile names
  (no more `ACCOUNT 1 · ACCOUNT 1`), and the Config header pill reads **ENTER
  OR SAVE TO APPLY**.
- Auto-replies have one owner: removed `auto_due`, `auto_reply_pending`, and
  `auto_reply_since`; the per-turn `turn_answers` loop is the only caller of
  `finish_turn`.
- Message log entries use `LogState` (`answered`, `dropped`, `retried`) instead
  of a string; old `messages.json` files load unchanged. Drop rows and log
  entries are built through `Dropped::from_pending`, `from_saved_pending`,
  `from_log`, `bare`, `outgoing`, and `LogEntry::from_dropped`, with one
  `Dropped::new` constructor.
- The prompt delivery decision (`inject_ready`, the 0.5 s gap, and the tab
  start/dead grace checks) moved next to the queue in `control.rs`
  (`TabPhase` → `InjectAction`); `AppView::deliver_injections` only applies the
  action.
- Fixed `history::log_has_pid` for small logs: it now checks every line, so a
  resumed chat's appended PID is found.
- Fixed session restore to start each tab in its saved folder, not the last
  typed folder; a finished turn with no text still answers a pending message
  with the "no text reply" placeholder.
- The instance lock is created by hard-linking a fully written temp file, so a
  concurrent launch never sees an empty lock and replaces it.
- An unknown `state` string in `messages.json` no longer fails the whole log
  load; the row is kept and shown in no list.
- On shutdown, BuffDeck waits up to 0.3 s for drop notices of remote pending
  messages to go out before it exits.

## [0.2.0] - 2026-12-16

First tagged baseline.

### Added

- Native GPUI desktop deck for four Freebuff CLI account tabs with real PTY
  sessions, tab start, stop, restart and resume, and login-state detection.
- Fleet screen and LAN fleet server and poller: `/fleet` snapshots, UDP
  discovery on port 8790, saved peers, **SHARE ON LAN**, and `--fleet-json`.
- Agent messages: `buffdeck-msg` helper (`list`, `ask`, `send`, `reply`,
  `retry`, `cancel`), message router, turn-end auto-replies, a saved message
  log in `messages.json`, pending and dropped rows, and an optional message key
  for LAN posts.
- INSPECT side panels (AGENT MESSAGE, NOW, AGENT TREE, PULSE) and a layout
  editor with saved layout version 2.
- History screen with CLI chat parsing, search, tools filter, and step detail;
  read-only reader for Freebuff Desktop threads.
- Stats screen with KPI tiles, 14-day charts, project and account breakdowns.
- Config screen: CLI engine and accounts, desktop app, names, fleet, agent
  messages, appearance (three themes), about and shortcuts.
- 9 unit tests covering message routing, history parsing, message targets,
  prompt delivery timing, and layout migration.
