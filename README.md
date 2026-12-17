# BuffDeck

BuffDeck is a native Linux desktop control deck for Freebuff. It runs the official Freebuff CLI in real terminal tabs. It also reads local chat history, shows live work in one window, and links several PCs on the same local network (LAN) into one Fleet view.

BuffDeck has five screens: **Deck**, **Fleet**, **Stats**, **History**, and **Config**. It can also pass short messages between agents on the same PC or across LAN PCs.

- Native Rust desktop UI, built with `gpui-kit` 1.0.0.
- Four Freebuff CLI account slots per PC.
- A real pseudo-terminal (PTY) for each live CLI session.
- Unified history for CLI accounts and the Freebuff Desktop app.
- LAN Fleet discovery, read-only status snapshots, and optional agent messages.
- Three themes: Neon Void, Midnight, and Daylight.

BuffDeck has no backend server of its own and sends no usage or tracking data. Its data stays on the PC or on your LAN. The only external calls are the CLI installer download and the Freebuff CLI itself.

## Contents

- [Setup](#setup)
- [The five screens](#the-five-screens)
  - [Deck](#1-deck)
  - [Fleet](#2-fleet)
  - [Stats](#3-stats)
  - [History](#4-history)
  - [Config](#5-config)
- [Agent-to-agent messages](#agent-to-agent-messages)
- [Files and configuration](#files-and-configuration)
- [Architecture](#architecture)
- [Current limits](#current-limits)

---

## Setup

### Requirements

- **Linux desktop.** BuffDeck targets Linux and uses Linux APIs for the host name, machine ID, file permissions, and signals. The built binary links dynamically to `libxcb`, `libxkbcommon`, and `libxkbcommon-x11`.
- **Rust toolchain with Rust 2024 edition support** (Rust 1.85 or newer). The current tree was built with `cargo 1.100.1` and `rustc 1.100.1`.
- **Native build tools.** Install a C compiler, `pkg-config`, and the desktop development packages that GPUI needs for your distribution. GPUI is the Rust interface toolkit behind `gpui-kit`. These packages normally include X11/XCB, xkbcommon, fontconfig, and Wayland development packages. SQLite is compiled into the binary through `rusqlite` with the `bundled` feature, so a system SQLite development package is not required.
- **CLI installer tools.** The built-in installer uses `bash`, `curl`, `sha256sum`, `tar`, and `mktemp`.
- **A Freebuff account.** Network access is needed to download the CLI and complete browser login.
- **Optional fonts.** The UI asks for `Adwaita Sans` for interface text and `JetBrainsMono Nerd Font` for terminal and label text. If they are missing, the system font fallback is used.
- **Optional desktop app data.** If the Freebuff Desktop app has data at `~/.config/freebuff-desktop`, BuffDeck reads it automatically.

### Build and run

From the BuffDeck directory:

```bash
cargo build --release
./target/release/buffdeck
```

For a debug build:

```bash
cargo run
```

Run the tests with:

```bash
cargo test
```

`cargo test` runs 9 tests: the agent message router (local and remote routing, busy-target auto-replies, message keys, reply address checks, the loop guard, cancel and retry, and the saved message log), chat history parsing (including steered turns), message target helpers (3), prompt delivery timing, and layout migration (3).

The window opens at 1520 × 950 pixels, at position (70, 48). The window is resizable. BuffDeck does not save or restore the window size or position.

### Install the Freebuff CLI and sign in

BuffDeck does not include the Freebuff CLI. It starts the official CLI binary and uses its normal login and history files.

1. Start BuffDeck.
2. If the CLI is missing, open **CONFIG → CLI ENGINE & ACCOUNTS** and click **INSTALL FREEBUFF CLI v0.2.39**. Or click the start button and follow the prompt to Config.
3. The installer downloads the Linux x64 archive (about 52 MB) from `codebuff.com`, checks its SHA-256 digest, and copies `freebuff` plus `tree-sitter.wasm` to `~/.config/manicode/`.
4. Go to **DECK**. Type a working folder. Click **START SESSION**.
5. If the CLI asks you to log in, press Enter in the terminal and finish the login in your browser. BuffDeck reads the account email from `credentials.json` and marks the account as logged in.
6. Repeat for other accounts if needed. Each slot has its own CLI profile folder:
   - Account 1 uses `~/.config/manicode`.
   - Accounts 2, 3, and 4 use `~/.config/buffdeck/profiles/account-N/freebuff`.

You can also install the CLI yourself. Put the official `freebuff` binary and `tree-sitter.wasm` in `~/.config/manicode/`, make `freebuff` executable, and start BuffDeck. To use another binary path, set `BUFFDECK_CLI_BIN`. BuffDeck still looks for `tree-sitter.wasm` in `~/.config/manicode/` when you set that variable, so keep that file in the default folder.

### Connect the Freebuff Desktop app (optional)

No setup is needed. BuffDeck scans `~/.config/freebuff-desktop` in read-only mode. It reads the account email from `state.json`, project metadata from `project.json` files, and thread rows from each project's SQLite database.

Set `BUFFDECK_DESKTOP_HOME` to read a different folder.

### Use Fleet and agent messages on a LAN (optional)

1. On each PC, open **CONFIG → FLEET** (or use the strip on the Fleet screen) and turn on **SHARE ON LAN**.
2. Allow TCP port `8791` (or your chosen fleet port) and UDP port `8790` on the local network and in the host firewall.
3. BuffDeck PCs on the same LAN find each other automatically. You can also add a peer by hand as `host` or `host:port`.
4. For agent-to-agent messages across PCs, set the same **MESSAGE KEY** in **CONFIG → AGENT MESSAGES** on every PC. An empty key accepts messages from any LAN host while sharing is on.

Fleet and agent messages work only over the local network. They do not use the internet.

### Command line

```text
buffdeck                  Open the desktop window
buffdeck --fleet-json     Print this PC's fleet snapshot as JSON and exit
buffdeck msg <command>    Internal helper entry point used by buffdeck-msg
```

`--fleet-json` loads your saved settings, scans CLI history and Freebuff Desktop data, builds a snapshot with no live sessions, and prints pretty JSON. It does not open a window.

---

## The five screens

All screens share one shell:

- **Top bar:** BuffDeck mark, PC name chip, live status chip, online peer count, toast message, clock, and date.
- **Left rail:** **DECK**, **FLEET**, **STATS**, **HISTORY**, and **CONFIG**, plus a live-status dot and the version number.
- **Themes:** Neon Void is the default dark neon palette. Midnight is a muted dark theme. Daylight is a light theme with a dark terminal. The active theme applies to the whole window.

### 1. Deck

Deck is the terminal and live-session workspace.

#### Account tabs and start button

The tab bar has one tab for each of the four account slots. A tab shows the account label, a status dot, and a status line:

- `not logged in` or `not running` when no session exists.
- `idle · <model>` for a live idle session.
- `working · <elapsed>` while work is detected.
- `ended · restart` when the CLI process has stopped.

Each live tab has a close button that terminates its CLI process. The **START** button starts the active slot, or the next free slot when the active slot is already running. In a focused terminal, `Alt+1` through `Alt+4` switch account tabs.

#### Session launcher

When an account has no live session, Deck shows a launcher instead of a terminal:

- Account number, label, login state, email, and profile folder.
- **WORKING FOLDER** input and **START SESSION** button.
- Up to three recent chats for that account, each with a **RESUME** button.
- A warning when the CLI binary is missing, with a link to Config.

`~` and `~/...` expand to your home folder. If a typed folder does not exist, BuffDeck shows a warning and falls back to `~/Work` (or your home folder if `~/Work` does not exist). The last working folder is saved in `settings.json`.

#### Terminal

A live session runs the official Freebuff CLI in a real PTY.

- Rendered terminal size is 30–240 columns by 8–80 rows. It resizes when the window or sidebar changes.
- The CLI receives `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=BuffDeck`, its own `FREEBUFF_CONFIG_DIR`, `BUFFDECK_SLOT`, `BUFFDECK_HOME`, and a `PATH` that includes the BuffDeck helper folder.
- **Resume** starts the CLI with `--continue <chat-id>` in the chat's project folder when that folder still exists.
- Click the terminal to give it keyboard focus. A focused terminal has a colored border and a cyan cursor.
- **Right-click** pastes clipboard text into the CLI. `Ctrl+Shift+V` also pastes.
- Arrow keys, function keys, navigation keys, modifiers, application cursor mode, and bracketed paste are encoded for the terminal.
- When the CLI exits, the terminal stays visible behind a **SESSION ENDED** banner with the exit code and a **RESTART** button. Restart continues the current chat when one is known.

#### Right sidebar and panels

The sidebar inspects the active account. The `A1`–`A4` chips at the top switch the inspected account and the active tab. Use the **PANELS** button in the tab bar to show or hide the whole sidebar.

The four panels are:

- **AGENT MESSAGE** — Sends a task to another account on this PC or to an account on an online LAN PC, and shows the reply. Target chips show each other logged-in account and online PC account (a dot shows working or live). Type in the message box and click **SEND** or press Enter. While it waits for an answer, a **WAITING FOR REPLY** strip shows the target and the time, with a **HIDE** button. **HIDE** only closes the strip: the message stays pending, a late reply still appears in the panel, and **CANCEL** in the FLEET card stops the message. The result card shows `REPLY` / `AUTO-REPLY` with the sender label, `NO REPLY YET` after the normal ask time (the message stays pending), or `NOT SENT` with the error. The panel footer points to FLEET → AGENT MESSAGES for waiting, dropped, and answered messages.
- **NOW** — Live status, account, login email, model and reasoning effort, working folder, context-window use, and the last prompt. The context bar is lime below 50%, amber below 78%, and rose from 78% up. Buttons: **MESSAGE** opens a short message box that types a line and Enter into this CLI terminal, **HISTORY** jumps to the current chat in History, and **END** stops the session. When the account has no live session, NOW shows the last known project and prompt from history and a start button.
- **AGENT TREE** — Shows the main agent and subagents from the current chat log. Select an agent to see its steps, context tokens, tool calls, duration, and top tool chips. Controls: **FOCUS** returns to the terminal, **MESSAGE** opens the message box with `@<agent-name> ` prefilled for the CLI terminal, and **SEND ESC** sends an Escape byte to the CLI. These controls are best-effort because the CLI owns its agents.
- **PULSE** — Run numbers for the active chat: current run time or last run duration, steps, tool calls, prompt tokens, credits, context growth over the last 28 steps, and up to six top tools.

The pencil button opens the **layout editor**. In edit mode you can move panels up or down, hide a panel, add a hidden panel back, reset the layout, and finish editing. Drag the divider to change the sidebar width (about 300–620 pixels). The default layout shows AGENT MESSAGE and NOW open and leaves AGENT TREE and PULSE collapsed; the default width is 360 pixels.

#### How BuffDeck decides that a session is working

The CLI does not provide a live status event stream. BuffDeck infers status from local files and terminal output. A live session counts as working when its chat log has an open step, or when both the chat file changed in the last 2.6 seconds and the terminal produced output in the last 1.1 seconds. This is a heuristic and can lag or flash during pauses.

---

### 2. Fleet

Fleet shows every known PC, its CLI accounts, and its Freebuff Desktop app in one place.

#### KPI tiles

- **PCS ONLINE** — This PC plus LAN peers that answered the last poll.
- **WORKING NOW** — Live CLI sessions detected as working, plus one count for each PC whose Freebuff Desktop app is working.
- **TODAY TOKENS** — Prompt tokens for today across this PC and online peers, derived from local CLI history.

#### Sharing strip

The strip above the PC cards shows one of three states:

- **Sharing on:** shows the local URL such as `http://192.168.1.20:8791/fleet`, a **COPY** button, and **STOP SHARING**.
- **Sharing failed:** shows the bind error and **STOP SHARING**.
- **Sharing off:** shows **SHARE ON LAN**.

#### Agent messages card

Below the sharing strip is the **AGENT MESSAGES** card. It shows this PC's message data, the same data as `buffdeck-msg list`. Sender labels on this card leave out this PC's name:

- Count pills: **WAITING**, **DROPPED**, and **REPLIES** (answered messages in the saved log).
- **WAITING FOR A REPLY · CANCEL TO STOP** rows, longest waiting first: sender → target, waiting age, message ID, **CANCEL** button, note (`auto-reply when the turn ends`, `queued · auto-reply when the turn ends`, or `waiting for the other PC`), and a short message preview. **CANCEL** stops waiting and moves the message to the dropped list with reason `cancelled by sender`.
- **DROPPED · RETRY TO SEND AGAIN** rows, newest first: sender → target, age, message ID, **RETRY** button, the drop reason, and a short preview. **RETRY** sends the same text again with a new message ID (send without waiting) and marks the old entry as retried, so it cannot be sent twice. The button appears only when the message started on this PC and still has its saved text; a message from another PC must be retried there.
- **RECENT REPLIES · SAVED IN messages.json** rows, newest first: sender → target, age, message ID, `auto-reply` or `reply`, the answer text (first 300 characters), and the original prompt.
- The card shows up to five rows in each group. If more rows exist, it shows `+N more` and points to `buffdeck-msg list` for the full list.
- When this PC has any waiting or dropped message, the **FLEET** item in the left rail shows a small count badge.

#### Machine cards

Below the agent messages card, the first machine card is always **THIS PC**. Cards for peers show a **PEER** badge, their address, host name, version, and last poll time. Each card contains:

- A header with PC name and status: working count, desktop working, live and idle, no live sessions, or `OFFLINE · STALE DATA`.
- One account card for each of the four slots:
  - Account name, slot label, email or login state, and status (`WORKING`, `IDLE`, `OFFLINE`, or `UNKNOWN` when stale).
  - Project folder and model pill.
  - Context bar in lime, amber, or rose.
  - Last prompt with time.
  - Up to three agents with state and step count.
  - A **START** button on this PC when the slot has no live session.
- A **FREEBUFF DESKTOP** strip when desktop data exists: account email, active thread title, project, model, effort, project/thread/today counts, and status (`WORKING`, `LAST FINISHED`, `LAST FAILED`, `IDLE`, or `UNKNOWN` when stale).
- A footer with today's tokens, tool calls, and total chats.

If a peer was known before but does not answer now, BuffDeck keeps its last snapshot and marks it **STALE**. If no snapshot was ever received, it shows an offline card with the error and a **REMOVE** button.

#### Peer discovery and polling

- While **SHARE ON LAN** is on, a PC sends a UDP beacon on port `8790` about every 1.8 seconds. The beacon carries a hashed beacon ID, PC name, fleet port, and version.
- A receiving PC verifies a new beacon by requesting `GET /fleet` from the announced port and checking that the beacon ID matches. Verified PCs are added as peers automatically.
- A peer seen at a new address replaces the old address for the same beacon ID.
- Peers removed by hand are stored in `removed_peers` so discovery does not add them back. Adding that address by hand clears the removal.
- Saved peers are polled in the background about every 2.2 seconds. One failed poll does not delete the saved snapshot.
- Snapshots are metadata only. They include account state, folder, model, context counts, last prompt, chat title, agent summaries, and desktop status. They do not include full chat messages.

---

### 3. Stats

Stats shows charts built from all scanned CLI chats and Freebuff Desktop threads.

#### KPI tiles

- **PROMPT TOKENS** — Sum of recorded step context tokens, with peak day and today.
- **TOOL CALLS** — Total tool calls and the number of different tools.
- **SESSIONS** — Total chats (all time), active days, and message count.
- **STEPS** — Total steps and average steps per chat that has steps.

#### Charts

| Chart | What it shows |
| --- | --- |
| **TOKENS PER DAY** | Prompt tokens for each of the last 14 local days, as an area chart, with today's tokens/messages and the peak day. |
| **TOOLS MIX** | Donut of the top six tools by call count, with all remaining tools grouped as "other tools". |
| **ACCOUNT SPLIT** | Donut of prompt tokens per CLI account, plus one row per account with chat count, tool count, and tokens. Freebuff Desktop appears as a row with `—` for tokens because desktop threads carry no local token counts. |
| **PROJECTS BY TOKENS** | Horizontal bars for up to seven projects. When desktop projects exist, BuffDeck keeps up to two slots for them, and desktop projects can also fill unused slots. A project with zero tokens is ranked and labeled by chat count instead. |
| **CONTEXT GROWTH** | Context tokens recorded at step starts for the most recent chat with at least two steps (or one step if none have two). Shows first value, last value, peak, and number of points. |
| **TOOL BREAKDOWN** | Top eight tools by total calls, as horizontal bars. |
| **TOOL CALLS PER DAY** | Tool calls for each of the last 14 local days, as vertical bars. |

#### How the numbers are defined

- A "chat" is one CLI chat folder or one Freebuff Desktop thread. A desktop thread counts as a session, project, and active day, but adds zero tokens, zero tool calls, and no steps.
- **Prompt tokens** are the sum of step `context_tokens` values from CLI logs. They are an estimate from local history, not an invoice or exact API usage.
- Freshness depends on the history scan interval: about 2.2 seconds while any session is working, otherwise about 6 seconds.
- Credits are stored per chat and shown in the Deck's Pulse panel. They are not shown on Stats.

---

### 4. History

History is a searchable list of all CLI chats and Freebuff Desktop threads, newest first.

#### Left pane: search and filter

- Search box matches case-insensitive substrings in chat titles, projects, project roots, first and last prompts, all prompts, and tool names.
- For desktop threads, search also matches model, effort, location, outcome, and project.
- The **TOOLS** toggle hides chats with zero recorded tool calls. It also hides desktop threads because they have no local tool-call counts.
- The list shows the count of matching chats, each row's title, prompt preview (or desktop model/outcome summary), account or `Freebuff Desktop · location`, project folder, `DESKTOP` and `RUNNING` badges, and step/tool/time details.

#### CLI chat detail

Selecting a CLI chat opens the detail pane:

- Title, account, timestamp, running badge, project folder, `COPY CHAT ID`, and **RESUME IN TERMINAL**.
- Mini KPIs: prompt tokens, tool calls, steps, and duration.
- Context-growth sparkline for the last 60 steps.
- Prompt list with times.
- Last reply, clamped to eight lines.
- Agent list with main agent and indented subagents, steps, tools, duration, and context tokens.
- Tools used, as up to ten horizontal bars.
- Steps log, showing the first 40 steps with step number, agent template, tool names, context tokens, duration, and a running badge. If a chat has more than 40 steps, the header says so.

**Resume** switches to Deck and starts the same account with `--continue <chat-id>` in the chat's original project folder when that folder exists. When that account already has a live session, the button loses its filled style and the header says a session is running; clicking it shows a warning and does not resume. If the folder no longer exists, BuffDeck falls back to the current Deck working folder.

#### Freebuff Desktop thread detail

Selecting a desktop thread shows:

- Title, `Freebuff Desktop` label, email, status pill, project and location, `COPY THREAD ID`.
- KPIs for outcome, model, effort, and location.
- Thread info: full model name, project, folder, thread ID, created/updated times, last prompt time, and branch when present.
- A note that the desktop app keeps full conversations in the cloud, so BuffDeck shows thread info only. Desktop threads cannot be resumed from BuffDeck.

#### Running marker

A CLI chat gets **RUNNING** when its chat folder matches a live working session. A desktop thread gets **RUNNING** when its `turn_state` shows active work.

---

### 5. Config

Config holds setup, identity, LAN, message, theme, and shortcut controls. Most changes save at once. Text fields save when you press Enter or click their **SAVE** / **APPLY** button.

#### Cards

- **CLI ENGINE & ACCOUNTS** — Shows the CLI binary path, installed state, four account slots with profile folders and emails, a note about separate config folders, the **INSTALL / REINSTALL** button, installer progress messages, and the download/checksum note.
- **FREEBUFF DESKTOP APP** — Shows whether desktop data was found, project and chat counts, account email, data folder, latest thread, or instructions when not found.
- **NAMES** — Edit the PC name shown on the Fleet page, edit labels for accounts 1–4, and view the host name and machine ID. Labels appear in tabs and Fleet cards.
- **FLEET** — Turn sharing on or off, change the fleet port, view the share URL, see bind errors, add a peer by address, view peer online/offline state and errors, and remove peers.
- **AGENT MESSAGES** — Lists commands (ask, send, reply, retry, cancel) and target forms, explains helper installation and the saved message list, and stores the shared **MESSAGE KEY**.
- **APPEARANCE** — Choose **Neon Void**, **Midnight**, or **Daylight**. Each tile shows a small palette preview.
- **ABOUT & SHORTCUTS** — Shows the BuffDeck version, config folder, and shortcut summary.

#### Themes and colors

- **Neon Void** is the default: deep navy background, cyan, violet, lime, pink, amber, rose, and blue accents.
- **Midnight** uses a muted blue-gray palette.
- **Daylight** uses a light background with darker accents; terminals stay dark.
- Account accents are fixed by slot: A1 cyan, A2 violet, A3 pink, A4 amber. Freebuff Desktop uses blue.

#### Shortcuts

| Input | Action |
| --- | --- |
| `Alt+1` … `Alt+4` | Switch account tab while a terminal has focus. |
| Click terminal | Focus the terminal for typing. |
| Right-click terminal | Paste clipboard text into the CLI. |
| `Ctrl+Shift+V` | Paste clipboard text into the focused CLI. |
| `Esc` | Leave a text input or return focus to the window. |
| `Enter` | Submit a text input (in the folder field, start the next available account). |
| `Ctrl+Backspace` | Delete the previous word in a text input. |
| `Ctrl+V` | Paste into a text input. |

---

## Agent-to-agent messages

BuffDeck installs a wrapper command named `buffdeck-msg` in `<buffdeck_home>/bin/`. Each CLI tab gets this folder at the front of its `PATH` and gets `BUFFDECK_SLOT` set to its account number. If `~/.local/bin` exists, BuffDeck also installs or updates the wrapper there when the existing file is missing or belongs to BuffDeck.

The wrapper runs `buffdeck msg ...`, which talks to BuffDeck's loopback control server on `127.0.0.1` with a random port and per-run token stored in `<buffdeck_home>/ctl.env` (mode `0600`).

### Commands

```text
buffdeck-msg list
buffdeck-msg ask <target[,target...]> <text> [--timeout N]
buffdeck-msg send <target[,target...]> <text>
buffdeck-msg reply <id> <text>
buffdeck-msg retry <id>
buffdeck-msg cancel <id>
buffdeck-msg help
```

- `list` prints this PC, its accounts, known peers, and each account's state and folder. It then prints pending messages that wait for a reply, recent dropped messages with the reason, and the last 10 answers from the saved message log.
- `ask` types the message into the target terminal and waits for a reply. Default timeout is 180 seconds. `--timeout N` (or `-t N`) accepts 1–900 seconds and can go before the target, between the target and the text, or at the end. If the wait times out, it exits with code `2` and prints the message ID. The message stays pending, and a late answer is typed into the sender's terminal when it arrives.
- `send` types the message and returns at once. If the sender is an agent tab, a later reply is typed into the sender's terminal when it arrives. If the sender is a plain shell with no agent tab, the reply cannot be shown and is recorded as dropped.
- `reply` answers a received message by ID.
- `retry` sends a dropped message again with a new ID, from the text saved in the message log. It works for messages that started on this PC, and only once: the old entry is marked as retried.
- `cancel` stops waiting for a pending message and moves it to the dropped list with reason `cancelled by sender`.
- Several targets can be given with commas, such as `a3,a4` or `PC-B/a1,PC-C/a2`. `ask` sends to all targets at the same time and prints one line per target; `send` sends to them one by one.

Exit codes: `0` for success, `1` for an error, and `2` when `ask` timed out and the message is still pending. With several targets, the exit code is `1` if any target failed, else `2` if any `ask` timed out, else `0`.

### Targets

- Local slot: `a1`…`a4`, `1`…`4`, `account 2`, or an account label.
- A specific peer account: `<pc>/aN` or `<pc>/<account label>`.
- A PC: local names such as `local`, `this`, `here`, `me`, the PC name, host name, or local IP; or a peer name, host name, address, or IP.
- A project folder name or path: finds a live session on this PC or any online peer. The match must be unique.

When a PC name is given without an account, BuffDeck picks that PC's only live session. If no live session exists, the target must name the account. Ambiguous targets return an error and list the matches.

### How a message is delivered

1. BuffDeck writes a single prompt line into the target terminal. The line has the message ID, sender label, reply instructions, and message text.
2. If the target account is logged in but has no live session, BuffDeck starts its tab quietly. If the target PC is remote, the remote PC starts its tab.
3. BuffDeck waits until the CLI looks ready before typing. A new tab gets about 2.6 seconds to settle, because the CLI can drop prompts typed earlier (more so when it resumes a crashed session). BuffDeck types one prompt at a time into a tab and leaves at least 0.5 seconds before the next one, because the CLI loses input when two prompts arrive at the same moment. If a login screen is showing, BuffDeck drops the queued message on its next delivery check with the reason `the tab was not ready (login screen or no prompt)`. Other tabs that stay not ready for more than 120 seconds are dropped with the same reason. A queued message for a dead tab is dropped once the tab is more than 5 seconds old.
4. When a turn ends in the target tab, BuffDeck sends the turn's answer back to the sender. When the target account was idle, the message ID is in the turn's prompt, and the last answer of that turn goes back. When the target was busy, the CLI adds the prompt to the running turn (a steer); BuffDeck reads the chat history to pair each finished prompt with its own part of the turn's answer. Each message is answered only by its own turn, so an older task cannot trigger the wrong reply.
5. The receiving agent can also answer with `buffdeck-msg reply <id> "<text>"` at any time. An explicit reply wins over the automatic reply.
6. For a LAN message, the sender calls `POST /msg` on the peer's fleet port with the shared key, then waits for `POST /msg-reply` from the peer. The reply address must be a plain `http://host:port` address. A send that cannot reach or is refused by the peer is recorded as dropped with that reason. A reply that cannot be forwarded back is also recorded as dropped.
7. If a reply arrives for `send` or after an `ask` timeout, BuffDeck types it into the sender's tab when the sender has an agent tab. A reply to a plain-shell sender is recorded as dropped (`the sender did not wait and has no agent tab to show the reply`).

Message text is collapsed to one line and limited to 2000 characters. Replies are limited to 4000 characters, and automatic replies to 1200 characters.

### Pending and dropped messages

- **Pending** messages wait for a reply. Rows show `WAITING` with age. Notes say `auto-reply when the turn ends`, `queued · auto-reply when the turn ends` (the message went to a busy tab), or `waiting for the other PC`. A pending message can be stopped with **CANCEL** in the Fleet card or `buffdeck-msg cancel <id>`.
- **Dropped** messages could not be delivered or answered. Rows show `DROPPED` with age and a reason. Reasons include an unreachable or refusing peer, a reply forward failure, a dead tab, a tab that was not ready (login screen or no prompt), a plain-shell sender with no tab for a late reply, `cancelled by sender`, `BuffDeck restarted before a reply arrived`, and `no reply after 30 minutes`. A dropped message can be sent again with **RETRY** in the Fleet card or `buffdeck-msg retry <id>`; it gets a new message ID and does not wait for a reply.
- **Answered** messages leave the pending list and stay in the saved log with their answer. Rows show `ANSWERED` with age, `auto-reply` or `reply`, the answer (first 300 characters), and the original prompt. `buffdeck-msg list` prints the last 10 answers.
- Pending messages that stay unanswered for 30 minutes move to the dropped list with reason `no reply after 30 minutes`.
- Loop guard: a target accepts at most 8 pending messages at a time. A new message to that target is refused with an error that says how many are waiting and how to cancel them.
- BuffDeck saves the message log in `messages.json` (newest last): answered, dropped, and retried entries (up to 100) and pending messages. A retried entry stays in the log marked as retried, with its new message ID. After a restart, the dropped list is rebuilt from the saved `dropped` entries (last 20), so old failures stay visible and can be retried. A pending message that is still open when BuffDeck exits is loaded as dropped with reason `BuffDeck restarted before a reply arrived`, so it can also be retried. The Fleet **AGENT MESSAGES** card shows up to five rows in each group. `buffdeck-msg list` prints the full pending list and the stored dropped and answered lists.

---

## Files and configuration

### Paths

| Path | Purpose |
| --- | --- |
| `~/.config/buffdeck/settings.json` | Saved settings. Written through `settings.json.tmp` and a rename. |
| `~/.config/buffdeck/machine-id` | Fallback stable machine ID when `/etc/machine-id` is unavailable. |
| `~/.config/buffdeck/ctl.env` | Loopback control port and token for `buffdeck-msg`. Mode `0600`. |
| `~/.config/buffdeck/messages.json` | Saved message log: answered, dropped, and retried entries (up to 100) and pending messages. Written through `messages.json.tmp` and a rename. |
| `~/.config/buffdeck/bin/buffdeck-msg` | Installed helper wrapper. |
| `~/.config/buffdeck/profiles/account-N/freebuff` | CLI profile folder for accounts 2–4. |
| `~/.config/manicode/` | Default CLI folder and account 1 profile. Holds `freebuff`, `tree-sitter.wasm`, and history. |
| `~/.config/freebuff-desktop/` | Freebuff Desktop data read by BuffDeck. |
| `~/.local/bin/buffdeck-msg` | Optional helper copy when `~/.local/bin` exists. |

### Environment variables

| Variable | Effect |
| --- | --- |
| `BUFFDECK_HOME` | Overrides `~/.config/buffdeck` for all BuffDeck config files. |
| `BUFFDECK_CLI_BIN` | Overrides the CLI binary path. `tree-sitter.wasm` is still read from `~/.config/manicode/`. |
| `BUFFDECK_DESKTOP_HOME` | Overrides `~/.config/freebuff-desktop`. |
| `BUFFDECK_MACHINE_NAME` | Overrides the host name reported by BuffDeck and the first-run PC name. |
| `BUFFDECK_MACHINE_ID` | Overrides the machine ID used to derive the LAN beacon ID. |
| `BUFFDECK_SLOT` | Set by BuffDeck for CLI tabs; identifies the sender's slot to `buffdeck-msg`. |
| `BUFFDECK_CTL_PORT`, `BUFFDECK_CTL_TOKEN` | Set inside `ctl.env` for the helper; not normally set by hand. |

### `settings.json` fields

| Field | Default | Meaning |
| --- | --- | --- |
| `theme` | `"neon"` | `neon`, `midnight`, or `daylight`. |
| `machine_name` | Host name | PC label shown on Fleet and in messages. |
| `share_fleet` | `false` | Serve the Fleet snapshot and message endpoints on the LAN. |
| `fleet_port` | `8791` | TCP port for `/fleet`, `/msg`, and `/msg-reply`. |
| `peers` | `[]` | Saved peer addresses as `host:port`. |
| `removed_peers` | `[]` | Addresses and beacon IDs that auto-discovery must not add back. |
| `profile_names` | `[]` | Optional account labels for slots 1–4. |
| `msg_key` | `""` | Shared LAN message key. Empty means accept any LAN host. Only printable ASCII is kept, up to 64 characters. |
| `layout.right_panels` | `["message","now","agents","pulse"]` | Panel order. |
| `layout.hidden_panels` | `[]` | Panels hidden in the layout editor. |
| `layout.collapsed` | `["agents","pulse"]` | Collapsed panels. |
| `layout.right_width` | `360.0` | Sidebar width, clamped to 280–620. |
| `layout.right_open` | `true` | Whether the Deck sidebar is visible. |
| `layout.version` | `2` | Layout migration marker. Missing or older layouts reset once to the calm default; version 1 layouts gain the AGENT MESSAGE panel at the top. |
| `last_cwd` | `""` | Last working folder used on Deck. |
| `seen_welcome` | `false` | Reserved field; no screen uses it at present. |

---

## Architecture

### Stack

- **Language:** Rust, edition 2024.
- **UI:** `gpui-kit` 1.0.0. It wraps GPUI, the Rust interface toolkit, with component, platform, and asset crates.
- **Terminal:** `portable-pty` 0.9 for PTY processes and `vt100` 0.18 for screen-cell parsing.
- **Data:** `serde` and `serde_json` for settings, history files, snapshots, and HTTP JSON; `rusqlite` 0.44 with bundled SQLite for Freebuff Desktop databases.
- **Time:** `chrono` 0.4 for local dates, day keys, and formatting.
- **Release profile:** optimization level 3, link-time optimization with unused-code removal, four parallel code-generation units, and stripped symbols. The dev profile uses level 1 for the crate and level 3 for dependencies.

### Data flow

```text
                    ┌────────────────────────────────────────┐
                    │        GPUI window: AppView            │
                    │  top bar + rail + Deck/Fleet/Stats/    │
                    │        History/Config screens          │
                    └───────┬───────────┬────────────┬───────┘
                            │           │            │
              PTY sessions  │           │            │  periodic tick
                            ▼           ▼            ▼
                    ┌────────────┐ ┌──────────┐ ┌──────────────┐
                    │ PtySession │ │ History  │ │ StatsSummary │
                    │  + vt100   │ │  scanner │ │              │
                    └─────┬──────┘ └────┬─────┘ └──────────────┘
                          │             │
                          ▼             ▼
                 freebuff CLI    CLI chat files + Desktop SQLite
                 (per account)   (read-only local files)

     Fleet screen ◄── PeerPoller + UDP discovery 8790 ──► other PCs
          │
          ├── Control pending/dropped message rows
          └── FleetServer 0.0.0.0:8791 ── GET /fleet, POST /msg, POST /msg-reply

     buffdeck-msg helper ──► loopback Control server (127.0.0.1, random port)
                                │
                                ├── queue prompts for local CLI tabs
                                ├── forward LAN messages and replies
                                ├── track pending/dropped/answered messages and auto-replies
```

At startup, `AppView::new` loads settings and applies the theme. It detects the four account profiles, scans the desktop app, merges CLI and desktop chats, computes stats, sets up input fields and recent working folder, starts the peer poller and control server, starts or stops the fleet server according to settings, and builds the first snapshot. It then starts the periodic tick loop.

### Terminal pipeline

1. `PtySession::spawn` opens a PTY with `portable-pty` and starts the official CLI with the account's `FREEBUFF_CONFIG_DIR` and working folder.
2. A reader thread passes PTY bytes into a `vt100::Parser`. A waiter thread records the exit code.
3. The app tick compares the session byte counter with the last seen value. If output changed, or every 1.5 seconds, it takes a screen snapshot.
4. `PtySession::snapshot` converts the visible grid into styled cell runs: foreground, optional background, bold, italic, underline, dim, inverse, and cursor. Default ANSI colors are mapped to a palette tuned for the dark terminal.
5. `views_deck.rs` lays out non-blank runs as positioned text elements and paints the terminal background with a GPUI canvas.
6. Key presses are turned into terminal byte sequences by `encode_key`. Text input uses bracketed paste when the CLI enables it.

The terminal snapshot contains only the visible screen. It does not keep a scrollback buffer.

### History and desktop data

**CLI history (`history.rs`)** scans each profile's `projects/<project>/chats/<chat-id>/` folders. It reads:

- `chat-messages.json` for prompts, AI replies, credits, completion times, tool blocks, and text blocks.
- `log.jsonl` for `Start agent ...` and `End agent ...` records, tool calls, context token counts, durations, credits, and agent IDs.
- `run-state.json` for the project root (`sessionState.fileContext.cwd` or `projectRoot`).
- `chat-title.txt` for the chat title.
- File modification times for creation and update fallbacks.

It builds a `ChatSummary` with prompts, timestamps, last reply, tools, steps, main and subagent tree, context series, unclosed step count, prompt tokens, and duration. The chat ID timestamp is parsed when possible. Open steps mark a chat as still running.

**Freebuff Desktop (`desktop.rs`)** reads `state.json` for account email and project names/locations. It scans `projects/*/project.json` for `projectPath`, `projectId`, and `database` (default `desktop-v2.db`). It opens each database read-only with a 100 ms busy timeout, reads up to 300 newest threads, and falls back to a core column query for older schemas. If a database is busy or fails, it keeps that project's previous threads so the UI does not go blank. Desktop threads are placed in pseudo-slot 4, merged with CLI chats, and tagged `DESKTOP`.

### Fleet protocol

- **Snapshot:** `MachineSnapshot` holds machine ID, beacon ID, names, version, time, four account snapshots, totals, counts, and an optional desktop snapshot. `AccountSnapshot` holds state, folder, model, context, last prompt, active chat, today totals, and up to the current agent list.
- **Server:** While sharing is on, `FleetServer` listens on all network interfaces on `<fleet_port>`. `GET /fleet` or `GET /` returns the latest snapshot JSON. `POST /msg` and `POST /msg-reply` require `Content-Type: application/json` and pass the `X-BuffDeck-Key` header to the control router. Other paths return 404.
- **Discovery:** A UDP thread binds port `8790`, sends beacons while sharing is on, verifies new beacons with `GET /fleet`, remembers verified peers for 12 seconds without a beacon, and keeps at most 32 discovered peers. Broadcast targets are `255.255.255.255`, the local `/24` broadcast address, and `127.255.255.255`.
- **Polling:** A second thread polls every saved peer in order, with a 700 ms connect timeout, 1100 ms read timeout, and about 2.2 seconds of sleep between rounds. It keeps the last good snapshot on failure.

### Agent message router

`control.rs` (router) and `msg_cli.rs` (helper CLI) have three parts:

- **Local loopback server:** Binds `127.0.0.1:0`, writes its port and random token to `ctl.env`, and accepts authenticated `/ctl/targets`, `/ctl/send`, `/ctl/reply`, `/ctl/cancel`, and `/ctl/retry` calls from the helper. `/ctl/targets` returns targets plus pending, dropped, and answered message rows.
- **Routing and queueing:** Resolves targets to a local slot or a remote `PC/slot`, queues prompt lines for local PTYs, tracks pending messages, waits on channels for `ask`, forwards replies to remote peers, and feeds turn-end answers back to senders. It enforces the loop guard (8 pending messages per target), keeps the message log and pending messages in `messages.json`, and keeps a change counter so the UI redraws when the lists change.
- **Helper CLI (`src/msg_cli.rs`):** Implements `list`, `ask`, `send`, `reply`, `retry`, `cancel`, and `help`, reads `ctl.env`, and sends the caller's slot from `BUFFDECK_SLOT`.

The app tick delivers queued prompt lines when the target tab is ready (about 2.6 seconds after start, one prompt per tab at a time with a 0.5-second gap). When a turn ends, it uses the per-turn answers from the chat history to reply to each message that the turn handled, including prompts that were steered into a running turn. It updates routes on every snapshot rebuild.

### Concurrency model

BuffDeck uses `std` threads, `Arc`, `Mutex`, channels, and atomics. It has no async runtime.

- The GPUI UI runs on the main thread and owns `AppView`.
- A spawned UI task waits on a timer and calls `AppView::tick`. The tick interval is 80 ms while any session is working, 200 ms while any session is live, and 450 ms otherwise. The tick only redraws when state changes.
- Each PTY session has a reader thread and a waiter thread.
- `PeerPoller` has a discovery thread and a poller thread.
- `FleetServer` has an accept thread and one short thread per request.
- `Control` has an accept thread, a reply-forwarding thread, and per-request threads. It exposes pending and dropped message rows to Fleet and `buffdeck-msg list`. The tick watches its revision counter and redraws when the lists change.
- The CLI installer runs on its own thread and reports progress through a shared message slot.
- History and desktop scans run inside the periodic tick. The scan interval is about 2.2 seconds while a session is working and about 6 seconds otherwise. Profile login state refreshes every 4 seconds. Fleet snapshots rebuild every 1.5 seconds. Peer state copies to the UI every 0.9 seconds. Toasts expire after 7 seconds.

### Module map

| File | Responsibility |
| --- | --- |
| `src/main.rs` | Entry point, `--fleet-json`, `msg` CLI dispatch, window setup. |
| `src/app.rs` | `AppView` state, tick loop, tabs, inputs, session lifecycle, snapshots, CLI installer, screen metadata parsing, root render, top bar, rail. |
| `src/config.rs` | Settings load/save and migration, paths, profiles, login detection, hostname and machine ID, env overrides, peer address normalization. |
| `src/pty_session.rs` | PTY spawn, vt100 parsing, screen snapshots, color mapping, resize, key encoding, termination. |
| `src/history.rs` | CLI chat folder scanning and parsing into chats, steps, agents, tools, and context series. |
| `src/desktop.rs` | Freebuff Desktop state and SQLite reader, desktop thread conversion, merging with CLI chats, desktop Fleet snapshot. |
| `src/stats.rs` | 14-day stats aggregation, tool/project/account rankings, context-curve selection, path shortening. |
| `src/fleet.rs` | Snapshot structs and builder, Fleet HTTP server, peer poller, UDP discovery, beacon verification. |
| `src/control.rs` | Loopback control server, fleet message endpoints, routes, message queue, pending/dropped/answered message log in `messages.json`, loop guard, target resolution, LAN message handling, HTTP client/server helpers, unit test. |
| `src/msg_cli.rs` | `buffdeck-msg` helper CLI: command parsing, help text, `ctl.env` loading, loopback HTTP calls, multi-target fan-out. |
| `src/views_deck.rs` | Deck launcher, tab bar, terminal rendering, sidebar panels, layout editor. |
| `src/views_fleet.rs` | Fleet KPIs, sharing strip, agent messages card, machine/account cards, desktop strip, offline peer cards. |
| `src/views_stats.rs` | Stats KPIs and chart cards. |
| `src/views_history.rs` | History search, filter, list, CLI detail, desktop detail. |
| `src/views_settings.rs` | Config cards and controls. |
| `src/views_common.rs` | Shared page header, card, and text input box. |
| `src/widgets.rs` | Pills, dots, labels, icons, buttons, progress bars, key/value rows, KPI tiles, empty states, font names. |
| `src/charts.rs` | Donut, area chart, horizontal bars, vertical bars, sparkline, canvas painting. |
| `src/theme.rs` | Neon, Midnight, and Daylight palettes, active theme, slot accent colors. |
| `src/util.rs` | Time, date, duration, number, chat-ID parsing, and local day helpers. |

### Debug hooks

Debug builds read optional test variables. Release builds ignore them.

| Variable | Effect |
| --- | --- |
| `BUFFDECK_DEV_EDIT=1` | Open the sidebar in layout edit mode. |
| `BUFFDECK_DEV_START=0` (or `1`, `2`, `3`, `both`, `all`) | Start one slot or all four slots on launch. |
| `BUFFDECK_DEV_THEME=neon` (or `midnight`, `daylight`) | Apply a theme on launch. |
| `BUFFDECK_DEV_NAV=deck` (or `fleet`, `stats`, `history`, `settings`) | Open a screen on launch. |
| `BUFFDECK_DEV_PICK=desktop` | Select a desktop thread in History on launch. |

Example:

```bash
BUFFDECK_DEV_NAV=stats BUFFDECK_DEV_THEME=midnight cargo run
```

---

## Current limits

### Platform and build

- BuffDeck runs on Linux only. It has no Windows or macOS UI. It has no `.deb`, AppImage, Flatpak, or installer package; build from source.
- The built-in CLI installer downloads only the Linux x64 archive. It hard-pins Freebuff CLI v0.2.39 and its SHA-256 digest. It is not an auto-updater.
- The Config screen's "installed · v0.2.39 verified" label appears whenever the CLI binary file exists. It does not run the CLI to check its actual version.
- The window opens at a fixed position and size on each start and does not restore prior window geometry.
- Only 9 automated tests exist. They cover message routing, chat history parsing, message target helpers, prompt delivery timing, and layout migration. The UI, PTY rendering, desktop database reader, fleet server, and discovery loop have no automated integration tests. The test suite was run with `cargo test` and passed 9 tests.
- The UI asks for `Adwaita Sans` and `JetBrainsMono Nerd Font`. Without them, text uses system fallback fonts and layout can differ.

### Accounts and terminal

- There are four CLI account slots per PC. Each slot can run at most one CLI process. Deck shows one terminal at a time; there are no split panes.
- Live sessions and tabs are not restored when BuffDeck exits. A normal start opens the Deck with no live sessions.
- BuffDeck does not provide its own login, logout, account deletion, or credential editor. Login and account state belong to the official CLI. BuffDeck only reads the email from `credentials.json` to show login state.
- Starting an account that already has a live session only focuses that tab. Resuming a chat requires that account to have no live session.
- Desktop threads cannot be resumed from BuffDeck.
- The terminal shows the visible screen only. It has no scrollback view, text selection, copy shortcut, terminal search, URL click, or mouse-wheel scrolling. Clipboard copy exists only on specific buttons (`COPY CHAT ID`, `COPY THREAD ID`, and the Fleet share URL **COPY** button).
- Terminal size is clamped to 30–240 columns and 8–80 rows. Rendering stops at 82 rows and 240 columns.
- Model, effort, chat title, context pill, and login-screen state are parsed from bottom status lines of the terminal screen. Changes to the CLI layout can break this parsing. If the CLI reports tokens without a percentage, the context bar uses a 128,000-token denominator as a fallback.
- "Working" state is inferred from open log steps and recent terminal output. It can be late to start or quick to stop.
- Agent Tree controls are best-effort. **MESSAGE** types into the CLI terminal, and **SEND ESC** sends one Escape byte. BuffDeck does not control agents directly.
- Sidebar and Config text inputs are simple single-line fields. They support typing, Backspace, `Ctrl+Backspace`, paste, Enter, and Esc. They do not support cursor movement, selection, cut/copy, undo/redo, or input history.
- Config saves text fields only on Enter or the matching **SAVE** / **APPLY** button, even though the screen shows a "saved automatically" badge.

### History, desktop data, and stats

- History scans re-read local chat folders on every scan. Large histories can use CPU, disk, and memory. There is no database index, pagination, or background parsing pool, and scans run inside the UI tick.
- History detail shows only the first 40 steps, clamps the last reply to eight lines, shows up to ten tools and 60 context points. Prompts are shown in full in a scrollable pane.
- The **TOOLS** filter hides desktop threads because desktop threads have no local tool calls.
- Freebuff Desktop scans read up to 300 newest threads per project database. Archived threads are still listed in History; the archive flag is only used when Fleet picks the active desktop thread.
- Desktop data is read-only, but SQLite can still update the shared-memory write-ahead log (WAL) index file of a WAL database. A busy or locked database keeps the previous scan's threads. Future schema changes can break reads.
- Desktop threads store no local token, tool, step, or message data. Full desktop conversations stay in the Freebuff Desktop cloud. Desktop threads add to session, project, and active-day counts only.
- Stats prompt tokens are the sum of recorded step context tokens, not exact API billing. Credits are shown only per chat in Pulse.
- Stats charts cover 14 local days. History and top-level KPI totals cover all scanned chats.
- History has no delete, rename, export, or edit actions. CLI chats have **COPY CHAT ID** and **RESUME IN TERMINAL**. Desktop threads have **COPY THREAD ID** only.

### Fleet and LAN

- Fleet and messages use IPv4 on the local network only. There is no internet relay, router port mapping, local name broadcast (mDNS), or discovery across subnets. The extra subnet broadcast assumes a `/24` mask. UDP `8790` must reach other PCs, or add peers by hand.
- The fleet server binds all network interfaces (`0.0.0.0`) on the chosen port. There is no bind-address setting or built-in firewall control.
- Traffic uses plain HTTP (unencrypted web requests) with no transport encryption (TLS). `GET /fleet` is readable by any host that can reach the port, and the server sends `Access-Control-Allow-Origin: *` on responses. Snapshots include project paths, prompts, chat titles, and agent tasks. Treat the LAN as trusted.
- The optional message key is sent as a plain request header. An empty key accepts `POST /msg` from any reachable host while sharing is on. The key protects only `/msg` and `/msg-reply`, not `/fleet`.
- POST endpoints require `Content-Type: application/json`. Web browsers send a cross-site permission check (`OPTIONS`) before such a request, and BuffDeck does not answer it. The server also rejects duplicate pending message IDs and has no rate limiting.
- Peer polling is sequential. Each unreachable peer can add connect and read timeouts before later peers are checked, so a large or broken peer list can slow the whole poll round.
- Discovery keeps at most 32 verified discovered peers and expires peers after 12 seconds without a beacon.
- Only local machine cards have **START** buttons. Peer cards are read-only status views. Remote control is limited to agent messages through `buffdeck-msg`.
- `--fleet-json` reports this PC only. It has no peer data and no active live-session data; live slots have default empty values (`live: false`, no agents).

### Agent messages

- Messages are best-effort prompt lines typed into a CLI terminal. BuffDeck cannot force the CLI to answer. Delivery depends on the tab being ready and past any login screen.
- A queued message drops on the next delivery check when a login screen is showing. Other tabs that stay not ready drop after 120 seconds. A queued message for a dead tab drops after the tab is more than 5 seconds old.
- Automatic replies send the turn's answer text (up to 1200 characters), split per steered prompt by the reasoning blocks of the merged AI message. When a finished turn has fewer text parts than prompts, each prompt in that turn gets the same last text. Messages are collapsed to one line. Long messages and replies are truncated.
- A late reply to a plain-shell sender is recorded as dropped because there is no agent tab to show it.
- Pending messages move to the dropped list after 30 minutes with reason `no reply after 30 minutes`. A target accepts at most 8 pending messages at a time; extra messages are refused until some are answered or cancelled. Up to 100 answered, dropped, and retried entries and all pending messages are saved in `messages.json`; the Fleet dropped rows keep the last 20. The Fleet card shows up to five rows per group, and `buffdeck-msg list` shows the full stored lists. There is no offline mailbox, delivery to a machine that is off, or read receipt.
- Turn-end auto-replies depend on the chat files the CLI writes. A turn that is still running is flushed without `isComplete`, so BuffDeck waits for the finished message. A prompt that the CLI never answers (for example after a crash) stays pending until it is cancelled or reaches 30 minutes.
- Retry works only for messages that started on this PC and still have their saved text; a message received from another PC is retried there, and a dropped reply (no saved text) cannot be retried. Retry sends the message again with a new ID, marks the old entry as retried, and does not wait for a reply. The saved log keeps the first 300 characters of each answer.
- Incoming remote messages require the receiver to be logged in and sharing to be on at both PCs. Reply URLs must be plain `http://host:port` with no path.
- The helper works only while BuffDeck is running and `ctl.env` exists.
