# Rules for projmap

The spec is projmap-win/README.md. ProjMap is a separate app; it lives inside the buffdeck repo folder.

- Freecode first for work. Freebuff for planning, review and merges.
- Read rules/RULES.md and rules/TASKS.md first. Open ROADMAP.md only when a card ends.
- Do the top unchecked step in rules/TASKS.md, then tick it.
- Tests before commit. Run `cargo test --manifest-path projmap-win/Cargo.toml` and fmt.
- Do not start a visible ProjMap window in tests. Use temp folders and fake process output.
- Small commits. Do not touch BuffDeck source unless a card says so.
- No new dependency unless the card states why.
- Do not invent scope. Ask when unsure.
- When a card's acceptance tests pass, tick the card in ROADMAP.md and move the next card's steps into TASKS.md.
