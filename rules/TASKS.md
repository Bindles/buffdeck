## Active: Group G

Group G has one card, BRAIN-2, done below. No other safe card remains open: B2 SLICE-REL-1 and C1 WB8b need Nick; CLI-1 and ACCT-1 stay left alone. P2 NEEDS-1 (NEEDS YOU view) was already built and ticked before this card.

## Done: BRAIN-2: folder step prompts and spec files

- [x] Read rules/RULES.md, docs/ONE-SPEC.md §7 rule 4 and §9, docs/ONE-KANBAN.md BRAIN-2, `src/one/plan.rs`, `src/folder.rs` and the `tests/fixtures/one/demo-app` brain files.
- [x] Added `src/one/prompts.rs` with `StepPrompt`, `GrillAnswer`, `sequence_file`, `prompt_file`, `read_prompt`, `kickoff_text`, `write_grill_answers`, `write_spec` and `write_tickets`; added `pub mod prompts;` in `src/one/mod.rs`.
- [x] Wrote 11 temp-folder tests in `one::prompts` first (prompt read from the folder and has no built-in text, step-to-file map, quick fix and map prompts, missing/empty file reasons, kickoff pointers only, fixture demo-app read, grill answers file, spec section merge and ticket link, empty input refusals, ticket files with ids and TICKETS stage, spec required first); fixed the one test assertion to count TICKETS tickets by stage.
- [x] Ran `cargo test --bin buffdeck one::prompts` (11 passed), full `cargo test --bin buffdeck` (1222 passed / 0 failed / 7 ignored; one unrelated one-second clock flake in `buffy_agent::tests::agent_http_view_matches_cli_json_and_section` failed first and passed alone and on the full rerun), `cargo fmt --check` (0) and `cargo clippy --all-targets -- -D warnings` (0, after a one-line test lint fix `== false` → `!` in the uncommitted `src/account_projects.rs`, left unstaged). No UI change, so no screenshot. Updated docs/ONE-KANBAN.md, docs/ONE-SPEC.md, CHANGELOG.md and ticked BRAIN-2 here and in rules/ROADMAP.md.
- [x] Committed only the card files on `main`; left the uncommitted fleet/account/project/phone work and the protected ProjMap files unstaged. Push not done: local `main` is ahead 6 and behind 4 against `origin/main`, so a fast-forward push is not possible and force-push is not allowed.

## Active: Group E

No Group E card remains. E1, E2, E3 and E4 are done below.
Group F look cards F1-F7 are done in rules/ROADMAP.md. P2 NEEDS-1, P4 WORKERS-1, P5 CTL-LIVE-1, P3 AGENT-STATS-1, P6 FINAL-POLISH, P7 ROUGH-EDGES-1 and P8 WORKERS-2 are done below. No open card remains. B2 SLICE-REL-1 still waits on Nick's §6.1 walk.

## Done: FLEET-1: Fleet tab reads the flock system state (read-only)

- [x] Added `src/flock_state.rs`: read-only reader and pure parsers for the real flock layout on disk (2026-12-25). Paths used: `etc/flock.conf` (path list), `home/presence.txt` and `home/status.txt` (real probe, status line, last event; stale `no event since` kept and never called offline), `home/leader`, `home/pcs/<pc>.md` (state, cpu/ram, updated), `pcs/<pc>.txt` (listener/job, cpu/ram fallback), `status/<agent>.json` (state, card), `home/jobs/queue.md`, `home/jobs/queue-state.txt`, `home/jobs/state.txt`, `home/jobs/cur/`, `home/jobs/new/`, and optional `home/accounts.json`. On disk tonight `home/accounts.json` and `home/paths/` do not exist; the reader shows a plain note and never invents accounts or writes to the flock.
- [x] Fleet card `src/views_fleet/flock.rs` wired into the FLEET tab (`src/views_fleet/render/mod.rs`, `src/views_fleet/mod.rs`, `src/main.rs`): per machine (asus, legion, aw/chicken) busy/idle/unknown, status line and last event time, probe facts, load %, accounts list, agent state and card; job state running, queued, blocked with the reason, queue summary and worker waiting; leader from the shared leader file; paths read shown in the card. Real data on the ASUS: leader buffy-1, asus Working/busy cpu 35.0% ram 78.3%, legion no event since 2026-12-25 04:13Z (stale, not offline), chicken/aw Idle/idle cpu 1.7% ram 25.1%; 0 running, 0 queued, 2 blocked cards (B2 needs Nick: 6.1 user walk; B5 needs Nick: review of the remote fallback results), accounts file not found note.
- [x] Added 7 tests in `flock_state::tests` (presence/stale, machines/load/busy, missing presence never offline, accounts shapes and missing note, queue cards/running/queued/blocked reason, leader and flock.conf path overrides, missing root and read-only check). Checks: `cargo fmt --check` 0, `cargo clippy --all-targets -- -D warnings` 0, `cargo test --bin buffdeck` 1193 passed / 0 failed / 7 ignored. No flock files were written and the protected ProjMap edits were left unstaged.

## Done: P8 WORKERS-2: PC agents in the slots list, send from the card, one-command send

- [x] PC agents from the flock folder: added `SlotKind::Pc`, `PcDef`/`PC_DEFS` (buffy-0 on asus/ASUS, buffy-legion on legion/Legion PC, buffy-linux on chicken/AW), `parse_pc_heartbeat`, `parse_pc_status`, `read_pc_inputs` and `flock_dir()` (`BUFFDECK_FLOCK_DIR`, else `FLOCK_ROOT`, else `<home>/flock`). State from fresh evidence only (heartbeat 20 min, status 60 min), priority Busy > Waiting > Unknown > Free; listener down, stale files and missing files read unknown, never free or busy; pending `new/` jobs and the newest `cur/` job show in the detail. PC slots are never the reserve; a missing flock folder gives no PC slots and one note.
- [x] One-command send without a path: `send_job_text(fleet, flock, snap, slot, text, now)` with `job_from_text` (first line is the title) writes a flock job for a PC (`<flock>/jobs/<pc>/tmp/` then rename to `new/<UTC %Y%m%dT%H%M%SZ>-<4 hex>.md`, header `from: buffdeck`, `to: <pc>`, one-line `subject`), a lane record + lane list line + queued state for a lane, or `logs/workers/<slot>.json` for a CLI; `write_flock_job` never starts a process and creates only `tmp/` and `new/`. `ctl workers send <slot> <job text|job file>` treats an existing file path as a job file and any other text as the job; usage and help updated.
- [x] WORKERS card send bar: free non-reserve rows without a job show SEND JOB and arm an inline bar on click (`SEND TO <slot>`); typing edits the draft, Enter sends through `send_job_text`, Esc cancels, Ctrl+V pastes the first line, backspace edits; rows with a job keep OPEN JOB. New `AppView` fields `workers_send_to`/`workers_draft`, pure helpers `is_send_target`, `workers_draft_key`, `send_message`, key hook in `on_root_key`; the bar clears when the screen changes.
- [x] Proof on the release build: real `ctl workers list` shows buffy-0 free, buffy-linux busy (working: flock wire joined; chicken watcher running · report 10m ago), buffy-legion unknown, lanes j-23/j-22 free, j-21 busy, Claude Code free reserve, summary `busy 4 · free 4 · reserve 1 (Claude Code) · unknown 1`; real `get_work_queue` (16 open, 3 running, night mode off, next wait: freecode cap 3 running) and `get_night_work_queue` (6 open night jobs, next wait: same cap); temp fleet/flock `ctl workers send asus "Prove the flock job from ctl"` wrote the flock job and `send j-23 "Ship the game ideas"` wrote the lane record, list line and queued state; unknown PC and reserve refused with plain reasons; real flock/fleet untouched. Temp-home release instance: click on buffy-0 armed the bar, typed `test card send`, Enter wrote `flock/jobs/asus/new/20261224T174911Z-d288.md` and showed the `sent: buffy-0 <- …` toast; Esc closed the bar. Live instance PID 30808: `ctl show workers` 11 ms; `docs/screens/2026-12-24/workers.jpg` saved; app left on HOME with misc2.
- [x] Gap for Alexandra: the "2 Desktop" freecode lanes have no real data source on this PC; only the 3 CLI lanes (j-21, j-22-software-ideas, j-23-game-ideas) exist in `freecode-lanes.txt` and the lane logs. Listed the 3 real lanes, none invented.
- [x] Checks and commit: `cargo fmt --check` 0; `cargo clippy --all-targets -- -D warnings` 0; `cargo test` 1186 passed / 0 failed / 7 ignored (bin) + 10 passed (fbacct); release build exit 0 with the 2 existing tray warnings; committed with only the touched files and the screenshot, 3 protected ProjMap files left unstaged, pushed fast-forward to origin/main.

