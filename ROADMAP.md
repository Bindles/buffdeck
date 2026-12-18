# BuffDeck Roadmap: from working tool to finished product

> Historical plan from the 0.2.0 baseline. Most items below are done. For the
> current plan to a finished 1.0, see [docs/ROADMAP-1.0.md](docs/ROADMAP-1.0.md).

Baseline: **BuffDeck 0.2.0** (December 2026). Four CLI account tabs with real PTY sessions, Fleet LAN view, agent messages with a saved log, History, Stats, and Config. 9 unit tests. No CI, no installer, Linux only.

This roadmap lists the **major work** left to make BuffDeck a finished product for daily heavy use on your own PCs. It has **28 items** across five tracks: **Foundation** (6), **UX** (6), **Messaging** (6), **Workflow** (6), and **Quality** (4). Items are grouped by phase, then numbered in reading order. Each item is written as a build card: what is missing today (with file paths), what ships, and checks that can fail.

Sizes are rough estimates: S ≤ 1 day, M 2–4 days, L 1–2 weeks, XL more than 2 weeks.

## What "finished" means

- One command installs BuffDeck; it opens from the app menu, remembers where it was, and never runs twice by accident.
- Every prompt reaches the agent and every answer comes back, across tabs, across PCs, and across restarts, or the user sees exactly why.
- The window tells the user when something needs attention, even on another workspace.
- The terminal is a real terminal: scroll, search, select, copy.
- Messages are conversations: threads, context handoff, teams, and a full log screen.
- The deck orchestrates work: templates, compare answers, rules, budgets, and a daily digest.
- Changes ship through a pipeline with automated checks, including a two-instance LAN suite on one PC.

## The five big bets

1. **Ship it and keep it safe to change:** items 1, 2, 3, 4. A test harness, an installer, CI, and a clean start and stop.
2. **Make delivery reliable:** items 6, 7. An offline mailbox and signed, paired LAN messages. This turns LAN messaging from a demo into something you can depend on.
3. **Make it a daily driver:** items 10, 11, 12. Desktop notifications, a command palette, and a terminal with scrollback, search, and copy.
4. **Make messages a conversation:** items 15, 16, 17, 28. Threads with handoff, a finished panel, teams, and file attachments.
5. **Make the deck orchestrate:** items 18, 19, 20, 26. Prompt templates, compare answers, budgets, and rules.

## All items at a glance

| # | Item | Track | Priority | Size | Needs |
| --- | --- | --- | --- | --- | --- |
| 1 | End-to-end test harness: fake CLI, headless UI, two-instance LAN | Quality | P0 | L | none |
| 2 | One-step Linux install: release tarball, desktop entry, icon, install script | Foundation | P0 | M | none |
| 3 | CI and release pipeline with real gates | Quality | P0 | M | 1, 2 |
| 4 | Single-instance lock, clean shutdown, and session restore | Foundation | P0 | M | none |
| 5 | Diagnostics core: log file, panic hook, `--doctor`, COPY DIAGNOSTICS | Foundation | P1 | M | none |
| 6 | Offline mailbox with retry and backoff | Messaging | P0 | L | none |
| 7 | Signed LAN messages, pairing, and key storage | Messaging | P0 | L | 1 |
| 8 | Incremental, off-thread history and desktop scan | Quality | P1 | L | none |
| 9 | One owner for auto-replies, typed message states, one drop constructor | Quality | P1 | M | none |
| 10 | Desktop notifications and an in-app notification center | UX | P1 | M | none |
| 11 | Command palette and app-wide shortcuts | UX | P1 | M | none |
| 12 | Full terminal: scrollback, search, selection and copy | UX | P1 | L | none |
| 13 | First-run onboarding, CHECKUP card, and HELP overlay | UX | P1 | M | 5, 11 |
| 14 | History: search inside answers, filters, pins, notes, and export | Workflow | P1 | L | none |
| 15 | Message threads with context handoff and the MESSAGES screen | Messaging | P1 | L | 1, 9 |
| 16 | Finish the AGENT MESSAGE panel: conversation, in-panel cancel, follow-up | UX | P1 | M | 15 |
| 17 | Named teams and aggregated broadcasts | Messaging | P1 | M | 15 |
| 18 | Prompt library: saved prompts and snippets with fill-in fields | Workflow | P1 | M | none |
| 19 | Compare answers: ask several accounts at once from the panel | Workflow | P1 | M | 16, 17 |
| 20 | Budgets and alerts for tokens and credits | Workflow | P1 | M | 10 |
| 21 | Today digest and a flexible Stats window | Workflow | P2 | M | none |
| 22 | Remember window size, position, and last screen | Foundation | P1 | S | none |
| 23 | CLI engine manager: detect the real version and offer safe updates | Foundation | P1 | M | none |
| 24 | Readability and comfort: UI scale, contrast, focus, motion | UX | P2 | M | none |
| 25 | Backup, import, and reset for BuffDeck setup | Foundation | P2 | S | none |
| 26 | Rules: run a prompt when a tab goes idle, ends, or on a schedule | Workflow | P1 | XL | 10, 15, 18 |
| 27 | Remote start, stop, and restart with permission and approval | Messaging | P2 | M | 1, 7 |
| 28 | Message attachments: hand a file to an agent | Messaging | P2 | M | 7, 15 |

How to read an item:

- **Track** names the area that owns the files.
- **Priority:** P0 blocks daily heavy use or data safety; P1 is high value; P2 is a nice-to-have.
- **Needs** lists items that should land first.
- **Today** states what exists now and where (file paths), or says that no code exists yet.
- **Done when** gives checks that can fail (commands, tests, or visible behavior).

Priority totals: 6 P0, 17 P1, 5 P2. Phase totals: 14 items in Phase 1, 11 in Phase 2, 3 in Phase 3.

---

## Phase 1 — Release-ready core

Items that must exist before daily heavy use, and before later items are safe to ship.

### 1. End-to-end test harness: fake CLI, headless UI, two-instance LAN

**Track:** Quality · **Priority:** P0 · **Size:** L (estimate) · **Needs:** none

**Why:** Real failures in this project (lost prompts, wrong answers on a busy tab, a bad `--timeout` value) were found by hand. A finished product needs a repeatable check that the app works from a clean start, including two PCs.
**Today:** 9 unit tests cover routing, history parsing, message targets, prompt timing, and layout migration (`src/app.rs`, `src/config.rs`, `src/history.rs`, `src/control.rs`). No script drives the app, real PTY tabs, UI screens, or two PCs. Env seams already exist: `BUFFDECK_HOME` and `BUFFDECK_CLI_BIN` (`src/config.rs`), `BUFFDECK_DESKTOP_HOME` (`src/desktop.rs`), and the `BUFFDECK_DEV_*` hooks (`src/app.rs`).
**Deliverable:**
- `scripts/fake-freebuff`: a stand-in CLI that draws the model and status lines, takes a prompt line, writes `chat-messages.json` and `log.jsonl` in the real shapes (steered turns, `isComplete`, early-input loss), and prints a reply.
- `scripts/e2e.sh <suite>`: runs in a temp `BUFFDECK_HOME` under headless sway with `grim` screenshots. Suites: `tabs` (start a tab, `buffdeck-msg ask`, auto-reply arrives), `ui` (open each screen, no crash, screenshot saved), `restart` (pending becomes dropped, retry gets an answer), `lan` (two instances on loopback: fleet snapshot poll, send and reply in both directions, busy-target answer, drop and retry, cancel; the suite grows with items 7 and 27).
- Test seams: `BUFFDECK_DISCOVERY_PORT` (default 8790) and `BUFFDECK_NO_DISCOVERY=1`; the UDP port is a fixed constant today (`src/config.rs`).
- README "Tests" section: how to run `cargo test` and each E2E suite.

