# Roadmap: projmap

Goal: harden the Windows ProjMap app described in projmap-win/README.md with tests and honest docs.
Hours: 10 of 10 done + PM-1 done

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

## Group C

Group C hours: 10 of 10 done (C1-C6 done; no safe card left in Group C).

- [x] C1 FREEBUFF-TAB: make the Freebuff tab a real view (2h)
  The README calls Freebuff a tab, but the app has no tab: the read-only list sits at the bottom of the All projects screen and disappears when empty. Add a Projects / Freebuff tab switch in the sidebar, show the read-only Freebuff list on its own screen with an empty state, and switch back to Projects when a project is opened, created, added or searched.
  files: projmap-win/src/main.rs, projmap-win/README.md, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md line 67 ("The **Freebuff** tab reads the Freebuff Desktop project index.").
  done when: tab state tests cover Projects vs Freebuff visibility, the empty Freebuff line and return-to-Projects actions; `cargo test --manifest-path projmap-win/Cargo.toml` and `cargo fmt --manifest-path projmap-win/Cargo.toml --check` pass.

- [x] C2 WEB-LINK: only open plain http(s) remote links (2h)
  The README says Open GitHub sends plain http(s) URLs with no query string through Explorer. `gh_link` leaves non-GitHub remotes raw (including `git@...` and `?query`). Normalise GitHub as before; for other remotes keep an http(s) URL without query/fragment; return no link for ssh/git remotes so Open GitHub stays disabled instead of sending a bad target to Explorer.
  files: projmap-win/src/projects.rs, projmap-win/src/main.rs, projmap-win/README.md, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md lines 65-69 ("Open folder and Open GitHub: explorer.exe \"<target>\" with one quoted argument ... plain http(s) URLs (no query string ...)").
  done when: tests cover GitHub forms, other http(s) remotes with query/fragment stripped, ssh/git non-GitHub remotes returning no link, and the UI uses the empty link as disabled; tests and fmt check pass.

- [x] C3 SAFE-NAME: reject Windows-unsafe project names (1h)
  The Windows app creates a folder from the typed project name, but `validate_name` accepts Windows device names and names ending in a dot or space. Reject CON/PRN/AUX/NUL, COM1-9, LPT1-9 (any case, with or without extension) and trailing dots/spaces, while keeping names like `con-app` valid and leaving no folder behind.
  files: projmap-win/src/projects.rs, projmap-win/src/main.rs, projmap-win/README.md, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md line 3 ("the Windows build of ProjMap ... local map of your coding projects") and line 99 ("project create, existing-folder link and remove").
  done when: tests cover each reserved name, extension form, trailing dot/space and valid hyphenated names, and `create_project` leaves no folder on a bad name; tests and fmt check pass.

- [x] C4 PALETTE-WINDOW: keep the selected jump row visible (1h)
  Quick jump draws only the first 7 results but Up/Down can move the selection past them. Add a pure window helper so the 7-row window follows the selected row, clamp the index after filtering, and show the row range/result count.
  files: projmap-win/src/main.rs, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md line 100 ("project list views, fuzzy search, sort modes, palette, frecency and status lines").
  done when: tests cover the first 7 rows, the window moving at the end, empty results and clamped selection; tests and fmt check pass.

- [x] C5 REMOVE-MAP: remove any project from the map with a confirm (2h)
  The map can link existing folders and the README lists remove, but the UI only shows Remove from map for missing folders. Add a two-step confirm for any project (present or missing); removing drops only the map entry and never touches the folder, and the screen says so plainly.
  files: projmap-win/src/main.rs, projmap-win/src/projects.rs, projmap-win/README.md, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md line 99 ("project create, existing-folder link and remove") and line 4 ("local map of your coding projects").
  done when: tests cover the confirm state and message, cancel keeps the entry, confirm removes an existing folder's map entry and keeps every folder file, and the Remove action is shown for present projects; tests and fmt check pass.

- [x] C6 STATE-FALLBACK: state override falls back when it has no state file (2h)
  The README says the candidate list picks the first path with `state.json` or `state.json.bak`, and when none has one it keeps the profile default. Today `FREEBUFF_DESKTOP_STATE_PATH` is the only candidate when set, so a missing override hides a real profile state file. Make the override the first candidate, then continue the normal order; when none has a state file, keep the profile default.
  files: projmap-win/src/projects.rs, projmap-win/src/main.rs, projmap-win/README.md, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md lines 76-86 ("looks at these candidates in order and picks the first one that has `state.json` or `state.json.bak`. When none has a state file, it keeps the profile default") and line 101.
  done when: tests cover a live override winning, a missing override falling through to profile state, a `.bak` only override, and no state file anywhere keeping the profile default; tests and fmt check pass.

## Group D

Group D hours: 10 of 10 done (D1-D5 done; no safe card left, no Nick-needed cards).

