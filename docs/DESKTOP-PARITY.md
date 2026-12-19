# Freebuff Desktop parity roadmap: kanban cards

Status: active board (2026-12-19; DP1–DP12 and DP-B1–DP-B5 are all DONE; no DP cards remain open). This is the plan to make BuffDeck the
stronger daily driver for Freebuff work: keep BuffDeck's account, Fleet,
Autonomy, and history strengths, and close the code-workspace gap against
Freebuff Desktop. Use it with [ROADMAP-1.0.md](ROADMAP-1.0.md),
[AUTONOMY-ROADMAP.md](AUTONOMY-ROADMAP.md), [AUTONOMY.md](AUTONOMY.md),
[BUILD-LOOP.md](BUILD-LOOP.md), and [NIGHT-MODE.md](NIGHT-MODE.md).

## BuffDeck and Freebuff Desktop

| Area | Freebuff Desktop | BuffDeck |
| --- | --- | --- |
| Agent chats | Local desktop agent with Plan and Build modes, browser and preview tools, subagents | Official Freebuff CLI in real PTY tabs, graphical CHAT timeline, multi-account and multi-chat tabs; PLAN / BUILD composer guard (`src/plan.rs`, rule-based, not a sandbox) |
| Accounts | One desktop sign-in (paid cap allows two) | Four CLI slots, HOLD, LOG OUT, LOG OUT ALL, login limits, brain failover, today's usage |
| Parallel work | Parallel agents in separate worktrees | Parallel chats and accounts, Build Loop, Autonomous Mode, and now git worktrees in CODE |
| Code view | File tree, diffs, live browser preview | CODE workspace: file tree, safe text editor + preview, readable preview tab (HTTP-only text in-app) with OPEN IN BROWSER for loopback HTTP/HTTPS, project-wide search, git status and diff viewer, MCP, terminal, command runner, worktrees |
| Review and undo | Per-turn diffs with inverse-patch undo | Git status and per-file diff viewer plus per-turn snapshots with changed-file list and **UNDO TURN** (capped, result-match guarded, never `git reset`) |
| Terminal | Built-in shell with up to 12 live terminals | CLI PTY tabs now; command runner in CODE; general shell tabs are DP11 |
| Automation | Mission mode, local scheduling | Brain, away and night mode, Build Loop, a2a bridge, Autonomous Mode kanban, Fleet across LAN PCs |
| Data and privacy | Local files; ad-funded service | Local data, no tracking, LAN only, optional a2a mailbox |
| Platforms | macOS, Windows, Linux AppImage | Linux release tarball and Windows build from source; installers and packages are DP12 |

BuffDeck is stronger for many accounts, team-style handoffs, local history,
LAN Fleet, and unattended work. The CODE workspace closes the first workspace
gap; PLAN/BUILD, incognito chats, MCP, shell tabs, packaging, and project-wide
search, browser preview (DP6), per-turn snapshots/undo (DP7), file editing,
shortcut remapping, launcher polish, and goal templates (DP-B5) are all DONE.

## Board rules

- One card is one small deliverable with one owner file set. Do not start a
  card while another open card owns the same file.
- A card moves to DONE only when its acceptance check passes on the combined
  tree and its docs match the code.
- Keep the human in charge of goals, caps, and risky choices. The mode must
  never change account login, fleet sharing, pairing, trust, or remote
  control. It never approves remote requests and never reads, prints, or saves
  secrets, tokens, cookies, credentials, pairing codes, or personal data.
- Do not run `git push`, `git reset`, `git commit`, or deploy from automation.
  Worktree removal must never use `--force`; dirty worktrees are refused.
- Commands in the CODE runner run as the user's own account and are not a
  sandbox. The build verify guard stays a guard, not a sandbox.
- If a card is blocked or unclear, stop and write the blocker on the card. Do
  not invent a risky decision.

## Definition of done

- The named files are on disk and match the deliverable.
- The acceptance command passes on the combined tree (or the card states the
  read-through check for docs).
- Unit tests cover new pure logic; an end-to-end check covers user-visible
  behavior where a temporary test setup can run.
- Docs and CLI help use plain words and list limits honestly.
- No new secret path, no new login or trust change from automation.

## DONE (this pass)

### DP1 — CODE workspace shell and project files (M)

- **Owns:** `src/code.rs`, `src/views_code.rs`, `src/app.rs`, `src/actions.rs`,
  `src/ui_state.rs`, `src/main.rs`
- **Reads:** `docs/DESKTOP-PARITY.md`, `README.md`, `src/views_common.rs`,
  `src/widgets.rs`, `src/theme.rs`
- **Do not touch:** `src/control.rs`, `src/msg_cli.rs`, `scripts/e2e.sh`
- **Deliverable:** A tenth screen, **CODE** (`Ctrl+0`, primary rail item after
  DECK), follows a project folder from the path bar or `last_cwd`. **FILES**
  shows a sorted project tree (directories first; skip `.git`, `node_modules`,
  `target`, `dist`, `build`, caches; cap 400 entries) and a read-only file
  preview with line numbers (200 KB cap, binary notice, path-safe reads that
  never leave the project root). `.git` is skipped even when it is a worktree
  file. The tab stays selected while the app runs and starts on FILES after a
  restart.
