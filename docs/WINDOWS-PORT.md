# Windows port: study and preparation (2026-12-20)

This is the working brief for making BuffDeck a first-class Windows app. It
records what the app is, what already runs on Windows, the exact gaps with
file and line, and the order to close them. The master board is
[TASKS.md](../TASKS.md); architecture detail is in
[PROJECT-CONTEXT.md](PROJECT-CONTEXT.md).

## 1. Measured baseline on Windows (B1NDL, 2026-12-20)

| Check | Result |
| --- | --- |
| `cargo check --all-targets` | exit 0, 2 warnings (`src/snapshots.rs:392`, `:400` unused `path` on non-Unix) |
| `cargo test --bin buffdeck` | **575 passed, 8 failed, 7 ignored** (586 tests, 24.7 s) |
| `cargo test` (helper `fbacct`) | not run this round |
| `scripts/e2e.sh` | Linux/sway only; does not run on Windows |
| Real app launch | not run this round; a debug build is the next baseline check |

The 8 Windows test failures are all real port work, not noise:

| Test | Failure | Root cause | Fix |
| --- | --- | --- | --- |
| `build::tests::create_build_makes_plan_task_and_validates_input` | stored folder is `\\?\C:\...`, test expects `C:\...` | `build.rs:320` keeps `fs::canonicalize` output as-is | apply `platform::strip_win_prefix` after every `canonicalize` that is stored or printed |
| `control::tests::goal_project_creates_folder_map_build_and_plan_task` | map `.projmap.json` path has `\\?\` prefix | goal path comes from canonicalized build folder (`control.rs` goal path) | same helper at the goal/build boundary |
| `control::tests::goal_templates_save_list_build_and_apply` | `out["path"]` has `\\?\` prefix | same | same |
| `code::tests::worktrees_create_list_and_remove_safely` | `git worktree add` fails: `could not create leading directories of '//?/C:/.../.git': Invalid argument` | `code.rs:1433/1435` canonicalizes and passes the `\\?\` path to git | strip the prefix in `git_out`, `worktree_create`, `read_preview`, `search_tree` and `worktree_list` |
| `code::tests::read_preview_handles_text_binary_truncation_and_escape` | error is "cannot read src: file not found" instead of "is a directory" | `read_preview` canonicalizes `root/src` at `code.rs:463` before the directory check; on Windows nonexistent canonicalize fails first, and the test never creates `src/` | check `is_dir` before canonicalize, or make the test create the folder |
| `night::tests::night_instruction_is_one_compact_line_with_safety_rules` | asserts `brain/NIGHT-TASKS.md`, path is `brain\NIGHT-TASKS.md` | test compares a hardcoded `/` path | normalize separators in the test or accept both; the prompt itself is fine |
| `preview::tests::http_fetch_handles_local_page_error_redirects_and_chunked` | "did not answer within 1500 ms" | fixed 1.5 s deadline is tight on Windows loopback + thread start | retry or raise the test server deadline; keep the product deadline |
| `scan::tests::engine_hides_incognito_chat_and_restores_it_when_cleared` | got 85 chats instead of 1 | `ScanEngine` also scans the real `%USERPROFILE%\.config\freebuff-desktop` (85 desktop threads on this PC); tests never isolate the desktop home | set `BUFFDECK_DESKTOP_HOME` to a temp folder in tests that use `ScanEngine` (hook already exists, `desktop.rs:273`) |

The `\\?\` prefix problem is the most important item: it breaks real
`git worktree` use and makes saved build paths look wrong, not only tests.

## 2. What BuffDeck is (one-page map)

BuffDeck is a native desktop workbench and control deck written in Rust with
GPUI (`gpui-kit = 1.0.0`, which wraps `gpui` 0.2.2). It has one main GUI
binary and two helpers built from the same crate:

- `buffdeck` (`src/main.rs`): GUI, plus CLI modes `--version`, `--fleet-json`,
  `--desktop-pane`, `--scan-bench`, `--doctor`, and `msg <command>` (the
  `buffdeck-msg` CLI, `src/msg_cli/`, ~6,800 lines in 17 files after the RF
  split).
- `fbacct` (`src/bin/fbacct.rs`): moves Freebuff Desktop project owners in
  `state.json`.

Core shape:

- **Screens (11, `Nav`)**: WORKBENCH (default), DECK, CODE, FLEET, AGENTS,
  HISTORY, CONFIG, STATS, MESSAGES, PROMPTS, VISUAL OVERVIEW. UI code is in
  `src/views_*.rs`, wiring in `src/app/` (10k lines), actions/keymap in
  `src/actions.rs` + `src/keymap.rs`, UI state in `src/ui_state.rs`.
- **Process model**: GPUI main thread plus background threads for scanning
  (`src/scan.rs`), fleet discovery/LAN (`src/peers.rs`, `src/fleet.rs`), the
  loopback control HTTP server (`src/control/`, 17k lines), autonomy/brain
  ticks (`src/brain/`, `src/autonomy/`), notifications, and an instance
  lock (`src/instance.rs`).
- **PTY tabs** (`src/pty_session/`): `portable-pty` sessions running the
  official Freebuff CLI and non-Freebuff provider CLIs; vt100 screen model in
  `src/terminal_buffer.rs`; rendering in `views_deck.rs` /
  `views_workbench.rs` / `views_terminal.rs`.
- **8 fixed provider slots** (`src/providers/`): 0 Freebuff CLI, 1 Freebuff
  Desktop (read-only monitor), 2 OpenCode, 3 Kilo Code, 4 Antigravity,
  5 Junie Lite, 6 Local/BYOK, 7 Reserved. Hard caps: 1 CLI + 1 Desktop on
  every plan; 2 Desktop accounts never allowed; non-Freebuff slots off by
  default; Freebuff needs the fair-use ack and the double-ack gate for any
  automatic send.
- **Workbench + workers** (`src/workbench.rs`, `src/worker_queue.rs`): grouped
  project sidebar, hosted zero-price helper under ASK (`src/studio.rs`,
  Node 22+), durable worker queue `worker_jobs.json`, agent mesh
  (`src/agent_mesh.rs`), computer-use handoff queue (`src/handoff.rs`).
- **CODE workspace** (`src/code/`, `src/views_code/`): file tree, safe
  editor, search, git diff, worktrees, MCP tab (`src/mcp.rs`), preview
  (`src/preview/`), embedded shell terminal (`src/views_terminal.rs`).
- **Autonomy, build loop, tasks** (`src/autonomy/`, `src/build/`,
  `src/autopilot/`, `src/brain/`, `src/night.rs`, `src/plan.rs`,
  `src/goal_templates.rs`, `src/claims.rs`, `src/xpc.rs`): task board, builds
  with verify/review rounds, per-turn snapshots and undo (`src/snapshots/`),
  scheduled/night mode with a 6 h cap, limits ledger, auto-recovery.
- **Cross-PC** (`src/fleet.rs`, `src/peers.rs`, `src/bus.rs`, `src/mail.rs`,
  `src/control/`): UDP discovery 8790, HTTP fleet 8791, signed peer routes,
  shared task board, remote worker admin, mesh outbox.
- **Data** lives in `<home>/.config/buffdeck` on Linux (`config::buffdeck_home`,
  overridable with `BUFFDECK_HOME`): `settings.json`, `ui_state.json`,
  `ctl.env` (loopback port + token), `drafts.json`, `bus.json`, `peers.json`,
  `tasks.json`, `worker_jobs.json`, `handoffs.json`, `goal_templates.json`,
  `remote_tasks.json`, `mesh-outbox.json`, `brain/`, `builds/`,
  `turn_snapshots/`, `bin/` (the `buffdeck-msg` helper), `providers/`, logs.
  Freebuff CLI profile is `~/.config/manicode`; Freebuff Desktop state is
  `~/.config/freebuff-desktop`.

## 3. What already works on Windows

The 1.0.0 Windows port (CHANGELOG 1.0.0) added a real platform layer. These
pieces are already portable and should not be redone:

| Area | Where | Status |
| --- | --- | --- |
| Home, buffdeck home, CLI dir, `freebuff.exe` fallback | `config.rs:305,321,589,593` | uses `USERPROFILE`, `.exe` fallback; compile-checked |
| File permissions, kill helpers, `\\?\` stripper | `platform.rs` | 0600/0755 are no-ops; `kill_pid` uses `taskkill /F /PID /T`; `strip_win_prefix*` exist but are not applied everywhere |
| Instance lock and PID liveness | `instance.rs:51` | `win_pid_running` uses `OpenProcess` + `QueryFullProcessImageNameW`; signal handlers are Unix-only |
| Desktop pane tiling | `desktop_pane.rs:1451` (`mod win`) | native Win32 `SetWindowPos` beside/stash/desk, `desk2` optional second window, DPI awareness, PowerShell helper; no Hyprland needed |
| Control server and `buffdeck-msg` bridge | `control.rs:1161,1198` | loopback TCP + token file; helper installs `buffdeck-msg.cmd` on Windows |
| Browser openers | `login.rs:372`, `preview.rs`, `night.rs:268` | `cmd /C start`, `rundll32 url.dll,FileProtocolHandler`, `cmd` report open; fake-browser unit tests only |
| Provider lookup and launch env | `providers/mod.rs:469,530` | `PATHEXT`/`;` PATH split; `is_executable` is true for any file on Windows |
| Build verify / CODE command runner | `build.rs:1564`, `code.rs:1147` | `cmd /C` branch |
| File URI list | `project.rs:1090` | `file:///C:/...` branch for Lan Mouse send-to-PC |
| Packaging | `scripts/package.sh`, `.github/workflows/ci.yml` | Windows zip (`buffdeck.exe`, `buffdeck-msg.cmd`) and a Windows CI job (`cargo check --all-targets`, `cargo test`, `cargo build`) |
| ProjMap | `projmap-win/`, `project.rs` | separate fork builds, window opens on Windows (2026-12-20); BuffDeck `open_projmap` finds, starts and focuses `projmap.exe` on Windows (K3) |