## Done: P7 ROUGH-EDGES-1: old FLEET scroll proof, readable long toasts, SETTINGS rail click

- [x] Old FLEET scroll: no code change was needed. The P6 wheel test had sent the wheel while another window covered that screen point, so the wheel went to the other app. With BuffDeck in front and the pointer over the page, the foreground wheel scrolls: on the old build PID 16168 it moved 14 lines to AGENT MESSAGES and 22 more to the accounts card; on the final build PID 28420 it moved 40 lines at window (250,520) from the top to the accounts card. `fleet-accounts.jpg` shows the LAST PROMPT previews on the cards: Account 1 `i mean in theory, it doesnt live on this pc`, Bindlez `[BuffDeck msg #ma28a3dc8-8 from bindles-alienware-aurora13] hello — reply: buffdeck-msg reply ma28a3dc8-8 "answer",…`, Account 3 `[BuffDeck msg #ma289d60d3-2 from ASUS-TUF-Z790/Bindlez/A2 — reply: buffdeck-msg reply ma289d60d3-2 "answer", or just…`, Account 4 `No prompt recorded yet.`. Each preview stays on one line inside its card and ends with `…` when cut.
- [x] SETTINGS rail item: the hit box is right; no change was needed. Measured from a live screenshot: rail items are 72x54 px with 4 px gaps below the top bar: NEEDS YOU y 96..150, HOME 154..208, BOARD 212..266, TEAM 270..324, WORKERS 328..382, SETTINGS 386..440. The P6 background click at (44,444) fell 4 px below the SETTINGS box. A real foreground click at (44,413) switched HOME to SETTINGS on PID 16168 and again on the final build PID 28420 (state.md `screen: settings`, SETTINGS box lit in the rail, `settings.jpg`); a posted click at the same point also switches. Note: the foreground click tool reported `foreground_unavailable` once when another app held the focus; bring_to_front then worked.
- [x] Long toasts: added `util::shorten_paths(text, max_path_chars)` (folds the middle of long absolute paths with drive, `~`, UNC or `/` roots and keeps as many trailing names as fit, other tokens untouched) with test `shorten_paths_keeps_root_and_tail`; `src/app/render/topbar.rs` toast pill is now `min_h 30`, `py 4`, text `line_height 18`, `whitespace_normal().line_clamp(2)`, message passed through `shorten_paths(msg, 30)`; `src/night/view.rs` shows the report as `stats::shorten_path` (`~\.config\buffdeck\brain\MORNING.md`) and the night-off text reads `Night mode off. Morning report:\n<path>`; the 6h text reads `Night mode ended (6h limit). Report: <path>`. Live proof on the final build PID 28420: two posted clicks on the NIGHT MODE chip (log 10:20:10 night mode on, non-Freebuff workers only; 10:20:11 night mode off, morning report ready) gave the toast `Night mode off. Morning report:` / `~\…\buffdeck\brain\MORNING.md` in two lines inside the 54 px bar with every other chip in place (`toast.jpg`). Night was on for about 1 s; no job was sent to the fleet.
- [x] Checks on the final tree: `cargo fmt --check` exit 0; `cargo clippy --all-targets -- -D warnings` exit 0; full `cargo test` 1176 passed, 0 failed, 7 ignored in the bin target (1183 tests) plus 10 passed in the fbacct target. Release build `cargo build --release` 346 s (5m 46s), exe 43,861,504 bytes, keeps the 2 existing tray warnings. First relaunch (PID 28728) opened on the saved old HISTORY view (the saved view had changed while the app was closed) and was set to ONE HOME with `ctl one`; final relaunch PID 28420 window 9053334 opened on HOME (log starting 10:18:58.448, window opened 10:18:58.672), project misc2. A later build was needed only to put the report path of the night-off toast on its own line.
- [x] Fresh screenshots in `docs/screens/2026-12-24/` taken on the final release window PID 28420 (1118x1062): `home.jpg`, `settings.jpg` and `fleet.jpg` overwritten, `toast.jpg` and `fleet-accounts.jpg` added (106-154 KB each); the other 8 P6 screenshots are unchanged. The window was minimized twice by another app during the FLEET scroll test; bring_to_front restored it and the scroll was repeated.
- [x] Restored the app to HOME (ONE layout) with misc2 open (state.md `layout: one`, `screen: home`, `updated: 2026-12-24 10:23:32`), staged only `src/util.rs`, `src/app/render/topbar.rs`, `src/night/view.rs`, `docs/screens/2026-12-24/` and the two rules files; left `projmap.rs`, `winapi.rs` and `projmap-win/src/main.rs` unstaged; committed on top of a6be898 and pushed fast-forward to origin/main.

## Done: P6 FINAL-POLISH: real-screen final polish pass

