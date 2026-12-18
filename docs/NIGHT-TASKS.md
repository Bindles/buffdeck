# BuffDeck night tasks

A multi-hour polish list for NIGHT MODE. The brain works through it one task at
a time while the user sleeps. Each task is small, file-scoped, and has a check.

## Rules for the night brain

- Read this file at the start of every night turn. Pick the first unchecked
  task. Do only that task (or one coherent part of it) in one turn.
- Run the check named in the task. For Rust changes that is usually
  `cargo test <filter>` and then `cargo check`.
- Mark the task `[x]` with the date and a one-line result note at the end of
  this file. If a task is blocked or unclear, leave it unchecked, add a note,
  and move to the next task. Do not invent risky work.
- Never print, copy, or store secrets, tokens, cookies, credentials, or pairing
  codes in messages, notes, logs, or commits.
- Do not change account login, fleet sharing, pairing, trust, or
  remote-control settings from automation. Do not approve remote control.
- Do not run `git push`, `git reset`, or deploy. Keep edits inside the BuffDeck
  repo and inside the files named by the task. Do not edit
  `~/.config/freebuff-desktop` or other vendor folders.
- When no useful task remains, run `buffdeck-msg brain idle`. BuffDeck checks
  again in 10 minutes.

## A. Fleet and prompting from any PC (highest priority)

- [x] **A1. Quick prompt fallback (20 min).** In `src/views_fleet.rs` and
      `src/app.rs`, make the FLEET quick prompt fall back to the first
      available target when `msg_target` points at a chat that went offline or
      logged out. Show the selected chip clearly. Check: `cargo check`.
- [x] **A2. Quick prompt waiting state + cancel (25 min).** In the FLEET
      QUICK PROMPT card, show the waiting row with target and preview while
      `msg_wait` is set and add a **CANCEL** button that calls the same cancel
      path as Agent Messages. Keep focus in `fleetprompt` after send. Files:
      `src/views_fleet.rs`, `src/app.rs`. Check: `cargo check` and a manual
      build if the desktop is available.
- [x] **A3. Pairing card validation (25 min).** Disable **PAIR** until the
      other PC name is non-empty and the code is 6 digits. Show a short inline
      hint instead of only a toast. Files: `src/views_fleet.rs`, `src/app.rs`.
      Check: `cargo check`.
- [x] **A4. Unread mail visibility (30 min).** Show unread mail counts per
      local account on Fleet (use `mail::unread_counts()`) with a short
      `buffdeck-msg mail read` hint. Refresh with the normal tick. Files:
      `src/views_fleet.rs`, `src/app.rs`. Check: `cargo test mail`.
- [x] **A5. Auto-pair status line (30 min).** On the sharing strip, show the
      last auto-pair result (paired / waiting for firewall / no peer) using the
      existing `auto_pair_msg` state, plus the LAN ports to open. Files:
      `src/views_fleet.rs`, `src/app.rs`. Check: `cargo check`.
- [x] **A6. Fleet narrow layout (20 min).** Check the Fleet screen at a narrow
      window (~960×700): quick prompt chips, Pair card, and buttons wrap without
      overflow. Adjust flex-wrap/min widths in `src/views_fleet.rs`. Check:
      `cargo check` and a screenshot if a display is available.

## B. Night mode

- [x] **B1. Control/CLI night tests (25 min).** Add tests for the `/ctl/brain`
      `night` action validation (`src/control.rs`) and confirm
      `buffdeck-msg night status` prints `night: on/off`
      (`src/msg_cli.rs`). Check: `cargo test control` and `cargo test msg_cli`.
- [x] **B2. Night prompt tests (20 min).** In `src/brain.rs`, test that the
      away tick prompt includes the NIGHT MODE sentence only when
      `BrainContext.night` is true, and that the prompt stays under 1400
      characters. Check: `cargo test brain`.
- [x] **B3. Night timer core (35 min).** Extract a pure helper in
      `src/night.rs` (for example `next_night_action`) that decides: expire at
      10 hours, stop when the brain is disabled, wake at `night_wake_at` after
      `brain idle`. Add unit tests for each case and use it from `night_tick`.
      Check: `cargo test night`.
- [x] **B4. Night mode docs (25 min).** Add `docs/NIGHT-MODE.md` covering the
      top-bar chip, `buffdeck-msg night on|off|status`, what it does (away mode,
      task list, keep-awake via `systemd-inhibit`, 10 h auto-off, 10 min
      recheck), and safety limits (no secrets, no remote approval, no account
      or fleet setting changes). Link it from `README.md`. Check: read-through.

## C. History FIND CURRENT CHAT

- [x] **C1. `current_first` unit test (20 min).** Add a test in
      `src/views_history.rs` that `current_first` moves open chat keys to the
      front and keeps the order of both groups stable. Check:
      `cargo test views_history`.