**Done when:**
- `scripts/e2e.sh all` exits 0 on a clean checkout with sway, grim, and a Rust toolchain, in under 60 s, and leaves no processes or temp files behind.
- Setting `TAB_SETTLE_MS` to 0 in `src/app.rs` makes the `tabs` suite fail (the fake CLI drops prompts typed before it is ready).
- The `lan` suite passes with two instances on one PC and no second machine.

### 2. One-step Linux install: release tarball, desktop entry, icon, install script

**Track:** Foundation · **Priority:** P0 · **Size:** M (estimate) · **Needs:** none

**Why:** A finished desktop app must install in one step and open from the app menu. Today a user must build from source and start the binary by hand.
**Today:** Only `cargo build --release` is documented (`README.md` "Build and run"). There is no `.desktop` file, icon, install script, release archive, `LICENSE`, `CHANGELOG`, or `.github` folder. `main.rs` handles only `--fleet-json` and `msg`; there is no `--version` flag. `install_helper` (`src/control.rs`) writes the absolute path of the current binary into `buffdeck-msg`, so moving the binary breaks the helper until BuffDeck runs again.
**Deliverable:**
- `buffdeck --version` prints `buffdeck <version>` and exits.
- `scripts/install.sh` copies `buffdeck` to `~/.local/bin`, installs `buffdeck.desktop` with an icon and `Exec=buffdeck`, refreshes the desktop database, and installs the `buffdeck-msg` wrapper so it finds `buffdeck` on `PATH` (or uses `BUFFDECK_BIN`) with no hard-coded build path.
- `LICENSE` file and an "Install" section in `README.md` that matches the script.
- The archive layout (binary, `.desktop`, icon, README, LICENSE, `SHA256SUMS`) is fixed here; item 3 builds and publishes it.

**Done when:**
- On a clean test user, one command installs BuffDeck; the app menu entry opens the window; `buffdeck --version` prints the `Cargo.toml` version.
- `buffdeck-msg list` works from a new shell with BuffDeck running after the binary was moved.

### 3. CI and release pipeline with real gates

**Track:** Quality · **Priority:** P0 · **Size:** M (estimate) · **Needs:** 1, 2

**Why:** Today a release is a hand-run `cargo build --release`. Nothing checks format, lints, tests, or that the release binary starts, so one bad commit can reach the user unseen.
**Today:** No `.github/` folder, no CI config, no clippy or rustfmt gate, no `CHANGELOG.md`, no release tags. `Cargo.toml` has a release profile (`lto = "thin"`, `strip = true`). Rustfmt 1.11 and clippy 0.1.100 are installed locally; clippy warnings have not been cleared yet.
**Deliverable:**
- `.github/workflows/ci.yml`: on push and pull request, install the desktop build packages, run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo build --release`, and `scripts/e2e.sh all` (item 1), and upload the binary artifact.
- `.github/workflows/release.yml`: on tag `v*`, pack the item 2 archive with `SHA256SUMS`, and publish a GitHub Release with notes from `CHANGELOG.md`.
- `CHANGELOG.md` in "Keep a Changelog" style; one version source (`Cargo.toml`), shown in the UI rail and by `buffdeck --version`.
- Clear the current clippy warnings first, so the gate starts green.

**Done when:**
- A branch with a failing test or a clippy warning fails CI.
- Pushing tag `v0.2.1` creates a Release with the tarball and checksum.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` exit 0 on `main`.

### 4. Single-instance lock, clean shutdown, and session restore

**Track:** Foundation · **Priority:** P0 · **Size:** M (estimate) · **Needs:** none

**Why:** Two BuffDeck windows on one PC fight over the same files: the helper talks to the wrong process, and saved settings and messages can be overwritten. A window close should leave no stray CLI processes behind, and a restart should be able to bring the tabs back.
**Today:** There is no lock or single-instance check (`src/main.rs`, `src/app.rs`). `Control::start` (`src/control.rs`) rewrites `ctl.env` on every start, so a second instance takes the helper from the first. There is no quit hook in `src/app.rs`; tabs stop only on **END** or the tab close button. `README.md` says live sessions are not restored on exit.
**Deliverable:**
- A lock file in `<buffdeck_home>` (`instance.lock`) with PID and start time. A second launch prints or shows "BuffDeck is already running (pid N)" and exits with code 0 without touching `ctl.env`.
- One shutdown path for window close, SIGTERM, and SIGINT: stop every tab (or keep them when the user chose "keep tabs running"), remove `ctl.env`, remove the lock, and settle pending messages: queued messages with hold time left are kept for resume (item 6); the rest are saved as dropped with a clear reason.
- `restore.json` records which tabs were running, their folder and chat ID; the next start offers **RESTORE SESSION** on the Deck and resumes each tab with its chat.

**Done when:**
- Starting a second copy exits at once and the first copy still answers `buffdeck-msg list`.
- Closing the window leaves no `freebuff` child process; `ctl.env` and the lock are gone; a stale lock after `kill -9` is detected by PID.
- After a quit with two live tabs, **RESTORE SESSION** brings both back with their chat IDs.

### 5. Diagnostics core: log file, panic hook, `--doctor`, COPY DIAGNOSTICS

**Track:** Foundation · **Priority:** P1 · **Size:** M (estimate) · **Needs:** none

