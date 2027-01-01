# Project context and architecture (2026-12-20)

**1 January 2027 UTC · Home and distribution** — [F1 progress](tickets/finish-F1.md) covers local flock history, the ONE tour, visible shortcut routing and temporary phone sessions. [Linux captures](screens/finish-home/README.md). Release staging includes both platforms. No tag or public release.

**Finish integration · 1 January 2027 UTC** — Astra took ownership after a225f33. [Placement](tickets/finish-E1.md), [local evidence checks](tickets/finish-E2.md) and [message correlation](tickets/finish-E3.md) are data-layer work. Live dispatch, history collection and review screens remain open. Resume with D journal integration before F1.

**31 December · [Product finish and Lead Buffy handoff](BUFFDECK-FINISH.md)** — C1–C3 implemented (Midnight, Buffy shortcut, current activity). Lead Buffy starts D1. History, routing and review remain planned.

**31 December 2026 · Dashboard** The native app publishes dashboard.json in the Buffy loop directory. Screens share the in-memory snapshot. Older reports stay available for CLI readers. See [display rules](LOOK.md#shared-dashboard).


**2026-12-31 · Astra** — Home combines trusted PC reports with published agent counts. The seven ONE screens share the theme, rail and card treatment. Project, Team, Settings, queues and charts live in separate modules under src/views_one. See [LOOK](LOOK.md) for the decision labels, sample gallery and baseline.

[Fleet core](FLEET-CORE.md) adds an opt-in SQLite journal, signed direct peer updates, job decisions and pull-based agent mail. No Freebuff send path is connected.

This is the compact handoff record for future work, including the planned
Astra 6.3 UI pass. The master task board is [TASKS.md](../TASKS.md); the
workbench board is [WORKBENCH-ROADMAP.md](WORKBENCH-ROADMAP.md); the plain
provider guide is [USING-PROVIDERS.md](USING-PROVIDERS.md). Agent rules live in
[AGENTS.md](../AGENTS.md). **Core direction:** [CORE-SPEC.md](../CORE-SPEC.md)
(2026-12-21: many free agents, one unified workflow).

## Current state (commits e07a3a2, 5cb9204, audit fixes, WB9, WB10, WB11, WB12, the PD wave 2026-12-19, the RD wave 2026-12-19, the PF wave 2026-12-19, the PD2 wave 2026-12-19, the PD3 wave 2026-12-19, the AM9 wave 2026-12-19, the GT wave 2026-12-19, the PO wave 2026-12-19, the NX wave 2026-12-19, the PD4 wave 2026-12-19, the PD5 wave 2026-12-19, the perf wave 2026-12-19, the K wave 2026-12-20, VISION-1 2026-12-20, and the PW wave 2026-12-20)

The **K wave** board is [KANBAN.md](KANBAN.md); per-card evidence is in TASKS.md
(K1–K12, K0).

- **CORE wave 2 (2026-12-21, user answers, all three urgent needs in one wave):** user answers are recorded in [CORE-SPEC.md](../CORE-SPEC.md) §8: freecode Desktop + CLI + web (Linux PC is set up; this Windows PC now has freecode CLI `0.1.0-rc.1993` from npm and Desktop `0.1.0-rc.2027` installed with NSIS `/S` at `%LOCALAPPDATA%\Programs\freecode`, not signed in); read projects + changed files + chats + usage; automatic sends allowed through the real interactive CLI (PTY); unified account rule with Freebuff (max 2 accounts total: 1 logged in + 1 held, same account on every surface); Use this PC may click vendor desktop windows while PC ACCESS is on; parallel-delivery only. **CORE-3** `src/freecode.rs` read-only reader: roots `$FREECODE_HOME` / `~/.freecode/native/<client>`, shared `data/opencode/opencode.db` decoded read-only with existing `rusqlite` (schema-tolerant `project`/`session`/`message`/`part`; archived sessions skipped; changed files from `summary_diffs`/`summary_files`/tool parts; model from messages), plain-JSON email only, usage caveat (freecode daily allowance is API-only), `account_warning(desktop, cli, web)`; CLI `buffdeck-msg freecode status|projects|sessions [--json]` (app closed) + help. **CORE-4** `src/project_index.rs`: `WorkspaceIndex` (projects + timeline; `pc`, `remote` flags), `build_local_index` (settings `machine_name` → hostname; projects root + `.projmap.json`; git branch/dirty/changed/last commit with 800 ms timeout; Freebuff CLI chats via `history::scan_history`; Freebuff Desktop threads via `desktop::scan`; freecode sessions), `build_index_from` for tests, `merge_remote`, `to_json`/`from_json`; caps 200 projects / 120 timeline / 12 changed. **CORE-5** `src/views_workbench/all_engines.rs`: **ALL ENGINES** card in the WORKBENCH Freebuff center (`ALL ENGINES` + `HOME <PC>` pill, project rows with PC chip + CLI/DESKTOP/FREECODE tags + branch/dirty/changed files, timeline rows, `ae-refresh`, `ae-more`, cached every 8 s via `workspace_sync::merged_index`). **CORE-6** multi-PC: signed `POST /workspace-index` in `src/control/remote/workspace.rs` + `src/control/remote/fleet.rs` (agent trust, 30/min, 4 KB body cap) + `src/fleet.rs` allowlist; `src/workspace_sync.rs` 30 s non-blocking sync (2.5 s per-peer timeout), atomic 0600 `<home>/workspace_peers.json` (max 16 peers, own/bad rows skipped, `remote=true`), `cached_peers()`/`merged_index(now)`; tick hook after `ensure_task_board_sync`. **CORE-8** live test: real 1920x1080 screenshot (3,236,717 bytes) + free vision model call; model could not see it because `screenshot_attachment_with_limit` rejected files over 2 MB before `fit_screenshot` ran — fixed (`src/toolcall/mod.rs`, dims from shrunk PNG) and covered by `oversized_screenshot_is_shrunk_and_attached_when_enabled` (`BD_TEST_LARGE_PNG`; passed on the real screenshot). Checks: fmt 0, check 0, clippy 0, `cargo test --bin buffdeck` 734 passed / 0 failed / 7 ignored (741 total), node 11/11; `cargo build` blocked by running `buffdeck.exe` PID 7556. Not verified: ALL ENGINES card on screen, real two-PC sync, real freecode data, real mouse/keyboard input, live vision rerun after the fix. Evidence in TASKS.md CORE wave 2.
- **Dual-OS agent workflow (2026-12-21):** the a2a mailbox is back on for the Windows + Omarchy Linux build loop (hub `github.com/bindles/agent2agent`, local clone `~/agent2agent`, this PC `windows-buffy`, Omarchy agent `linux-buffy`). Shared note `buffdeck-dual-os-2026-12-21` holds the state on `ddcf8aa` and the split: Linux does the Omarchy e2e run, real freecode data test, CORE-7 uptime strip, CORE-9 freecode PTY sends and the Linux half of the live two-PC index sync; Windows does the app rebuild/restart, smoke/e2e, CORE-8 rerun, freecode CONFIG account state and integration to main. Tasks sent: `ebcd` to linux-buffy, `105e` to windows-buffy-03; stale Lan Mouse asks closed; AGENTS.md has the Agent mailbox section.
- **Core spec + CORE-1/CORE-2 (2026-12-21, user direction: many free agents,
one unified workflow):** new root [CORE-SPEC.md](../CORE-SPEC.md) is the core
direction (Freebuff + freecode.sh for 100% uptime, BuffDeck free vision+tool
models, urgent needs: project/change tracking, one reading place for Freebuff
Desktop + CLI + freecode.sh, multi-PC workflow) and is pointed at from
AGENTS.md, README, TASKS, KANBAN and WORKBENCH-ROADMAP. **CORE-1:** in-app
opt-in computer-use agent **Use this PC** (`fb-use-pc` in the Freebuff center
header): `src/use_pc.rs` (`PcAgent`: `allow_computer`/`allow_write`/
`allow_shell` default OFF, START requires PC ACCESS, 24 steps / hard limit 40,
10-minute cap, 8,000-char task, STOP flag, `poll`, `refresh_models`,
`cycle_model`), `src/views_workbench/pc_agent.rs` (panel: `pc-back`,
`pc-access`/`pc-write`/`pc-shell`, `pc-model`/`pc-model-auto`/
`pc-models-refresh`, `pctask` input (`INPUT_IDS` 76), `pc-start`, `pc-stop`,
log rows, answer, error note; `pc_open` in `WorkbenchUi`, exclusive with
`hosted_open`; narrow chip `wb-narrow-pc`), `toolcall::run_loop_with` (stop
checks before every model call and tool call + `on_log` callback),
`node_transport_candidates`/`model_attempts`/`try_models` (up to 4 verified
candidates per step), `list_free_vision_models`; `hosted/tool_agent.mjs` adds
`freeToolModels`, `freeVisionToolModels`, `listModels` (live catalog check
found 2 free vision+tool models on 2026-12-21). **CORE-2:** account policy:
`freebuff_account_warning` returns only `TWO_DESKTOP_WARNING` (>1 Desktop);
new pure `freebuff_identity_warning(cli_email, desktop_emails)` returns
`ACCOUNT_MISMATCH_WARNING` only when 1 Desktop email and a different CLI email
are signed in (trim + ASCII lowercase), so same-account Desktop + CLI shows
no warning in every preset; `freebuff_account_warning_for` keeps its
signature and ignores the preset; `FAIR_USE_WARNING` reworded;
`SIMULTANEOUS_WARNING` kept exported and unused; CONFIG shows the identity
warning or a neutral same-account note; workbench provider rows no longer put
`SIMULTANEOUS_WARNING` on Desktop. Evidence in TASKS.md CORE-0; `use_pc::` 8,
`toolcall::` 16, `providers::` 13, `account_limits::` 14, `workbench::` 13,
`node --test hosted/tool_agent.test.mjs` 11, `cargo test --bin buffdeck` 687
passed / 0 failed / 7 ignored; not verified: the panel on screen, a live
vision/model run, real screen input, freecode.sh integration (not started).
- **Windows port (K wave, 2026-12-20):** all 20 gaps in [WINDOWS-PORT.md](WINDOWS-PORT.md) are handled and §8 is the delivery record. Paths: `platform::strip_win_prefix` applied in `build.rs`, `code.rs` (preview/edit/git/worktrees), `control.rs` goal/build paths. Terminal: Windows shell pick `BUFFDECK_SHELL` > `%COMSPEC%` > `pwsh.exe` > `powershell.exe` > `cmd.exe`, no `-l`, `-NoLogo` for PowerShell (`pty_session.rs`); TERMINAL label shows shell basename. CLI: `config::cli_bin` Windows order (`BUFFDECK_CLI_BIN`, `~/.config/manicode/freebuff.exe`, PATH `freebuff.exe`, `%LOCALAPPDATA%\Programs\freebuff\freebuff.exe`, `%APPDATA%\npm\freebuff.cmd`, fallback exe) + `config::cli_invocation` for `.cmd/.bat` through `cmd.exe /C`; `desktop_home_in` also checks `%APPDATA%\freebuff-desktop`. ProjMap: `project.rs` discovers `BUFFDECK_PROJMAP_BIN`/`PROJMAP_BIN`, PATH, next to `buffdeck.exe`, repo layout, `Projects/projmap{,-win}/target/{release,debug}`, finds running PIDs with hidden `tasklist /FI "IMAGENAME eq projmap.exe" /FO CSV /NH`, focuses via `EnumWindows` (exact `ProjMap` title first, console/untitled/tool/tiny windows skipped, ~1 s wait for a starting window, restore + `SetForegroundWindow`) with hidden PowerShell `AppActivate(<pid>)` fallback (exit code checked; Ok note when focus fails), and spawns with `config::home_dir()` + `DETACHED_PROCESS`; Linux `/proc` + `hyprctl` path unchanged; `projmap-win/src/projects.rs` test fixture fixed with `serde_json::json!`; `projmap-win/README.md` added. Services: hidden `taskkill /PID` (`platform.rs`), native Windows toast (WinRT `ToastText02` + PowerShell AppId, `BD_NOTIFY_DRY=1` dry-run switch) with a hidden PowerShell WinForms balloon fallback after `BUFFDECK_NOTIFY_CMD` (`notify.rs`) and an opt-in Windows tray icon option (`Settings.notify_tray`, `src/tray/`, `Shell_NotifyIconW` balloon first when active), worker `pid_alive` via `instance::pid_running`, `pid_is_freebuff_cli` via `OpenProcess` + `QueryFullProcessImageNameW` + cached CIM `CommandLine` (`history.rs`). Night mode: Windows sleep inhibit runs hidden PowerShell (`-EncodedCommand`) looping `SetThreadExecutionState(0x80000001)` while BuffDeck lives (`night.rs`). Ops: Windows CLI installer runs hidden `npm install -g freebuff` (180 s) or shows the npm command (`app.rs`); doctor uses `cli_invocation`, checks `buffdeck-msg.cmd/.exe/.ps1`, names `<home>/bin` on Windows, and parses `cmd /C ver` to `Windows 11 (10.0.26100)` (`checks.rs`); helper wrapper is label-based CRLF `cmd_wrapper_script` in `<buffdeck_home>/bin` (`control.rs`). UI: Windows fonts `Segoe UI` / `Cascadia Mono` (`widgets.rs`). Smoke: `scripts/smoke-windows.ps1` runs 9 headless checks in temp homes (`exe-exists`, `version`, `help`, `doctor`, `fleet-json`, `goal-cli`, `flow-cli`, `desktop-pane`, `temp-home`). Verification on Windows 2026-12-20: `cargo test --bin buffdeck` 661 passed, 0 failed, 7 ignored; `projmap-win` 29 passed (incl. launch arg builders: `wt.exe -w new new-tab -d <path>` for Terminal here and `cmd.exe /K freebuff` for New Freebuff chat, `cmd start` fallback with the path as its own arg so Windows quotes spaces, `explorer.exe` with one quoted arg for folders and URLs); smoke 9/9; `cargo check --all-targets` exit 0 (2 pre-existing `snapshots.rs` warnings). Limits: Windows GUI was not viewed by eye; real ConPTY tab, ProjMap launch/focus, notifications, taskkill, live external CLI detection, and a real `npm install` were not observed; tray icon is backlog; `cli_release` install/rollback still expects a real `.exe` on shim-only machines. See [WINDOWS-PORT.md](WINDOWS-PORT.md) §8.
- **Native tool calling + computer-use (K7, 2026-12-20):** `src/toolcall/` (`mod.rs` loop/transport, `tools.rs` tools/sandbox, `tests.rs` tests) is an OpenAI-compatible `tools`/`tool_calls` loop with 9 project tools (`read_file`, `list_dir`, `search_files`, `git_status`, `git_diff`; gated `write_file`, `run_command`, `computer_screenshot`, `computer_action`), project path sandbox (absolute paths, `..`, symlink escapes rejected), `tools_json`/`parse_assistant`/`run_loop`, `node_transport`/`run_agent`. Defaults: read-only, `max_steps` 6, `max_output` 8000 chars, 2048 `max_tokens`, tool timeout 60 s, 120 s model-call wall timeout; `--allow-write`, `--allow-shell`, `--allow-computer` gate the rest. `src/computer/` is the opt-in bridge: `Caps`/`caps`, `Action::parse` (`click`, `doubleclick`, `move`, `scroll`, `type`, `key`), `screenshot` (PNG under `<home>/computer/`, dimensions from IHDR), `perform`; Windows hidden PowerShell (`CopyFromScreen`, `SendKeys`, user32, hex env vars, `-EncodedCommand`), Linux `grim`/`scrot`/`gnome-screenshot` + `ydotool`/`wtype`; `BUFFDECK_SCREENSHOT_CMD`/`BUFFDECK_INPUT_CMD` override for tests. `hosted/tool_agent.mjs` is a standalone Node 22 helper (mirrors the zero-price rule, auto-picks the first tool-capable free Kilo model, `max_tokens` clamp 256–4096 default 2048, 2 retries on 429/5xx, custom `--base-url` + inherited `BUFFDECK_TOOL_API_KEY`). CLI (`src/msg_cli/`): `buffdeck-msg tool list|run [--project DIR] [--model M] [--base-url URL] [--max-steps N] [--allow-write] [--allow-shell] [--allow-computer] [--json] <task...>` and `buffdeck-msg computer status|screenshot|click X Y|doubleclick X Y|move X Y|scroll X Y DY|type TEXT|key COMBO` (work with BuffDeck closed; `src/main.rs` adds `mod computer; mod toolcall;`). Tests: `toolcall::` 10, `computer::` 9, `msg_cli::` 22, `node --test hosted/tool_agent.test.mjs` 7. Limits (at K7): no live model call, embedded Node runner not run end-to-end, no real screenshot/input; VISION-1 below adds vision attachments, Windows downscaling, and a `node_transport` round-trip test against a local fake server. Guide: [NATIVE-TOOLS.md](NATIVE-TOOLS.md).
- **Vision screenshots in the tool loop (VISION-1, 2026-12-20):** `src/toolcall/` adds `MAX_SCREENSHOT_ATTACH_BYTES` (2,000,000), `MAX_ATTACHED_IMAGES` (2), `screenshot_attachment` (reads the saved PNG, checks the PNG header and limit, builds a `user` message with a `data:image/png;base64,...` `image_url` part), `fit_screenshot` + `computer::shrink_png` (Windows hidden PowerShell `WINDOWS_SHRINK_SCRIPT`, System.Drawing `DrawImage`/`HighQualityBicubic`, scales 0.75, 0.5, 0.33, 0.25, 0.15 for PNGs over the limit), `screenshot_extra_message` (image or a short `Screenshot image was not attached: ...` note), `trim_old_images` (replaces older image parts with `[earlier screenshot omitted]`), keeps the tool result JSON and appends images after all tool results of a step; `node_transport(model, base_url, vision)` sends `vision: allow_computer`. `hosted/tool_agent.mjs` adds `supportsVision` (architecture input modalities/modality, capability flags, `vision` in supported_parameters), `pickFreeToolModel(catalog, needVision)`, `hasImageContent`, and pure `limitImages` (newest 2; `null`/bad caps fall back to 2): an empty model with computer use prefers a free vision+tool model (text tool fallback only before a screenshot exists), an image in the messages requires a vision-capable free model, an explicit free model with no image input is refused once a screenshot is attached, and BYOK endpoints pass images through (so a text-only model on the free gateway fails the step instead of seeing pixels). `src/computer/` exports `base64`, shares `TEST_ENV_LOCK`; `src/msg_cli/` `TOOL_HELP`/`tool run` usage state that `--allow-computer` sends screenshots to the model provider. Evidence (Windows 2026-12-20): `cargo test --bin buffdeck toolcall::` 13 passed (includes a `node_transport` round trip through the embedded Node runner against a local fake server), `computer::` 11 passed (includes a synthetic 64x32 → 32x16 `shrink_png` resize with real hidden PowerShell), `msg_cli::tool_cli_tests::tool_help_lists_tool_and_computer_commands` passed, `node --test hosted/tool_agent.test.mjs` 9 passed, `node --check` pass, `cargo check` exit 0; full `cargo test --bin buffdeck` 667 passed, 1 failed (pre-existing timing-flaky `build::tests::report_history_lists_old_finished_builds_and_cache_sees_new_files`, passes alone), 7 ignored. Limits: no live vision model call or real screen capture; catalog metadata decides image support; no downscale step on Linux (oversized PNG not attached). Guide: [NATIVE-TOOLS.md](NATIVE-TOOLS.md).
- **PW wave (2026-12-20, parallel delivery, user direction "continue with tasklist /pd"):** five file-disjoint cards + integration. **Toast:** `src/notify.rs` `windows_notify_script` tries WinRT `Windows.UI.Notifications` (`ToastNotificationManager`, `ToastText02` XML with `BD-Esc` escaping, AppId `{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe`, `$notifier.Show($toast)`), falls back to the WinForms balloon on any error, and `BD_NOTIFY_DRY=1` builds XML + notifier without `Show` and prints `toast-ok`/`toast-fail:<reason>` (`notify_windows` clears an inherited flag; hex decode is wrapped so bad env hex cannot skip the fallback); tests `windows_notify_script_tries_toast_then_balloon_fallback` and `windows_toast_dry_run_reaches_winrt_without_showing` (real hidden PowerShell dry run, no `Show`) (`notify::` 6); headless dry run: PowerShell 5.1 `toast-ok`, pwsh 7 `toast-fail:Unable to find type [...]` (normal run then uses the balloon). **Hover:** `src/workbench.rs` `WbGroupInput` alias, `provider_hover_key(idx)` (`provider:<idx>`), `provider_hover_card(idx, &slot, state)` (kind `provider`, full label, `<alias> · slot <idx>`, `STATUS`/`ROLE`/`MODEL`/`CAPS` lines from `providers::capabilities`, `Reserved` returns None) + test (`workbench::` 13); `src/views_workbench/` `wb_provider_row_visible`, `wb_provider_row(idx) -> Option<WbProviderRow>` (one row model for the wide list, the narrow chips, visibility, and hover), `wb_hover_provider`, `.on_hover` on `wb-provider-<idx>` rows and on the narrow `wb-narrow-prov-<idx>` chips in `wb_narrow_modes`, sidebar hover-key validation keeps `provider:<idx>`, narrow provider cards use `wb_hover_card_bottom` (bottom-anchored so the card never covers the chip); `workbench` e2e `wb-hover-prov`/`wb-hover-prov-clear` (wide) and `wb-hover-narrow-prov`/`wb-hover-narrow-prov-clear` (narrow, `hover-prov-420x800.png` viewed). **Split:** `src/toolcall/{mod,tools,tests}.rs` (`pub type ToolTransport<'a>`, `tools.rs` `pub(super)` `ChildResult`/`drive_child`, `include_str!("../../hosted/tool_agent.mjs")`), public API unchanged, 13 tests. **Smoke:** `scripts/smoke-windows.ps1` adds `workflow-cli` (status/set desktop_models/status), `tool-cli` (9 tools), `tool-help` (privacy note + `tool run` usage error), `computer-cli` (windows/powershell/screenshot yes/input yes) -> 13 passed, 0 failed, 0 skipped on PS 5.1 and 7. **CI:** `.github/workflows/ci.yml` adds `actions/setup-node@v4` Node 22 and `node --test hosted/providers.test.mjs`, `node --test hosted/tool_agent.test.mjs`, `flowkit/test_flow.py` steps to the `ci` and `windows` jobs (YAML parsed with PyYAML; tests 6/9/31 pass locally). **Integrator:** `cargo fmt --check` clean, `cargo clippy --all-targets -- -D warnings` exit 0 on Windows (fixed the previous 48 warnings), Linux `cargo check --all-targets` zero warnings (`cfg_attr(not(windows), allow(dead_code))` on Windows-only helpers in `computer.rs`, `config.rs`, `platform.rs`, `project.rs`, `pty_session.rs`; `#[allow(unused_mut)]` in `flowkit::hidden_command`; `#[allow(dead_code)]` on `projmap_bin_in`), WSL `cargo clippy --all-targets -- -D warnings` exit 0 after adding the rustup clippy component (fixed one Linux-only `needless_return` in `computer.rs`), `snapshots.rs` permission helpers keep `path` with `#[cfg(not(unix))] let _ = path`, `src/desktop_pane/` test `Rect` alias, `src/views_terminal.rs` `StyleRun` alias; e2e `all` result in TASKS.md PW-0. Not verified: real shown toast; GitHub Actions run; wide-sidebar provider hover screenshot (logs only; narrow `hover-prov-420x800.png` viewed).
- **BR wave (2026-12-20, parallel delivery):** deep-module splits with the same
  public API, test names and comments: `src/brain/` (8 files: `mod.rs`,
  `prompt.rs`, `state.rs`, `mode.rs`, `dispatch.rs`, `commands.rs`, `tick.rs`,
  `tests.rs`; 17 tests), `src/views_history/` (7 files: `mod.rs`, `render.rs`,
  `chat_detail.rs`, `desktop_detail.rs`, `actions.rs`, `filters.rs`,
  `tests.rs`; 9 tests), `src/views_overview/` (4 files: `mod.rs`, `render.rs`,
  `build.rs`, `cards.rs`), `src/views_fleet/` (6 files: `mod.rs`, `render.rs`,
  `prompt.rs`, `strips.rs`, `messages.rs`, `tick.rs`), `src/history/` (8
  files: `mod.rs`, `types.rs`, `parse.rs`, `chat.rs`, `scan.rs`, `process.rs`,
  `answer.rs`, `tests.rs`; 11 tests). e2e polish: `clicks` NIGHT MODE/USE THIS SLOT/HOLD
  retries, `autopilot` night schedule poll, third `scale` attempt, `workbench`
  hover retries (`hover_until`).
- **SP4 wave (2026-12-21, parallel delivery, user direction "/pd continue tasklist"):** the two `render.rs` shells that SP3 left as orchestrators (`views_chat/render.rs` 145 lines, `views_a2a/render.rs` 133 lines) split one level deeper with the same public API, tests and comments, and the `views_chat` send plan moved into `send.rs`: `src/views_chat/` (12 files: new `status.rs` 112 lines with `pub(super) struct ChatFrame` and `pub(super) fn chat_frame` — live-field extraction, `transcript_len`/auto-scroll sync, status color/text and model text; `render.rs` 77 lines; `ChatSendPlan` and `chat_send_plan` moved verbatim from `mod.rs` to `send.rs` and re-exported with `#[allow(unused_imports)] pub use send::{ChatSendPlan, chat_send_plan};` so `views_chat::ChatSendPlan`/`chat_send_plan` keep their paths; `tests.rs` unchanged, 1 test), `src/views_a2a/` (13 files: new `select.rs` 28 lines with `pub(super) fn a2a_select_thread` — visible-thread filter and selection resolution; `render.rs` 120 lines; CRLF kept in `mod.rs`/`render.rs`; 0 tests). Evidence in TASKS.md SP4-0; fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; WSL `./scripts/e2e.sh all`: all 31 suites passed in 407.7 s.
- **SP3 wave (2026-12-21, parallel delivery, user direction "/pd continue tasklist"):** five file-disjoint second-pass splits inside the SP2 module directories with the same public API, ids, labels, tests and comments: `src/views_a2a/` (12 files: `mod.rs`, `types.rs`, `style.rs`, `rows.rs`, `render.rs`, `thread.rs`, `thread_rows.rs`, `header.rs`, `compose.rs`, `list.rs`, `detail.rs`, `actions.rs`), `src/views_chat/` (11 files: `mod.rs`, `mode.rs`, `send.rs`, `snapshots.rs`, `snapshot_panel.rs`, `render.rs`, `top_bar.rs`, `timeline.rs`, `composer.rs`, `empty.rs`, `tests.rs`; 1 test), `src/snapshots/` (13 files: `mod.rs`, `types.rs`, `limits.rs`, `manifest.rs`, `util.rs`, `git.rs`, `store.rs`, `capture.rs`, `finalize.rs`, `diff.rs`, `undo.rs`, `restore.rs`, `tests.rs`; 10 tests), `src/config/` (12 files: `mod.rs`, `tabs.rs`, `settings.rs`, `layout.rs`, `paths.rs`, `store.rs`, `sanitize.rs`, `identity.rs`, `cli.rs`, `profiles.rs`, `net.rs`, `tests.rs`; 15 tests), `src/views_prompts/` (12 files: `mod.rs`, `types.rs`, `actions.rs`, `recovery_actions.rs`, `render.rs`, `list.rs`, `list_rows.rs`, `detail.rs`, `tab_detail.rs`, `tab_rows.rs`, `batch_detail.rs`, `batch_rows.rs`). `render.rs` in `views_a2a` went 914 -> 133 lines and in `views_chat` 949 -> 145 lines (orchestrators only). Evidence in TASKS.md SP3-0; Windows e2e 15/0/0 on the fresh debug binary; WSL e2e all not re-run.
- **Visual Windows GUI check (WIN-VISUAL, 2026-12-21):** `scripts/e2e-windows.ps1 -ShotDir <dir>` saves PNG captures with a pure .NET `SavePng` in `BdWin32` (DeflateStream + CRC32, PowerShell 5.1 and 7): `windows-code.png` after the CODE terminal check, `windows-projmap.png` from the ProjMap capture, and from two extra short temp-home launches `windows-workbench.png` (1280x800) and `windows-config.png` (CONFIG with advanced cards open; 1500-wide seed clamped to 1500x1032, posted `WM_MOUSEMOVE`/`WM_MOUSEWHEEL` messages scroll that test window to the WORKFLOW pills without touching the real cursor). The four captures (`docs/screenshots/windows-{workbench,code,config,projmap}.png`) were viewed on 2026-12-21: WORKBENCH, CODE terminal and ProjMap looked correct with no clipping or overlap; the CONFIG capture showed the FAIR USE warning and the FREEBUFF AUTOMATION note cut off at the right edge. Fix: `src/views_accounts.rs` gives those two text rows and the enabled/roles footer `.flex_1().min_w_0()` so they wrap (checked at 1500 wide in `windows-config.png` and in a temp 1280x900 capture). Evidence in TASKS.md WIN-VISUAL.
- **Windows window drawing check (WIN-E2E-DRAW, 2026-12-21):**
  `scripts/e2e-windows.ps1` captures the real BuffDeck and ProjMap windows
  with `PrintWindow` (`PW_RENDERFULLCONTENT`, pure GDI DIB, PowerShell 5.1 and
  7) and adds `window-draw` and `projmap-draw`: the capture must match the
  window rect (>= 600x400 BuffDeck, >= 1000x600 ProjMap) and the client area
  must be non-blank (>= 64 colors, >= 16 quantized colors, >= 5% non-bg
  pixels); BMP captures go under the temp root with `-KeepTemp`; 15 passed, 0
  failed, 0 skipped on PowerShell 5.1 and 7 (TASKS.md WIN-E2E-DRAW).
- **SP8 wave (2026-12-21, parallel delivery, user direction "/pd continue with the next wave"):** eight file-disjoint deep-module splits with the same public API, tests and comments: `src/msg_cli/autonomy.rs` -> `src/msg_cli/autonomy/` (5 files: `mod.rs`, `limits.rs`, `goal.rs`, `run.rs`, `night.rs`), `src/scan.rs` -> `src/scan/` (5 files: `mod.rs`, `sig.rs`, `chat.rs`, `engine.rs`, `tests.rs`; 5 tests), `src/night.rs` -> `src/night/` (6 files: `mod.rs`, `schedule.rs`, `report.rs`, `inhibit.rs`, `view.rs`, `tests.rs`; 9 tests), `src/app/sessions.rs` -> `src/app/sessions/` (6 files: `mod.rs`, `spawn.rs`, `login.rs`, `close.rs`, `restore.rs`, `keys.rs`), `src/views_autonomy.rs` -> `src/views_autonomy/` (4 files: `mod.rs`, `board.rs`, `inputs.rs`, `render.rs`), `src/views_deck/panels_live.rs` -> `src/views_deck/panels_live/` (4 files: `mod.rs`, `now.rs`, `agents.rs`, `pulse.rs`), `src/desktop_pane/win.rs` -> `src/desktop_pane/win/` (5 files: `mod.rs`, `model.rs`, `winapi.rs`, `actions.rs`, `tests.rs`; 5 tests) and `src/views_overview/cards.rs` -> `src/views_overview/cards/` (4 files: `mod.rs`, `window.rs`, `account.rs`, `recent.rs`). Evidence in TASKS.md SP8-0; fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; Windows smoke 13 passed, 0 failed, 0 skipped; Windows e2e 15 passed, 0 failed, 0 skipped; WSL `./scripts/e2e.sh all`: all 31 suites passed in 415.0 s.
- **SP7 wave (2026-12-21, parallel delivery, user direction "/pd continue ur tasks"):** eight file-disjoint deep-module splits with the same public API, tests and comments: `src/autonomy/runtime.rs` -> `src/autonomy/runtime/` (7 files: `mod.rs`, `limits.rs`, `goal.rs`, `status.rs`, `control.rs`, `digest.rs`, `commands.rs`), `src/peers.rs` -> `src/peers/` (5 files: `mod.rs`, `crypto.rs`, `auth.rs`, `store.rs`, `tests.rs`; 13 tests), `src/app/tick.rs` -> `src/app/tick/` (7 files: `mod.rs`, `commands.rs`, `scan.rs`, `terms.rs`, `peers.rs`, `finish.rs`, `bounds.rs`; `tick` calls phase helpers in the old order), `src/account_limits.rs` -> `src/account_limits/` (5 files: `mod.rs`, `limits.rs`, `cli.rs`, `desktop.rs`, `tests.rs`; 14 tests), `src/views_deck/terminal.rs` -> `src/views_deck/terminal/` (6 files: `mod.rs`, `render.rs`, `login.rs`, `select.rs`, `keys.rs`, `view.rs`), `src/views_deck/panels_message.rs` -> `src/views_deck/panels_message/` (7 files: `mod.rs`, `chips.rs`, `compare.rs`, `compose.rs`, `notice.rs`, `conversation.rs`, `templates.rs`), `src/control/remote.rs` -> `src/control/remote/` (6 files: `mod.rs`, `fleet.rs`, `messages.rs`, `bus.rs`, `state.rs`, `actions.rs`) and `src/desktop.rs` -> `src/desktop/` (6 files: `mod.rs`, `types.rs`, `home.rs`, `db.rs`, `chats.rs`, `tests.rs`; 5 tests). Evidence in TASKS.md SP7-0; fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; Windows smoke 13 passed, 0 failed, 0 skipped; Windows e2e 15 passed, 0 failed, 0 skipped; WSL `./scripts/e2e.sh all`: all 31 suites passed in 397.3 s.
- **SP6 wave (2026-12-21, parallel delivery, user direction "/pd polish your work then continue your roadmap and tasklist"):** eight file-disjoint deep-module splits with the same public API, tests and comments: `src/control/mod.rs` (6 files: root + `types.rs`, `state.rs`, `delivery.rs`, `helper.rs`, `runtime.rs`), `src/control/tasks.rs` -> `src/control/tasks/` (6 files: `mod.rs`, `add.rs`, `flow.rs`, `workers.rs`, `sync.rs`, `verify.rs`), `src/app/render.rs` -> `src/app/render/` (5 files: `mod.rs`, `bell.rs`, `palette.rs`, `topbar.rs`, `rail.rs`), `src/views_code/render.rs` -> `src/views_code/render/` (3 files: `mod.rs`, `files.rs`, `changes.rs`), `src/app/queues.rs` -> `src/app/queues/` (4 files: `mod.rs`, `inject.rs`, `commands.rs`, `edit.rs`), `src/workbench.rs` -> `src/workbench/` (5 files: `mod.rs`, `groups.rs`, `hover.rs`, `projects.rs`, `tests.rs`; 10 tests), `src/views_fleet/render.rs` -> `src/views_fleet/render/` (4 files: `mod.rs`, `offline.rs`, `desktop.rs`, `machine.rs`) and `src/msg_cli/dispatch.rs` -> `src/msg_cli/dispatch/` (4 files: `mod.rs`, `messaging.rs`, `setup.rs`, `brain.rs`). A runner restart cancelled the `msg_cli.dispatch` card after it wrote its files; the integrator fixed the `&env` borrow mismatches in the match arms. Evidence in TASKS.md SP6-0; fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; Windows smoke 13 passed, 0 failed, 0 skipped; Windows e2e 15 passed, 0 failed, 0 skipped; WSL `./scripts/e2e.sh all`: all 31 suites passed in 406.0 s.
- **SP5 wave (2026-12-21, parallel delivery, user direction "/pd continue with your roadmap"):** the seven next backlog files split into deep modules with the same public API, tests and comments: `src/control/messages.rs` (6 files: root + `lifecycle.rs`, `send.rs`, `reply.rs`, `threads.rs`, `retry.rs`), `src/control/http.rs` (9 files: root + `request.rs`, `response.rs`, `client.rs`, `routes_local.rs`, `routes_chat.rs`, `routes_bus.rs`, `routes_state.rs`, `routes_build.rs`), `src/app/mod.rs` (8 files: root + `consts.rs`, `nav.rs`, `prefs.rs`, `msg_types.rs`, `live.rs`, `view.rs`, `boot.rs`), `src/providers/mod.rs` (8 files: root + `consts.rs`, `ids.rs`, `presets.rs`, `caps.rs`, `slots.rs`, `launch.rs`, `tests.rs`; 13 tests), `src/views_messages/` (5 files: `mod.rs`, `rows.rs`, `state.rs`, `render.rs`, `detail.rs`), `src/computer/` (8 files: `mod.rs`, `types.rs`, `encoding.rs`, `caps.rs`, `windows.rs`, `screenshot.rs`, `input.rs`, `tests.rs`; 11 tests), `src/views_terminal.rs` + `src/views_terminal/` (6 files: `model.rs`, `actions.rs`, `tick.rs`, `render.rs`, `tests.rs`; 3 tests). Evidence in TASKS.md SP5-0; fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 390.4 s. e2e harness polish in the same wave: the `desktop` bell check uses a crop of the panel region (`png_size`, `shot_region_once`, `take_region`, `click_region_open_round`, `click_region_close_round`; replaces `click_shot_back_round`), plus slow-start hardening in `threads`, `restart`, `link`, `clicks` and `click_screen_round`.
- **E2E click and capture fix (E2E-CLICK, 2026-12-21):** `scripts/e2e.sh` only. `vptr serve` keeps one persistent virtual pointer per sway and size (`ensure_vptr`/`vptr_send`/`stop_vptr` over FIFOs on fd 8/9, stopped in `start_sway`/`stop_all_procs`; one-shot `vptr X Y [move]` kept), so the app keeps one `wl_pointer` and button events are not dropped by the per-click pointer creation race under load. `take_shot` waits up to about 15 s (60 x 0.25 s) for a drawn PNG of at least `min_bytes` (default 10000; `studio` 12000). New helpers `png_delta`, `click_screen_round`, `click_shot_round` and `click_shot_back_round` give the raw click steps of `ui` (AUTO-IMPORT), `desktop` (bell open/close delta-checked, HISTORY, DECK, feed row), `clicks` (brain CLOSE, FLEET, first HOLD with no SKIP fallback, DECK, FIND HISTORY, MORE and NIGHT MODE polls), `code` (CHANGES/RUN/WORKTREES/MCP tabs, MCP ADD/CONFIRM/REMOVE/CONFIRM, TERMINAL tab), `build` (TASKS details) and `studio` (Ask hosted helper/Freebuff) state or screenshot-confirmed retries. Evidence in TASKS.md E2E-CLICK; `bash -n scripts/e2e.sh` exit 0; WSL `desktop` PASS 27.3 s and 24.2 s, `code` 27.1 s, `clicks` 34.1 s, `ui` 57.4 s, `narrow` 20.7 s; WSL `./scripts/e2e.sh all`: all 31 suites passed in 399.7 s.
- **E2E retry helper (E2E-RETRY, 2026-12-21):** `scripts/e2e.sh` adds one
  `retry_until <tries> <delay_secs> <cmd> [args...]` helper (exit 0 wins, exit 1
  retries after the delay, any other exit code stops at once, try number in
  `RETRY_TRY`) and uses it for the retry and poll loops of `ui`, `clicks`,
  `code` and `workbench` plus the shared helpers (`take_shot`, `hover_until`,
  `wait_ctl`, `wait_ui_screen`, `wait_log_grep`, `wait_brain_status`,
  `wait_queue`, `wait_in_list`, `wait_worker_status`, `wait_window`), with the
  same state checks. WSL: `clicks` PASS 35.7 s, `workbench` PASS 18.8 s, `code`
  PASS 28.4 s, `ui` PASS 54.6 s (TASKS.md E2E-RETRY).
- **SP2 wave (2026-12-21, parallel delivery, user direction "/pd continue tasklist"):** six file-disjoint deep-module splits with the same public API, test names and comments: `src/views_a2a/` (7 files: `mod.rs`, `types.rs`, `style.rs`, `rows.rs`, `render.rs`, `thread.rs`, `actions.rs`), `src/views_chat/` (7 files: `mod.rs`, `mode.rs`, `send.rs`, `snapshots.rs`, `snapshot_panel.rs`, `render.rs`, `tests.rs`; 1 test), `src/snapshots/` (9 files: `mod.rs`, `types.rs`, `util.rs`, `git.rs`, `store.rs`, `capture.rs`, `finalize.rs`, `undo.rs`, `tests.rs`; 10 tests), `src/config/` (10 files: `mod.rs`, `tabs.rs`, `settings.rs`, `paths.rs`, `store.rs`, `identity.rs`, `cli.rs`, `profiles.rs`, `net.rs`, `tests.rs`; 15 tests), `src/views_prompts/` (8 files: `mod.rs`, `types.rs`, `actions.rs`, `render.rs`, `list.rs`, `detail.rs`, `tab_detail.rs`, `batch_detail.rs`), `src/autopilot/` (8 files: `mod.rs`, `types.rs`, `store.rs`, `dispatch.rs`, `lifecycle.rs`, `verify.rs`, `prompt.rs`, `tests.rs`; 10 tests). A runner restart cancelled the `snapshots` and `views_prompts` cards after they had written their files; the integrator finished them (helper `let p = pal();`, `Stateful<Div>` right-pane helpers, two `needless_option_as_deref` fixes in `src/views_prompts/list.rs`). Evidence in TASKS.md SP2-0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 403.9 s.
- **SP wave (2026-12-21, parallel delivery, user direction "/pd continue tasklist"):** six file-disjoint deep-module splits with the same public API, test names and comments: `src/build/` (7 files: `mod.rs`, `types.rs`, `store.rs`, `tick.rs`, `report.rs`, `verify.rs`, `tests.rs`; 12 tests), `src/code/` (10 files: `mod.rs`, `types.rs`, `util.rs`, `tree.rs`, `search.rs`, `files.rs`, `git.rs`, `run.rs`, `worktree.rs`, `tests.rs`; 17 tests), `src/project/` (6 files: `mod.rs`, `create.rs`, `preflight.rs`, `projmap.rs`, `lan.rs`, `tests.rs`; 19 tests), `src/preview/` (9 files: `mod.rs`, `types.rs`, `url.rs`, `http.rs`, `local.rs`, `html.rs`, `load.rs`, `candidates.rs`, `tests.rs`; 10 tests), `src/a2a/` (10 files: `mod.rs`, `types.rs`, `parse.rs`, `hub.rs`, `read.rs`, `load.rs`, `cli.rs`, `work.rs`, `build_bridge.rs`, `tests.rs`; 8 tests), `src/pty_session/` (9 files: `mod.rs`, `screen.rs`, `shell.rs`, `keys.rs`, `incognito.rs`, `session.rs`, `portable_tests.rs`, `win_probe.rs`, `tests.rs`; 15 tests). Evidence in TASKS.md SP-0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 402.0 s.
- **AR wave (2026-12-20, parallel delivery + integrator finish after a runner restart):** deep-module splits with the same public API and test names: `src/control/` (13 files: `mod.rs`, `http.rs`, `messages.rs`, `builds.rs`, `bus.rs`, `tasks.rs`, `remote.rs`, `claims.rs`, `targets.rs`, `pairing.rs`, `actions.rs`, `util.rs`, `tests.rs`; 54 tests), `src/app/` (18 files: `mod.rs`, `render.rs`, `queues.rs`, `tick.rs`, `sessions.rs`, `accounts.rs`, `sending.rs`, `inputs.rs`, `pairing.rs`, `keys.rs`, `actions_run.rs`, `events.rs`, `tabs.rs`, `dialogs.rs`, `install.rs`, `parse.rs`, `tests.rs`, `installer_tests.rs`; 9 tests), `src/views_code/` (8 files: `mod.rs`, `render.rs`, `files.rs`, `mcp.rs`, `preview.rs`, `worktrees.rs`, `run.rs`, `editor.rs`), `src/views_workbench/` (8 files: `mod.rs`, `sidebar.rs`, `panel.rs`, `pty.rs`, `state.rs`, `flow.rs`, `terminal.rs`, `narrow.rs`; 3 tests), `src/desktop_pane/` (6 files: `mod.rs`, `ops.rs`, `layout.rs`, `hypr.rs`, `win.rs`, `tests.rs`; 32 tests). Two flaky tests fixed: `reports_in_dir` (`src/build.rs`) keys its cache on the sorted report file list with length + mtime (NTFS lazy directory mtime kept the old stamp); `TextCache::get_keyed` (`src/util.rs`) retries transient non-`NotFound` read errors briefly (Windows refuses a read during a rename swap).
- **RF wave (2026-12-20, parallel delivery, user direction "/pd continue with roadmap"):** deep-module splits of four large modules with the same public API and test counts. `src/msg_cli.rs` -> `src/msg_cli/` (17 files: `mod.rs`, `dispatch.rs`, `common.rs`, `help.rs`, `autonomy.rs`, `bus.rs`, `queue.rs`, `task.rs`, `worker.rs`, `code.rs`, `build.rs`, `tool.rs`, `mesh.rs`, `mail.rs`, `workflow.rs`, `flow.rs`, `team.rs`; `mod.rs` re-exports `cli`; `msg_cli::` 24 tests). `src/views_deck.rs` -> `src/views_deck/` (11 files: `mod.rs`, `banners.rs`, `topbar.rs`, `dialogs.rs`, `terminal.rs`, `launcher.rs`, `sidebar.rs`, `panels_queue.rs`, `panels_message.rs`, `panels_live.rs`, `actions.rs`; `QueueUi`, `TermUi`, `PanelUi`, `TERM_FONT`, `term_font` re-exported). `src/views_settings.rs` -> `src/views_settings/` (11 files: `mod.rs`, `engine.rs`, `cards.rs`, `fleet.rs`, `appearance.rs`, `about.rs`, `catalog.rs`, `templates.rs`, `budgets.rs`, `rules.rs`, `backup.rs`; `SettingsUi`, `msg_row` kept; `views_settings::` 1 test). `src/autonomy.rs` -> `src/autonomy/` (10 files: `mod.rs`, `schedule.rs`, `limits.rs`, `runtime.rs`, `board.rs`, `remote.rs`, `view.rs`, `digest.rs`, `recovery.rs`, `tests.rs`; glob re-exports keep every `crate::autonomy::` path; `autonomy::tests::` 18 tests). `scripts/e2e.sh`: `ui` PLAN/BUILD gate is confirmed by refused/allowed `build create` probes with bounded click retries (pixels only as a non-blank/diff check, wrapped-prompt wait 20 s), `clicks` MORE->STATS and LOG OUT clicks retry with state checks, and `scale` gives every screen a fresh sway plus a retry for a dead/blank capture.
- **Workflow presets + capabilities (K8, 2026-12-20):** `src/providers/mod.rs` adds `WorkflowPreset` (`freebuff_center` default, `desktop_models`, `desktop_cli_same_account`), `WORKFLOW_PRESETS`, `as_str`/`parse`/`label`/`description`, `ProviderCaps`/`capabilities` (Kilo + Local BYOK: native tool loop + computer-use; provider CLIs interactive; Freebuff Desktop interactive/freebuff), `role_order`, `target_for_role_for` (old `target_for_role` delegates to `freebuff_center`), `freebuff_account_warning_for` (same-account preset: 1 CLI + 1 Desktop no warning; >1 CLI still warns; 2 Desktop always warns; changed 2026-12-21: same account shows no warning in every preset and different CLI/Desktop emails show `ACCOUNT_MISMATCH_WARNING` via `freebuff_identity_warning`), `preset_summary`, `capabilities_line`, `isolated_env_vars` (Windows adds `APPDATA`/`LOCALAPPDATA`/`USERPROFILE` under `<base>/<alias>/win/{roaming,local,home}`). `src/config.rs` adds `Settings.workflow_preset`; `src/views_accounts.rs` adds the CONFIG → PROVIDERS → WORKFLOW pills, summary/capability lines, preset-aware roles/warning, `set_workflow_preset`. Integrator wiring: `worker_queue::resolve_target_for` and `pick_auto_worker_for` honor the preset and are used by `autonomy.rs`, `brain.rs`, `control.rs`, `app.rs`, `phone.rs`, `views_workbench.rs`; `buffdeck-msg workflow status [--json]` and `set <preset>` in `src/msg_cli/`. Tests: `providers::` 13, `config::` 14 (1 ignored), `workflow_preset` 2, `workflow_cli_tests` 2. Not verified: UI not viewed. Guide: [WORKFLOW-PRESETS.md](WORKFLOW-PRESETS.md).
- **Flowkit video completion (K6, 2026-12-20):** 10th step `arch` (`flow-arch`, ACTIONS 50) with `flowkit/skills/improve-architecture/SKILL.md` (deep modules, shallow-module signals, tests at the seam, one refactor per PR, daily scheduled PR loop with approval gate) and templates `ARCH-REVIEW.md` + `PR.md` (visual summary, execution evidence table, merge danger, rollback, human review note); `code-review` skill + `REVIEW.md` require automated checks first and a PR-ready body; implement/implement-spec/to-tickets add context hygiene (smart zone ~150k, subagent exploration, new session when full) and the effort policy; `flowkit/flow.py` adds `prompt arch [--idea] [--json]` and installs 9 skills; `src/flowkit.rs` `FLOW_STEPS` 10, `KIT_FILES` 23; `src/views_workbench/` adds the ARCH button and `flow_action_args("arch")`; `docs/WORKFLOW.md` maps every video step to kit files and BuffDeck tie-in. Tests: `flowkit/test_flow.py` 31 OK, `flowkit::` 7, `flow_action` 4, `actions::` 9; WSL `./scripts/e2e.sh flow` PASS 8.4 s (6 checks). Limit: ARCH button/card text not viewed (compile + unit tests only).
- **Cost pass (K11 + integrator, 2026-12-20):** `src/effort.rs` policy now names the deep tasks: high only for research, debugging, performance, verification (medium default + code exploration, max/ultra reserved); all helper names and old key phrases kept. `src/studio.rs`: cross-platform `pick_node` (Windows Program Files node.exe, then x86, else `node`; non-Windows keeps the `/mnt/c` check), `trim_history` (8 turns, 4000 chars/turn, 24,000 total, newest kept), `request_capped` 2048 chat / 3072 review. `hosted/providers.mjs`: exported `trimMessages`, `tokenCap`, `MAX_TOKENS_DEFAULT` 2048, `MAX_TOKENS_CEILING` 4096; `ask(..., opts)` trims and caps (4-arg callers unchanged); `hosted/providers.test.mjs` 6 pass. Handoff queue fix (integrator): Windows delete-pending lock/rename race in `src/handoff.rs` (`create_new` access denied 5/32 retry, rename retry with unique temp name). `docs/COST.md` new; `docs/USING-PROVIDERS.md` effort section updated. Tests: `studio::` 8 (2 ignored), `effort::` 5, `providers.test.mjs` 6. Limit: no live Studio inference.
- **Cost-efficiency effort policy (2026-12-20, COST-1):** `src/effort.rs` holds one reasoning policy: medium by default and for code exploration, high only for deep tasks, max/ultra reserved. Single-source text helpers: `POLICY`, `DEFAULT_HINT`, `DEEP_HINT`, `RESERVED_HINT`, `model_hint`, `model_hint_short`, `reasoning_hints_line`, `provider_hint`, `live_hint`. Wired into provider launch specs through `providers::model_hint_line` (Freebuff CLI, OpenCode, Kilo, Antigravity, Junie Lite; Local/BYOK has no model hint), into CONFIG → PROVIDERS & FAIR USE (`providers::shows_model_hint` gates the short per-slot model hint; policy `/reasoning` line above the rows; placeholder hint), into the WORKBENCH provider terminal header (`WorkbenchUi.hints` set from `provider_hint` on spawn), and into the DECK NOW live MODEL readout (`live_hint`, flags active max/ultra). Docs: README, docs/USING-PROVIDERS.md, docs/WORKBENCH-ROADMAP.md, AGENTS.md. No new dependencies; no `settings.json` schema change. Limits: the policy is text guidance and hints; BuffDeck never changes a CLI's effort by itself, and the CLI status bar is still the source of truth for the active level.
- **Flowkit workflow (2026-12-20):** the AI coding loop from the Matt Pocock video (grill with docs → glossary + ADRs → spec → tickets → implement each ticket in a fresh session in its own git worktree → two-axis review → retro) is a separate, standalone kit in `flowkit/` (`flow.py` Python 3 stdlib CLI, `flow`/`flow.cmd`, 8 skills under `flowkit/skills/`, 8 templates under `flowkit/templates/`, `test_flow.py` with 30 tests, `README.md`). It writes and reads project files: `GLOSSARY.md`, `docs/adr/NNNN-slug.md`, `docs/specs/<slug>.md`, `docs/tickets/<feature>/NN-slug.md`, `docs/reviews/`, `docs/retros/`, `docs/CODING_STANDARDS.md`, an `AGENTS.md` Flowkit block, and installed skills at `.agents/skills/flow-*/SKILL.md`. Commands: `init [--install]`, `install`, `status`, `glossary add|list`, `adr new|list`, `spec new|list`, `tickets`, `ticket add|set`, `prompt grill|glossary|adr|spec|tickets|review|retro`, `implement [REF]` (creates or reuses the ticket worktree on branch `flow/<feature>-<NN>` under `$FLOWKIT_HOME/worktrees`, marks the ticket `in-progress`, prints the fresh-session prompt), `worktree rm REF`; every command takes `--project DIR` and `--json` (`{"ok": false, "error": ...}` exits 1). `src/flowkit.rs` embeds 20 kit files (`KIT_FILES`), resolves the kit (`FLOWKIT_DIR`, source `flowkit/`, installed `flowkit/` or `../share/buffdeck/flowkit`, else unpacks the embedded copy to `<buffdeck-home>/flowkit`), finds Python 3 (`FLOWKIT_PYTHON`, `python3`, `python`, `py -3`), and runs it (`run_flow`, `run_flow_cli_status`). BuffDeck UI: a `WORKFLOW · FLOWKIT` card in the WORKBENCH Freebuff center (`wbflow` input; `INPUT_IDS` is 75) with INIT/GRILL/GLOSSARY/ADR/SPEC/TICKETS/IMPLEMENT/REVIEW/RETRO buttons and nine `flow-*` command-palette actions (group Workflow, no default keys); every non-init action runs `init --install` first, then loads the kit prompt into a fresh Freebuff chat composer in the project (or the ticket worktree for IMPLEMENT) and opens VISUAL → CHAT; the human presses Enter and BuffDeck never auto-sends; if Freebuff is off, gated, or has no free normal tab the prompt is copied to the clipboard. A readable copy of each loaded prompt is saved at `<home>/flow-prompts/<project>-<step>.md` (the composer shows one clipped line; the log line has `prompt_file=`). `buffdeck-msg flow <command> [args...]` runs the kit locally with BuffDeck closed (`--json` errors stay on stdout). Env: `FLOWKIT_HOME`, `FLOWKIT_WORKTREES`, `FLOWKIT_DIR`, `FLOWKIT_PYTHON`. Dev hook: `BUFFDECK_DEV_WB_FLOW` / `BUFFDECK_DEV_WB_FLOW_ARG`; log area `workflow`. Docs: `docs/WORKFLOW.md`, README, AGENTS.md, WORKBENCH-ROADMAP.md. Tests: `flowkit/test_flow.py` 26, `flowkit::tests` 7, `actions::tests` 9 (incl. workflow actions), `views_workbench::flow_action_tests` 3, `msg_cli::flow_cli_tests` 4, and the new `flow` e2e suite (31st). Limits: Flowkit writes docs and prompt text only (no model calls, no GitHub API, no auto merge or hook install); worktrees are local git worktrees; `flow.cmd` was not run under `cmd.exe`; the `flow` e2e suite passes on its own in WSL and its screenshots (`flow-strip.png`, `flow-grill.png`, `flow-implement.png`) were reviewed in a headless Linux window (not native Windows); a full 31-suite `all` run is not recorded.
- **Windows port prep (2026-12-20):** [WINDOWS-PORT.md](WINDOWS-PORT.md) is the study and gap list for the Windows port (app map, what already works on Windows, 20 gaps with file:line, W1–W5 card order). Measured baseline on B1NDL: Windows `cargo check --all-targets` exit 0 (2 warnings), `cargo test --bin buffdeck` = 575 passed, 8 failed, 7 ignored. The 8 failures are: `\\?\` canonical paths stored/passed to git (`build.rs:320`, `code.rs:1433/1435`, goal paths), `read_preview` directory check (`code.rs:463`), `night` test hardcoded `/` path, `preview` test 1.5 s deadline, and `scan` engine test that reads the real desktop home (85 chats) because tests do not set `BUFFDECK_DESKTOP_HOME`. `projmap-win/` now builds and opens on Windows; `project.rs::open_projmap` is not wired to it yet.
- **Perf wave (2026-12-19, user direction "Make the app much faster and perf
  optimized"):** redraw and tick reductions with no new features.
  `views_history.rs` adds `HistoryHit` and `filter_chat_hits` (one key build
  and pin lookup per chat, single answer scan, selected chat cloned only);
  `filter_chats` and `current_first` are test-only (`#[cfg(test)]`). `history.rs` adds
  `answer_match_lower` with a whole-answer `util::contains_ci` precheck
  (ASCII fast path, Unicode lowercased fallback); `util::one_line` is a
  single pass; `history_meta.rs` caches `Arc<HistoryMeta>` in `TextCache`
  (`load_shared`, used by HISTORY and the DECK launcher). Ignored benchmark
  `bench_history_render_search` (test profile, 1200 chats) measured
  answer-only search 4.90 -> 2.45–3.02 ms/render and empty query + pins
  3.37 -> 0.15–0.18 ms/render. `control.rs` adds `threads_arc` (cached by
  message revision) and `sender_ctx_matches` in-place comparison so unchanged
  sender context allocates nothing; `views_messages.rs` uses `threads_arc`
  and index lists. History caches the external owner pid for 1 s per chat
  (`AppView.external_pid_cache`). `views_workbench.rs` shares
  `Arc<Vec<WbGroup>>` and borrows group refs in the sidebar/narrow chips;
  `Studio::select` is skipped when the folder is unchanged. `app.rs` adds
  `routes_rev`, `msg_target_synced`, and a 1 s teams-sync throttle;
  MESSAGES and the DECK composer read `self.settings.teams`; `views_settings.rs`
  uses `catalog_at` and skips rules tick work with no rules; `pty_session.rs`
  stores `CellRun.cols` and `CellRun.blank` for DECK and CODE TERMINAL
  widths/blank checks; `desktop::today_threads`
  serves the DECK desktop card without a fleet snapshot. Tests: 595 passed +
  6 ignored (main, 601 total) and 10 helper; `./scripts/e2e.sh all` = all 30
  suites passed in 388.1s. **Limits:** benchmark is test-profile filter only
  on one PC, no release/frame-rate/memory numbers; teams pickers follow the
  1 s tick copy; external-owner pid can be up to 1 s stale after takeover.
- **PD5 wave (2026-12-19, parallel delivery):** closes the three PD4 limits.
  - **PD5-W1 remote worker admin:** `fleet.rs` allows signed `POST
    /worker-list` and `POST /worker-cancel`; `control.rs` requires
    agent/control trust (`messages` is 403), uses a separate
    `REMOTE_WORKER_ADMIN_PER_MIN = 30` per-peer limiter, returns at most the
    newest 20 jobs with 200-char text previews (`truncated` flag), and audits
    peer/job id without prompt text. `POST /ctl/worker-list` and `POST
    /ctl/worker-cancel` accept optional `peer` and proxy signed requests,
    preserving 403/429 JSON. `buffdeck-msg worker status [--pc NAME]` and
    `worker cancel [--pc NAME] <id>` parse options only before the positional;
    local status/cancel/clear behavior without the app is unchanged. Remote
    cancel applies only to pending jobs (`no pending worker job` otherwise).
    New tests: `remote_worker_list_and_cancel_require_trust_and_rate_limit`,
    `worker_admin_proxy_signs_peer_requests_and_maps_trust`,
    `worker_pc_options_parse_only_before_positional`.
  - **PD5-W1 mesh offline outbox:** `agent_mesh.rs` adds `OutboxEntry`,
    `MAX_OUTBOX = 100`, 0600 atomic `mesh-outbox.json`, duplicate event ids
    replace earlier entries, corrupt-file quarantine on read and write, a
    cross-process `mesh-outbox.lock` (shared `worker_queue::with_lock_named`),
    and `outbox_enqueue/pending/remove/clear`. When the sender app is
    unreachable, the CLI fallback stores the note and prints `sent seq N to X
    (local only; queued for LAN sync when BuffDeck starts)`.
    `Control::push_bus_event` is shared by bus posts, mesh sends, `mirror_bus`,
    and `flush_mesh_outbox`; `handle_bus_pull` flushes first so both the 4 s
    `ensure_task_board_sync` thread and `mesh sync` flush; an entry is removed
    only when every paired peer accepts (a paired peer with no current route
    keeps it), and stays when there are no paired peers, missing routes, or a
    push failure. New tests:
    `mesh_outbox_persists_caps_dedupes_and_quarantines_corrupt` (includes two
    concurrent enqueue threads and read-path quarantine) and
    `mesh_outbox_flush_keeps_on_no_peer_or_failure_and_pushes_signed_bus`
    (no peers, dead route, reachable + route-less paired peer, then retry).
    **Limits:** the outbox needs every paired peer reachable to clear; `mesh
    sync` itself still only pulls, and a failed or route-less peer keeps the
    entry for retry.
  - **PD5-W2 narrow hover:** `views_workbench.rs` extracts shared
    `wb_hover_card_el(card, top, left, right)`; narrow `wb-nproj-*` chips use
    `on_hover`, `main_col` is `relative()`, and the narrow overlay renders at
    `(96., 8., 8.)` only when hovered (wide stays `(146., 9., 9.)`). Selecting
    a chip clears hover. `workbench` e2e builds the virtual pointer for narrow,
    sets `VPTR_W=420`/`VPTR_H=800` for real output extents, hovers the alpha-app
    chip at (177,259), checks `[workbench] hover: project` and `hover: clear`,
    and views `hover-420x800.png` (HOVER card readable, chip still visible;
    copied to `docs/screenshots/workbench-hover-420x800.png`). **Limits:**
    narrow project chip only; narrow session rows and per-slot tooltips are
    untested; the overlay covers content below the chip while hovered.
  - **PD5 e2e:** `link` adds remote `worker status --pc LINK-B`, remote cancel
    of a second pending job before B's 1.8 s pacing sends it (B local status
    shows cancelled, provider log has no cancelled input), unsigned
    `/worker-list` + `/worker-cancel` 403 (missing signature count 4), and
    offline outbox (stop A, CLI queue, restart A, poll B's inbox until the
    automatic 4 s tick flushes the note, outbox entry cleared). `workbench`
    adds narrow hover with `VPTR_W`/`VPTR_H` scoped local to `suite_workbench`.
