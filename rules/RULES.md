# Rules for buffdeck

The spec is the project docs: README.md, AGENTS.md, CORE-SPEC.md, docs/AGENTVIEW.md, docs/ONE-KANBAN.md and docs/WORKBENCH-ROADMAP.md.

- Freecode first for work. Freebuff for planning, review and merges.
- Read rules/RULES.md and rules/TASKS.md first. Open ROADMAP.md only when a card ends.
- Do the top unchecked step in rules/TASKS.md, then tick it.
- Write the test before the code. Tests before every commit.
- Run the narrow check for the card (`cargo test --bin buffdeck <filter>`, fmt, clippy). State what was and was not run.
- Small commits, clear messages. Keep existing screens and behavior unless a card says otherwise.
- Never touch real `~/.config/freebuff-desktop`, `~/.config/manicode`, `~/.config/buffdeck`, `~/.local` or `~/.codex`. Use temp homes and fake binaries.
- No secrets in logs, docs, tests or commits.
- Do not invent scope. Ask when unsure.
- When a card's acceptance tests pass, tick the card in ROADMAP.md and move the next card's steps into TASKS.md.
