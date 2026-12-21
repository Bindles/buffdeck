# BuffDeck Kanban board

Board for the **K wave** (2026-12-20) and the waves after it (PW, RF, AR,
BR, SP, SP2, WIN-E2E, WIN-TRAY), run with `/pd` (parallel delivery,
file-disjoint cards, one integrator, one audit at the end). Card evidence
lives in [TASKS.md](../TASKS.md); this board is generated from it.

**Done** lists finished waves and cards, newest first. **In progress**
lists active cards (none now). **Backlog** lists ideas that are not
scheduled. Status values: `DONE`, `REVIEW`, `IN PROGRESS`, `READY`,
`NEXT`, `BACKLOG`, `BLOCKED`, `DROPPED`.

## Done

| Card | What shipped | Evidence |
| --- | --- | --- |
| SP2 wave (2026-12-21) | Parallel wave of 6 deep-module refactor cards + integrator: `src/views_a2a.rs` -> `src/views_a2a/` (7 files), `src/views_chat.rs` -> `src/views_chat/` (7 files, 1 test), `src/snapshots.rs` -> `src/snapshots/` (9 files, 10 tests), `src/config.rs` -> `src/config/` (10 files, 15 tests), `src/views_prompts.rs` -> `src/views_prompts/` (8 files), `src/autopilot.rs` -> `src/autopilot/` (8 files, 10 tests); same public API, test names and comments; runner restart cancelled 2 cards after they wrote their files and the integrator finished them (`pal()` bindings, `Stateful<Div>` right-pane helpers, two clippy fixes in `views_prompts/list.rs`); 0 out-of-bounds writes | fmt/check/clippy clean (Windows + WSL); `cargo test --bin buffdeck` 676/0/7; Windows e2e 13/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 403.9 s; TASKS.md SP2-0; pushed to `origin/main` |
| SP wave (2026-12-21) | Parallel wave of 6 deep-module refactor cards + integrator: `src/build.rs` -> `src/build/` (7 files, 12 tests), `src/code.rs` -> `src/code/` (10 files, 17 tests), `src/project.rs` -> `src/project/` (6 files, 19 tests), `src/preview.rs` -> `src/preview/` (9 files, 10 tests), `src/a2a.rs` -> `src/a2a/` (10 files, 8 tests), `src/pty_session.rs` -> `src/pty_session/` (9 files; `portable_tests`, `win_probe`, `tests`); same public API, test names and comments; 0 out-of-bounds writes | fmt/check/clippy clean (Windows + WSL); `cargo test --bin buffdeck` 676/0/7; Windows e2e 13/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 402.0 s; TASKS.md SP-0; pushed to `origin/main` |
| WIN-TRAY (2026-12-21) | Windows tray icon option for notifications: `Settings.notify_tray` (default off) + CONFIG → NOTIFICATIONS → TRAY ICON row; `src/tray/` keeps a hidden `BuffDeckTray` window and thread with its own tray icon (`Shell_NotifyIconW`), shows notices as balloons from that icon first and keeps the PowerShell toast/balloon helper as fallback; click raises BuffDeck; icon re-added on Explorer restart; `scripts/e2e-windows.ps1` now has 13 checks (tray-icon, tray-notice, tray icon removed on shutdown) | fmt/check/clippy clean (Windows + WSL); `cargo test --bin buffdeck` 676/0/7; Windows e2e PowerShell 5.1 and 7: 13 passed, 0 failed, 0 skipped, exit 0; TASKS.md WIN-TRAY |
| WIN-E2E (2026-12-21) | Windows windowed e2e: new `scripts/e2e-windows.ps1` launches the real debug app window with temp homes and checks the visible window, `instance.lock`, the loopback control route, the CODE TERMINAL shell (`cmd.exe`, `shell-ok`, exit 0), ProjMap launch + focus, and WM_CLOSE shutdown | PowerShell 5.1: 11 passed, 0 failed, 0 skipped, exit 0; PowerShell 7: 11 passed, 0 failed, 0 skipped, exit 0; TASKS.md WIN-E2E (the script later grew to 13 checks with the tray icon; 13/0/0 on PowerShell 5.1 and 7, TASKS.md WIN-TRAY) |
| BR wave (2026-12-20) | Parallel wave of 5 deep-module refactor cards + integrator: `src/brain.rs` -> `src/brain/` (8 files, 17 tests), `src/views_history.rs` -> `src/views_history/` (7 files, 9 tests), `src/views_overview.rs` -> `src/views_overview/` (4 files), `src/views_fleet.rs` -> `src/views_fleet/` (6 files), `src/history.rs` -> `src/history/` (8 files, 11 tests), same public API and test names, all comment lines kept; one duplicate `use super::*;` removed in `history/tests.rs`. e2e polish: `clicks` NIGHT MODE/USE THIS SLOT/HOLD retries, `autopilot` night schedule poll, third `scale` attempt, `workbench` hover retries (`hover_until`). | fmt/check/clippy clean (Windows + WSL); `cargo test --bin buffdeck` 671/0/7 twice; smoke 13/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 400.1 s; TASKS.md BR-0; pushed to `origin/main`; audit fix: `history` helpers narrowed to `pub(super)`, `clicks` NIGHT MODE poll lengthened to 10 x 0.3 s per click x 3 rounds (`dee4c23`) |
| AR wave (2026-12-20) | Parallel wave of 5 deep-module refactor cards + integrator: `src/control.rs` -> `src/control/` (13 files, 54 tests), `src/app.rs` -> `src/app/` (18 files, 9 tests), `src/views_code.rs` -> `src/views_code/` (8 files), `src/views_workbench.rs` -> `src/views_workbench/` (8 files, 3 tests), `src/desktop_pane.rs` -> `src/desktop_pane/` (6 files, 32 tests), same public API and test names. Runner restart cancelled 3 cards mid-run; the integrator finished them (visibility, unused imports, 179 split warnings cleaned to zero). Two flaky tests fixed: `ReportDirCache` now keys on the sorted report file list with length + mtime (NTFS lazy directory mtime), `TextCache` retries transient non-`NotFound` read errors (Windows rename race). `projmap-win/target/` removed from the commit and ignored. | `cargo fmt --check`, `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings` (Windows + WSL) clean; `cargo test --bin buffdeck` 671/0/7 three times in a row; `cargo build` exit 0; smoke 13/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 429.9 s; TASKS.md AR-0; pushed to `origin/main` |
| RF wave (2026-12-20) | Parallel wave of 4 deep-module refactor cards + 1 e2e reliability card + integrator + audit fixes: `src/msg_cli.rs` -> `src/msg_cli/` (17 files, `pub use dispatch::cli`, 24 tests), `src/views_deck.rs` -> `src/views_deck/` (11 files, same 5 public paths), `src/views_settings.rs` -> `src/views_settings/` (11 files, 1 test), `src/autonomy.rs` -> `src/autonomy/` (10 files, same 18 `autonomy::tests::` names), all with the same public API and no behavior change; `scripts/e2e.sh`: `ui` PLAN/BUILD gate confirmed by refused/allowed `build create` probes with bounded click retries (screenshots only non-blank/diff, wrapped-prompt wait 20 s), `clicks` MORE->STATS and LOG OUT clicks retry with state checks, `scale` uses a fresh sway per screen and retries a dead/blank capture | split checks: `msg_cli::` 24, `views_settings::` 1, `autonomy::` 18 pass, `cargo check --all-targets` exit 0; combined tree: `cargo fmt --check` exit 0, `cargo check --all-targets` zero warnings, `cargo clippy --all-targets -- -D warnings` exit 0 (Windows and WSL), `cargo test --bin buffdeck` 671 passed, 0 failed, 7 ignored, smoke 13/13, WSL `./scripts/e2e.sh ui`/`clicks`/`scale` each PASS at least twice (the integrator also added a `ui` blank-capture retry with a fresh sway + relaunched app after `ui` hit one blank 2759-byte frame; `ui` then passed 3 times); full WSL `./scripts/e2e.sh all` runs A and B both 30/31 (run A only `code` diff-view click flaked and passed alone in 28.7 s; run B only `ui` blank `visual` frame flaked and passed alone in 53.6 s), recorded in TASKS.md RF-0; audit and polish pass recorded in TASKS.md (polish: clean WSL `./scripts/e2e.sh all` = all 31 suites passed in 400.5 s; a pre-existing `control.rs` test fixed to use a temp `BUFFDECK_HOME`, no real-home writes); no real GUI/Windows visual check |
| PW wave (2026-12-20) | Parallel wave of 5 file-disjoint cards + integrator + audit fixes: native Windows toast first (WinRT `ToastText02` XML, XML-escaped title/body, PowerShell AppId, `BD_NOTIFY_DRY=1` headless dry-run switch, hex-decode guard, dry flag cleared for real notices) with the WinForms balloon fallback kept and a hidden PowerShell dry-run test; per-slot WORKBENCH provider hover card on the wide `PROVIDERS` rows and the narrow `wb-narrow-prov-<idx>` chips (bottom-anchored narrow card so it never covers the chip), one `wb_provider_row` helper, `wb_hover_provider`, `provider:<idx>` hover keys kept across renders, e2e pointer hover + clear checks for wide and narrow; `toolcall` module split into `src/toolcall/{mod,tools,tests}.rs` with the same public API (`ToolTransport` alias added); Windows smoke script 13 checks (`workflow-cli`, `tool-cli`, `tool-help`, `computer-cli`); CI Node 22 + Node providers/tool-agent tests + Flowkit tests on Linux and Windows; integrator made `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` clean on Windows and in WSL, removed Linux-only dead-code/unused-mut/needless-return warnings, fixed the `clicks` brain-dialog CLOSE point and made `take_shot`/`autopilot` retry timing flakes | `notify::` 6 pass, `workbench::` 13 pass, `toolcall::` 13 pass, `node --test hosted/providers.test.mjs` 6 pass, `node --test hosted/tool_agent.test.mjs` 9 pass, `flowkit/test_flow.py` 31 OK, smoke 13 passed/0 failed/0 skipped, `cargo fmt --check` exit 0, `cargo clippy --all-targets -- -D warnings` exit 0 (Windows and WSL), WSL `cargo check --all-targets` zero warnings, WSL `./scripts/e2e.sh all` recorded in TASKS.md PW-0; no real toast shown, GitHub Actions not run |
| VISION-1 | Multimodal screenshot reading in the tool loop: `computer_screenshot` PNG attached as an `image_url` part (PNG check, 2,000,000-byte limit, Windows PowerShell `shrink_png` downscale for larger PNGs, newest 2 per request, older ones become `[earlier screenshot omitted]`, attached after all tool results, short note when not attached); `supportsVision`/`limitImages`/`hasImageContent`; free vision+tool model preference with computer use and requirement once an image is attached; explicit non-vision free model refused; BYOK passes images through; `computer::base64` exported; `tool` CLI help says screenshots go to the model provider | `toolcall::` 13 pass (incl. embedded Node runner round trip), `computer::` 11 pass on Windows (incl. real hidden PowerShell shrink test), `node --test hosted/tool_agent.test.mjs` 9 pass, `cargo check` exit 0; no live vision call or real screen capture |
| K12 Docs | README, AGENTS, TASKS, CHANGELOG, PROJECT-CONTEXT, WORKBENCH-ROADMAP, WINDOWS-PORT, KANBAN, CROSS-PC, COMPUTER-USE, WORKFLOW, COST, NATIVE-TOOLS, WORKFLOW-PRESETS updated for the K wave | this docs pass (files listed in TASKS.md K12 row) |
| K11 StudioCost | Windows Node lookup, Studio history trim + token caps (2048 chat / 3072 review), hosted `trimMessages`/`tokenCap`, effort policy (medium default + code exploration, high for deep tasks: research, debugging, performance, verification, max/ultra reserved), `docs/COST.md` | `studio::` 8 pass (2 ignored), `effort::` 5 pass, `node --test hosted/providers.test.mjs` 6 pass, `node --check` pass |
| K10 WinShell | Windows fonts (`Segoe UI` / `Cascadia Mono`; Linux unchanged) and headless `scripts/smoke-windows.ps1` (temp home, 9 checks) | `widgets::` 1 pass; smoke script 9 passed, 0 failed, exit 0 |
| K9 WindowsOps | Windows CLI install branch (`npm install -g freebuff`, hidden, 180 s; clear npm message when npm is missing), doctor `cli_version` via `cli_invocation`, `.cmd/.exe/.ps1` helper lookup, `cmd /C ver` OS name, helper `<home>/bin/buffdeck-msg.cmd` label-based wrapper | `checks::` 4 pass, `installer_tests` 2 pass, `control::` 54 pass; temp-home doctor: CLI binary PASS `freebuff.exe (0.2.39)`, helper passes with `.cmd` on PATH |
| K8 WorkflowPresets | Presets `freebuff_center` (default), `desktop_models`, `desktop_cli_same_account`; `ProviderCaps`/`capabilities`, `role_order`, `target_for_role_for`, `freebuff_account_warning_for`, CONFIG → PROVIDERS → WORKFLOW selector; `Settings.workflow_preset`; Windows provider env isolation (`APPDATA`/`LOCALAPPDATA`/`USERPROFILE`); worker routing and `buffdeck-msg workflow status\|set` wired by integrator | `providers::` 13 pass, `config::` 14 pass (1 ignored), `workflow_preset` 2 pass; temp-home CLI: `set desktop_models` persisted in `settings.json`, `status --json` ok, bogus preset exit 1; UI not viewed |
| K7 ToolsAgent | Native tool loop (`src/toolcall.rs`, 9 tools, path sandbox, read-only default, flags `--allow-write/--allow-shell/--allow-computer`, max_steps 6, output 8000 chars, 2048 tokens, Kilo zero-price check or BYOK `--base-url` + `BUFFDECK_TOOL_API_KEY`, 120 s wall timeout) + computer bridge (`src/computer.rs`; Windows PowerShell, Linux `grim`/`ydotool`/`wtype`, env overrides) + `hosted/tool_agent.mjs` + `buffdeck-msg tool\|computer` + `docs/NATIVE-TOOLS.md` | `toolcall::` 10 pass, `computer::` 9 pass, `msg_cli::` 22 pass, `node --test hosted/tool_agent.test.mjs` 7 pass; CLI (`buffdeck.exe msg ...`): `tool list` 9 tools, `computer status` windows/powershell/screenshot yes/input yes; no live model call or real input observed |
| K6 VideoFlow | 10th step `arch` (`flow-arch`, ACTIONS 50), `improve-architecture` skill (deep modules, daily PR loop), `ARCH-REVIEW.md` + `PR.md` (visual summary, execution evidence, merge danger, rollback), PR evidence + automated checks first in review, context hygiene (150k smart zone, subagents, new session) + effort policy, KIT_FILES 23, FLOW_STEPS 10, `docs/WORKFLOW.md` video map | `python flowkit/test_flow.py` 31 OK; `flowkit::` 7 pass, `flow_action` 4 pass, `actions::` 9 pass; WSL `./scripts/e2e.sh flow` PASS 8.4 s (6 checks); ARCH button not viewed |
| K5 WinServices | `terminate_pid` `taskkill /PID` hidden; PowerShell WinForms balloon notification fallback after `BUFFDECK_NOTIFY_CMD`; worker `pid_alive` uses `instance::pid_running` on non-Unix; `pid_is_freebuff_cli` via `OpenProcess` + `QueryFullProcessImageNameW` + cached CIM `CommandLine` with pure matchers | `platform::` 3, `notify::` 4, `worker_queue::` 9, `history::` 18 pass (1 ignored); notifications/kill/external detection not live-observed |
| K4 Terminal | Windows shell pick (`BUFFDECK_SHELL` > `%COMSPEC%` > `pwsh.exe` > `powershell.exe` > `cmd.exe`, no `-l`, `-NoLogo` for PowerShell), TERMINAL label shows shell basename, `cli_bin` Windows candidates (manicode exe, PATH, `%LOCALAPPDATA%\Programs\freebuff`, `%APPDATA%\npm\freebuff.cmd`), `cli_invocation` for `.cmd/.bat`, `%APPDATA%\freebuff-desktop` home | `pty_session::` 5 pass (2 ignored), `config::` 13 pass (1 ignored), `desktop::` 5 pass; real ConPTY tab not observed |
| K3 ProjMap | Windows ProjMap discovery (`BUFFDECK_PROJMAP_BIN`/`PROJMAP_BIN`, PATH, next-to-exe, repo layout, `Projects/projmap{,-win}`), `tasklist` CSV PID lookup, focus via `EnumWindows` + hidden PowerShell `AppActivate` fallback, spawn uses `config::home_dir` + `DETACHED_PROCESS`; `projmap-win` test fixture fixed; `projmap-win/README.md` | `project::` 15 pass; `cargo test --manifest-path projmap-win/Cargo.toml` 23 passed, 0 failed; discovery resolves to `projmap-win/target/debug/projmap.exe` in a simulated layout; real launch/focus not observed |
| K2 WinTests | `scan` tests isolated to temp `BUFFDECK_HOME`/`BUFFDECK_DESKTOP_HOME`; `night` path assertion cross-platform + Windows sleep inhibit (hidden PowerShell `SetThreadExecutionState` loop, script unit-tested); `preview` connect-timeout wording + wider test loop cap | `scan::` 5, `night::` 9, `preview::` 10 pass; power-state effect not live-observed |
| K1 PathFix | `\\?\` prefix stripped from canonical paths in `build.rs`, `code.rs` (preview/edit/worktrees/git), `control.rs` goal/build paths; `read_preview` directory check before canonicalize | `build::` 12, `code::` 16, `control::` 53 pass |
| K (integrator) | Windows handoff queue delete-pending race fixed (`create_new` access denied 5/32 retry, rename retry, unique temp name); worker routing uses active workflow preset (`resolve_target_for`, `pick_auto_worker_for`) in autonomy/brain/control/app/phone/views_workbench; `cli_release::detect_version` uses `cli_invocation` | `handoff::` 6 pass, parallel test 10/10; full `cargo test --bin buffdeck` 661 passed, 0 failed, 7 ignored |
| FLOW-1 | Standalone Flowkit kit + 9 BuffDeck `flow-*` actions, WORKFLOW card, `buffdeck-msg flow`, `flow` e2e suite | `python flowkit/test_flow.py` 30 OK, WSL `PASS flow`, audit passed |
| COST-1 | `src/effort.rs` policy: medium default + code exploration, high deep tasks, max/ultra reserved | unit tests, docs |
| WIN-PREP | `docs/WINDOWS-PORT.md` gap list and wave plan | doc |

## In progress

Nothing in progress. K0 (integrate + audit) closed in the PW wave
(2026-12-20): WSL `./scripts/e2e.sh all` recorded in TASKS.md PW-0,
`cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` clean on
Windows and in WSL, one `freebuff-auditor` pass run and its worthwhile
fixes applied.

## Done / wave plan archive

Historical card plans as written when the cards were dispatched (old
`src/<mod>.rs` paths are kept as history; current paths are in
[TASKS.md](../TASKS.md) and [PROJECT-CONTEXT.md](PROJECT-CONTEXT.md)).

### W1 - Windows foundation + video workflow (6 cards, DONE)

| Card | Owns (may write) | Deliverable |
| --- | --- | --- |
| K1 PathFix | `src/build.rs`, `src/code.rs`, `src/control.rs` | No `\\?\` paths reach git/node/cmd on Windows; CODE preview of a directory and worktree lists work |
| K2 WinTests | `src/scan.rs`, `src/night.rs`, `src/preview.rs` | Failing Windows tests isolated to temp homes; night mode inhibits sleep on Windows |
| K3 ProjMap | `src/project.rs`, `projmap-win/src/projects.rs`, `projmap-win/README.md` | WORKBENCH MAP finds, starts, focuses `projmap.exe`; `projmap-win` tests pass on Windows |
| K4 Terminal | `src/pty_session.rs`, `src/views_terminal.rs`, `src/config.rs`, `src/desktop.rs` | CODE terminal picks cmd/pwsh on Windows; Freebuff CLI found via manicode exe / PATH / npm shim |
| K5 WinServices | `src/platform.rs`, `src/notify.rs`, `src/worker_queue.rs`, `src/history.rs` | Stop, notify, worker liveness, external CLI detection work on Windows |
| K6 VideoFlow | `flowkit/**`, `src/flowkit.rs`, `src/actions.rs`, `src/views_workbench.rs`, `docs/WORKFLOW.md` | 10th step `flow-arch` (`improve-architecture`, deep modules), PR evidence in review, context hygiene, full video map |

### W2 - Tools, presets, Windows ops, cost (5 cards, DONE)

| Card | Owns (may write) | Deliverable |
| --- | --- | --- |
| K7 ToolsAgent | `src/computer.rs`, `src/toolcall.rs`, `hosted/tool_agent.mjs`, `hosted/tool_agent.test.mjs`, `src/main.rs`, `src/msg_cli.rs`, `docs/NATIVE-TOOLS.md` | Native tool calling (files, search, shell, git, computer-use) with fake-server tests; `buffdeck-msg tool list\|run`, `buffdeck-msg computer ...` |
| K8 WorkflowPresets | `src/providers/mod.rs`, `src/config.rs`, `src/views_accounts.rs`, `docs/WORKFLOW-PRESETS.md` | Presets `freebuff_center`, `desktop_models`, `desktop_cli_same_account`; capability flags; preset-aware worker routing + CONFIG selector; Windows provider env isolation |
| K9 WindowsOps | `src/app.rs`, `src/checks.rs`, `src/control.rs` | Windows CLI install path (npm) or clear message; doctor `.cmd`/OS-name checks; helper `.cmd` path |
| K10 WinShell | `src/widgets.rs`, `scripts/smoke-windows.ps1` | Windows fonts (`Segoe UI` / `Cascadia Mono`); temp-home Windows smoke script |
| K11 StudioCost | `src/studio.rs`, `src/effort.rs`, `hosted/providers.mjs`, `docs/COST.md`, `docs/USING-PROVIDERS.md` | Node lookup on Windows; Studio context + token caps; effort policy (medium default/exploration, high research/debug/perf/verification, max/ultra reserved) |

### W3 - Close out

| Card | Owns (may write) | Deliverable |
| --- | --- | --- |
| K12 Docs | README, AGENTS, TASKS, CHANGELOG, docs (WINDOWS-PORT, PROJECT-CONTEXT, WORKBENCH-ROADMAP, KANBAN, CROSS-PC, COMPUTER-USE, WORKFLOW, COST, NATIVE-TOOLS, WORKFLOW-PRESETS) | All K cards recorded with evidence; docs linked |
| K0 Integrate | `Cargo.toml` (`Win32_System_Power`), integrator fixes in `src/handoff.rs`, `src/worker_queue.rs`, `src/autonomy.rs`, `src/brain.rs`, `src/control.rs`, `src/app.rs`, `src/phone.rs`, `src/views_workbench.rs`, `src/cli_release.rs`, `src/msg_cli.rs`, `src/effort.rs` | Full Windows checks, WSL e2e, one audit |

### RF wave - refactor + e2e reliability (5 cards + integrator, DONE 2026-12-20)

| Card | Owns (may write) | Deliverable |
| --- | --- | --- |
| RF-1 CliSplit | `src/msg_cli.rs`, `src/msg_cli/**` | `msg_cli` split into `mod.rs` + 16 submodules; same `msg_cli::cli` + public paths and test paths; 24 tests |
| RF-2 DeckSplit | `src/views_deck.rs`, `src/views_deck/**` | `views_deck` split into `mod.rs` + 10 submodules; same public items (`QueueUi`, `TermUi`, `PanelUi`, `TERM_FONT`, `term_font`) |
| RF-3 SettingsSplit | `src/views_settings.rs`, `src/views_settings/**` | `views_settings` split into `mod.rs` + 10 card submodules; same `SettingsUi`/`msg_row`; 1 test |
| RF-4 AutonomySplit | `src/autonomy.rs`, `src/autonomy/**` | `autonomy` split into `mod.rs` + 9 submodules; glob re-exports keep every `crate::autonomy::` path; tests stay `autonomy::tests::*`; 18 tests |
| RF-5 E2eReliability | `scripts/e2e.sh` | `ui` PLAN/BUILD gate probe retries, `clicks` MORE/STATS + LOG OUT retries, `scale` fresh sway per screen + capture retry |
| RF-0 Integrate | docs, full checks, audit | Combined checks, full WSL `all`, one audit pass, docs |

## Wave rules

- One card = one owner. No path appears in two `Owns` rows in the same wave.
- Each card runs only its narrow check; the integrator runs full builds and
  full suites between waves.
- Temp homes only in tests: `BUFFDECK_HOME`, `HOME`, `USERPROFILE`,
  `BUFFDECK_DESKTOP_HOME`. Never touch real `~/.config/freebuff-desktop`,
  `~/.config/manicode`, `~/.config/buffdeck`, `~/.local`, `~/.codex`.
- No new crates or dependencies. Win32 through the existing `windows-sys`.
- No git commit, reset, checkout, or push from cards. Keep pre-existing
  uncommitted edits.
- Freebuff stays human-started and gated; never auto-send Flowkit or other
  prompts. Hard cap stays 1 Freebuff CLI + 1 Freebuff Desktop; 2 Desktop is
  never allowed.

## Backlog

| Idea | Why it waits |
| --- | --- |
| Visual GUI check on Windows (WORKBENCH, CODE terminal, CONFIG workflow pills, ProjMap window) | `scripts/e2e-windows.ps1` (2026-12-21) now opens the real window and checks it by handle/size, the lock, terminal, ProjMap and shutdown, but nobody has looked at the screens by eye yet |
| Open Interpreter / third-party computer-use provider slot | Native `computer.rs` bridge ships first; revisit if models need richer vision loops |
| Real `npm install -g freebuff` run from the Windows install button | Compile-checked and unit-tested plan only; not run in this wave |
| One `retry_until` helper for `scripts/e2e.sh` | The harness has ~10 small retry/poll loops with different state checks; the harness is green (31/31 in 403.9 s on 2026-12-21, TASKS.md SP2-0), so this waits for a quiet pass |
| Further deep-module refactors of BuffDeck's largest modules | `src/toolcall/` split in the PW wave; `src/msg_cli/`, `src/views_deck/`, `src/views_settings/`, and `src/autonomy/` split in the RF wave; `src/control/`, `src/app/`, `src/views_code/`, `src/views_workbench/`, and `src/desktop_pane/` split in the AR wave; `src/brain/`, `src/views_history/`, `src/views_overview/`, `src/views_fleet/`, and `src/history/` split in the BR wave; `src/build/`, `src/code/`, `src/project/`, `src/preview/`, `src/a2a/`, and `src/pty_session/` split in the SP wave (2026-12-21); `src/views_a2a/`, `src/views_chat/`, `src/snapshots/`, `src/config/`, `src/views_prompts/`, and `src/autopilot/` split in the SP2 wave (2026-12-21); next candidates (`src/control/messages.rs`, `src/control/http.rs`, `src/app/mod.rs`, `src/providers/mod.rs`, `src/views_messages.rs`, `src/computer.rs`, `src/views_terminal.rs`) wait for separate `flow-arch` tickets |