- **Acceptance:** `cargo test code::` passes file-tree and preview tests;
  `scripts/e2e.sh code` takes a 1280x720 CODE screenshot; `cargo test actions`
  passes with ten screens and `Ctrl+0`.
- **Status:** [x] delivered in work tree (final combined check by integrator).

### DP2 — Git changes and diff viewer (M)

- **Owns:** `src/code.rs`, `src/views_code.rs`
- **Reads:** `src/app.rs`, `src/theme.rs`, `src/widgets.rs`
- **Do not touch:** `src/msg_cli.rs`, `src/control.rs`, `scripts/e2e.sh`
- **Deliverable:** **CHANGES** shows the current branch, working-tree status
  (staged, modified, deleted, untracked, conflicts; capped at 400 rows), and
  a per-file diff against `HEAD` with colored added and removed lines,
  added/removed counts, and a byte cap. Staged and unstaged edits show
  together. NUL-separated status handles spaces, non-ASCII names, renames,
  untracked folders, and repository subfolders (paths stay relative to the
  open folder). Untracked files show their content as added lines. Non-git
  folders show a clear message. The viewer is read-only and never commits,
  stages, resets, or restores files.
- **Acceptance:** `cargo test code::` covers NUL porcelain parsing, diff
  counts, spaces/non-ASCII/rename/subfolder paths, untracked folders, staged
  plus unstaged edits, the row cap, and non-git folders; the `code` e2e checks
  modified and untracked files plus the changed README line.
- **Status:** [x] delivered in work tree (final combined check by integrator).

### DP3 — Command runner (M)

- **Owns:** `src/code.rs`, `src/views_code.rs`, `src/app.rs`
- **Reads:** `docs/DESKTOP-PARITY.md`, `docs/BUILD-LOOP.md`
- **Do not touch:** `src/build.rs`, `src/msg_cli.rs`, `scripts/e2e.sh`
- **Deliverable:** **RUN** has a command box that runs one shell command in
  the project folder on a background thread with a 60 s timeout, a 64 KB
  output cap, exit status, and duration. When the shell exits, leftover
  background children in its process group are stopped after a short drain so
  the tab cannot stay stuck on RUNNING. The UI shows **RUNNING** while it runs
  and keeps the last result in memory only; command text and output are never
  logged. Commands run as the user's own account, not a sandbox.
- **Acceptance:** `cargo test code::` covers exit status, output cap, and
  timeout; `cargo check` passes; the CODE screen stays responsive.
- **Status:** [x] delivered in work tree (final combined check by integrator).

### DP4 — Parallel git worktrees (M)

- **Owns:** `src/code.rs`, `src/views_code.rs`, `src/msg_cli.rs`
- **Reads:** `src/config.rs`, `docs/DESKTOP-PARITY.md`
- **Do not touch:** `src/control.rs`, `src/views_fleet.rs`, `scripts/e2e.sh`
- **Deliverable:** **WORKTREES** lists git worktrees with branch and current
  marker, creates `<buffdeck_home>/worktrees/<repo>-<name>` on a new branch
  `buffdeck/<name>` with a short validated name, and removes a linked worktree
  only when git accepts a non-forced remove. Main and current worktrees cannot
  be removed (the current marker uses the repository top-level, so a subfolder
  of a linked worktree is still protected); dirty worktrees refuse with the
  git reason. Removal keeps the branch, so a clear message asks for another
  name when the branch already exists. The operation never commits, pushes,
  or resets.
- **Acceptance:** `cargo test code::` covers list parsing, create, duplicate
  and branch-refusal, dirty refusal, subfolder current protection, and remove
  in a temporary git repo; the `code` e2e creates and removes `wt1`.
- **Status:** [x] delivered in work tree (final combined check by integrator).

### DP5 — Code CLI, docs, and e2e (S)

- **Owns:** `src/msg_cli.rs`, `scripts/e2e.sh`, `docs/DESKTOP-PARITY.md`,
  `README.md`, `CHANGELOG.md`, `docs/ROADMAP-1.0.md`
- **Reads:** `src/code.rs`, `src/views_code.rs`, `src/app.rs`, `src/actions.rs`
- **Do not touch:** `src/control.rs`, `src/config.rs`, `src/views_code.rs`
- **Deliverable:** Local helper commands work with or without a running app:
  `buffdeck-msg code status|files|diff <file> [folder]` and
  `buffdeck-msg worktree list|new <name>|rm <path> [folder]`. Help text,
  README (ten screens, CLI, e2e table, limits), this board, the changelog,
  and a new `code` e2e suite are updated. The `ui` suite renders all ten
  screens.
- **Acceptance:** `cargo test msg_cli` passes; `bash -n scripts/e2e.sh` exits
  0; `scripts/e2e.sh code` passes on the combined tree.
- **Status:** [x] delivered in work tree (final combined check by integrator).

## NEXT (ready cards)

Cards that share an owned path land in separate serial passes; never run two of
them in one parallel wave. Every card lists what it may write, what it reads
only, and the sibling paths it must not touch.

### DP6 — Embedded browser preview (L) — DONE (2026-12-19)

