# Roadmap: buffdeck

Goal: finish the agentview door and the ONE slice next cards from TASKS.md and docs/ONE-KANBAN.md.
Hours: 0 of 10 done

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

- [ ] B1 FALL-WIRE-1: live picker and busy blocker in the tick
  Scan live CLI snapshots, apply the fallback policy, and write keys only when both Freebuff acks and auto_model_fallback are on.
  files: src/app/tick/one.rs, src/app/tick/mod.rs, src/views_one/fallback.rs
  done when: planner tests cover throttle, hourly cap, blocklist, gates off, busy blocker and paid never chosen; clippy and fmt are clean.

- [ ] B2 SLICE-REL-1: release build and user walk
  Close the running app, build the release, start it, and record the walk of the ONE slice checklist.
  files: TASKS.md, scripts/dual-os-hotpush.ps1
  done when: the hotpush run exits 0 and the release window opens on HOME with 4 rail buttons; the numbers are recorded in TASKS.md.

- [ ] C1 WB8b: OpenCode and Kilo live spike notes
  Run the provider spike for OpenCode and Kilo in a temp home and record dates, commands and limits.
  files: docs/spikes/opencode.md, docs/spikes/kilo.md, docs/WORKBENCH-ROADMAP.md
  done when: both notes exist with checked date and URLs, and WORKBENCH-ROADMAP.md links them.

- [ ] C2 Docs truth pass after the agentview work
  Update TASKS.md, AGENTVIEW.md and CHANGELOG.md so counts and verbs match the tree.
  files: TASKS.md, docs/AGENTVIEW.md, CHANGELOG.md
  done when: `git diff --check` is clean and every agentview verb in the help text is in docs/AGENTVIEW.md.