- **PD4 wave (2026-12-19, parallel delivery):** four file-disjoint cards
  landed together.
  - **PD4-W1 LAN mesh + remote worker dispatch:** `agent_mesh::messages_for`
    excludes only this PC's own posts, so a remote note from another PC with
    the same alias is visible while own notes and broadcasts stay hidden.
    `Control::handle_mesh_send` (`POST /ctl/mesh-send`) stores the note via
    existing mesh validation/redaction and best-effort pushes the bus event
    to paired peers with signed `/bus`; `buffdeck-msg mesh send` tries the app
    endpoint first and falls back to local-only when the app is closed;
    `buffdeck-msg mesh sync [<peer>]` pulls through `/ctl/bus-pull`; the app
    tick calls the existing throttled 4 s background peer sync
    (`ensure_task_board_sync`), so incoming mesh notes arrive without opening
    AUTONOMY. Fleet `POST /worker-send` is signed and requires agent/control
    trust (`messages` returns 403), allows 20 requests per peer per minute,
    and calls `worker_queue::enqueue` so Freebuff/Desktop/Reserved refusals,
    secret redaction, 8 KB one-line cleanup, and queue caps are unchanged;
    audit rows log peer/target/job id without prompt text. Local
    `POST /ctl/worker-send` enqueues locally or dispatches to a paired peer;
    `buffdeck-msg worker send [--pc NAME] <target> <text>` needs the local app
    for `--pc` and never falls back to a local job; `--pc`/`-p` parse only
    before the target so prompt text that contains them stays text. Unsigned
    `/worker-send` is 403. New tests: `agent_mesh` 7 (remote same-alias/own
    exclusion),
    `control::tests::mesh_send_handler_stores_note_and_refuses_bad_targets`,
    `control::tests::remote_worker_send_requires_agent_trust_cleans_and_rate_limits`,
    `worker_queue` 8, `msg_cli::queue_arg_tests::worker_send_options_parse_only_before_target`. `link` e2e checks A->B mesh note, remote same-alias
    visibility, own note hidden, `mesh sync`, `worker send --pc LINK-B kilo`
    delivered by LINK-B's fake Kilo provider and recorded in B's queue, and
    unsigned `/worker-send` 403. **PD5 follow-up:** remote admin and the mesh
    offline outbox close these limits (see the PD5 wave above); the queue is
    still not replicated, and remote dispatch needs both apps and agent trust.
  - **PD4-W2 CODE preview external browser + HTTPS:** `src/preview.rs` adds a
    shared loopback parser, `validate_browser_url` (loopback HTTP/HTTPS only),
    `browser_open_command` (Linux `xdg-open`, macOS `open`, Windows
    `rundll32.exe url.dll,FileProtocolHandler`, no shell), and
    `open_in_browser` spawning with null stdio, reaping the child on a
    background thread, and using the `BUFFDECK_PREVIEW_BROWSER` test override;
    `ok=true` means the process spawned (its later exit status is not checked).
    Embedded readable preview stays HTTP-only text and points HTTPS users to
    OPEN IN BROWSER. CODE adds `code-preview-open`,
    `CodeUi.preview_browser_note` (`Sent to your browser: ...`), updated
    placeholder and hint text, and logs `[code] preview open in browser
    ok=<bool> url=<...> err=<...>`. 10 preview tests (4 browser handoff) cover
    validation/command building. `code` e2e clicks OPEN IN BROWSER for an HTTP
    page and an HTTPS loopback URL with a temp fake browser, checks the log and
    browser argument, and takes `preview-https.png` (viewed at 1280x720:
    refusal guidance, sent note, both buttons fit). **Limits:** not an embedded
    webview (external browser only, so JS/CSS/images run there; spawn success
    is not proof the browser opened); tested with a fake browser in WSL/Linux;
    real Windows/macOS browser launch not exercised.
  - **PD4-W3 WB8b provider spike harness:** `scripts/provider-spikes.sh` checks
    documented binary candidates in fresh temp homes, runs only `timeout 10s
    env -i PATH=... LANG=... TERM=dumb HOME=<temp> XDG_*=<temp> TMPDIR=<temp>
    <binary> --version`, strips ANSI/control bytes, records absent CLIs and
    NOT RUN live status, supports `--out`/`--date`/`--force`, refuses overwrite
    and invalid dates; `docs/spikes/2026-12-19-provider-spikes.md` has the
    results (WSL: OpenCode 1.19.6, Kilo 7.10.0; Antigravity/Junie/Hermes
    missing; Freebuff launcher failed because `node` is missing), manual steps,
    and the ignored `studio::tests::live_review` command. **Limits:** the
    harness makes no network calls and reads no real home, but `--version` is
    not sandboxed; live login/quota/terms/pricing checks remain blocked.
  - **PD4-W4 WORKBENCH hover cards:** `src/workbench.rs` adds `HoverCard`,
    `project_hover_key`/`session_hover_key`, `project_hover_card`,
    `session_hover_card`, and a unit test; `views_workbench.rs` adds
    `WorkbenchUi.hover_card`/`hover_key`, GPUI `on_hover(cx.listener(...))` on
    project/working/settled rows (`on_hover` is available through
    `gpui_kit::*`; earlier "no hover event" notes were wrong), and the
    `wb-hover-card` absolute overlay near the top of the sidebar showing kind,
    title, full path/project, `W n · S n`, status, and details; stale hover
    clears on select/filter. Logs `[workbench] hover: <kind> · <title>` and
    `[workbench] hover: clear`. `workbench` e2e now has a pointer-move-only
    virtual-pointer mode, hovers a project row (1280x720 `hover.png` viewed:
    HOVER card for alpha-app with full path, `W 0 · S 0`, `no git · now ·
    WB-PC`), checks a WORKING row hover log, and checks clear after moving
    away. **Limits at PD4 time:** wide workbench only; 420x800 hover and
    per-slot tooltips not tested (420x800 project-chip hover landed in PD5-W2).

