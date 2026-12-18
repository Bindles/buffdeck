# BuffDeck Tasklist and Roadmap

Plan of record for the current requests. Work follows the
[parallel-delivery](https://github.com/Bindles/skills) skill: contract first,
file-disjoint cards, narrow checks per card, one integration pass at the end.

The skill is saved as a **manual-only** skill at
`~/.agents/skills/parallel-delivery/SKILL.md` (with `disable-model-invocation: true`).
It never triggers by default.

> Status note: this harness has no subagent dispatch tool. Cards below are
> split so they can be run by separate agents in the same tree, or in waves by
> one agent.

## Recovered queue: bindles2@gmail.com (Freebuff Desktop)

Read-only copy of Chromium Session Storage, key `map-N-freebuff:workspace:queue:v1`.
Four saved prompts were found; the live desktop app has no remaining queue rows.
They are exported to `~/.config/buffdeck/recovered_desktop_queue.json` and added
to BuffDeck's RECOVERED list (`prompt_queue_recovery.json`) so the new PROMPTS
screen can restore them. See the final report for the exact texts.

## Now: Wave 1

| # | Card | Owns | Deliverable | Acceptance | Status |
| --- | --- | --- | --- | --- | --- |
| 1 | Prompts core | `src/prompts.rs` | Pure helpers: tab-queue keys, recovery-batch grouping, copy text, search match | `cargo test prompts::` | done |
| 2 | Transcript | `src/history.rs` | `ChatSummary.transcript`: ordered user/assistant entries with reasoning, tools, complete flag | `cargo test history::` | done |
| 3 | Prompts screen | `src/views_prompts.rs` | History-like PROMPTS manager: saved queues + recovered batches, detail pane, restore, copy, edit, reorder, delete, dismiss | `cargo build`; open PROMPTS (Ctrl+7) | done (UI render checked) |
| 4 | Visual Overview | `src/views_overview.rs` | New desktop-style OVERVIEW screen (Ctrl+8): KPI strip, live chat window cards, account launchers, recent chats, queue summary | `cargo build`; open VISUAL (Ctrl+8) | done (UI render checked) |
| 5 | Graphical Chat | `src/views_chat.rs` | Optional CHAT mode inside Visual Overview: rich timeline (thinking, tools, text, live status), composer with Enter send and Alt+Enter bypass, queue integration | `cargo test views_chat::`; open VISUAL → CHAT | done (real fake-CLI turn rendered) |
| 6 | App wiring | `src/app.rs`, `src/actions.rs`, `src/main.rs` | Nav, shortcuts, inputs, action registry, render routing, dev hooks | `cargo test actions::`; `cargo test queue::` | done |
| 7 | Docs | `README.md`, `CHANGELOG.md` | Document PROMPTS, VISUAL, CHAT, queue recovery, shortcuts and Alt+Enter | read the diff | done |

### Design contracts (fixed before UI work)

- `Nav`: existing 6 screens keep `Ctrl+1..6`; add `Prompts` (`Ctrl+7`) and
  `Visual` (`Ctrl+8`). Deck layout is not changed.
- `prompts.rs`:
  - `tab_key(tab) -> "tab-{tab}"`, `batch_key(batch) -> "batch-{batch}"`.
  - `group_recovery(&[RemovedPrompt]) -> Vec<RecoveryBatch>` keeps newest-first
    batch order and original queue order inside each batch.
- `history::TranscriptEntry`:
  - `role: User | Assistant`, `timestamp_ms`, `text`, `reasoning`, `tools`,
    `complete`, `credits`.
- `views_overview::VisualUi`: `mode: Overview | Chat`, `selected_tab`.
- Chat composer input id: `chat`. PROMPTS search input id: `promptsearch`.
- Chat send:
  - Enter in CHAT = if BuffDeck queue is on, add to `prompt_queues[tab]`;
    otherwise type text + `\r` into the CLI (native CLI queue handles mid-task).
  - Alt+Enter / BYPASS = type text + ESC CR (`\x1b\r`) into the CLI, bypassing
    both queues and starting the prompt now when the CLI is mid-task.

## Next waves

### Wave 2 — Finish and polish
1. **Docs**: README + CHANGELOG for PROMPTS, VISUAL, CHAT, recovery, shortcuts. (done)
2. **Settings**: CONFIG card for Visual/Chat defaults and queue recovery path.
3. **Visual Overview extras**: pin windows, per-account filters, saved layouts.
4. **Tests**: unit tests for prompts, transcript, chat send decisions, recovery
   seed; headless UI render of PROMPTS, VISUAL, live Visual, and CHAT transcript
   (done); end-to-end check with fake CLI for Alt+Enter ESC CR bytes (open).
5. **Prompts seed**: recovered desktop queue exported and seeded (done).

### Wave 3 — Windows port (relayed from windows-buffy; do not push without user go-ahead)
Source report: `Bindles/buffdeck` main `efd45ac`, rustc 1.100.1. All deps
compile; crate fails 38 bin / 53 test errors from Unix-only APIs.

| Card | Owns | Work |
| --- | --- | --- |
| WinFS | `src/checks.rs`, `control.rs`, `peers.rs`, `views_settings.rs`, `cli_release.rs`, `notify.rs`, `project.rs` | `cfg(unix)`/`cfg(windows)`: no-op permission / `OpenOptionsExt` shims |
| WinNet | `src/fleet.rs` | `cfg(unix)`/`cfg(windows)`: std `UdpSocket` or Winsock for UDP discovery; TCP 8791, UDP 8790 |
| WinProc | `src/cli_release.rs`, `history.rs`, `instance.rs` | Windows child kill, signal handling, single-instance lock |
| WinNotify | `src/notify.rs` | Windows notifications off or native toast |
| WinVerify | — | windows-buffy: `cargo check/clippy/test`, window, tabs, Fleet LAN, pairing |
| WinPush | — | GitHub push only after user confirms |

### Wave 4 — hbuild
1. **Shared crate**: `crates/buffdeck-shared` types for B1 worker protocol.
2. **Worker crate**: `crates/buffdeck-worker` B1 worker loop.
3. **Host**: `src/hbuild.rs`, `hbuild.toml`, wiring and docs.

### Backlog
- Additional tasks from the user will be added here, cut into cards, and
  checked against this contract-first flow.
