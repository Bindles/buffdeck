## Done: PM-2 SEARCH-PATH

- [x] Read rules/RULES.md, README test notes, `visible_projects_for` and `palette_results_for` in `projmap-win/src/main.rs`. Found the `/` search only matched the project name while Quick jump matched name or path.
- [x] Added test `list_search_matches_windows_path_and_accented_folder` and made `visible_projects_for` match the query against the name or the lower-cased folder path, like Quick jump; README test note already claimed path search, so no text change was needed.
- [x] Ran `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0), `cargo clippy --manifest-path projmap-win/Cargo.toml --all-targets -- -D warnings` (exit 0), `cargo test --manifest-path projmap-win/Cargo.toml` (60 passed, 0 failed). Ticked PM-2 in ROADMAP.md and committed only projmap-win files and rules.

## Done: PM-1 fmt and clippy debt

- [x] Read rules/RULES.md, ROADMAP.md and TASKS.md. Ran `cargo fmt --check` (failed, diffs in src/main.rs) and `cargo clippy --all-targets -- -D warnings` (20 errors: collapsible ifs in main.rs/projects.rs/stats.rs, unneeded returns in main.rs, `RemoveConfirm::take` and `pick_freebuff_state_path` unused in the bin target).
- [x] Ran `cargo clippy --fix --allow-dirty --all-targets` (18 fixes), marked the two test-only helpers `#[cfg(test)]`, ran `cargo fmt`.
- [x] Ran `cargo fmt --check` (exit 0), `cargo clippy --all-targets -- -D warnings` (exit 0), `cargo test` (59 passed, 0 failed). Ticked PM-1 in ROADMAP.md and committed only projmap-win files and rules.

## Done: D5 QUERY-INPUT

- [x] Read rules/RULES.md, README lines 112-114, and the Quick jump/search key handling in `projmap-win/src/main.rs`.
- [x] Added failing tests `query_input_accepts_full_names_and_windows_paths` and `palette_matches_windows_path_with_accent_and_punctuation`; first run failed on missing helper.
- [x] Added `push_query_chars` using the printable-char helper for search and Quick jump (48-character limit kept), and updated the README test note.
- [x] First implementation added two collapsible-if clippy warnings; rewrote the handlers with `map(...).unwrap_or(false)`. Ran `cargo test --manifest-path projmap-win/Cargo.toml` (59 passed, 0 failed), `cargo clippy --manifest-path projmap-win/Cargo.toml` (20 existing warnings, no new) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0). Ticked D5 and committed.

Group D: D1-D5 done (10h, all safe cards complete; no Nick-needed cards in Group D).

## Done: D4 GH-LINK-CASE

- [x] Read rules/RULES.md, README lines 65-69, and `gh_link` in `projmap-win/src/projects.rs`.
- [x] Added failing uppercase HTTPS/GITHUB, mixed-case `www`, uppercase `git@GitHub.com:` and `ssh://git@GITHUB.com/` assertions to `github_links_are_normalised`; first run failed on the uppercase URL.
- [x] Matched all GitHub prefixes through a lower-cased copy while slicing the original cleaned URL, so the repository path keeps its case.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (57 passed, 0 failed), `cargo clippy --manifest-path projmap-win/Cargo.toml` (20 existing warnings, no new) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0). Ticked D4 and committed.

## Done: D3 FREEBUFF-TAB-ONLY

- [x] Read rules/RULES.md, README line 73, and the Freebuff section render condition in `projmap-win/src/main.rs`.
- [x] Added failing test `freebuff_list_only_shows_on_freebuff_tab`; first run failed on missing helper.
- [x] Added `freebuff_list_shown` using `MainTab::shows_freebuff`; render now uses `shows_projects` and `shows_freebuff` so the Freebuff list shows only on its own tab.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (57 passed, 0 failed), `cargo clippy --manifest-path projmap-win/Cargo.toml` (20 existing warnings, one fewer than baseline, no new) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0). Ticked D3 and committed.

## Done: D2 VERBATIM-PATH

- [x] Read rules/RULES.md, README lines 104-106, `Registry::load_from` and `add_existing_named` in `projmap-win/src/projects.rs`.
- [x] Added failing tests `verbatim_windows_paths_become_plain` and `loading_map_strips_verbatim_paths_and_keeps_removed_plain`; first run failed on missing helper, and the real Windows run exposed the existing add-existing test expecting the verbatim path.
- [x] Added `strip_verbatim_prefix` for `\\?\C:\...` and `\\?\UNC\...`; linked paths and loaded project/removed paths now use plain form with dedupe, and the README test note names verbatim paths.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (56 passed, 0 failed), `cargo clippy --manifest-path projmap-win/Cargo.toml` (21 existing warnings, no new) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0). Ticked D2 and committed.

## Done: D1 ADD-PATH-INPUT