- [x] **C2. Current chat not indexed yet (20 min).** If the open chat key is
      not in the scanned list, keep filters cleared, leave the list usable, and
      show a toast that the chat is not indexed yet. Files:
      `src/views_history.rs`. Check: `cargo test views_history`.
- [x] **C3. History find-current docs (15 min).** Describe **FIND CURRENT
      CHAT** and **SHOW ALL** in the README History section (open chats sort
      first, active tab wins). Files: `README.md`. Check: read-through.

## D. Account guardrails

- [x] **D1. Guardrails doc (30 min).** Write `docs/ACCOUNT-GUARDRAILS.md`: free
      caps are 2 CLI accounts plus 1 desktop app; paid opt-in allows 4 CLI plus
      2 desktop through `BUFFDECK_PAID_PLAN=1` or
      `<buffdeck_home>/paid_plan`; the Linux app holds extra credentials in
      `<buffdeck_home>/held-accounts/account-N/credentials.json` (mode 0600)
      and keeps those slots signed out; never log credentials or tokens. Files:
      `docs/ACCOUNT-GUARDRAILS.md`. Check: read-through.
- [x] **D2. Account cap invariant tests (30 min).** In `src/account_limits.rs`,
      add tests that a free plan never leaves more than 2 CLI slots logged in
      or more than 1 desktop account, held accounts are not logged in, and the
      paid flag allows up to 4 CLI and 2 desktop. Check:
      `cargo test account_limits`.
- [x] **D3. Login limits UI check (20 min).** Confirm the greyed **ALLOW MORE
      ACCOUNTS · PAID PLAN** control stays disabled on the free plan and shows
      the paid state when the flag or file is present. Files:
      `src/views_settings.rs`. Check: `cargo check` and a screenshot if a
      display is available.

## E. Prompt queue and AI assist

- [x] **E1. Queue assist state (25 min).** Make the **AI ASSIST** button in the
      prompt queue panel show why it is disabled when no CLI account is signed
      in, and keep **UNDO** working after an assist batch. Files:
      `src/views_deck.rs`, `src/queue.rs`. Check: `cargo test queue`.
- [x] **E2. Queue CLI docs (20 min).** Document `buffdeck-msg queue add`,
      `queue list`, `queue assist`, and the queue panel in `README.md`. Files:
      `README.md`. Check: read-through.

## F. Cross-PC workflow

- [x] **F1. Cross-PC guide (35 min).** Write `docs/CROSS-PC.md`: LAN ports TCP
      8792 (or the chosen fleet port) and UDP 8790; Linux `ufw` and Windows
      firewall allow commands; **AUTO-PAIR** and manual pairing; passive mail
      (no chat start, no tokens); never send pairing codes in messages or
      notes; Linux-first build then pull/replicate on Windows; hot reload by
      rebuild/relaunch; run `cargo test` on both. Files: `docs/CROSS-PC.md`.
      Check: read-through.
- [x] **F2. Mail docs in README (20 min).** Add a short **Mail** paragraph to
      the README LAN/Fleet sections (`buffdeck-msg mail send/read/status`, one
      line, passive, rate limit 30/min, unread cap 100 per slot). Files:
      `README.md`. Check: read-through.

## G. General polish

- [x] **G1. Release warnings (25 min).** Run `cargo build --release` and fix
      dead-code or unused warnings in files touched by this list only. Do not
      rewrite unrelated modules. Check: `cargo build --release`.
- [x] **G2. Empty and error states (30 min).** Review Fleet QUICK PROMPT, PAIR
      A PC, and MESSAGES: every empty state names the next action and no error
      prints a token or credential. Files: `src/views_fleet.rs`,
      `src/views_messages.rs` (or the MESSAGES view file). Check:
      `cargo check`.
- [x] **G3. Night smoke test log (20 min).** Create `docs/NIGHT-LOG.md`. On a
      desktop build, test: quick prompt to a local account, quick prompt to a
      paired PC if online, NIGHT MODE on/off (`systemd-inhibit` appears while
      on and ends when off), History FIND CURRENT CHAT, and the account caps.
      Record pass/fail lines only; no secrets or codes. Files:
      `docs/NIGHT-LOG.md`. Check: read-through. Done 2026-12-18: rows 3-7 pass
      from live status, `systemd-inhibit`, `scripts/e2e.sh clicks` and free-plan
      settings; rows 1-2 need a live Fleet click and stay `not run`.

## Notes

Add one line per finished task: date, task id, result.

## Done notes

- 2026-12-18: A1-A6, B1-B4, C1-C3, D1-D3, E1-E2, F1-F2, G1-G2 done by linux-buffy subagents (commit 731cae1); cargo test 342 pass, cargo build --release ok. G3 smoke tests not run.
- 2026-12-18 (night): G3 done by linux-buffy/brain; docs/NIGHT-LOG.md updated with pass lines for rows 3-7 (night on/keep-awake, clicks e2e for chip off + FIND CURRENT CHAT, free-plan caps); rows 1-2 still need a live Fleet click.