## 4. Gaps (ordered by user impact)

### P0 - blocks daily use on Windows

1. **`\\?\` canonical paths** (`build.rs:320`, `code.rs:1433,1435,456,463`,
   `control.rs` goal/build paths, `project.rs:1073,1099`): strip with
   `platform::strip_win_prefix` after canonicalize wherever the path is
   stored, shown, or passed to `git`. Fixes 4 tests and real worktree use.
2. **CODE TERMINAL shell** (`pty_session.rs:225,237,243`): `pick_shell` /
   `user_shell` fall back to `/bin/sh` and `shell_args` is `-l`. On Windows
   use `%COMSPEC%` (`cmd.exe`, no `-l`) or PowerShell (`pwsh`/`powershell.exe`
   if present), keep the label in `views_terminal.rs` accurate. Shell must
   start in the project folder with the same `BUFFDECK_HOME`/PATH helper env.
3. **Command-line flags for Ctrl+C in PTY** (`pty_session.rs:841` `encode_key`):
   verify Ctrl+C, Ctrl+D, arrows, and paste map correctly for ConPTY. There
   is already a `#[cfg(all(test, windows))]` test block at line 938 to extend.
4. **CLI binary discovery** (`config.rs:593` `cli_bin`): on this PC Freebuff
   is an npm global shim at `%APPDATA%\npm\freebuff.cmd`, not
   `~/.config/manicode/freebuff.exe`. Add the npm/global candidates and
   `.cmd` handling to `cli_bin` and to the Freebuff login/launch gate, or
   document `BUFFDECK_CLI_BIN`.
5. **`freebuff` Desktop data path** (`desktop.rs:273`): already checks
   `~/.config/freebuff-desktop`; confirm it also reads `%APPDATA%` and works
   with SQLite WAL files on Windows (`desktop.rs` opens desktop DBs; test
   with a copy, never the real profile).
6. **Test isolation on Windows**: `scan.rs` engine test (and any test using
   `ScanEngine`) reads the real desktop home. Set `BUFFDECK_DESKTOP_HOME` to
   a temp dir in all such tests so the Windows suite is deterministic and
   never reads real user data (hard rule).

### P1 - features that silently do nothing on Windows

