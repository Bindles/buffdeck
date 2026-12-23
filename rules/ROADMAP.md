# Roadmap: buffdeck

Goal: finish the agentview door and the ONE slice next cards from TASKS.md and docs/ONE-KANBAN.md.
Hours: 27 of 30 done (Groups A and B: 7 of 10; Group C: 10h done; Group D: 10 of 10 done)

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

Group B hours: 7 of 10 done (B3-B6 safe done 7h; B2 and C1 need Nick 3h; no safe card open)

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

- [ ] C1 WB8b: OpenCode and Kilo live spike notes (2h)
  Run the provider spike for OpenCode and Kilo in a temp home and record dates, commands and limits.
  files: docs/spikes/opencode.md, docs/spikes/kilo.md, docs/WORKBENCH-ROADMAP.md
  done when: both notes exist with checked date and URLs, and WORKBENCH-ROADMAP.md links them; needs Nick: his OpenCode and Kilo provider sign-ins and the installed CLIs in a temp home.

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
