# Roadmap: projmap

Goal: harden the Windows ProjMap app described in projmap-win/README.md with tests and honest docs.
Hours: 0 of 10 done

## Cards

- [x] A1 Binary discovery tests
  Cover the Windows lookup order: env vars, PATH, next to buffdeck.exe, then the user Projects folder.
  files: projmap-win/src/main.rs, projmap-win/README.md
  done when: tests cover each lookup step with temp folders and fake paths; `cargo test --manifest-path projmap-win/Cargo.toml` passes.

- [ ] A2 Launch and focus parsing tests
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

- [ ] A6 Freebuff state local-projects scan
  Check the tab reads local-projects next to the chosen state file and skips broken JSON without a crash.
  files: projmap-win/src/main.rs, projmap-win/src/projects.rs
  done when: tests load a temp state file with local projects and one with corrupt JSON.

- [ ] A7 Stats and project checks
  Cover the README.md, AGENTS.md and TODO.md checks and git status read used by the project list.
  files: projmap-win/src/projects.rs, projmap-win/src/stats.rs
  done when: tests cover a folder with all markers, a folder with none, and a non-git folder.

- [ ] A8 README truth pass
  Make the README build, test and lookup notes match the code and tests.
  files: projmap-win/README.md
  done when: the README commands run clean and every lookup step in the text has a matching test.