7. **Desktop notifications** (`notify.rs:212`): always calls `gdbus`.
   Add a Windows branch: `BUFFDECK_NOTIFY_CMD` first (already works), else a
   PowerShell WinRT toast or a tray balloon; fail quietly. Bell list and
   quiet rule already work.
8. **External Freebuff CLI detection / stop** (`history.rs:1166,1184,1215`):
   `pid_is_freebuff_cli` reads `/proc/<pid>/cmdline`; on Windows it returns
   false, so external CLI ownership and STOP are dead. Use
   `QueryFullProcessImageNameW` (already used in `desktop_pane.rs`) plus WMI
   or `wmic`/PowerShell `CommandLine` fallback to match `freebuff`/`node`.
9. **`terminate_pid`** (`platform.rs:45`): no-op on Windows. Use
   `taskkill /PID` (graceful-ish; Windows has no SIGTERM) or
   `GenerateConsoleCtrlEvent` for console children.
10. **Process liveness in worker queue** (`worker_queue.rs:239`): on
    non-Unix `pid_alive` always returns `true`, so a stale lock is only
    reclaimed by the 15 s timeout. Use `instance::pid_running(pid)`.
11. **Freebuff CLI installer** (`app.rs:9665` `do_install_cli`): runs a
    hardcoded `bash` script that downloads `freebuff-linux-x64.tar.gz`.
    Add a Windows branch (PowerShell `Invoke-WebRequest` + `Expand-Archive`
    + SHA-256 check, Windows release URL) or hide the install button on
    Windows with a clear "install with npm" message.
12. **Studio Node lookup** (`studio.rs:98`): prefers
    `/mnt/c/Program Files/nodejs/node.exe` (WSL path). On Windows resolve
    `node.exe` from PATH and standard install folders; hosted Studio is
    optional but should work.
13. **Doctor / checkup** (`checks.rs:135,142`): `helper_on_path` checks
    `buffdeck-msg` without `.cmd`; `os_name` reads `/etc/os-release`. Add
    `.cmd`/`PATHEXT` lookup and a Windows OS name (`GetVersionEx` or
    `cmd /C ver`).
14. **ProjMap launch** (`project.rs:837,874,915,945`): `open_projmap` uses
    `/proc`, `hyprctl`, and `$HOME/Projects/projmap/target/...`. Wire the
    new `projmap-win` binary: `projmap.exe` on PATH or
    `%USERPROFILE%\Projects\projmap\target\{release,debug}\projmap.exe`
    (also look next to `buffdeck.exe`), enumerate with `tasklist /FI
    "IMAGENAME eq projmap.exe"`, focus with the Win32 window search already
    in `desktop_pane.rs`. Remove the Linux `hyprctl` call from the Windows
    path. This is the first card because `projmap-win` is ready.
15. **Helper install outside BuffDeck** (`control.rs:1220`): only writes
    to `~/.local/bin`. On Windows write `buffdeck-msg.cmd` into
    `<buffdeck_home>/bin` (done) and document adding it to PATH, or copy to
    `%LOCALAPPDATA%\Microsoft\WindowsApps`.

### P2 - configuration, docs, and verification

16. **Per-provider isolation** (`providers/mod.rs:530`): only XDG vars are
    set. On Windows also set `APPDATA`, `LOCALAPPDATA`, `USERPROFILE`
    (pointing to a private folder under `<buffdeck_home>/providers/<alias>/`)
    if the provider honours them; otherwise document that isolation is
    partial on Windows.
17. **Night mode sleep inhibit** (`night.rs:319`): no-op on Windows. Add
    `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` or keep
    the no-op and state the limit in docs.
18. **Windows e2e**: `scripts/e2e.sh` needs sway/grim. Add a small
    PowerShell or Rust e2e runner for Windows covering at least: app starts
    and opens WORKBENCH, single-instance lock, `buffdeck-msg --version` /
    `status`, loopback control route, `--fleet-json`, CODE terminal shell,
    ProjMap launch, shutdown. Run with temp `BUFFDECK_HOME`/`HOME` and fake
    CLIs, never real config folders (hard rule).
19. **Fonts and titlebar**: `app.rs` uses `FONT_MONO`/UI font names defined
    in `theme.rs`/`views_common.rs`. Check the font resolves on Windows
    (fall back to "Cascadia Mono"/"Consolas"/"Segoe UI" as ProjMap does).
20. **Docs**: `docs/CROSS-PC.md` line 133 "Windows tree carries shims" is
    stale; update install steps (npm Freebuff, `buffdeck-msg.cmd` on PATH,
    firewall rules already there) and add a Windows section to README.

## 5. Suggested card order (file-disjoint waves)

| Wave | Cards | Files | Acceptance |
| --- | --- | --- | --- |
| W1 | W1a path prefix, W1b Windows test isolation, W1c night/preview tests | `build.rs`, `code.rs`, `control.rs` (goal paths), `project.rs`, `scan.rs` tests, `night.rs` test, `preview.rs` test | `cargo test --bin buffdeck` on Windows: 0 failed |
| W2 | W2a ProjMap Windows launch, W2b CODE terminal shell + `encode_key`, W2c CLI binary discovery | `project.rs` (ProjMap section only), `pty_session.rs`, `views_terminal.rs`, `config.rs`, `desktop.rs` | launch ProjMap from WORKBENCH MAP; terminal tab runs `cmd`/`pwsh` in folder; `--doctor` finds Freebuff |
| W3 | W3a notifications + `terminate_pid` + worker liveness, W3b external CLI detection/stop | `notify.rs`, `platform.rs`, `worker_queue.rs`, `history.rs` | toast appears when unfocused; STOP kills a fake external CLI; stale lock reclaimed |
| W4 | W4a Freebuff CLI installer Windows branch, W4b Studio node lookup, W4c doctor/helper path | `app.rs` (installer fn), `studio.rs`, `checks.rs`, `control.rs` (helper bin note) | install button works or explains npm; `--doctor` all green on this PC |
| W5 | W5a provider env isolation + night inhibit, W5b Windows e2e runner, W5c fonts/titlebar + docs | `providers/mod.rs`, `night.rs`, new `scripts/e2e.ps1` or Rust test, `theme.rs`, docs | e2e passes on Windows with temp homes; docs updated |

