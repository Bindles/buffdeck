Now: A1 Binary discovery tests

- [ ] Read rules/RULES.md and projmap-win/README.md section "Where BuffDeck looks for ProjMap (Windows)".
- [ ] Find the lookup function in projmap-win/src/main.rs.
- [ ] Extract the lookup order into a pure helper that takes env values and candidate paths, if it is not already.
- [ ] Add temp-folder tests for BUFFDECK_PROJMAP_BIN and PROJMAP_BIN.
- [ ] Add tests for PATH, next to the binary, and the user Projects fallback order.
- [ ] Add a test that a missing file falls through to the next candidate.
- [ ] Run `cargo test --manifest-path projmap-win/Cargo.toml`.
- [ ] Run `cargo fmt --manifest-path projmap-win/Cargo.toml --check`.
- [ ] Tick this card A1 in rules/ROADMAP.md and move card A2 steps into rules/TASKS.md.
