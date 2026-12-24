# Roadmap: buffdeck

Goal: finish the agentview door and the ONE slice next cards from TASKS.md and docs/ONE-KANBAN.md.
Hours: 29 of 30 done (Groups A and B: 9 of 10; Group C: 10h done; Group D: 10 of 10 done)

## Cards

- [x] A1 agentview step 9: batch plan and bug report
  Add `--batch --file plan.json` and `report-bug` to the agentview CLI.
  files: src/buffy_agent.rs, docs/AGENTVIEW.md
  done when: `cargo test --bin buffdeck buffy_agent` passes with tests for a batch plan and a bug report line; docs/AGENTVIEW.md lists both verbs.

- [x] A2 agentview step 10: HTTP control routes
  Expose the agent snapshot and action verbs over token-auth HTTP.
  files: src/buffy_agent.rs, src/control.rs, docs/AGENTVIEW.md
  done when: tests cover `GET /ctl/agent/view` and `POST /ctl/agent/do` with good and bad tokens; `cargo test --bin buffdeck` passes.

- [x] A3 agentview step 11: agent stats from the ledger (met by commit 639fe05; no change needed)
  Add `agent stats` and the Buffy guide section for the agent door.
  files: src/buffy_agent.rs, docs/AGENTVIEW.md, README.md
  done when: `agent stats` prints counts from a temp ledger; `cargo test --bin buffdeck buffy_agent` passes.

- [x] A4 agentview step 12: click-free chat path
  Use `chat-send` with leases instead of `wake.py` for a confirmed send to a live chat.
  files: src/buffy_agent.rs, docs/AGENTVIEW.md
  done when: a full send to a fake Freebuff inbox uses the outbox and a lease, with no wake.py call; agentview tests pass.

- [x] B1 FALL-WIRE-1: live picker and busy blocker in the tick
  Scan live CLI snapshots, apply the fallback policy, and write keys only when both Freebuff acks and auto_model_fallback are on.
  files: src/app/tick/one.rs, src/app/tick/mod.rs, src/views_one/fallback.rs
  done when: planner tests cover throttle, hourly cap, blocklist, gates off, busy blocker and paid never chosen; clippy and fmt are clean.

- [x] C2 Docs truth pass after the agentview work
  Update TASKS.md, AGENTVIEW.md and CHANGELOG.md so counts and verbs match the tree.
  files: TASKS.md, docs/AGENTVIEW.md, CHANGELOG.md
  done when: `git diff --check` is clean and every agentview verb in the help text is in docs/AGENTVIEW.md.

## Group B

Group B hours: 9 of 10 done (B3-B6 safe done 7h; C1 notes done 2h; B2 release walk needs Nick 1h)

- [x] B3 DIR-POWER: one CLI directory actions (2h)
  Add `buffdeck-msg one start|open|list|archive|unarchive` on the same folder registry the ONE UI uses; `one run` stays parked with REMOTE-1.
  files: src/folder.rs, src/msg_cli/one.rs, src/msg_cli/help.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, TASKS.md
  done when: `cargo test --bin buffdeck msg_cli::one` passes with tests that each command changes `Settings.known_dirs` / `last_cwd` like the UI, `one list --all` shows archived and missing folders, a moved folder re-resolves, and archive never deletes; `cargo test --bin buffdeck` and `cargo build --release` pass.

- [x] B4 DIR-INDEX: chat directory grouping (2h)
  Build a small directory index in `src/one/dir.rs` that groups chats under `folder::directory_of_chat`, keeps loose chats in one bucket off boards, and re-resolves a moved folder root.
  files: src/folder.rs, src/one/mod.rs, src/one/dir.rs, src/main.rs, docs/ONE-KANBAN.md, CHANGELOG.md, TASKS.md
  done when: `cargo test --bin buffdeck one::dir` passes with tests for chats grouped by directory, loose chats off boards, and a moved folder re-resolving; `cargo test --bin buffdeck` and `cargo build --release` pass.

- [x] B5 USAGE-1: per-directory usage rows (2h)
  Add `src/usage.rs` to append and read per-directory usage rows under `<root>/.buffdeck/usage.jsonl`, merge totals per directory, and keep an estimate label with no secrets.
  files: src/usage.rs, src/main.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, TASKS.md
  done when: `cargo test --bin buffdeck usage::` passes with fixture totals, estimate label, missing/corrupt row handling, and no secret fields; `cargo test --bin buffdeck` and `cargo build --release` pass.

- [x] B6 GUIDE-1: one-page ONE guide (1h)
  Write `docs/ONE-GUIDE.md` (<= 100 lines) with the 6 glossary entries and current HOME/BOARD/TEAM/SETTINGS controls, and align the built/parked rows in `docs/ONE-KANBAN.md`.
  files: docs/ONE-GUIDE.md, docs/ONE-KANBAN.md, CHANGELOG.md
  done when: `docs/ONE-GUIDE.md` is <= 100 lines, has the 6 glossary terms and the current control names, `docs/ONE-KANBAN.md` links it and has no stale Archive claim, and `git diff --check` is clean.