**Why:** When something fails on a user's PC (CLI will not start, a message drops, a peer is silent, a thread panics), the only clues are stderr lines that a desktop launch never shows. The user needs a log file and a one-click report.
**Today:** The app writes diagnostics with `eprintln!` (22 calls across `src/app.rs`, `src/control.rs`, `src/msg_cli.rs`) and nothing writes a log file. There is no panic hook and no troubleshooting section in `README.md`. `src/main.rs` has only `--fleet-json` and `msg`. `Config → ABOUT & SHORTCUTS` shows the version and config folder only.
**Deliverable:**
- Log file `<buffdeck_home>/logs/buffdeck.log` with time, level, area, and message; rotation keeps 3 files of about 1 MB; `BUFFDECK_LOG` sets the level (`error`, `info`, `debug`). A small `bd_log!` macro replaces app diagnostics and still prints to stderr in debug builds.
- Logged: app start and stop, CLI spawn and exit code, dropped queued messages with reason, message log loads, history scan errors, fleet bind errors, failed settings saves.
- Panic hook: appends the message and a backtrace (when `RUST_BACKTRACE=1`) to the log; the next start shows "BuffDeck closed after a crash · log: …".
- One `checks` module owns the health checks and returns rows `(name, state, detail, fix_kind)`: app version, CLI path and version, `tree-sitter.wasm`, login state and profile folder for each of the four slots, desktop data readable, bind tests for the fleet port and UDP 8790, `buffdeck-msg` helper in `<home>/bin` and on `PATH`, `ctl.env` state, `messages.json` parse state, config folder writable. `buffdeck --doctor` prints these rows as PASS/FAIL text and exits 0 when healthy, 1 with the reason when not. The CHECKUP card in item 13 renders the same rows; there is no second check list.
- **COPY DIAGNOSTICS** in Config copies a short text block: version, OS, CLI path and version (item 23), doctor rows, last 50 log lines. It never includes `msg_key`, tokens, prompts, or reply text. ABOUT shows the log path.
- A Troubleshooting section in `README.md` names the log path, `--doctor`, and the button.

**Done when:**
- A dropped message and a failed settings save each add one line to `buffdeck.log`; a `catch_unwind` test finds the panic line in the log.
- `buffdeck --doctor` exits 0 on this PC; with `BUFFDECK_CLI_BIN=/nonexistent` it exits 1 and names the problem.
- `--doctor` and the CHECKUP card in item 13 show the same rows from the `checks` module (no second list).
- The COPY DIAGNOSTICS text contains no value from `settings.json` `msg_key` and no `BUFFDECK_CTL_TOKEN`.

### 6. Offline mailbox with retry and backoff

**Track:** Messaging · **Priority:** P0 · **Size:** L (estimate) · **Needs:** none

**Why:** A busy PC, a closed app, or a short network drop loses the message today. The sender must retry by hand, and a reply that cannot be forwarded is lost.
**Today:** `handle_send` in `src/control.rs` makes one `POST /msg` attempt (3 s timeout) and drops the message on any failure. The reply-forward thread tries once, then calls `record_forward_failure`. `messages.json` stores pending and log rows only, with no attempt state or schedule.
**Deliverable:**
- One delivery state per outgoing message: `queued`, `sent`, `delivered`, `answered`, `dropped`, `expired`, with attempt count and last error saved in `messages.json`.
- A sender-side queue that retries with backoff (for example 5 s, 15 s, 45 s, 2 min, 5 min) until a hold deadline (`--hold N`, default 1 hour). It sends when the peer answers again, or drops with `no answer within N minutes` at the deadline.
- Queued messages are saved in `messages.json` and resume after a clean restart while their hold time is left; a message with no hold time left at shutdown becomes `expired` with a reason.
- The same retry for replies and drop notices that cannot reach the other PC on the first try.
- `buffdeck-msg list` and the FLEET card show `QUEUED · try 2 · next in 30s` and offer **SEND NOW**; **CANCEL** stops a queued message.

**Done when:**
- A unit test with a loopback peer that refuses the first connections shows delivery when the peer starts, with no second `ask`.
- A message past its hold deadline moves to dropped with the deadline reason in the log.
- Two-instance check: send to a peer while its fleet port is closed, open the port, and see the message arrive with no manual retry.

### 7. Signed LAN messages, pairing, and key storage

**Track:** Messaging · **Priority:** P0 · **Size:** L (estimate) · **Needs:** 1

**Why:** The shared key travels as a plain header over plain HTTP, an empty key accepts any LAN host, and any host that sees one request can send it again. Sender labels are trusted as sent.
**Today:** `handle_fleet_conn` in `src/fleet.rs` reads `X-BuffDeck-Key`; `remote_key_ok` in `src/control.rs` compares it as a plain string (`required.is_empty() || key == required`). `post_json_status` sends the key as a header. `msg_key` sits in plain text in `settings.json`. There is no pairing, signature, timestamp, or nonce check.
**Deliverable:**
- Per-peer pairing in **CONFIG → FLEET**: **PAIR PC** shows a 6-digit one-time code with a short expiry. The other PC enters the code; both sides derive and store a 256-bit per-peer key. Paired peers sign every `/msg` and `/msg-reply` request with HMAC-SHA256 over method, path, timestamp, and nonce.
- Receivers reject missing or wrong signatures, timestamps more than 60 s off, and reused nonces (kept for 2 minutes) with HTTP 403 and a clear reason.
- With no paired peer, LAN messages are off: an unpaired host cannot post messages even when SHARE ON LAN is on. `/fleet` stays readable for discovery, with an option to hide prompts and titles from the snapshot.
- Keys live in `peers.json` (mode 0600) or the OS keyring, never in `settings.json` or logs. Existing `msg_key` values migrate once.

**Done when:**
- Unit tests: a valid signature passes; a changed body, wrong key, stale timestamp, and reused nonce each get 403.
- Two-instance check: pairing succeeds once, then messages flow without typing a key again; an unpaired host is refused.
- `settings.json` has no `msg_key` after migration, and no key appears in the debug log.

### 8. Incremental, off-thread history and desktop scan

**Track:** Quality · **Priority:** P1 · **Size:** L (estimate) · **Needs:** none

**Why:** On a large history the app re-reads every chat and SQLite database on the UI thread every 2.2 to 6 seconds, and again at startup. That stalls the tick, wastes CPU, and delays the first paint.
**Today:** `AppView::tick` calls `desktop::scan()` and `desktop::merged_chats()` inline (`src/app.rs`). `merged_chats` calls `history::scan_history` (`src/desktop.rs`), which runs `parse_chat_dir` on every chat folder (`src/history.rs`) and reads the whole `run-state.json` (real files reach hundreds of KB). `desktop::scan` re-opens each project's SQLite database on every scan. Startup runs the same scan before the first frame.
**Deliverable:**
- Scan cache: remember the (mtime, size) of `chat-messages.json`, `log.jsonl`, `chat-meta.json`, `chat-title.txt`, and `run-state.json` per chat folder; re-parse only changed folders; always refresh chats of live tabs.
- One scan worker thread: the tick sends a scan request and reads the finished result by generation number; the UI thread does no disk or SQLite work.
- Startup shows the window first with a "Scanning…" state, then fills History, Stats, and Fleet.
- Read only the needed fields from large files (cap or stream `run-state.json`); skip SQLite databases whose files did not change.
- `examples/scan_bench.rs`: builds N synthetic chats and prints first-scan and steady-state scan time.

**Done when:**
- With 500 synthetic chats, steady-state scan time is at least 5× lower than the first scan.
- While a scan runs, tick gaps stay under 100 ms (measured in `scan_bench` or the `tabs` suite).
- The `tabs` suite still shows a changed chat within one scan interval; `cargo test` passes.

### 9. One owner for auto-replies, typed message states, one drop constructor

**Track:** Quality · **Priority:** P1 · **Size:** M (estimate) · **Needs:** none