- **Owns:** `src/preview.rs`, `src/views_code.rs`, `src/config.rs`,
  `scripts/e2e.sh`, `docs/DESKTOP-PARITY.md`
- **Reads:** `src/code.rs`, `src/app.rs`, `src/views_common.rs`
- **Do not touch:** `src/msg_cli.rs`, `src/control.rs`, `src/views_fleet.rs`
- **Deliverable:** A **PREVIEW** tab shows a local HTML file or a
  `http://127.0.0.1` dev-server URL with a reload button, a status line, and
  a clear error when the server is down. It loads local addresses only and
  never sends data off the PC. The card opens with a candidate URL list from
  the project (for example `package.json` scripts and common local ports).
- **Acceptance:** unit tests for URL validation and candidate detection;
  `scripts/e2e.sh code` serves a temporary local page and checks the preview
  status and screenshot; docs updated.
- **Status (2026-12-19):** DONE. `src/preview.rs` adds loopback-only URL
  validation, raw loopback HTTP GET (one 1.5 s deadline covering connect,
  write, and the whole read; 256 KiB body, 32 KiB headers; loopback-only
  redirects max 3; a 3xx with no `Location` is an error), project-local file
  reads (512 KiB cap: larger files are cut and marked truncated; symlink and
  skip-folder refusal), a lightweight HTML-to-readable-lines renderer, and
  candidate detection (local HTML files, `package.json` scripts, common local
  ports). CODE adds the PREVIEW tab (`code-tab-preview`, `codepreview`,
  `code-preview-reload`, `code-preview-candidate-<idx>`) with status,
  error/empty states, and a scrollable text pane. Six unit tests cover URL
  refusal/loopback acceptance, paths, redirects, 3xx without location, total
  read deadline, HTML text, and candidates. `BUFFDECK_DEV_CODE_PREVIEW` loads
  a target and logs `dev preview evidence:`. The `code` e2e serves a temp
  loopback page (`HTTP 200`, title `LocalPreview`, `preview.png`) and checks
  the clear server-down error. PD4-W2 adds **OPEN IN BROWSER**
  (`code-preview-open`) for loopback HTTP/HTTPS URLs: `preview::validate_browser_url`
  accepts only loopback hosts, `open_in_browser` spawns the system opener
  (Linux `xdg-open`, macOS `open`, Windows `rundll32.exe
  url.dll,FileProtocolHandler`) detached with a `BUFFDECK_PREVIEW_BROWSER`
  test override, and the `code` e2e clicks it for HTTP and HTTPS with a temp
  fake browser (log + browser argument checked; viewed screenshot).
  **Limits:** no embedded webview: JavaScript, CSS layout, and images do not
  run in the readable preview (600 lines, 400 chars/line); HTTPS is not
  fetched in-app, only handed to the external browser; real Windows/macOS
  browser launch is not exercised; each in-app request is synchronous on the
  UI thread; `localhost` uses IPv4.

### DP7 — Per-turn snapshots and undo (L) — DONE (2026-12-19)

- **Owns:** `src/snapshots.rs`, `src/views_chat.rs`, `src/app.rs`,
  `src/control.rs`, `src/msg_cli.rs`, `scripts/e2e.sh`, `docs/DESKTOP-PARITY.md`
- **Reads:** `src/code.rs`, `src/pty_session.rs`, `src/history.rs`
- **Do not touch:** `src/build.rs`, `src/autonomy.rs`, `src/views_fleet.rs`
- **Deliverable:** Before BuffDeck types a prompt into a chat from CHAT mode
  or the prompt queue, it saves a capped project snapshot (files listed by
  git, skip rules, size and count caps). After the turn, the CHAT view shows
  the changed files and a **UNDO TURN** action that restores files from the
  snapshot only when they still match the turn's result. Binary, conflicted,
  oversized, and manually changed files are skipped, not forced. Snapshots
  stay local, are capped, and never use `git reset`.
- **Acceptance:** unit tests for snapshot cap, changed-file list, inverse
  restore, and skip rules; e2e edits a file through a fake turn, undoes it,
  checks the original content, and checks a skipped manual edit stays.
- **Status (2026-12-19):** DONE. `src/snapshots.rs` captures capped baselines
  (`<home>/turn_snapshots/`, 200 files / 2 MiB per file / 20 MiB stored for
  baseline plus result data / 20 snapshots kept; up to 10,000 git-listed
  paths, 200 changed entries, 400 skipped rows; 0600, atomic manifest, skip
  rules), finalizes changed files, and performs inverse restores only when
  the current bytes and size match the turn's result (size is checked before
  reading, so a huge manual replacement cannot exhaust memory); atomic
  per-file writes, never `git reset`/`checkout`/`clean`. Every capture stores
  all baseline paths, so a file skipped at capture (binary, oversized,
  conflicted, symlinked) is never misreported as created or removed by UNDO.
  `views_chat.rs`/`app.rs` snapshot before CHAT composer sends and queue
  delivery, finalize on working→idle, and show the TURN SNAPSHOT panel with
  changed files, skipped/manual-change notes, and **UNDO TURN**
  (`chat-undo-turn`). A follow-up prompt sent while the CLI is still working
  keeps the active baseline, so the whole running turn can still be undone.
  Ten unit tests cover caps, skip rules, skipped-baseline classification,
  result caps, bounded undo reads, mid-turn send policy, changed lists,
  inverse restore, manual-change refusal, prune, corrupt input, and path
  safety. `BUFFDECK_DEV_CHAT_UNDO` runs undo in e2e with a fake turn edit
  (`FAKE_FREEBUFF_TURN_EDITS`); the `ui` e2e checks `a.txt` is restored while
  a manual edit to `b.txt` stays and logs `restored=1 skipped=1 failed=0`
  with `undo.png`. **Limits:** git work trees only; projects with more than
  10,000 git-listed paths skip turn snapshots with a clear note; the
  capture/finalize/undo work runs synchronously on the UI thread; queue
  delivery is wired to the same path but the e2e covers the CHAT composer
  send; binary, non-UTF-8, symlinked, conflicted, oversized, and manually
  changed files are skipped; empty parent folders left by a removed created
  file are not deleted; no CLI/control undo was added; an interrupted active
  snapshot is left to prune.

