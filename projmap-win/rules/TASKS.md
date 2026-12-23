Now: A5 Freebuff state path candidates

- [ ] Read rules/RULES.md and projmap-win/README.md section "Freebuff Desktop state (read-only)".
- [ ] Find `freebuff_state_path`, `freebuff_state_candidates_in` and `pick_freebuff_state_path` in projmap-win/src/projects.rs.
- [ ] Confirm tests cover the override env var, `.config\freebuff-desktop`, APPDATA, Electron userData, the `.bak` fallback, and an empty AppData folder that must not win. Add a failing test first for any missing case.
- [ ] Run `cargo test --manifest-path projmap-win/Cargo.toml` and `cargo fmt --manifest-path projmap-win/Cargo.toml --check`.
- [ ] Update README/docs if the candidate text differs, tick A5 in rules/ROADMAP.md and move card A6 steps into rules/TASKS.md.

## Waiting: A1 Binary discovery tests

waiting on Nick: the Windows lookup code is BuffDeck's `src/project/projmap.rs` (`projmap_bin_in_dirs`, `projmap_fallback_paths`), not `projmap-win/src/main.rs`; its temp-folder tests already live in BuffDeck `src/project/tests.rs`, and this run may stage only projmap files and the projmap rules files, not BuffDeck source.

## Waiting: A2 Launch and focus parsing tests

waiting on Nick: the `tasklist` CSV parse and window-title check used to restore and focus ProjMap live in BuffDeck `src/project/projmap.rs` and BuffDeck `src/project/tests.rs`, not `projmap-win/src/main.rs`; touching BuffDeck source is outside the allowed projmap files.

## Done: A4 Open folder and Open GitHub

- [x] Read rules/RULES.md and projmap-win/README.md sections "Launch and focus" and "Project actions (Windows)".
- [x] Found `explorer_arg` in projmap-win/src/main.rs already tested with a folder containing spaces and a plain GitHub URL. Found `gh_link` in projmap-win/src/projects.rs did not strip query strings or fragments from GitHub links.
- [x] Added failing assertions to `github_links_are_normalised` in projmap-win/src/projects.rs for `https://github.com/me/demo?tab=readme#top` and `http://www.github.com/me/demo.git?x=1`; then fixed `gh_link` to strip query/fragment before normalising to `https://github.com/<owner>/<repo>`. First run failed on the query string; now 29 passed, 0 failed.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (29 passed, 0 failed) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0; also formatted the projmap-win crate files).
- [x] README already matched the one-quoted-argument Explorer rule and the no-query GitHub link rule, so no README change was needed.
- [x] Ticked A4 in rules/ROADMAP.md and moved card A5 steps into rules/TASKS.md.

## Done: A3 Project actions with quoted paths

- [x] Read rules/RULES.md and projmap-win/README.md section "Project actions (Windows)".
- [x] Found the argument builders in projmap-win/src/main.rs: `wt_chat_args`, `wt_terminal_args`, `cmd_start_args`, `cmd_terminal_args`. Existing tests `wt_calls_real_new_windows_for_chat_and_terminal` and `cmd_start_fallback_quotes_paths_with_spaces` already prove each path token is a separate argument and the `cmd.exe` fallback line is quoted correctly for paths with spaces.
- [x] Added no new behaviour; verified the existing tests pass with `cargo test --manifest-path projmap-win/Cargo.toml` (29 passed, 0 failed) and formatted the projmap-win crate so `cargo fmt --manifest-path projmap-win/Cargo.toml --check` exits 0.
- [x] Ticked A3 in rules/ROADMAP.md and moved card A4 steps into rules/TASKS.md.
