# BuffDeck ONE — kanban, roadmap and tasklist

**1 January 2027 UTC · Home and distribution** — [F1 progress](tickets/finish-F1.md) covers local flock history, the ONE tour, visible shortcut routing and temporary phone sessions. [Linux captures](screens/finish-home/README.md). Release staging includes both platforms. No tag or public release.

**Finish integration · 1 January 2027 UTC** — Astra took ownership after a225f33. [Placement](tickets/finish-E1.md), [local evidence checks](tickets/finish-E2.md) and [message correlation](tickets/finish-E3.md) are data-layer work. Live dispatch, history collection and review screens remain open. Resume with D journal integration before F1.

**31 December · [Product finish and Lead Buffy handoff](BUFFDECK-FINISH.md)** — C1–C3 implemented (Midnight, Buffy shortcut, current activity). Lead Buffy starts D1. History, routing and review remain planned.

**31 December 2026 · Dashboard** Done · Shared dashboard, attributed suggestions with reasons, provider reset and retry times, desktop and narrow [visual review](screens/dashboard/README.md).


**Astra presentation · 2026-12-31** — ONE Home, Agents, Needs you and the four supporting screens share one visual system. [Design and captures](LOOK.md). Physical PC checks, measured speed work and broader service coverage remain separate.

Status: **v5 (2026-12-22, fifth pass)** — `/pd` plan (parallel delivery:
contracts first, file-disjoint cards, one integrator, verify don't relay).
v5 answers the user's follow-up: the app must **sustain free APIs** so the
user never worries about running out; **control other PCs with one click**;
**never overwhelm the user with the number of projects**; make the **start
obvious** (one box, one button — no "how do I start a project?"); and give
the **project directory itself much more power** (the directory is the unit
of work: start, run, move, archive, usage). v4 stays: directory = source of
truth, one thin slice first, lead + companion + two fallbacks, reasoning
effort only if the cost is worth it.
Spec: [ONE-SPEC.md](ONE-SPEC.md). Reasoning evidence:
[REASONING-ONE.md](REASONING-ONE.md). Core direction:
[CORE-SPEC.md](../CORE-SPEC.md). Dual-OS stages:
[DUAL-OS-ROADMAP.md](DUAL-OS-ROADMAP.md). History: [KANBAN.md](KANBAN.md).
Evidence: [TASKS.md](../TASKS.md).

**N1 approved (user, 2026-12-22):** defaults D1–D18 stand. W0 = contracts +
fixtures (S0-C0 + S0-F0), done.

**v5.1 (2026-12-22, user):** "Start building START-1 and CALM-1 now" — START-1
and CALM-1 built; tests 819/0/7.

**v6.1 vision pass (2026-12-22, user):** "It needs to reflect our vision:
Every worker works together as a team. The directory is the one source of
truth. Simple, elegant, 1970s Unix style. Full featured, without cluttering
the stage, ONE SIMPLE ELEGANT LOOP in a crowded area is ok for now." Built in
VISION-1: `unix` theme (Unix 1970s, default), square flat Unix ONE panels,
`DIR` and `TEAM` lines on BOARD, ONE TEAM table on TEAM; tests 832/0/7.

**v6 (2026-12-22, user correction):** "You simplified it way too much... let's
make it simple and elegant while still full-featured and not completely
gutted." Answers: keep **all old features**; new core features up front and
visible; **old layout is the default** again (`one_ui` OFF; top bar **ONE**
button opens ONE); HOME = Start + 4 factories + search + Assistant; restore
full features in the ONE screens first; `SUPPLY-1` includes paired-PC
borrowing. Built in FULL-ONE-1; tests 823/0/7.

## 1. Kanban board (now)

### DECISIONS

| # | Decision | State |
| --- | --- | --- |
| N1 | Confirm defaults D1–D18 in [ONE-SPEC.md](ONE-SPEC.md) §13 | **Approved by the user (2026-12-22).** Takeover OFF until switched on (TEAM); Freebuff auto-fallback OFF until both acks + switch; training-notice models OFF until consent; old screens stay the default (`one_ui` OFF) until the user OK (D8); 7 columns + NEEDS YOU; reviewer on another crew member; HOME/BOARD/TEAM/SETTINGS; Buffy + Assistant `Auto — free first`; factories in motion ON while present (4 slots, hot = > 50,000 estimated prompt tokens in 72 h, pin ≤ 4, next up); home PC = PC with the most recent token use; directory identity D15; lead + companion + 2 fallbacks, busy-session → reroute (never auto "take over"), zero Freebuff needed D16; reasoning step map only if `SPIKE-EFFORT` wins, default OFF D17; **slice S0 first** D18 |
| N2 | **Open:** after Slice S0, which parked streams (§2) are worth building? | Nothing else is built until the user chooses; the slice is the proof |
| N4 | Build START-1 + CALM-1 now (user, 2026-12-22) | **Built:** ONE layout default ON (`Settings.one_ui` default true; explicit `false` kept; legacy e2e seeds `one_ui=false`); HOME = start box (`oneidea` + START → `~/Projects/<slug>`, brain files, card 001 in GRILLING, idea in `context.md`) + at most 4 projects from `Settings.known_dirs` + one search line (`onefind`, ≤ 8 rows, archived after active) + `Open folder…` (`onedir`); SETTINGS → Advanced → OPEN OLD SCREENS |
| N3 | Record the fifth-pass direction in ONE-SPEC v5 (D19–D23) | **Recorded (2026-12-22, docs only):** free supply guarantee (sustain free APIs, never worry about running out), one-click PC control, calm project list (≤ 4 on HOME), obvious start, directory as the unit of work; cards `START-1`, `CALM-1`, `DIR-POWER`, `REMOTE-1`, `SUPPLY-1` parked in §2.3 |
| N6 | v6.1 vision pass: team, directory truth, 1970s Unix style, one loop (user, 2026-12-22) | **Built (VISION-1):** `theme::UNIX` ("Unix 1970s", default; sets `Settings.theme` default `unix`; `THEMES` 4); ONE helpers `one_btn` / `unix_card` / `unix_header` / square `[STATE]` tag; `$` prompts, `->` ribbon with inverse current step; BOARD `DIR` line + `TEAM` line (`team_plan`: lead, companion, fallbacks, working); TEAM `ONE TEAM · ONE LOOP` table (Buffy, Assistant, lead, companion, fallbacks, working); old screens unchanged |
| N5 | v6 correction: keep old features, old layout default, full ONE screens, new core up front (user, 2026-12-22) | **Built (FULL-ONE-1):** `Settings.one_ui` default OFF; top bar **ONE** button (`top-one`); HOME = Start + ≤ 4 factories (pins ≤ 4 first, status, this PC) + search + Assistant (`oneask`, whitelisted intents); BOARD = ribbon, one next-action button, composer note to `context.md`, Archive/Unarchive, Open old workbench; TEAM = Buffy/Assistant picks, live crew rows, free supply count, START NEXT, switches; SETTINGS = Accounts, Privacy & consent, Appearance, Advanced, Models; `SUPPLY-1` includes paired-PC borrowing |

### IN PROGRESS

Nothing in flight. W0 (contracts + fixtures) is done and pushed (`a35e4b7`).
**START-1 + CALM-1 are built (2026-12-22)**, and the **v6 correction
(FULL-ONE-1, 2026-12-22)** restored the old layout as the default, added the
top bar **ONE** button, and rebuilt the 4 ONE screens with real controls and
data (see DONE). Old e2e suites seed `one_ui=false` in `scripts/e2e.sh` and
`scripts/e2e-windows.ps1`. Next: the user tries the app; then `SUPPLY-1`
(free pool + paired-PC borrowing), `DIR-POWER`, `REMOTE-1` and D0.

### DONE this pass (Slice S0 — code + docs)

| Card | What | Evidence |
| --- | --- | --- |
| VISION-1 | **v6.1 vision pass (2026-12-22):** new `unix` theme (`theme::UNIX`: phosphor green/amber on near-black; contrast tests extended; `THEMES` 4; `Settings.theme` default `unix`; old settings with `theme` keep it); ONE screens restyled 1970s Unix: square flat panels (`unix_card` with `-- TITLE --` bar), `HOME$`/`BOARD$`/`TEAM$`/`SETTINGS$` headers, square mono buttons (`one_btn`, inverse when filled), square `[STATE]` tags (local `pill`), `$` input prompts, `[1 IDEA] -> [2 PLAN] -> [3 BUILD] -> [4 REVIEW] -> [DONE]` ribbon with inverse current step; BOARD shows one `DIR` line (folder is the one source of truth) and one `TEAM` line (`team_plan`: Buffy leads, lead builds, companion reviews and backs up, fallbacks ready, working now); TEAM shows `ONE TEAM · ONE LOOP` table with every worker's job (manager, helper, lead, companion, fallbacks, working) above the model picks and crew rows; old screens unchanged | `theme::tests::text_roles_meet_contrast_minimum` (unix added); `views_one::tests` `team_plan_puts_ready_engines_together_lead_companion_fallbacks`, `team_plan_with_no_ready_engine_and_builtin_manager`; full `cargo test --bin buffdeck` **832 passed / 0 failed / 7 ignored**; clippy `-D warnings` + fmt clean; UI not viewed |
| FULL-ONE-1 | **v6 correction (2026-12-22):** old screens are the default again (`one_ui` default OFF; explicit `true` kept); top bar **ONE** button (`top-one`) opens ONE from any old screen; HOME = Start box + up to 4 factories (`folder::home_factories` puts pins first before the cut; pin toggle, status, `this PC` pill) + search + Assistant panel (`oneask`, `assistant_intent` whitelist: start, open, digest, explain, help); BOARD = flow ribbon (`ribbon_step`), one next-action button (`next_action`), 7 columns, ticket detail, note composer (`onecompose` → `folder::add_note` writes `context.md`), Archive/Unarchive (`one-archive`), Open old workbench (`one-old-board`); TEAM = Buffy + Assistant model picks (`team_manager_model`, `team_assistant_model`), live crew rows from `wb_ui.up_statuses`, free supply count, REFRESH / START NEXT, switches (`factories_in_motion`, `auto_model_fallback` gated by both acks, `allow_training_free_models`), home PCs line; SETTINGS = Accounts, Privacy & consent, Appearance (`one-theme`, `one-reduce-motion`), Advanced, Models. New settings: `team_manager_model`, `team_assistant_model`, `factories_in_motion`, `factory_pins`; `folder::{toggle_pin, is_pinned, order_factories, home_factories, add_note}`; `INPUT_IDS` 81 (`oneask`, `onecompose`) | `folder::known_tests` pins + note; `views_one::tests` assistant, ribbon, next action; `config::tests::one_ui_is_off_by_default_and_slice_flags_stay_off`; full `cargo test --bin buffdeck` **823 passed / 0 failed / 7 ignored**; clippy `-D warnings` + fmt clean; UI not viewed |
| START-1 | HOME opens on `What do you want to build?` + **Start** (`oneidea`, `one-start`, Enter): `folder::start_project` makes `~/Projects/<slug>` (unique), `ensure_layout`, writes the idea into `context.md`, card `001` in GRILLING; lands on BOARD; no provider/model/engine question. ONE layout default ON at START-1: `Settings.one_ui` default true (serde `default_true`; explicit `false` kept); SETTINGS → Advanced → OPEN OLD SCREENS (`one-old-layout`); legacy e2e seeds `one_ui=false`; **v6 correction later set default OFF (see FULL-ONE-1)** | `folder::known_tests` start ×2; `config::tests::one_ui_is_on_by_default_and_slice_flags_stay_off`; full `cargo test --bin buffdeck` **819 passed / 0 failed / 7 ignored**; clippy `-D warnings` + fmt clean |
| CALM-1 | HOME shows at most 4 projects (`folder::home_known`, `HOME_PROJECTS = 4`) from `Settings.known_dirs` (root, `last_used`, `archived`; cap 200; seeded with `last_cwd` at boot) + one search line (`onefind`, ≤ 8 rows `SEARCH_PROJECTS`, active first then archived, `+N more` / match count line) + `Open folder…` line (`onedir`); row click or Enter opens the folder in BOARD; `ARCHIVED` marked; `set_known_archived`; missing folders skipped, never deleted; **Archive/Unarchive UI built on BOARD (`one-archive`, label `ARCHIVE` / `UNARCHIVE`), folder stays on disk**; v6 correction later set `one_ui` default OFF (see FULL-ONE-1) | `folder::known_tests` (home 4/archive, search 8, missing folders); `views_one::tests::home_shows_four_projects_and_one_search_of_eight`; `INPUT_IDS` 79 (`oneidea`, `onefind`); UI not viewed |
| N1 + W0 | User approved ONE-SPEC defaults D1–D18 (N1); `Settings.one_ui` default set to **OFF** (old screens stay default; CONFIG → ONE LAYOUT turns the slice on; D8); W0 contracts + fixtures confirmed in place (`src/folder.rs`, `src/board.rs`, `src/fallback.rs`, `src/views_one/mod.rs`, `src/msg_cli/one.rs`; `tests/fixtures/one/**`, 27 files) | `config::tests::one_ui_is_off_by_default_and_slice_flags_stay_off`; full `cargo test --bin buffdeck` **808 passed / 0 failed / 7 ignored**; clippy `-D warnings` + fmt clean |
| DOC-ONE4 | ONE-SPEC v4 (directory truth §5.8, crew alongside §5.9, blocker 2 in §8, D15–D18, §14 slice acceptance, §15 reasoning), ONE-KANBAN v4, `docs/REASONING-ONE.md`, pointers | this push |
| S0-C0 | Contracts + shell wiring: `src/folder.rs`, `src/board.rs`, `src/fallback.rs` stubs; `src/views_one/mod.rs` (4 rail buttons, HOME, BOARD, TEAM, SETTINGS); `Settings.one_ui` (default **OFF** since 2026-12-22: opt-in via CONFIG → ONE LAYOUT), `auto_model_fallback`, `allow_training_free_models`; `INPUT_IDS` 77 (`onedir`); render rail/content switch; CONFIG → ONE LAYOUT and SETTINGS → OLD LAYOUT switches | `cargo check --all-targets` 0 |
| S0-F0 | Fixtures `tests/fixtures/one/**` (27 files): `demo-app/` (4 tickets, walk test passes), `picker_freebuff_limit.txt`, `picker_no_free.txt`, `picker_promo.txt`, `picker_no_picker.txt`, `picker_session_busy.txt` (screenshot), README | `find` 27 files, AGENTS.md 28 lines |
| S0-FOLDER | FOLDER-1: `src/folder.rs` (directory_of, directory_of_chat, ensure_layout, tickets, walktest) + `src/board.rs` (board_from_folder) | `folder::` 27 + `board::` 5 tests pass |
| S0-FALL | FALL-1: `src/fallback.rs` (picker detect, policy, keys, session-busy blocker, dry CLI in `src/msg_cli/one.rs`) | `fallback::` 21 + `msg_cli::one::` 5 tests pass |
| S0-SHELL | ONE slice UI: 4 rail buttons, BOARD from the folder + LINT FOLDER walk report, HOME open folder, read-only TEAM, 4-row SETTINGS with OLD LAYOUT | `views_one::` 2 tests; full `cargo test --bin buffdeck` **807 passed / 0 failed / 7 ignored** |

CLI checks on the fixtures (debug exe): `msg one walktest
tests/fixtures/one/demo-app` → `Walk test: 5 of 5 checks passed`; `msg one
board ...` → 4 tickets, 1 needs you (INBOX 1, SPEC 1, BUILDING 1, REVIEW 1);
`msg one fallback --dry tests/fixtures/one/picker_freebuff_limit.txt` →
`current Beam 1.0 -> pick DeepSeek V4.1 Flash Efficient (row 3), keys: Up
Enter` (dry run); `... picker_session_busy.txt` → `blocker: session is busy
elsewhere -> reroute ... never auto-press take over`.

### READY (next wave, ≤ 6 cards)

| Wave | Cards | Count | Gate to next |
| --- | --- | --- | --- |
| S0c | FALL-WIRE-1 (live picker/blocker tick, integrator) · SLICE-REL-1 (release build + smoke + user walks §6) | 2 | no keys without both Freebuff acks; busy blocker writes zero bytes; user verdict on the slice |
| D0 | **Decision gate (user):** keep/drop/change the parked streams (§2) | — | user picks; then re-cut waves |

`START-1` · `CALM-1` are built (2026-12-22). `DIR-POWER` CLI directory
actions and `one run`, `DIR-INDEX`, `USAGE-1` rows + totals, `FACT-1` hot
list/factory slots and `GUIDE-1` are built (2026-12-23). Remaining v5 cards
parked in §2.3 (cut into a wave at/after D0): `CLI-1`, `ACCT-1`; e2e
`one-factories`/`one-home-pc`/`one-remote` and `one-supply` (`FACT-UI`,
`FACT-WIRE` and `SUPPLY-1` code done 2026-12-23).

### BLOCKED

CORE-8 rerun (Nvidia image screening 503) and a real freecode prompt on Linux
(needs CLI install + `freecode login`) stay blocked on outside factors;
neither blocks ONE.

### INBOX (ideas not scheduled)

- Phone one-liner: `send one <idea>` queues an INBOX card.
- Assistant voice: optional spoken "While you were gone" summary.
- In-process hot swap on Linux after restart-based reload works.

## 2. Roadmap (v4: slice first, then decide what is worth building)

### 2.1 Milestones

| Milestone | When | Exit (seen, not claimed) |
| --- | --- | --- |
| **S0 Proof slice** | now (code done; release + user try next) | release exe opens on HOME with 4 rail buttons; BOARD reads the folder; walk test 5/5; picker + session-busy fallback dry-run; user walks §6 checklist and says "this is simpler" or lists changes |
| **D0 Decision gate** | right after S0 | user keeps/drops/changes the parked streams below; only kept streams get carded (≤ 6 per wave) |
| **M1 Locked-and-loaded team, never running out** | after D0 | TEAM is the only model place; Buffy, Assistant, lead, companion + 2 fallbacks load at start with **zero Freebuff**; picker, limit, empty-free-rows and session-busy all reroute automatically (never a dead screen, never auto "take over"); usage per directory; tests + e2e |
| **M2 Folder brain loop + factories in motion** | after M1 | idea → grill → spec → tickets → fresh-context build → two-axis review → done on real files; gates (answers, spec OK, review taste, push); 4 factories (pinned/hot) always in development on one home PC each; takeover digest |
| **M3 Multiplatform + accounts + release** | after M2 | Linux stage build of the same folder layout (linux-buffy); two-PC factory lease; 1–2 account flow (active both, 2nd held, switch both at once); perf budgets hit; old screens deleted after 2 releases + user OK |
| **M4 Reasoning (conditional)** | after D0, in parallel with M1/M2 if picked | `SPIKE-EFFORT` measured; `EFFORT-1` ships only if ≥ 15% lower cost per solved ticket with no success drop |

Relative size after the decision: M1 ~2 days · M2 ~3 days · M3 ~2 days + Linux
stage; M4 spike ~1 day, implementation ~0.5 day only if it wins. The slice
itself is ~1 day (code done).

### 2.2 Workstreams (fully planned — what each stream must deliver)

| # | Stream | Deliverables | Exit check | Cards |
| --- | --- | --- | --- | --- |
| 1 | **Folder structure + directory truth** | `folder.rs` + `board.rs` (done in slice); `DIR-INDEX`: group every chat under `directory_of_chat(root)` + one "Loose chats" bucket (no absolute path); open/refresh by canonical root; re-resolve root when a folder moves; usage rows under `<root>/.buffdeck/usage.jsonl` | `cargo test --bin buffdeck folder:: board::`; e2e `one-dir` (chats counted under the directory) | DIR-INDEX (built 2026-12-23) |
| 2 | **Token usage** | `USAGE-1`: estimate rows `{ts, dir_root, chat, model, engine, prompt_tokens, tool_calls}` appended under `.buffdeck/usage.jsonl` (no secrets; estimate label kept); merged across PCs from the fleet snapshot; feeds the hot list (§5.7), per-directory totals and a compact usage line on TEAM; desktop chats counted as chats, 0 local tokens | fixture totals; hot list built from usage; `one-usage` dry hook | USAGE-1 (rows + totals built 2026-12-23; hot-list wiring stays with FACT-1) |
| 3 | **Model layer: locked and loaded, zero Freebuff** | `ENG-1`: `src/engine.rs` — `EngineId`, `EngineInfo`, `discover` (uptime + freecode + provider slots, never reads secrets), `order_for`, `crew_plan` = `[lead, companion, fallback_1, fallback_2]` (different engines; zero Freebuff order), `next_crew` (limit / picker / SessionBusy / stopped → next; all out → NEEDS YOU with reset time); `TEAM-1`: `src/team.rs` roles, `ModelChoice` (AutoFreeFirst / Pinned / BuiltinRules for manager), `boot_crew()` resolves all picks at start; `CREW-1`: companion job (review next ticket, prepare next step, take over on stall — never a duplicate build); `FALL-WIRE-1`: live tick over PTY snapshots (Freebuff CLI keys only with both acks + `auto_model_fallback`; session-busy → zero bytes, reroute); `TEAM-UI` comes with stream 4 | `cargo test --bin buffdeck engine:: team::`; `crew_plan` with no Freebuff accounts returns 3+ live engines; e2e `one-team-only`, `one-crew` | ENG-1 · TEAM-1 · CREW-1 · FALL-WIRE-1 |
| 4 | **Thin UI (4 screens, ≤ 3 blocks / ≤ 12 controls)** | Slice shell done; then UI-SHELL budgets + `OneUi` state; UI-HOME (Continue, Start with one sentence, Open, factories strip, Assistant panel, gone banner); UI-PROJECT (ribbon, one primary button, work pane hidden until a card is picked, composer, `…` menu); UI-TEAM (Buffy, Assistant, Crew & factories incl. motion switch, fallbacks folded per crew row, consent only when needed, digest only when it exists, lead/companion/fallback rows); UI-SETTINGS (Accounts, Privacy & consent, Appearance, Advanced, old layout); UI-FALLBACK (consent prompt + picker status on TEAM) | pure visibility tests per screen; e2e `one-blocks`, `one-primary-button`, `one-home`, `one-team`; user screen review | UI-SHELL · UI-HOME · UI-PROJECT · UI-TEAM · UI-SETTINGS · UI-FALLBACK |
| 5 | **Folder brain loop (Talks A + B)** | `ORCH-1`: `src/one/plan.rs` step machine (`Guide → Grill → Spec → Tickets → Implement → Checks → Review → Done`; QuickFix skips) + gates (grill answers, spec approval, review taste, push); `BRAIN-2`: step prompts come from `.agents/sequence/*.md` (no hard-coded prompts in UI), grill answers + spec + tickets written as files; `REVIEW-1`: two-axis review (SPEC + STANDARDS) by a different crew member; `TAKE-1`: `src/takeover.rs` presence + away driving (same gates/caps, 4 runs, one per factory) + `.buffdeck/takeover.md` digest | temp-folder tests for the full path, every gate, depends_on, review by another engine; walk test still 5/5 after a run; e2e `one-walktest` | ORCH-1 · BRAIN-2 · REVIEW-1 · TAKE-1 |
| 6 | **Factories in motion** | `FACT-1`: `src/factory.rs` — `project_use_from_chats`, `hot_projects` (> lite in 72 h, or pinned), `toggle_pin` (max 4), `factory_slots` (pinned first, then hottest; state Building/NeedsYou/Queued/Waiting/Empty), `next_up`, `home_pc` (override → local → PC with most recent use), `motion_order`; `FACT-WIRE`: tick schedules ≤ 4 runs (one per factory, round-robin) only on the home PC, signed per-factory lease over fleet, only while present or takeover ON; `FACT-UI`: HOME strip (4 rows, pin, PC chip, `+N next up`) + PROJECT header; home PC override stored in `factory_home_pc` | `factory::` ≥ 16 tests; e2e `one-factories`, `one-home-pc`; hot list thrashes only with 2-tick hysteresis | FACT-1 · FACT-WIRE · FACT-UI |
| 7 | **Multiplatform never running out** | `SYNC-1`: peer usage rows + home-PC lease + lend an idle engine to a paired PC's factory (signed fleet call); `LINUX-1` (linux-buffy): stage build of ONE on `main`, same folder layout, same 1–2 account rule, `one` suite in Linux e2e, HOME + BOARD screenshot; `E2E-1`: Windows windowed `one-*` checks (`one-rail`, `one-home`, `one-dir`, `one-board`, `one-lint`, `one-fallback-dry`, `one-crew`, `one-factories`, `one-home-pc`, `one-team-only`, `one-blocks`, `one-settings`), smoke keeps 13/0/0 (old windowed e2e sets `one_ui=false` for old checks); `PERF-1`: `scripts/perf-windows.ps1` + `docs/PERF-ONE.md` (start ≤ 500 ms, idle ≤ 1% visible / ≤ 0.02 hidden, mem ≤ 120 MB) | stage evidence line with SHA + counts; perf numbers recorded; no engine dead-ends when a PC is offline (lease expires, home PC keeps running) | SYNC-1 · LINUX-1 · E2E-1 · PERF-1 |
| 8 | **Accounts (1–2 flow)** | `ACCT-1`: `src/account_limits/pair.rs` (`MAX_ACCOUNTS = 2`, `paired_accounts`, `plan_switch`, `switch_account`: hold current + restore target on both CLI + Desktop, Desktop `state.json` backup 0600, verify, rollback, never log credentials; 3rd refused with a plain message; 2nd is held and the user is told) + accounts UI copy | `account_limits::` ≥ 12 new tests with temp homes; smoke 13/0/0; not-verified list for a real Desktop swap | ACCT-1 |
| 9 | **Release, guide, cleanup, hot reload** | `REL-1`: release build, user walk (slice first); `GUIDE-1`: `docs/ONE-GUIDE.md` (6 words incl. Directory/Factory, start/open/continue, walk test, picker/blocker fallback, lead+companion+fallbacks, TEAM only place for models, factories, accounts, undo); `CLEAN-1`: delete old screens + remove `one_ui` after 2 releases and user OK (W5); `HOT-1` (linux-buffy): Linux hot-reload watcher | guide ≤ 100 lines and matches the spec; cleanup leaves exactly 4 destinations | REL-1 · GUIDE-1 · CLEAN-1 · HOT-1 |
| 10 | **Reasoning (conditional on cost)** | `SPIKE-EFFORT`: 1-day, read-only spike on our logs + 10 real tickets: compare engine-default effort vs step map (medium default, high implement + first retry, never max) on tokens per solved ticket and success; record numbers in `docs/REASONING-ONE.md`; `EFFORT-1` only if ≥ 15% lower cost per solved ticket with no success drop: `effort_for(step, attempt)` in `src/effort.rs`, pass-through only where the engine exposes effort, `Settings.adaptive_reasoning` default OFF, TEAM shows effort used; no per-turn re-picking | spike numbers in doc; stop/go recorded in TASKS.md; if no win, no product code | SPIKE-EFFORT · EFFORT-1 (conditional) |
| 11 | **Free supply guarantee (v5)** | `SUPPLY-1`: `engine::free_pool` counts ready free sources across engines and paired PCs (freecode, hosted zero-price catalog, enabled free providers, Freebuff only with both acks + switch); target ≥ 3 ready sources on different engines (zero Freebuff); refill (next free model via Layer 1, free catalog refresh, next ready account by lowest `today_tokens`), rotate in the same tick, `Cooling` with reset time, auto-resume when a source returns, one activity line; lends an idle engine from a paired PC via the factory lease | tests: limit → next source in one tick; all out → NEEDS YOU with reset time then auto-resume; no `Paid plan` row; zero-Freebuff pool ≥ 3; e2e `one-supply` | SUPPLY-1 |
| 12 | **Other PCs with one click (v5)** | `REMOTE-1`: `Runs on <PC>` chip menu on every factory row + PROJECT header (this PC + paired PCs with online state; `Open on <PC>`, `Stop`, `Take over here`); one click moves `Settings.factory_home_pc` and sends one signed peer call so that PC claims the lease and runs; offline PC waits with a plain line, no silent move; signed factory actions only (never remote settings/accounts/models/shell) | tests: move sends one signed call; the other PC never runs before the lease; offline shows `· offline` and does not move; e2e `one-remote` | REMOTE-1 |
| 13 | **Obvious start + calm projects (v5)** | `START-1`: HOME's first block = `What do you want to build?` + **Start** (folder `~/Projects/<slug>` or typed path, `ensure_layout`, first card, first step, crew picked silently); first-run HOME = start box + `Open folder…` + Assistant; ONE layout default ON in the M1 beta (D8), old screens under SETTINGS → Advanced; `CALM-1`: HOME ≤ 4 factories + `+N more · Find a project`; one searchable All projects list (≤ 8 rows, `Older (archive)` fold); `Archive` / `Unarchive`; `Settings.known_dirs` registry | tests: Start makes folder + card + step with zero provider/model question; HOME shows ≤ 4 with 30 known dirs; archive hides/restores; ≤ 3 blocks / ≤ 12 controls; e2e `one-start`, `one-calm` | START-1 · CALM-1 |

### 2.3 Parked until the S0 decision (not scheduled)

Nothing below is built before the user tries the slice and picks what is
worth building. Names and `Owns` are reserved; full `/pd` card text is cut at
dispatch time (contracts first, ≤ 6 cards per wave, disjoint `Owns`, one
integrator).

| Card | Owns (reserved) | What it proves | Narrow acceptance |
| --- | --- | --- | --- |
| FALL-WIRE-1 | `src/app/tick/one.rs`, `src/views_one/fallback.rs` | live picker detection on CLI terminals; keys only with both Freebuff acks + switch; session-busy → zero bytes + reroute note; throttle 5 s, max 6/h, blocklist on re-open | planner state tests; gated-off run writes zero bytes; `[fallback]` log line |
| SLICE-REL-1 | `TASKS.md` (integrator) | release exe of the slice; smoke 13/0/0; user walks §6.1 | release starts on HOME; user verdict recorded |
| DIR-INDEX | `src/folder.rs` (extend), `src/one/dir.rs` | **DONE 2026-12-23**: `DirectoryIndex::build` groups chats by `folder::directory_of_chat` under `folder::root_key`; one loose bucket stays off boards; missing roots keep their chats; O(1) lookup by root and chat key; `re_resolve_moved` moves a group to its new canonical root | tests: chats grouped, loose chats excluded from boards, moved folder re-resolves |
| USAGE-1 | `src/usage.rs` (new) | **DONE 2026-12-23 (usage rows + totals)**: append/read `<root>/.buffdeck/usage.jsonl` with canonical `dir_root`; missing file is empty; corrupt lines skipped; unknown secret fields dropped; `merge_usage_rows` + `totals_by_directory` merge local/peer rows by `folder::root_key`; unique chats count desktop rows with 0 tokens; `usage_line` keeps `estimated`; hot-list wiring stays with FACT-1 | totals from fixture; no secrets; estimate label |
| ENG-1 | `src/engine.rs` | **DONE 2026-12-23**: unified crew catalog `order_for` (ready free, non-Freebuff before Freebuff), `crew_plan` (lead + companion + 2 fallbacks on distinct engines, Freebuff last), `next_crew` (limit/picker/session busy/stopped reroutes with `moved to <name> (<reason>)`, failed source cools, all-out NEEDS YOU with earliest reset, never Paid); zero Freebuff plan returns 3+ engines | 13 tests pass: no-Freebuff plan ≥ 3 engines; busy/limit reroute; see `engine::tests` |
| TEAM-1 | `src/team.rs` | **DONE 2026-12-23**: `ModelChoice` (`AutoFreeFirst`, `Pinned`, `BuiltinRules`; Built-in rules manager-only, bad/paid/control/over-long values to Auto), `boot_crew()` (both picks + engine crew), `project_next`, `new_project` and `open_project` (temp-folder board, crew picked silently, missing brain files repaired, existing files kept) | 19 `team::tests` tests pass; bad values sanitize to AutoFreeFirst; BuiltinRules manager-only |
| CREW-1 | `src/one/crew.rs` | **DONE 2026-12-23**: `companion_job` (take over the same building ticket on a lead stall, review a REVIEW ticket, prepare the next planning step alongside a build, standby; NEEDS YOU tickets left for the user; never a build job) and `auto_select`/`reassign_on_event` over `engine::next_crew` for limit/picker/session-busy/stopped | 18 `one::crew` tests pass: companion gets a distinct job; takeover on lead stall; no double build; all-out NEEDS YOU; paid never chosen |
| FALL-WIRE-1 | (see above) | | |
| UI-SHELL | `src/views_one/{mod,state}.rs` | OneUi state, budget tables (≤ 3 blocks, ≤ 12 controls), collapse helper | budget tests for all 4 screens |
| UI-HOME | `src/views_one/home.rs` | Continue, Start (one sentence → Go), Open, factories strip, Assistant panel (whitelisted intents), gone banner | `assistant_intent` tests, `factory_rows` tests, one primary button |
| UI-PROJECT | `src/views_one/{project,card}.rs` | ribbon, one primary button, 7 columns + NEEDS YOU, work pane hidden until a card is picked, composer, `…` menu | `ribbon_step`, tab tests, hidden work pane test |
| UI-TEAM | `src/views_one/team.rs` | Buffy, Assistant, Crew & factories (motion switch, fallbacks folded, consent only when needed, digest only when it exists), lead/companion/fallback rows | row tests + ≤ 12 controls + collapsed defaults |
| UI-SETTINGS | `src/views_one/settings.rs` | 4 rows + Advanced (old CONFIG renderers), search, link to TEAM | ≤ 8 controls test; no model control outside TEAM |
| UI-FALLBACK | `src/views_one/fallback.rs` | consent prompt + picker status on the TEAM block | planner tests ≥ 10 |
| ORCH-1 | `src/one/plan.rs` | **DONE 2026-12-23**: `Step` machine (`Guide → Grill → Spec → Tickets → Implement → Checks → Review → Done`; QuickFix goes straight to Implement), `PlanGates` (grill answers, spec approval, review taste, push), `plan_ready`, `advance`, `ready_tickets` (depends_on all Done, skips NEEDS YOU/Done) and `reviewer_for` (another engine); every gate refuses then allows; full temp-folder walk keeps walktest 5/5 | 14 `one::plan` tests pass |
| BRAIN-2 | `src/one/prompts.rs` | **DONE 2026-12-27**: `read_prompt` opens `.agents/sequence/<step>.md` (Guide opens `AGENTS.md`, QuickFix opens `quickfix.md`, Done has no prompt) and returns the file text; `kickoff_text` passes only the map path, step file and ticket path; `write_grill_answers`, `write_spec` and `write_tickets` write `docs/specs/NNN-*.md` (section merge keeps other sections), link `spec` on the ticket and cut ticket files in TICKETS; missing files and empty input give plain reasons | 11 `one::prompts` tests pass |
| REVIEW-1 | `src/one/review.rs` | two-axis review (SPEC + STANDARDS) by a different crew member; `docs/reviews/NNN-*.md` | pass needs both axes; reviewer engine differs when ready |
| TAKE-1 | `src/takeover.rs` | presence + away driving + digest | ≥ 12 tests: transitions, 4-run cap, gates, digest |
| FACT-1 | `src/factory.rs` | **DONE 2026-12-23**: `hot_projects`, `hot_projects_from_roots`, `factory_slots` (pins first, 4 slots, next up), `slot_state`, `home_pc_for` and `motion_order`; usage rows from `src/usage.rs` feed the hot list (72 h window, lite 50,000, cold pins, pin ≤ 4) | 21 tests on usage fixtures pass |
| FACT-WIRE | `src/app/tick/factories.rs` | **DONE 2026-12-23**: tick scheduling `plan_factories` (≤ 4 runs, one per factory, round-robin after last started, home PC only, present or `Settings.takeover_when_away` default OFF with `away_after_min` default 10, lease of another PC blocks, own 30 s lease renewed/released, next ready ticket in the same tick cycle, signed `open`/`stop`/`run` commands); TEAM switch and `Away after [10] min` button. Claims lease and records the run; engine execution stays outside this card | tests: never 2 PCs on one factory; no runs when motion OFF; away without takeover; away with takeover; home PC only; round-robin cap 4; next ticket; lease claim/release; fleet peer uses; settings defaults; 10 tests pass |
| FACT-UI | `src/views_one/factories.rs` | **DONE 2026-12-23**: HOME 4-slot strip (pinned first, hottest, recent) + pin + state line + `Runs on <PC>` chip and menu (`this PC`, paired PCs online/offline, `Open on <PC>`, `Stop`, `Take over here`) + `+N next up`; PROJECT header pin + chip; move sets `factory_home_pc`, pins, sends one signed `lease` call; offline stays with a plain message, no silent move | tests: chip labels, menu order/entries, state lines, strip order/next up, other-PC read-only offline, PROJECT chip; hooks `one-factories`, `one-home-pc-*`, `one-board-pc`; 6 `views_one::factories` tests pass; e2e not run |
| SYNC-1 | `src/workspace_sync.rs` (extend), `src/control/remote/` | peer usage rows, home-PC lease, lend idle engine | signed lease tests; stale lease expires |
| LINUX-1 | `scripts/e2e.sh` on `linux/one-e2e` (linux-buffy) | Linux stage build of ONE | fmt/clippy/tests/e2e + launch screenshot; same folder layout |
| E2E-1 | `scripts/e2e-windows.ps1`, `scripts/smoke-windows.ps1` | windowed `one-*` checks; old checks run with `one_ui=false` | both scripts exit 0 with counts |
| PERF-1 | `scripts/perf-windows.ps1`, `docs/PERF-ONE.md` | perf probe + numbers | start/idle/mem printed against budgets |
| ACCT-1 | `src/account_limits/**`, `src/app/accounts.rs`, `src/views_accounts.rs`, `src/views_deck/launcher.rs` | 1–2 account flow: active both, 2nd held, switch both at once | ≥ 12 tests; Desktop backup 0600; rollback; 3rd refused |
| CLI-1 | `src/msg_cli/one.rs` (extend) | `one factories`, `one team`, `one takeover status`, `one home` | ≥ 8 more tests |
| GUIDE-1 | `docs/ONE-GUIDE.md` | **DONE 2026-12-23**: [ONE-GUIDE.md](ONE-GUIDE.md) (100 lines) with the 6 words, 2 files, start/open/continue, walk test, picker/blocker fallback, lead+companion+fallbacks, TEAM-only models, factories/accounts/undo, current controls and CLI directory actions; stale built/parked rows refreshed | ≤ 100 lines, matches spec |
| CLEAN-1 | old view modules + `src/app/nav.rs` | delete old screens, remove `one_ui` after user OK | 4 destinations remain; tests green |
| SPIKE-EFFORT | `docs/REASONING-ONE.md` (numbers) | cost per solved ticket: engine default vs step map (medium/high ladder) | numbers + stop/go decision recorded |
| EFFORT-1 (cond.) | `src/effort.rs` | `effort_for(step, attempt)` + switch, only if spike wins | ≥ 8 tests; default OFF; never max default |
| START-1 | `src/views_one/home.rs`, `src/team.rs` (extend) | **DONE 2026-12-22** (in `src/views_one/mod.rs` + `src/folder.rs`): HOME first block `What do you want to build?` + **Start** creates folder, brain files, first card (GRILLING); ONE layout default ON | tests: Start makes folder + card + step with no provider/model question; first-run HOME 2 blocks; e2e `one-start` |
| CALM-1 | `src/views_one/{home,projects}.rs`, `src/config/` (`known_dirs`) | **DONE 2026-12-22; refreshed 2026-12-23**: HOME ≤ 4 projects + one search line (≤ 8 rows, archived after active; `ARCHIVED` pill; `set_known_archived`); `Archive` / `Unarchive` BOARD button built (`one-archive`; folder stays on disk); v6 correction set `one_ui` default OFF (see FULL-ONE-1) | tests: 30 known dirs → HOME shows 4; archive hides and restores; ≤ 3 blocks / ≤ 12 controls |
| DIR-POWER | `src/folder.rs` (extend), `src/msg_cli/one.rs` | **DONE 2026-12-23 (CLI directory actions + `one run`)**: `buffdeck-msg one start|open|list|archive|unarchive|run <dir> [--pc <PC>]` updates `Settings.known_dirs`, `last_cwd` and `factory_home_pc` with the app closed; `one list --all` adds archived + missing groups; moved folder re-resolves; archive never deletes; local `one run` writes the lease marker, `--pc` moves the home PC/pin and waits on an offline PC (no silent move) | tests: each command changes the same state as the UI; moved folder re-resolves; archive never deletes; `one_run` 4 tests pass |
| REMOTE-1 | `src/control/remote/`, `src/views_one/factories.rs`, `src/app/tick/factories.rs` | **PART 2026-12-23 (REMOTE-1a + REMOTE-1b)**: home PC map, pin-on-move, factory lease marker and `one run <dir> [--pc <PC>]`; signed `/factory-action` route and client call for `run`, `stop`, `lease`, `open` on a directory root (agent/control trust, 30/min, lease before run, one signed call per move, offline waits, refuses settings/accounts/models/shell). App tick factory commands (`open`/`stop`/`run`) are applied in FACT-WIRE. HOME/PROJECT `Runs on <PC>` chip/menu is in FACT-UI. Still open: e2e `one-remote` | tests: lease live/expire, pin on move + pin cap, `one run` local lease and offline wait, handler trust/action limits, lease before run/stop release, route trust/429, one signed call per move, offline no silent move; `remote::factories` 11 tests + `one_run` 4 tests pass |
| SUPPLY-1 | `src/engine.rs`, `src/team.rs`, `src/app/tick/one.rs` | **DONE 2026-12-23 (pool core + TEAM line)**: `src/engine.rs` `free_pool` (≥ 3 ready sources on different engines, zero Freebuff), `select_source`, same-tick `advance_after_limit` activity line, `Cooling` + reset time, `auto_resume`, paid rows never picked, `pool_from_statuses` (Freebuff gated by both acks + switch, provider slots, read-only Desktop skipped) and a paired-PC leased source; TEAM shows `pool_line`. App tick factory scheduling stays with FACT-WIRE; e2e `one-supply` not run | `engine::` 13 tests: limit → next source in one tick; all out → auto-resume; never Paid; zero-Freebuff pool ≥ 3; paired-PC lend; pool line |

## 3. Contracts (slice S0 — fixed and implemented)

### 3.1 Module layout and ownership

| Path | Owner | State |
| --- | --- | --- |
| `src/folder.rs` | FOLDER-1 (done) | directory_of, directory_of_chat, ensure_layout, ticket parse/write, walktest |
| `src/board.rs` | FOLDER-1 (done) | TicketStage, COLUMNS, Board, board_from_folder, needs_you |
| `src/fallback.rs` | FALL-1 (done) | picker detect, policy, keys, session-busy blocker, signature |
| `src/views_one/mod.rs` | integrator S0-SHELL (done) | OneScreen, ONE_NAV (4), OneUi, rail + 4 screens; pure helpers first |
| `src/msg_cli/one.rs` | integrator S0-C0 (done) | `buffdeck-msg one walktest|board|fallback --dry` |
| `src/config/settings.rs` | integrator (done) | `one_ui`, `auto_model_fallback`, `allow_training_free_models` |
| `tests/fixtures/one/**` | F0 (done) | folder fixture + picker texts incl. session-busy |
| `src/engine.rs`, `src/team.rs`, `src/one/**`, `src/takeover.rs`, `src/factory.rs`, `src/usage.rs` | parked cards (streams 3, 5, 6, 2) | not created yet |
| `src/views_one/{home,project,team,settings,fallback,state,factories}.rs` | parked UI cards | not created yet |
| `src/account_limits/pair.rs` | ACCT-1 | not created yet |

**Hot files — integrator (windows-buffy) only, always:**
`Cargo.toml`, `src/main.rs`, `src/app/**`, `src/ui_state.rs`, `src/config/**`,
`src/actions.rs`, `src/msg_cli/{mod,help,dispatch}.rs`, `src/views_settings/**`,
`src/views_workbench/mod.rs`, `src/views_deck/mod.rs`, `README.md`, `TASKS.md`,
`CHANGELOG.md`, `CORE-SPEC.md`, `AGENTS.md`, `docs/KANBAN.md`, `docs/ONE-*.md`,
`docs/DUAL-OS-*.md`. Build output (`target/`) is never owned.

### 3.2 Rust seams (slice — implemented, names fixed)

```rust
// src/folder.rs  (FOLDER-1 — done)
pub struct Directory { pub root: PathBuf, pub name: String }
pub fn directory_of(path: &Path) -> Result<Directory, String>;
pub fn directory_of_chat(chat: &ChatSummary) -> Option<Directory>;
pub struct ProjectBrain { pub root: PathBuf, pub map: PathBuf, pub context: PathBuf }
pub fn ensure_layout(root: &Path) -> Result<ProjectBrain, String>;   // creates only missing files
pub struct TicketFile { pub id: String, pub title: String, pub stage: TicketStage,
    pub spec: Option<String>, pub depends_on: Vec<String>, pub engine: Option<String>,
    pub run: Option<String>, pub attempts: u8, pub needs_human: bool }
pub fn read_tickets(root: &Path) -> Vec<TicketFile>;
pub fn write_ticket(root: &Path, t: &TicketFile) -> Result<(), String>;
pub fn set_stage(root: &Path, id: &str, stage: TicketStage) -> Result<(), String>;
pub fn agents_map_lines(root: &Path) -> usize;                       // must be <= 60
pub struct WalkTest { pub ok: bool, pub checks: Vec<(String, bool)>, pub report: String }
pub fn walktest(root: &Path) -> WalkTest;                            // 5 checks, "Walk test: N of 5 checks passed"

// src/board.rs  (FOLDER-1 — done)
pub enum TicketStage { Inbox, Grilling, Spec, Tickets, Building, Review, Done }
pub const COLUMNS: [TicketStage; 7];
pub struct Board { pub tickets: Vec<TicketFile>, pub columns: [Vec<usize>; 7], pub needs_you: Vec<usize> }
pub fn board_from_folder(root: &Path) -> Board;
pub fn needs_you(t: &TicketFile) -> bool;

// src/fallback.rs  (FALL-1 — done)
pub struct PickerOption { pub name: String, pub selected: bool, pub paid: bool,
    pub training: bool, pub promo: bool, pub free_section: bool }
pub struct ModelPicker { pub options: Vec<PickerOption>, pub current: Option<String>, pub signature: u64 }
pub enum PickAction { Pick { index: usize, name: String }, Stop { reason: StopReason }, Wait }
pub enum StopReason { NoFreeOption, TrainingConsentNeeded, Cooling, Blocked }
pub struct FallbackPolicy { pub allow_training: bool, pub allow_paid: bool, pub blocked: Vec<String>,
    pub picks_last_hour: u8, pub current: Option<String> }
pub enum PickerKey { Up, Down, Enter, Esc }
pub fn detect_model_picker(text: &str) -> Option<ModelPicker>;
pub fn pick_fallback(picker: &ModelPicker, policy: &FallbackPolicy) -> PickAction;   // never paid
pub fn picker_keys(picker: &ModelPicker, index: usize) -> Vec<PickerKey>;            // Up/Down x n + Enter
pub enum BlockerKind { SessionBusy }
pub struct SessionBlocker { pub kind: BlockerKind, pub signature: u64 }
pub enum BlockerAction { Reroute }
pub fn detect_blocker(text: &str) -> Option<SessionBlocker>;         // "session is in use elsewhere"
pub fn blocker_action(b: &SessionBlocker) -> BlockerAction;          // always Reroute (never auto "take over")
pub fn keys_bytes(keys: &[PickerKey]) -> Vec<u8>;
pub fn text_signature(text: &str) -> u64;

// src/views_one/mod.rs  (S0-SHELL — done)
pub enum OneScreen { Home, Board, Team, Settings }
pub const ONE_NAV: [(OneScreen, &str, IconName); 4];                 // HOME, BOARD, TEAM, SETTINGS
pub struct OneUi { pub screen: OneScreen, pub selected_ticket: Option<String>,
    pub walk_report: Option<WalkTest>, pub linted_root: String }
```

Planned contracts (cut at dispatch time, after the S0 decision):
`engine::crew_plan/next_crew`, `team::boot_crew`, `factory::{hot_projects,
factory_slots, home_pc, motion_order}`, `one::plan::plan_ready`,
`takeover::next_takeover_action`, `account_limits::pair::switch_account`.

### 3.3 Settings, inputs and fixtures

- Settings added in the slice: `one_ui: bool` (default **false**: the old
  screens stay default; CONFIG → ONE LAYOUT turns the slice on, SETTINGS → OLD
  LAYOUT turns it off; default ON only in the M1 beta after the user OK, D8),
  `auto_model_fallback: bool` (default false; Freebuff keys still need
  `freebuff_ack` + `freebuff_automation_ack`), `allow_training_free_models:
  bool` (default false). Planned: `last_project`, `team_manager_model`,
  `team_assistant_model`, `takeover_enabled`, `takeover_after_min`,
  `factories_in_motion` (true), `factory_pins`, `factory_home_pc`,
  `adaptive_reasoning` (false) — names fixed now, added by their cards.
- `INPUT_IDS` is 77 (new `onedir` on HOME). One primary button per screen.
- Ticket frontmatter (`docs/tickets/NNN-slug.md`): `id`, `title`, `stage`,
  `spec`, `depends_on`, `engine`, `run`, `attempts`, `needs_human`.
- Walk test checks (5): start here (`AGENTS.md` ≤ 60 lines); current state
  (`context.md`); tickets read cleanly; prompts catalog (`.agents/README.md` +
  sequence); evidence (`.buffdeck/runs/`).
- Fixtures auto-checked by `msg_cli::one::tests`: `demo-app/` passes walk test
  (5/5) and reads 4 tickets (1 building, 1 review needs you, 1 spec, 1 inbox);
  `picker_freebuff_limit.txt` picks a free non-paid row; `picker_no_free.txt`
  stops `NoFreeOption` (even with `allow_paid`); `picker_session_busy.txt` is a
  blocker → `Reroute`; `picker_no_picker.txt` is neither.

## 4. Slice S0 cards (done) and the next wave

**S0-C0 CONTRACTS + SHELL** (integrator; done): stubs for `folder.rs`,
`board.rs`, `fallback.rs`; settings fields; `OneUi` + 4 rail buttons + HOME /
BOARD / TEAM / SETTINGS; `src/msg_cli/one.rs`; old-layout switches.
Acceptance: `cargo check --all-targets` 0.

**S0-F0 FIXTURES** (done): `tests/fixtures/one/**` — 27 files (folder fixture,
picker texts, session-busy text, README). AGENTS.md 28 lines.

**S0-FOLDER FOLDER-1** (done): `src/folder.rs` + `src/board.rs`; 27 + 5 tests.

**S0-FALL FALL-1** (done): `src/fallback.rs`; 21 tests + 5 fixture tests in
`msg_cli::one`.

**S0-SHELL** (done, integrator): `src/views_one/mod.rs`; 2 tests; full bin
suite 807 passed / 0 failed / 7 ignored.

### Next wave S0c (2 cards, ≤ 6; after the S0 code, before the decision)

**FALL-WIRE-1 — live picker + busy blocker in the tick** (done; integrator-owned; hot files)
- Owns (may write): `src/app/tick/one.rs` (new), `src/app/tick/mod.rs`, `src/views_one/fallback.rs` (new, state + pure planner).
- Reads: `src/fallback.rs`, `src/app/live.rs`, `src/config/settings.rs`, ONE-SPEC.md §8.
- Deliverable: tick phase scans live CLI terminal snapshots (`self.live[slot].snapshot.text`): on a detected picker, build `FallbackPolicy` (current, blocked, picks_last_hour, allow_training from settings) and pick; write `keys_bytes(picker_keys(..))` with `sess.write_bytes` ONLY for Freebuff CLI tabs that pass `freebuff_ack && freebuff_automation_ack && settings.auto_model_fallback`; throttle one action per picker signature (5 s), max 6 per hour, blocklist a model that re-opens the picker, log one `[fallback] model picker: <from> -> <to>` line, never log prompt text or secrets. On `detect_blocker` (SessionBusy): write ZERO bytes (never press Enter/take over), record `moved to <next crew> (session busy)` style note in the activity log. Non-Freebuff/other PTY sessions are added by FALL-WIRE-2 after the decision.
- Acceptance: `cargo test --bin buffdeck views_one::fallback::` + `app::tick::one` planner tests (≥ 8: dedupe by signature, 5 s throttle, 7th pick in hour → stop, blocklist on re-open, gates off → zero bytes, busy blocker → zero bytes + reroute note, paid never chosen, allow_training respected); clippy/fmt clean.
- Do not touch: `src/folder.rs`, `src/board.rs`, `src/fallback.rs` (read-only), build output.
- Report: files · commands + exit codes · what was not verified (real Freebuff picker live).
- Done (2026-12-23): `src/views_one/fallback.rs` (state + pure planner) and `src/app/tick/one.rs` (tick phase), wired into `src/app/tick/mod.rs`, `src/app/view.rs` and `src/app/boot.rs`; `cargo test --bin buffdeck fallback` 35 passed (planner + tick tests cover dedupe by signature, 5 s throttle, 7th pick in hour, blocklist on re-open, gates off, busy blocker, paid never chosen, training consent); fmt and clippy clean. A real Freebuff picker live was not verified in this session.

**SLICE-REL-1 — release build + user walk** (integrator + user)
- Owns: `TASKS.md` (records only).
- Deliverable: close running app → `scripts/dual-os-hotpush.ps1 -Message "..."` (release build + push) → start release → confirm `window opened` ms, PID, answering → ask the user to walk the §6.1 slice checklist (or record "not viewed").
- Acceptance: release exe on HOME with 4 rail buttons; numbers + user verdict recorded.

## 5. Verification protocol (integrator, every wave)

1. **Snapshot before dispatch:** `git status --porcelain=v1 | sort > /tmp/wave-before.txt`.
2. **Delta after:** `comm -13 /tmp/wave-before.txt /tmp/wave-after.txt`; every new path is claimed by one card inside its `Owns`.
3. **Seams:** delete duplicates, fix naming drift against §3.2.
4. **Combined-tree check once:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --bin buffdeck`, then smoke + e2e when the shell changes.
5. **Claims vs results:** a card report is a claim; read the diff and run the check. Levels: compiles → runs → observed on screen.
6. **Commit/push:** standing request — `scripts/dual-os-hotpush.ps1` (release build unless `-SkipBuild` for docs); a2a line to linux-buffy; shared note on milestones.

## 6. Human test checklists

### 6.1 Slice S0 — walk this FIRST (Windows release)

| # | Step | Pass looks like |
| --- | --- | --- |
| 1 | Default layout and ONE home | App opens on the default old screens layout: the left rail has 8 buttons WORK, DECK, CODE, FLEET, AGENTS, HISTORY, CONFIG, MORE, and the top bar has the ONE button. The ONE home is the opt-in layout switched on by the `one_ui` setting (top bar ONE, or CONFIG → ONE LAYOUT (4 rail buttons: HOME, BOARD, TEAM, SETTINGS)); when on, the rail has exactly 4 buttons HOME, BOARD, TEAM, SETTINGS and HOME opens on the `What do you want to build?` box, with no wizard and no provider question |
| 2 | Start or open | HOME: type an idea → **START** → `~/Projects/<slug>` with brain files + card 001 in GRILLING, BOARD opens (no provider/model question). Or type `tests/fixtures/one/demo-app` in the Open folder line → OPEN FOLDER → BOARD opens; missing brain files added; existing files untouched |
| 3 | BOARD | 4 tickets in the right columns read from `docs/tickets/`; NEEDS YOU marked on ticket 002; click a card → spec/engine detail |
| 4 | Walk test | LINT FOLDER → `Walk test: 5 of 5 checks passed` + 5 lines (CLI `buffdeck-msg one walktest <dir>` same) |
| 5 | Picker fallback | `buffdeck-msg one fallback --dry tests/fixtures/one/picker_freebuff_limit.txt` → next free model + keys, never a Paid plan; session-busy text → reroute, never auto "take over" |
| 6 | Back and forth | SETTINGS → Advanced → OPEN OLD SCREENS shows the old screens; CONFIG → ONE LAYOUT returns (saved); TEAM is read-only |
| 7 | Calm HOME | With 30+ known folders HOME shows ≤ 4 projects + one search line; typing in the search finds any folder (≤ 8 rows, archived last); `+N more` shows how many are hidden |
| 8 | Verdict | "this is simpler" — or a short list of what to change; then decide the parked streams (§2.3) |

### 6.2 After the decision (M1/M2, only kept streams)

| # | Step | Pass looks like |
| --- | --- | --- |
| 1 | Team alongside | TEAM: Buffy, Assistant, lead + companion + 2 fallbacks locked and loaded; zero Freebuff signed in and the crew still has ≥ 3 live engines |
| 2 | Never blocked | Simulate: picker with no free rows, engine limit, session-busy text → ticket moves to companion/fallback; no screen asks you to pick; "take over" is never auto-pressed |
| 3 | Flow | Idea → Buffy asks 1–5 questions → Approve spec → tickets build in fresh contexts → another crew member reviews → Review OK; one primary button on each screen |
| 4 | Factories | HOME shows 4 slots (pinned, then hot > lite tokens in 72 h) + `+N next up`; 4 in motion = all 4 building; one home PC each; 5th pin refused |
| 5 | Usage | Per-directory token estimate visible from the hot list / usage line; no secrets |
| 6 | Takeover | TEAM switch on; walk away; return → "While you were gone" + digest |
| 7 | Accounts | 2nd Freebuff account is HELD (not logged in); switch turns CLI + Desktop on at once; 3rd refused |
| 8 | Multiplatform | Linux stage build: same folder layout, same rules, `one` e2e suite green |
| 9 | Reasoning (only if built) | Card shows effort used; medium default, high implement/retry, never max; spike numbers recorded |
| 10 | Feel | start ≤ 0.5 s; idle CPU ≤ 1%; mem ≤ 120 MB; ≤ 3 blocks / ≤ 12 controls per screen |
| 11 | One start (v5) | First-run HOME is one box `What do you want to build?` + **Start**; type "a todo app" → a folder exists with brain files, 1 card and the first step running; no provider/model/engine question appeared |
| 12 | Calm projects (v5) | With 30+ folders HOME shows ≤ 4 factories + `+N more · Find a project`; the full list opens in one search; Archive hides a project and Unarchive brings it back |
| 13 | One-click PC (v5) | Pick a paired online PC on the `Runs on <PC>` chip → it starts the factory there; `Take over here` moves it back; an offline PC waits with a plain line |
| 14 | Never run out (v5) | Limit + no free picker row (or busy session) → next source in the same tick; all sources out → reset time shown and work resumes by itself when capacity returns; no paid row ever picked |
| 15 | Directory power (v5) | `buffdeck-msg one start|open|list|archive|unarchive` works with the app closed and matches the UI state; `one run <dir> [--pc]` waits on REMOTE-1 |

## 7. Risk register

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Slice still feels complex | core goal missed again | slice is 4 rail buttons + one board + one walk test + one fallback; nothing else on screen; user walks §6.1 before anything else is built |
| Layout default drifts again | user sees the wrong layout or a gutted screen | v6 correction: old screens default (`one_ui` OFF); top bar **ONE** button opens the full ONE layout; legacy e2e seed `one_ui=false`; `one-*` e2e seed `one_ui=true`; old features never removed |
| Directory identity drifts (moved/renamed folder, Windows path prefix) | chats/boards split or lost | canonical root via `directory_of`, `\\?\` stripped, re-resolve on open; pins keyed by root; loose chats excluded; tests on both path forms |
| Chat with a relative/missing project path | wrongly lands on a board | `directory_of_chat` requires `project_root` or an absolute `project`; loose bucket only |
| Busy session ("in use elsewhere") auto-takeover would stop the other chat | data loss / broken session | `detect_blocker` → `Reroute` only; zero bytes written on busy; tests assert no Enter; only the user moves a session |
| Still leaning on Freebuff | dead ends when Freebuff is limited/absent | crew plan works with zero Freebuff (freecode + hosted + providers); Freebuff optional behind acks + switch; `crew_plan` test with no Freebuff; `SUPPLY-1` free pool ≥ 3 engines |
| All free sources truly out at once | work stalls; user worries | pool refills and rotates first; then NEEDS YOU with the earliest reset time and auto-resume when a source returns; never a paid row; one plain line |
| Remote PC offline or lease stuck | factory frozen or runs twice | offline shows `· offline` and waits (no silent move); `Run here instead`; lease renews every tick and expires when a run ends; one home PC only |
| Project list grows, user overwhelmed | back to the old clutter | HOME shows ≤ 4 factories + one search line; all projects in one searchable list; Archive hides old folders without deleting; `CALM-1` tests with 30+ folders |
| Companion duplicates work (teams cost 1.8–5.1× in benchmarks) | wasted tokens | companion has a distinct job: review next ticket, prep next step, take over on stall; CREW-1 tests |
| Reasoning effort costs more than it saves | wasted tokens, no quality gain | `SPIKE-EFFORT` first (medium default, high implement/retry, never max); `EFFORT-1` only if ≥ 15% lower cost per solved ticket; no per-turn re-picking |
| Hot list thrashes | factories jump in and out | 2-tick hysteresis below lite; pins never drop; one activity line per change |
| 4 parallel runs overload one PC | slow UI, limits | one run per factory, 4 max, round-robin; idle/perf budgets gate M3 |
| Two PCs run the same factory | git conflicts, double spend | one home PC + signed per-factory lease; peer view read-only `Runs on <PC>` |
| Motion ignores gates or spends money | trust loss, cost | hard gates (answers, spec OK, review taste, push); paid never; training consent; Freebuff acks |
| Token estimate misses desktop chats | hot project not detected | desktop counts as chats, 0 local tokens; pin keeps it; estimate label stays |
| Release LTO build 5–8 min | slow loop | dev/debug for checks; release only at milestones |
| Windows locks the running release exe | rebuild fails | close app → build → start (documented in hotpush/REL-1) |
| Desktop session swap (1–2 accounts) corrupts `state.json` | signed out / broken app | backup 0600 first, swap, verify, rollback; temp-home tests; never log credentials |

## 8. Definition of Done (every card)

- The narrow acceptance command ran and passed (command + exit code).
- New pure logic has unit tests; no new crates; no secrets in logs/tests.
- `cargo fmt` clean on touched files; no path outside `Owns` modified.
- Every screen has one job, one primary button, ≤ 3 blocks and ≤ 12 controls;
  no model/provider words outside TEAM (except the read-only "who" chip).
- v5 invariants: HOME lists ≤ 4 projects + one search line; the free supply
  refills, rotates and resumes without the user (never paid, no "ran out"
  question); remote actions are signed factory actions only; archive hides,
  never deletes.
- Project truth lives in the directory; no new project state keyed by display
  name; `Settings` holds only per-PC choices.
- Never auto-press "take over"; never pick a paid model; never write a key
  without the gates.
- Report: files changed · commands + exit codes · what was not verified.

## 9. Dispatch checklist (S0c ready)

- [x] Spec + contracts written (ONE-SPEC.md v4, §3 here)
- [x] Slice cards done with disjoint `Owns` and narrow acceptance
- [x] Pre-wave `git status` snapshot taken (S0: `/tmp/wave-before.txt`)
- [x] Slice S0 integrated: full `cargo test --bin buffdeck` 807/0/7 on the combined tree
- [x] START-1 + CALM-1 built (2026-12-22): full `cargo test --bin buffdeck` 819/0/7; clippy `-D warnings` + fmt clean
- [x] FULL-ONE-1 v6 correction built (2026-12-22): full `cargo test --bin buffdeck` 823/0/7; clippy `-D warnings` + fmt clean; UI not viewed
- [ ] S0c delta check + combined fmt/clippy/tests
- [ ] Release build + user walk (§6.1)
- [ ] D0 decision recorded; parked streams re-cut into ≤ 6-card waves

## 10. Log

- 2026-12-22 (Buffy Loop native control layer v2 — app-driven control +
  info): `src/buffy_ctl.rs` v2 (15 commands: adds `start <idea>`, `home`,
  `board`, `team`, `settings`, `one`, `old`, `select <card>`; `info
  [--json]`, `state --json`, `answer:` output), new `src/app/tick/buffy.rs`
  app tick bridge (`tick_buffy`, 250 ms poll, 1 s state/info write, drives
  the real UI, verifies `state.md`, `process.lock`), `state.md`
  layout/screen/selected/answers, `info.json`, HTTP `GET /ctl/buffy-info` +
  `POST /ctl/buffy-command`, `buffdeck-msg ctl` alias, top bar `ONE` +
  `EASY PATH` pill and `OLD UI` button inside ONE; old UI stays the default
  (`one_ui` false). Evidence (Windows): `cargo test --bin buffdeck buffy_ctl`
  9 passed; full bin tests 851 passed / 0 failed / 7 ignored; fmt 0; clippy
  `-D warnings` 0; live temp-home app run 26/26 checks passed (old/workbench
  at start, 10 ctl commands + HTTP command applied with state/info/context
  effects, HTTP info 200, WM_CLOSE exit 0). Not verified: on-screen look of
  the top bar buttons; release build + windowed e2e not re-run at entry
  time.
- 2026-12-22 (Buffy Loop text control layer v1): new `src/buffy_ctl.rs` +
  `mod buffy_ctl;` and `buffdeck ctl` dispatch in `src/main.rs`. Control
  folder `C:\Users\B1NDL\Work\loop` (`BUFFDECK_LOOP_DIR` override):
  `state.md`, `commands.md`, `results.md`, `unsorted.md`. Commands v1:
  `refresh`, `open <project>`, `ask <text>`, `start next`, `stop`,
  `note <text>`, `park <text>`. `ok` only after the effect is visible in
  `state.md`; `fail: <reason>` otherwise; unknown lines stay put, get
  `fail: unknown command`, and go to `unsorted.md`. `buffdeck ctl state`
  prints `state.md`; `buffdeck ctl "<command>"` appends, waits briefly,
  prints the result line. Local files only; read-only on repos and chats.
  Evidence: `cargo test --bin buffdeck buffy_ctl` 6 passed / 0 failed; fmt 0;
  clippy `-D warnings` 0; no UI change.

- 2026-12-22 (v6.1 vision pass — VISION-1 built): user said: "It needs to
  reflect our vision: Every worker works together as a team. The directory is
  the one source of truth. Simple, elegant, 1970s Unix style. Full featured,
  without cluttering the stage, ONE SIMPLE ELEGANT LOOP in a crowded area is ok
  for now." Code: `src/theme.rs` `UNIX` palette (phosphor green/amber on
  near-black) + default fallback; `src/config/tabs.rs` `THEMES` 4 (`unix`,
  "Unix 1970s"); `src/config/settings.rs` default theme `unix`;
  `src/views_settings/appearance.rs` tile palette; `src/views_one/mod.rs`
  Unix helpers (`one_btn`, `unix_card`, `unix_header`, local square `[STATE]`
  tag), square corners, `$` prompts, `->` ribbon with inverse current step,
  BOARD `DIR` + `TEAM` lines, TEAM `ONE TEAM · ONE LOOP` table; `team_plan` +
  2 tests. Docs: ONE-SPEC header/§2 vision pass/§5 style/D24, ONE-KANBAN
  v6.1 (N6, DONE VISION-1, log), CHANGELOG, TASKS, AGENTS. Evidence
  (Windows): fmt 0; clippy `-D warnings` 0; `cargo test --bin buffdeck` **832
  passed / 0 failed / 7 ignored**. Not verified: the Unix look on screen (UI
  not viewed), old windowed/WSL e2e not re-run.
- 2026-12-22 (v6 correction — FULL-ONE-1 built): user said the app was
  simplified "way too much... like you got rid of everything" and asked for
  simple, elegant, full-featured screens with clarifiers. Answers: keep all old
  features; new core features up front and visible; keep the old layout as the
  default; HOME = Start + 4 factories + search + Assistant; restore full
  features in ONE screens first; SUPPLY-1 includes paired-PC borrowing. Code:
  `Settings.one_ui` default OFF again + explicit `true` kept; new settings
  `team_manager_model`, `team_assistant_model`, `factories_in_motion`,
  `factory_pins`; `folder::toggle_pin` / `is_pinned` / `order_factories` /
  `home_factories` (pins chosen before the 4-slot cut) / `add_note`;
  `views_one` HOME (start + factories with pin/status/PC + search + Assistant
  `oneask`), BOARD (flow ribbon, next action, ticket detail, note composer
  `onecompose`, Archive/Unarchive, Open old workbench), TEAM (Buffy/Assistant
  picks, live crew rows, free supply count, REFRESH, START NEXT, switches,
  home PCs), SETTINGS (Accounts, Privacy & consent, Appearance, Advanced,
  Models); top bar **ONE** button (`top-one`); `INPUT_IDS` 81. Evidence
  (Windows): fmt 0; clippy `-D warnings` 0; `cargo test --bin buffdeck` **823
  passed / 0 failed / 7 ignored**. Not verified: the rebuilt screens on screen
  (UI not viewed), old windowed/WSL e2e not re-run, paired-PC lending and
  free-pool refill (SUPPLY-1) not built yet, CLI `one start` (DIR-POWER) not
  built yet.
- 2026-12-22 (START-1 + CALM-1 — built): user said: "Start building START-1
  and CALM-1 now: make HOME open on the 'What do you want to build?' box with
  Start, show at most 4 projects with one search line, and turn the ONE layout
  on by default so I can actually start a project without the complex old
  screens." Code: `src/folder.rs` (`KnownDir`, `start_project`, `touch_known_dir`,
  `set_known_archived`, `home_known`, `seed_known_from_cwd`, `same_root`,
  `known_now`; `HOME_PROJECTS` 4, `SEARCH_PROJECTS` 8, `KNOWN_DIRS_CAP` 200) +
  `known_tests` 5 tests; `src/config/settings.rs` (`one_ui` default true via
  `default_true`, explicit `false` kept; `known_dirs` field) + `config::tests`
  updated; `src/app/boot.rs` seeds `last_cwd` into `known_dirs`;
  `src/views_one/mod.rs` (HOME = START A PROJECT box + PROJECTS: ≤ 4 rows, one
  search line, Open folder line; START/Enter + row click open BOARD; SETTINGS →
  Advanced → OPEN OLD SCREENS; no PROVIDER/MODEL words on HOME);
  `src/app/consts.rs` `INPUT_IDS` 79 (`oneidea`, `onefind`); `src/app/inputs.rs`
  Enter for `oneidea`/`onedir`/`onefind`; `scripts/e2e.sh` `write_settings`
  adds `one_ui=false`; `scripts/e2e-windows.ps1` seeds `one_ui=false`.
  Evidence (Windows): `cargo fmt` 0; `cargo check --all-targets` 0; `cargo
  clippy --all-targets -- -D warnings` 0; `cargo test --bin buffdeck` **819
  passed / 0 failed / 7 ignored**. Not verified: the new HOME on screen (UI
  not viewed), old windowed/WSL e2e not re-run, Archive/Unarchive button in
  the UI, CLI `one start` (DIR-POWER) not built yet.
- 2026-12-22 (v5 direction — docs only): user said the app "needs to be
  completely able to sustain free APIs without the user ever worrying about
  running out", must "control his or her other PCs with ease, and not feel
  overwhelmed by the number of projects", the "layout is way too complex — I
  don't even know how to start a project", and "dir is source of truth — we
  will give much more power to the directory systems themselves". Recorded
  in **ONE-SPEC v5**: §2 fifth pass, §5.1 HOME start-first + ≤ 4 factories,
  §5.2 `Runs on <PC>` menu, §5.8 directory as the unit of work, new §5.10 (one
  start, few projects) and §5.11 (other PCs with one click), §8 free supply
  guarantee (pool, refill, same-tick rotate, auto-resume, never paid), §12
  rules, D19–D23, §14.2 items 10–14. ONE-KANBAN: N3, streams 11–13, parked
  cards `START-1`, `CALM-1`, `DIR-POWER`, `REMOTE-1`, `SUPPLY-1`, §6.2 items
  11–15, risk rows, DoD invariants. No code changed or tested (docs only).
- 2026-12-22 (fifth pass — N1 + W0): user said: "Go — approve the ONE-SPEC
  defaults and start W0: write the contracts and fixtures, keep one_ui off,
  and confirm the old tests still pass." Recorded: **N1 approved** (D1–D18
  stand); **W0 done** = contracts (`src/folder.rs`, `src/board.rs`,
  `src/fallback.rs`, `src/views_one/mod.rs`, `src/msg_cli/one.rs`) + fixtures
  (`tests/fixtures/one/**`, 27 files), already pushed in `a35e4b7`;
  **`Settings.one_ui` default changed to OFF** (old screens stay default;
  CONFIG → ONE LAYOUT turns the slice on, SETTINGS → OLD LAYOUT turns it off;
  D8 unchanged for the later beta default ON). New test
  `config::tests::one_ui_is_off_by_default_and_slice_flags_stay_off`; full
  `cargo test --bin buffdeck` **808 passed / 0 failed / 7 ignored**; clippy
  `-D warnings` and fmt clean; old windowed e2e not re-run.
- 2026-12-22 (fourth pass): user said: make the project directory much more
  important — the ultimate source of truth, each chat and project belongs_to
  one directory, simple/elegant/efficient; prove the simplicity with one thin
  slice first (BOARD with 4 rail buttons, folder walk test, picker fallback)
  before building the rest, then decide what else is worth building; revise the
  full roadmap (folder structure, token usage, multiplatform never running
  out, don't lean on Freebuff, model layer locked and loaded); never show the
  "paid session is in use elsewhere / take over" screen — always a 2nd agent
  alongside + a fallback model + another, auto-selected; reasoning effort
  change (medium navigate, max implement) only if the cost is worth it — use
  `/pd` to find the best reasoning solutions. **v4** adds §5.8 directory truth,
  §5.9 lead + companion + 2 fallbacks + busy-session reroute, Blocker 2 in §8,
  D15–D18, `docs/REASONING-ONE.md`, §15 reasoning decision (spike first; static
  step map only if ≥ 15% cost win; no per-turn re-picking), and replaces the
  25-card up-front plan with **Slice S0** + a 10-stream roadmap + parked card
  table. **Slice S0 built this pass:** `src/folder.rs` + `src/board.rs`
  (32 tests), `src/fallback.rs` (21 tests), `src/views_one/mod.rs` (4 rail
  buttons, HOME/BOARD/TEAM/SETTINGS), `src/msg_cli/one.rs` (walktest/board/
  fallback --dry, 5 fixture tests), fixtures `tests/fixtures/one/**` (27
  files), settings `one_ui` default ON + `auto_model_fallback` +
  `allow_training_free_models`, `INPUT_IDS` 77 (`onedir`). Combined Windows
  check: `cargo test --bin buffdeck` **807 passed / 0 failed / 7 ignored**;
  CLI dry runs verified on fixtures. Not verified: release build, on-screen
  look, live picker key typing (FALL-WIRE-1), old windowed e2e with
  `one_ui=false` updates (E2E-1).
- 2026-12-22 (third pass): factories in motion (hot list > 50,000 estimated
  prompt tokens in 72 h, pin ≤ 4, 4 slots, next up, home PC), ≤ 3 blocks per
  screen; D12–D14.
- 2026-12-22 (second pass): 4 screens HOME/PROJECT/TEAM/SETTINGS, Buffy +
  Assistant, TEAM as the only model place; 24 cards (superseded by v4).
- 2026-12-22 (account flow): 1–2 accounts per PC; 2nd held; switch both at
  once (ACCT-1 parked in v4).
- 2026-12-22 (first pass): v1 from the user's direction + the two reference
  talks; baseline counts: 11 rail destinations, 45 settings fields, 50
  palette actions, 76 input ids, 9 terminal slots, 10 flowkit buttons, 9
  hosted helpers; release start 312 ms, 86–89 MB, idle 1.0 s CPU per 10 s.
