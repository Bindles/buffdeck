Now: A4 agentview step 12: click-free chat path

- [ ] Read rules/RULES.md, then docs/AGENTVIEW.md "Chats and chat-send: DESIGN step 8" and "Outbox delivery: DESIGN step 12", and the chat-send, lease and outbox delivery code in src/buffy_agent.rs.
- [ ] Write a failing test for a full send to a fake Freebuff inbox that uses the outbox and a lease, with no `wake.py` call.
- [ ] Make `chat-send` use a chat lease: reuse a live lease owned by the sender, take one when none is held, refuse while another owner holds it, and put the lease id in the result and the outbox line.
- [ ] Make `deliver_outbox` inject only while the sender's chat lease is live; otherwise keep the line pending with the reason.
- [ ] Run `cargo test --bin buffdeck buffy_agent`.
- [ ] Run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.
- [ ] Update docs/AGENTVIEW.md for the lease on `chat-send` and the delivery lease gate.
- [ ] Tick this card A4 in rules/ROADMAP.md and move card B1 steps into rules/TASKS.md.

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