- [x] Built the release (`cargo build --release` 449110 ms, 7m 29s; final rebuild after two text-fit tweaks 341000 ms, 5m 41s; exe `target/release/buffdeck.exe` 43,847,680 bytes) and restarted the app on the new build: old PID 24592 was already gone, stopped PID 28092 and started 40676 on HOME (build log starting -> window opened 226 ms), then stopped 40676 and started 17796 (245 ms) after the worker subline tweak, then stopped 17796 and started 16168 (final, window 2886000, 245 ms; launch marker -> window opened 1.25 s) which opened on HOME.
- [x] Walked every screen in the live release window (PID 16168) and saved one JPEG each under `docs/screens/2026-12-24/` (1118x1062, 45-152 KB): `home.jpg`, `needs-you.jpg` (empty "Nothing needs you."), `workers.jpg`, `board.jpg` (demo-app, 4 tickets), `project.jpg` (BOARD with card #002 selected), `team.jpg`, `chats.jpg` (HOME Chat activity), `queue.jpg` (HOME Freebuff/Freecode cards), `settings.jpg`, `fleet.jpg` (old FLEET via `ctl show old`), `night.jpg` (Midnight on HOME, no toast).
- [x] Fixed in the smallest way, on F1 tokens only, with a test each: BOARD/PROJECT clipped `AGENT · FREECODE LANES · RUNNING` badge is now a full-width wrapping badge using `board::agent_badge` (`agent_badge_wraps_inside_narrow_card`); WORKERS long lane titles lost their tail and `slot_line` now keeps the kind prefix and middle-truncates only the title to fit the 38-char column line (`worker_subline_keeps_kind_and_both_ends_of_long_title`, `long_worker_titles_keep_both_ends`); old FLEET header subtitle was cut with an ellipsis and is now shortened to fit; old FLEET account LAST PROMPT was half-cut at the card edge and is now a one-line 120-char preview via `prompt_preview` (`last_prompt_preview_is_short_and_ends_cleanly`).
- [x] Proved the live ctl door on the final release window (PID 16168, wall time incl. process start): `info` 47 ms (full state report; read-only command), `show board` 398 ms (`ok: view changed: HOME -> BOARD · took 328 ms (live)`), `show team` 72 ms (`ok: view changed: BOARD -> TEAM · took 14 ms (live)`), `select 001` 170 ms (`ok: selected card #001 on BOARD · took 120 ms (live)`, state.md `screen: board selected: 001`), `home` 304 ms (`ok: view changed: BOARD -> HOME · took 225 ms (live)`); each under 1 s; `state.md` updated each tick (09:44:14, 16, 18, 19, 21, 22) and followed screen and selected; `ctl state --json` parsed as JSON (23 keys, screen home, updated 09:44:34).
- [x] Checked basics on the release window: first 3 seconds (opened on HOME, no flash or jump), Ctrl+K palette opens and Esc closes, Ctrl+Shift+N opens NEEDS YOU, Tab shows the amber focus ring, resize to 938 and 788 px wide (compact topbar, stacked HOME) and back, maximize/restore, minimize via the title bar and restore from the taskbar, night toggle on HOME on (away mode, `brain_enabled=false`, Freebuff automation off, no job sent to the fleet) and off (morning report written to `brain/MORNING.md`); startup, the full screen walk, night toggle and ctl were re-checked on the final build PID 16168. Not fixed: top-bar toast still clips long text (transient, known since P1, e.g. the night-off report path). Not verified live: the old FLEET accounts card could not be scrolled into view during this pass (wheel and page scroll left the page on its top section), so the LAST PROMPT preview fix rests on its unit test.
- [x] Ran full `cargo test` (1175 passed, 0 failed, 7 ignored in the bin target; 10 passed in the second target), `cargo clippy --all-targets -- -D warnings` (exit 0) and `cargo fmt --check` (exit 0); release build keeps the 2 existing tray warnings. Restored the open project to misc2 and left the app running on HOME (PID 16168), night off. Staged only the five source files, `docs/screens/2026-12-24/` and the two rules files; left `projmap.rs`, `winapi.rs` and `projmap-win/src/main.rs` alone; committed on top of f834bf3 and pushed fast-forward to origin/main.

## Done: P5 CTL-LIVE-1: live ctl door, readable state each tick and change-confirming replies

- [x] Read `src/control/{mod,types,runtime}.rs`, `src/control/http/routes_local.rs`, `src/control/remote/{factories,workspace}.rs`, `src/app/boot.rs`, `src/app/tick/buffy.rs`, `src/buffy_ctl.rs` and `src/buffy_agent.rs`; chose an event-driven live door on the existing local HTTP server with the old submit path as the fallback.
- [x] Added `src/control/live.rs` (`LiveDoor` with queue, stored waker and reply channel; `LiveReply`; 2 tests for wake + reply and a plain timeout) and wired it into `Control` layers, `src/app/boot.rs` (one foreground task waits on the next command, then `live_command`), `/ctl/buffy-command` (live branch waits up to 900 ms, fallback when inactive) and the `ctl` client (live door first; offline path appends and processes at once; no wait loop; `ctl answer` and generic arm wait 900 ms).
- [x] Replies say what changed: `ok: <change text>`, `ok: already ... (nothing changed)` for no-ops, `fail: <plain reason>`; `status_ok`/`result_ok` and `buffy_agent.rs` parse the new shape; `state.md` has `running_now`, `needs_you` and the window's `next` step, and is rewritten on every poll tick via temp file + rename; live commands call `cx.notify()` so the window repaints.
- [x] Temp-home debug instance (`bd-live-door`, real fleet read-only): app up in ~250 ms; timed wall round trips including process start: open demo-app 101 ms, select 002 104 ms, show team 395 ms (first TEAM draw, 304 ms in-app), show board 94 ms, board 105 ms, stop 106 ms; app-side `took 9–13 ms (live)` on the fast calls; `ctl answer nope Done` 64 ms wall with `fail: nope is not waiting for you`; state.md had updated, layout, screen, selected, running_now, needs_you, board and next lines, updated each tick with no temp file left; `info.json` and `ctl state --json` parsed as JSON; BOARD/TEAM switch and TEAM Roles rows checked in screenshots. Temp app killed and temp folder deleted.
- [x] Ran full `cargo test` (1171 passed, 0 failed, 7 ignored in the bin target; 10 passed in the second target), `cargo clippy --all-targets -- -D warnings` (exit 0) and `cargo fmt --check` (exit 0); ticked P3 AGENT-STATS-1 and added P5 in rules/ROADMAP.md and rules/TASKS.md; staged only the card files, left projmap.rs, winapi.rs and projmap-win/src/main.rs alone; committed on top of c33303e and pushed to origin/main (fast-forward, no force).

## Done: P3 AGENT-STATS-1: agent stats drive the board

- [x] Read the real sources (`freebuff_queue::scan`, the workers snapshot lanes and CLIs, the real lane state files in `C:\Project\buffy\logs\freecode-lanes`, `tasklist` process names, PATH lookup) and `src/views_one/mod.rs` BOARD/TEAM; chose real counts only, unknown stays unknown.
- [x] Added `src/agent_stats.rs` (`AgentLane`, `AgentStats`, pure `build`, 2 s cached `scan`, `totals_line`, `lanes_line`, `running_line`, `lane_for`, `next_action`: blocked lane card first, then running lane card, else plain stage order) with 4 tests (real counts sum, missing sources stay unknown, unreadable sources unknown, next card follows blocked then running agent card).
- [x] Wired BOARD and TEAM in `src/views_one/mod.rs`: AGENTS help line with totals and per-lane briefs, `AGENT · <LANE> · <STATE>` pill on matching cards, next card from `agent_stats::next_action`; TEAM `Agents:` line, Roles rows for Freebuff chats / Freecode lanes / Local CLIs (running, waiting, done today, last activity, pill) and the Models next step from the same stats. `state.md`'s `next:` line carries the same agent-stats next step as the window, and `start_next` picks that same card.
- [x] Temp-home debug instance on real data: BOARD showed `AGENTS running 3 · waiting 2 · done today 0 (unknown: Local CLIs) · Freebuff chats 0/0/0 · Freecode lanes 1/2/0 · Local CLIs 2/0/unknown`, card #001 wore `AGENT · FREECODE LANES · RUNNING`, and the top action read WATCH BUILDING (card 001); state.md `next: WATCH BUILDING (card 001)` and the real lane files showed j-21 running, j-22 running, j-23 waiting (an earlier tick read 1/2/0, then 2/1/0 after j-22 changed, so the numbers follow the real files). TEAM Roles showed Freebuff chats IDLE (0/0/0, last activity 22m ago), Freecode lanes RUNNING (1/2/0, last activity under 1m ago) and Local CLIs RUNNING (2/0/unknown, last activity unknown), and Models read `Agents: running 3 · waiting 2 · done today 0 (unknown: Local CLIs)`. Screenshots viewed, then temp files deleted; no job sent to the fleet.
- [x] Ran full `cargo test` (1171 passed, 0 failed, 7 ignored in the bin target; 10 passed in the second target), `cargo clippy --all-targets -- -D warnings` (exit 0) and `cargo fmt --check` (exit 0); ticked P3 in rules/ROADMAP.md and rules/TASKS.md.

## Done: P4 WORKERS-1: worker slots list, send to a free slot and the written work queues

- [x] Read `C:/project/buffy` fleet files (`jobs.json`, `queue_run.py`, `freecode-lanes.txt`, `logs/freecode-lanes/*.state.json` and `lanes/*.json`) and the existing `freebuff_queue::scan`, `views_one/mod.rs` TEAM helpers, `buffy_ctl.rs`, `app/tick/buffy.rs` and `platform::hidden_command`; chose real sources only: Freebuff chat list, lane list/state/job files, `tasklist /FO CSV /NH` (Windows) or `ps -eo comm` process names, and PATH lookup with PATHEXT.
- [x] Added `src/workers.rs` (slot model; `build_snapshot`, `snapshot_from`, cached `scan`; lane states running/waiting/queued -> busy/waiting with attempt, done/failed -> free, missing/bad state -> unknown never free; CLI installed/active combinations including busy when running without a PATH binary and unknown when the process list is unreadable; reserve = last free slot in fixed order lanes then CLIs; `slot_list_line`, `summary_line`, `list_text`; job file parse for JSON or markdown; `send_job_in` writing lane job file + lane list line + queued state, or CLI `logs/workers/<slot>.json` with start hint, never starting a process; `read_jobs`, `open_jobs`, night mode from NIGHT.md/STATE.json, `work_queue_text`, `night_work_queue_text`) with 17 tests; first run had 4 wrong test expectations fixed against the real rules (night mode picks the open night job, path separator, free count, markdown prompt kept whole).
- [x] Added `src/views_one/workers.rs` (WORKERS view on shared `style.rs` tokens: flat rows, one state pill per slot, reserve border, OPEN JOB hint and click for rows with a job file, OS opener via `open_command` with toast; 2 tests) and wired `OneScreen::Workers`, `ONE_NAV` to 6 entries with WORKERS after TEAM, render dispatch, `workers_refresh_ms` 2 s tick refresh, `show workers` in buffy facts/commands, and the nav test.
- [x] Added `buffdeck ctl workers list`, `workers send <slot> <job file>`, `get_work_queue` and `get_night_work_queue` in `src/buffy_ctl.rs` (USAGE and help updated; `show workers` returns `workers needs BuffDeck running` when closed; bad `workers` args exit 2); updated the v2 ctl test.
- [x] Real PC checks (read-only): `ctl workers list` showed j-22 waiting attempt 93, j-23 waiting attempt 92, j-21 busy attempt 1 for 3h 12m, Codex CLI busy (installed no, active run yes), Claude Code free reserve, OpenCode busy, Antigravity CLI and Kilo not installed, summary `busy 5 · free 1 · reserve 1 (Claude Code)`; `ctl get_work_queue` showed `work queue: C:\Project\buffy · 16 open · 3 running · night mode off`, `next: wait (oldest open job j-2 blocked: freecode cap reached (3 running))` and the open jobs; `ctl get_night_work_queue` showed 6 open night jobs and the cap wait. No job was sent to the real fleet and no process was started.
- [x] Temp-home debug instance (`bd-workers-run`, temp home and loop, real fleet read-only): `ctl show workers` returned `ok`, `state.md` had `layout: one` and `screen: workers`; screenshot `%TEMP%\bd-workers-view.png` shows WORKERS in the rail (6 entries), header `busy 5 · free 1 · reserve 1 (Claude Code)`, flat rows with BUSY/WAITING/FREE/NOT INSTALLED pills, OPEN JOB on lane rows and `reserve, kept idle` on Claude Code. Temp app killed and temp folder deleted.
- [x] Ran full `cargo test` (1159 passed, 0 failed, 7 ignored in the bin target; 10 passed in the second target; 1140 + 19 new), `cargo clippy --all-targets -- -D warnings` (exit 0) and `cargo fmt --check` (exit 0).
- [x] Ticked P4 and kept P3 AGENT-STATS-1 as the next card in rules/ROADMAP.md and rules/TASKS.md; staged only the P4 files, left projmap.rs, winapi.rs and projmap-win/src/main.rs alone; committed on top of 833ae50 (not pushed). Not verified: a live row click (would start an external app on this PC) and a live Freebuff chat row (none running at screenshot time); both covered by unit tests.

## Done: P2 NEEDS-1: one NEEDS YOU view for every decision

- [x] Re-applied P2 on top of newest main `3aea79e` (F1-F7, 1,114 tests): kept all F1-F7 work, resolved the one rail conflict in `src/views_one/mod.rs` (F1 rail design plus NEEDS YOU accent, badge and focus), ported `src/views_one/needs_you.rs` to `views_one/style.rs` tokens, and kept Group F cards ticked in rules/ROADMAP.md; protected ProjMap edits untouched.
- [x] Read `src/views_one/mod.rs`, `src/views_one/help.rs`, `src/a2a/mod.rs`, `src/control/mod.rs`, `src/autopilot/store.rs`, `src/app/tick/mod.rs`, `src/app/keys.rs`, `src/buffy_ctl.rs` and the existing answer paths; chose three real sources only: open a2a `ask` for this agent, pending remote approvals and blocked autonomy tasks (`NeedsYou`).
- [x] Added `src/needs_you.rs` (queue model, sources from a2a snapshot/approvals/tasks, option effects, `NeedsState`, JSON write/read, beep, 24 tests) and `src/views_one/needs_you.rs` (red panel, empty state, item rows, option click buttons, keys 1..9/Enter/Esc/arrows, rail badge); first build fixed missing helpers until tests passed.
- [x] Added `src/app/tick/needs.rs` (1 s source scan, toasts queue max 5 with 7 s expiry, beep and attention on new items, write `needs.json` and `stats.json` on change, mark read while open, blink title every 550 ms) and wired it in `AppView` (fields, boot, tick, keys, render title, topbar toast with OPEN button, action `open-needs-you` on `Ctrl+Shift+N`, buffy facts/commands, `views_one` rail entry first with `IconName::BellDot`).
- [x] Added `ctl needs [--json]` and `ctl answer <id> <choice...>` in `src/buffy_ctl.rs` and listed both in `src/msg_cli/help.rs`; answer sends `answer <id> <choice>` through the existing control wait path, prints `changed: <id> answered "<choice>" · <n> item(s) still waiting` on ok, and `fail: <plain reason>` on refusal (already answered, not waiting, dismissed, unknown choice, app closed).
- [x] Checked in a temp-home debug instance (real blocked-job tasks `tasks.json`, never answering a real chat ask): `needs.json` and `stats.json` written on change; rail badge 4 + title `● NEEDS YOU (4) · BuffDeck`; toast `demo-app · Backfill usage counters · ASUS-TUF-Z790 — Job "Backfill usage counte…` with OPEN button; view screenshot shows red NEEDS YOU panel, `4 WAITING`, three rows after Esc dismissed one; key 1 + Enter reopened `job-t-b2` and `job-t-c3` (`tasks.json` pending, tries 0) and one click removed `job-t-d4`; `ctl answer job-t-e5 Retry` printed the change line, a second call printed `fail: already answered: job-t-e5`, bad id and bad choice gave plain reasons, `ctl answer job-t-f6 Remove` removed the task and second call refused; `ctl needs` listed items plus the stats line and `nothing waiting` when empty. Screenshots: `%TEMP%\bd-p2-toast.png` (toast + blinking title + badge), `%TEMP%\bd-p2-view-try.jpg` (view), `%TEMP%\bd-p2-view2.jpg`.
- [x] Re-checked on the new ONE look in a fresh temp-home debug instance (temp home `bd-p2c`, temp loop `bd-p2c/loop`): toast `demo-app · Backfill index · ASUS-TUF-Z790 — Job "Backfill index" failed. Retry it or remove it?` with OPEN button and rail badge 3; title blinked between `● NEEDS YOU (3) · BuffDeck` and `BuffDeck`; view showed `3 WAITING` and three blocked-job rows; key 1 + Enter reopened `job-t-x1` (`tasks.json` pending, tries 0); one click removed `job-t-x2`, one click removed `job-t-x3`; empty state `Nothing needs you.` with `0 WAITING` and no badge; `ctl needs` listed `job-t-x4` with the stats line, `ctl answer job-t-x4 Retry` printed `changed: job-t-x4 answered "Retry" · 0 item(s) still waiting`, a second call printed `fail: already answered: job-t-x4`, bad choice and bad id gave plain reasons; `needs.json` and `stats.json` written on change. Screenshots: `%TEMP%\bd-p2c-toast.jpg` (toast), `%TEMP%\bd-p2c-view.jpg` (view), `%TEMP%\bd-p2c-empty.jpg` (empty state).
- [x] Ran full `cargo test` (1140 passed, 0 failed, 7 ignored in the bin target; 10 passed in the second target; F7 baseline 1114 plus 26 new), `cargo clippy --all-targets -- -D warnings` (exit 0) and `cargo fmt --check` (exit 0).
- [x] Ticked P2 and kept P3 AGENT-STATS-1 as the next card in rules/ROADMAP.md and rules/TASKS.md; staged only P2 source and rules files, left projmap.rs, winapi.rs and projmap-win/src/main.rs alone; committed on top of 3aea79e and pushed HEAD to origin/main (fast-forward, no force).

## Done: P1 POLISH-1: ONE layout polish pass

- [x] Captured the running ONE layout (PID 24592, build d1e799f) on home, team, board, project (demo-app fixture, ticket 002 selected), chats (HOME CHAT ACTIVITY), queue (HOME FREEBUFF/FREECODE queue) and settings; screenshots in `%TEMP%\bd-polish-home.png`, `bd-polish-home2.png`, `bd-polish-team.png`, `bd-polish-board.png`, `bd-polish-project.png`, `bd-polish-chats.png`, `bd-polish-queue.png` (FREECODE · WORKERS & QUEUE and FREEBUFF · CHATS & QUEUE), `bd-polish-settings.png`, `bd-polish-settings2.png`, `bd-polish-resized-900.png`, plus new-build checks `bd-p1-new-*.png`.
- [x] Listed per-screen problems: CHAT ACTIVITY cut details at 60 chars plus ellipsis; BOARD empty state "0 tickets" and "1 need you" grammar on BOARD/TEAM/digest; TEAM duplicate FREE SUPPLY pill and pool line; TEAM "[UNKNOWN] model list not loaded"; palette titles clipped at a 180px title slot; NIGHT MODE chip on ONE ran the Studio action and toasted "Queue a coding task first.". Not fixed: long top-bar toasts clip with an ellipsis (transient); rail buttons have no keyboard focus ring (click-only, would be a new feature); empty board columns show "–" by design.
- [x] Fixed with failing-first tests where pure helpers exist: `row_detail` keeps full chat detail and the row wraps; `board_summary`, `engine_state_text` and `engine_detail_text` in `src/views_one/mod.rs`; `studio_night_surface` gates the Studio night path in `src/night/view.rs` and `src/app/render/topbar.rs`; palette title is flex_1 and the panel max width is 680px. Added 5 tests (all pass).
- [x] Checked first 3 seconds from logs: running app started 21:04:51.371 and window opened 21:04:51.824 (453 ms); fresh debug instance in a temp home started 21:42:20.343 and window opened 21:42:20.702 (359 ms); no startup flash or jump seen in the fresh instance (window opened directly on HOME, then BOARD after ctl open).
- [x] Checked basics: Ctrl+K opens the command palette; night mode chip checked in the temp-home debug instance (now shows the night mode refusal toast, not the Studio one); `buffdeck-msg ctl info --json` answered `one home` and `one team` on the running app; resize to 900 px wide showed the compact top bar and wrapping rows, and minimize/restore worked. Resize restore landed at 1134x1100 at (7,0) because the window clamped its height; the app stayed open and was not restarted. The running app still has demo-app in its known_dirs from the project screenshot.
- [x] Ran `cargo test` (1102 passed, 0 failed, 7 ignored in the bin target; 10 passed in the second target; one earlier full run hit one unrelated flaky failure, rerun passed), `cargo clippy --all-targets -- -D warnings` (exit 0) and `cargo fmt --check` (exit 0).
- [x] Ticked P1 in rules/ROADMAP.md and rules/TASKS.md; staged only P1 source and rules files, leaving the uncommitted projmap.rs, winapi.rs and projmap-win/src/main.rs edits alone; committed and pushed HEAD to origin/main.

## Done: C1 WB8b: OpenCode and Kilo live spike notes

- [x] Read rules/RULES.md, docs/WORKBENCH-ROADMAP.md WB8b, docs/spikes/2026-12-19-provider-spikes.md and docs/PROVIDER-RESEARCH.md.
- [x] Ran local checks in a temp home with no real user config: `opencode --version` exited 1 (`@opencode/cli` postinstall not run, pnpm shim) and `kilo`/`kilocode` is not on PATH; no live sign-in, prompt or quota check (needs Nick).
- [x] Wrote docs/spikes/opencode.md and docs/spikes/kilo.md with checked date 2026-12-24, URLs, commands, observed results and limits; linked both from docs/WORKBENCH-ROADMAP.md WB8b and replaced the stale "docs/spikes/ not created" line.
- [x] Left the live steps for Nick in both notes: repair/install the CLIs with scripts enabled, sign in by hand in a temp home, record free models, quota reset and data terms. Ticked C1 in rules/ROADMAP.md; no next open card remains (B2 still waits on Nick).

## Done: E4 LOCAL-TOOLS-1: start this PC's tools on launch

- [x] Read rules/RULES.md, `src/app/boot.rs`, `src/config/settings.rs`, `src/views_settings/cards.rs`, `src/views_fleet/pcs.rs`, `src/views_fleet/tick.rs`, `src/tools.rs`/E3 bring-up, README, CHANGELOG and docs. Honest wake status stays: ASUS is the only box with wake armed in Windows, aurora13 has BIOS wake enabled, and the legion still needs its BIOS and Windows wake settings.
- [x] Wrote 9 offline tests in `src/tools.rs` for missing tools skipped, empty list does nothing, a list starts each command exactly once, a PC with no entry starts nothing, off setting starts nothing, `pcs.json` load, tool line quoting, local PC match and env expansion; first run against stubs failed 6 and passed 3; no real process starts in tests.
- [x] Implemented `src/tools.rs` (pure config load, local PC match by IP then host name, tool line parse, env expansion, pure launch plan with fake resolve/spawn in tests, runtime resolve/spawn with silent stdio and no window on Windows, one launch call in existing `AppView::new` startup) and added `mod tools;`; removed `src/bringup.rs` and `mod bringup;`; 9 tools tests pass.
- [x] Added `start_tools_on_launch` setting (off by default) and CONFIG toggle "START MY TOOLS ON LAUNCH"; removed E3 wake polling/ssh thread, kept E1 wake behavior and PCs card with one result line; updated Fleet card help line; deleted `scripts/bringup` scripts; added `docs/LAUNCH-TOOLS.md` starter `pcs.json` for ASUS 10.0.0.184 MAC 60-CF-84-A9-FA-A0, aurora13 10.0.0.157, legion IP/MAC unknown.
- [x] Updated README, CHANGELOG, docs/LAUNCH-TOOLS.md, rules/ROADMAP.md, rules/TASKS.md and TASKS.md; ran full `cargo test --bin buffdeck` (1092 passed, 0 failed, 7 ignored; first run hit unrelated flaky `buffy_agent::tests::agent_http_do_gate_off_returns_refusal`, focused rerun and full rerun passed), `cargo fmt --check` (clean) and `cargo clippy --all-targets` (exit 0, same 2 bin + 9 test pre-existing warnings); ticked E4; no app start, no push.

## Done: E3 BRINGUP-1: bring up tools after wake

- [x] Read rules/RULES.md, `src/wake.rs`, `src/views_fleet/pcs.rs`, `src/views_fleet/tick.rs`, Fleet UI and existing script patterns. Honest wake status: ASUS is the only box with wake armed in Windows, aurora13 has BIOS wake enabled, and the legion still needs its BIOS and Windows wake settings.
- [x] Added 8 failing offline tests in `src/bringup.rs` for timeout, ssh refused, no config entry, run after answer, ssh command build and `pcs.json` load; first run failed to compile with 29 errors on the missing items.
- [x] Implemented pure helpers in `src/bringup.rs` (poll parse, skip/run decision, ssh command build) and runtime wait/ssh/load helpers; added `mod bringup;` in `src/main.rs`; 8 bring-up tests pass.
- [x] Added `scripts/bringup/windows.ps1`, `scripts/bringup/linux.sh` and `scripts/bringup/README.md` (Windows starts BuffDeck, Freebuff Desktop and freecode; Linux imports running Wayland env and starts buffdeck, lan-mouse, Helium with freecode.sh and Freebuff Desktop; skip missing; honest wake status).
- [x] Wired Fleet PCs card and `fleet_tick` to wake, show progress, wait for ping or TCP 22, run the PC bring-up command over ssh, show one plain line per step, skip clearly when no `pcs.json` entry, and show `pcs.json` PCs in the card.
- [x] Added docs to README Fleet section and CHANGELOG; updated TASKS.md; ran full `cargo test --bin buffdeck` (1091 passed, 0 failed, 7 ignored), `cargo fmt --check` (clean) and `cargo clippy --all-targets` (exit 0, same 2 bin + 9 test pre-existing warnings); ticked E3; git status has only E1/E2/E3 changes, so E1, E2 and E3 commit together with no push.

## Done: E2 A2A-WIN-1: pick a real a2a binary on Windows

- [x] Read rules/RULES.md, `src/a2a/hub.rs`, `src/a2a/cli.rs` and `src/a2a/tests.rs`.
- [x] Added 5 failing temp-dir tests in `src/a2a/tests.rs` for `.exe` beating a script in an earlier PATH dir, a `#!` script skipped for a `.cmd` launcher, a script-only PATH giving the clear error, the `MZ` check, and non-Windows extensionless acceptance; first run failed to compile with 5 errors on missing `find_a2a_in_dirs`.
- [x] Implemented ordered lookup in `src/a2a/hub.rs` (`a2a.exe`, `a2a.cmd`, `a2a.bat` in each PATH dir before any extensionless file; extensionless needs `MZ` on Windows; `#!` scripts skipped with a clear reason) and wired `src/a2a/cli.rs` `find_program` to pass that clear error to the toast; E1 wake code untouched.
- [x] Added one line to README Agents docs about Windows picking the right binary; updated CHANGELOG.md and TASKS.md.
- [x] Ran `cargo test --bin buffdeck a2a::` (11 passed), full `cargo test --bin buffdeck` (1083 passed, 0 failed, 7 ignored), `cargo fmt --check` (clean) and `cargo clippy --all-targets` (exit 0, same 2 bin + 9 test pre-existing warnings); ticked E2.

## Done: E1 WAKE-1: wake-on-LAN in Fleet

- [x] Read rules/RULES.md, Bufferx `src/network.rs` and the buffdeck Fleet code.
- [x] Added 9 failing tests in `src/wake.rs` for the magic packet, bad MAC rejection, UDP port 9 then port 7 fallback, offline send errors, typed IP/MAC resolve and the saved-MAC store under BuffDeck config; first run failed to compile with 24 errors on the missing items.
- [x] Implemented the two pure pieces plus the offline-testable sender in `src/wake.rs`, added `mod wake;` in `src/main.rs`, and `cargo test --bin buffdeck wake::` passed 9/9.
- [x] Added the Fleet PCs section (`src/views_fleet/pcs.rs`, `render/mod.rs`, `mod.rs`) with saved IP/MAC rows, WAKE per row, typed IP or MAC box, one result line and `fleetwake` input handling; existing Fleet content and style are unchanged.
- [x] Added the BIOS and Windows wake-on-LAN note to the Fleet help and README; updated CHANGELOG.md and TASKS.md; saved MACs live at `network_macs.json` in the BuffDeck config folder, never Bufferx data.
- [x] Ran full `cargo test --bin buffdeck` (1078 passed, 0 failed, 7 ignored), `cargo fmt --check` (clean) and `cargo clippy --all-targets` (exit 0, same 2 bin + 9 test pre-existing warnings); ticked E1.

## Active: Group D

Group D is done (FACT-WIRE, FACT-UI, ENG-1, TEAM-1, CREW-1, ORCH-1): no safe Group D card remains. B2 SLICE-REL-1 and C1 WB8b still wait on Nick; do not start them without him. Leave CLI-1 and ACCT-1 alone.

## Done: D3 ENG-1: crew plan and auto-select

- [x] Read rules/RULES.md, docs/ONE-SPEC.md lines 595-637 and 898-908, docs/ONE-KANBAN.md ENG-1, and `src/engine.rs`.
- [x] Added 13 failing tests in `src/engine.rs` for `order_for`, `crew_plan` (distinct engines, zero Freebuff, fallbacks) and `next_crew` (limit/picker/session busy/stopped, all-out NEEDS YOU with reset time, never Paid); first run failed to compile with 23 errors on the missing helpers.
- [x] Implemented `CrewChoice`, `CrewMove`, `order_for`, `crew_plan` and `next_crew` in `src/engine.rs` without changing the existing supply pool behavior; fixed two test fixtures (all-out also cools the third member; wrap starts at the last member).
- [x] Ran `cargo test --bin buffdeck engine::` (26 passed), full `cargo test --bin buffdeck` (1018 passed, 0 failed, 7 ignored), `cargo fmt --check` (clean) and `cargo clippy --all-targets` (9 test + 2 bin pre-existing warnings, no new warnings); updated docs/ONE-KANBAN.md and CHANGELOG.md, ticked D3 and moved D4 steps here.

## Done: D4 TEAM-1: Buffy and Assistant picks plus boot crew

- [x] Read rules/RULES.md, docs/ONE-SPEC.md lines 362-398, 624-627 and 645-650, docs/ONE-KANBAN.md TEAM-1, `src/config/settings.rs`, `src/folder.rs`, `src/board.rs` and `src/views_one/mod.rs` next action.
- [x] Added `src/team.rs` and `mod team;` in `src/main.rs`; wrote 19 failing tests for `ModelChoice` (AutoFreeFirst default, Pinned, BuiltinRules manager-only, bad values to AutoFreeFirst), `boot_crew` with zero Freebuff, `project_next`, `new_project` and `open_project` in temp folders; first run failed to compile with 51 errors on the missing items.
- [x] Implemented `src/team.rs` with `ModelChoice`, `BootCrew`, `boot_crew`, `project_next`, `new_project` and `open_project` using `engine::crew_plan`, `folder::start_project`/`ensure_layout` and `views_one::next_action`; 19 team tests pass.
- [x] Ran `cargo test --bin buffdeck team::` (19 passed), full `cargo test --bin buffdeck` (1037 passed, 0 failed, 7 ignored), `cargo fmt --check` (clean) and `cargo clippy --all-targets` (9 test + 2 bin pre-existing warnings after switching two test builders to struct update syntax, no new warnings); updated docs/ONE-KANBAN.md and CHANGELOG.md, ticked D4 and moved D5 steps here.

## Done: D5 CREW-1: companion job and reroute on stall

- [x] Read rules/RULES.md, docs/ONE-SPEC.md lines 595-622, docs/ONE-KANBAN.md CREW-1, `src/one/mod.rs`, `src/board.rs`, `src/engine.rs` and `src/folder.rs`.
- [x] Added `src/one/crew.rs` and `pub mod crew;` in `src/one/mod.rs`; wrote 18 failing tests for the companion job (review next ticket, prep next step during a build, take over the same building ticket on a lead stall, never a duplicate build, standby) and auto-select on limit/picker/session-busy via `engine::next_crew`; first run failed to compile with 35 errors on the missing items.
- [x] Implemented `CompanionJob`, `companion_job`, `event_reason`, `auto_select` and `reassign_on_event` in `src/one/crew.rs`; fixed the collapsible-if warning and all 18 crew tests pass.
- [x] Ran `cargo test --bin buffdeck one::crew` (18 passed), full `cargo test --bin buffdeck` (1055 passed, 0 failed, 7 ignored after one unrelated flaky first run), `cargo fmt --check` (clean) and `cargo clippy --all-targets` (9 test + 2 bin pre-existing warnings, no new warnings); updated docs/ONE-KANBAN.md and CHANGELOG.md, ticked D5 and moved D6 steps here.

## Done: D6 ORCH-1: folder plan step machine and gates

- [x] Read rules/RULES.md, docs/ONE-KANBAN.md ORCH-1, docs/ONE-SPEC.md lines 645-650 and 898-915, `src/one/mod.rs`, `src/folder.rs`, `src/board.rs` and `src/engine.rs`.
- [x] Added `src/one/plan.rs` and `pub mod plan;` in `src/one/mod.rs`; wrote 14 failing tests in temp folders for the step path (`Guide → Grill → Spec → Tickets → Implement → Checks → Review → Done`), QuickFix skip, each gate, dependency blocking and release, reviewer on another engine, `plan_ready` and walk test 5/5; first run failed to compile with 83 errors on the missing items.
- [x] Implemented `Step`, `steps`, `PlanGates`, `plan_ready`, `advance`, `ready_tickets` and `reviewer_for`; 14 plan tests pass and `folder::walktest` reports 5 of 5 after the temp-folder full path.
- [x] Ran `cargo test --bin buffdeck one::plan` (14 passed), full `cargo test --bin buffdeck` (1069 passed, 0 failed, 7 ignored), `cargo fmt --check` (clean) and `cargo clippy --all-targets` (9 test + 2 bin pre-existing warnings, no new warnings); updated docs/ONE-KANBAN.md, CHANGELOG.md and rules/ROADMAP.md, ticked D6; no safe Group D card remains.

## Done: D2 FACT-UI: HOME factory strip, chip and menu, PROJECT header chip

- [x] Read rules/RULES.md, docs/ONE-SPEC.md §5.1 HOME factories, §5.2 PROJECT header, §5.11 chip/menu, docs/ONE-KANBAN.md FACT-UI and REMOTE-1, `src/views_one/mod.rs` HOME and BOARD, `src/factory.rs`, `src/folder.rs`, `src/control/remote/factories.rs`.
- [x] Wrote 6 failing row tests in `src/views_one/factories.rs` for chip labels, menu entries/order, state lines, 4-slot order + next up, other-PC read-only offline chip, and the shared PROJECT chip; first run: 6 failed.
- [x] Implemented `src/views_one/factories.rs` helpers and wired HOME 4-slot strip + pin + state + chip menu + next-up line and PROJECT header pin + chip in `src/views_one/mod.rs`; move sets `factory_home_pc`, pins, sends one signed `lease` call; `Open on <PC>`, `Stop`, `Take over here` use signed `open`/`stop`; peer tick treats its own live lease as home PC.
- [x] Ran `cargo test --bin buffdeck views_one::factories` (6 passed), `views_one::` (22 passed), full `cargo test --bin buffdeck` (1005 passed, 0 failed, 7 ignored), release build (exit 0) and fmt check (clean).
- [x] Updated docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md and rules/ROADMAP.md; staged only card files and rules files for the FACT-UI commit.

## Done: D1 FACT-WIRE: app tick schedules factory work

- [x] Read rules/RULES.md, docs/ONE-SPEC.md §5.7 and D1/D13/D14, docs/ONE-KANBAN.md FACT-WIRE, `src/factory.rs`, `src/app/tick/one.rs`, `src/app/tick/buffy.rs`, `src/config/settings.rs`, `src/control/remote/factories.rs` and `src/views_one/mod.rs` TEAM.
- [x] Wrote 10 failing tests in `src/app/tick/factories.rs` for motion OFF, away without/with takeover, home PC only, live lease blocks the other PC, 4-run cap, next ready ticket in same tick cycle, BUILDING/NEEDS YOU behavior, lease claim/release, peer fleet uses and settings defaults; first run failed 9 and passed 1.
- [x] Implemented `src/app/tick/factories.rs` (`plan_factories`, `ensure_lease`, `release_if_ours`, `peer_uses_from_snapshots`, `tick_one_factories`), `Settings.takeover_when_away` and `Settings.away_after_mins`, app tick hook, and TEAM takeover switch + `Away after [10] min` button.
- [x] Ran `cargo test --bin buffdeck tick::factories` (10 passed), full `cargo test --bin buffdeck` (999 passed, 0 failed, 7 ignored), release build (exit 0) and fmt check (clean).
- [x] Updated docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md and rules/ROADMAP.md; staged only card files and rules files for the FACT-WIRE commit.

## Done: C1 FACT-1: hot list and factory slots

- [x] Read rules/RULES.md, docs/ONE-SPEC.md §5.7, docs/ONE-KANBAN.md FACT-1, src/usage.rs, src/folder.rs and src/board.rs.
- [x] Wrote 21 failing tests in `src/factory.rs` on usage fixtures for the 72 h window, lite threshold, pinned cold project, pin cap, 4 slots, next up, slot states, home PC default and motion order; first run had 20 failed and 1 passed.
- [x] Implemented `src/factory.rs` (`hot_projects`, `hot_projects_from_roots`, `factory_slots`, `slot_state`, `home_pc_for`, `motion_order`) and wired usage rows into the hot list; added `mod factory;` in `src/main.rs`. `factory::` then passed 21 tests.
- [x] Ran `cargo test --bin buffdeck` (960 passed, 0 failed, 7 ignored), `CARGO_TARGET_DIR=/tmp/bd_release_check cargo build --release` (exit 0) and `cargo fmt --check` (clean after `cargo fmt`).
- [x] Updated docs/ONE-SPEC.md, docs/ONE-KANBAN.md and CHANGELOG.md; ticked C1 in rules/ROADMAP.md and moved C2 steps into rules/TASKS.md; staged only card files and rules files.

## Done: C2 REMOTE-1a: `one run <dir> [--pc <PC>]` and home PC map

- [x] Read rules/RULES.md, docs/ONE-SPEC.md §5.7 home PC and §5.11, docs/ONE-KANBAN.md REMOTE-1, `src/msg_cli/one.rs`, `src/config/settings.rs` and `src/control/remote/`.
- [x] Wrote failing tests for `Settings.factory_home_pc` round trip, pin-on-move and pin cap, lease marker, `one run` local, `one run --pc` wait on an offline PC with no silent move, and help text listing `one run`; first run failed 6+4 tests.
- [x] Implemented `Settings.factory_home_pc`, lease marker and home-PC helpers in `src/control/remote/factories.rs`, and `one run <dir> [--pc <PC>]` in `src/msg_cli/one.rs` + help; `remote::factories` 6 passed, `one_run` 4 passed, config 1 passed.
- [x] Ran full `cargo test --bin buffdeck` (971 passed, 0 failed, 7 ignored; one unrelated flaky `buffy_agent` test passed alone and the rerun without the release build passed), release build (exit 0) and fmt check (clean).
- [x] Updated docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md; ticked C2, moved C3 steps in, staged only card files and rules files.

## Done: C4 SUPPLY-1: free supply pool

- [x] Read rules/RULES.md, docs/ONE-SPEC.md §8 (free supply guarantee) and §6, docs/ONE-KANBAN.md SUPPLY-1, `src/uptime.rs`, `src/views_one/mod.rs` team plan/free supply, `src/control/remote/factories.rs` lease, `src/config/settings.rs` provider slots and `src/providers/`.
- [x] Wrote 13 failing tests in `src/engine.rs` for at least 3 ready free sources on different engines with zero Freebuff, limit to next source in one tick, cooling with reset time, all-out auto-resume on return, never Paid, paired-PC leased source, pool line and one activity line `Buffy moved to another free source.`; first run failed 12 + 2 passed (the 2 were pre-existing/trivial).
- [x] Implemented `src/engine.rs` (`free_pool`, `distinct_engines`, `select_source`, `advance_after_limit`, `resume_due`, `auto_resume`, `pool_line`, `pool_from_statuses`), added `mod engine;` in `src/main.rs`, and showed the pool line on TEAM.
- [x] Ran `cargo test --bin buffdeck engine::` (13 engine tests pass, 14 with the pre-existing views_settings::engine), `views_one::` 16 pass, full `cargo test --bin buffdeck` (989 passed, 0 failed, 7 ignored), release build (exit 0) and fmt check (clean).
- [x] Updated docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md; ticked C4 in rules/ROADMAP.md and staged only card files and rules files for the C4 commit.

## Waiting: B2 SLICE-REL-1: release build and user walk

needs Nick: the hotpush pushes, the running app must be closed by hand, the release exe restarted on port 8791, and Nick walks the §6.1 checklist.

Done without Nick (2026-12-24 night, ASUS, branch main, no push):

- [x] 2026-12-25 night, ASUS, buffy-1: release hotpush done at once the card was reopened. `cargo fmt --check` exit 0; `cargo build --release --bin buffdeck` exit 0 (Finished `release` profile, 2.29s); `scripts/smoke-windows.ps1 -Exe target/release/buffdeck.exe` -> `smoke: 13 passed, 0 failed, 0 skipped` exit 0; committed and `git push origin main` exit 0. BuffDeck was not running, so no close was needed. Fortnite was running, so no window was started (the release exe was NOT restarted on port 8791; no window was popped over Fortnite). The 3 protected ProjMap files stayed unstaged and were not committed. `scripts/dual-os-hotpush.ps1 -Message` was not used because it does `git add -A` and would commit those protected files; the same fmt + release build + push steps were run by hand.
- [x] Built the release from the current tree (HEAD 31d8df0, dirty tree only in the 3 protected ProjMap files): `cargo build --release --bin buffdeck` exit 0 in 2.90s (incremental, no source change since the last release build), exe `target/release/buffdeck.exe` 43,941,376 bytes written 2026-12-24 12:47. `cargo fmt --check` exit 0. `cargo clippy --all-targets -- -D warnings` exit 0.
- [x] Ran the card smoke on the release exe: `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1 -Exe target/release/buffdeck.exe` -> `smoke: 13 passed, 0 failed, 0 skipped`, exit 0.
- [x] Start check on port 8791 in a temp home (no real `~/.config/buffdeck` read or written; window started minimized so it did not pop over Fortnite): release exe PID 45468, log `BuffDeck 1.0.0 starting (pid 45468)` 22:48:38.294 -> `window opened` 22:48:38.694 (400 ms; 1323 ms from spawn), listening `0.0.0.0:8791 pid=45468` (temp settings `share_fleet=true`, `fleet_port=8791`, `one_ui=true`), closed with WM_CLOSE, exit 0, 0 buffdeck processes left. Real HOME/4 rail buttons not viewed (minimized start).

Waiting on Nick (exact lines):

- [ ] NOT VIEWED 2026-12-25 night: the `docs/ONE-KANBAN.md` §6.1 slice checklist (items 1-8) was not walked. Fortnite was running and no window may pop over it; the walk needs Nick's hands. Record the verdict here when he walks it.
- [ ] Close the running app with Nick by hand (do not kill it unasked), then on `main` run: `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/dual-os-hotpush.ps1 -Message "B2 SLICE-REL-1 release"` -> it builds the release, pushes `origin main`, notifies linux-buffy and must exit 0.
- [ ] Start the release exe on port 8791: `target\release\buffdeck.exe` -> confirm the window opens on HOME with 4 rail buttons; record the window ms and PID.
- [ ] Ask Nick to walk the `docs/ONE-KANBAN.md` §6.1 slice checklist (items 1-8; item 1 follows N5, old screens default with top bar ONE, ONE is opt-in) or record "not viewed"; record the verdict and numbers in TASKS.md; then tick B2 in rules/ROADMAP.md.

## Done: C2 Docs truth pass after the agentview work

- [x] Read rules/RULES.md, then docs/AGENTVIEW.md, the `buffdeck agent help` text in src/buffy_agent.rs, TASKS.md and CHANGELOG.md.
- [x] Write a failing test that checks every agentview verb in the help text is in docs/AGENTVIEW.md and the permission levels. `agent_help_verbs_are_all_in_agentview_doc` failed first (permission levels did not name `report-bug`), then passed.
- [x] Update docs/AGENTVIEW.md (verbs, permission levels, counts), TASKS.md and CHANGELOG.md so counts and verbs match the tree.
- [x] Run `cargo test --bin buffdeck buffy_agent` (55 passed), `cargo fmt --check` (0), `cargo clippy --all-targets -- -D warnings` (0), full `cargo test --bin buffdeck` (925 passed, 7 ignored) and `git diff --check` (0).
- [x] Tick this card C2 in rules/ROADMAP.md; no card follows it.

## Waiting: B2 SLICE-REL-1: release build and user walk

waiting on Nick: needs a push and an app restart, do with him awake

- [ ] Read rules/RULES.md, then docs/ONE-KANBAN.md for SLICE-REL-1 and `scripts/dual-os-hotpush.ps1`.
- [ ] Close the running app with the user (do not kill it unasked), then run `scripts/dual-os-hotpush.ps1 -Message "..."` so the release builds, pushes and exits 0.
- [ ] Start the release exe and confirm the window opens on HOME with 4 rail buttons; record the window ms and PID.
- [ ] Ask the user to walk the §6.1 slice checklist (or record "not viewed") and record the numbers in this file.
- [ ] Tick this card B2 in rules/ROADMAP.md and move card C1 steps into rules/TASKS.md.



## Done: B1 FALL-WIRE-1: live picker and busy blocker in the tick

- [x] Read rules/RULES.md, then docs/ONE-KANBAN.md for FALL-WIRE-1 and the fallback code in src/views_one/fallback.rs, src/app/tick/one.rs and src/app/tick/mod.rs.
- [x] Write failing planner tests for the fallback policy: throttle, hourly cap, blocklist, gates off, busy blocker and paid never chosen. First run: 8 of 9 and 9 of 10 failed.
- [x] Scan live CLI snapshots, apply the fallback policy and write keys only when both Freebuff acks and auto_model_fallback are on. `tick_one_fallback` runs in the tick after `tick_terms`; picker log goes to `fallback_log.jsonl` and the `[fallback]` log, busy blocker writes zero bytes and logs `moved to <next crew> (session busy)`.
- [x] Run `cargo test --bin buffdeck fallback`: 35 passed, 0 failed.
- [x] Run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`: exit 0 both.
- [x] Update docs/ONE-KANBAN.md and CHANGELOG.md for the live picker and busy blocker.
- [x] Tick this card B1 in rules/ROADMAP.md and move card B2 steps into rules/TASKS.md.

## Done: A4 agentview step 12: click-free chat path

- [x] Read rules/RULES.md, then docs/AGENTVIEW.md "Chats and chat-send: DESIGN step 8" and "Outbox delivery: DESIGN step 12", and the chat-send, lease and outbox delivery code in src/buffy_agent.rs.
- [x] Write a failing test for a full send to a fake Freebuff inbox that uses the outbox and a lease, with no `wake.py` call.
- [x] Make `chat-send` use a chat lease: reuse a live lease owned by the sender, take one when none is held, refuse while another owner holds it, and put the lease id in the result and the outbox line.
- [x] Make `deliver_outbox` inject only while the sender's chat lease is live; otherwise keep the line pending with the reason.
- [x] Run `cargo test --bin buffdeck buffy_agent`.
- [x] Run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.
- [x] Update docs/AGENTVIEW.md for the lease on `chat-send` and the delivery lease gate.
- [x] Tick this card A4 in rules/ROADMAP.md and move card B1 steps into rules/TASKS.md.

## Done: A3 agentview step 11: agent stats from the ledger

Met by commit 639fe05 before this card; no code change needed. `agent stats` has tests against a temp ledger; fmt, clippy and `cargo test --bin buffdeck buffy_agent` (53 passed) all pass.

## Done: A2 agentview step 10: HTTP control routes

- [x] Read rules/RULES.md, then docs/AGENTVIEW.md "HTTP and the alias: DESIGN step 10" and the existing agent HTTP route code in src/buffy_agent.rs and src/control.
- [x] Write failing tests for `GET /ctl/agent/view` and `POST /ctl/agent/do` with good and bad tokens.
- [x] Verify the routes use the existing control token auth and `agent_http_*` helpers on the loopback server.
- [x] Run `cargo test --bin buffdeck`.
- [x] Run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.
- [x] Update docs/AGENTVIEW.md with the HTTP routes, the alias and the next step number.
- [x] Tick this card A2 in rules/ROADMAP.md and move card A3 steps into rules/TASKS.md.

## Done: A1 agentview step 9: batch plan and bug report

- [x] Read rules/RULES.md, then docs/AGENTVIEW.md "Hooks for the next steps" and the existing batch/report code in src/buffy_agent.rs.
- [x] Write the failing test for a batch plan file that runs two verbs in order.
- [x] Add `--batch --file plan.json` parsing and run loop.
- [x] Add the `report-bug` verb that appends one line to `<loop>/agent/bugs.jsonl`.
- [x] Test that a bad plan line refuses the whole batch and writes no ledger line.
- [x] Test that `report-bug` redacts secrets before the write.
- [x] Run `cargo test --bin buffdeck buffy_agent`.
- [x] Run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.
- [x] Update docs/AGENTVIEW.md with the two new verbs and the next step number.
- [x] Tick this card A1 in rules/ROADMAP.md and move card A2 steps into rules/TASKS.md.

- [x] F1 VIS-TOKENS · ONE now maps the active theme to named colors in `src/views_one/style.rs`. Spacing uses 4, 8, 12, 16 and 24 px. Type runs from 10 to 20 px with 18 and 28 px line heights. The Unix palette stays the default. Normalizing the old fractional sizes makes headings and labels larger.

- [x] F2 VIS-HEADER · ONE gives the wordmark, layout switch, machine, live status, command menu, night control, bell and clock a shared baseline. Hover over a shortened PC name for its full text. The wider rail marks keyboard focus in amber.

- [x] F3 VIS-HOME · Projects lead HOME. Four slots share a row at 980 px and above, two at 600–979 px and one below 600 px. Hover for the directory. Search, folder opening, Start, Assistant, both worker panels and chat activity follow in reading order.

- [x] F4 VIS-BOARD · Seven columns fit from 1024 px. The ticket list scrolls beneath its column heading. Each card shows title, stage, time since the file changed and ID. Select a ticket to see the project detail and note composer above the board.

- [x] F5 VIS-TEAM · Crew and Freecode come first. Worker and queue totals separate failures from completions. Failed jobs show the available error after redaction. Free sources list their state and local reset time, or “Reset unknown” when no time is available.

- [x] F6 VIS-POLISH · Tab and Shift+Tab move between ONE controls. Amber marks keyboard focus. Pressed and hover feedback is immediate, including with reduced motion. Night mode uses Midnight without changing the saved theme. Windows check with temporary data and window messages, 1280×720 to 1024×640, minimize, restore and back. TEAM retained the scrolled Roles and Models section. Daylight and Midnight HOME and TEAM captures checked. No live overnight jobs started.

- [x] F7 VIS-DOCS · [ONE look guide and six release captures](../docs/LOOK.md) at 1360×900 with sample folders and workers. Windows release build passed with two existing tray warnings. Clippy passed with warnings denied. Full tests passed 1,114 with 7 ignored. Repository formatting still flags the original call at src/project/projmap.rs line 139. Group F left that protected file alone.
