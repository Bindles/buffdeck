# Roadmap: projmap

Goal: harden the Windows ProjMap app described in projmap-win/README.md with tests and honest docs.
Hours: 10 of 10 done

## Cards

- [x] A1 Binary discovery tests
  Cover the Windows lookup order: env vars, PATH, next to buffdeck.exe, then the user Projects folder.
  files: projmap-win/src/main.rs, projmap-win/README.md
  done when: tests cover each lookup step with temp folders and fake paths; `cargo test --manifest-path projmap-win/Cargo.toml` passes.

- [x] A2 Launch and focus parsing tests
  Test the `tasklist` CSV parse and the window title check used to restore and focus ProjMap.
  files: projmap-win/src/main.rs
  done when: tests cover a running process with a ProjMap window, one without, and malformed CSV; cargo test passes.

- [x] A3 Project actions with quoted paths
  Verify New Freebuff chat and Terminal here use `wt.exe` first and the `cmd.exe` fallback with paths that contain spaces.
  files: projmap-win/src/main.rs
  done when: tests prove every path token is passed as its own argument and the fallback string is quoted correctly.

- [x] A4 Open folder and Open GitHub
  Check Explorer gets one quoted argument and GitHub links have no query string.
  files: projmap-win/src/main.rs
  done when: tests cover a folder with spaces and a normalised https GitHub link.

- [x] A5 Freebuff state path candidates
  Cover the read-only state path order: override env var, `.config\freebuff-desktop`, APPDATA, Electron userData.
  files: projmap-win/src/main.rs
  done when: tests cover each candidate, the `.bak` fallback, and an empty AppData folder that must not win.

- [x] A6 Freebuff state local-projects scan
  Check the tab reads local-projects next to the chosen state file and skips broken JSON without a crash.
  files: projmap-win/src/main.rs, projmap-win/src/projects.rs
  done when: tests load a temp state file with local projects and one with corrupt JSON.

- [x] A7 Stats and project checks
  Cover the README.md, AGENTS.md and TODO.md checks and git status read used by the project list.
  files: projmap-win/src/projects.rs, projmap-win/src/stats.rs
  done when: tests cover a folder with all markers, a folder with none, and a non-git folder.

- [x] A8 README truth pass
  Make the README build, test and lookup notes match the code and tests.
  files: projmap-win/README.md
  done when: the README commands run clean and every lookup step in the text has a matching test.

## Group B

Group B hours: 10 of 10 done (B1-B5 done 10h; no safe card left)

- [x] B1 App list, search and sort tests (3h)
  Extract the pure project list, palette and status logic in `src/main.rs` into testable functions and cover the view filters, fuzzy search, sort modes, frecency order and status lines.
  files: projmap-win/src/main.rs
  done when: tests cover all four views, name fuzzy search, Name/Health/Recent sort, palette frecency order, frecent bands, and status lines for no repo, needs setup, dirty, just born, active and resting; `cargo test --manifest-path projmap-win/Cargo.toml` passes and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` is clean.

- [x] B2 Git info and branch count tests (2h)
  Cover `git_info` and `count_branches` with real temp repos: origin remote, upstream fallback, no remote, reflog subject, worktree `.git` file with `commondir`, loose and packed branches.
  files: projmap-win/src/projects.rs
  done when: tests cover each git info field and branch count case with temp folders (no visible app window); `cargo test --manifest-path projmap-win/Cargo.toml` passes and fmt check is clean.

- [x] B3 Registry path and discovery edge tests (2h)
  Cover relative and preferred-name existing-folder links, invalid create names with no folder left behind, skipped discovery folders, and a broken map with no backup.
  files: projmap-win/src/projects.rs
  done when: tests cover relative path against the map root, `add_existing_named` preferred name, `create_project` bad name leaving no folder/entry, skipped directories not discovered, and broken main map with no backup starting clean; tests pass and fmt check is clean.

- [x] B4 Stats formatting and health edge tests (2h)
  Cover formatting helpers, fun lines, rank boundaries, health caps, TODO progress, streaks, binary line skipping and multi-project scans.
  files: projmap-win/src/stats.rs
  done when: tests cover `human_bytes`, `human_count`, `fun_line` branches, `rank_for` boundaries, `health_score` partial TODO and cap, `best_streak`/`language_total`, binary files skipped, nested skip dirs, and `project_stats_many`; tests pass and fmt check is clean.

- [x] B5 README truth pass after Group B (1h)
  Make the README test notes and build/lookup claims match the code and the new Group B tests; update any claim that is wider than the tests.
  files: projmap-win/README.md
  done when: the README commands run clean, test notes name the real projmap-win test coverage, and every README claim has a matching test or is marked as BuffDeck-side; fmt check is clean.