Rules for every card:

- Temp `BUFFDECK_HOME`/`HOME`/`USERPROFILE`/`BUFFDECK_DESKTOP_HOME` in tests;
  never touch real `~/.config/freebuff-desktop`, `~/.config/manicode`,
  `~/.config/buffdeck`, `~/.local`, `~/.codex`.
- No wrappers, proxies, or account rotation; Freebuff stays gated and
  human-started; no new dependencies without a reason (Win32 APIs come from
  the existing `windows-sys` crate, features list in `Cargo.toml`).
- Keep `INPUT_IDS`, action names, `Nav` variants, and CLI flags stable.
- After each wave: run `cargo check --all-targets` and `cargo test` on
  Windows, plus the Linux e2e in WSL when the change touches shared code.

## 6. Verification commands (Windows, Git Bash)

```sh
cargo check --all-targets
cargo test --bin buffdeck            # target: 0 failed (baseline 8 failed)
cargo test --bin fbacct
cargo build                           # then launch target/debug/buffdeck.exe
cargo run -- --doctor
cargo run -- --desktop-pane status
cargo run -- msg status
```

Keep the WSL e2e as the regression gate for UI and control flows:
`CARGO_TARGET_DIR=$HOME/.cache/buffdeck-target ./scripts/e2e.sh all`.

## 7. Open questions for the user

1. Should the CODE TERMINAL default to `cmd.exe` or PowerShell (`pwsh` when
   installed) on Windows?