### DP8 — Plan and Build mode guard (M) — DONE (2026-12-19)

- **Owns:** `src/plan.rs`, `src/views_chat.rs`, `src/views_deck.rs`,
  `src/control.rs`, `scripts/e2e.sh`, `docs/DESKTOP-PARITY.md`
- **Reads:** `src/actions.rs`, `src/build.rs`, `src/config.rs`
- **Do not touch:** `src/views_fleet.rs`, `src/views_stats.rs`, `src/scan.rs`
- **Deliverable:** A **PLAN / BUILD** switch in the chat composer records the
  selected mode for the chat. PLAN wraps the prompt with read-only
  instructions, shows a PLAN badge in the chat, and marks verify commands and
  build writes in BuffDeck as blocked until the user switches to BUILD. The
  copy is honest: the CLI root agent is still a rule-based guard, not a
  sandbox.
- **Acceptance:** unit tests for mode storage, prompt prefix, and build gate;
  e2e checks a PLAN prompt text and a refused build task write; docs updated.
- **Status (2026-12-19):** DONE. `src/plan.rs` holds `PlanUi` (per chat tab)
  and `wrap_prompt` (idempotent `[PLAN MODE - READ-ONLY: ...]` prefix). The
  VISUAL CHAT composer has a MODE row (`plan-mode-plan`,
  `plan-mode-build`), a PLAN pill and notice, and `SEND PLAN`/`QUEUE PLAN`
  labels; DECK shows PLAN and pauses its queue composer; `src/control.rs`
  exposes an atomic plan gate (`set_plan_block`, `plan_gate`) that refuses
  build create/set/step, a2a build, and build-task add/claim/reopen/remove/
  done/fail plus task next/dispatch while plain tasks and lists still work.
  4 unit tests; the `ui` e2e clicks PLAN at 1280×720, checks the wrapped
  prompt in the fake turn log and a refused `build create`, then clicks BUILD
  (219, 591 after the notice grows the composer) and checks the build is
  allowed. **Limits:** the guard is rule-based, not a sandbox; the DECK queue
  composer pauses in PLAN; prompts queued while in PLAN keep their read-only
  prefix after a switch to BUILD; a closed chat drops its PLAN mode, chats
  start in BUILD on app start, and leaving the chat screen or having no live
  chat unlocks the BuffDeck build gate. The DECK MESSAGE box and queue drain
  apply the chat's current PLAN prefix at send time, so prompts queued in
  BUILD (including `/ctl/queue` entries) are wrapped when sent while PLAN is
  on.

### DP9 — Incognito chats (M) — DONE (2026-12-19)

- **Owns:** `src/config.rs`, `src/app.rs`, `src/pty_session.rs`,
  `src/history.rs`, `src/scan.rs`, `src/views_deck.rs`, `scripts/e2e.sh`,
  `docs/DESKTOP-PARITY.md`
- **Reads:** `src/queue.rs`, `src/restore.rs`, `src/actions.rs`
- **Do not touch:** `src/control.rs`, `src/views_fleet.rs`, `src/build.rs`
- **Deliverable:** A **NEW INCOGNITO CHAT** action opens a tab marked
  incognito: it is left out of recent chats, history lists, prompt queues,
  stats, the Fleet last-prompt field, and the restore offer. Closing the tab
  drops its BuffDeck metadata. Existing CLI files that the CLI itself writes
  are unchanged and are not deleted or rewritten; the card says this clearly.
- **Acceptance:** unit tests for tab flags, filtering from snapshots and
  restore, and no queue use; e2e starts one incognito chat and checks it is
  absent from `list`, History, and restore while the tab still works.
