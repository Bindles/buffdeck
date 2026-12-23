Now: A1 agentview step 9: batch plan and bug report

- [ ] Read rules/RULES.md, then docs/AGENTVIEW.md "Hooks for the next steps" and the existing batch/report code in src/buffy_agent.rs.
- [ ] Write the failing test for a batch plan file that runs two verbs in order.
- [ ] Add `--batch --file plan.json` parsing and run loop.
- [ ] Add the `report-bug` verb that appends one line to `<loop>/agent/bugs.jsonl`.
- [ ] Test that a bad plan line refuses the whole batch and writes no ledger line.
- [ ] Test that `report-bug` redacts secrets before the write.
- [ ] Run `cargo test --bin buffdeck buffy_agent`.
- [ ] Run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.
- [ ] Update docs/AGENTVIEW.md with the two new verbs and the next step number.
- [ ] Tick this card A1 in rules/ROADMAP.md and move card A2 steps into rules/TASKS.md.