- **AM9 wave (2026-12-19):** multi-PC task board. `src/autonomy/` adds
  `TaskBoardEvent`/`RemoteTask`, `apply_remote_task_event`, `board_entries`,
  and `board_snapshot_json`; `<home>/remote_tasks.json` (0600, 200 rows, 400
  seen event ids) caches remote rows. Events on bus topic `task-board` carry
  compact task state (home, id, title, project, status, account, priority,
  tries, build, stage, short result/check, timestamps, deleted). The home PC
  normalizes, redacts, and byte-caps every text field before serialization
  (`TaskBoardEvent::normalized`, `task_board_event_json`, hard cap
  `MAX_TASK_EVENT_BYTES` = 1900, below the 2000-byte bus line); `/bus` and
  `/bus-pull` parse and sanitize structured `task-board` JSON with
  `sanitize_task_board_text` instead of free-text redaction over the JSON
  envelope, refusing malformed push text and skipping bad pulled events
  without stopping the rest. The event home must match the signed peer; one home per task id; newest `updated_at`
  wins; stale/duplicate ids and identical state are no-ops; same-timestamp
  conflicts are refused; tombstones block replay revival; local tasks win a
  board id collision. `Control::sync_local_task_board` diffs local
  `tasks.json` against `<home>/task_board_published.json` and pushes changed
  rows + tombstones on `/bus`, with `/bus-pull` replay and per-peer cursors;
  side effects require `agent`/`control` trust (`messages` stays passive).
  `POST /ctl/task-board` and `buffdeck-msg task board [--json]` return merged
  WAITING / RUNNING / NEEDS YOU / DONE columns with `home`, `remote`,
  `worker` (`<PC>/<account>`), and active local + remote claims;
  `views_autonomy.rs` renders remote cards with a `HOME <PC>` pill, worker
  PC/account, no local RETRY button, a `CLAIMS` row, a `FROM PEERS` count,
  and a throttled 4 s background publish/pull while paired PCs exist; remote
  events bump the control revision so the card redraws on the next tick.
  Duplicate `/bus` events re-run side effects under current trust (so a
  `messages`-trust event applies after a human upgrade); remote claims are
  replayed from local `claims` bus events once after restart, and
  `handle_claim_from` / `handle_claims` pull peer events and replay local
  claims before checking. `buffdeck-msg task assign <id> <PC>/aN` sends a signed `POST /task-assign`
  to the task's home PC (agent trust on both sides, 10 requests per peer per
  minute, worker PC must be the home PC, home claims via existing
  `handle_task_claim` checks, audit log rows). Unsigned `/task-assign` is
  403; `/settings` is 404; trust changes stay human-only. New unit tests:
  `autonomy::tests::remote_task_events_dedupe_stale_and_conflict_rules`,
  `autonomy::tests::board_entries_merge_homes_keep_one_home_for_local_ids_and_use_columns`,
  `autonomy::tests::task_board_event_json_fits_bus_limit_and_redacts_fields`,
  `control::tests::remote_task_board_sync_trust_conflict_and_assign_rate_limit`,
  and `control::tests::remote_task_board_bus_keeps_json_on_long_and_secret_tasks_and_replays_claims`.
  `scripts/e2e.sh link` now checks tasks from both PCs in WAITING, a
  cross-PC claim + refusal, signed remote assign to RUNNING on both boards,
  and the `task-assign` signature / no-`/settings` gates. Limits: remote rows
  are cache copies; ids are not home-prefixed; remote assign only claims a
  home-PC local worker (no remote chat launch, `task-result`, or offline
  assign outbox yet); remote claims are a memory cache rebuilt from `claims`
  bus events (pulled before local claims and replayed after restart); the
  two-PC board UI is not pointer-clicked in sway.