- [x] D1 ADD-PATH-INPUT: accept full Windows folder paths in Add folder (2h)
  The Add folder modal says "Use a full path, or ~/… for a folder in your home", but the input only accepts ASCII letters, digits, `-_. /~` and space. A full Windows path (`C:\Users\...`), paths with parentheses/`&`/non-ASCII names, or a `~\` home path cannot be typed. Accept every printable character for the path input, expand both `~/` and `~\` home shortcuts, and update the modal hint.
  files: projmap-win/src/main.rs, projmap-win/src/projects.rs, projmap-win/README.md, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md lines 3-6 ("Windows build of ProjMap ... local map of your coding projects") and line 106 ("existing-folder link and remove (present or missing entry, folder untouched...)").
  done when: tests cover drive colon/backslash, spaces, parentheses, `&`, non-ASCII, rejected control chars, and `~`, `~/`, `~\` home expansion; add-existing still links a temp folder; tests and fmt check pass.

- [x] D2 VERBATIM-PATH: strip `\\?\` from canonical Windows paths (3h)
  `fs::canonicalize` on Windows returns a verbatim path (`\\?\C:\...`, `\\?\UNC\server\share\...`). The map then stores that form, so the folder path display and launches look odd, `short_path` never shortens it to `~`, and discovery can add the same folder again under the plain path. Strip the verbatim prefix on linked folders and when loading the map, and keep removed paths in the same plain form.
  files: projmap-win/src/projects.rs, projmap-win/src/main.rs, projmap-win/README.md, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md line 104 ("map load/save/backup and discovery") and line 106 ("existing-folder link and remove ... removed entry stays off the map after reload").
  done when: tests cover `\\?\C:\...`, `\\?\UNC\server\share\...` and plain paths passing through, add-existing using the plain path, and loading a map with verbatim paths normalising them; tests and fmt check pass.

- [x] D3 FREEBUFF-TAB-ONLY: show the Freebuff list only on the Freebuff tab (1h)
  The Freebuff list still renders at the bottom of the Projects card view and project detail whenever Freebuff Desktop has entries (`self.tab == MainTab::Freebuff || !self.desk.is_empty()`). Use the tab visibility helpers so the Freebuff list shows only on the Freebuff tab.
  files: projmap-win/src/main.rs, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md line 73 ("The **Freebuff** tab reads the Freebuff Desktop project index.").
  done when: tests assert the tab section helper shows Freebuff only for the Freebuff tab even with entries, and `shows_projects`/`shows_freebuff` are used by the render conditions; tests and fmt check pass.

- [x] D4 GH-LINK-CASE: normalise GitHub links regardless of scheme/host case (2h)
  `gh_link` only recognises lowercase `https://github.com/`, `http://www.github.com/` and `git@github.com:` prefixes, so a valid remote like `HTTPS://GITHUB.COM/me/demo.git` stays uppercase instead of the normalised `https://github.com/...` link. Match the scheme/host prefixes without case sensitivity and keep the repository path case.
  files: projmap-win/src/projects.rs, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md lines 65-69 ("plain http(s) URLs (no query string or fragment, such as the normalised `https://github.com/...` link)").
  done when: tests cover uppercase HTTPS/GITHUB, mixed-case `www`, uppercase `git@GitHub.com:` and preserved path case; lowercase links keep working; tests and fmt check pass.

- [x] D5 QUERY-INPUT: search and Quick jump accept full names and Windows paths (2h)
  The search and Quick jump inputs only accept ASCII letters, digits, `-_. /` and space. Existing folders can have non-ASCII names or characters such as `(` `)` `&` `+`, and Quick jump matches on the Windows path (`C:\...`). Accept every printable character in both inputs (keeping the length limits).
  files: projmap-win/src/main.rs, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md lines 112-114 ("project list views, fuzzy search, sort modes, palette ... frecency and status lines").
  done when: tests cover printable punctuation, accents, colon and backslash accepted by the shared text-input helper, control chars rejected, and fuzzy path matching for a Windows path; tests and fmt check pass.

## Group E (cleanup)

- [x] PM-1 Fix cargo fmt and clippy debt while ROADMAP says all done
  The roadmap claimed every card done while `cargo fmt --check` failed and `cargo clippy --all-targets -- -D warnings` reported 20 errors (collapsible ifs, unneeded returns, 2 test-only helpers dead in the bin target).
  files: projmap-win/src/main.rs, projmap-win/src/projects.rs, projmap-win/src/stats.rs, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  done when: `cargo fmt --manifest-path projmap-win/Cargo.toml --check` exits 0 and `cargo clippy --manifest-path projmap-win/Cargo.toml --all-targets -- -D warnings` exits 0; tests pass.
  done 2026-12-25 (ASUS, buffy-1): fmt check exit 0, clippy exit 0, 59 tests passed, 0 failed.

- [x] PM-2 SEARCH-PATH: list search matches Windows folder paths like Quick jump (1h)
  The `/` list search accepts full Windows paths after D5 and the README says fuzzy search covers full names and Windows paths, but `visible_projects_for` still matches only the project name (Quick jump also matches the path). Make the project list search match the folder path too, without losing name matches.
  files: projmap-win/src/main.rs, projmap-win/README.md, projmap-win/rules/ROADMAP.md, projmap-win/rules/TASKS.md
  closes: projmap-win/README.md lines 112-114 ("project list views, fuzzy search (full names and Windows paths), sort modes, palette ... frecency and status lines").
  done when: a test covers the list search with a Windows path, an accented/punctuated folder path, a partial path, a no-match query and a name match; `cargo test --manifest-path projmap-win/Cargo.toml`, fmt check and clippy `-D warnings` pass.
  done 2026-12-25 (ASUS, buffy-1): list search matches name or path; fmt check exit 0, clippy exit 0, 60 tests passed, 0 failed.
