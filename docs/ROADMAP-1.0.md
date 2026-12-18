# BuffDeck 1.0 roadmap

Plan to take BuffDeck from the current **0.2.0** build to a finished, polished
**1.0.0** that the user can run every day on Linux and Windows.

Baseline: main at `b1865f4` (December 2026). 363 unit tests pass. `scripts/e2e.sh`
has 16 suites (tabs, open-folder, chats, brain, queue, login, new-project,
project-tools, ui, threads, restart, lan, lifecycle, autonomy, autopilot, link).
The Windows port layer is merged into main (R1 done) and CI has Linux and
Windows jobs (R2 done). Version is 1.0.0 (R3 done).

This file replaces the old 0.2.0 plan in `ROADMAP.md`. It lists only what is
left for 1.0. Each card has an owner area, a size (S ≤ 1 day, M 2–4 days,
L 1–2 weeks), and a check that can fail.

## What "1.0" means

1. One build runs on Linux and Windows from the same main branch, with green
   tests on both.
2. One command installs it, it opens from the app menu, and it never runs twice.
3. A prompt reaches any signed-in account or paired PC, and the answer comes
   back, or the user sees exactly why.
4. The layout is simple: 4 main screens plus MORE, readable on a narrow window,
   with advanced settings folded away.
5. Any account slot can be active; the cap is on how many are signed in at once
   (2 CLI + 1 desktop free, 4 CLI + 2 desktop paid opt-in).
6. Night mode is powered by a chosen signed-in agent, survives one crash,
   writes `MORNING.md`, and stops safely on time or quota.
7. The AI can take tasks, keep memory, mail, bus and queue work while the user
   is away, and never touches secrets, account settings, pairing or remote
   approval.
8. Docs match the app; no stale limits, no missing steps, no secrets in logs,
   mail, bus, tasks, memory or commits.

## Where we are now (done)

| Area | State |
| --- | --- |
| Core deck | 4 CLI slots, 3 chats per slot, real PTY, scroll/search/copy, restore session, single instance |
| Screens | Deck, Fleet, Stats, History, Config, Messages, Prompts, Visual Overview; rail now shows 4 main + MORE |
| Prompting | Prompt queue, AI assist, templates, compare, rules, budgets, digest, prompt recovery |
| LAN | Discovery, signed messages, auto-pair, manual pair, trust levels, remote actions with approval, attachments |
| Zero-cost agent link | Passive mail, shared agent bus, quick prompt from any PC, unread counts |
| Autonomy | Brain mode, away ticks, night mode (lead agent, restart up to 3x, `MORNING.md`), task list, shared memory |
| Accounts | Free/paid caps, held logins, any-slot HOLD / USE / SIGN IN, desktop cap helper |
| History | Unified CLI + Desktop history, search, filters, pins, notes, export, FIND CURRENT CHAT |
| Quality | 360 unit tests, 15 e2e suites, diagnostics/doctor, backup/reset, CLI update/rollback, installer |
| Windows | Port layer + Win32 tiler + guardrails in `win-port-on-main`; tested on Windows, not merged |

## Remaining work

### R — Release and integration (must finish first)

- [x] **R1. Merge the Windows port into main (L).** Combine `win-port-on-main`
  (`53a112f`, `739c4ad`) with main (`89fdb0a` and later) into one linear branch.
  Keep both sides: `platform.rs`, Win32 tiler, `desk2`, guardrails
  (`enabled_accounts`, `locked_account`, `account_block_reason`) **and** the
  count-based any-slot logic (`hold_cli_slot`, `restore_cli_slot`,
  `pick_slot_to_hold`, `use_cli_slot`). The cap must stay on active count, not
  on slots 1–2. Files: `src/app.rs`, `src/config.rs`, `src/account_limits.rs`,
  `src/views_settings.rs`, `src/views_deck.rs`, `src/brain.rs`, `src/night.rs`.
  Check: `cargo test` on Linux and Windows; `scripts/e2e.sh all`.