**Why:** Auto-reply has two overlapping paths, the saved log state is a plain string, and drop rows are built by hand in 8 places. Each message change must touch them all, and they can drift apart.
**Today:** `auto_due` (a local flag in `tick`, `src/app.rs:1791`) with the `auto_reply_pending` and `auto_reply_since` fields and the `turn_answers` loop both call `finish_turn`. `LogEntry.state` is a `String` with `"answered"`, `"dropped"`, or `"retried"` (`src/control.rs`). Eight `Dropped { … }` literals live in `src/control.rs`, plus two in tests. The delivery decision `inject_ready` is in `src/app.rs`, but the queue it serves is in `src/control.rs`.
**Deliverable:**
- Remove the `auto_due` branch in `tick` and the `auto_reply_pending` and `auto_reply_since` fields; the per-turn `turn_answers` path is the only auto-reply owner.
- `enum LogState { Answered, Dropped, Retried }` saved as `answered`, `dropped`, `retried`; old `messages.json` files load unchanged.
- `Dropped::from_pending(&Pending, reason, at)` and `Dropped::bare(…)`, plus `LogEntry::from_dropped(&Dropped)`; every construction site uses them.
- Move the delivery decision (`inject_ready` and the 0.5 s gap) next to the queue (in `control.rs` or a new `delivery.rs`); `app.rs` only applies the returned action.

**Done when:**
- A grep shows one call path to `finish_turn` and no `auto_due`, `auto_reply_pending`, or `auto_reply_since`.
- A `messages.json` written before the change loads with the same answered and dropped rows (unit test).
- `Dropped {` appears only in the constructors and tests; `cargo test` passes.

### 10. Desktop notifications and an in-app notification center

**Track:** UX · **Priority:** P1 · **Size:** M (estimate) · **Needs:** none

**Why:** BuffDeck usually sits on another desktop workspace. Replies, finished turns, dropped messages, and offline peers happen when the user is not looking, so they go unseen.
**Today:** `toast()` stores one message that shows in the top bar for 7 seconds and is replaced by the next toast (`src/app.rs`). There are no desktop notifications and no event history; `Cargo.toml` has no D-Bus or notification crate. The FLEET rail badge shows only the count of waiting and dropped messages (`src/app.rs`).
**Deliverable:**
- A small `notify` module with one seam: by default it calls `gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications.Notify …` (no new crate needed; `gdbus` is at `/usr/bin/gdbus` on this PC), or runs the command in `BUFFDECK_NOTIFY_CMD` when set. Do not use `notify-send`: on this PC it fails with `symbol lookup error: undefined symbol: notify_notification_get_activation_app_launch_context`. It fires for: a reply to a message sent from this PC, a dropped message, a tab turn that ended while the BuffDeck window is not active, and a saved peer that went offline. Each event type has a switch in CONFIG.
- A bell in the top bar with an unread count. It opens a list of the last 50 events (time, account or PC, text, state) that also receives every toast.
- Clicking an entry in the bell list raises the window and opens the matching place: the DECK tab, FLEET → AGENT MESSAGES, or the HISTORY chat. Notification-server click actions are a follow-up that needs a session-bus listener; the bell list is the path that must work.
- Default quiet rule: desktop notifications fire only when the BuffDeck window is not focused; the bell always collects events.

**Done when:**
- A test with a fake notifier script set in `BUFFDECK_NOTIFY_CMD` records exactly one call for an auto-reply to an `ask` while the window is hidden, and zero calls while it is focused.
- The bell count drops to zero when the list is opened, and the list keeps entries after a screen switch.

### 11. Command palette and app-wide shortcuts

**Track:** UX · **Priority:** P1 · **Size:** M (estimate) · **Needs:** none

**Why:** Most actions need the mouse. The few shortcuts work only while a terminal has focus, so the user cannot switch screens, open the message box, or start a session from the keyboard.
**Today:** Key handling exists only in text inputs (`input_key`, `src/app.rs`: Enter, Esc, Backspace, Ctrl+Backspace, Ctrl+V) and in the focused terminal (`on_terminal_key`, `src/app.rs`: Alt+1..4, Ctrl+Shift+V). `main.rs` registers no key actions, and there is no palette or shortcut sheet.
**Deliverable:**
- `Ctrl+K` opens a command palette for the whole window. It searches one action registry: go to a screen, switch account tab, start, restart, or stop a session, focus the AGENT MESSAGE box, send clipboard text as a message to a chosen target, switch theme, toggle SHARE ON LAN, open the layout editor, cancel or retry a message, copy the current chat ID.
- Global shortcuts that work from any focus: `Ctrl+1`..`Ctrl+9` follows the screen rail order from the registry (five screens today; the MESSAGES screen from item 15 joins the same list and takes the next key), `Alt+1`..`Alt+4` for tabs at all times, `Ctrl+Shift+M` for the message box, `F1` for the shortcut sheet. Plain typing in a text input must never trigger a shortcut.
- The shortcut sheet (`F1`, owned here), the HELP overlay shell (item 13 adds the message reference), and the CONFIG → ABOUT & SHORTCUTS card list the keys from the same registry, so they cannot go out of date.

**Done when:**
- A unit test on the action registry checks that each action has a unique id, a title, and no duplicate key binding, and that palette search finds actions by partial words.
- Visible check: `Ctrl+K` opens the palette on every screen; Enter runs the selected action; Esc closes it and returns focus to where it was.

### 12. Full terminal: scrollback, search, selection and copy

**Track:** UX · **Priority:** P1 · **Size:** L (estimate) · **Needs:** none

**Why:** The terminal shows only the visible screen. Long agent answers, build logs, and errors scroll away and cannot be read, searched, or copied, which blocks serious daily use.
**Today:** `PtySession` parses output with `vt100` and returns only the visible screen grid in snapshots (`src/pty_session.rs`). `render_terminal` draws that snapshot with overflow hidden and no wheel handler (`src/views_deck.rs`). Copy exists only on the COPY CHAT ID, COPY THREAD ID, and share URL buttons; the terminal supports paste (Ctrl+Shift+V, right-click), not copy (`README.md` Current limits).
**Deliverable:**
- Per-tab line buffer of the last 5000 rows built from the parsed screen (text, colors, bold, underline) plus a "live" state; mouse wheel and PageUp/PageDown scroll it; `End` or a **BACK TO LIVE** chip returns to the bottom.
- Drag to select text across the grid (cell accuracy); `Ctrl+Shift+C` copies the selection as plain text with wrapped rows joined; a selection that spans scrolled content copies the right text.
- `Ctrl+F` opens a search bar over the buffer: highlight matches, show "n of m", Enter and Shift+Enter jump between matches, Esc closes it.
- The buffer holds only text for the current session; it is cleared on restart and never written to disk.

**Done when:**
- Unit tests cover the line buffer (trim at 5000 rows, rows kept across resizes) and selection extraction (single row, wrapped rows, reversed drag).
- With the real CLI, run a long answer, scroll up with the wheel, select 10 lines, press Ctrl+Shift+C, and paste into an editor: the text matches the screen.