- **Status (2026-12-19):** DONE. `pty_session::IncognitoTabs` (in-memory mask)
  + `AppView.incognito_tabs` / `is_incognito`; DECK **NEW INCOGNITO**
  (`deck-newincognito`) and `INCOGNITO` pills in the chat strip and NOW panel;
  the queue panel notes `INCOGNITO · NO PROMPT QUEUE`. `history::HiddenChat`,
  `chat_is_hidden`, `filter_hidden_chats`, and `ScanRequest.hidden` filter
  chats before `stats::compute_stats` and skip live lookups;
  `apply_scan_output` filters defensively and clears `live.chat` / title.
  `live_for_exposed` keeps Fleet, `update_routes` (`buffdeck-msg list`), and
  agent injections from seeing or typing into incognito tabs (an account whose
  only live tab is incognito is dropped from `Routes`). `exposed_live_tab`
  also hides incognito tabs from WORKBENCH project groups and OPEN FREEBUFF
  TABS, `brain_context`, and handoff targets (Use in Freebuff never loads
  into or reuses an incognito tab). The queue refuses
  adds/edits on incognito tabs, `save_queues` skips them,
  `publish_queue_status` marks `"incognito": true` with `items: []` and
  excludes them from `total`, and the VISUAL composer bypasses the queue.
  `shutdown` filters incognito tabs from `restore.json` (an incognito-only
  session writes none) and closing clears every BuffDeck mark. Unit tests
  cover the tab mask, hidden-chat filtering, scan hiding/restoring, queue
  refusal, and restore filtering; the routes, Fleet, Workbench, brain-context
  and handoff skips are checked by the `lifecycle` e2e and code paths, not
  dedicated unit tests. `lifecycle` e2e uses
  `BUFFDECK_DEV_INCOGNITO=1`, checks the hidden-chat evidence line, `list`,
  queue refusal, no `restore.json` after close, and a CLI-owned `log.jsonl`
  still on disk; `incognito.png` was viewed and saved as
  `docs/screenshots/incognito-1280x720.png`. **Limit:** BuffDeck hides the
  chat only in its own views, stats, Fleet, routes, Workbench, brain prompts,
  handoff targets, queues, and restore file;
  the CLI's own chat folders/logs are unchanged and not deleted, and once the
  tab closes (or the app restarts) those CLI files can appear in History
  again.

### DP10 — MCP server manager (M) — DONE (2026-12-19)

- **Owns:** `src/mcp.rs`, `src/views_code.rs`, `src/config.rs`,
  `scripts/e2e.sh`, `docs/DESKTOP-PARITY.md`
- **Reads:** `src/code.rs`, `src/views_settings.rs`, `src/views_common.rs`
- **Do not touch:** `src/control.rs`, `src/msg_cli.rs`, `src/views_fleet.rs`
- **Deliverable:** A **PROJECT → MCP** panel reads `.agents/mcp.json` (and
  the user-level config when present), lists server names, commands, and
  enabled state, and lets the user add or remove one project server with
  explicit confirmation. It never starts a server, approves a tool call, or
  prints environment values or secrets; it shows a trust note that project
  config is executable and must be reviewed.
- **Acceptance:** unit tests for JSON validation, path scope, and secret-safe
  display; e2e adds and removes a server in a temp project; docs updated.
- **Status (2026-12-19):** DONE. `src/mcp.rs` + CODE → MCP tab
  (`code-tab-mcp`, `render_code_mcp`) list project `.agents/mcp.json` and
  read-only user `<home>/mcp.json` servers (env names only, never values),
  add/remove one project server with explicit CONFIRM clicks, atomic writes,
  and symlink/path-scope guards; never starts a server. 7 unit tests cover
  parsing, add/remove, validation, corrupt JSON, and path scope. The `code`
  e2e clicks the MCP tab, ADD SERVER twice, and REMOVE twice against a temp
  repo and checks `.agents/mcp.json` (one click only arms); the empty, armed,
  added, armed-remove, and removed screenshots were viewed.

### DP11 — Embedded shell terminal tabs (M) — DONE (2026-12-19)

- **Owns:** `src/views_terminal.rs` (new), `src/pty_session.rs`, `src/app.rs`,
  `src/views_code.rs`, `scripts/e2e.sh`, `docs/DESKTOP-PARITY.md`
- **Reads:** `src/terminal_buffer.rs`, `src/widgets.rs`, `src/actions.rs`
- **Do not touch:** `src/build.rs`, `src/autonomy.rs`, `src/control.rs`
- **Deliverable:** A **TERMINAL** tab in CODE opens a real `$SHELL` login
  shell in the project folder with keyboard input, scrollback, copy, and
  resize, separate from the Freebuff CLI tabs. It keeps at most 4 live shell
  tabs and closes the least recently used unattached one. The tab states that
  shells run as the user, not in a sandbox.
- **Acceptance:** unit tests for tab cap and command/key encoding; e2e runs
  `printf 'shell-ok\n'` in the shell and checks the screen text and clean
  exit.
- **Status (2026-12-19):** DONE. `src/views_terminal.rs` adds `ShellTabs`
  (cap 4; LRU eviction of the least recently used unattached shell; close
  and drain) and `TermView` (visible screen text, scroll, key encoding);
  `pty_session.rs` spawns the user login shell in the project folder
  (`pick_shell`, `user_shell`, `spawn_shell`). CODE has a **TERMINAL** tab
  after MCP with shell chips, `+ NEW SHELL`, `COPY` (visible screen text),
  `CLOSE`, a `SHELL ENDED` state, and the note that shells run as the user,
  not in a sandbox; shells stop on app shutdown and workspace folder clear.
  New unit tests cover shell selection, the tab cap, eviction, and key
  encoding (`encode_key`), and the wheel/PageUp scroll direction matches the
  DECK terminal; selecting or reusing a shell resets its PTY size to the
  stored grid. The `code` e2e clicks TERMINAL (`485, 250` at 1280×720), then
  runs `printf 'shell-ok\n'; exit` through `BUFFDECK_DEV_CODE_TERM` /
  `BUFFDECK_DEV_CODE_TERM_CMD` and checks the app log for
  `dev shell evidence: exit=Some(0) saw_shell_ok=true` and the screen text.
  **Limit:** keyboard typing into the shell was not exercised with synthetic
  keys in e2e, and live 5-shell LRU eviction was not driven in the UI.