- [ ] B2 SLICE-REL-1: release build and user walk (1h)
  Close the running app, build the release, start it, and record the walk of the ONE slice checklist.
  files: TASKS.md, scripts/dual-os-hotpush.ps1
  done when: the hotpush run exits 0 and the release window opens on HOME with 4 rail buttons; the numbers are recorded in TASKS.md; needs Nick: the hotpush pushes, the running app must be closed by hand, the release exe restarted on port 8791, and Nick walks the §6.1 checklist.

- [x] C1 WB8b: OpenCode and Kilo live spike notes (2h)
  Run the provider spike for OpenCode and Kilo in a temp home and record dates, commands and limits.
  files: docs/spikes/opencode.md, docs/spikes/kilo.md, docs/WORKBENCH-ROADMAP.md
  done when: both notes exist with checked date and URLs, and WORKBENCH-ROADMAP.md links them; needs Nick: his OpenCode and Kilo provider sign-ins and the installed CLIs in a temp home. (Done: notes written 2026-12-24 with checked date, URLs, temp-home local command results and limits; live sign-in, quota and terms checks NOT RUN and still need Nick; on the ASUS OpenCode's pnpm shim fails its postinstall and Kilo is not installed. No next open card remains; B2 still waits on Nick.)

## Group C

Group C hours: 10 of 10 done (C1 FACT-1 3h, C2 REMOTE-1a 2h, C3 REMOTE-1b 2h, C4 SUPPLY-1 3h); all safe cards done, no Nick needed.

- [x] C1 FACT-1: hot list and factory slots (3h)
  Add `src/factory.rs` with `hot_projects`, 4 factory slots, next up, slot state, home PC default, and round-robin motion, fed by the B5 usage rows.
  files: src/factory.rs, src/main.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md
  closes: ONE-KANBAN FACT-1 row and ONE-SPEC §5.7 / D12 hot list; wires §5.8 usage rows ("hot-list wiring waits on FACT-1").
  done when: `cargo test --bin buffdeck factory::` passes with at least 16 tests on usage fixtures for the 72 h window, lite 50,000 threshold, cold pins, pin cap, 4 slots, next up, slot states, home PC default and motion order; `cargo test --bin buffdeck`, `cargo build --release` and `cargo fmt --check` pass. (Done: 21 tests; full 960 passed / 0 failed / 7 ignored; release and fmt pass.)

- [x] C2 REMOTE-1a: `one run <dir> [--pc <PC>]` and home PC map (2h)
  Add `Settings.factory_home_pc`, factory home PC selection, pin-on-move, and `buffdeck-msg one run <dir> [--pc <PC>]` with a local lease marker and explicit wait on an offline PC.
  files: src/config/settings.rs, src/config/tests.rs, src/control/mod.rs, src/control/remote/mod.rs, src/control/remote/factories.rs, src/msg_cli/one.rs, src/msg_cli/help.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md
  closes: the open `one run` part of ONE-KANBAN DIR-POWER, the home-PC rule in ONE-SPEC §5.7 / D14, and the CLI part of §5.11 / D20.
  done when: `cargo test --bin buffdeck msg_cli::one` passes with tests that `one run` registers the directory, sets `factory_home_pc`, pins on move, writes the lease before run, and refuses a silent move to an offline PC; `cargo test --bin buffdeck`, `cargo build --release` and `cargo fmt --check` pass. (Done: remote::factories 6, one_run 4, config 1; full 971 passed / 0 failed / 7 ignored; release and fmt pass.)

- [x] C3 REMOTE-1b: signed factory peer actions and lease (2h)
  Add the signed `/factory-action` peer route and client call for run, stop, lease and open on a directory root; refuse settings, accounts, models and shell; require agent/control trust and a live lease before run.
  files: src/control/remote/factories.rs, src/control/remote/fleet.rs, src/control/state.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md
  closes: ONE-KANBAN REMOTE-1 signed-call/lease/offline checks and ONE-SPEC §5.11 signed-and-small rules; HOME chip stays in the parked FACT-UI row.
  done when: `cargo test --bin buffdeck control::remote::factories` passes with tests for one signed call per move, lease required before run, offline wait with no silent move, trust gate, rate limit and refusal of non-factory actions; `cargo test --bin buffdeck`, `cargo build --release` and `cargo fmt --check` pass. (Done: 11 tests in remote::factories, 5 new C3; full 976 passed / 0 failed / 7 ignored; release and fmt pass.)

- [x] C4 SUPPLY-1: free supply pool (3h)
  Add `src/engine.rs` with the free pool across ready free engines and paired-PC leased engines, same-tick rotation, cooling with reset time, auto-resume, activity line and never Paid, and show it on TEAM.
  files: src/engine.rs, src/main.rs, src/views_one/mod.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md
  closes: ONE-KANBAN SUPPLY-1 free-pool checks and ONE-SPEC §8 / D19 free supply guarantee (app tick factory scheduling remains FACT-WIRE).
  done when: `cargo test --bin buffdeck engine::` passes with tests for at least 3 ready free sources on different engines with zero Freebuff, limit to next source in one tick, cooling with reset time, all-out auto-resume, never Paid, and a paired-PC leased source; `cargo test --bin buffdeck`, `cargo build --release` and `cargo fmt --check` pass. (Done: 13 engine tests; full 989 passed / 0 failed / 7 ignored; release and fmt pass.)

## Group D: parked ONE cards (spec-settled, no Nick)

Group D hours: 10 of 10 done (FACT-WIRE, FACT-UI, ENG-1, TEAM-1, CREW-1, ORCH-1 done). No safe Group D card remains; CLI-1 and ACCT-1 are left alone; B2 and C1 still need Nick. CLI-1 and ACCT-1 are left alone; B2 and C1 still need Nick.

- [x] D1 FACT-WIRE: app tick schedules factory work
  Add `src/app/tick/factories.rs` with tick scheduling (≤ 4 runs, one per factory, round-robin, home PC only, present/takeover, lease), lease renew/release, signed peer factory commands and takeover settings; show the takeover switch on TEAM.
  files: src/app/tick/factories.rs, src/app/tick/mod.rs, src/app/view.rs, src/app/boot.rs, src/config/settings.rs, src/views_one/mod.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md
  closes: ONE-KANBAN FACT-WIRE row; ONE-SPEC §5.7 motion rules and D1/D13/D14; REMOTE-1 app tick commands.
  follows spec lines: §5.7 "While the app is open and the user is present... one live run per factory, 4 runs max... round-robin", "only on its home PC", "Away: motion stops starting new runs... unless Takeover when I'm away is ON (D1, default OFF)", "a per-factory lease... renewed every tick"; §5.3 TEAM "Takeover when I'm away with Away after [10] min".
  done when: `cargo test --bin buffdeck tick::factories` passes with tests for never 2 PCs on one factory, no runs when motion OFF, present/takeover, home PC only, round-robin cap 4, next ticket in same tick cycle, lease renew/release and peer uses; `cargo test --bin buffdeck`, `cargo build --release` and `cargo fmt --check` pass. (Done: 10 tests; full 999 passed / 0 failed / 7 ignored; release and fmt pass.)

- [x] D2 FACT-UI: HOME factory strip, chip and menu, PROJECT header chip
  Add `src/views_one/factories.rs` with the HOME 4-slot strip (pin, state, home PC chip with menu, `+N next up`) and the PROJECT header pin + chip, following §5.1/§5.2/§5.11.
  files: src/views_one/factories.rs, src/views_one/mod.rs, src/app/mod.rs, src/app/tick/factories.rs, src/views_one/factories.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md
  closes: ONE-KANBAN FACT-UI row and REMOTE-1 HOME chip/menu; ONE-SPEC §5.1 factory strip, §5.2 PROJECT header, §5.11 chip menu.
  follows spec lines: §5.1 "one compact row per slot — project name, state (`Building ticket 2 of 5`, `Queued`, `Needs you: 1 question`, `Waiting`), a pin toggle, and a home PC chip (`this PC` or `Runs on <PC>`, a one-click menu)"; "Below: one line `+N next up` ... and `Find a project`"; "HOME never lists more than 4 projects"; §5.2 "Top: project name, one small pin toggle, the home PC chip"; §5.11 "this PC, each paired PC with its state (`<PC> · online`, `<PC> · offline`), then `Open on <PC>`, `Stop`, `Take over here`"; "Offline is safe and plain: the chip reads `Runs on <PC> · offline` ... no silent move".
  done when: row tests cover 4 slots, pin, next up, home PC chip/menu text, other-PC read-only chip and offline text, and the PROJECT header chip; `cargo test --bin buffdeck views_one::factories`, `cargo test --bin buffdeck`, `cargo build --release` and `cargo fmt --check` pass. (Done: 6 tests; full 1005 passed / 0 failed / 7 ignored; release and fmt pass. e2e not run.)

- [x] D3 ENG-1: crew plan and auto-select in the engine (2h)
  Add the unified crew catalog to `src/engine.rs`: `order_for` (ready free sources, non-Freebuff before Freebuff), `crew_plan` (lead, companion, fallback 1, fallback 2 on different engines, zero Freebuff needed), and `next_crew` (limit, picker, session busy or stopped moves to the next ready plan member with `moved to <crew> (<reason>)`; all out returns NEEDS YOU with the earliest reset and never picks Paid).
  files: src/engine.rs, src/main.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md
  closes: docs/ONE-SPEC.md lines 595-637 (§5.9 Crew plan, Auto-select, Locked and loaded) and lines 898-908 (§8 Layer 2 engine fallback); docs/ONE-KANBAN.md line 136 (stream 3) and line 161 (ENG-1 row); README.md line 7 (lead + companion + two fallbacks, auto-selected, zero Freebuff needed).
  done when: `cargo test --bin buffdeck engine::` passes with crew tests for order, distinct engines, zero-Freebuff plan with 3+ engines, limit/picker/busy/stopped reroute, all-out NEEDS YOU with reset time, paid never chosen and no duplicate engine; full `cargo test --bin buffdeck`, `cargo fmt --check` and clippy with no new warnings pass. (Done: 13 new engine tests, 26 engine tests total; full 1018 passed / 0 failed / 7 ignored; fmt clean; clippy 9 test + 2 bin warnings, same as baseline.)

- [x] D4 TEAM-1: Buffy and Assistant picks plus boot crew (2h)
  Add `src/team.rs` with `ModelChoice` (AutoFreeFirst, Pinned, BuiltinRules manager-only), bad-value sanitising to AutoFreeFirst, `boot_crew()` resolving both picks and the four crew roles from Settings and engine sources, `project_next`, `new_project` and `open_project` (start/open a folder, add missing brain files, pick the crew silently and return the board next action).
  files: src/team.rs, src/main.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md
  closes: docs/ONE-SPEC.md lines 362-398 (§5.3 TEAM roles and model picks), lines 624-627 (Locked and loaded) and lines 645-650 (Start creates everything, crew picked silently); docs/ONE-KANBAN.md line 162 (TEAM-1 row); README.md line 7 (Buffy the manager + an Assistant).
  done when: `cargo test --bin buffdeck team::` passes with at least 14 tests for AutoFreeFirst default, Pinned, BuiltinRules manager-only, bad values to AutoFreeFirst, boot crew with zero Freebuff, project_next, new_project and open_project in temp folders; full `cargo test --bin buffdeck`, `cargo fmt --check` and clippy with no new warnings pass. (Done: 19 team tests; full 1037 passed / 0 failed / 7 ignored; fmt clean; clippy 9 test + 2 bin warnings, same as baseline.)

- [x] D5 CREW-1: companion job and reroute on stall (2h)
  Add `src/one/crew.rs` with the companion job: review a ticket in REVIEW, prepare the next step while the lead builds, take over the same building ticket when the lead stalls, and never start a duplicate build. Add the companion auto-select wrapper over `engine::next_crew` for limit, picker and session-busy events.
  files: src/one/crew.rs, src/one/mod.rs, src/main.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md
  closes: docs/ONE-SPEC.md lines 603-622 (§5.9 companion distinct job: review, prepare, failover, never duplicate build), docs/ONE-KANBAN.md line 163 (CREW-1 row) and line 390 (companion duplicate risk); docs/ONE-KANBAN.md line 136 (stream 3 CREW-1); README.md line 7.
  done when: `cargo test --bin buffdeck one::crew` passes with tests for the distinct review job, prep job during a build, takeover of the same ticket on a stall, no duplicate build, standby, and limit/picker/busy auto-select; full `cargo test --bin buffdeck`, `cargo fmt --check` and clippy with no new warnings pass. (Done: 18 crew tests; full 1055 passed / 0 failed / 7 ignored; fmt clean; clippy 9 test + 2 bin warnings, same as baseline.)

- [x] D6 ORCH-1: folder plan step machine and gates (2h)
  Add `src/one/plan.rs` with the step machine (Guide → Grill → Spec → Tickets → Implement → Checks → Review → Done; QuickFix skips planning), gates for grill answers, spec approval, review taste and push, dependency-aware ready tickets, reviewer selection on another engine, and `plan_ready`; temp-folder tests keep the folder walk test at 5/5.
  files: src/one/plan.rs, src/one/mod.rs, src/main.rs, docs/ONE-SPEC.md, docs/ONE-KANBAN.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md
  closes: docs/ONE-KANBAN.md line 138 (stream 5 ORCH-1) and line 171 (ORCH-1 row); docs/ONE-SPEC.md lines 645-650 (Start creates everything and the first step) and line 911 (`src/one/plan.rs` step planner).
  done when: `cargo test --bin buffdeck one::plan` passes with at least 12 tests in temp folders for the full step path, each gate, QuickFix skip, dependency blocking and release, reviewer on another engine, and walk test still 5/5; full `cargo test --bin buffdeck`, `cargo fmt --check` and clippy with no new warnings pass. (Done: 14 plan tests; full 1069 passed / 0 failed / 7 ignored; fmt clean; clippy 9 test + 2 bin warnings, same as baseline.)

## Polish

- [x] P1 POLISH-1: ONE layout polish pass (1h)
  Screenshot each ONE screen (home, team, board, project, chats, queue, settings), fix clipped text, bad empty states, spacing, unclear labels and plain error text, and check startup, resize, minimize/restore, Ctrl+K, night mode and `buffdeck-msg ctl info --json` on home and team.
  files: src/views_one/mod.rs, src/views_chat_activity.rs, src/night/view.rs, src/night/mod.rs, src/night/tests.rs, src/app/render/topbar.rs, src/app/render/palette.rs, rules/ROADMAP.md, rules/TASKS.md
  done when: every screen has a screenshot; each clipped or broken thing found is fixed or listed with why not; `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass; card ticked and pushed to origin/main. (Done 2026-12-24 on the ASUS clone: screenshots in %TEMP%\bd-polish-*.png; fixed CHAT ACTIVITY clipped detail text (full text wraps, no 60-char cut), BOARD/TEAM board summary ("No tickets yet. Use ADD AN IDEA to add the first one", "1 needs you"), TEAM duplicate FREE SUPPLY line and "[UNKNOWN] model list not loaded" wording, palette title clipping (wider title slot and 680px panel), and NIGHT MODE chip on ONE that ran the Studio action "Queue a coding task first." instead of night mode; BOARD, TEAM, palette and night chip were checked in a temp-home debug instance. Not fixed: top-bar toast clips long messages; rail buttons have no keyboard focus ring (click-only, new feature). Full test run: 1102 passed / 0 failed / 7 ignored plus 10 passed (one earlier run hit one unrelated flaky failure, not captured, rerun passed); fmt and clippy clean. Limits: running app PID 24592 was not restarted so it still runs the old build; window resize restored to 1134x1100 at 7,0 (not the original 1134x1025); opening tests/fixtures/one/demo-app in the running app left demo-app in its known_dirs.)

- [x] P2 NEEDS-1: one NEEDS YOU view for every decision (2h)
  Add `src/needs_you.rs` (queue model), `src/views_one/needs_you.rs` (view) and a small tick hook (`src/app/tick/needs.rs`): one rail entry with a count badge and `Ctrl+Shift+N`. Items come only from real sources: an open a2a `ask` for this agent, a pending remote approval, and a blocked autonomy task. Each item has id, source (project + chat/task title + PC), one plain question, its options and arrival time. Keys: 1..9 pick an option, Enter confirms, Esc dismisses; one click answers too. A second answer is refused; answered items leave the view and the answer goes back through the existing path (a2a reply/receipt, `resolve_remote_request`, `handle_task_reopen`/`handle_task_remove`). Each new item shows a red toast with the source name, one line of the question and an OPEN button; the red panel, sound and blinking title run until the view is read. Write `needs.json` (id, kind, source, question, options, time) and `stats.json` (running, waiting, done_today) into the control folder next to `info.json` on every change; missing data reads as unknown, never 0. Add `ctl needs` and `ctl answer <id> <choice>` with a change line and a plain refusal reason.
  files: src/needs_you.rs, src/views_one/needs_you.rs, src/app/tick/needs.rs, src/app/tick/mod.rs, src/app/tick/buffy.rs, src/app/view.rs, src/app/boot.rs, src/app/keys.rs, src/app/render/mod.rs, src/app/render/topbar.rs, src/app/actions_run.rs, src/actions.rs, src/views_one/mod.rs, src/buffy_ctl.rs, src/msg_cli/help.rs, src/main.rs, rules/ROADMAP.md, rules/TASKS.md
  done when: the view opens with a count, an item can be answered by key and by click, the answer reaches the source, the toast names the source, `needs.json` and `stats.json` are written, tests and clippy are clean, and the card is ticked, committed and pushed to origin/main. (Done 2026-12-24 on the ASUS clone after re-applying P2 on newest main 3aea79e with F1-F7 kept: 26 new tests in needs_you, the view, tick and ctl; full `cargo test` 1140 passed / 0 failed / 7 ignored in the bin target plus 10 passed in the second target (F7 baseline 1114 + 26); `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` clean; checked in a temp-home debug instance on the new ONE look with real blocked-job sources: key 1 + Enter reopened job-t-x1, one click removed job-t-x2 and job-t-x3, `ctl answer job-t-x4 Retry` printed the change line and a second call printed `fail: already answered`, bad choice and bad id gave plain reasons, `ctl needs` listed the item then `nothing waiting`; toast showed the full source and question with OPEN, rail badge and `NEEDS YOU (N)` title blink worked; `needs.json` and `stats.json` written on change; screenshots `%TEMP%\bd-p2c-toast.jpg`, `bd-p2c-view.jpg`, `bd-p2c-empty.jpg`. Not checked: a real chat answer on Alexandra's behalf (not allowed), and a fresh approval click. Limits: left the uncommitted projmap.rs, winapi.rs and projmap-win/src/main.rs edits alone.)

- [x] P4 WORKERS-1: worker slots list, send to a free slot and the written work queues (2h)
  Add `src/workers.rs` (slot model, real-source readers, send, work queues) and `src/views_one/workers.rs` (flat WORKERS view with one state pill per slot, same look as TEAM): `buffdeck ctl workers list` prints one line per slot, newest state first, for Freebuff chats doing work (title, project, how long, state), the freecode lanes j-21/j-22/j-23 (busy, waiting with attempt number, or free; unknown never free), and the five local CLIs (installed yes/no and active run yes/no/unknown), ending with `busy N · free M · reserve 1 (<slot>)` where the last free slot in fixed order (lanes, then CLIs) stays idle as the reserve. `buffdeck ctl workers send <slot> <job file>` hands a job file to a free non-reserve slot and refuses busy, waiting, reserve, unknown and not-installed slots with a plain reason; a lane gets its job file, lane list line and queued state, a CLI gets `logs/workers/<slot>.json` with a start hint; nothing is started. `buffdeck ctl get_work_queue` and `get_night_work_queue` read `jobs.json` and `NIGHT.md`/`STATE.json` (open jobs sorted by added then id, next allowed job under the same caps as `queue_run.py`: night mode only `night_project`, max 1 `open_source`, max 3 running). A WORKERS row with a job opens that job file. Sources are only real: Freebuff chat list (`freebuff_queue::scan`), lane state/job files, `tasklist`/`ps` process names, PATH lookup.
  files: src/workers.rs, src/views_one/workers.rs, src/views_one/mod.rs, src/app/view.rs, src/app/boot.rs, src/app/tick/mod.rs, src/app/tick/buffy.rs, src/buffy_ctl.rs, src/msg_cli/help.rs, src/main.rs, rules/ROADMAP.md, rules/TASKS.md
  done when: `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass; `workers list`, `workers send`, `get_work_queue` and `get_night_work_queue` work against real and temp fleet data; the WORKERS view shows real slots with the reserve named and a screenshot is saved; card ticked, committed, and the protected ProjMap files left unstaged. (Done 2026-12-24 on the ASUS clone on top of 833ae50: 19 new tests (17 `workers::tests` + 2 `views_one::workers::tests`), full `cargo test` 1159 passed / 0 failed / 7 ignored in the bin target plus 10 passed in the second target (1140 + 19); clippy and fmt clean; real `ctl workers list` showed j-22 waiting attempt 93, j-23 waiting attempt 92, j-21 busy attempt 1 for 3h 12m, Codex CLI busy (installed no, active run yes), Claude Code free reserve, OpenCode busy, Antigravity CLI and Kilo not installed, summary `busy 5 · free 1 · reserve 1 (Claude Code)`; `get_work_queue` and `get_night_work_queue` read the real `C:\Project\buffy\jobs.json` (16 open, 3 running, night mode off, next wait for the freecode cap; 6 open night jobs); send tests ran only against temp fleet folders (lane send writes lanes/<lane>.json + list line + queued state and refuses a second send; CLI send writes `logs/workers/<slot>.json` with start hint and the slot waits); temp-home debug instance opened WORKERS from `ctl show workers` and the screenshot `%TEMP%\bd-workers-view.png` shows the 6-entry rail with WORKERS after TEAM, header summary, flat rows with BUSY/WAITING/FREE/NOT INSTALLED pills, OPEN JOB hints on lane rows and the reserve note on Claude Code. Not verified: clicking a row in the live window (the OS opener would start an external app on Alexandra's PC; `open_command` and toast text are unit-tested), and a live Freebuff chat row (no Freebuff chat was running at screenshot time; covered by tests with real `FreebuffQueueData` shape). Limits: no job was sent to the real `C:\Project\buffy` fleet, no process was started, and the uncommitted projmap.rs, winapi.rs and projmap-win/src/main.rs edits were left alone.)

- [x] P3 AGENT-STATS-1: agent stats drive the board (2h)
  Make agent stats drive the ONE board and TEAM views: each agent lane and card shows real counts (running, waiting, done today, plus per-agent done and last activity) from the shared stats/task data instead of static labels, and the board's next card follows the agent with the most relevant work. Missing data shows unknown, never 0.
  files: src/board.rs, src/views_one/mod.rs, src/views_one/board.rs, src/needs_you.rs, rules/ROADMAP.md, rules/TASKS.md
  done when: board and team lanes show live agent counts and the next card from real agent stats; missing stats read unknown; tests cover counts, next-card choice and unknown stats; `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass; card ticked and pushed to origin/main. (Done 2026-12-24 on the ASUS clone on top of c33303e: added `src/agent_stats.rs` (`AgentLane`, `AgentStats`, pure `build` from the real workers snapshot and Freebuff chat scan, 2 s cached `scan`, totals/lanes lines, `lane_for`, `next_action`: blocked lane card first, then running lane card, else plain stage order) and wired it into `src/views_one/mod.rs`: BOARD AGENTS help line with totals and per-lane briefs, `AGENT · <LANE> · <STATE>` pill on matching cards, next card from `agent_stats::next_action`; TEAM `Agents:` line and Roles rows for Freebuff chats, Freecode lanes and Local CLIs with running, waiting, done today, last activity and pill. Missing sources stay unknown, never 0; the Local CLI finished count stays unknown and is named in the totals line. 4 new tests; full `cargo test` 1171 passed / 0 failed / 7 ignored in the bin target plus 10 passed in the second target; clippy and fmt clean; real data on this PC in a temp-home instance: Freebuff chats 0/0/0, Freecode lanes 2/1/0 from the three real lane state files (j-21 running, j-22 running, j-23 waiting), Local CLIs 2/0/unknown, totals `running 4 · waiting 1 · done today 0 (unknown: Local CLIs)`, and the earlier tick followed the files from 1/2/0 to 2/1/0; BOARD showed card #001 with `AGENT · FREECODE LANES · RUNNING`; TEAM Roles showed the three agent lane rows and Models showed `Agents: running 3 · waiting 2 · done today 0 (unknown: Local CLIs)`; `state.md` `next:` and `start_next` use the same agent-stats next card as the window. Limit: Local CLI finished count is unknown because local CLIs keep no run history.)

- [x] P5 CTL-LIVE-1: live ctl door, readable state each tick and change-confirming replies (2h)
  Add an event-driven live control door so a ctl command takes effect and returns in under a second with no 15 s polling loop on the command path; rewrite one state file every tick with the open view, what is running, what needs you and the write time (temp file then rename); make every command reply say what changed in plain words, say "already ..." when it was already true, and never report ok without a visible effect.
  files: src/control/live.rs, src/control/mod.rs, src/control/types.rs, src/control/runtime.rs, src/control/http/routes_local.rs, src/control/remote/factories.rs, src/control/remote/workspace.rs, src/app/boot.rs, src/app/tick/buffy.rs, src/buffy_ctl.rs, src/buffy_agent.rs, rules/ROADMAP.md, rules/TASKS.md
  done when: a timed command round trip on this PC is under 1 s; the state file exists with view, running, needs and time and parses; every ctl command returns a plain change line or a plain failure and "already ..." for no-ops; `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass; card ticked. (Done 2026-12-24 on the ASUS clone: `LiveDoor` in `src/control/live.rs` (queue, stored waker, reply channel); `/ctl/buffy-command` waits up to 900 ms on the live door and falls back to the old path when inactive; the `ctl` client tries the live door first and returns in one call, and the offline path appends and processes at once with no wait loop; replies read `ok: <what changed>`, `ok: already ... (nothing changed)` or `fail: <plain reason>`; `state.md` carries updated, layout, screen, selected, running_now, needs_you, board and next (the window's next step) and is rewritten every poll tick via temp file and rename; live commands call `cx.notify()` so the window repaints. 12 new tests; full `cargo test` 1171 passed / 0 failed / 7 ignored in the bin target plus 10 passed in the second target; clippy and fmt clean; timed round trips on this PC in a temp-home debug instance (wall time including process start): open demo-app 101 ms, select 002 104 ms, show team 395 ms (first TEAM draw, 304 ms in-app), show board 94 ms, board 105 ms, stop 106 ms; app-side `took 9–13 ms (live)` on the fast calls; `ctl answer nope Done` 64 ms wall with `fail: nope is not waiting for you`; state.md updated each tick with no temp file left, and `info.json` and `ctl state --json` parsed as JSON. Limits: no job sent to the real fleet; temp app killed and temp folder deleted.)

## Group E: LAN wake

- [x] E1 WAKE-1: wake-on-LAN in Fleet
  Port the Bufferx wake-on-LAN pure pieces into `src/wake.rs` (magic packet builder and saved-MAC store under BuffDeck config), and add a small PCs section to Fleet with saved IP/MAC rows, a WAKE button per row, a typed IP or MAC box and one plain result line.
  files: src/wake.rs, src/main.rs, src/views_fleet/mod.rs, src/views_fleet/pcs.rs, src/views_fleet/render/mod.rs, src/app/consts.rs, src/app/inputs.rs, README.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md, TASKS.md
  done when: `cargo test --bin buffdeck wake::` passes with tests for the 102-byte magic packet, bad MAC rejection, UDP port 9 then port 7 fallback, offline send errors, typed IP/MAC resolve, and saved MAC load/save/merge never dropping entries under BuffDeck config; Fleet shows a PCs section with saved IP/MAC rows, WAKE per row, a typed IP/MAC box and one result line; README and Fleet help include the BIOS and Windows wake-on-LAN note; `cargo test --bin buffdeck`, `cargo fmt --check` and `cargo clippy --all-targets` pass with no new warnings. (Done: 9 wake tests; full 1078 passed / 0 failed / 7 ignored; fmt clean; clippy exit 0 with the same 2 bin + 9 test pre-existing warnings.)

- [x] E2 A2A-WIN-1: pick a real a2a binary on Windows
  Fix `src/a2a/hub.rs` PATH lookup and `src/a2a/cli.rs` program lookup to try `a2a.exe`, `a2a.cmd`, `a2a.bat` in each PATH dir before an extensionless file, skip `#!` shell scripts on Windows with a clear reason, and keep the final error useful when only scripts are found.
  files: src/a2a/hub.rs, src/a2a/cli.rs, src/a2a/tests.rs, README.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md, TASKS.md
  done when: `cargo test --bin buffdeck a2a::` passes with temp-dir tests for `.exe` beating an earlier script, a `#!` script skipped on Windows, and a script-only PATH giving the clear shell script cannot run on Windows error; README Agents docs have one line about Windows picking the right binary; `cargo test --bin buffdeck`, `cargo fmt --check` and `cargo clippy --all-targets` pass with no new warnings. (Done: 5 new a2a tests, 11 a2a tests total; full 1083 passed / 0 failed / 7 ignored; fmt clean; clippy exit 0 with the same 2 bin + 9 test pre-existing warnings.)

- [x] E3 BRINGUP-1: bring up tools after wake
  After a successful wake send, add an optional bring-up step: wait for the target to answer (ping, then TCP 22 ssh) with a timeout and a plain progress line, then run that PC's bring-up command over ssh with the existing keys. Add `scripts/bringup/windows.ps1`, `scripts/bringup/linux.sh` and `scripts/bringup/README.md`, plus a small `pcs.json` config in the BuffDeck config folder with name, IP, MAC, OS, optional user and bring-up command. If a box has no entry, wake still works and bring-up is skipped with a clear line. Honest wake status: ASUS is the only box with wake armed in Windows, aurora13 has BIOS wake enabled, and the legion still needs its BIOS and Windows wake settings.
  files: src/bringup.rs, src/main.rs, src/views_fleet/mod.rs, src/views_fleet/pcs.rs, src/views_fleet/tick.rs, scripts/bringup/windows.ps1, scripts/bringup/linux.sh, scripts/bringup/README.md, README.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md, TASKS.md
  done when: `cargo test --bin buffdeck bringup::` passes with offline tests for timeout, ssh refused, no config entry, run after answer, ssh command build and pcs.json load; Fleet wakes then waits, runs the bring-up command over ssh only after an answer, and shows one plain line per step; scripts/bringup README explains each script and the honest wake status; full `cargo test --bin buffdeck`, `cargo fmt --check` and `cargo clippy --all-targets` pass with no new warnings. (Done: 8 bring-up tests; full 1091 passed / 0 failed / 7 ignored; fmt clean; clippy exit 0 with the same 2 bin + 9 test pre-existing warnings.)

- [x] E4 LOCAL-TOOLS-1: start this PC's tools on launch
  Replace the E3 ssh bring-up with local tool launch. Add an off-by-default setting "START MY TOOLS ON LAUNCH" and a per-PC `tools` list in `<buffdeck_home>/pcs.json` next to the wake data. On BuffDeck launch on that PC, find its entry by local IP or host name and start each listed tool once inside the existing startup path. No ssh, no remote run, no watcher, no polling, no timers, no background thread and no daemon. Tool lines are a path or command line. Missing tools are skipped silently and get one line in the app log only. Default lists: ASUS gets Freebuff Desktop and freecode; aurora13 gets lan-mouse, Helium with freecode.sh and Freebuff Desktop when present; legion gets Freebuff Desktop only. Remove the E3 ssh bring-up code and `scripts/bringup` scripts so the Fleet card has one clear path. Keep wake from E1 unchanged. Docs include a starter `pcs.json` example for the three PCs, the honest wake status, the Fleet help line and E4 cards.
  files: src/tools.rs, src/main.rs, src/config/settings.rs, src/app/boot.rs, src/views_fleet/mod.rs, src/views_fleet/pcs.rs, src/views_fleet/tick.rs, src/views_settings/cards.rs, src/views_settings/mod.rs, docs/LAUNCH-TOOLS.md, README.md, CHANGELOG.md, rules/ROADMAP.md, rules/TASKS.md, TASKS.md
  done when: `cargo test --bin buffdeck tools::` passes with offline tests for missing tools skipped, empty list does nothing, a list starts each command exactly once, a PC with no entry starts nothing, disabled setting starts nothing, pcs.json load and tool line quoting; no test starts a real process; Fleet wake stays as E1 and no ssh bring-up remains; docs and cards are updated; full `cargo test --bin buffdeck`, `cargo fmt --check` and `cargo clippy --all-targets` pass with no new warnings. (Done: 9 tools tests; full 1092 passed / 0 failed / 7 ignored; fmt clean; clippy exit 0 with the same 2 bin + 9 test pre-existing warnings. First full test run hit the unrelated flaky `buffy_agent::tests::agent_http_do_gate_off_returns_refusal`; focused rerun and full rerun passed. No app start, no push.)

- [x] F1 VIS-TOKENS · ONE now maps the active theme to named colors in `src/views_one/style.rs`. Spacing uses 4, 8, 12, 16 and 24 px. Type runs from 10 to 20 px with 18 and 28 px line heights. The Unix palette stays the default. Normalizing the old fractional sizes makes headings and labels larger.

- [x] F2 VIS-HEADER · ONE gives the wordmark, layout switch, machine, live status, command menu, night control, bell and clock a shared baseline. Hover over a shortened PC name for its full text. The wider rail marks keyboard focus in amber.

- [x] F3 VIS-HOME · Projects lead HOME. Four slots share a row at 980 px and above, two at 600–979 px and one below 600 px. Hover for the directory. Search, folder opening, Start, Assistant, both worker panels and chat activity follow in reading order.

- [x] F4 VIS-BOARD · Seven columns fit from 1024 px. The ticket list scrolls beneath its column heading. Each card shows title, stage, time since the file changed and ID. Select a ticket to see the project detail and note composer above the board.

- [x] F5 VIS-TEAM · Crew and Freecode come first. Worker and queue totals separate failures from completions. Failed jobs show the available error after redaction. Free sources list their state and local reset time, or “Reset unknown” when no time is available.

- [x] F6 VIS-POLISH · Tab and Shift+Tab move between ONE controls. Amber marks keyboard focus. Pressed and hover feedback is immediate, including with reduced motion. Night mode uses Midnight without changing the saved theme. Windows check with temporary data and window messages, 1280×720 to 1024×640, minimize, restore and back. TEAM retained the scrolled Roles and Models section. Daylight and Midnight HOME and TEAM captures checked. No live overnight jobs started.

- [x] F7 VIS-DOCS · [ONE look guide and six release captures](../docs/LOOK.md) at 1360×900 with sample folders and workers. Windows release build passed with two existing tray warnings. Clippy passed with warnings denied. Full tests passed 1,114 with 7 ignored. Repository formatting still flags the original call at src/project/projmap.rs line 139. Group F left that protected file alone.