### 13. First-run onboarding, CHECKUP card, and HELP overlay

**Track:** UX · **Priority:** P1 · **Size:** M (estimate) · **Needs:** 5, 11

**Why:** A new user sees empty panels and must read the README to install the CLI, sign in, and start. When something breaks (missing CLI, expired login, busy port, unreadable desktop data), the only clues are a 7-second toast or terminal text.
**Today:** `seen_welcome` is saved in settings (`src/config.rs`) but no screen reads it. DECK shows the launcher when a slot has no session (`src/views_deck.rs`). CONFIG has seven cards: CLI engine and accounts, Freebuff Desktop app, names, fleet, agent messages, appearance, about and shortcuts (`src/views_settings.rs`). There is no checkup view and no in-app help.
**Deliverable:**
- On DECK, when no slot has a running or logged-in account yet, show a 4-step checklist with live ticks: CLI installed → account signed in → working folder set → first session started. Each step has its one button. A "don't show again" link sets `seen_welcome`.
- A CONFIG → CHECKUP card renders the rows from the item 5 `checks` module as PASS/FAIL lines with detail text; it owns no check list of its own and may add UI-only rows (for example the onboarding steps). Each FAIL row gets a FIX button (open install, open tab, copy error). COPY DIAGNOSTICS from item 5 sits in the same card.
- A HELP overlay (`F1`): panel shell and shortcuts come from item 11; this item adds a one-page message reference (commands, targets, states).

**Done when:**
- With a fresh `BUFFDECK_HOME`, DECK shows the checklist with step 1 as the next action; after the CLI is installed and a slot logs in, ticks update without a restart.
- With `BUFFDECK_CLI_BIN=/nonexistent`, CHECKUP marks the CLI row FAIL and names the path.

### 14. History: search inside answers, filters, pins, notes, and export

**Track:** Workflow · **Priority:** P1 · **Size:** L (estimate) · **Needs:** none

**Why:** A user with four accounts cannot find the chat that gave a certain answer. History search looks only at prompts, titles, folders, and tools. There is no way to keep important chats, add a note, filter by account or date, or take a chat out of BuffDeck.
**Today:** `matches_query` (closure in `src/views_history.rs`) checks title, project, project root, prompts, tool names, and desktop metadata (model, effort, location, outcome), but not answers. Per-prompt answers already exist in `ChatSummary.turn_answers` (`src/history.rs`), yet the search ignores them. The detail pane has only RESUME IN TERMINAL and COPY CHAT ID / COPY THREAD ID; README "Current limits" says History has no delete, rename, export, or edit actions.
**Deliverable:**
- Search also matches answer text from the conversation, with the matching line shown in the list row.
- Filter chips for account, desktop or CLI, has-tools, and date range (today, 7 days, 30 days, all).
- Pins, tags, and a short note per chat, saved in `<buffdeck_home>/history_meta.json`; pinned chats sort first and show in the DECK launcher.
- An EXPORT button writes one chat to a Markdown file (prompts, answers, agents, tools, steps, tokens) in a chosen folder, and copies it to the clipboard.

**Done when:**
- A search for a word that appears only in an AI answer finds that chat.
- A pinned chat with a note is still pinned and annotated after a restart.
- EXPORT creates a readable `.md` file whose prompt and answer text matches the chat.

---

## Phase 2 — Everyday power

Items that turn a reliable app into a deck you reach for every day.

### 15. Message threads with context handoff and the MESSAGES screen

**Track:** Messaging · **Priority:** P1 · **Size:** L (estimate) · **Needs:** 1, 9

**Why:** A message is one prompt line with no link to its answer or follow-up. Users cannot pass context to another agent, and cannot read a conversation after it scrolls away.
**Today:** `incoming_prompt` in `src/control.rs` builds one prompt line from a message id; replies go back as one prompt line. `MsgRow` and `messages.json` hold flat rows with no thread id. FLEET shows five rows per group (`src/views_fleet.rs`) and `buffdeck-msg list` prints flat lists.
**Deliverable:**
- Every message carries a thread id. A reply, or `buffdeck-msg followup <id> "<text>"`, stays in the same thread; `--new` starts a new one. `ask` and `send` print `#<id> thread <tid>`.
- `--with-context` adds a short handoff block to the prompt: sender account, project folder, current chat title, last prompt, and last reply (capped, for example 600 characters).
- A MESSAGES screen (new rail item, added to the same screen list as the other screens so shortcuts, the command palette, and last-screen restore pick it up) lists threads by participants and state and opens a timeline: each prompt, attempt, drop reason, and answer, newest last, with a reply box that answers on the same thread.
- Filters and actions: by state (waiting, answered, dropped), by account or peer, text search, `COPY THREAD ID`, export one thread as Markdown, clear old log entries. `buffdeck-msg list --thread <tid>` prints the ordered timeline.

**Done when:**
- `buffdeck-msg ask a3 "..."` then `buffdeck-msg followup <id> "..."` produce one thread with two prompts and two answers in the MESSAGES screen.
- A dropped attempt, a retry, and the final answer all appear in the same thread timeline.

### 16. Finish the AGENT MESSAGE panel: conversation, in-panel cancel, follow-up

**Track:** UX · **Priority:** P1 · **Size:** M (estimate) · **Needs:** 15

**Why:** Today the panel shows one result at a time. HIDE only closes the strip, so the message keeps waiting and the user must go to FLEET to cancel it. The FLEET card shows five rows per group and only points to a terminal command for the rest.
**Today:** `panel_message` (`src/views_deck.rs`) has target chips, one WAITING strip whose HIDE button calls `cancel_ui_message_wait` (`src/app.rs`), and one `msg_reply` card. Pending messages can be cancelled only from the FLEET card's CANCEL button or `buffdeck-msg cancel`. The FLEET card shows 5 rows per group and "+N more … full list: buffdeck-msg list".
**Deliverable:**
- The panel keeps a conversation per target: each ask shows its text, state (waiting, answered auto-reply or reply, dropped with reason), and answer; newest at the bottom. WAITING rows have a CANCEL button that uses the same cancel path as FLEET and marks the row "cancelled by sender".
- The send path returns the message ID to the panel at once (a small `Control` lookup by id or a channel message), so the panel can cancel the exact pending message without a terminal. The waiting strip offers **CANCEL** and **HIDE**.
- On an answer, a **FOLLOW UP** button starts a follow-up on the same thread (item 15) for the same target.
- The "+N more" link on the FLEET card opens the MESSAGES screen from item 15.

**Done when:**
- Visible check: send two messages from the panel to a3, press CANCEL on the second in the panel: it shows "cancelled by sender" in the panel and on FLEET, and `buffdeck-msg list` agrees.
- After an answer, FOLLOW UP sends a message that lands in the same thread; the panel shows both answers.

### 17. Named teams and aggregated broadcasts

**Track:** Messaging · **Priority:** P1 · **Size:** M (estimate) · **Needs:** 15