### DP12 — Cross-platform installers and packaging (M) — DONE (2026-12-19)

- **Owns:** `scripts/package.sh` (new), `scripts/install.sh`, `.github/workflows/`,
  `packaging/`, `README.md`, `docs/DESKTOP-PARITY.md`
- **Reads:** `docs/ROADMAP-1.0.md`, `Cargo.toml`, `scripts/e2e.sh`
- **Do not touch:** `src/` (any card that needs a version string reports it)
- **Deliverable:** Release scripts produce a Linux archive plus AppImage or
  `.deb` metadata, a Windows zip with the same install notes, and a documented
  macOS source-build note. CI checks formatting, tests, and package contents
  on Linux and Windows without publishing. No secrets, signing keys, or
  release pushes are added.
- **Acceptance:** `bash -n scripts/package.sh` passes; CI workflow checks pass
  locally with `cargo test`; read-through confirms no publish or signing key
  steps; README install section matches the real outputs.
- **Status (2026-12-19):** DONE. `scripts/package.sh` builds
  `buffdeck-<version>-x86_64-linux.tar.gz` (+ `.sha256`), an optional
  `dpkg-deb` `.deb`, and a Windows zip from a supplied `.exe`; `docs/PACKAGING.md`
  and README install/platform sections updated; CI adds Linux and Windows
  package jobs (artifacts only, 14-day retention); `release.yml` stages the
  release archive with the script. Dry-run in WSL verified tar/deb/zip contents
  and install from the extracted tar (`buffdeck --version` = 1.0.0); no publish
  or signing keys added. Workflows never ran on GitHub; no real Windows build
  or macOS app.

### DP-B1 — Project-wide search (M) — DONE (2026-12-19)

- **Owns:** `src/code.rs`, `src/views_code.rs`, `scripts/e2e.sh`,
  `docs/DESKTOP-PARITY.md`
- **Reads:** `src/app.rs`, `src/widgets.rs`, `scripts/e2e.sh`
- **Do not touch:** `src/control.rs`, `src/msg_cli.rs`, `src/views_fleet.rs`
- **Deliverable:** Search text across the CODE file tree with hit counts and
  jump-to-file, with skip rules and a result cap.
- **Acceptance:** unit tests for matching, skip rules, and caps; the `code`
  e2e finds a seeded string in the FILES tab and opens the result.
- **Status (2026-12-19):** DONE. `code::search_tree` (and `SearchHit`,
  `SearchFile`, `SearchResult`) walks the same skip rules as `scan_tree`,
  skips symlinks, binary/non-UTF-8 files, and files over 1 MiB, matches
  case-insensitive substrings per line, counts all hits per file, stores up to
  20 matching lines per file, and caps at 100 files / 500 hits (`truncated`);
  results sort by path then line; the file cap counts only matching files and
  long-line previews show a window around the match. The FILES tab has a search row (`codesearch`
  input, `code-search-go` SEARCH, `code-search-clear` CLEAR), an
  `N hits in M files` summary with a `CAPPED` pill, result rows with hit pills
  and up to 6 matching lines, click-to-open in the preview, and empty,
  no-match, and error states; folder changes clear results. Enter in the
  search box calls `input_submit` → `code_search_run` (not clicked through in
  e2e). Five new unit tests in `code::tests` (matching/skip rules, caps and
  false-cap regression, long-line preview window, empty/bad-root).
  `BUFFDECK_DEV_CODE_SEARCH` /
  `BUFFDECK_DEV_CODE_SEARCH_OPEN=1` prefill and run a search and log
  `dev search evidence: query=… hits=… files=… capped=…`; the `code` e2e
  searches `BuffDeck` (`hits=1 files=1`, `README.md` opened) and saves
  `search.png` (viewed; saved as
  `docs/screenshots/code-search-1280x720.png`). **Limit:** the search runs
  synchronously on the UI thread, shows up to 6 lines per file, and does not
  highlight matched substrings (long-line previews keep the match in view).

### DP-B2 — File editing (M) — DONE (2026-12-19)