2. Should BuffDeck install its state under `%USERPROFILE%\.config\buffdeck`
   (current behaviour, matches this PC's existing folders) or move to
   `%APPDATA%\buffdeck`? Keeping `.config` avoids migration and matches
   Freebuff's own folder layout on this PC.
3. Is a native toast enough for notifications, or is a tray icon in scope?
   Answered 2026-12-21: both — native toast stays the default and the tray
   icon is an opt-in CONFIG → NOTIFICATIONS option (gap 7).

## 8. K wave delivery status (2026-12-20)

All 20 gaps were handled in the K wave (see [KANBAN.md](KANBAN.md) and
TASKS.md K1–K12). The gap table below is the delivery record; the sections
above are kept as the original study and baseline.

| Gap | Status | What shipped / remaining limit |
| --- | --- | --- |
| 1 `\\?\` paths | DONE (K1) | `strip_win_prefix` applied in `build.rs`, `code.rs` (preview, edit, git context, worktree list/create/remove), `control.rs` goal/build paths; tests `build::` 12, `code::` 16, `control::` 53 pass |
| 2 CODE TERMINAL shell | DONE (K4) | Windows pick: `BUFFDECK_SHELL` > `%COMSPEC%` (`cmd.exe`) > `pwsh.exe` > `powershell.exe` > `cmd.exe`; args none for cmd, `-NoLogo` for PowerShell, never `-l`; TERMINAL label shows shell basename. **Open question 1 answered:** default is `%COMSPEC%` (cmd.exe) for reliability; set `BUFFDECK_SHELL` to a PowerShell path to change it. Real ConPTY tab was not observed on Windows. |
| 3 `encode_key` Ctrl+C etc. | DONE (K4) | Pure `portable_tests` on Windows cover Enter, Esc, Tab, Backspace, Ctrl+C, arrows and modifiers; existing Unix spawn tests (2 ignored on Windows) untouched. Not observed in a live ConPTY session. |
| 4 CLI binary discovery | DONE (K4) | `cli_bin` Windows order: `BUFFDECK_CLI_BIN`, `~/.config/manicode/freebuff.exe`, PATH `freebuff.exe`, `%LOCALAPPDATA%\Programs\freebuff\freebuff.exe`, `%APPDATA%\npm\freebuff.cmd`, fallback exe path; `cli_invocation` wraps `.cmd/.bat` through `cmd.exe /C` (used by `pty_session`, `checks::cli_version`, `cli_release::detect_version`). On this PC it resolves to `freebuff.exe (0.2.39)`. |
| 5 Desktop data path | DONE (K4) | `desktop_home_in` also checks `%APPDATA%\freebuff-desktop` (when `state.json` exists) after `~/Work/desktop` and before `~/.config/freebuff-desktop`; temp-dir tests in `desktop::` (5 pass). SQLite WAL reads were not re-tested against a real Windows profile copy. |
| 6 Test isolation | DONE (K2) | `scan.rs` tests set temp `BUFFDECK_HOME`/`BUFFDECK_DESKTOP_HOME` with a mutex-guarded restore; the full Windows suite no longer reads the real desktop home (661 passed, 0 failed, 7 ignored). |
| 7 Notifications | DONE (K5, PW wave toast + balloon, WIN-TRAY tray icon 2026-12-21) | `BUFFDECK_NOTIFY_CMD` stays first; Windows fallback now tries a native Windows toast first (WinRT `Windows.UI.Notifications`, `ToastText02` XML with escaped title/body, PowerShell AppId, hex env vars, `-EncodedCommand`, 9 s kill, background thread) and falls back to the hidden PowerShell WinForms `NotifyIcon` balloon when any toast step throws (for example on PowerShell 7, which cannot load WinRT types). `BD_NOTIFY_DRY=1` builds the toast XML and notifier without calling `Show` and prints `toast-ok` or `toast-fail:<reason>`. **Tray icon option (2026-12-21, WIN-TRAY):** `Settings.notify_tray` (default off) and CONFIG → NOTIFICATIONS → TRAY ICON (`notify-tray`) start a hidden `BuffDeckTray` window on its own thread with a real tray icon (`Shell_NotifyIconW`: NIM_ADD, NIM_MODIFY + NIF_INFO balloon, NIM_DELETE on stop, stock `IDI_APPLICATION`, tooltip with the notice count, click raises BuffDeck, `TaskbarCreated` re-add; `src/tray/mod.rs`, `src/tray/win.rs`); on Windows `notify::notify` asks `tray::show` first when the icon is active and keeps the PowerShell toast/balloon helper as fallback; `Win32_System_LibraryLoader` + `Win32_UI_Shell` added to the existing windows-sys crate. **Open question 3 answered:** default toast + balloon helper, opt-in tray icon. No real toast was shown in tests; the tray balloon was shown in the windowed e2e (`[tray] balloon shown ok=true`, icon reported by the shell at 1738,1032 32x48) but not viewed by eye; dry run: PowerShell 5.1 `toast-ok`, pwsh 7 `toast-fail:Unable to find type ...`. |
| 8 External CLI detection/stop | DONE (K5) | `pid_is_freebuff_cli` Windows branch: `OpenProcess` + `QueryFullProcessImageNameW`, then cached CIM `CommandLine` (1.5 s timeout, cap 64) for `node.exe`/`cmd.exe`/`bun.exe`/`npx.exe`; pure matchers reject `buffdeck.exe`; `/proc` path unchanged on Linux. Not run against a live external CLI. |
| 9 `terminate_pid` | DONE (K5) | Windows runs hidden `taskkill /PID <pid>` (no `/F`); `kill_pid` stays `taskkill /F /PID /T`. Unit-tested args builder; no real process killed in tests. |
| 10 Worker liveness | DONE (K5) | `worker_queue::pid_alive` non-Unix calls `instance::pid_running(pid)`; `worker_queue::` 9 tests pass. |
| 11 Freebuff CLI installer | DONE (K9) | Windows branch in `do_install_cli`: when npm is on PATH runs hidden `npm install -g freebuff` (180 s timeout) and re-resolves `cli_bin`; otherwise shows "Install Freebuff CLI with npm: npm install -g freebuff (Node 22+ required), then check again." Linux tarball branch unchanged. Real npm install not run in this wave. |
| 12 Studio Node lookup | DONE (K11) | `studio.rs` `pick_node`/`node_command`: Windows `C:\Program Files\nodejs\node.exe`, then x86 folder, else `node` on PATH; non-Windows keeps the `/mnt/c` check then `node`. Pure tests; no Node spawn in Rust tests. |
| 13 Doctor / checkup | DONE (K9) | `helper_on_path` checks `buffdeck-msg.cmd`, `.exe`, `.ps1` (and extensionless) on Windows; doctor helper row names `<home>/bin`; `os_name` runs hidden `cmd /C ver` and parses `Windows 11 (10.0.26100)` for build >= 22000 else Windows 10; `cli_version` uses `cli_invocation`. Temp-home doctor: CLI binary PASS, helper PASS with `.cmd` on PATH. |
| 14 ProjMap launch | DONE (K3) | `project.rs`: Windows discovery (`BUFFDECK_PROJMAP_BIN`/`PROJMAP_BIN`, PATH, next to `buffdeck.exe`, repo layout, `Projects/projmap{,-win}/target/{release,debug}`), hidden `tasklist` CSV PID lookup, focus via `EnumWindows` + hidden PowerShell `AppActivate` fallback, `spawn_projmap` uses `config::home_dir()` + `DETACHED_PROCESS`; Linux `hyprctl` path and messages unchanged. Follow-up: `projmap_window_rank` picks the exact `ProjMap` title first, then a title containing `projmap`, then another visible window; it skips console windows (`ConsoleWindowClass`, `PseudoConsoleWindow`), untitled windows, and (for the other-window fallback) tool windows and windows smaller than 120x80; `find_projmap_window` waits up to ~1 s for the window of a just-started ProjMap; `activate_projmap_window` restores minimized windows, then `SetForegroundWindow`; fallback `ps_focus_script(pid)` activates by PID (exit code checked); if both fail `open_projmap` still returns Ok with a note that the window could not be brought to the front. `projmap-win/target/debug/projmap.exe` exists; `cargo test --bin buffdeck project::` 17 passed (`projmap_window_rank`, `ps_focus_script` tests included); `cargo check` exit 0. Real window launch/focus not observed. |
| 15 Helper install outside BuffDeck | DONE (K9) | `helper_dir()` is `<buffdeck_home>/bin` on every OS; Windows writes `buffdeck-msg.cmd` via label-based `cmd_wrapper_script` (quoted exe, `%` doubled, `%errorlevel%` at run time). Documented: add `%USERPROFILE%\.config\buffdeck\bin` to PATH for cmd/PowerShell outside BuffDeck tabs. Nothing is copied to `%LOCALAPPDATA%\Microsoft\WindowsApps`. |
| 16 Per-provider isolation | DONE (K8, best effort) | `isolated_env_vars` sets XDG vars on every OS and on Windows also `APPDATA`/`LOCALAPPDATA`/`USERPROFILE` under `<buffdeck_home>/providers/<alias>/win/{roaming,local,home}`. Documented as best effort: a provider that ignores these variables still shares the real profile. |
| 17 Night sleep inhibit | DONE (K2) | Windows `spawn_inhibit` runs hidden PowerShell (`-EncodedCommand`) looping `SetThreadExecutionState(0x80000001)` every 25 s while the BuffDeck pid is alive, cleared on exit; `night_stop_inhibit` kills the child. Script builder unit-tested; the real power state was not observed. |
| 18 Windows e2e | DONE (K10 headless smoke, PW wave 13 checks, windowed e2e 2026-12-21) | `scripts/smoke-windows.ps1` (PS 5.1/7) runs 13 headless checks with temp homes: exe-exists, version, msg help, doctor, fleet-json, goal-cli, flow-cli, workflow-cli (`status --json`, `set desktop_models`, status again), tool-cli (`tool list` 9 tools), tool-help (`tool help` privacy note + `tool run` usage error), computer-cli (`computer status`), desktop-pane status, temp-home isolation → 13 passed, 0 failed on PowerShell 5.1 and 7. Not covered by the smoke script: visible GUI/WORKBENCH, single-instance lock (needs the GUI), CODE terminal, ProjMap launch, shutdown. **Windowed e2e:** `scripts/e2e-windows.ps1` (2026-12-21) covers the visible window, single-instance lock, loopback control route, CODE TERMINAL shell, ProjMap launch/focus and shutdown with temp homes (15 passed, 0 failed, 0 skipped on PowerShell 5.1 and 7, including the tray icon + balloon checks and the PrintWindow capture + drawn-pixel checks for the BuffDeck and ProjMap windows); see §9. Still not covered: mouse/keyboard clicks, the look of the windows, the tray balloon or a real toast on screen by eye. The Linux e2e suites remain the UI regression gate in WSL. |
| 19 Fonts and titlebar | DONE (K10) | `src/widgets.rs`: Windows `Segoe UI` / `Cascadia Mono`; non-Windows keeps `Adwaita Sans` / `JetBrainsMono Nerd Font`; `widgets::` test passes. Font rendering in the Windows window was not viewed by eye. |
| 20 Docs | DONE (K12) | `docs/CROSS-PC.md` Windows section refreshed; README has a Windows setup section and links to the new docs; AGENTS/PROJECT-CONTEXT/WORKBENCH-ROADMAP/KANBAN/CHANGELOG updated. |

**Open question 2 answered:** BuffDeck state stays under
`%USERPROFILE%\.config\buffdeck` (matches the existing folders on this PC and
Freebuff's own `~/.config/manicode` layout; no migration).

### Final verification (Windows, 2026-12-20, after W2 integration)

```sh
cargo check --all-targets     # exit 0 (only 2 pre-existing snapshots.rs unused-`path` warnings)
cargo test --bin buffdeck     # 661 passed, 0 failed, 7 ignored; exit 0
cargo build --bin buffdeck    # exit 0
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1  # 9 passed, 0 failed, exit 0
cargo test --manifest-path projmap-win/Cargo.toml   # 23 passed, 0 failed, exit 0
python flowkit/test_flow.py   # 31 tests OK
node --test hosted/tool_agent.test.mjs  # 7 pass
node --test hosted/providers.test.mjs   # 6 pass
```

CLI smoke with a temp home (`BUFFDECK_HOME`/`HOME`): `buffdeck.exe msg workflow status`,
`set desktop_models` (persisted in `settings.json`), `status --json`, bogus preset
exit 1; `msg tool list` (9 tools); `msg computer status` (windows,
powershell, screenshot yes, input yes); `msg tool run` with no task exits 1 with
usage.

WSL regression gate: `./scripts/e2e.sh flow` passed after W1 (8.4 s, 6 checks).
The full `./scripts/e2e.sh all` (31 suites) re-run after W2 is recorded in
TASKS.md (K0) by the integrator.

### PW wave verification (Windows, 2026-12-20, after integration)

```sh
cargo fmt --check             # exit 0
cargo clippy --all-targets -- -D warnings   # exit 0 on Windows (48 warnings fixed) and in WSL (clippy component added; fixed one Linux-only needless_return in computer.rs)
cargo check --all-targets     # exit 0, zero warnings
cargo test --bin buffdeck     # final run after audit fixes: 671 passed, 0 failed, 7 ignored (678 total; earlier full runs hit timing flakes in report_history, plus once concurrent_reads_stay_consistent; both pass alone)
cargo build --bin buffdeck    # exit 0
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1  # 13 passed, 0 failed, 0 skipped, exit 0
powershell.exe ... scripts/smoke-windows.ps1 -Exe target/debug/buffdeck.exe       # 13 passed, 0 failed, 0 skipped
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1           # 13 passed, 0 failed, 0 skipped
python flowkit/test_flow.py   # 31 tests OK
node --test hosted/providers.test.mjs   # 6 pass
node --test hosted/tool_agent.test.mjs  # 9 pass
```

Toast dry run (no `Show` call): extracted `windows_notify_script` via hidden
PowerShell with `BD_NOTIFY_DRY=1` and hex title/body -> PowerShell 5.1 exit 0
stdout `toast-ok`; `pwsh.exe` 7 exit 1 stdout `toast-fail:Unable to find
type [Windows.UI.Notifications.ToastNotificationManager, ...]` (normal runs
then use the balloon fallback). `cargo test --bin buffdeck notify::` 6 pass
(includes `windows_toast_dry_run_reaches_winrt_without_showing`, a real hidden
PowerShell dry run that prints `toast-ok` and never calls `Show`;
`notify_windows` clears an inherited `BD_NOTIFY_DRY`, and the hex decode is
wrapped so bad env hex cannot skip the fallback), `workbench::` 13 pass,
`toolcall::` 13 pass; the narrow provider hover card was viewed in
`hover-prov-420x800.png` (bottom-anchored, does not cover the chip). WSL
`cargo check --all-targets` zero warnings and WSL `cargo clippy --all-targets
-- -D warnings` exit 0; WSL `./scripts/e2e.sh workbench` PASS with
`wb-hover-narrow-prov` + `wb-hover-narrow-prov-clear`; clean WSL `./scripts/e2e.sh all`
after the audit fixes: 30/31 suites passed in 412.8s, only `ui` failed at the
PLAN-mode build-write check and passed alone right after (53.9s; a concurrent
Windows rebuild made 5 suites flaky, all passed alone); the pre-audit run
passed 31/31 in 403.7s. `take_shot` retries a blank frame and `autopilot`
retries `task next` before the first scan (`clicks` CLOSE point fixed to 920,
566; earlier full runs in the wave were timing-flaky).

**Still not observed on Windows:** the windows live on screen by eye (the
visual check viewed `PrintWindow` captures, see §9), the ARCH button, a real
ProjMap focus change, a real notification by eye (the tray balloon was
accepted by the shell and shown but not viewed; PW wave only ran the toast dry
run), a real `taskkill`, a live external CLI detection, a live model call
through the tool loop, and real mouse/keyboard input or a real screenshot from
the computer bridge. WORKBENCH, CODE terminal, CONFIG workflow pills and the
ProjMap window were viewed from real captures on 2026-12-21 (WIN-VISUAL).

## 9. Windowed Windows e2e (2026-12-21)

`scripts/e2e-windows.ps1` (PowerShell 5.1 and 7) covers what the headless
`scripts/smoke-windows.ps1` cannot: it launches the real debug `buffdeck.exe`
window with temp `BUFFDECK_HOME`, `BUFFDECK_DESKTOP_HOME` and `HOME`, so the
real config folders are never read or written. The window opens on CODE with
the debug startup hooks (`BUFFDECK_DEV_NAV=code`, `BUFFDECK_DEV_START=none`,
`BUFFDECK_DEV_CODE_TERM=1`, `BUFFDECK_DEV_CODE_TERM_CMD="echo shell-ok &
exit"`) and `BUFFDECK_PROJMAP_BIN` pointing at `projmap-win`'s debug exe.
`USERPROFILE`, `APPDATA`, `LOCALAPPDATA` and `FREEBUFF_DESKTOP_STATE_PATH`
also point under the temp root, because the started `projmap-win` looks for
Freebuff Desktop state in the user profile. The
window stays on screen for about 6 s when all checks pass (longer if a step
times out). The script stops
every process it started in its `finally` block (the app process tree via
`taskkill /F /T`), and the temp folder is removed even when setup or a check
fails.

| Check | What it proves | Result (2026-12-21) |
| --- | --- | --- |
| `exe-exists`, `projmap-exe` | debug `buffdeck.exe` (hooks compiled in) and `projmap-win` `projmap.exe` are present | PASS |
| `window` | a visible top-level window of the app PID has title `BuffDeck` and a real size | PASS (`1116x739`, seeded 1100x700 + frame) |
| `window-draw` | `PrintWindow` (`PW_RENDERFULLCONTENT`) captures the real BuffDeck window; the capture is exactly the window rect (>= 600x400) and its client area is drawn (>= 64 colors, >= 16 quantized colors, >= 5% pixels differ from the dominant color) | PASS (`1116x739`, client `8,31 1100x700`; 9009 colors (2684 quantized); non-bg 52.4%; luminance sd 26.5; BMP saved under the temp root with `-KeepTemp`) |
| `lock-file` | `instance.lock` holds the app PID and the log has `starting (pid N)` | PASS |
| `ctl-route` | `buffdeck msg targets` (loopback control route inside the running app) answers | PASS (354 chars) |
| `temp-home` | `instance.lock`, `ctl.env`, `logs/buffdeck.log` are written under the temp home | PASS |
| `tray-icon` | with `notify_tray: true` in settings, the hidden `BuffDeckTray` window exists and `Shell_NotifyIconGetRect` finds the icon in the notification area | PASS (icon at 1738,1032 32x48; log `[tray] icon added`) |
| `tray-notice` | the startup notice (`BUFFDECK_DEV_NOTIFY=1`) goes through the tray and the tray shows its balloon | PASS (`dev notify evidence: sent tray=true`; `[tray] balloon shown ok=true title=BuffDeck · Test notice`) |
| `single-instance` | a second `buffdeck.exe` exits 0 in 0.1 s, prints and logs `BuffDeck is already running (pid N)`; first window and lock stay | PASS |
| `code-terminal` | CODE TERMINAL starts the default Windows shell (`%COMSPEC%`, `cmd.exe`) in the temp project, runs `echo shell-ok & exit`, shows `shell-ok` on the screen text and exits 0 | PASS (`shell tab 1 started ... in <temp project>`; screen text has `Microsoft Windows [Version 10.0.26300.10251] ... project>echo shell-ok & exit` then `shell-ok`; `dev shell evidence: exit=Some(0) saw_shell_ok=true tab=1`) |
| `projmap-launch` | `buffdeck msg projmap` reaches the app's `/ctl/open-projmap` route, spawns `projmap.exe`, and a visible `ProjMap` window appears | PASS (`Opened ProjMap.`; window `ProjMap` `1256x899`) |
| `projmap-draw` | the same `PrintWindow` capture + drawn-pixel check for the ProjMap window (exact window rect, min 1000x600); skipped when `projmap-launch` is skipped | PASS (`1256x899`, client `8,31 1240x860`; 2210 colors (1205 quantized); non-bg 46.0%; luminance sd 22.8) |
| `projmap-focus` | a second `msg projmap` returns exactly `ProjMap is already open.` (a focus failure fails the check); exactly one `projmap.exe` exists | PASS (`ProjMap is already open.`) |
| `shutdown` | WM_CLOSE on the real window exits 0, logs `BuffDeck shutting down` + `BuffDeck stopped` + `[tray] icon removed`, removes `instance.lock`, `ctl.env` and the tray window, and rewrites `ui_state.json` (content differs from the seed, mtime newer) with a valid window | PASS (exit 0 in 0.3 s; window 1100x700) |

Run on the debug build from HEAD `dee4c23` (`cargo build --bin buffdeck` exit
0): PowerShell 5.1 gave 11 passed, 0 failed, 0 skipped, exit 0; PowerShell 7
(`pwsh`, default exe path) gave 11 passed, 0 failed, 0 skipped, exit 0. No
`buffdeck.exe` or `projmap.exe` process and no temp folder was left after
either run.

Audit fix (same day): `USERPROFILE`, `APPDATA`, `LOCALAPPDATA` and
`FREEBUFF_DESKTOP_STATE_PATH` now point under the temp root (before this,
`projmap.exe` could read the real `%USERPROFILE%\.configreebuff-desktop`
state); `projmap-focus` requires exactly `ProjMap is already open.`;
`shutdown` requires `ui_state.json` to be rewritten, not just parseable; temp
setup sits inside the `try` block; the cleanup kills the app process tree.
Rerun on the final script: PowerShell 5.1 11 passed, 0 failed, 0 skipped,
exit 0 (shutdown 0.5 s); PowerShell 7 11 passed, 0 failed, 0 skipped, exit 0
(shutdown 0.4 s); no leftover processes or temp folders.

**Tray icon option (WIN-TRAY, 2026-12-21):** the script now seeds
`notify_tray: true` and `BUFFDECK_DEV_NOTIFY=1`, so it adds two checks (13
total): `tray-icon` and `tray-notice` (table above). The debug window stays on
screen about 6 s and shows one real tray balloon from the BuffDeck tray icon.
Run on the debug build with `src/tray/`: PowerShell 5.1 gave 13 passed, 0
failed, 0 skipped, exit 0; PowerShell 7 gave 13 passed, 0 failed, 0 skipped,
exit 0; no `buffdeck.exe` or `projmap.exe` process and no temp folder was left
after either run.

**Window drawing (WIN-E2E-DRAW, 2026-12-21):** the script now captures both
real windows with `PrintWindow` (`PW_RENDERFULLCONTENT` into a top-down 32-bit
DIB; pure GDI in `BdWin32.Capture`/`Analyze`/`SaveBmp`, no `System.Drawing`,
so PowerShell 5.1 and 7 both work) and checks that each capture is exactly
the size of the window rect and that its client area is not blank (distinct
colors, 15-bit quantized colors, the share of pixels that differ from the
dominant color, luminance spread). The checks retry while the first frame
draws; captures are saved as 32-bit BMP files under the temp root with
`-KeepTemp`. Adds two checks (15 total): `window-draw` and `projmap-draw`
(table above). Run on the debug build: PowerShell 5.1 gave 15 passed, 0
failed, 0 skipped, exit 0; PowerShell 7 gave 15 passed, 0 failed, 0 skipped,
exit 0; a repeat 5.1 run gave 15/0/0 too; the saved captures were converted
to PNG and viewed (real CODE screen with the temp project path; real ProjMap
"All projects" screen); no `buffdeck.exe` or `projmap.exe` process and no
temp folder was left after any run.

**Visual GUI check (WIN-VISUAL, 2026-12-21):** the script adds an optional
`-ShotDir <dir>` mode. `BdWin32.SavePng` writes real PNG files with pure .NET
(`DeflateStream` + CRC32, no `System.Drawing`, PowerShell 5.1 and 7), and
`Get-WindowShot` saves PNG or BMP by the file extension. The run saves
`windows-code.png` after the CODE TERMINAL check and `windows-projmap.png`
from the ProjMap drawing capture, then makes two more short temp-home
launches: `windows-workbench.png` (1280x800 seed) and `windows-config.png`
(CONFIG with `BUFFDECK_DEV_SETTINGS_ADV=1`, 1500-wide seed, clamped by
Windows to 1500x1032). Posted `WM_MOUSEMOVE`/`WM_MOUSEWHEEL` messages to that
test window only scroll the CONFIG page to the WORKFLOW pills without moving
the real cursor. The checks stay at 15; the shots print `SHOT  <name>` lines.
Run on 2026-12-21 with the fresh debug binary: PowerShell 5.1 gave 15 passed,
0 failed, 0 skipped, exit 0; PowerShell 7 gave 15 passed, 0 failed, 0 skipped,
exit 0 (PNG files written in both).

The four PNGs (`docs/screenshots/windows-workbench.png`, `windows-code.png`,
`windows-config.png`, `windows-projmap.png`) were viewed:

- **WORKBENCH (1280x800):** top bar (name, READY, peer pill, COMMAND, NIGHT
  MODE, bell, clock), sidebar (FREEBUFF row, PROJECTS with NEW/ASK, search,
  MAP, project row with path and `no git · now · E2E-WIN`, HOSTED HELPERS /
  NO COMPUTER USE roster with all nine agents and levels), WORKBENCH header
  with Chat/Code switch, Freebuff center (fair-use notice and buttons,
  WORKFLOW · FLOWKIT card with the idea box and ten buttons, open tabs,
  handoffs, footer note). No clipping or overlap.
- **CODE terminal (1100x700):** header with READ-ONLY pill, folder path row
  with OPEN/REFRESH, seven tabs with TERMINAL active, shell chips (`shell 1
  (cmd) (ended)`, NEW SHELL, COPY, CLOSE), the sandbox note (wraps), the
  cmd.exe banner, the `echo shell-ok & exit` prompt and output, the SHELL
  ENDED bar. No clipping or overlap.
- **CONFIG (1500x1032, scrolled):** CLI engine card with the temp-home account
  rows, LOGIN LIMITS row and install/update controls; PROVIDERS & FAIR USE
  card. The first look found a real bug: the FAIR USE warning paragraph and
  the FREEBUFF AUTOMATION note sat in flex rows without wrapping and were cut
  off at the right edge (the older WSL `settings-config.png` shows the same at
  1280 wide). Fixed in `src/views_accounts.rs` with `.flex_1().min_w_0()` on
  those two text rows and the enabled/roles footer; both paragraphs wrap
  cleanly at 1500 wide and in a temp 1280x900 check capture. The WORKFLOW
  block shows the `WORKFLOW` label, `PRESET · FREEBUFF_CENTER` pill, the three
  preset pills (FREEBUFF CENTER active, DESKTOP + MODELS, DESKTOP + CLI (SAME
  ACCOUNT)) and the summary, capability and docs lines. No clipping or overlap
  after the fix.
- **ProjMap (1240x860):** sidebar (search, New project, Add folder, Quick
  jump, VIEWS counts, Refresh from disk, Keyboard shortcuts, map path and
  account note), All projects page with the health ring, four stat cards,
  SORT chips, the empty state with + New Project, and the status bar. No
  clipping or overlap.

Fix checks: `cargo fmt --check` exit 0; `cargo clippy --all-targets -- -D
warnings` exit 0; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored;
`scripts/e2e-windows.ps1 -ShotDir docs/screenshots` 15/0/0 on PowerShell 5.1
(and 15/0/0 on PowerShell 7 with a temp shot folder).

Limits: ProjMap is opened through the app's `/ctl/open-projmap` route
(`buffdeck-msg projmap`), which calls the same `project::open_projmap` as the
GUI MAP button; the button itself was not clicked. The script does not click
controls with the mouse or keyboard; with `-ShotDir` it saves PNG captures for
a visual review, and the four Windows screens were viewed on 2026-12-21
(WIN-VISUAL). The captures are `PrintWindow` frames, not a live look at the
screen; the tray balloon is accepted by the shell (`ok=true`) and is
shown during the run, but it was not viewed by eye; the tray toggle button was
not clicked with the mouse (the option is seeded in settings), the icon click
(focus BuffDeck) and Explorer-restart re-add were not exercised, and the
PowerShell toast path was not exercised. It does not cover a real Freebuff CLI
login or live model call, or the GitHub Actions Windows job. The WSL e2e
suites remain the UI regression gate.