**Why:** Asking several accounts today means typing `a3,a4,PC-B/a2` and reading one line per target. Nothing is saved and nothing is shown side by side in one view.
**Today:** Only `src/msg_cli.rs` splits comma targets; `ask` runs one request per target in threads and prints one line per target. There are no named groups in `settings.json`, and the DECK message box sends to one target (`send_ui_message`, `pick_message_target` in `src/app.rs`); multi-target sending from the panel is item 19. The loop guard allows 8 pending messages per target (`MAX_PENDING_PER_TARGET` in `src/control.rs`).
**Deliverable:**
- Named teams in `settings.json` and `buffdeck-msg team list|add|rm`, for example `@reviewers = a3,a4,PC-B/a2`. `ask` and `send` accept `@name` anywhere a target is accepted.
- A broadcast keeps one broadcast id and one thread per target. `ask @name` waits up to the timeout, then prints one summary: who answered, who is still pending, and who failed, with a short line per answer.
- The MESSAGES screen shows a broadcast group with each target's state and answer in columns.
- Teams are pickable wherever targets are picked: the COMPARE picker (item 19) and rule targets (item 26). One broadcast counts against each target's pending limit, and one broadcast allows at most 12 targets.

**Done when:**
- `buffdeck-msg ask @reviewers "Reply with exactly: ok"` with two live targets prints one summary with both answers and exits 0.
- One offline target gives a partial summary and exit 2 for that target only.
- A team with 13 targets is refused with a clear error.

### 18. Prompt library: saved prompts and snippets with fill-in fields

**Track:** Workflow · **Priority:** P1 · **Size:** M (estimate) · **Needs:** none

**Why:** Most agent work repeats the same long prompts (review this diff, write tests, summarize the folder). Today the user must retype or paste them every time, in every box.
**Today:** No template store exists. The AGENT MESSAGE box (`send_ui_message` in `src/app.rs`) and the NOW / AGENT TREE line boxes (`src/views_deck.rs`) accept plain typed text only.
**Deliverable:**
- A saved prompt list in `<buffdeck_home>/templates.json`: name, text, and optional `{{fields}}` such as `{{project}}` or `{{branch}}`.
- A picker in the AGENT MESSAGE box and the terminal line boxes: choose a prompt, fill its fields in one small form, then send or insert it.
- A TEMPLATES card in CONFIG to add, edit, reorder, and delete prompts, with import and export of the whole list.
- `buffdeck-msg ask --template <name>` and `send --template <name>` fill fields from `key=value` words.

**Done when:**
- A prompt with `{{x}}` sent from the panel arrives at the target with the typed value in place of the field.
- The list survives a restart, and export then import gives the same list.
- A unit test covers field filling, including a missing field (clear error, nothing sent).

### 19. Compare answers: ask several accounts at once from the panel

**Track:** Workflow · **Priority:** P1 · **Size:** M (estimate) · **Needs:** 16, 17

**Why:** The value of four accounts is comparing models and accounts on the same task. The helper can already send to `a3,a4` at once, but the DECK panel sends to one target and shows one reply, so the user cannot compare side by side.
**Today:** `buffdeck-msg ask a3,a4 "..."` fans out over threads in `src/msg_cli.rs`, and the message log keeps each answer (`src/control.rs`). The AGENT MESSAGE panel picks one chip (`msg_target` in `src/app.rs`, `panel_message` in `src/views_deck.rs`) and `send_ui_message` starts one ask.
**Deliverable:**
- The target chips allow two or more selected targets (a **COMPARE** mode); one SEND starts a separate ask for each target (teams from item 17 can be picked too).
- A comparison card in the panel: one column per target with its answer, time to answer, and state (answer, no reply yet, not sent); each column can be copied or used as the base of a follow-up.
- The run is recorded in the message log, with the shared prompt linked to each answer.
- A shared timeout setting for the compare, and a STOP button that cancels all waiting asks of that run from the panel.

**Done when:**
- Sending to a3 and a4 from the panel shows both answers in the card, and `buffdeck-msg list` shows both answered entries.
- If one target is offline or not logged in, the other answer still shows and the failed column shows the error text.

### 20. Budgets and alerts for tokens and credits

**Track:** Workflow · **Priority:** P1 · **Size:** M (estimate) · **Needs:** 10

**Why:** Heavy multi-account use has no cost guard. The user sees totals after the fact but cannot set a daily token budget or get a warning before an account burns through a plan.
**Today:** `compute_stats` in `src/stats.rs` sums `prompt_tokens` and `credits`, and `StatsSummary.today_tokens` exists; nothing compares them to a limit. README notes that tokens are estimated from step context counts, not exact billing.
**Deliverable:**
- Budget settings in CONFIG: a daily token budget, an optional per-account daily budget, and a monthly credits budget; stored in `settings.json`.
- Stats shows progress bars (used, limit, percent, remaining) on the KPI tiles and on each account row, with a clear "estimate" label.
- One toast and one desktop notification (item 10) when a budget reaches 80% and 100% in a day or month; reset on the next local day or month.
- An optional "warn before sending" switch: the AGENT MESSAGE box shows a warning line when the target account is already over its daily budget (the send is still allowed).

**Done when:**
- A budget set to a low value shows the correct percent, and crossing 80% shows one alert, not a repeat on every tick.
- Alerts fire again after the day changes, and settings survive a restart.
- Unit tests cover percent calculation, threshold edge cases, and day rollover.

### 21. Today digest and a flexible Stats window

**Track:** Workflow · **Priority:** P2 · **Size:** M (estimate) · **Needs:** none

**Why:** The Stats screen has a fixed 14-day window and no summary a user can paste into a standup or notes file. The deck knows the day's tokens, tools, top project, and message results, but does not tell the story.
**Today:** `compute_stats(&chats, 14)` is called with a fixed 14 (`src/app.rs`, `src/main.rs`), and `src/views_stats.rs` draws its charts over that window only. Message totals live in the control log (`src/control.rs`); no digest card or export exists.
**Deliverable:**
- A range switch on Stats: 7, 14, and 30 days (the `n_days` argument of `compute_stats` already supports it).
- A TODAY DIGEST card at the top of Stats: sessions, prompt tokens, tool calls, top project, busiest account, and messages answered, waiting, and dropped today.
- A COPY DIGEST button that puts a short plain-text Markdown summary on the clipboard.
- A credits trend line beside tokens when credits exist, with the same "estimate" label.

**Done when:**
- Switching the range changes chart values and keeps the selection until BuffDeck closes.
- Digest counts match the KPI tiles and `buffdeck-msg list` totals for the same day.
- COPY DIGEST puts readable text on the clipboard with the same numbers.

### 22. Remember window size, position, and last screen

**Track:** Foundation · **Priority:** P1 · **Size:** S (estimate) · **Needs:** none