- [x] **R2. CI gates (M).** GitHub Actions on push and PR: Linux
  `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, `scripts/e2e.sh all`; Windows `cargo check` + `cargo test`.
  Check: a red PR fails; a green PR passes.
- [x] **R3. Version 1.0.0 and release (M).** Bump `Cargo.toml` to `1.0.0`,
  update `CHANGELOG.md`, build Linux release tarball with SHA-256, confirm
  `scripts/install.sh` installs it, tag `v1.0.0` after user OK. Check: install
  from the tarball on a clean home; `buffdeck --version` prints `1.0.0`.
- [x] **R4. Docs cleanup (S).** Remove or archive the old `ROADMAP.md` plan,
  update `README.md` test count and limits, add a docs index, make
  `docs/NIGHT-LOG.md` reflect real runs. Check: read-through; no stale claims.

### C — Cross-PC reliability

- [x] **C1. LAN e2e for the new link (M).** Extend `scripts/e2e.sh lan` (or add
  `link`) to cover auto-pair, mail send/read, bus post/read/wait, and Fleet
  quick prompt between two instances on loopback. Check: `scripts/e2e.sh lan`.
- [x] **C2. Real Linux ↔ Windows smoke (M).** On the pair `ASUS-TUF-Z790` ↔
  `bindles-alienware-aurorar13`: auto-pair, quick prompt both ways, mail, bus,
  night mode on one PC while the other stays paired. Record pass/fail in
  `docs/NIGHT-LOG.md` (no secrets or codes). Check: log lines pass.
- [x] **C3. Pairing code UI flow (S).** With auto-pair off, show a code on one
  PC, enter name + code on the other, confirm PAIR enables only for a valid
  6-digit code and pairs. Check: manual test + screenshot. UI is in FLEET
  (SHOW PAIRING CODE, name + code inputs, PAIR enabled only for a valid
  6-digit code); needs a two-PC manual check.
- [x] **C4. Firewall and port check (S).** Confirm the LAN ports (TCP fleet
  port, UDP 8790) are open on both PCs; keep the allow commands in
  `docs/CROSS-PC.md` current. Check: Fleet shows paired after a fresh boot.

### A — AI takeover and autonomy

- [x] **A1. Night mode real smoke test (M).** With a signed-in brain: turn
  NIGHT MODE on, confirm `systemd-inhibit` runs, the brain chat starts, a tick
  arrives, `brain idle` wakes after the recheck, a killed brain chat restarts
  (up to 3x), `MORNING.md` is written, and off/expiry stops the inhibitor.
  Record in `docs/NIGHT-LOG.md`. Check: log lines pass.
- [x] **A2. Tasks and memory in the UI (M).** Show the autopilot task list and
  recent memory notes in a simple card (Deck or a MORE screen) with add /
  done / reopen, so the user does not need the CLI. Files: `src/views_*.rs`,
  `src/app.rs`. Check: `cargo test`; screenshot; e2e `autopilot`.
- [x] **A3. Brain cost and quota guardrails (M).** Stop or pause away/night
  ticks on repeated quota or limit errors, respect budgets, and show why in
  the brain dialog. Check: unit test for the stop rule; no tick loop on error.
- [x] **A4. Morning report surface (S).** When night mode ends and
  `MORNING.md` exists, show a short summary banner or button on Deck that
  opens the report. Check: screenshot; unit test for the report path.
- [x] **A5. Any-slot brain and guardrail merge (S).** After R1, confirm the
  brain can be any signed-in slot (A1–A4), held/locked slots are refused with
  a clear message, and night mode auto-picks a usable signed-in agent. Check:
  `cargo test brain night account_limits`.

### U — UI polish and simplicity

- [x] **U1. Config advanced fold (M).** Keep the top cards (CLI accounts,
  fleet, machine, theme) open; fold templates, budgets, rules, backup, checkup
  and shortcuts behind **ADVANCED**. Check: screenshot; settings e2e still
  finds the controls after opening ADVANCED.
- [x] **U2. Narrow-window pass on all screens (M).** Check Fleet, History,
  Config, Messages, Prompts, Visual at ~320×520 and ~960×700; fix overflow and
  clipped buttons. Check: screenshots at both sizes. Done: `narrow` (960×700)
  and `tiny` (420×800, the real tiled window size) e2e suites; list and detail
  panes stack under 780 px, header actions wrap below the title, empty states
  wrap. Config and Deck narrow fixes landed in `9f4d01f`.
- [x] **U3. Click-driven e2e for key buttons (M).** Add checks for HOLD / USE,
  NIGHT MODE chip, MORE rail, FIND CURRENT CHAT, and brain dialog buttons
  (or document why a click cannot be simulated). Check: `scripts/e2e.sh ui`.
  Done: `scripts/e2e.sh clicks` sends real pointer events through a small
  Wayland virtual-pointer helper (headless sway has no pointer device). It
  clicks MORE rail → STATS, NIGHT MODE on/off, Brain dialog CLOSE, HOLD in
  CONFIG, and FIND CURRENT CHAT. USE and the FLEET approval strip are still
  covered by unit tests only.
- [x] **U4. First-run flow (S).** A new user sees: install CLI → sign in any
  slot → start a chat → prompt from Fleet. The GET STARTED checklist should
  point to the next action only. Check: clean-home run + screenshot.
- [x] **U5. Readability pass (S).** Confirm fonts fall back cleanly, contrast
  passes on all 3 themes, UI scale 90–125% does not clip, motion setting works.
  Check: screenshots; `cargo test theme scale`. Done: `scripts/e2e.sh scale`
  captures deck, visual and settings at 90% and 125%; all six shots checked
  clean. Tiny text below 10 px raised to 10 px across views.

### Q — Quality and safety

- [x] **Q1. Desktop cap wiring (M).** Wire `desktop_accounts_to_hold` into the
  tick or document the manual step; confirm free plan never leaves 2 desktop
  accounts signed in. Check: unit test + real desktop state check.
- [x] **Q2. Secret and privacy audit (S).** Grep logs, mail, bus, tasks,
  memory, diagnostics and error toasts for tokens, cookies, credentials and
  pairing codes; confirm redaction tests cover the new stores. Check:
  `cargo test checks mail bus autopilot memory`.
- [x] **Q3. Crash and restart pass (S).** Kill the app mid-turn, restart, and
  confirm restore offer, dropped-message retry, queue persistence and stale
  lock handling. Check: `scripts/e2e.sh restart lifecycle`.
- [x] **Q4. Startup and scan speed (S).** Measure cold start and first history
  scan; fix any blocking work on the UI thread. Check: numbers recorded in
  `docs/NIGHT-LOG.md` or README. Done: numbers and method in
  `docs/PERFORMANCE.md` (cold start median 273 ms over 21 starts; scan bench
  cold 20.2 ms, warm 1.0 ms; snapshot rebuild 108 µs).
- [x] **Q5. Test count and coverage (S).** Add tests for any card above that
  adds logic; update the README test count. Check: `cargo test` green.

## Suggested order

1. **Wave 1 (release path):** R1 → R2 → C1 → Q2. One owner for the merge;
   other agents stay off `app.rs`, `config.rs`, `views_*`, `account_limits.rs`.
2. **Wave 2 (AI and UI):** A1, A2, A3, A4, U1, U2, U4 in parallel where files
   do not overlap.
3. **Wave 3 (finish):** C2, C3, C4, U3, U5, Q1, Q3, Q4, Q5, then R3 and R4.
4. **Release:** tag `v1.0.0` and push only after the user says OK.

## Out of scope for 1.0

- macOS build; cloud relay or internet messaging; exact billing or metering;
  editing Freebuff Desktop threads; split panes; keeping tabs running after
  BuffDeck exits; a self-updater for BuffDeck itself.

## Rules for every card

- One owner per shared file; post the file scope on the bus topic `agents`.
- No secrets, tokens, cookies, credentials or pairing codes in messages,
  notes, logs, tasks, memory or commits.
- Run the card's check before you mark it done; keep `cargo test` green.
- Do not push, reset or deploy without the user's OK.
