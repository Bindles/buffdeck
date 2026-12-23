Now: B2 Git info and branch count tests

- [ ] Read rules/RULES.md, README launch notes and `git_info` / `count_branches` in `projmap-win/src/projects.rs`.
- [ ] Write failing tests with temp git repos for origin, upstream fallback, no remote, reflog subject, worktree `.git` + `commondir`, and loose/packed branches.
- [ ] Run tests + fmt, tick B2 and move B3 steps in.

Next safe: B3 Registry path and discovery edge tests

- [ ] Read rules/RULES.md, `Registry::load_from`, `add_existing_named`, `create_project` and discovery in `projmap-win/src/projects.rs`.
- [ ] Write failing tests for relative paths, preferred names, bad create names leaving nothing behind, skipped folders and broken map with no backup.
- [ ] Run tests + fmt, tick B3 and move B4 steps in.

Next safe: B4 Stats formatting and health edge tests

- [ ] Read rules/RULES.md and helpers in `projmap-win/src/stats.rs`.
- [ ] Write failing tests for human_bytes/human_count, fun_line branches, rank boundaries, health score partial TODO/cap, streak/total, binary skip, nested skip dirs and project_stats_many.
- [ ] Run tests + fmt, tick B4 and move B5 steps in.

Next safe: B5 README truth pass after Group B

- [ ] Read rules/RULES.md, projmap-win/README.md and the new Group B tests.
- [ ] Update README test notes and claims so each claim matches a test or is marked BuffDeck-side.
- [ ] Run the README commands + fmt, tick B5.

## Done: A8 README truth pass

- [x] Read rules/RULES.md and all of projmap-win/README.md.
- [x] Compared README build, lookup, launch/focus, project action and Freebuff state notes with the code and tests. Fixed the Freebuff state candidate list to note that the home folder's `.config\freebuff-desktop\state.json` is also checked after `%USERPROFILE%` when those folders differ.
- [x] Ran the README commands: `cargo build --release --manifest-path projmap-win/Cargo.toml` (exit 0, produced `projmap-win/target/release/projmap.exe`) and `cargo test --manifest-path projmap-win/Cargo.toml` (32 passed, 0 failed), plus `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0).
- [x] Ticked A8 in rules/ROADMAP.md.

## Done: A7 Stats and project checks

- [x] Read rules/RULES.md and projmap-win/README.md project check notes.
- [x] Found `checks()` in projmap-win/src/projects.rs and `project_stats()` in projmap-win/src/stats.rs. Existing tests covered all markers in create/repair and a git repo scan, but not a folder with no markers or a non-git folder.
- [x] Added `checks_report_all_markers_and_none` in projects.rs and `stats_scan_non_git_folder_is_not_a_repo` in stats.rs. No production change was needed.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (32 passed, 0 failed) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0).
- [x] README project check notes matched the code; no README change was needed. Ticked A7 in rules/ROADMAP.md and moved card A8 steps into rules/TASKS.md.

## Done: A6 Freebuff state local-projects scan

- [x] Read rules/RULES.md and projmap-win/README.md section "Freebuff Desktop state (read-only)".
- [x] Found `freebuff_projects` in projmap-win/src/projects.rs. Existing tests cover a temp state file with local and cloud projects, corrupt state JSON falling back to `.bak`, and a plain `local-projects/` scan.
- [x] Added `freebuff_corrupt_state_still_scans_local_projects` in projmap-win/src/projects.rs: corrupt `state.json` with no backup still scans `local-projects/`. No production change was needed.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (30 passed, 0 failed) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0).
- [x] README text already matched the corrupt-JSON/no-crash and `local-projects/` rules; no README change was needed. Ticked A6 in rules/ROADMAP.md and moved card A7 steps into rules/TASKS.md.

## Done: A2 Launch and focus parsing tests

- [x] Read rules/RULES.md and projmap-win/README.md section "Launch and focus".
- [x] Found `parse_tasklist_csv` and `projmap_window_rank` in `src/project/projmap.rs`, with existing tests in `src/project/tests.rs` for a running ProjMap window, a non-matching/console window, and malformed CSV.
- [x] Added `parse_tasklist_csv_skips_malformed_lines` in `src/project/tests.rs` to cover short, non-numeric, and header-like CSV lines while keeping one valid PID. No production behaviour change was needed.
- [x] Ran `cargo test --bin buffdeck project` (65 passed, 0 failed), `cargo test --bin buffdeck` (928 passed, 0 failed, 7 ignored), `cargo test --manifest-path projmap-win/Cargo.toml` (29 passed, 0 failed), `cargo fmt -- src/project/projmap.rs src/project/tests.rs --check` (exit 0), and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0).
- [x] README launch/focus text already matched the code; no README change was needed. Ticked A2 in rules/ROADMAP.md and moved card A6 steps into rules/TASKS.md.

## Done: A1 Binary discovery tests

- [x] Read rules/RULES.md and projmap-win/README.md section "Where BuffDeck looks for ProjMap (Windows)".
- [x] Found the lookup in BuffDeck `src/project/projmap.rs`: `projmap_bin_in_dirs`, `projmap_fallback_paths`, `projmap_bin`, with existing Windows tests in `src/project/tests.rs`.
- [x] Extracted `projmap_env_override(primary, secondary)` for `BUFFDECK_PROJMAP_BIN` then `PROJMAP_BIN`, ignoring blank values, and used it from `projmap_bin()`. Added `projmap_env_override_prefers_primary_then_secondary` and `projmap_bin_missing_env_file_falls_through_to_next_candidate` in `src/project/tests.rs`. First run failed on missing function; now project tests pass.
- [x] Ran `cargo test --bin buffdeck project` (64 passed, 0 failed), `cargo test --bin buffdeck` (927 passed, 0 failed, 7 ignored), `cargo test --manifest-path projmap-win/Cargo.toml` (29 passed, 0 failed), `cargo fmt -- src/project/projmap.rs src/project/tests.rs --check` (exit 0), and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0).
- [x] README lookup order already matched the code; no README change was needed. Ticked A1 in rules/ROADMAP.md and moved card A2 steps into rules/TASKS.md.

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