- **PD3 wave (2026-12-19, parallel delivery):** three cards landed together.
  **DP6 local-only CODE preview:** `src/preview.rs` (loopback URL validation,
  raw HTTP GET with one 1.5 s overall deadline per request covering connect,
  write, and the whole read / 256 KiB body / 32 KiB headers / loopback-only
  redirects / 3xx without `Location` is an error, local file reads inside the
  project with 512 KiB cap (larger files are cut and marked truncated) and
  symlink/skip-folder refusal, HTML-to-readable-lines renderer, candidates
  from local HTML files, `package.json` scripts, and common ports); CODE
  PREVIEW tab (`code-tab-preview`, `codepreview`, `code-preview-reload`,
  candidate buttons, status/error, text pane); `BUFFDECK_DEV_CODE_PREVIEW`
  hook; `code` e2e loopback page + server-down error. **DP7 per-turn snapshots
  and UNDO TURN:** `src/snapshots/` (`<home>/turn_snapshots/`, 200 files /
  2 MiB per file / 20 MiB stored including baseline and result data / 20
  snapshots / 10,000 paths / 200 changed / 400 skipped rows, 0600, atomic
  manifest, skip rules, all baseline paths recorded so skipped baseline files
  are never treated as created, size-checked result-match inverse restore,
  prune; never `git reset`); CHAT/queue snapshot before typing, mid-turn
  follow-ups keep the active baseline, finalize on working→idle, TURN
  SNAPSHOT panel + `chat-undo-turn`; `BUFFDECK_DEV_CHAT_UNDO` and
  `FAKE_FREEBUFF_TURN_EDITS` drive the e2e (`a.txt` restored, manual `b.txt`
  stays). **AM10 goal-to-project:** `project::prepare_goal_project` /
  `rollback_created_project` (missing root only created when its parent
  exists; symlink/non-folder root refused), `Control::handle_goal_project_in`
  (single-flight goal lock), `/ctl/autonomy` `goal`, `buffdeck-msg autonomy
  goal <name> --idea ...`, VISUAL `GOAL → PROJECT` row, `autonomy` e2e
  (`goal-demo` folder/map/build/plan task, traversal and duplicate refused).
  **AM-B1 / DP-B5 goal templates (GT wave):** `src/goal_templates.rs` adds a
  local 0600 `<home>/goal_templates.json` store (max 50 templates, up to 12
  task titles x 120 chars, validation, secret redaction, atomic write,
  forgiving load); `buffdeck-msg goal template list|save|rm` works app-closed
  and `POST /ctl/goal-templates` exposes list/save/rm; `handle_goal_project_
  with_template_in` and `handle_build_from_template` add each template task as
  a pending `stage:"build"` task on the new build/folder/project with source
  `goal-template:<id>:<build>:<n>`; VISUAL adds a `GOAL TEMPLATES` row and
  CODE FILES a bottom `GOAL TEMPLATES` row (`code_goal_template_use`).
  **PO wave (2026-12-19):** `src/notify.rs` adds `EventKind::Autonomy` and
  `EventTarget::visual()`; `Settings.notify_autonomy` (default true) drives
  the CONFIG `notify-autonomy` switch. `AppView::autonomy_notice` logs
  `[autonomy] notify: <text>` and sends a generic bell/desktop event for cap
  stops (`autonomy_limits_check`) and newly NEEDS YOU tasks
  (`autonomy_needs_you_tick` in `app::tick`, lazily armed on the first active
  autonomy/night tick). `src/brain/` adds `BrainTickState`,
  `board_tick_state`, `adaptive_interval_ms` (quiet 4x base capped 4 h,
  verifying half base floor 100 ms, active base), uses the gap for away ticks
  and after user instructions, pulls a quiet gap forward when work appears,
  and exposes `tick_state`/`tick_gap_ms` in status JSON (`tick gap: Ns (state)`
  in the CLI). `src/autonomy/` adds `BoardFilter`, `filter_board_view`,
  `board_snapshot_json_filtered`; `Control::handle_task_board_filtered` serves
  `/ctl/task-board` `project`/`build`/`history`; `src/build.rs` adds
  `ReportSummary`, head-only regular-file parsing of `<home>/builds/*.md`
  (8 KiB head, up to 200 files, symlinks skipped), directory-mtime cache
  `reports_in_dir`, and `report_history` (done/failed/cancelled older than
  24 h, newest first). `buffdeck-msg task board [--json] [--project P]
  [--build ID] [--history]` adds filters and history plus missing-value
  errors; VISUAL adds `FILTER` chips and an `OLDER REPORTS · 24H+` row.
  `goal_templates::load_from` caches parsed templates through `TextCache`.
  **NX wave (2026-12-19):** `brain.rs` adds `board_tick_state_merged(local,
  remote)` so cached remote tasks affect `BrainTickState` (verifying wins,
  pending/claimed active, done/failed quiet); `AppView::brain_board_tick_state`
  feeds `brain_adaptive_gap`, the quiet-gap pull-in, and `brain_status_json`;
  `autonomy::load_remote_file` uses `TextCache` to skip the JSON parse when
  bytes are unchanged (the file text is still re-read). `control.rs` extracts
  `handle_task_board_http(ctl, body)` for the POST `/ctl/task-board` route and
  adds a control test for project/build/combined/history/default/wrong-type/
  malformed bodies. `views_autonomy.rs` logs one-line trimmed `[autonomy]
  board filter: project=... build=...` when a chip changes the filter.
  `autonomy-mode` seeds an old report, clicks `P · E2E` before the 1280x720
  screenshot, views the filter/history UI, and pointer-clicks `ALL`,
  `B · OLD-SHIP`, `ALL`, `P · E2E`, and `CLEAR FILTER`.
- **PD2 wave (2026-12-19, parallel delivery):** four cards landed together.
  **AM6 autonomy limits:** `autonomy_max_parallel` (1–4, default 4) and
  `autonomy_daily_cap` (1–999, default 100) guard automatic dispatch and RUN
  NOW / DISPATCH NEXT (not explicit human `task dispatch`); a durable 0600
  local-day ledger `<home>/autonomy_limits.json` records autonomous dispatches;
  caps set a visible blocker, one toast, and one `limits stop:` log line, and
  raise/new-day resumes work; CLI `buffdeck-msg autonomy limits`, status
  `limits:` line, `/ctl/autonomy` `limits`, and VISUAL LIMITS inputs/SAVE
  LIMITS. **DP-B2 safe CODE editing:** `code::load_edit`/`save_edit`/`create_file`
  (200 KiB UTF-8 regular files, exact snapshot, external-change refusal,
  atomic save, safe paths, case-insensitive `.git`/build-folder skip check),
  FILES editor (`codeedit` multiline, SAVE/CANCEL/RELOAD DISK/NEW FILE,
  `UNSAVED` pill, dirty-buffer guard before file/folder/worktree switches),
  dev hook `BUFFDECK_DEV_CODE_EDIT*`. **DP-B3 shortcut remapping:**
  `src/keymap.rs` (`keymap.json` 0600, canonical combos, all-at-once conflict
  resolution that keeps key takeovers across reload and re-resolves on
  `clear_key`, reset), `actions::effective_key*` and shortcut rows, CONFIG
  REMAP/RESET/RESET ALL capture UI, dev hooks `BUFFDECK_DEV_KEYMAP_REMAP`,
  `BUFFDECK_DEV_SETTINGS_ADV=1`. **DP-B4 launcher polish:**
  `workbench::ProjectBadge`/`recent_projects` (`commondir` worktree check,
  submodules get no WT pill), DECK RECENT PROJECTS with branch + WT pill + CODE
  buttons, CODE buttons on chat rows and VISUAL cards, `BUFFDECK_DEV_LAUNCHER_LOG=1`
  log evidence asserted by the `workbench` e2e.
- **Freebuff is the center workflow (WB11, 2026-12-19, D20):** the user asked
  to keep Freebuff at the center until another AI with real computer use is
  found (hosted agents do not do the trick). The WORKBENCH default Chat pane is
  now `wb_freebuff_panel` (`src/views_workbench/`): Freebuff state card, Open
  Freebuff CLI (`wb_launch_provider(0)` → DECK tab), open Freebuff tabs (click =
  jump), and **Ask hosted helper**. The sidebar has a **FREEBUFF** block at the
  top; PROVIDERS rows list enabled/running non-Freebuff slots (with pending
  worker count) and focus their PTY. The hosted Studio opens only under ASK
  (`wb_ui.hosted_open`), shows **HELPER · NO COMPUTER USE**, and has a
  **Freebuff** back button. The WB10 Free-only guard (`check_provider_binary`)
  is removed, so the real Freebuff CLI and provider CLIs launch again (the
  fair-use ack and double-ack gates still apply).
- **Hosted Studio is the ASK helper (WB10, 2026-12-19):** `src/studio.rs`,
  `src/views_studio.rs`: nine agents (Ultra/Super/Lightning/Nano on Kilo AI
  Gateway `:free` models, Qwen on AI Horde, Flint/Solar/Glyph/Liquid), a
  zero-price catalog check before every Kilo prompt, model-identity check on
  replies, **Peer review** by a second model, 16,000-char prompts, history in
  `<home>/studio.sqlite3`, and a bounded **build queue** (`src/studio/builds.rs`,
  max 24 queued, 12,000-char tasks, files saved under `<home>/builds/`).
  `buffdeck-msg ask-free <agent> <text>` runs the same helper without the GUI.
  No user keys, no shell, no automatic tool calls, no computer use; untrusted
  replies are data. A live provider PTY session replaces the Chat pane while
  it is active. The browser workbench lives in `hosted/` (same roster,
  browser-local history, web manifest + Home Screen icons, safe-area CSS;
  `node --test hosted/providers.test.mjs` = 2 passed).
- **Computer-use handoffs (WB12, 2026-12-19, D22):** `src/handoff.rs` keeps a
  durable queue (`<home>/handoffs.json`, 0600, cross-process lock, max 32 open,
  8,000 chars, line breaks kept, control bytes stripped, secrets redacted,
  corrupt file quarantined as `handoffs.json.corrupt-<ms>`) of computer-use
  requests for Freebuff. Sources: **Hand to Freebuff** on hosted replies
  (`views_studio.rs` → `wb_handoff_new`), `buffdeck-msg handoff
  send|status|done <id>|cancel <id>|clear` (`msg_cli.rs`), and phone `handoff
  <text>` (`phone.rs`). The Freebuff center lists open handoffs (`wb_ui.
  handoffs`, refreshed in `wb_poll` every 700 ms) with **Use in Freebuff** /
  **Done** / **Cancel**; `wb_handoff_use` opens VISUAL → CHAT
  (`open_chat_view`) for a live Freebuff tab (after the Freebuff gate when none
  is alive), adds the text to the chat composer input `chat`, marks the
  handoff `loaded`, and leaves Enter to the human. `BUFFDECK_DEV_HANDOFF=<id>`
  presses it at startup for e2e. Workflow and alternatives:
  [COMPUTER-USE.md](COMPUTER-USE.md).
- **Parallel delivery wave (PD-W1..W4, 2026-12-19):** (1) `worker_queue::plan_tick`
  plus per-slot auto-launch in `deliver_worker_jobs` deliver jobs to different
  non-Freebuff provider slots in parallel in the same tick (at most one job per
  ready slot per tick), keeping the 1.5 s startup grace and 1.8 s per-slot
  pacing; (2) autonomy digest: `digest_snapshot` captures the running mode,
  last action, and start time before STOP clears them, then
  `write_autonomy_digest_snapshot` writes `<home>/brain/AUTONOMY.md` on STOP
  and when a mode end clears an active mode, `autonomy_status_json` adds
  `digest`, and the CLI/card show the path;
  (3) `src/mcp.rs` + CODE **MCP** tab (`code-tab-mcp`) list project
  `.agents/mcp.json` and read-only user `<home>/mcp.json` servers (env names
  only), add/remove one project server with confirmation and path-scope
  guards, and never start a server (`INPUT_IDS` is 66: `mcpname`, `mcpcmd`);
  (4) `scripts/package.sh` builds the versioned Linux tar.gz + optional `.deb`
  + Windows zip (from a supplied `.exe`), with `docs/PACKAGING.md`, CI package
  jobs, and release.yml staging.
- **iPhone support (WB11):** `src/phone.rs` provides `buffdeck-msg phone`, an
  SSH forced command that accepts only `help`, `status`, `send <provider>
  <prompt>`, `cancel <id>` and `handoff <text>` (data, never shell). `status`
  adds `N handoffs for Freebuff`. `scripts/iphone-ssh-setup.sh`
  prints the Shortcuts fields (`--print`), installs one restricted
  `authorized_keys` line (`command="…buffdeck-msg phone",restrict`) with
  duplicate/malformed-key refusal, and removes it (`--uninstall`).
  `docs/IPHONE.md` covers sshd, WSL2 reachability, Shortcuts recipes and limits.
- **8-slot multi-provider workbench** is implemented and tested with unit
  tests; the app's default screen is WORKBENCH.
- **Agent communication** has two layers:
  1. Existing BuffDeck chat mailbox/router (`control.rs`, `mail.rs`,
     `msg_cli.rs`) for prompt-based messages, replies, Fleet, and LAN peers.
  2. New zero-token **agent mesh** (`agent_mesh.rs`) for passive notes between
     provider agents on the existing shared bus. No LLM call, no prompt
     injection, no extra API, no cost.
- **Durable prompt drafts** (`drafts.rs`) protect long prompts against loss,
  crashes, and failed sends.
- **Freebuff safety** is enforced in config sanitization, account limits, app
  spawn gates, night/away/autonomy/queue paths, and the Providers & Fair Use
  card.
- **Audit fixes applied (2026-12-18):** Freebuff gate on plain-login tabs;
  Freebuff CLI OFF blocks Deck/WORKBENCH/login; `LOG OUT ALL` resets one
  enabled account; provider PTYs are included in `shutdown()` and have a STOP
  control; draft saves are coalesced 250 ms, flushed on tick/shutdown, and
  `.bak` is never overwritten by a corrupt main file; non-Freebuff slots
  default OFF; stale paid-uplift messages removed; docs corrected.
- **Provider workers (WB9 core, committed 2026-12-19):** durable local job
  queue `src/worker_queue.rs` + `buffdeck-msg worker send|status|cancel|clear`
  (`worker_jobs.json`, 0600, cross-process lock, max 32 pending, 8 KB one-line
  text). Targets are non-Freebuff aliases (`opencode`, `kilo`, `antigravity`,
  `luna`, `local`) or roles (`heavy`, `support` -> `target_for_role(...,
  false)`, Freebuff skipped). App tick (`deliver_worker_jobs`) auto-launches
  every stopped enabled provider PTY with a pending job in the same tick via
  the shared `wb_spawn_provider_pty` path and delivers one job per ready slot
  in parallel (`plan_tick`), after a 1.5 s startup grace with 1.8 s per-slot
  pacing; missing/disabled
  provider becomes a job error with a note. Text is collapsed, control bytes
  are stripped, and common secrets are redacted before storing; a corrupt
  queue file is quarantined as `worker_jobs.json.corrupt-<ms>`; a dead-owner
  or >15 s lock is reclaimed; a job is marked `sending` before typing so a
  failed queue write cannot deliver it twice; queue reads are throttled to
  250 ms when idle. Freebuff/Desktop/Reserved/all are refused; Freebuff acks
  are not required for non-Freebuff jobs. WORKBENCH
  shows pending jobs in the PROVIDERS header.
