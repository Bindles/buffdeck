Now: A2 agentview step 10: HTTP control routes

- [ ] Read rules/RULES.md, then docs/AGENTVIEW.md "HTTP and the alias: DESIGN step 10" and the existing agent HTTP route code in src/buffy_agent.rs and src/control.
- [ ] Write failing tests for `GET /ctl/agent/view` and `POST /ctl/agent/do` with good and bad tokens.
- [ ] Verify the routes use the existing control token auth and `agent_http_*` helpers on the loopback server.
- [ ] Run `cargo test --bin buffdeck`.
- [ ] Run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.
- [ ] Update docs/AGENTVIEW.md with the HTTP routes, the alias and the next step number.
- [ ] Tick this card A2 in rules/ROADMAP.md and move card A3 steps into rules/TASKS.md.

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