**Why:** A daily-use window should reopen where the user left it. Now it jumps to the same fixed place on every start.
**Today:** `src/main.rs` hard-codes `origin(70, 48)` and `size(1520, 950)`. `README.md` states the window does not save or restore its size or position.
**Deliverable:**
- Save window bounds after a move or resize (debounced, about 1 second) in `ui_state.json` in `<buffdeck_home>`, separate from `settings.json`.
- On start, restore the bounds, clamped to the visible area of a connected display. If the saved display is gone, center on the main display with the default size.
- Restore the last screen from the screen list (Deck, Fleet, Stats, History, Config, and MESSAGES once item 15 lands) and the active account tab. A corrupt or missing `ui_state.json` silently falls back to defaults.

**Done when:**
- Move and resize the window, close, start again: the window returns at the saved bounds; a saved position far off-screen clamps back into view; an invalid `ui_state.json` does not stop startup.

### 23. CLI engine manager: detect the real version and offer safe updates

**Track:** Foundation · **Priority:** P1 · **Size:** M (estimate) · **Needs:** none

**Why:** Freebuff CLI updates arrive often, and BuffDeck's installer is frozen at one pinned release. The Config screen also claims a version it did not check.
**Today:** `do_install_cli` (`src/app.rs`) downloads one fixed URL and SHA-256 for v0.2.39, and `Config → CLI ENGINE & ACCOUNTS` shows `installed · v0.2.39 verified` whenever the file exists (`src/views_settings.rs`; `README.md` admits it does not check the real version). There is no update check, no rollback, and no guard against replacing the binary while tabs are running.
**Deliverable:**
- A release manifest file (`cli-release.json`: version, URL, SHA-256) and an installer that reads it, so a version bump is a one-line data change.
- Show the real installed CLI version: run `freebuff --version` with a timeout (confirm the flag when building this; fall back to the CLI's recorded version or `unknown`), cache the result, and show `vX · update available` in Config when the manifest is newer.
- Update flow: refuse while a tab is running (clear message plus **STOP TABS AND UPDATE**), download to a temp folder, verify SHA-256, keep the old binary as `freebuff.prev`, then swap. **ROLL BACK** restores `freebuff.prev`.
- An optional daily background check (settings toggle, off by default) that only shows a banner; it never installs without a click.

**Done when:**
- Config shows the version printed by the binary, not the hard-coded string; a manifest with a wrong SHA-256 is rejected and the current binary stays.
- After an update, the Config status and `freebuff.prev` match the manifest and the old version; an update attempt with a live tab is refused.

### 24. Readability and comfort: UI scale, contrast, focus, motion

**Track:** UX · **Priority:** P2 · **Size:** M (estimate) · **Needs:** none

**Why:** Text is small and fixed (9–11.5 px in side panels and messages), dim labels sit at low contrast on dark cards, keyboard focus is visible only in text inputs, and pulsing dots animate all the time. Long sessions get tiring, and some users need larger or calmer UI.
**Today:** Font sizes are fixed pixel values in each view (for example `src/views_common.rs`, `src/widgets.rs`); the three palettes are constants in `src/theme.rs`; inputs draw a focus border (`src/views_common.rs`) but buttons and chips have hover styles only; the layout editor handles order, hidden panels, and width only (`src/views_deck.rs`). No scale setting, no reduce-motion option.
**Deliverable:**
- A UI scale setting (90, 100, 110, 125%) that scales every size and the terminal font from one root factor, saved in `settings.json` and applied on start.
- A contrast pass for all three themes: raise `muted` and `faint` to a stated minimum contrast ratio (4.5:1 for body text, 3:1 for large text and state dots) and give every clickable control a visible keyboard focus outline.
- A "reduce motion" switch that stops pulsing dots, blinking carets, and animated chart draws; a live preview tile block in CONFIG → APPEARANCE.
- Minimum hit areas: 28 px rows for messages and toolbars; truncated labels get hover text with the full value.

**Done when:**
- A contrast test computes ratios for the palette pairs used for text and fails if any pair is below its stated minimum.
- A headless screenshot at 125% shows the DECK and FLEET screens with no clipped button or card text, and the setting survives a restart.

### 25. Backup, import, and reset for BuffDeck setup

**Track:** Foundation · **Priority:** P2 · **Size:** S (estimate) · **Needs:** none

**Why:** Moving to a new PC, sharing a setup, or clearing a broken state should not mean hand-editing JSON in `~/.config/buffdeck`.
**Today:** Settings live in `~/.config/buffdeck/settings.json`; account labels, peers, layout, and `msg_key` are inside it, and the message log is in `messages.json`. There is no export, import, or reset in `src/views_settings.rs`.
**Deliverable:**
- A **BACKUP & RESET** card in Config. **EXPORT SETUP** writes a JSON file: settings (theme, PC name, labels, peers, removed peers, layout, layout version) and optionally the message log. It excludes `msg_key` by default (a checkbox includes it) and never includes CLI credentials or `ctl.env`.
- **IMPORT SETUP** reads such a file, shows what will change, writes a timestamped backup first, then applies it.
- **RESET** clears settings, layout, UI state, and the message log back to defaults after a typed confirmation. CLI profiles under `~/.config/buffdeck/profiles` and `~/.config/manicode` stay untouched.

**Done when:**
- Export, reset, import brings back PC name, labels, peers, layout, and message log; the exported file contains no credential text and no `msg_key` unless the box is ticked; reset keeps the CLI binary and logged-in profiles.

---

## Phase 3 — Fleet & ecosystem

Items that make BuffDeck a multi-PC, multi-agent platform.

### 26. Rules: run a prompt when a tab goes idle, ends, or on a schedule

**Track:** Workflow · **Priority:** P1 · **Size:** XL (estimate) · **Needs:** 10, 15, 18

**Why:** Handoffs between accounts ("when a3 finishes, send the result to a4"; "every morning at 09:00 send the triage prompt") are the point of a multi-agent deck, but today the user must watch the tabs and act by hand.
**Today:** The app tick in `src/app.rs` already detects working-to-idle changes (`live[slot].working`, the `working_changed` branch) and `Control::handle_send` in `src/control.rs` sends messages; there is no rule or schedule store. `chrono` is already a dependency for local time.
**Deliverable:**
- Rules stored in `<buffdeck_home>/rules.json`: trigger (tab idle, tab ended, daily at HH:MM), target, action (send message or send a template from item 18, start session), cooldown, enabled.
- A RULES card in CONFIG: list of rules with last run, run count today, enable switch, and delete button.
- Safety limits: a rule fires at most once per cooldown (default 5 minutes) and at most 20 times a day; each run is noted in the message log with the rule name; a toast and one desktop notification (item 10) show when a rule fires or is refused.
- Schedule checks run in the app tick using local time; a missed time while BuffDeck is closed does not fire later in a burst. Rules never fire while a rule's own target is working, unless the trigger is `tab ended`.

**Done when:**
- A rule "a3 idle → send template X to a4" fires once when a3 ends a turn, and not again inside the cooldown; disabling it stops it.
- A daily rule fires at the set local minute and runs at most once that day.
- Unit tests cover trigger matching, cooldown, and the daily cap; rules survive a restart.

### 27. Remote start, stop, and restart with permission and approval

**Track:** Messaging · **Priority:** P2 · **Size:** M (estimate) · **Needs:** 1, 7

**Why:** FLEET cards for other PCs are read-only. A user must send a message to wake a remote tab and cannot stop a remote run from this PC.
**Today:** Peer cards in `src/views_fleet.rs` show status only. `handle_remote_msg` in `src/control.rs` calls `queue_start` for an idle remote tab when a message arrives. There is no control endpoint on the fleet server and no per-peer permission level.
**Deliverable:**
- Per-peer trust level in CONFIG → FLEET: `status only`, `messages`, or `control`. Levels are stored per paired peer and can be lowered at any time.
- A signed `POST /ctl-action` endpoint on the fleet server with actions `start`, `restart`, `stop`, and `cancel-message`. It uses the item 7 signature and replay checks, a 5 s rate limit per peer, and refuses accounts that are not logged in.
- Peer cards on FLEET show **START**, **RESTART**, and **STOP** when the peer allows control. With approval on, the remote PC shows a toast and an Approve/Deny strip in FLEET with the peer name and action; nothing runs before **APPROVE**.
- Every remote action lands in the message log as an entry (`action`, peer, slot, approved or denied).

**Done when:**
- Two-instance test: a request from a `status only` peer gets 403 and no tab starts.
- With `control + approve`, the remote tab starts only after **APPROVE**; **DENY** records a denied entry.
- The log shows action, peer, slot, and result for each request.

### 28. Message attachments: hand a file to an agent

**Track:** Messaging · **Priority:** P2 · **Size:** M (estimate) · **Needs:** 7, 15

**Why:** Agents often need the file itself (a diff, a log, a document), not just words about it. Today the user must copy files to the other PC by hand before sending a task.
**Today:** A message is one text line cut at 2000 characters (`MAX_MESSAGE_CHARS` in `src/control.rs`); `incoming_prompt` has no path or file field, and the LAN message body carries JSON with text only. No attachment code exists.
**Deliverable:**
- `buffdeck-msg send <target> "<text>" --file <path>` (repeatable, up to 5 files, 25 MB each) copies the files into `<buffdeck_home>/inbox/<message-id>/` on the receiving PC (or the same PC) and adds their paths to the prompt line, without counting paths toward the 2000-character text limit.
- Remote transfer: the sender streams each file to a new signed endpoint `POST /msg-file?message=<id>&name=<n>` (same pairing and replay checks as item 7). The receiver validates the message first, writes only inside the inbox folder with plain names, and stores files with mode 0600.
- Inbox cleanup: files are removed after 7 days (setting) or when the user clears the thread; the MESSAGES timeline lists file names with sizes and a COPY PATH action; FLEET rows show a paperclip count.

**Done when:**
- Two-instance test: send a 1 MB file with a message; the receiving PC has the same bytes at the path named in the prompt; a bad signature is refused with 403 and writes no file.
- A file over 25 MB or a 6th file is refused before anything is sent.
- A file name with `../` or a leading slash is rejected with a clear error and writes nothing.

---

## Suggested build order

The phase tags show what "finished" requires. The steps below are one good order to build it in. Steps are build order and phases are release tiers, so one Phase 1 item (14, History search) lands in step 5 because nothing depends on it.

| Step | Items | Notes |
| --- | --- | --- |
| 1. Ship and test | 1, 2, 3 | Items 1 and 2 are file-disjoint and can run in parallel: 1 owns `scripts/fake-freebuff`, `scripts/e2e.sh`, and `examples/`; 2 owns `scripts/install.sh`, `packaging/`, `LICENSE`, `--version` in `src/main.rs`, and the README install section. Item 3 comes after both. |
| 2. Trust the core | 4, 5, 9, 8 | Serial, one owner at a time: all four touch `src/app.rs` or `src/control.rs`. Lifecycle first, then logging (touches every file), then the message-state cleanup (item 9) before any new message feature, then the scan worker. |
| 3. Reliable messaging | 6, 7, 15, 17 | Mailbox first, then signing and pairing; both add cases to the `lan` suite from item 1. Then threads and teams. |
| 4. Daily driver | 10, 11, 12, 16, 13, 22, 24 | Notifications and palette first, then the terminal, the panel (after threads), onboarding, window bounds, and readability. |
| 5. Workflow power | 14, 18, 19, 20, 21, 26 | History search, templates, compare, budgets, digest, and rules last (rules need templates and notifications). |
| 6. Fleet finish | 27, 28, 23, 25 | Remote actions and attachments need pairing (item 7) and threads (item 15). CLI manager and backup/reset round out the settings. |

Parallel rules that held up in this project:

- One owner per shared file. `src/app.rs`, `src/control.rs`, and `src/views_*.rs` are touched by many items, so they rarely run in parallel with each other.
- File-disjoint pairs that can run together: the test harness (item 1) next to packaging (item 2); the terminal work in `src/pty_session.rs` (item 12) next to History work in `src/views_history.rs` (item 14); docs and `README.md` updates next to any code item that does not change the same section.
- Write the interface first when two items meet: for example, item 15 fixes the thread id and timeline data shape before items 16, 17, 26, and 28 build on it.

Shared contracts to fix before parallel cards:

- **Action registry and screen list (item 11):** every screen, shortcut, and palette action reads from it; item 15 adds MESSAGES to the same list.
- **`checks` module (item 5):** one row type `(name, state, detail, fix_kind)` serves `--doctor`, CHECKUP, and COPY DIAGNOSTICS.
- **`LogState` enum and message constructors (item 9):** fix before items 6, 7, 15, 16, and 17 touch the message log.
- **Thread id and timeline shape in `src/control.rs` (item 15):** fixed before items 16, 17, 26, and 28 build on it.
- **Scan result with a generation number (item 8):** the tick reads results only by generation.

## Out of scope for now

These are deliberate limits, not missing pieces:

- **Windows and macOS builds.** BuffDeck uses Linux APIs and the current GPUI Linux stack.
- **A cloud relay or internet messaging.** Fleet and messages stay on the local network by design.
- **Silent installs or silent remote actions.** Every CLI update needs a click; every remote action obeys the peer's trust level and approval switch.
- **Exact billing or metering.** Token and credit numbers stay estimates from local step counts.
- **Editing Freebuff Desktop threads.** Desktop data stays read-only; only CLI chats can be resumed and managed.
- **Syncing settings between PCs through a server.** Export and import (item 25) covers moving a setup.
- **A self-updater for BuffDeck itself.** The release pipeline (item 3) makes updates predictable; an in-app update check can follow after the first tagged release.

## Working notes

- One item is one build card with one owner. Its **Done when** lines are the acceptance checks; do not close it until all of them pass on the real tree.
- Keep `cargo test` green and commit per item. Run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` once item 3 sets the gates.
- Every item that touches the message router or LAN adds or extends a `lan` suite case in item 1.
- When an item needs a fact this document does not settle (a CLI flag, a D-Bus call, a GPUI API), verify it in code or with a quick probe before you write the card.
