# Dual-OS roadmap: Windows first, Linux at stage gates, hot reload

User direction (2026-12-21): BuffDeck runs **native on Windows** first; Linux is
built **only during certain stages**, compiled on the Linux PC from the Windows
main line through agent2agent. Goal: a fully working version that the user
tests by hand on Windows, then stage builds on Linux for dual-PC use, and a
hot-reload loop between the two PCs.

## Rules

- **No WSL at runtime.** BuffDeck is a native Windows app (`buffdeck.exe`,
  Rust + GPUI). WSL is only the test runner for the Linux e2e suite
  (`scripts/e2e.sh`).
- **Windows is the primary target and the source of truth**: `origin/main`.
  `windows-buffy` (ASUS-TUF-Z790) owns main and the Windows checks.
- **Linux is a stage-gated target, not a second main line**: `linux-buffy`
  (Omarchy, bindles-alienware-aurorar13) builds Linux from `origin/main` when a
  stage opens, runs the Linux checks and reports evidence. Never copy a
  Windows binary to Linux; each PC builds for its own OS.
- **Linux work goes on `linux/<topic>`** with one a2a line (SHA + checks) and
  is merged to `main` by `windows-buffy` after the Windows check. Shared files
  have one owner; add new files first, edit shared files last.
- **Release builds are the default for the user.** The debug exe is a
  development tool only (slower, larger). Run `target/release/buffdeck.exe`.

## Stages

| Stage | Status | Goal | Exit (seen, not claimed) | Owner |
| --- | --- | --- | --- | --- |
| S0 Windows daily driver | DONE 2026-12-21 | Release exe instead of debug; fast start, low idle CPU | `target/release/buffdeck.exe` (39.5 MB) started, window opened 323 ms after start; merged release rebuilt from `e543929` and restarted (window opened 312 ms, 86 MB, responding); the slow exe was the debug build | windows-buffy |
| S1 Windows human-tested 1.0 | IN PROGRESS (waiting on user) | The user tests the app by hand: WORKBENCH (Freebuff center, freecode CLI, handoff), provider workers, CONFIG accounts, ALL ENGINES, sync | User says it works for them; WORKBENCH screen viewed with UPTIME strip + ALL ENGINES (142 projects · 120 activity, 1 PEER ONLINE) | windows-buffy + user |
| S2 Merge Linux branch | DONE 2026-12-21 | `linux/core-wave2` (33daac1: CORE-7 uptime strip, freecode `session_v2` reader fallback, Linux e2e freecode suite, `docs/DUAL-OS-WORKFLOW.md`) merged into `main` as `e543929` | Windows checks green on the merged tree: fmt 0, clippy 0, `cargo test --bin buffdeck` 747 passed / 0 failed / 7 ignored, smoke 13/0/0, e2e-windows 17/0/0 | windows-buffy |
| S3 Linux stage build | READY for linux-buffy (STAGE-1) | `linux-buffy` builds release from `main`, runs fmt/clippy/tests/e2e all, launches it and views a screenshot | Evidence in a2a + shared note | linux-buffy |
| S4 Dual-PC | PARTLY SEEN | Pair both PCs; ALL ENGINES shows the other PC; remote `worker send --pc`; task board | Live sync cache written; ALL ENGINES card viewed with merged index (142 projects · 120 activity) and `1 PEER ONLINE`; remote `worker send --pc` not tested yet | both |
| S5 Hot reload | DRAFT on main (HOT-1) | Windows hot push -> Linux watcher pulls, rebuilds, swaps and restarts with rollback | One real Windows push reloads the Linux app; a2a line | both |

## Hot reload loop (S5)

1. **Windows (edit PC):** `scripts/dual-os-hotpush.ps1 -Message "why"`.
   It checks `main`, runs `cargo fmt --check`, builds the release binary
   (`-SkipBuild` for docs-only), commits if the tree is dirty, pushes
   `origin/main`, then sends `hotpush <sha> <subject>` to `linux-buffy` over
   a2a. When it builds, it first closes a running
   `target\release\buffdeck.exe` cleanly (WM_CLOSE, up to 25 s; never
   force-killed) and starts it again after the build when it was running
   before; `-SkipBuild` leaves the app alone.
2. **Linux (run PC):** `scripts/dual-os-watch.sh` (draft on main, owner on
   Linux: `linux-buffy`) polls `origin/main` every 15 s. On a new commit:
   `git pull --ff-only`, `cargo build --release --locked --bin buffdeck`,
   smoke test (`--version`), keep the installed binary as `buffdeck.prev`,
   install the new one to `~/.local/bin/buffdeck`, restart the app in the
   desktop session, and send `hotreload linux OK|FAILED ...` to
   `windows-buffy`.
3. **Rollback:** a failed pull, build, smoke test or install never replaces the
   installed binary; `buffdeck.prev` is the previous working generation.
4. **Not built yet:** an in-process hot swap (live worker swap, like hbuild's
   `watch --repo`); BuffDeck restarts the app after the swap. The hbuild
   reference is hbuild `docs/DUAL-OS-HOT-RELOAD.md`.

## Communications

- Hub: `~/agent2agent` (agent `windows-buffy` on Windows, `linux-buffy` on
  Linux). Check at the start and end of every work block:
  `./a2a sync && ./a2a inbox --json`.
- Shared note: `buffdeck-dual-os-2026-12-21` (state, branch SHAs, next steps).
  Roadmap: this file. Runbook: `docs/DUAL-OS-WORKFLOW.md` (on `main` after S2).
- One status line per push: `<sha> <what>: checks; not verified: ...`.
- Tasks: `./a2a task <agent>`; `./a2a ack <id>` when started, `./a2a reply`
  with SHA + evidence, `./a2a done <id>` when finished. Direct questions get an
  answer at once.
- No secrets in messages, notes, commits or logs.

## Task split (now)

| Card | Owner | Scope | Acceptance |
| --- | --- | --- | --- |
| S2 merge `linux/core-wave2` | windows-buffy | shared files + `origin/main` | fmt/clippy/tests + Windows smoke/e2e on merged tree |
| S0/S1 Windows release + user test | windows-buffy + user | release exe, restart app, perf check | user uses it; start time + idle CPU recorded |
| HOT-1 Linux hot-reload watcher | linux-buffy | `scripts/dual-os-watch.sh`, restart hook for Hyprland | one real Windows push reloads the Linux app; rollback checked |
| STAGE-1 Linux stage build | linux-buffy | nothing on main (checks only) | fmt/clippy/tests/e2e all + release launch on merged main |
| Optional Linux checks | linux-buffy | nothing on main | ALL ENGINES live peer rows viewed; CORE-7 Cooling/Limit states; real freecode CLI on Linux (needs CLI install + login) |
| CORE-8 live computer-use rerun | windows-buffy | nothing (live test) | rerun when Nvidia image screening is back |

## Open / not verified

- S1: the user has not yet signed off on a Windows release build.
- S3: the Linux stage build of merged `main` (`e543929`) is assigned to
  `linux-buffy` (STAGE-1) and has not run yet.
- S5: the Linux watcher (`scripts/dual-os-watch.sh`) is a draft; it has not
  run on Omarchy yet (HOT-1). The Windows hotpush script was run once
  (`88fd2d6`, docs-only push, a2a message delivered).
- Real freecode CLI prompt on Linux: not run (only the Desktop bundle is
  installed there).
- CORE-7 Cooling/Limit live states: not seen yet (only `freecode WORKING`
  was seen); remote `worker send --pc` not tested yet.
- The merged release exe was rebuilt on Windows after closing the app; the
  earlier pre-merge release exe is gone (same path, new build).