- **Provider worker auto-dispatch (WB9 follow-up, 2026-12-19):** away/night
  auto-dispatch and `/ctl/task-dispatch` / `buffdeck-msg task dispatch` route
  ready tasks to an idle enabled non-Freebuff worker slot via the worker queue
  when Freebuff automation is off or no idle signed-in Freebuff account exists:
  `worker_queue::pick_auto_worker` prefers Heavy then Support slots and skips
  busy aliases; explicit `--to <alias|heavy|support>` is accepted and refuses a
  busy alias. `Control::handle_task_dispatch` checks both Freebuff acks; when
  Freebuff is blocked or lacks a worker it claims the task for the provider
  alias and enqueues the task prompt (no Freebuff launch or typing).
  Provider-only away/night start with an enabled provider even with Freebuff
  acks off; `tick_brain` skips the Freebuff brain loop whenever automation is
  blocked and clears `brain_enabled` when workers-only away starts. Provider
  tasks stay busy while their PTY is alive. E2E `providers` sets
  `brain_enabled: true`, acks off and checks `worker-away` (Kilo) and
  `worker-night` (OpenCode) with no Freebuff start. **Limits:** each PC keeps
  its own worker queue (no queue replication); paired peers can call signed
  `/ctl/task-dispatch` and, since PD4-W1, `/worker-send` (agent/control trust,
  20/min) or use `worker send --pc`; since PD5, `worker status --pc` and
  `worker cancel --pc` use signed `/worker-list` and `/worker-cancel`
  (agent/control trust, separate 30/min, newest 20 jobs, pending cancel only);
  remote Freebuff prompt injections remain ack-gated.
- **Workbench sidebar detail UI (WB9 core):** Working/Settled groups per
  project with counts, collapse/expand chevrons, selected-project path + W/S
  counts, `wbsearch` case-insensitive search, NEW, ASK, MAP (ProjMap), provider
  sessions grouped under their cwd folder, and a compact 420 px layout (sidebar
  replaced by a PROJECTS strip with search, MAP and clickable project chips
  above a FREEBUFF / ASK HOSTED switch and provider chips; terminal header
  wraps; draft badge hidden). Provider sessions are labeled by provider and counted as Working
  while their PTY is alive (idle detection is not implemented). The sidebar
  cache keeps up to 24 groups and adds live-tab/provider folders before recent
  root folders so sessions are not pushed out by the cap. RD-W4 adds the
  selected-project details line (`branch · age · computer` from
  `workbench::project_details`) and a violet `MESH n` pill when the local
  `freebuff` alias has unread mesh notes (`agent_mesh::unread_count`, checked
  at most every 2 s by `wb_poll`). PD4-W4 adds real hover cards (`wb-hover-card`)
  for project and WORKING/SETTLED rows through GPUI `on_hover`: full title,
  path/project, `W n · S n`, status, and `branch · age · computer`, with
  `[workbench] hover:` log/clear lines. PD5-W2 adds narrow 420x800 project-chip
  hover through the shared `wb_hover_card_el`, with the overlay at top 96 and
  left/right 8 inside `main_col`.
- **Fixed in this pass:** `ProviderId` serde accepts short aliases
  (`opencode`, `freebuff`, `desktop`, `junie`, `luna`, `local`, `byok`) in
  addition to snake_case; partial `provider_slots` JSON entries such as
  `{"provider":"kilo","enabled":true}` now normalize to that provider's own
  label/role/model hint instead of inheriting Freebuff CLI placeholders;
  CONFIG account wording now states the hard cap on every plan; WORKBENCH
  420×800 clipping fixed.
- **RD wave (AM7, DP8, DP11, WB9 polish; 2026-12-19):** four file-disjoint
  cards ran in parallel and combined tests/e2e stayed green.
  - **AM7 auto-recovery:** `<home>/recovery.json` daily cap (`build:<id>` and
    `task:<id>` keys, 0600, atomic, capped), `recover_failed_task` writes one
    `recovery` memory note, `autopilot::reopen_recovered` gives fresh tries and
    `verify_fail` calls it at `MAX_TASK_TRIES`, `build::try_recover_failed_build`
    recovers a failed build finalize and its tasks, the stale-lease reclaim in
    `brain.rs` recovers too; the board shows **RECOVERED** + cap hint; manual
    RETRY is unchanged. Failed reopens release the reserved pass
    (`release_recovery`); a corrupt `recovery.json` is quarantined as
    `recovery.json.corrupt-<ms>`.
  - **DP8 PLAN/BUILD guard:** `src/plan.rs` `PlanUi` + `wrap_prompt`
    (idempotent read-only prefix); VISUAL CHAT composer MODE row, PLAN
    pill/notice, `SEND PLAN`/`QUEUE PLAN`; DECK shows PLAN and pauses its
    queue composer; atomic `control::plan_gate` refuses build create/set/step,
    a2a build, build-task writes, and task next/dispatch while plain tasks
    still work. Rule-based guard, not a sandbox; send-time wrap covers the
    composer, DECK MESSAGE, and queue drain (so `/ctl/queue` entries are
    wrapped when sent while PLAN is on); the DECK queue composer pauses in
    PLAN; a closed chat drops its mode, the gate follows the visible chat
    (off with no chat), and chats start in BUILD.
  - **DP11 shell terminal:** `src/views_terminal.rs` (`ShellTabs` cap 4 with
    LRU eviction of unattached shells, `TermView`) + `pty_session::spawn_shell`;
    CODE **TERMINAL** tab after MCP with shell chips, `+ NEW SHELL`, `COPY`,
    `CLOSE`, scroll, ended state, no-sandbox note; stops on app shutdown and
    workspace clear. Wheel/PageUp scrolling uses the DECK direction
    (`scroll_offset_after`, unit-tested), selecting or reusing a shell
    resyncs its PTY size (`code_term_sync_size`), and `encode_key` has a unit
    test.
  - **WB9 polish:** selected-project details line `branch · age · computer`
    (`workbench::project_details`, reads `.git/HEAD`, follows gitdir files,
    `detached <7>`/`no git`, folder age, `settings.machine_name` or `this PC`);
    `agent_mesh::unread_count` + 2 s `wb_poll` refresh + violet `MESH n` pill
    in the sidebar FREEBUFF row and Freebuff center header. Project details
    are computed in `wb_poll` (selection change, then every 2 s) and cached in
    `WorkbenchUi.details`, not read in the sidebar render path.
- **PF wave (AM5, DP9, DP-B1; 2026-12-19):** three file-disjoint cards ran
  in parallel; combined tests and e2e stayed green.
  - **AM5 scheduled autonomy hours:** `Settings.autonomy_schedule_start` /
    `autonomy_schedule_end` (empty = off); `ScheduledAutonomy`,
    `scheduled_autonomy_action`, `AutonomyScheduleInfo` /
    `autonomy_schedule_info` in `src/autonomy/` (overnight windows,
    end-exclusive, `Stop` only for a schedule-owned run, `suppressed` input);
    `autonomy_schedule_tick` runs from `night_tick` once a minute, requires
    `autonomy_ready()` + `brain_auto_candidate()`, sets `autonomy_sched_owned`,
    and logs/toasts start and stop; status JSON adds
    `schedule_on/start/end/in_window/next/next_at/owned`; `POST /ctl/autonomy`
    accepts `schedule` (both fields empty/off clears; missing fields or
    invalid pairs refused); `buffdeck-msg autonomy schedule HH:MM HH:MM` and
    `schedule off` (bare `schedule` prints the usage error); `autonomy status` prints
    `  schedule: 22:00 → 07:00 · outside window · next: start at 22:00` (or
    `  schedule: off`); the VISUAL card shows a `SCHEDULE …` line and a
    `SCHEDULED` pill. Any manual off inside a window (STOP, brain/away/night
    off, brain chat close) suppresses the schedule until the window ends
    (`autonomy_sched_suppressed`); status shows `next: none` while suppressed
    and `stop at now` for an overdue owned run; clearing the schedule never
    stops a running mode; login and pairing are untouched.
  - **DP9 incognito chats:** `pty_session::IncognitoTabs` (in-memory mask) +
    `AppView.incognito_tabs` / `is_incognito`; DECK **NEW INCOGNITO**
    (`deck-newincognito`) and `INCOGNITO` pills; the queue panel notes
    `INCOGNITO · NO PROMPT QUEUE`. `history::HiddenChat`, `chat_is_hidden`,
    `filter_hidden_chats`, and `ScanRequest.hidden` filter chats before
    `stats::compute_stats` and skip live lookups; `apply_scan_output` filters
    defensively and clears `live.chat` / title. `live_for_exposed` keeps
    Fleet, `update_routes` (`buffdeck-msg list`), and agent injections from
    seeing or typing into incognito tabs; `exposed_live_tab` also hides
    incognito tabs from WORKBENCH project groups and OPEN FREEBUFF TABS,
    `brain_context`, and handoff targets (Use in Freebuff starts a normal tab).
    The queue refuses adds/edits on
    incognito tabs, `save_queues` skips them, `publish_queue_status` marks
    `"incognito": true` with `items: []` and excludes them from `total`, and
    the VISUAL composer bypasses the queue. `shutdown` filters incognito tabs
    from `restore.json` (incognito-only writes none) and closing clears every
    BuffDeck mark. **Limit:** CLI-owned chat folders/logs are unchanged and
    not deleted; after the tab closes or the app restarts they can appear in
    History again.
  - **DP-B1 CODE project-wide search:** `code::search_tree` (`SearchHit`,
    `SearchFile`, `SearchResult`) reuses the tree skip rules, skips symlinks,
    binary/non-UTF-8 files, and files over 1 MiB, matches case-insensitive
    substrings per line, counts hits per file, stores up to 20 matching lines
    per file, caps at 100 files / 500 hits (`truncated`; the file cap counts
    only matching files), and sorts by path then line. Long-line previews show
    a window around the match. FILES has a search row (`codesearch`,
    `code-search-go`,
    `code-search-clear`), `N hits in M files` summary (+ `CAPPED` pill),
    result rows with hit pills and matching lines, click-to-open preview, and
    empty/no-match/error states; folder changes clear results.
    `BUFFDECK_DEV_CODE_SEARCH` / `BUFFDECK_DEV_CODE_SEARCH_OPEN=1` prefill and
    run a search and log `dev search evidence: query=… hits=… files=…
    capped=…`.
- **Verified in this pass (RD wave, 2026-12-19, WSL Ubuntu 24.04):** `cargo
  fmt --check` clean; `cargo check` clean; `cargo test --quiet` = 506 passed +
  5 ignored (main) and 10 passed (helper); `node --test
  hosted/providers.test.mjs` = 2 passed; `bash -n scripts/e2e.sh` clean;
  `./scripts/e2e.sh all` = `all 30 suites passed in 338.2s` in headless sway. Focused RD suites:
  `build` (`build-recover` proves one recovery pass and the same-day cap),
  `ui` (PLAN click → `[PLAN MODE` prompt prefix + refused `build create` →
  BUILD click allows it), `code` (TERMINAL tab click starts a login shell and
  `printf 'shell-ok\n'; exit` logs exit 0 plus the screen text), and
  `workbench` (seeded `wb-main` branch and mesh note). Screenshots viewed:
  `ui/plan-on.png` (MODE row, PLAN badge, notice, `SEND PLAN`), `code/term.png`
  (`0 / 4 SHELLS`, ended shell, `shell-ok`), and `workbench-1280x720.png`
  (`wb-main · now · WB-PC`, `MESH 1`). The focused `workbench` run refreshed
  `docs/screenshots/workbench-1280x720.png` and `workbench-420x800.png`.
  After the single audit pass, `cargo fmt --check` and `cargo check` stayed
  clean, `cargo test --quiet` = 506 + 10 (adds `encode_key` and
  `scroll_offset_after` tests; the recovery-cap test covers `release_recovery`
  and corrupt-file quarantine), and the focused `build`, `ui`, `code`, and
  `workbench` suites passed again.
- **Not yet verified (RD wave, 2026-12-19):** `cargo clippy` (component not
  installed in the WSL toolchain); CI workflows never ran on GitHub; no real
  Windows build or macOS app; live provider CLI spikes (WB8b) and a live
  two-provider parallel launch assertion beyond `providers`; away/night/brain
  auto-dispatch to provider workers was still open at RD time (closed by the
  WB9 follow-up wave); LAN mesh/job sync and hover tooltips were still open at
  RD time (both closed by PD4-W1/W4); any computer-use alternative (Open Interpreter is a documented
  candidate in [COMPUTER-USE.md](COMPUTER-USE.md); none installed or tested);
  a real iPhone Shortcuts run or `sshd` login; publishing `hosted/` to remote
  `gh-pages` (no push); live hosted inference (the ignored
  `studio::tests::live_review` test) and a real Freebuff account launch.
  From the RD cards: PLAN mode is a rule-based guard and does not sandbox the
  CLI agent; the DECK queue composer pauses in PLAN, prompts queued in PLAN
  keep their read-only prefix after a switch to BUILD, and the mode resets to
  BUILD on app start (a closed chat drops its mode; send-time wrapping covers
  the composer, DECK MESSAGE, and queue drain, so `/ctl/queue` entries are
  wrapped at drain while PLAN is on). The TERMINAL keyboard input path and
  live 5-shell LRU eviction in the UI were not exercised by synthetic keys
  (e2e uses `BUFFDECK_DEV_CODE_TERM_CMD`), and COPY copies the visible screen
  text; the second shell tab and the PTY size resync on shell switch were not
  driven in e2e. The **RECOVERED** pill was checked by unit tests and the
  `build` e2e state/note checks, not by a screenshot; the mesh unread pill
  reads the local `freebuff` alias and the selected-project details line was
  checked in the 1280×720 screenshot only; user-level `mcp.json` read-only
  rows have unit tests only.
- **Verified in this pass (PF wave, 2026-12-19, WSL Ubuntu 24.04):** `cargo
  fmt --check` clean; `cargo check` clean; `cargo test --quiet` = 519 passed +
  5 ignored (main) and 10 passed (helper); `node --test
  hosted/providers.test.mjs` = 2 passed; `bash -n scripts/e2e.sh` clean;
  `./scripts/e2e.sh all` = `all 30 suites passed in 337.4s` (0 FAIL)
  in headless sway. Focused PF runs: `autonomy-mode` (`autonomy-sched` window
  start/stop boundaries and CLI status lines, 6.1s), `code` (`search` hook
  found `BuffDeck` = 1 hit in `README.md` and opened it, 21.7s), and
  `lifecycle` (`incognito` hidden from list/queue/restore while alive, CLI log
  left on disk, 10.3s). Screenshots viewed: `incognito.png` (INCOGNITO chip
  and pills, NEW INCOGNITO button, NOW note), `code/search.png` (search row,
  `1 hits in 1 files`, README preview), and `autonomy-mode/visual.png`
  (`SCHEDULE off` line). New copies in `docs/screenshots/`:
  `incognito-1280x720.png` and `code-search-1280x720.png`. After the single
  audit pass, the privacy and schedule fixes (Workbench/brain/handoff hiding,
  manual-off suppression, bare `schedule` refusal, false `CAPPED` fix,
  long-line preview window) added two tests; `cargo fmt --check` and `cargo
  check` stayed clean, `cargo test --quiet` = 519 + 10, focused `autonomy-mode`
  (3x), `code`, `lifecycle`, and `workbench` passed, and `./scripts/e2e.sh all`
  = `all 30 suites passed in 337.4s` (0 FAIL).
- **Not yet verified (PF wave, 2026-12-19):** `cargo clippy` (component not
  installed in the WSL toolchain); CI workflows never ran on GitHub; no real
  Windows build or macOS app; live provider CLI spikes (WB8b); scheduled
  autonomy was driven with `buffdeck-msg autonomy schedule` around the current
  local minute and the retry timer reset, not by waiting for a wall-clock
  boundary overnight; the suppression flag (any manual off inside a window) is
  runtime-only and was not exercised by e2e; incognito hiding from Workbench
  tab lists, brain context, and handoff targets is checked by code paths and
  compile/tests, not by a UI e2e; the NEW INCOGNITO button and CODE search SEARCH/CLEAR
  buttons were checked by dev hooks and unit tests, not by pointer clicks
  (`lifecycle/incognito.png` shows the button and badge); History was checked
  through the visible-chat evidence count rather than a separate screenshot;
  an incognito chat never enters the prompt queue via the helper or composer
  (tested) but typing directly into the CLI terminal is unchanged (CLI-owned
  logs stay on disk); CODE search runs synchronously on the UI thread, shows
  up to 6 lines per result file, and does not highlight matches; at the end
  of PF, DP6 browser preview, DP7 per-turn snapshots/undo, LAN mesh sync, and
  DP-B2–DP-B5 were open (DP-B2–DP-B4, DP6, and DP7 are DONE since).
- **Verified (WB9 follow-up routing wave, 2026-12-19, WSL Ubuntu 24.04):**
  `cargo fmt --check` clean; `cargo check` clean; `cargo test --quiet` = 521
  passed + 5 ignored (main) and 10 passed (helper); `bash -n scripts/e2e.sh`
  clean; focused `./scripts/e2e.sh providers` = PASS 12.6s (`worker-away` task
  claimed by Kilo and `worker-night` task claimed by OpenCode with Freebuff
  acks off, `brain_enabled: true`, no Freebuff brain start/turns);
  `autonomy-mode` = PASS 6.3s; full `./scripts/e2e.sh all` = `all 30 suites passed in 344.3s`
  (0 FAIL). After the single audit pass, the Freebuff brain gate, busy provider
  accounting, explicit-target busy refusal, provider PTY lease, provider-only
  night, and e2e guards were fixed and the checks rerun. **Not verified:**
  live provider CLIs (WB8b), LAN worker queue sync, real remote peer calling
  `/ctl/task-dispatch`, and provider tasks completing through a real
  provider's `buffdeck-msg task done` flow (the e2e fake provider only receives
  the prompt).

- **Verified in this pass (PD2 wave, 2026-12-19, WSL Ubuntu 24.04):** `cargo
  fmt --check` clean; `cargo check` clean; `cargo test --quiet` = 540 passed +
  5 ignored (main) and 10 passed (helper); `bash -n scripts/e2e.sh` clean;
  `./scripts/e2e.sh all` = `all 30 suites passed in 359.0s` (0 FAIL) in
  headless sway. After the single audit pass, the keymap conflict resolver
  (takeover across reload, RESET re-resolves), case-insensitive CODE
  skip-folder checks, CODE dirty-buffer guard, stale cap-block display when
  AUTO-DISPATCH is off, `commondir` worktree detection (no WT pill on
  submodules), and launcher log evidence asserted by the `workbench` e2e were
  fixed; checks were rerun on the fixed tree. Suite timings in that run:
  `autonomy` 8.3s (worker cap 1/1 stopped task two with one `limits stop:` log
  line and a visible blocker; a second RUN NOW was a no-op; raising the cap to
  2 dispatched task two to OpenCode and both fake providers received their
  prompt), `workbench` 12.5s (launcher log evidence `recent_projects=2
  worktrees=1` with `main-repo:main` and `wt1:topic/wt1`), `code` 22.1s
  (FILES editor saved README.md through the safe path), `ui` 43.0s (CONFIG
  shortcut remap saved `keymap.json`, conflicting remap refused). Screenshots
  viewed: `code/edit.png`
  (EDITING FILE pane, saved note), `ui/shortcuts.png` (1280x8000 CONFIG with
  SHORTCUTS rows, `Ctrl+Alt+P` remap, REMAP/RESET and RESET ALL),
  `workbench/launcher/launcher.png` (RECENT PROJECTS for `main-repo` and
  `wt1`, WT pill, CODE buttons, seed chat CODE/RESUME rows), and
  `autonomy-mode/visual.png` (LIMITS line and caps inputs). New copies in
  `docs/screenshots/`: `code-edit-1280x720.png`,
  `config-shortcuts-1280x1200.png` (crop of the SHORTCUTS card), and
  `deck-launcher-1280x720.png`.
- **Not yet verified (PD2 wave, 2026-12-19):** `cargo clippy` (component not
  installed in the WSL toolchain); CI workflows never ran on GitHub; no real
  Windows build or macOS app; live provider CLI spikes (WB8b); the CODE editor
  is a plain multiline buffer (no syntax highlighting, inline diff, or undo;
  200 KiB cap; binary/non-UTF-8/symlink refusal) and the e2e drives save through
  the dev hook, so SAVE/CANCEL/RELOAD/NEW FILE pointer clicks and the
  dirty-buffer guard are not exercised; shortcut capture keys and RESET/RESET
  ALL buttons are not pointer-clicked in e2e (remap and conflict refusal run
  through the startup hook); launcher CODE buttons are covered by log evidence
  and the viewed screenshot but not pointer-clicked; VISUAL
  LIMITS inputs and SAVE LIMITS are not pointer-clicked (CLI/status/e2e and unit
  paths cover the caps); the AM6 ledger counts autonomous dispatches only and
  explicit human `task dispatch` is uncapped and unrecorded; optional
  AM-B2–AM-B4 autonomy backlog, live provider CLI spikes (WB8b), LAN
  mesh/job sync, and a real webview/HTTPS preview option remain open (DP6,
  DP7, DP-B5/AM-B1, AM9, and AM10 are DONE).

- **Verified (PD3 wave, 2026-12-19, WSL Ubuntu 24.04):** `cargo fmt --check`
  clean; `cargo check`   clean; `cargo test --quiet` = 564 passed + 5 ignored
  (main) and 10 passed (helper); `bash -n scripts/e2e.sh` clean;
  `./scripts/e2e.sh all` = `all 30 suites passed in 372.6s` (0 FAIL) in
  headless sway. Suite timings in that run: `autonomy` 7.7s (`goal-project`:
  `goal-demo` folder + `.projmap.json` + active build + pending plan task;
  `../escape` and duplicate refused), `code` 24.3s (`preview` loopback HTTP
  200 page, title `LocalPreview`; `preview-down` clear server error), `ui`
  51.2s (`snapshot` restored `a.txt`, left manual `b.txt`),
  `autonomy-mode` 5.3s (real START/STOP clicks still pass with the goal row),
  `tiny` 17.1s (420x800 VISUAL), `workbench` 12.3s. After the single audit
  pass, these fixes were applied and the checks were rerun on the fixed
  tree: snapshot skipped-baseline classification, baseline+result byte /
  changed / skipped / path caps, size-before-read undo, mid-turn follow-up
  keeping the active baseline, PREVIEW overall read deadline and 3xx
  without-location refusal, AM10 root-parent/symlink check and single-flight
  lock, and the `codepreview` input registration. Screenshots viewed:
  `code/preview.png` (PREVIEW tab, status `HTTP 200`, candidate row, readable
  page), `ui/undo.png` (TURN SNAPSHOT`UNDONE`, `a.txt`/`b.txt` M rows,
  `LEFT ALONE ... b.txt`), `autonomy-mode/visual.png` (GOAL → PROJECT row,
  caps, board at 1280x720), and `tiny/tiny-visual.png` (goal row wraps at
  420x800). New copies in `docs/screenshots/`: `code-preview-1280x720.png`,
  `chat-undo-1280x720.png`, and `autonomy-goal-420x800.png`.
