Now: A6 Freebuff state local-projects scan

- [ ] Read rules/RULES.md and projmap-win/README.md section "Freebuff Desktop state (read-only)".
- [ ] Find `freebuff_projects` in projmap-win/src/projects.rs; confirm tests load a temp state file with local projects and one with corrupt JSON.
- [ ] Add a failing test first if corrupt JSON plus `local-projects/` scanning is not covered, then fix the code.
- [ ] Run `cargo test --manifest-path projmap-win/Cargo.toml` and `cargo fmt --manifest-path projmap-win/Cargo.toml --check`.
- [ ] Update README/docs if needed, tick A6 in rules/ROADMAP.md and move card A7 steps into rules/TASKS.md.

## Done: A5 Freebuff state path candidates

- [x] Read rules/RULES.md and projmap-win/README.md section "Freebuff Desktop state (read-only)".
- [x] Found `freebuff_state_path`, `freebuff_state_candidates_in`, and `pick_freebuff_state_path` in projmap-win/src/projects.rs. Existing tests already cover the override env var (`FREEBUFF_DESKTOP_STATE_PATH`), `%USERPROFILE%\.config\freebuff-desktop`, `%APPDATA%\freebuff-desktop`, `%APPDATA%\Freebuff`, the `.bak` fallback, and existing AppData folders without a state file losing to the profile default.
- [x] Added no new behaviour; no missing test case was found. README text matched the candidate order and empty-AppData rule.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (29 passed, 0 failed) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0).
- [x] Ticked A5 in rules/ROADMAP.md and moved card A6 steps into rules/TASKS.md.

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