- **Status (2026-12-19):** DONE. `src/code.rs` adds `CODE_MAX_EDIT_BYTES`
  (200 KiB), `EditSnapshot`, `load_edit`, `save_edit`, and `create_file`.
  Editing accepts only regular UTF-8 files inside the project folder and
  refuses symlinks, skipped build folders (matched ASCII case-insensitively and
  without Windows trailing dots/spaces, so `.GIT` and `Target` are refused),
  binary files, and paths that leave the root. An `UNSAVED` pill marks a
  changed buffer; switching files, creating a file, changing or closing the
  folder or using another worktree is blocked until SAVE or CANCEL. SAVE is
  atomic (temp file + rename) and refuses when the bytes on
  disk no longer match the opened snapshot (the UI shows SAVE REFUSED and asks
  for RELOAD DISK); `create_file` uses `create_new` so it never overwrites.
  FILES has an EDIT button (`code-edit-start`), an `EDITING FILE` pane with the
  `codeedit` multiline editor (`views_common::multi_input_box`), SAVE / CANCEL
  / RELOAD DISK, a NEW FILE row (`codefile`, `code-new-file`), and clear
  error/note lines; Enter adds a line break. `BUFFDECK_DEV_CODE_EDIT=<rel>`
  (with `BUFFDECK_DEV_CODE_EDIT_TEXT` and `BUFFDECK_DEV_CODE_EDIT_SAVE=1`)
  exercises open/fill/save and logs `dev edit evidence: ...`; the `code` e2e
  saves README.md to `Edited safely by BuffDeck.`, checks the file on disk, and
  saves `edit.png` (viewed; copy `docs/screenshots/code-edit-1280x720.png`).
  Four unit tests cover load, save, external-change refusal, create guards, and
  paths (including `.GIT`/`Target` casing). **Limit:** plain multiline editor
  (no syntax highlighting, inline diff, or undo); files over 200 KiB, binary
  files, and symlinks are refused; the e2e drives save through the dev hook, so
  SAVE/CANCEL/RELOAD/NEW FILE pointer clicks and the dirty-buffer guard are not
  exercised by e2e.

### DP-B3 — Shortcut remapping (M) — DONE (2026-12-19)

- **Status (2026-12-19):** DONE. `src/keymap.rs` stores overrides in
  `<home>/keymap.json` (0600, atomic), canonicalizes combos
  (`ctrl`/`alt`/`shift`/`meta` order), sanitizes unknown actions, invalid keys,
  defaults, and conflicts, and exposes `set_key` (invalid/conflict refusal),
  `clear_key`, `reset_all`, and runtime cache helpers. Conflict resolution
  considers all raw overrides together: a key takeover of a freed default key
  (for example `go-code=Ctrl+K` while `open-palette` moves to `Ctrl+Alt+P`)
  survives save and reload; when keys still collide, an action keeping its
  default beats an override and registry order breaks ties among overrides.
  `clear_key` re-resolves the remaining overrides, so restoring a default key
  drops a dependent takeover instead of leaving two actions bound to one key. `src/actions.rs` resolves effective keys dynamically
  (`effective_key`, `by_key_with`, `by_key`, `shortcut_rows_with/rows`); the
  command palette, shortcut sheet, and all keyboard handlers use effective
  keys. `AppView` capture intercepts the next combo before shortcuts, clears
  or resets keys, and has `BUFFDECK_DEV_SETTINGS_ADV=1` plus
  `BUFFDECK_DEV_KEYMAP_REMAP="action=key"` (`dev keymap evidence:` log line).
  CONFIG → ABOUT & SHORTCUTS lists each action that has a shortcut with its
  effective key, REMAP (`shortcut-remap-<id>`), RESET (`shortcut-clear-<id>`),
  a capture hint, and RESET ALL (`shortcut-reset-all`). Seven keymap tests plus
  updated actions tests cover canonical keys, sanitize, save/load, conflicts,
  takeover round-trip, clear with dependency, and reset. The `ui` e2e remaps `open-palette` to `Ctrl+Alt+P`, takes a tall
  1280x8000 `shortcuts.png` with advanced cards on (viewed; copy
  `docs/screenshots/config-shortcuts-1280x1200.png`, cropped to the SHORTCUTS
  card), then checks that a conflicting `go-code=Ctrl+Alt+P` remap is refused and
  `keymap.json` is unchanged. **Limit:** remaps apply to keyboard shortcuts
  and palette labels, not terminal/CLI input; the e2e uses the startup hook
  rather than synthetic capture keys; RESET/RESET ALL are unit-tested, not
  pointer-clicked.

### DP-B4 — Launcher polish (M) — DONE (2026-12-19)

- **Status (2026-12-19):** DONE. `src/workbench.rs` adds `ProjectBadge`,
  `RecentProject`, `is_linked_worktree`, `project_badge`,
  `chat_project_folder`, and `recent_projects` (existing absolute project
  folders from recent chats, de-duplicated, max 5; branch from `.git/HEAD`;
  `WT` badge for a linked worktree whose admin dir has a `commondir` file;
  submodules do not get the pill). The DECK launcher shows a RECENT PROJECTS
  block with folder name, `branch · path`, a `WT` pill for linked worktrees,
  and a CODE button (`launch-project-code-<idx>`); pinned and recent chat rows
  get CODE buttons (`pinned-code-<id>`, `launch-code-<id>`), and VISUAL
  OVERVIEW recent cards get a CODE button (`visual-code-<key>`).
  `open_folder_in_code` sets the CODE folder and switches to CODE. Eight
  workbench tests cover worktree detection (including a submodule-shaped
  fixture), badges, chat folder filtering, and recent-project ordering/limits.
  The `workbench` e2e seeds a main repo, a linked worktree (`commondir`), and
  two recent chats under `projects/<project>/chats/<chat>/`, launches DECK with
  `BUFFDECK_DEV_LAUNCHER_LOG=1`, asserts `dev launcher evidence:` shows
  `recent_projects=2 worktrees=1` with `main-repo:main` and `wt1:topic/wt1`,
  and takes `launcher.png` (viewed; RECENT PROJECTS, WT pill, CODE buttons;
  copy `docs/screenshots/deck-launcher-1280x720.png`). **Limit:** recent
  projects come from recent chat rows only (max 5, existing folders), not
  arbitrary files; branch/worktree data reads `.git` files directly (no git
  subprocess); the e2e asserts the logged launcher data and that the screenshot
  is usable at 1280x720, and the image was viewed by hand to confirm RECENT
  PROJECTS, the WT pill, and CODE buttons; it does not pointer-click the CODE
  buttons (they share `open_folder_in_code` with the existing CODE flow).