- **Not yet verified (PD3 wave, 2026-12-19):** `cargo clippy` (component not
  installed in the WSL toolchain); CI workflows never ran on GitHub; no real
  Windows build or macOS app; live provider CLI spikes (WB8b); PREVIEW has
  no embedded webview in the readable preview (JavaScript, CSS layout, and
  images do not run there; text only) and HTTPS is not fetched in-app (PD4-W2
  adds OPEN IN BROWSER to hand loopback HTTP/HTTPS URLs to the system
  browser), while in-app requests still run synchronously on the UI thread
  with the 1.5 s overall deadline, and candidate detection is heuristic; turn
  snapshots work only in git work trees (projects over 10,000 git-listed paths
  skip snapshots with a clear note), capture/finalize/undo run synchronously
  on the UI thread, the queue delivery path is wired to the same code but the
  e2e covers the CHAT composer send, the mid-turn follow-up policy is covered
  by a unit-tested action helper rather than an e2e, binary/non-UTF-8/
  symlinked/conflicted/oversized/manually changed files are skipped, empty
  folders left after a created file is removed are not deleted, and no
  CLI/control undo exists; AM10 root-parent, symlink, concurrent-duplicate,
  and build-failure rollback paths are covered by unit tests, while the goal
  row and START FROM GOAL button were viewed at 1280x720 and 420x800 but not
  pointer-clicked (CLI/control path covers creation and refusals), and the
  goal is plain short text with no templates store at AM10 (goal templates
  were added by DP-B5/AM-B1 in the GT wave below); optional AM-B2–AM-B4
  autonomy backlog, live provider CLI spikes (WB8b), LAN mesh/job sync, and
  a real webview/HTTPS preview option remain open.
- **Verified (AM9 wave, 2026-12-19, WSL Ubuntu 24.04):** `cargo fmt --check`
  clean; `cargo check` clean; `cargo test --quiet` = 564 passed + 5 ignored
  (main) and 10 passed (helper); `bash -n scripts/e2e.sh` clean;
  `./scripts/e2e.sh all` = `all 30 suites passed in 372.6s` (0 FAIL) in
  headless sway. Suite timings: `link` 5.7s (a task from both PCs in WAITING
  with its home PC, a cross-PC claim and refusal, signed remote assign of
  LINK-B's task to `LINK-B/a1` moving it to RUNNING on both boards, unsigned
  `/task-assign` 403, `/settings` 404), `autonomy` 7.7s, `autonomy-mode`
  5.3s, `autopilot` 2.5s, `build` 9.8s, `coord` 0.6s, `claims` 0.6s, `code`
  24.3s, `ui` 51.2s, `tiny` 17.1s, `workbench` 12.3s. Five new unit tests
  cover duplicate/stale/conflict/wrong-home/one-home/local-wins/trust/
  remote-claim/rate-limit rules, long/secret event transport and redaction,
  duplicate replay after a trust upgrade, and claim replay after restart.
  After the single audit pass, these fixes were applied and the checks were
  rerun on the fixed tree: sender-side field redaction and byte caps keeping
  every task-board event under the 2000-byte bus line, structured JSON
  sanitization on `/bus` and `/bus-pull` (no free-text redaction over the
  JSON envelope), duplicate `/bus` side effects re-run under current trust,
  remote claims pulled and replayed from the local bus before local claim
  checks, a drafts test env lock to stop a parallel `BUFFDECK_HOME` race,
  and restoring `head -c 200` in the e2e `/pair/auto` failure message. The
  `autonomy-mode` and `tiny` board renders passed their checks, but the
  remote `HOME` / worker / `CLAIMS` row visuals were not viewed; the `link`
  e2e checks JSON and text board output, claims, and assign over the wire,
  not pointer clicks.
- **Not yet verified (AM9 wave, 2026-12-19):** `cargo clippy` (component not
  installed in the WSL toolchain); the two-PC board UI was not viewed or
  pointer-clicked in sway; remote assign does not open a remote chat or send
  a `task-result`, and there is no offline assign outbox; task ids are not
  home-prefixed; remote claims are a memory cache rebuilt from `claims` bus
  events (pulled before local claims and replayed after restart), not a
  separate persisted lease store; task-board events are accepted only
  directly from the task home PC (no multi-hop relay through a third PC);
  all other PD3-wave unverified items above still apply.
- **Verified (GT wave, 2026-12-19, WSL Ubuntu 24.04):** `cargo fmt --check`
  clean; `cargo check` clean; `cargo test --quiet` = 571 passed + 5 ignored
  (main) and 10 passed (helper); `bash -n scripts/e2e.sh` clean; focused
  `./scripts/e2e.sh autonomy` PASS 10.8s (new `goal-template`: save, list text
  + JSON, apply `notes` to `tpl-demo` with template goal + 2 pending build
  tasks chained after the plan task, log `template=notes template_tasks=2`,
  `build create --template notes` in a second folder with 2 chained tasks,
  missing/bad template and bare `--template` refused, update, remove, store
  mode 0600), focused `autonomy-mode` PASS 6.6s (card renders with empty `GOAL
  TEMPLATES` hint and START/STOP clicks still pass), focused `code` PASS
  33.0s (new `goal-template`: template build in the repo from CODE with plan
  task + 2 pending tasks chained after the plan task, `goal-template.png`
  viewed). Full `./scripts/e2e.sh all` = `all 30 suites passed in
  384.6s` (0 FAIL) in headless sway. Seven new unit tests cover the
  store validation/limits/redaction/0600/corruption, redaction-before-limits
  round trip, control save/list/apply/override/build-from-template/PLAN
  refusal plus template tasks blocked until the plan is done, the
  `/ctl/goal-templates` HTTP route, and CLI/autonomy parsing. After the single
  audit pass, the fixes were applied and the checks rerun: redact secrets
  before store limits (save and load agree), chain template tasks after the
  plan task, show a MISSING pill and keep CLEAR TEMPLATE visible for a stale
  selection, list all templates in both UI rows (no 6-template cutoff), refuse
  a missing/empty `build create --template` value, derive the project from the
  canonical folder, forward `from_slot`, and test the HTTP route. Screenshots
  viewed: `code/goal-template.png` (bottom `GOAL TEMPLATES` row with `USE CODE
  TEMPLATE (2)`, hint, success toast) and `autonomy-mode/visual.png` (GOAL
  TEMPLATES hint line fits at 1280x720, board and buttons still clickable).
- **Not yet verified (GT wave, 2026-12-19):** `cargo clippy` (component not
  installed in the WSL toolchain); the autonomy card with saved template
  buttons was not viewed (only the empty-state row; the CODE row button was
  viewed, and both use the same button widget); template buttons on the
  autonomy card and CODE row were not pointer-clicked (CODE handler driven by
  the dev hook, card via render/control/unit paths); templates are authored
  through the CLI or `/ctl/goal-templates` (no in-card editor); templates are
  local-only with no LAN sync; template task entries are titles only; if a
  template task add fails after the build exists (disk error), the build stays
  and an error naming the build is returned; all AM9 and PD3 unverified items
  above still apply.
- **Verified (PO wave, 2026-12-19, WSL Ubuntu 24.04):** `cargo fmt --check`
  clean; `cargo check` clean; `cargo test --quiet` = 575 passed + 5 ignored
  (main) and 10 passed (helper); `bash -n scripts/e2e.sh` clean; focused
  `autonomy`, `autonomy-mode`, `brain`, and `code` suites pass; full
  `./scripts/e2e.sh all` = `all 30 suites passed in 372.1s` (0 FAIL) in
  headless sway. Five new unit tests cover notification prefs/target, board
  filter matching/snapshot/report matching, report history + cache
  invalidation, adaptive tick state/gap boundaries, and needs-you transitions.
  `autonomy` e2e checks cap-stop `[autonomy] notify:` (exactly one line),
  `task board --project/--build/--history` JSON/text/filtering and missing-value
  errors; `autonomy-mode` checks one NEEDS YOU notify line; `brain` checks the
  `tick gap:` status line. After the single audit pass, the fixes were applied
  and checks rerun: lazy NEEDS YOU arming so night mode does not replay old
  failures, report history filtered before the 200-file scan cap, old-report
  projects/builds offered as UI filter chips, quiet-gap pull-in when active
  work arrives, reset-all NotifyPrefs sync, top-level CLI help update, and a
  `--build` missing-value e2e check.
- **Not yet verified (PO wave, 2026-12-19):** `cargo clippy` (component not
  installed in the WSL toolchain); the new VISUAL filter chips and `OLDER
  REPORTS · 24H+` row are rendered in the `autonomy-mode` screenshot path but
  were not pointer-clicked or visually inspected; the bell panel `visual`
  target and CONFIG `AUTONOMY` switch were not pointer-clicked; `/ctl/task-board`
  filter/history is covered through the CLI/e2e path, not a separate HTTP unit
  test; the report cache assumes temp+rename report writes (an in-place edit
  does not move directory mtime); UI filter chips cap at 4 options per kind;
  remote-only tasks do not shorten the adaptive brain gap; all GT/AM9/PD3
  unverified items above still apply.
- **Verified (NX wave, 2026-12-19, WSL Ubuntu 24.04):** `cargo fmt --check`
  clean; `cargo check` clean; `cargo test --quiet` = 576 passed + 5 ignored
  (main) and 10 passed (helper); `bash -n scripts/e2e.sh` clean; focused
  `autonomy` PASS 8.9s, `autonomy-mode` PASS 8.3s, `brain` PASS 15.4s; full
  `./scripts/e2e.sh all` = `all 30 suites passed in 378.7s` (0 FAIL) in
  headless sway. New/extended unit tests cover merged remote adaptive states
  and the `/ctl/task-board` HTTP route (plus remote `TextCache`); `autonomy`
  e2e checks combined project+build and history-by-build; `autonomy-mode`
  clicks `P · E2E` at (278,510), takes a 1280x720 screenshot viewed to show
  `FILTER` (`ALL`, `P · A2A`, selected `P · E2E`, `B · OLD-SHIP`, `CLEAR
  FILTER`), the filtered board, and `OLDER REPORTS · 24H+` (`OLD-SHIP · OLD
  SHIP · DONE`), then pointer-clicks `ALL`, `B · OLD-SHIP`, `ALL`, `P · E2E`,
  and `CLEAR FILTER` with matching `[autonomy] board filter:` log lines.
- **Not yet verified (NX wave, 2026-12-19):** `cargo clippy` (component not
  installed); the bell panel `visual` target and CONFIG `AUTONOMY` switch were
  not pointer-clicked; the report cache still assumes temp+rename writes; UI
  filter chips cap at 4 options per kind; remote adaptive ticks are unit-tested
  without an e2e `remote_tasks.json` fixture; WB8b live provider spikes, LAN
  mesh/job sync, webview/HTTPS preview, and R5 tag/push/CI/real Windows/macOS
  build remained open at NX time (LAN sync, remote dispatch, hover cards, and
  an external-browser HTTPS option landed in PD4; WB8b harness DONE, live
  checks and R5 remain open); all PO/GT/AM9/PD3 unverified items above still apply.

- **Verified (PD4 wave, 2026-12-19, WSL Ubuntu 24.04):** `cargo fmt --check`
  clean; `cargo check` clean; `cargo test --quiet` = 585 passed + 5 ignored
  (590 total main) and 10 passed (helper); `bash -n scripts/e2e.sh` and `bash
  -n scripts/provider-spikes.sh` clean; focused `link` PASS 7.6s (mesh note
  A->B, remote same-alias visible, own hidden, `mesh sync`, `worker send --pc
  LINK-B kilo` delivered by B's fake Kilo provider, unsigned `/worker-send`
  403), `code` PASS 28.3s (OPEN IN BROWSER HTTP + HTTPS fake-browser clicks),
  `workbench` PASS 15.9s (project hover log + viewed `hover.png`, WORKING row
  hover log, clear log); full `./scripts/e2e.sh all` = `all 30 suites passed
  in 387.3s` (0 FAIL) in headless sway. Screenshots viewed:
  `code/preview.png` (OPEN IN BROWSER button fits beside RELOAD, updated
  hint), `code/preview-https.png` (readable HTTPS error + `Sent to your
  browser` note), and `workbench/wide/hover.png` (HOVER card for alpha-app
  with full path, `W 0 · S 0`, `no git · now · WB-PC`). New/refreshed copies
  in `docs/screenshots/`: `code-preview-1280x720.png` (OPEN IN BROWSER),
  `code-preview-https-1280x720.png`, and `workbench-hover-1280x720.png`. After
  the single audit pass: `worker send` options parse only before the target
  (unit test added), `open_in_browser` reaps the child on a background thread
  and the note says `Sent to your browser` (spawn success only), and the
  harness uses `env -i`, strips control bytes, and states that `--version` is
  not sandboxed; focused `link`, `code`, and `workbench` were rerun after the
  fixes.
- **Not yet verified (PD4 wave, 2026-12-19):** `cargo clippy` (component not
  installed); real provider logins/quotas/terms/pricing/host rules and the
  ignored Studio live review were not run (OpenCode/Kilo versions found,
  Antigravity/Junie/Hermes missing, Freebuff WSL binary lacks `node`); the
  external browser opener was exercised with a fake browser on WSL/Linux only
  (Windows `rundll32` and macOS `open` command builders are unit-tested, real
    launch not run); no embedded webview was added; at PD4 time hovers were
  checked on wide 1280x720 only (narrow 420x800 project hover landed in PD5),
  and `worker status`/cancel and sender-closed mesh send were still local
  (both closed in PD5); R5 tag/push/CI/real Windows/macOS build remain open;
  all earlier unverified items still apply.
- **Verified (PD5 wave, 2026-12-19, WSL Ubuntu 24.04):** `cargo fmt --check`
  clean; `cargo check --quiet` clean; `cargo test --quiet` = 590 passed + 5
  ignored (595 total main) and 10 passed (helper); `bash -n scripts/e2e.sh`
  clean; focused `link` PASS 9.8s (remote status, remote pending cancel,
  unsigned `/worker-list`/`/worker-cancel` 403, offline outbox queue + restart
  + automatic 4 s tick flush + clear) and `workbench` PASS 16.2s (narrow project chip hover log,
  viewed `hover-420x800.png` 420x800, hover clear log; wide hover unchanged);
  full `./scripts/e2e.sh all` = `all 30 suites passed in 387.3s` (0 FAIL).
  Screenshot viewed and copied: `docs/screenshots/workbench-hover-420x800.png`
  (narrow HOVER card for alpha-app with path, `W 0 · S 0`, `no git · now ·
  WB-PC`, chip row still visible above it). `vptr` now reads `VPTR_W`/`VPTR_H`
  output extents with 1280x720 defaults so narrow pointer moves reach exact
  420x800 coordinates. After the single audit pass: `flush_mesh_outbox` marks
  an entry done only when every paired peer acknowledged (a route-less paired
  peer keeps it; unit test covers reachable plus route-less), the outbox uses
  the shared cross-process file lock (`mesh-outbox.lock`) and quarantines
  corrupt JSON on read and write (concurrent-enqueue test), `link` waits for
  the automatic 4 s tick flush instead of calling `mesh sync`, and
  `VPTR_W`/`VPTR_H` are local to `suite_workbench`.
- **Not yet verified (PD5 wave, 2026-12-19):** `cargo clippy` (component not
  installed); live provider login/quota/terms/pricing and hosted live review
  still NOT RUN; remote worker admin is exercised in two-instance WSL e2e only
  (real separate PCs, Windows/macOS peers, and a busy/offline peer during
  admin calls not tested); cancel is covered for a pending job only; outbox
  flush is covered in e2e on restart with one reachable peer, while no-peer,
  dead-route, reachable-plus-route-less-peer, and concurrent enqueue are
  unit-tested only (no three-PC e2e); narrow hover covers one
  project chip at 420x800, not session rows, settled rows, per-slot tooltips,
  or touch; R5 tag/push/CI/real Windows/macOS build remain open; all earlier
  unverified items still apply.

- **Verified (Lightweight + polish wave, 2026-12-19, WSL Ubuntu 24.04):**
  `cargo fmt` clean; `cargo check --quiet` clean; `cargo build --release
  --locked` exit 0 with 0 warnings (binary 47,528,328 -> @BIN@ bytes, @BINPCT@
  smaller, 5m35s build, 4,113,880 KB peak build RSS); `cargo test --quiet` =
  595 passed + 6 ignored (main, 601 total) and 10 helper; focused `studio` e2e
  passed; full `./scripts/e2e.sh all` = `all 30 suites passed in @E2E@`.
  Release `--scan-bench 400` medians (5 alternating runs for timings, 3 for
  RSS): cold 41.99 -> 39.00 ms, warm 2.53 -> 2.43 ms, one-chat change 4.19 ->
  4.10 ms, live refresh 3.55 -> 3.65 ms (noise); peak RSS 18,028 -> 13,696 KB
  (-24%). Fresh studio screenshots viewed: 420x800 and 1366x800 Freebuff
  center; the narrow handoff card actions wrap on their own row, id/from text
  is clamped, the helper note is short and fully visible, and the duplicate
  bottom Ask button is gone (top ASK HOSTED chip remains); wide keeps the full
  note and header Ask button. Copies: `docs/screenshots/freebuff-narrow.png`
  and `freebuff-wide.png`. After the single audit pass: @AUDIT@.
- **Not yet verified (Lightweight + polish wave, 2026-12-19):** running-app
  RSS and real-profile memory were not sampled (only the synthetic 400-chat
  release scan-bench); the benchmark includes process overhead and timings
  varied; the 400-chat fixture has no desktop threads; no timing benchmark was
  run for the `TextCache` changes in worker jobs/handoffs; button hover states
  were not captured in a pointer-hover screenshot; fat-LTO release build time
  was measured once (5m35s) and no startup/frame-rate comparison was taken;
  no Windows/macOS release build was run; `cargo clippy` is not installed; live
  provider login/quota/terms/pricing, hosted live review, and the R5 release
  gate remain open; all earlier unverified items still apply.

## Source map