- [x] Read rules/RULES.md, README lines 3-6 and 106, *Add folder* key handling in `projmap-win/src/main.rs`, and `add_existing_named` in `projmap-win/src/projects.rs`.
- [x] Added failing tests `text_input_accepts_full_paths_and_home_shortcuts` and `home_shortcuts_expand_with_both_separators`; first run failed on missing helpers.
- [x] Added `accepts_text_input_char` (all printable chars) for the Add folder input and `expand_user_path` for `~`, `~/` and `~\`; updated the modal hint and README test note.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (54 passed, 0 failed), `cargo clippy --manifest-path projmap-win/Cargo.toml` (21 existing warnings, no new) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0). Ticked D1 and committed.

## Done: C6 STATE-FALLBACK

- [x] Read rules/RULES.md, projmap-win/README.md lines 76-86, and `freebuff_state_candidates_in`/`pick_freebuff_state_path`/`freebuff_state_path` in `projmap-win/src/projects.rs`.
- [x] Added failing test `freebuff_state_override_missing_falls_back_and_keeps_profile_default` and updated the existing override tests; first run failed on missing `pick_freebuff_state_path_for`, then exposed a missing temp folder in the test setup.
- [x] Made the override the first candidate and continued the normal candidate order, kept the profile default when no state file exists anywhere, updated README override wording and tests note.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (52 passed, 0 failed) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0). Ticked C6 and committed.

Group C: C1-C6 done (10h, all safe cards complete; no Nick-needed cards in Group C).

## Done: C5 REMOVE-MAP

- [x] Read rules/RULES.md, README lines 4 and 99, `Registry::remove_project` in `projmap-win/src/projects.rs`, and the project detail actions/modal render in `projmap-win/src/main.rs`.
- [x] Added failing tests `remove_confirm_arms_cancels_and_takes_plain_message` and `remove_existing_project_keeps_folder_and_saves_map`; first run failed on missing `RemoveConfirm`, then exposed that discovery re-added an existing removed folder.
- [x] Added `RemoveConfirm` and the two-step modal, showed Remove from map on present and missing project detail pages, persisted `removed` paths in the map so discovery skips them until added again, and updated README test notes.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (51 passed, 0 failed) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0). Ticked C5 and committed.

## Done: C4 PALETTE-WINDOW

- [x] Read rules/RULES.md, the Quick jump render/key handling in `projmap-win/src/main.rs`, and the existing palette test.
- [x] Added failing test `palette_window_keeps_selected_row_visible`; first run failed on missing window helpers.
- [x] Added `PALETTE_ROWS`, `palette_window`, `clamp_palette_index` and `palette_position_label`, made the 7-row window follow Up/Down/clicks, clamped stale indices, and showed the row range/count.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (49 passed, 0 failed) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0). Ticked C4 and committed.

## Done: C3 SAFE-NAME

- [x] Read rules/RULES.md, `validate_name`/`create_project` in `projmap-win/src/projects.rs`, and the new-project modal in `projmap-win/src/main.rs`.
- [x] Added failing assertions in `names_are_validated` and `bad_create_names_leave_no_folder_or_entry`; first run failed on `CON`, then on trailing-space creation because `create_project` trimmed before validating.
- [x] Rejected reserved device names (with or without extension) and trailing dots/spaces in `validate_name`, made `create_project` validate the raw name, updated the modal hint and README name-check note.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (48 passed, 0 failed) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0). Ticked C3 and committed.

## Done: C2 WEB-LINK

- [x] Read rules/RULES.md, projmap-win/README.md lines 62-69, `gh_link` in `projmap-win/src/projects.rs`, and the GitHub card/actions in `projmap-win/src/main.rs`.
- [x] Added failing assertions to `github_links_are_normalised`; first run failed on the GitLab query/fragment link.
- [x] Changed `gh_link` to keep GitHub normalisation, strip query/fragment from other http(s) remotes, and return empty for ssh/git non-GitHub remotes; changed the empty label to "no web remote yet" so Open GitHub stays disabled; updated README.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (48 passed, 0 failed) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0). Ticked C2 and committed.

## Done: C1 FREEBUFF-TAB

- [x] Read rules/RULES.md, projmap-win/README.md lines 62-100, and the sidebar/main render plus Freebuff Desk section in `projmap-win/src/main.rs`.
- [x] Added failing test `freebuff_tab_is_a_real_view_with_its_own_empty_line`; first run failed on missing `MainTab` and `freebuff_empty_line`.
- [x] Added `MainTab::{Projects, Freebuff}`, sidebar tab buttons, a Freebuff-only screen with its own empty state and fresh state read, back-to-Projects on open/create/add/search/palette/Esc, and tab visibility tests.
- [x] Ran `cargo test --manifest-path projmap-win/Cargo.toml` (48 passed, 0 failed) and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` (exit 0); README line 67 matched the new tab, no README change was needed. Ticked C1 and committed.

No safe Group B card left

B1-B5 are done (10h). All safe Group B cards are complete.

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
