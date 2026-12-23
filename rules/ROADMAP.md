# Roadmap: buffdeck

Goal: finish the agentview door and the ONE slice next cards from TASKS.md and docs/ONE-KANBAN.md.
Hours: 7 of 10 done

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