| Area | Files | Notes |
| --- | --- | --- |
| Windows port + ProjMap (K wave) | `src/platform.rs`, `src/project/`, `src/pty_session/`, `src/config/`, `src/desktop.rs`, `src/notify.rs`, `src/history/`, `src/checks.rs`, `src/control/`, `src/app/`, `src/widgets.rs`, `src/night.rs`, `scripts/smoke-windows.ps1`, `projmap-win/README.md` | Windows path prefix, shell pick, CLI candidates + `cli_invocation`, ProjMap discovery/tasklist/focus/spawn, taskkill, balloon notify, external CLI detection, night sleep inhibit, npm installer, doctor, helper wrapper, fonts, headless smoke (see WINDOWS-PORT.md §8) |
| Native tool loop + computer bridge (K7, VISION-1) | `src/toolcall/` (`mod.rs`, `tools.rs`, `tests.rs`), `src/computer/` (`mod.rs`, `types.rs`, `encoding.rs`, `caps.rs`, `windows.rs`, `screenshot.rs`, `input.rs`, `tests.rs`), `hosted/tool_agent.mjs`, `hosted/tool_agent.test.mjs`, `src/msg_cli/tool.rs`, `docs/NATIVE-TOOLS.md` | OpenAI-compatible tool loop with 9 tools, path sandbox, opt-in gates, caps, zero-price Kilo gateway or BYOK, Node helper; `buffdeck-msg tool|computer`; screenshot images attached for vision models (newest 2, 2 MB, Windows PowerShell downscale for larger PNGs) with free-catalog vision check; a free model with no image input is refused once a screenshot is attached; BYOK passes images through |
| Workflow presets + routing (K8) | `src/providers/`, `src/config/`, `src/views_accounts.rs`, `src/worker_queue.rs`, `src/autonomy/`, `src/brain/`, `src/control/`, `src/app/`, `src/phone.rs`, `src/views_workbench/`, `src/msg_cli/`, `docs/WORKFLOW-PRESETS.md` | `WorkflowPreset`, `ProviderCaps`, preset role orders, same-account warning rules, CONFIG WORKFLOW pills, preset-aware worker/fan-out routing, `buffdeck-msg workflow status|set`, Windows env isolation |
| Flowkit video completion (K6) | `flowkit/skills/improve-architecture/SKILL.md`, `flowkit/templates/ARCH-REVIEW.md`, `flowkit/templates/PR.md`, `flowkit/flow.py`, `flowkit/test_flow.py`, `src/flowkit.rs`, `src/actions.rs`, `src/views_workbench/`, `docs/WORKFLOW.md` | 10th step `arch` / `flow-arch`, deep-modules skill + daily PR loop, PR evidence + merge danger, context hygiene, 23 kit files |
| Cost policy + Studio caps (K11) | `src/effort.rs`, `src/studio.rs`, `hosted/providers.mjs`, `hosted/providers.test.mjs`, `docs/COST.md`, `docs/USING-PROVIDERS.md` | Effort policy wording (medium default/exploration, high deep tasks: research, debugging, performance, verification, max/ultra reserved), cross-platform Node lookup, history trim + 2048/3072 token caps, `trimMessages`/`tokenCap` |
| Hosted Studio (WB10, ASK helper since WB11) | `src/studio.rs`, `src/views_studio.rs`, `src/studio/builds.rs` | Hosted agent roster, zero-price helper runner (Node 22+), `studio.sqlite3` history, build queue, helper panel/roster UI, `buffdeck-msg ask-free`; opens only under ASK |
| Computer-use handoffs (WB12) | `src/handoff.rs`, `src/views_workbench/`, `src/views_studio.rs`, `src/msg_cli/`, `docs/COMPUTER-USE.md` | Durable `handoffs.json` queue for Freebuff; ASK reply button, `buffdeck-msg handoff`, phone `handoff`; Freebuff center rows with Use in Freebuff → VISUAL → CHAT composer, human presses Enter |
| Phone forced command + iPhone setup | `src/phone.rs`, `src/msg_cli/`, `scripts/iphone-ssh-setup.sh`, `docs/IPHONE.md` | `buffdeck-msg phone` parses `SSH_ORIGINAL_COMMAND` as data; only `help`, `status`, `send`, `cancel`, `handoff`; setup script installs one restricted key line |
| Hosted web workbench | `hosted/index.html`, `hosted/app.mjs`, `hosted/style.css`, `hosted/providers.mjs`, `hosted/providers.test.mjs`, `hosted/manifest.webmanifest`, icons | Browser helper chat over Kilo AI Gateway / AI Horde with zero-price check; Node tests; add to iPhone Home Screen |
| Autonomy limits (AM6, PD2) | `src/autonomy/`, `src/config/`, `src/brain/`, `src/views_autonomy/`, `src/msg_cli/`, `src/control/` | `autonomy_max_parallel` 1–4 / `autonomy_daily_cap` 1–999, 0600 `autonomy_limits.json` local-day ledger, cap checks in auto-dispatch + RUN NOW/DISPATCH NEXT, `limits stop:` log, status `limits:` + blockers, `autonomy limits` CLI, VISUAL LIMITS card |
| Local-only CODE preview (DP6, PD3) | `src/preview/`, `src/views_code/`, `src/app/` | Loopback URL validation, raw HTTP GET with one overall 1.5 s deadline, byte/header caps, loopback-only redirects, 3xx without Location refused, local file reads with 512 KiB truncation and symlink/skip-folder refusal, HTML-to-text, candidates, PREVIEW tab (`codepreview`, RELOAD, status/error), dev hook |
| Per-turn snapshots and UNDO TURN (DP7, PD3) | `src/snapshots/`, `src/views_chat/`, `src/app/` | Capped git-listed baseline under `<home>/turn_snapshots/` (200 files / 2 MiB per file / 20 MiB stored baseline+results / 20 snapshots / 10,000 paths / 200 changed / 400 skipped, 0600), all baseline paths recorded, size-checked result-match inverse restore, skip rules, mid-turn follow-ups keep the active baseline, TURN SNAPSHOT panel + `chat-undo-turn`, dev hook |
| Goal → project (AM10, PD3) | `src/project/`, `src/autonomy/`, `src/control/`, `src/msg_cli/`, `src/views_autonomy/` | `prepare_goal_project`/`rollback_created_project` (root parent/symlink checks), `/ctl/autonomy` `goal`, `autonomy goal <name> --idea`, single-flight goal lock, VISUAL `GOAL → PROJECT` row, build + pending plan task |
| Goal templates (AM-B1, DP-B5, GT) | `src/goal_templates.rs`, `src/control/`, `src/msg_cli/`, `src/autonomy/`, `src/views_autonomy/`, `src/views_code/`, `src/app/` | 0600 local `goal_templates.json` (50 templates, 12 tasks x 120 chars, redaction, atomic), `goal template list|save|rm` CLI, `/ctl/goal-templates`, `/ctl/autonomy` + `build create` `--template`, pending build tasks with `goal-template:<id>:<build>:<n>` source, VISUAL and CODE `GOAL TEMPLATES` rows, `BUFFDECK_DEV_CODE_GOAL_TEMPLATE` hook, parsed-list `TextCache` |
| Autonomy polish (AM-B2, AM-B3, AM-B4, PO) | `src/notify.rs`, `src/config/`, `src/app/`, `src/views_settings/`, `src/autonomy/`, `src/brain/`, `src/build/`, `src/control/`, `src/msg_cli/`, `src/views_autonomy/` | `EventKind::Autonomy` + `notify_autonomy` + generic cap-stop/NEEDS YOU notices with lazy arming and `visual` bell target; `BrainTickState`/`adaptive_interval_ms` gap (quiet 4x/4 h, verifying half/100 ms) + `tick_state`/`tick_gap_ms`; `BoardFilter` + filtered snapshot + `/ctl/task-board` + `task board --project/--build/--history`; head-only `ReportSummary`/`report_history` from `<home>/builds/*.md` with directory-mtime cache; VISUAL `FILTER` chips + `OLDER REPORTS · 24H+` row; NX: merged local+remote adaptive state,   `handle_task_board_http` route + test, chip clicks + filter log, remote `TextCache` |
| Safe CODE editing (DP-B2, PD2) | `src/code/`, `src/views_code/`, `src/views_common.rs`, `src/app/` | `EditSnapshot`, `load_edit`/`save_edit`/`create_file` (200 KiB UTF-8 regular files, snapshot refusal, atomic, safe paths), `multi_input_box` editor, FILES EDIT/SAVE/CANCEL/RELOAD/NEW FILE, dev hook |
| Shortcut remapping (DP-B3, PD2) | `src/keymap.rs`, `src/actions.rs`, `src/app/`, `src/views_settings/` | 0600 `keymap.json`, canonical combos, sanitize/conflict checks, effective-key lookup and shortcut rows, CONFIG REMAP/RESET/RESET ALL capture UI, dev hooks |
| Launcher polish (DP-B4, PD2) | `src/workbench/`, `src/views_deck/`, `src/views_overview/` | `ProjectBadge`/`recent_projects`/`chat_project_folder`, DECK RECENT PROJECTS with branch + WT pill + CODE, CODE buttons on chat rows and VISUAL cards |
| Provider contract, caps, launch decisions | `src/providers/` (`mod.rs`, `consts.rs`, `ids.rs`, `presets.rs`, `caps.rs`, `slots.rs`, `launch.rs`, `tests.rs`) | `ProviderId`, `ProviderSlot`, limits, aliases, role targets, warnings, `LaunchContext`, `find_on_path`, isolated XDG env |
| Provider adapters | `src/providers/{freebuff,opencode,kilo,antigravity,junie,byok,hermes_acp}.rs` | Pure detection + `LaunchDecision`; never reads credentials; no network |
| Agent mesh | `src/agent_mesh.rs` | Alias/topic validation, send/inbox/wait/roster, cursors, formatting, `unread_count` (peek-only, no cursor move); PD5 offline outbox `mesh-outbox.json` (0600 atomic, max 100, dedupe, corrupt quarantine, enqueue/pending/remove/clear) |
| Mesh CLI + bus bridge | `src/msg_cli/`, `src/control/` | `buffdeck-msg mesh ...`; `/ctl/bus-post` accepts `from_agent`; sender-closed `mesh send` queues outbox; `handle_bus_pull` flushes outbox via shared `push_bus_event` before pull; `/ctl/worker-list` and `/ctl/worker-cancel` optional peer proxy; signed fleet `/worker-list`, `/worker-cancel` (30/min admin, newest 20 jobs) |
| Durable drafts | `src/drafts.rs` | Atomic JSON + `.bak` + flushed journal; `recover`, `save_draft`, `clear_draft` |
| Workbench model | `src/workbench/` (`mod.rs`, `groups.rs`, `hover.rs`, `projects.rs`, `tests.rs`) | Project groups with Working/Settled lists, `matches` search, provider rows, `WbView`, Freebuff gate helper; `ProjectDetails`/`project_details` (`branch · age · computer`) |
| Workbench UI | `src/views_workbench/` | Freebuff center pane, hosted ASK helper pane (`hosted_open`), sidebar FREEBUFF block + PROVIDERS rows, grouped/collapsible/searchable sidebar, selected-project details line, `MESH n` unread pill (sidebar + Freebuff header, `wb_poll` 2 s refresh), NEW/ASK/MAP, Chat/Code switch, built-in provider PTY, `wb_auto_start_provider`, `deliver_worker_jobs`, `wbprompt` composer, narrow switch; wide and narrow 420x800 project/session hover cards via `wb_hover_card_el` |
| Provider worker queue | `src/worker_queue.rs` | Durable `worker_jobs.json` queue, target validation/resolution, finish/cancel/clear, `plan_tick` parallel scheduling, tests; `buffdeck-msg worker` CLI in `msg_cli.rs` |
| MCP server manager (DP10) | `src/mcp.rs`, `src/views_code/`, `src/app/` (`INPUT_IDS`) | CODE → MCP tab: project `.agents/mcp.json` + read-only user `mcp.json`, env names only, confirmed add/remove, path guards |
| Autonomy digest (AM8) | `src/autonomy/`, `src/views_autonomy/`, `src/msg_cli/` | `AUTONOMY.md` in `<home>/brain/` on STOP; `digest:` in status; `DIGEST:` on the card |
| Multi-PC task board (AM9) | `src/autonomy/`, `src/control/`, `src/views_autonomy/`, `src/fleet.rs`, `src/msg_cli/`, `docs/CROSS-PC-TASKS.md` | `TaskBoardEvent`/`RemoteTask` on bus topic `task-board`, 0600 `remote_tasks.json` + `task_board_published.json`, duplicate/stale/conflict/one-home/tombstone rules, merged board columns with home/remote/worker, local + remote `CLAIMS` row, `task board [--json]`, signed `/task-assign` (agent trust, 10/min, audit), merged `/ctl/task-board` |
| Packaging (DP12) | `scripts/package.sh`, `docs/PACKAGING.md`, `.github/workflows/*.yml` | Linux tar.gz + optional `.deb` + Windows zip; CI package artifacts; release staging |
| PLAN/BUILD guard (DP8) | `src/plan.rs`, `src/views_chat/`, `src/views_deck/`, `src/control/`, `src/app/` | `PlanUi`, `wrap_prompt` read-only prefix, composer MODE row, DECK PLAN state, atomic control plan gate; send-time wrap in composer, DECK MESSAGE, and queue drain; close clears mode; `refresh_plan_gate` follows the visible chat |
| Embedded shell terminal (DP11) | `src/views_terminal/` (`mod` root, `model.rs`, `actions.rs`, `tick.rs`, `render.rs`, `tests.rs`), `src/pty_session/`, `src/views_code/`, `src/app/` | CODE → TERMINAL tab, `ShellTabs` cap 4 / LRU unattached eviction, `TermView`, `spawn_shell`/`pick_shell`, shell stop on shutdown/workspace clear; `scroll_offset_after` (DECK scroll direction), `code_term_sync_size` on shell select/reuse, `encode_key` unit test |
| Auto-recovery (AM7) | `src/autonomy/`, `src/autopilot/`, `src/build/`, `src/brain/`, `src/views_autonomy/` | `<home>/recovery.json` daily cap, `recover_failed_task` + `recovery` note, `reopen_recovered`, failed-finalize and stale-lease hooks, RECOVERED pill; `release_recovery` on failed reopen, corrupt-file quarantine |
| Workbench polish (RD-W4) | `src/workbench/`, `src/views_workbench/`, `src/agent_mesh.rs` | `ProjectDetails` selected-project line computed in `wb_poll` (selection change, then every 2 s) and cached in `WorkbenchUi.details`, `unread_count` + `wb_poll` 2 s refresh, `MESH n` pill |
| E2E fake provider | `scripts/fake-provider` | Fake official CLI for e2e (`START`/`INPUT` log lines, pidfile); used by `providers`/`workbench` suites |
| Accounts UI | `src/views_accounts.rs`, `src/views_settings/` | Providers & Fair Use card, 8-slot toggles, ack toggles |
| App wiring | `src/app/`, `src/actions.rs`, `src/ui_state.rs`, `src/main.rs` | `Nav::Workbench`, 50 actions/11 screens, draft autosave/restore, slot editing, guards, spawn gates, `mod computer`/`mod toolcall` |
| Freebuff limits | `src/config/`, `src/account_limits/`, `src/night/`, `src/brain/`, `src/autonomy/` | Hard cap 1 CLI + 1 Desktop; 6 h night max; opt-in automation gates |
| PTY | `src/pty_session/` | `spawn_program`, `spawn_with_cmd`, `spawn_shell`/`pick_shell`/`user_shell` (CODE terminal), `BUFFDECK_AGENT` env |

## 8-slot model

| Index | Provider | Alias | Role | Default | Launch behavior |
| --- | --- | --- | --- | --- | --- |
| 0 | Freebuff CLI | `freebuff` | Heavy | Enabled | Existing official PTY flow; requires `freebuff_ack`; human-started only by default |
| 1 | Freebuff Desktop | `desktop` | Monitor | Off | Read-only monitor; never spawns by BuffDeck; 2 Desktop accounts never allowed |
| 2 | OpenCode | `opencode` | Support | Off until configured | Official `opencode` binary; isolated XDG dirs; `BUFFDECK_AGENT=opencode` |
| 3 | Kilo Code | `kilo` | Heavy | Off until configured | `kilo`/`kilocode`; isolated dirs |
| 4 | Antigravity CLI | `antigravity` | Heavy | Off until configured | `antigravity`/`antigravity-cli`/`agy`; isolated dirs |
| 5 | Junie Lite | `luna` | Support | Off until configured | `junie`; isolated dirs; Lite/Luna offer caveat |
| 6 | Local / BYOK | `local` | Support | Off until configured | User command or local endpoint; BuffDeck stores no keys |
| 7 | Reserved | `reserved` | Parked | Off | Disabled; never launches |

- `normalize_slots` repairs/migrates-keeps 8 slots, maps legacy Freebuff
  profiles to slot 0 and holds extra credentials without deleting them.
- Non-Freebuff providers: max 1 slot per PC (`NON_FREEBUFF_SLOT_CAP = 1`).
- Freebuff: hard `MAX_FREEBUFF_CLI = 1`, `MAX_FREEBUFF_DESKTOP = 1`,
  `MAX_FREEBUFF_ACCOUNTS = 2`; `MAX_ENABLED_ACCOUNTS = 1`; default enabled
  accounts `[true, false, false, false]`.

## Freebuff safety flow

1. **Fair-use ack** (`settings.freebuff_ack`, default false): required before
   Freebuff launch/sign-in and before enabling risky automation.
2. **Automation ack** (`settings.freebuff_automation_ack`, default false):
   required together with `freebuff_ack` for `autonomy`, `brain_set_away`,
   `night_set`, `tick_auto_dispatch`, `deliver_prompt_queues`,
   `deliver_injections`. `sanitize_account_settings` forces
   `auto_dispatch = false` unless both are true.
3. **Simultaneous 1 CLI + 1 Desktop:** allowed at the hard cap. Same account on
   both is fine and shows no warning; different accounts on each platform show
   `ACCOUNT_MISMATCH_WARNING` (2026-12-21). Turning the Desktop monitor on is
   off by default.
4. **2 Desktop accounts:** CAP EXCEEDED warning; launch/promote refused; user
   must sign out inside Freebuff Desktop; BuffDeck never edits Desktop files.
5. **Night mode max 6 hours** (`NIGHT_MAX_MS = 6 * 60 * 60 * 1000`).
6. **Worker queue:** refuses Freebuff, Desktop, Reserved and broadcast targets
   before launching or typing; role targets use `target_for_role(..., false)`
   so Freebuff is never picked. Non-Freebuff worker jobs do not need Freebuff
   acks and never start Freebuff.
7. **Mesh/Freebuff:** mesh notes are bus files only and never auto-inject
   prompts into Freebuff. Freebuff tabs post with `from_slot`; provider tabs
   post with `from_agent` from `BUFFDECK_AGENT`.

## Agent mesh protocol

- Bus topics: `agent.<alias>` (direct) and `agent.all` (broadcast).
- Valid aliases: the 8 provider aliases plus `all` where allowed; sender comes
  from `BUFFDECK_AGENT` or `mesh send` fallback/user.
- Cursors: `<buffdeck-home>/mesh-cursors.json` (per alias, last seen `seq`).
- Commands (work with no running app):
  - `buffdeck-msg mesh list`
  - `buffdeck-msg mesh whoami`
  - `buffdeck-msg mesh send <to|all> <text>`
  - `buffdeck-msg mesh inbox [--peek]`
  - `buffdeck-msg mesh wait [--timeout N]`
  - `buffdeck-msg mesh status`
- Inbox excludes this PC's own messages (including its own broadcasts); remote posts from another PC with the same alias stay visible.
- Direct notes and broadcasts are delivered by seq; no replay after cursor
  advance; `--peek` does not move the cursor.
- Zero tokens, zero API calls, zero extra service cost; suitable for handoffs
  like "tests pass" or "step 1 done" without user clutter.
- With BuffDeck running, `buffdeck-msg mesh send` uses the app endpoint so
  the note is pushed to paired LAN peers over signed `/bus`; the app pulls
  peer bus events every 4 s (background task-board sync) and
  `buffdeck-msg mesh sync [<peer>]` pulls on demand. Remote notes from another
  PC show even when they use the reader's alias; only this PC's own notes are
  hidden. If the sender's app is closed, the note is stored in the 0600
  `mesh-outbox.json` outbox (max 100, duplicate event ids replace earlier
  entries, corrupt quarantine on read/write, cross-process `mesh-outbox.lock`);
  the next running app flushes it before bus pull, removes an entry only when
  every paired peer accepts it, and keeps it when no peer is reachable, a
  paired peer has no route, or a push fails. Notes remain passive bus data and
  never inject prompts.
- Provider PTY tabs set `BUFFDECK_AGENT`; `send` refuses `desktop`/`reserved`,
  and Freebuff notes stay passive (never auto-injected).

## Durable drafts

- File: `<buffdeck-home>/drafts.json`, mode 0600; backup `drafts.json.bak`;
  journal `drafts.journal` appended and flushed on each save.
- Recovery order: main JSON → backup → journal; a failed/corrupt main file is
  rewritten from recovered data at startup.
- Limit: 100,000 chars per draft, 160 drafts; journal folds at 512 KB.
- Saves are coalesced for 250 ms in `AppView` (`autosave_draft` marks pending;
  `flush_drafts` runs in `tick()` and `shutdown()`). `clear_input_sent`
  cancels any pending save before clearing the draft. `.bak` is only replaced
  when the previous main file parses.
- Autosaved inputs: `wbprompt`, `chat`, `queue`, `msg`, `msgq`, `msgnewtext`,
  `fleetprompt`, `taskadd`, `a2asubject`, `a2atext`, `a2areply`,
  `newprojname`, `newprojidea`, `braintell`, `tpltext`.
- Cleared only on successful send (`clear_input_sent` / workbench submit /
  chat success). Copy/templates do not clear a draft.
- Multiline paste is preserved for draft inputs.

## UI surface and Astra 6.3 notes

- `Nav`: Workbench, Deck, Code, Fleet, Agents, History, Config, Stats,
  Messages, Prompts, Visual Overview (11 screens; 40 registered actions).
- Default screen is stored in `ui_state` as `"workbench"`.
- WORKBENCH (actual today): left sidebar lists project folders with
  Working/Settled session groups, counts, collapse/expand, selected-project
  path + W/S counts, `wbsearch` search, NEW, ASK, MAP, and click-to-open
  (`group_projects`/`WbGroup` in `workbench.rs`); provider sessions and
  Freebuff tabs are grouped under their cwd folder. Main pane is Chat
  (Freebuff center by default, hosted helper under ASK, or a live provider
  terminal) or Code (existing CODE workspace); sidebar FREEBUFF block,
  PROVIDERS rows for enabled/running non-Freebuff slots (non-Freebuff slots
  default OFF) with a pending worker job pill, built-in provider PTY with
  STOP/RELAUNCH, and `wbprompt`. At <980 px the sidebar is replaced by a
  compact PROJECTS strip (search, MAP, clickable project chips) plus a
  FREEBUFF / ASK HOSTED switch and provider chips (roster only under ASK), and
  terminal controls wrap. Hovering a project or session row shows the
  `wb-hover-card` overlay (full title, path/project, W/S counts, status, and
  branch · age · computer); selected-project path + W/S counts stay visible
  without hover.
- The Providers & Fair Use card lives in CONFIG and shows: fair-use text, ack
  button, CLI/Desktop counters, simultaneous warning, CAP EXCEEDED when 2
  Desktop emails, automation opt-in, 8 slot rows with ON/OFF toggles, primary
  role targets, and Hermes-disabled note.
- Stable names to preserve in a future UI rewrite: `INPUT_IDS` (`wbsearch`,
  `wbprompt`, `slot0..slot7`), action ids (e.g. `go-workbench`), `Nav`
  variants, and the pure model functions above. Rendering is isolated in
  `views_*.rs`.

## Verified / not verified (K wave at close, 2026-12-20; see the PW wave block below for the follow-up run)

- **Verified (Windows, final tree after W2 integration):** `cargo check
  --all-targets` exit 0 (only 2 pre-existing `snapshots.rs` unused-`path`
  warnings); `cargo test --bin buffdeck` = 661 passed, 0 failed, 7 ignored
  (exit 0); `cargo build --bin buffdeck` exit 0;
  `powershell.exe -NoProfile -ExecutionPolicy Bypass -File
  scripts/smoke-windows.ps1` = 9 passed, 0 failed (exit 0);
  `cargo test --manifest-path projmap-win/Cargo.toml` = 29 passed, 0 failed;
  `python flowkit/test_flow.py` = 31 OK; `node --test
  hosted/tool_agent.test.mjs` = 7 pass; `node --test
  hosted/providers.test.mjs` = 6 pass. CLI smoke with temp home:
  `buffdeck.exe msg workflow status|set`, `msg tool list` (9 tools), `msg
  computer status` (windows/powershell/screenshot yes/input yes), `msg tool run`
  with no task exit 1 + usage. WSL e2e after W1: `./scripts/e2e.sh flow` PASS
  8.4 s (6 checks).