- **DP-B5 — Goal templates (DONE 2026-12-19, with AM-B1).** Saved goal
  templates live in the local 0600 `<home>/goal_templates.json` store
  (`src/goal_templates.rs`; max 50, up to 12 task titles x 120 chars, id <= 32,
  name <= 60, goal <= 1,000, secret redaction before length checks, atomic
  temp+rename, forgiving load that drops invalid entries). `buffdeck-msg goal
  template list [--json] | save <id> [--name <label>] --goal "<text>" [--task
  "<title>"]... | rm <id>` works with BuffDeck closed; `POST
  /ctl/goal-templates` exposes the same list/save/rm actions. The CODE FILES
  tab shows a bottom `GOAL TEMPLATES` row when templates exist (a button for
  every saved template, `code-goal-tpl-<id>`); clicking one calls
  `code_goal_template_use`, which creates a build in the open folder from the
  template goal/title (title falls back to the template name, project from
  the canonical folder), adds its plan task, and adds every template task as
  a pending `stage:"build"` task on that build/folder/project with source
  `goal-template:<id>:<build>:<n>` and `depends_on` set to the build's plan
  task (so template work waits until the plan is done and verified). `build
  create --template <id>` and `POST /ctl/build-create` use the same
  `handle_build_from_template` path in an existing folder; `autonomy goal
  <name> --template <id>` creates a new project folder and adds the same
  tasks. Clicking never writes outside the open folder and never touches
  login, pairing, trust, or remote settings. Evidence: `code` e2e saves a
  template with the local CLI, launches CODE in the seeded repo with
  `BUFFDECK_DEV_CODE_GOAL_TEMPLATE=code-tpl` (the same handler as the row
  click), checks the active plan build and its plan task plus 2 pending
  template tasks chained after the plan task, logs `code goal template:
  started build=...`, and takes `goal-template.png` (viewed: GOAL TEMPLATES row
  + USE CODE TEMPLATE (2) + success toast); `autonomy` e2e also runs `build
  create --template notes` in an existing folder and checks the build, goal,
  project, and 2 chained tasks, and refuses a bare `--template`. Seven unit
  tests cover the store caps/redaction round trip, save/list/apply/build-
  template paths, plan-task dependency, the HTTP route, and CLI parsing.
  **Audit hardening (after one audit pass):** redaction before store limits,
  plan-task dependency for template tasks, all templates listed (no
  6-template cutoff), `build create --template` missing/empty/invalid value
  refusal, canonical project derivation, `from_slot` forwarding, and the HTTP
  route test. **Limits:** the row button is driven through the dev hook and
  screenshot, not pointer-clicked; templates are authored through the CLI or
  `/ctl/goal-templates` (no in-card editor); there is no new-folder form in
  CODE (use the autonomy card or `autonomy goal --template`); templates are
  local-only with no LAN sync; task entries are titles only; if a template
  task add fails after the build exists (disk error), the build stays and an
  error naming the build is returned.

## BACKLOG (later)

None. All DP cards (DP1–DP12 and DP-B1–DP-B5) are DONE.

## Links

- [TASKS.md](../TASKS.md) — master task board, decisions, and open questions.
- [WORKBENCH-ROADMAP.md](WORKBENCH-ROADMAP.md) — multi-provider slots, grouped left sidebar, Accounts manager, and provider adapters.
- [PROVIDER-RESEARCH.md](PROVIDER-RESEARCH.md) — checked provider terms, free tiers, Luna, ChatGPT, and Hermes analysis.
- [ROADMAP-1.0.md](ROADMAP-1.0.md) — release gate R5 and delivered 1.0 cards.
- [AUTONOMY-ROADMAP.md](AUTONOMY-ROADMAP.md) — autonomous mode cards (AM1–AM10 and AM-B1–AM-B4 done; backlog closed).
- [AUTONOMY.md](AUTONOMY.md) — mode guide, loop, task board, and safety.
- [BUILD-LOOP.md](BUILD-LOOP.md) — build state machine, reports, and a2a builds.
- [NIGHT-MODE.md](NIGHT-MODE.md) — night mode, keep-awake, and `MORNING.md`.
- [CROSS-PC-TASKS.md](CROSS-PC-TASKS.md) — shared board and coordinator design.