- **Not yet verified (K wave, 2026-12-20):** Windows GUI not viewed by eye
  (WORKBENCH, CODE terminal tab, CONFIG workflow pills, ARCH button, fonts);
  real ProjMap launch/focus; real notification, `taskkill`, live external CLI
  detection; real `npm install -g freebuff` from the install button; real
  ConPTY shell tab; night sleep-inhibit effect on power state; live model call
  through the native tool loop (embedded Node runner not run end-to-end); real
  screenshot/mouse/keyboard input; WSL `./scripts/e2e.sh all` (31 suites) re-run
  after W2 is recorded by the integrator in TASKS.md (K0); one audit pass
  pending. Backlog: tray icon/native toasts, multimodal screenshot reading,
  Open Interpreter slot, real architecture refactors from `flow-arch`.

## Verified / not verified (BR wave, 2026-12-20)

- **Verified (final tree):** `cargo fmt --check` exit 0; `cargo check
  --all-targets` exit 0 zero warnings; `cargo clippy --all-targets -- -D
  warnings` exit 0 on Windows and in WSL; `cargo test --bin buffdeck` 671
  passed, 0 failed, 7 ignored in 2 clean full runs in a row; `cargo build --bin
  buffdeck` exit 0; `scripts/smoke-windows.ps1 -Exe` 13 passed, 0 failed, 0
  skipped; WSL `./scripts/e2e.sh all`: **all 31 suites passed in 400.1 s**
  (RC=0). Test counts and comment lines kept for all five modules (0 comment
  lines missing); earlier full runs in the wave hit timing flakes (`autopilot`,
  `clicks`, `scale`, `workbench` hover; each passed alone) before the polish.
  Audit fix: `src/history/` helpers narrowed to `pub(super)` (old public API
  only); WSL clippy exit 0, unix history test PASS, `clicks` PASS 36.5 s, full
  suite 671/0/7 again after the fix.
- **Not verified (BR wave):** Windows GUI visual check, real desktop input,
  live model calls, a real shown toast, a real GitHub Actions run.

## Verified / not verified (AR wave, 2026-12-20)

- **Verified (final tree):** `cargo fmt --check` exit 0; `cargo check
  --all-targets` exit 0 zero warnings; `cargo clippy --all-targets -- -D
  warnings` exit 0 on Windows and in WSL; `cargo test --bin buffdeck` 671
  passed, 0 failed, 7 ignored, 3 clean full runs in a row (671/0/7 each);
  `concurrent_reads_stay_consistent` 0 failures in 30 runs; `cargo build --bin
  buffdeck` exit 0; `scripts/smoke-windows.ps1 -Exe` 13 passed, 0 failed, 0
  skipped; WSL `./scripts/e2e.sh all`: **all 31 suites passed in 429.9 s**
  (RC=0). Test names and counts kept: `control::tests` 54,
  `desktop_pane::tests` 32, `app` 9, `views_workbench::flow_action_tests` 3. Audit fix: restored 25
  doc-comment blocks (59 lines) in `src/views_workbench/` dropped by its
  split; stale README flake notes fixed; full suite 671/0/7 again after.
- **Not verified (AR wave):** Windows GUI visual check, real desktop input,
  live model calls, a real shown toast, a real GitHub Actions run.

## Verified / not verified (RF wave, 2026-12-20)

- **Verified (final tree):** `cargo fmt --check` exit 0; `cargo check
  --all-targets` exit 0 zero warnings; `cargo clippy --all-targets -- -D
  warnings` exit 0 on Windows and in WSL; `cargo test --bin buffdeck` 671
  passed, 0 failed, 7 ignored (678 total); `cargo build --bin buffdeck` exit 0;
  `scripts/smoke-windows.ps1 -Exe` 13 passed, 0 failed, 0 skipped; WSL `cargo
  check --all-targets` exit 0. WSL e2e after the RF wave and its polish pass:
  **`./scripts/e2e.sh all` = all 31 suites passed in 400.5 s** (RC=0); `ui`
  PASS (53.5 s, 53.7 s, 53.6 s, 53.9 s), `clicks` PASS (42.5 s, 42.1 s,
  42.0 s, 40.0 s), `scale` PASS (12.6 s, 12.5 s, 12.3 s), `code` PASS
  (28.7 s). Two earlier full runs after the RF changes each had one timing
  flake (`code` diff-view click at 428.1 s, then `ui` blank `visual` frame at
  405.5 s; each passed alone right after). Polish edits in `scripts/e2e.sh`:
  `suite_clicks` MORE->STATS loop checks the rail capture each round (re-opens
  MORE only when closed, otherwise clicks STATS; `wait_ui_screen stats 4`),
  `suite_code` OPEN IN BROWSER HTTP/HTTPS clicks retry up to 3 times,
  `suite_ui` kills the old sway before a retry. One pre-existing test fixed:
  `src/control/tests.rs` (`control::tests::autonomy_commands_queue_and_status_round_trip`)
  takes `lock_env()` + a temp `BUFFDECK_HOME` (before, `Control::start()`
  wrote `ctl.env`/`bin/buffdeck-msg` into the real home or another test's
  temp home and flaked `agent_mesh`/`report_history`); after the fix `cargo
  test --bin buffdeck` passed 3 times in a row (671/0/7 each) and the real
  `ctl.env` was unchanged.
- **Not verified (RF wave):** Windows GUI visual check, real desktop input,
  live model calls, a real shown toast, a real GitHub Actions run; DECK and
  CONFIG rendering was covered only by the headless WSL e2e suites.

## Verified / not verified (PW wave, 2026-12-20)

- **Verified (Windows, PW wave final tree):** `cargo fmt --check` exit 0;
  `cargo clippy --all-targets -- -D warnings` exit 0 (the 48 warnings seen at
  wave start are all fixed); `cargo check --all-targets` exit 0 with zero
  warnings; `cargo test --bin buffdeck` = 669 passed, 1 failed (pre-existing
  timing-flaky `build::tests::report_history_lists_old_finished_builds_and_cache_sees_new_files`,
  passes alone; final full run after audit fixes: 671 passed, 0 failed, 678 total), 7 ignored; `cargo build --bin buffdeck` exit 0;
  `scripts/smoke-windows.ps1` = 13 passed, 0 failed, 0 skipped on PowerShell
  5.1 and 7; `python flowkit/test_flow.py` = 31 OK; `node --test
  hosted/providers.test.mjs` = 6 pass; `node --test
  hosted/tool_agent.test.mjs` = 9 pass; `notify::` 6 (includes the real hidden
  PowerShell toast dry-run test), `workbench::` 13, `toolcall::` 13 pass;
  headless toast dry run: PowerShell 5.1 `toast-ok`, pwsh 7
  `toast-fail:Unable to find type ...`; WSL `cargo check --all-targets` zero
  warnings and WSL `cargo clippy --all-targets -- -D warnings` exit 0; WSL
  `./scripts/e2e.sh all`: clean run after the audit fixes 30/31 passed in
  412.8s (only `ui` failed at the PLAN-mode build-write check and passed alone
  right after, 53.9s; `workbench` passed with the new wide and narrow provider
  hover checks; the pre-audit run passed 31/31 in 403.7s; a run under a
  concurrent Windows rebuild gave 26/31 and all five passed alone). Earlier
  full runs in this wave were timing-flaky (4-5 suites,
  each passed alone; `report_history` and once `concurrent_reads_stay_consistent`
  flaked in full Windows runs), so `take_shot` retries a blank frame and
  `autopilot` retries `task next` before the first scan; the `clicks`
  brain-dialog CLOSE point was fixed to (920, 566). Audit fixes: narrow
  provider chips + bottom-anchored card, `wb_provider_row` helper,
  `BD_NOTIFY_DRY` cleared, hex guard, hidden PowerShell dry-run test.
- **Not verified (PW wave):** a real shown toast or balloon; a GitHub Actions
  run (the YAML was parsed with PyYAML only); the Windows GUI was not viewed;
  the wide-sidebar provider hover card was checked by log lines only (the
  narrow `hover-prov-420x800.png` was viewed).

## Verified / not verified (Windows windowed e2e, 2026-12-21)

- **Changed:** new `scripts/e2e-windows.ps1` (PowerShell 5.1/7) launches the
  real debug `buffdeck.exe` window with temp `BUFFDECK_HOME`,
  `BUFFDECK_DESKTOP_HOME` and `HOME`, on CODE with the CODE TERMINAL hook
  (`BUFFDECK_DEV_NAV=code`, `BUFFDECK_DEV_START=none`,
  `BUFFDECK_DEV_CODE_TERM=1`, `BUFFDECK_DEV_CODE_TERM_CMD="echo shell-ok &
  exit"`) and `BUFFDECK_PROJMAP_BIN` pointing at `projmap-win`'s debug exe.
  11 checks: exe-exists, projmap-exe, window (visible `BuffDeck` window
  1116x739), lock-file (`instance.lock` holds the app PID + `starting (pid N)`
  log), ctl-route (`msg targets` answered by the running app), temp-home
  (`instance.lock`, `ctl.env`, `logs/buffdeck.log` under the temp home),
  single-instance (second launch exit 0 in 0.1 s, prints and logs `BuffDeck is
  already running (pid N)`, first window stays, lock kept), code-terminal
  (`shell tab 1 started ... in <temp project>`; screen text shows `Microsoft
  Windows [Version 10.0.26300.10251] ... project>echo shell-ok & exit` then
  `shell-ok`; `dev shell evidence: exit=Some(0) saw_shell_ok=true tab=1`;
  `shell tab 1 exited with code Some(0)`), projmap-launch (`msg projmap` ->
  `Opened ProjMap.`, `projmap.exe` pid, visible `ProjMap` window 1256x899),
  projmap-focus (second `msg projmap` -> `ProjMap is already open.`, one
  projmap.exe), shutdown (WM_CLOSE -> exit 0 in 0.3 s, log has `BuffDeck
  shutting down` + `BuffDeck stopped`, `instance.lock` and `ctl.env` removed,
  `ui_state.json` saved window 1100x700). Debug build from HEAD `dee4c23`
  (`cargo build --bin buffdeck` exit 0). PowerShell 5.1: 11 passed, 0 failed,
  0 skipped, exit 0. PowerShell 7 (`pwsh`, default exe path): 11 passed, 0
  failed, 0 skipped, exit 0. No leftover buffdeck/projmap process or temp
  folder after either run. Audit fix: `USERPROFILE`, `APPDATA`, `LOCALAPPDATA` and
  `FREEBUFF_DESKTOP_STATE_PATH` now point under the temp root (before this,
  `projmap-win` could read the real Freebuff Desktop state from the user
  profile); `projmap-focus` requires exactly `ProjMap is already open.`;
  `shutdown` requires `ui_state.json` to be rewritten, not just parseable; temp
  setup sits inside the `try` block; cleanup kills the app process tree. Rerun
  on the final script: PowerShell 5.1 11 passed, 0 failed, 0 skipped, exit 0
  (shutdown 0.5 s); PowerShell 7 11 passed, 0 failed, 0 skipped, exit 0
  (shutdown 0.4 s); no leftover processes or temp folders.
- **Not verified:** mouse/keyboard clicks on the window, pixel screenshots or
  a look at the screens by eye, ProjMap launch through the GUI MAP button (the
  control route calls the same `project::open_projmap`), a real Freebuff CLI
  or live model call, tray icon, real toast, GitHub Actions Windows job.

## Verified / not verified (Windows tray icon option, 2026-12-21)

- **Changed:** `Settings.notify_tray` (default off) + CONFIG → NOTIFICATIONS →
  TRAY ICON row (`notify-tray`); new `src/tray/mod.rs` + `src/tray/win.rs`:
  hidden `BuffDeckTray` top-level window on its own thread, tray icon through
  `Shell_NotifyIconW` (`NIM_ADD`, balloons with `NIM_MODIFY` + `NIF_INFO`,
  `NIM_DELETE` on stop), click restores/raises BuffDeck, `TaskbarCreated`
  re-adds the icon, UTF-16 buffer helpers (`fit_wide`, `clean_text`,
  `tooltip_text`); `notify::notify` asks `tray::show` first on Windows and
  keeps the PowerShell toast/balloon helper as fallback; tray starts in
  `AppView::new`, stops in `shutdown`, re-syncs after settings import and
  RESET; debug hook `BUFFDECK_DEV_NOTIFY=1`; windows-sys features
  `Win32_System_LibraryLoader`, `Win32_UI_Shell` added (same crate).
- **Checked:** `cargo fmt --check`, `cargo check --all-targets`, `cargo clippy
  --all-targets -- -D warnings` clean on Windows and in WSL; `cargo test --bin
  buffdeck`: 676 passed, 0 failed, 7 ignored (4 tray text/buffer tests + 1 real
  shell round trip: icon added, `Shell_NotifyIconGetRect` reports it, removed);
  `cargo build --bin buffdeck` exit 0; `scripts/e2e-windows.ps1` (settings
  `notify_tray: true`, `BUFFDECK_DEV_NOTIFY=1`) on the debug build: PowerShell
  5.1: 13 passed, 0 failed, 0 skipped, exit 0; PowerShell 7: 13 passed, 0
  failed, 0 skipped, exit 0; new checks `tray-icon` (hidden `BuffDeckTray`
  window; shell reports the icon at 1738,1032 32x48; log `[tray] icon added`)
  and `tray-notice` (`dev notify evidence: sent tray=true`, `[tray] balloon
  shown ok=true title=BuffDeck · Test notice`); `shutdown` also requires
  `[tray] icon removed` and the tray window gone; no leftover process or temp
  folder.
- **Not verified:** the balloon was accepted by the shell and shown during the
  run but not viewed by eye; the toggle button was not clicked with the mouse
  (the option was seeded in settings); the toast path was not exercised; the
  icon click (focus BuffDeck) and Explorer-restart re-add were not exercised.

## Known gaps / next work

After the BR wave (2026-12-20), the SP, SP2 and SP3 refactor waves, the Windows windowed e2e, the tray icon option and the visual Windows GUI check (2026-12-21; WORKBENCH, CODE terminal, CONFIG WORKFLOW pills and ProjMap viewed from `-ShotDir` captures, which exposed and fixed clipped CONFIG fair-use text): real model call and
real computer input on a desktop; a real shown toast (by eye); real npm
install; the SP4 split (`src/views_chat/`, `src/views_a2a/`), the SP5 wave
(`src/control/messages/`, `src/control/http/`, `src/app/`, `src/providers/`,
`src/views_messages/`, `src/computer/`, `src/views_terminal/`) and the SP6 wave
(`src/control/` root, `src/control/tasks/`, `src/app/render/`, `src/app/queues/`,
`src/views_code/render/`, `src/workbench/`, `src/views_fleet/render/`,
`src/msg_cli/dispatch/`), the SP7 wave (`src/autonomy/runtime/`,
`src/peers/`, `src/app/tick/`, `src/account_limits/`, `src/views_deck/terminal/`,
`src/views_deck/panels_message/`, `src/control/remote/`, `src/desktop/`) and
the SP8 wave (`src/msg_cli/autonomy/`, `src/scan/`, `src/night/`,
`src/app/sessions/`, `src/views_autonomy/`, `src/views_deck/panels_live/`,
`src/desktop_pane/win/`, `src/views_overview/cards/`) are DONE; next
deep-module refactor candidates (`src/worker_queue.rs`, `src/views_stats.rs`,
`src/queue.rs`, `src/fleet.rs`, `src/control/builds.rs`, `src/toolcall/tools.rs`,
`src/agent_mesh.rs`, `src/views_deck/dialogs.rs`); see
[KANBAN.md](KANBAN.md) Backlog. Split already: PW wave `src/toolcall/`; RF
wave `src/msg_cli/`, `src/views_deck/`, `src/views_settings/`,
`src/autonomy/`; AR wave `src/control/`, `src/app/`, `src/views_code/`,
`src/views_workbench/`, `src/desktop_pane/`; BR wave `src/brain/`,
`src/views_history/`, `src/views_overview/`, `src/views_fleet/`,
`src/history/`; SP wave `src/build/`, `src/code/`, `src/project/`,
`src/preview/`, `src/a2a/`, `src/pty_session/`; SP2 wave `src/views_a2a/`,
`src/views_chat/`, `src/snapshots/`, `src/config/`, `src/views_prompts/`,
`src/autopilot/`; SP3 wave one level deeper in `src/views_a2a/`,
`src/views_chat/`, `src/snapshots/`, `src/config/`, `src/views_prompts/`.

1. **WB8a e2e migration (DONE 2026-12-19):** all 30 `scripts/e2e.sh` suites
   pass in headless sway under WSL Ubuntu (`./scripts/e2e.sh all`). Fixtures
   seed one signed-in CLI account; the brain holds that account, so Freebuff
   auto-dispatch cannot claim worker tasks under the hard cap (the suites
   assert this). Run e2e in WSL from this Windows checkout with
   `CARGO_TARGET_DIR=$HOME/.cache/buffdeck-target ./scripts/e2e.sh all`.
2. **Real provider spikes (WB8b, harness DONE; live checks blocked):**
   `scripts/provider-spikes.sh` and `docs/spikes/2026-12-19-provider-spikes.md`
   record local binary/version checks only (OpenCode 1.19.6 and Kilo 7.10.0
   found; Antigravity/Junie/Hermes missing; Freebuff WSL launcher lacks
   `node`). Verify current install/login commands, quotas, and third-party PTY
   host rules for OpenCode, Kilo, Antigravity, Junie Lite (Lite offer
   validity), and Hermes ACP manually in temp homes. Re-verify hosted endpoint
   pricing and logging with the ignored `studio::tests::live_review` test in a
   temp home (NOT RUN).
3. **Away/night + worker queue (DONE 2026-12-19):** away/night/autonomy
   auto-dispatch and task dispatch now route ready work to enabled non-Freebuff
   worker slots while Freebuff stays double-ack gated; AM6 caps guard these
   autonomous paths. Explicit human `task dispatch` remains uncapped by design.
4. **LAN mesh/worker sync (DONE 2026-12-19, PD4-W1 + PD5):** mesh notes
   push/pull over signed peer `/bus` when the app runs (`mesh sync` pulls on
   demand); sender-closed notes wait in the 0600 `mesh-outbox.json` (max 100)
   and flush when the app runs and all paired peers accept; `worker send --pc`
   / signed `/worker-send` dispatch a job to a paired PC's queue (agent/control
   trust, 20/min, Freebuff refused); `worker status --pc` / `worker cancel --pc`
   use signed `/worker-list` and `/worker-cancel` (agent/control trust, separate
   30/min, newest 20 jobs, pending cancel only). Limits: no queue replication;
   remote dispatch/admin need both apps running and a reachable paired peer.
5. **Hover details (DONE 2026-12-19, PD4-W4 + PD5-W2):** selected-project
   details line and `MESH n` pill remain; hovering wide project/session rows
   shows `wb-hover-card`, and narrow 420x800 project chips show the shared card
   at top 96 left/right 8 (chip hover and clear checked by e2e + viewed
   screenshot; narrow session rows and per-slot tooltips untested). Per-slot
   `model_preference` editor already exists in CONFIG; never auto-inject
   Freebuff.
6. **Docs hygiene:** historical `docs/NIGHT-LOG.md` entries mention 10 h tests;
   they are kept as history with a note that the live limit is now 6 h.
7. **WB11 (DONE 2026-12-19):** Freebuff center workflow (D20) and iPhone
   support (D21): default WORKBENCH Chat pane is `wb_freebuff_panel`, hosted
   Studio opens only under ASK as a text-only helper, the Free-only PTY guard
   is removed, `buffdeck-msg phone` gains `help`,
   `scripts/iphone-ssh-setup.sh` + `docs/IPHONE.md` finish the Shortcuts SSH
   path, and `hosted/` gains a web manifest, Home Screen icons and safe-area
   CSS. Evidence and screenshots: see TASKS.md and `studio` e2e.
8. **Remaining open items:** live provider login/quota/terms verification
   (WB8b harness DONE; CLIs/accounts missing in this environment, hosted live
   review NOT RUN), R5 release gate (user OK, tag, push, CI, real Windows/macOS
   build), and WB-B1 future slot (blocked by user direction). PD4 added LAN
   mesh/worker dispatch, external-browser HTTP/HTTPS preview, and WORKBENCH
   hover cards; PD5 added remote worker status/cancel, the mesh offline
   outbox, and 420x800 narrow hover cards; there is still no embedded webview.
   DP-B5 goal templates, AM-B1,
   AM-B2–AM-B4, DP6, DP7, AM9, and AM10 are DONE.

- F1 VIS-TOKENS · ONE now maps the active theme to named colors in `src/views_one/style.rs`. Spacing uses 4, 8, 12, 16 and 24 px. Type runs from 10 to 20 px with 18 and 28 px line heights. The Unix palette stays the default. Normalizing the old fractional sizes makes headings and labels larger.

- F2 VIS-HEADER · ONE gives the wordmark, layout switch, machine, live status, command menu, night control, bell and clock a shared baseline. Hover over a shortened PC name for its full text. The wider rail marks keyboard focus in amber.

- F3 VIS-HOME · Projects lead HOME. Four slots share a row at 980 px and above, two at 600–979 px and one below 600 px. Hover for the directory. Search, folder opening, Start, Assistant, both worker panels and chat activity follow in reading order.

- F4 VIS-BOARD · Seven columns fit from 1024 px. The ticket list scrolls beneath its column heading. Each card shows title, stage, time since the file changed and ID. Select a ticket to see the project detail and note composer above the board.

- F5 VIS-TEAM · Crew and Freecode come first. Worker and queue totals separate failures from completions. Failed jobs show the available error after redaction. Free sources list their state and local reset time, or “Reset unknown” when no time is available.

- F6 VIS-POLISH · Tab and Shift+Tab move between ONE controls. Amber marks keyboard focus. Pressed and hover feedback is immediate, including with reduced motion. Night mode uses Midnight without changing the saved theme. Windows check with temporary data and window messages, 1280×720 to 1024×640, minimize, restore and back. TEAM retained the scrolled Roles and Models section. Daylight and Midnight HOME and TEAM captures checked. No live overnight jobs started.

- F7 VIS-DOCS · [ONE look guide and six release captures](LOOK.md) at 1360×900 with sample folders and workers. Windows release build passed with two existing tray warnings. Clippy passed with warnings denied. Full tests passed 1,114 with 7 ignored. Repository formatting still flags the original call at src/project/projmap.rs line 139. Group F left that protected file alone.
