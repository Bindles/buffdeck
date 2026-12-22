# BuffDeck ONE — kanban, roadmap and tasklist

Status: **v1 (2026-12-22)** — `/pd` plan (parallel delivery: contracts first,
file-disjoint cards, one integrator, verify don't relay).
Spec: [ONE-SPEC.md](ONE-SPEC.md). Core direction: [CORE-SPEC.md](../CORE-SPEC.md).
Dual-OS stages: [DUAL-OS-ROADMAP.md](DUAL-OS-ROADMAP.md).
Companion board (history): [KANBAN.md](KANBAN.md). Evidence: [TASKS.md](../TASKS.md).

## 1. Kanban board (now)

### NEEDS YOU (user decision — one line each, defaults apply if you say "go")

| # | Decision | Default |
| --- | --- | --- |
| N1 | Confirm defaults D1–D8 in [ONE-SPEC.md](ONE-SPEC.md) §13 | Takeover OFF until switched on; Freebuff auto-fallback OFF until both acks + switch; training-notice models OFF until consent; old screens behind Advanced then deleted; 7 columns + NEEDS YOU; reviewer on another engine; flag on in M1 beta |

### IN PROGRESS

Nothing yet. W0 starts when the user says "go" (or approves N1).

### READY (scheduled cards, waves W0–W4 below)

| Wave | Cards | Count | Gate to next wave |
| --- | --- | --- | --- |
| W0 | C0 contracts (integrator) · F0 fixtures | 2 | contract stubs compile; flag off = no behavior change |
| W1 | FOLDER-1 · BOARD-1 · FALL-1 · ENGINE-1 · TAKE-1 · ORCH-1 | 6 | integrator: fmt, clippy, full `cargo test --bin buffdeck` |
| W2 | UI-SHELL · UI-BOARD · UI-ROOM · UI-FLEET · UI-SETTINGS · UI-FALLBACK | 6 | integrator: build + unit tests + screen review |
| W3 | I1 wire (integrator) · ACCT-1 (integrator) · CLI-1 · PERF-1 · E2E-1 · ENG-2 | 6 | Windows smoke + e2e + perf budgets + release build |
| W4 | REL-1 (user test) · STAGE-ONE (linux-buffy) · HOT-1 (linux-buffy) · GUIDE-1 | 4 | user signs off M1; Linux stage evidence |
| W5 | backlog (deletions, hot swap, reruns) | — | after M1 sign-off |

### BLOCKED

None. CORE-8 rerun (Nvidia image screening 503) and real freecode prompt on
Linux (needs CLI install + `freecode login`) stay blocked on outside factors;
neither blocks ONE.

### DONE this wave (docs, 2026-12-22)

| Card | What | Commit |
| --- | --- | --- |
| DOC-ONE | `docs/ONE-SPEC.md`, `docs/ONE-KANBAN.md`, board/docs pointers | this push |

### INBOX (ideas not scheduled)

- In-process hot swap on Linux (no restart) after restart-based reload works.
- Delete old screens (W5, after 2 releases behind Advanced).
- Ask any model: bigger hosted roster on ROOM.
- Phone one-liner: `send one <idea>` queues an INBOX card.

## 2. Roadmap (milestones)

| Milestone | When | Exit (seen, not claimed) |
| --- | --- | --- |
| M0 Contracts frozen | end of W0 | stubs + fixtures on `main`; flag off; all old tests still green |
| M1 ONE beta: **human-tested by the user on Windows** | end of W3 + REL-1 | release exe opens on BOARD; §14 acceptance list of ONE-SPEC walked by the user; 60% scorecard green; perf budgets in §10 hit; user says "simpler" |
| M1.5 Simplification locked | W5 | old screens deleted; only 4 destinations remain |
| M2 Linux stage build of ONE | W4 STAGE-ONE | linux-buffy: fmt/clippy/tests/e2e all on `main`, release launch + screenshot, walk test on Omarchy paths |
| M3 Dual-PC ONE | after M2 | the other PC's project/ticket visible; remote worker/takeover handoff; hot reload reloads ONE on Linux |

Relative size: W0 ~0.5 day · W1 ~2 days · W2 ~2.5 days · W3 ~1.5 days ·
W4 user test + Linux stage ~1 day. Total to M1 beta: about one working week
of agent time.

## 3. Contracts (written in W0 by C0 — every card compiles against these)

### 3.1 Module layout and ownership

| Path | Owner | Kind |
| --- | --- | --- |
| `src/folder.rs` | FOLDER-1 (stub C0) | folder brain, tickets, walk test |
| `src/board.rs` | BOARD-1 (stub C0) | board derived from folder |
| `src/engine.rs` | ENGINE-1, then ENG-2 | unified engine catalog/order |
| `src/fallback.rs` | FALL-1 (stub C0) | model picker detect + policy |
| `src/takeover.rs` | TAKE-1 (stub C0) | presence + takeover machine + digest |
| `src/one/mod.rs` | integrator C0/I1 | module decls + re-exports only |
| `src/one/plan.rs` | ORCH-1, then ENG-2 | step machine + gates + next command |
| `src/views_one/mod.rs`, `state.rs` | UI-SHELL (stub C0) | OneUi state + screen dispatch |
| `src/views_one/board.rs`, `card.rs` | UI-BOARD | BOARD screen |
| `src/views_one/room.rs` | UI-ROOM | ROOM screen |
| `src/views_one/fleet.rs` | UI-FLEET | FLEET screen + takeover controls |
| `src/views_one/settings.rs` | UI-SETTINGS | tiny SETTINGS + Advanced |
| `src/views_one/fallback.rs` | UI-FALLBACK | picker key planner + consent state |
| `src/msg_cli/one.rs` | CLI-1 (stub C0) | `buffdeck-msg one …` |
| `tests/fixtures/one/**` | F0 | folder fixture + picker texts |
| `scripts/perf-windows.ps1`, `docs/PERF-ONE.md` | PERF-1 | perf probe |
| `scripts/e2e-windows.ps1`, `scripts/smoke-windows.ps1` | E2E-1 (then integrator) | one checks |
| `docs/ONE-GUIDE.md` | GUIDE-1 | one-page user guide |
| `src/account_limits/**`, `src/app/accounts.rs`, `src/views_deck/launcher.rs`, `src/views_accounts.rs`, `src/views_settings/engine.rs` | ACCT-1 (windows-buffy, W3, before I1) | 1–2 account flow: active on both, 2nd held, switch both at once |

**Hot files — integrator (windows-buffy) only, always:**
`Cargo.toml`, `src/main.rs`, `src/app/**`, `src/ui_state.rs`, `src/config/**`,
`src/actions.rs`, `src/msg_cli/{mod,help,dispatch}.rs`, `src/views_workbench/mod.rs`,
`src/views_deck/mod.rs`, `README.md`, `TASKS.md`, `CHANGELOG.md`,
`CORE-SPEC.md`, `docs/KANBAN.md`, `docs/ONE-*.md`, `docs/DUAL-OS-*.md`.
No card owns a hot file. Build output (`target/`) is never owned.

### 3.2 Rust seams (W0 stubs; names are fixed)

```rust
// src/folder.rs  (FOLDER-1)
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
pub fn walktest(root: &Path) -> WalkTest;

// src/board.rs  (BOARD-1)
pub enum TicketStage { Inbox, Grilling, Spec, Tickets, Building, Review, Done }
pub const COLUMNS: [TicketStage; 7];
pub struct Board { pub tickets: Vec<TicketFile>, pub columns: [Vec<usize>; 7], pub needs_you: Vec<usize> }
pub fn board_from_folder(root: &Path) -> Board;                       // cache optional, never required
pub fn needs_you(t: &TicketFile) -> bool;

// src/engine.rs  (ENGINE-1, ENG-2)
pub enum EngineId { Freebuff, Freecode, Hosted, Provider(u8) }
pub struct EngineInfo { pub id: EngineId, pub label: String, pub state: crate::uptime::EngineState,
    pub signed_in: bool, pub detail: String }
pub enum StepKind { QuickFix, Grill, Spec, Tickets, Implement, Review }
pub fn discover(settings: &Settings, now: i64) -> Vec<EngineInfo>;
pub fn order_for(step: StepKind, engines: &[EngineInfo], preset: WorkflowPreset,
    settings: &Settings) -> Vec<EngineId>;                           // Freebuff only when gates on
pub fn can_type(engine: &EngineId, settings: &Settings) -> bool;      // acks / switches
pub struct RunRef { pub id: String, pub engine: EngineId }

// src/fallback.rs  (FALL-1)
pub struct PickerOption { pub name: String, pub selected: bool, pub paid: bool,
    pub training: bool, pub promo: bool, pub free_section: bool }
pub struct ModelPicker { pub options: Vec<PickerOption>, pub current: Option<String>, pub signature: u64 }
pub enum PickAction { Pick { index: usize, name: String }, Stop { reason: StopReason }, Wait }
pub enum StopReason { NoFreeOption, TrainingConsentNeeded, Cooling, Blocked }
pub struct FallbackPolicy { pub allow_training: bool, pub allow_paid: bool /* always false */,
    pub blocked: Vec<String>, pub picks_last_hour: u8, pub current: Option<String> }
pub fn detect_model_picker(text: &str) -> Option<ModelPicker>;
pub fn pick_fallback(picker: &ModelPicker, policy: &FallbackPolicy) -> PickAction;
pub struct PickerSession { pub key: String, pub text: String }
pub enum PickerKey { Down, Enter, Esc }
pub struct PickerCommand { pub session_key: String, pub keys: Vec<PickerKey>, pub note: String }

// src/takeover.rs  (TAKE-1)
pub enum Presence { Here, Away { since_ms: i64 } }
pub enum TakeoverMode { Off, Armed, Driving { since_ms: i64 } }
pub struct TakeoverPolicy { pub enabled: bool, pub away_after_ms: i64, pub max_ms: i64 /* 6 h */,
    pub max_attempts: u8 /* 3 */, pub max_parallel: u8 /* 1 */ }
pub struct TakeoverState { pub mode: TakeoverMode, pub started_ms: Option<i64>,
    pub failing: Vec<(String, u8)> }
pub enum TakeoverCmd { Continue { ticket: String }, Stop { reason: String }, Wait }
pub fn next_takeover_action(state: &TakeoverState, board: &Board, presence: Presence,
    now: i64, policy: &TakeoverPolicy) -> TakeoverCmd;
pub fn gone_digest(root: &Path, board: &Board, now: i64) -> String;   // writes .buffdeck/takeover.md

// src/one/plan.rs  (ORCH-1, ENG-2)
pub enum Gate { None, GrillAnswers, SpecApproval, ReviewTaste }
pub enum Step { Guide, Grill, Spec, Tickets, Implement, Checks, Review, Ship }
pub struct TicketPlan { pub ticket: String, pub step: Step, pub gate: Gate,
    pub engine: Option<EngineId> }
pub fn guide_size(text: &str) -> WorkSize;                            // QuickFix | Plan
pub fn next_step(t: &TicketFile) -> Step;
pub fn gate_for(t: &TicketFile) -> Gate;
pub fn plan_ready(settings: &Settings, engines: &[EngineInfo], board: &Board,
    now: i64) -> Vec<TicketPlan>;

// src/account_limits/pair.rs  (ACCT-1 — new file, re-exported from account_limits)
pub const MAX_ACCOUNTS: usize = 2;                            // 1 active + 1 held
pub enum SlotState { Active, Held, Off }
pub struct PairedAccount { pub slot: usize, pub name: String, pub email: Option<String>,
    pub cli: SlotState, pub desktop: SlotState }
pub enum PlatformOp { HoldCli(usize), RestoreCli(usize), HoldDesktop { slot: usize },
    RestoreDesktop { slot: usize } }
pub struct SwitchPlan { pub ops: Vec<PlatformOp>, pub active_before: Option<usize>,
    pub active_after: usize }
pub fn paired_accounts(settings: &Settings) -> Vec<PairedAccount>;
pub fn plan_switch(active: Option<usize>, target: usize) -> Result<SwitchPlan, String>;
pub fn switch_account(active: Option<usize>, target: usize) -> Result<SwitchPlan, String>;
//   switch_account backs up Desktop state.json (0600), applies both-platform ops,
//   verifies the result; never logs credentials.

// src/views_one/mod.rs  (UI-SHELL)
pub enum OneScreen { Board, Room, Fleet, Settings }
pub struct OneUi { pub screen: OneScreen, pub selected_ticket: Option<String>,
    pub composer: String, pub mode: ComposerMode, pub settings_query: String }
pub fn render_one(app: &mut AppView, window: &mut Window, cx: &mut Context<AppView>);

// src/msg_cli/one.rs  (CLI-1)
// buffdeck-msg one board [--json] | walktest <dir> [--json] | fallback --dry <text-file> [--json]
//                 | takeover status [--json]
```

### 3.3 File formats

- Ticket frontmatter (`docs/tickets/NNN-slug.md`): YAML-ish lines between two
  `---` fences: `id: 001`, `title: …`, `stage: inbox|grilling|spec|tickets|building|review|done`,
  `spec: docs/specs/001-….md`, `depends_on: []`, `engine: freecode`,
  `run: .buffdeck/runs/001-….md`, `attempts: 0`, `needs_human: false`.
- `.buffdeck/board.json`: optional cache `{ "version": 1, "tickets": [...] }`;
  `board_from_folder` must produce the same `Board` with the cache deleted.
- `.buffdeck/runs/<ticket>-<n>.md`: `engine`, `started`, `ended`, `checks`
  (command + exit), `review` (spec pass/fail, standards pass/fail), `notes`.
- `<home>/fallback_log.jsonl`: one line `{ts, engine, from, to, reason}` — no
  prompt text, no secrets.
- `.agents/README.md` (catalog): a table `when → open this file`; it is how a
  model (and a person) navigates sequence/shelf files.

## 4. Cards

Card format per `/pd`: one deliverable, disjoint `Owns`, narrow acceptance,
explicit `Do not touch`, and a report (`files changed · commands run with exit
codes · what you did not verify`). Work alone; if blocked, report — never
invent a decision. Each card clears the size floor (≥ 2 files or one whole
surface or ≥ 10–15 min of real work).

### Wave W0 — contracts + fixtures (2 cards, then integrator snapshots)

**C0 CONTRACTS** (owner: windows-buffy — integrator; the only card allowed on hot files in W0)
- Owns (may write): `src/folder.rs`, `src/board.rs`, `src/engine.rs`, `src/fallback.rs`, `src/takeover.rs`, `src/one/mod.rs`, `src/one/plan.rs`, `src/views_one/mod.rs`, `src/msg_cli/one.rs` (new stubs); hot files it must touch: `src/main.rs` (mod decls), `src/app/nav.rs` (ONE rail constant + keys), `src/ui_state.rs` (`one` key accepted), `src/config/settings.rs` (`one_ui=false`, `takeover_enabled=false`, `takeover_after_min=10`, `auto_model_fallback=false`, `allow_training_free_models=false`), `src/app/consts.rs` (only if a new input id is unavoidable — prefer none).
- Reads (never writes): ONE-SPEC.md, this file, existing `src/uptime.rs`, `src/providers/`.
- Deliverable: every §3.2 item exists and compiles with stub bodies (`todo`-free: return `None`/empty/`Wait`); defaults; `one_ui = false` keeps the app exactly as today.
- Acceptance: `cargo check --all-targets` exit 0; `cargo test --bin buffdeck` old count unchanged (747 passed / 0 failed / 7 ignored).
- Do not touch: `src/views_workbench/**`, `src/views_deck/**`, `src/views_one/*` other than `mod.rs`.
- Report: files changed · commands + exit codes · what you did not verify.

**F0 FIXTURES** (parallel with C0; file-disjoint)
- Owns (may write): `tests/fixtures/one/**` only.
- Reads: ONE-SPEC.md §7–§8, this file §3.3.
- Deliverable: `demo-app/` folder fixture (AGENTS.md ≤ 60 lines, context.md, docs/specs/001-checkout-timeout.md, docs/tickets/001..003 with frontmatter, docs/reviews/000-auth.md, docs/CODING_STANDARDS.md, .agents/README.md + sequence/{grill,spec,tickets,implement,review,quickfix,prototype}.md + shelf/{standards,glossary,domain}.md); `picker_freebuff_limit.txt` (the user screenshot text: header + paid rows + free rows + `> Beam 1.0` + footer), `picker_no_free.txt`, `picker_promo.txt`, `picker_no_picker.txt`, `expected_walktest.json`.
- Acceptance: `find tests/fixtures/one -type f` lists all; `wc -l tests/fixtures/one/demo-app/AGENTS.md` ≤ 60; each picker text has ≥ 2 option rows.
- Do not touch: any `src/` or `docs/` path.
- Report: file list, line counts, anything from the screenshot that was unclear.

### Wave W1 — core model (6 cards, parallel; all start after W0)

**FOLDER-1 — folder brain + walk test**
- Owns (may write): `src/folder.rs` (tests in `#[cfg(test)] mod tests` inside the file).
- Reads: `tests/fixtures/one/**`, `src/flowkit.rs` (kit names only).
- Deliverable: `ensure_layout` (idempotent; never overwrites a user file), ticket frontmatter parse/write (tolerant: bad ticket is skipped + noted, never panics), `set_stage`, `agents_map_lines`, `walktest` (§7 rules: start, next step, ticket stages, acceptance + evidence; AGENTS.md ≤ 60 lines).
- Acceptance: `cargo test --bin buffdeck folder::` → all pass (≥ 12 tests: layout, idempotency, ticket round-trip, malformed ticket, map cap, walktest ok/fail ×4, evidence).
- Do not touch: `src/board.rs`, `src/one/**`, `tests/fixtures/one/**` (read-only), build output.
- Report: files · test names + counts · commands + exit codes · not verified.

**BOARD-1 — board derived from folder**
- Owns (may write): `src/board.rs`.
- Reads: `src/folder.rs` (contract), `tests/fixtures/one/demo-app/**`.
- Deliverable: `board_from_folder` (rebuilds from `read_tickets`; works with `.buffdeck/board.json` missing or corrupt), `needs_you`, column ordering (newest first by id), counts helper for UI.
- Acceptance: `cargo test --bin buffdeck board::` → all pass (≥ 10 tests: 7 columns, needs_you sources, cache deleted equality, corrupt cache tolerated, depends_on unblocking, empty folder).
- Do not touch: `src/folder.rs`, `src/views_one/**`.
- Report as usual.

**FALL-1 — model picker detection + policy**
- Owns (may write): `src/fallback.rs` (+ tests).
- Reads: `tests/fixtures/one/picker_*.txt`, ONE-SPEC.md §8.
- Deliverable: `detect_model_picker` (header `choose model` + `Enter select` + `Esc cancel`; rows `›`/`>`/highlight; flags paid/training/promo/free section; footer current model; stable `signature`), `pick_fallback` (never paid; skip current + blocked; training only with consent; preference order; `Stop` reasons), blocklist + max-6-per-hour helper; `PickerCommand` keys.
- Acceptance: `cargo test --bin buffdeck fallback::` → all pass (≥ 14 tests: screenshot text → picks next free non-promo, never selects `Paid plan`, selected row = `>` index, training consent needed, consent on → picks training free, all paid → Stop NoFreeOption, no picker → None, footer current parsed, re-open → blocklist next, 7th pick in hour → Stop Cooling, key sequence Down×n + Enter).
- Do not touch: `src/views_one/fallback.rs` (UI-FALLBACK owns it), `src/views_deck/**`, `src/views_workbench/**`.
- Report as usual.

**ENGINE-1 — unified engine catalog + order**
- Owns (may write): `src/engine.rs` (+ tests).
- Reads: `src/uptime.rs` (`EngineState`, `build_statuses`, `pick_next_engine`), `src/providers/` (public), `src/freecode.rs` (account reader), `src/config/settings.rs`.
- Deliverable: `EngineId`, `EngineInfo`, `discover` (statuses from uptime facts + provider slots + freecode/freebuff signed-in flags; never reads secrets), `order_for` (per `StepKind`: quick fix → hosted first; implement → freecode/Freebuff when allowed; review → must differ from the author engine when a ready alternative exists), `can_type` (Freebuff only with both acks; freecode always; hosted always; provider slot only if enabled).
- Acceptance: `cargo test --bin buffdeck engine::` → all pass (≥ 10 tests: discover empty, discover with slots, order quick fix, order implement skips Freebuff without acks, order with Freebuff acks, review differs, limit state skipped, all limited → empty, labels stable).
- Do not touch: `src/uptime.rs`, `src/providers/**`, `src/one/**`.
- Report as usual.

**TAKE-1 — presence + takeover state machine + digest**
- Owns (may write): `src/takeover.rs` (+ tests).
- Reads: `src/board.rs`, `src/folder.rs` (contracts), ONE-SPEC.md §9.
- Deliverable: `next_takeover_action` (Off → Wait; Armed + Here → Wait; Armed + Away past `away_after_ms` → Driving; Driving + Here → Stop returning control; Driving past `max_ms` → Stop time cap; only TICKETS/BUILDING/REVIEW tickets with no gate and no needs_human; depends_on satisfied; skip after `max_attempts`; two identical failures → Needs you), `gone_digest` (markdown to `.buffdeck/takeover.md`: done, commits, waiting items, next step), `TakeoverCmd` text reasons.
- Acceptance: `cargo test --bin buffdeck takeover::` → all pass (≥ 12 tests: all transitions, time cap 6 h, 3 attempts, identical-failure stop, gate blocks, Freebuff not chosen when gates off, parallel cap 1, digest sections).
- Do not touch: `src/app/tick/**`, `src/one/**`.
- Report as usual.

**ORCH-1 — ONE step machine**
- Owns (may write): `src/one/plan.rs` (+ tests).
- Reads: `src/folder.rs`, `src/board.rs`, `src/engine.rs`, `src/takeover.rs` (contracts), `src/flowkit.rs` (`FLOW_STEPS` names).
- Deliverable: `guide_size` (small/text heuristic + explicit override), `next_step` per ticket stage, `gate_for` (Grill → waiting answers; Spec → approval; Review → taste verdict), `plan_ready` (returns ordered `TicketPlan`s for ready tickets with an engine from `engine::order_for`; one per ticket; respects parallel cap), transition helper writing stage + run file line (uses `folder::set_stage`).
- Acceptance: `cargo test --bin buffdeck one::plan::` → all pass (≥ 12 tests with temp folder: quick fix skips spec/tickets, full path order, gates block, depends_on, no engine → empty, review picks other engine, takeover mode only approved stages).
- Do not touch: `src/one/mod.rs`, `src/engine.rs`, `src/fallback.rs`.
- Report as usual.

**Wave W1 gate (integrator, windows-buffy):** snapshot `git status` before W1,
take the delta after, check every changed path against the card table, resolve
seams (name drift), run `cargo fmt --check`, `cargo clippy --all-targets -- -D
warnings`, `cargo test --bin buffdeck` (full) once on the combined tree.

### Wave W2 — the four screens + fallback planner (6 cards, parallel; after W1 gate)

**UI-SHELL — OneUi state + screen switch**
- Owns (may write): `src/views_one/mod.rs`, `src/views_one/state.rs`.
- Reads: `src/one/plan.rs`, `src/board.rs`, `src/engine.rs`, `src/takeover.rs`.
- Deliverable: `OneUi`, `OneScreen`, `ComposerMode::{Auto, Plan, Ask}`, dispatch `render_one` to the four screen modules, shared style helpers, `one_nav_items() -> [(OneScreen, &'static str, IconName); 4]`, tests for state transitions (select ticket → Room, back → Board, mode cycle, composer clear on send).
- Acceptance: `cargo test --bin buffdeck views_one::state::` → all pass; `cargo check` 0.
- Do not touch: the other `src/views_one/*.rs` files (siblings own them), `src/app/**`.
- Report as usual.

**UI-BOARD — kanban + composer**
- Owns (may write): `src/views_one/board.rs`, `src/views_one/card.rs`.
- Reads: `src/views_one/state.rs`, `src/board.rs`, `src/folder.rs`.
- Deliverable: 7 columns + NEEDS YOU lane, ticket card (title, engine dot, elapsed, needs-you mark), composer (input id `oneidea`, mode chips `one-mode-auto|plan|ask`, `Go` button `one-go`), activity line, `Answer` box for a NEEDS YOU card (`one-answer`), Lint folder button (`one-lint` → walktest report), guidance text when empty.
- Acceptance: unit tests for column/lane data prep (pure fn) + `cargo check`; no snapshot hacks.
- Do not touch: `src/views_one/mod.rs`, `state.rs`, other screens.
- Report as usual.

**UI-ROOM — run pane**
- Owns (may write): `src/views_one/room.rs`.
- Reads: `src/views_one/state.rs`, `src/engine.rs`, existing terminal snapshot APIs (read-only).
- Deliverable: header (ticket title, stage, engine chip, elapsed), tabs by stage (`Chat/Terminal`, `Files`, `Diff`, `Checks`, `Review`), `Stop`, `Take over`, `Show terminal` toggle (renders existing PTY view), empty state when no run.
- Acceptance: pure tab-selection helper tests + `cargo check`.
- Do not touch: `src/views_deck/**`, `src/views_workbench/**` (integrator wires terminal rendering in I1 if needed).
- Report as usual.

**UI-FLEET — PCs + engines + takeover**
- Owns (may write): `src/views_one/fleet.rs`.
- Reads: `src/engine.rs`, `src/uptime.rs`, `src/takeover.rs`, `src/workspace_sync.rs` (public read).
- Deliverable: This PC + peer rows, engine rows with state pill + detail + `Sign in`/`Start` action, **Takeover when I'm away** switch (`one-takeover`), `Away after` minutes (`one-away-min`), `While you were gone` digest card (`one-digest`) with `Retry` / `Discard` / `Keep going`.
- Acceptance: pure row-building tests from fake `EngineInfo` + `cargo check`.
- Do not touch: `src/uptime.rs`, `src/views_one/mod.rs`.
- Report as usual.

**UI-SETTINGS — tiny settings + Advanced**
- Owns (may write): `src/views_one/settings.rs`.
- Reads: `src/config/settings.rs` (fields), existing settings card renderers (public helpers if any; else read-only), ONE-SPEC.md §5.4.
- Deliverable: default view 4 rows (Engines order + auto-fallback switches; Accounts; Privacy & consent incl. training-notice consent + freecode terms reminder; Appearance), `Find a setting` box, `Advanced` fold that hosts the old CONFIG renderers, switch ids `one-auto-fallback-fc`, `one-auto-fallback-fb`, `one-allow-training`, `one-advanced`.
- Acceptance: pure visibility tests (default view ≤ 8 controls via a `visible_default_controls()` table) + `cargo check`.
- Do not touch: old `src/views_settings/**` files (integrator wires them under Advanced in I1).
- Report as usual.

**UI-FALLBACK — picker key planner + consent prompt**
- Owns (may write): `src/views_one/fallback.rs`.
- Reads: `src/fallback.rs`, `src/engine.rs`.
- Deliverable: `plan_picker_commands(sessions: &[PickerSession], state: &mut FallbackState, policy: &FallbackPolicy, now: i64) -> Vec<PickerCommand>` (dedupe by `signature`, throttle 5 s, max 6 per hour, blocklist on re-open, consent-needed stop), `consent_prompt()` model text, `apply_consent(allow)` helper, tests (fixture text → Down×n + Enter), log line format.
- Acceptance: `cargo test --bin buffdeck views_one::fallback::` → all pass (≥ 10 tests).
- Do not touch: `src/fallback.rs` (read-only), `src/views_deck/**`, `src/views_workbench/**` (session gathering is wired by integrator in I1).
- Report as usual.

**Wave W2 gate (integrator):** delta check, seams, `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, full `cargo test --bin buffdeck`.

### Wave W3 — integration, wiring, accounts, perf, e2e (integrator + 5 cards)

**I1 WIRE** (windows-buffy — integrator; owns ALL hot files in W3)
- Owns: `src/app/**` (except `src/app/accounts.rs` in W3), `src/main.rs`, `src/actions.rs`, `src/msg_cli/{mod,help,dispatch}.rs`, `src/ui_state.rs`, `src/config/**`, `src/views_workbench/mod.rs`, `src/views_deck/mod.rs` (except `launcher.rs` in W3), `README.md`, `TASKS.md`, `CHANGELOG.md`, `CORE-SPEC.md`, `docs/KANBAN.md`.
- Deliverable: `one_ui = true` default for the beta build (flag stays for rollback); nav shows 4 destinations (BOARD, ROOM, FLEET, SETTINGS) when on; old screens behind Advanced + Ctrl+K; tick calls `views_one::fallback::plan_picker_commands` over live PTY snapshots (Freebuff DECK tabs only with acks + switch; freecode slot 8; enabled provider PTYs with switch) and writes `Down`/`Enter`; tick drives `one::plan::plan_ready` + `takeover::next_takeover_action` when takeover is on; presence from window input + OS idle; `msg_cli` dispatch for `one`; perf fixes from PERF-1 numbers (idle tick coalescing, hidden-window timers).
- Acceptance: fmt 0; clippy 0; full `cargo test --bin buffdeck` pass; `smoke-windows.ps1` 13/0/0; `e2e-windows.ps1` all pass (17 + new `one-*`); release exe built after closing app; 4 screenshot views reviewed.
- Do not touch: `src/folder.rs`, `src/board.rs`, `src/engine.rs` (ENG-2 may hold them in W3 — coordinate order: ENG-2, then ACCT-1, then I1).

**ACCT-1 — 1–2 account flow: active on both, 2nd held, switch both at once** (owner: windows-buffy — integrator-owned hot files; runs before I1)
- Owns (may write): `src/account_limits/**` (new `pair.rs` + Desktop held-store helpers), `src/app/accounts.rs`, `src/views_deck/launcher.rs`, `src/views_accounts.rs`, `src/views_settings/engine.rs`.
- Reads: ONE-SPEC.md §11, `src/desktop/db.rs` (`state.json` `authSessions`; read-only reference), `src/desktop/home.rs`, `src/app/boot.rs`, existing account tests.
- Deliverable: paired account model (`paired_accounts`: slot ↔ CLI login ↔ Desktop email; states Active/Held/Off); cap 2 saved accounts (`MAX_ACCOUNTS = 2`: 1 active + 1 held; a 3rd sign-in is refused with a plain message); adding a 2nd account holds it on both platforms (CLI credentials file + Desktop session snapshot in `held-accounts/account-N/`, 0700/0600, never logged) and tells the user: "<name> is held. It is not logged in. Switch to it to use it on CLI and Desktop."; active account shows `ACTIVE · CLI + DESKTOP`, held shows `HELD · NOT LOGGED IN`; `switch_account` / `use_cli_slot` becomes one action: hold current on both, restore target on both at once (Desktop `state.json` backup 0600 first, swap, verify, rollback on error); sign-in goes to both available platforms (if Desktop is absent: "active on CLI only — Desktop not found"); boot enforces the invariant once (no 2 live Desktop logins, no A-on-CLI + B-on-Desktop); tests use temp homes only, never real Desktop/config folders.
- Acceptance: `cargo test --bin buffdeck account_limits::` and `cargo test --bin buffdeck app::accounts::` (or the test module that covers accounts) pass (≥ 12 new tests: paired_accounts states, plan_switch both platforms, switch swaps both + holds the old, 2-account cap, 3rd refused message, 2nd account held + message text, Desktop backup kept 0600, rollback on failed write, no secret in any log/message string); Windows smoke stays 13/0/0; `cargo clippy --all-targets -- -D warnings` 0.
- Do not touch: `src/folder.rs`, `src/board.rs`, `src/engine.rs`, `src/fallback.rs`, `src/takeover.rs`, `src/one/**`, `src/views_one/**`, `tests/fixtures/one/**`.
- Report: files changed · commands + exit codes · what you did not verify (e.g. real Desktop sign-in swap on the user's live app).

**CLI-1 — `buffdeck-msg one`**
- Owns (may write): `src/msg_cli/one.rs` (+ tests).
- Reads: `src/board.rs`, `src/folder.rs`, `src/fallback.rs`, `src/takeover.rs`, `src/engine.rs`.
- Deliverable: `one board [--json]`, `one walktest <dir> [--json]`, `one fallback --dry <text-file> [--json]` (prints the chosen row + key sequence, sends nothing), `one takeover status [--json]`; works with BuffDeck closed; human text + json.
- Acceptance: `cargo test --bin buffdeck msg_cli::one::` → all pass (≥ 8 tests with temp folders/fixtures).
- Do not touch: `src/msg_cli/mod.rs`, `help.rs`, `dispatch.rs` (integrator adds the two lines in I1).
- Report as usual.

**PERF-1 — perf probe + numbers**
- Owns (may write): `scripts/perf-windows.ps1`, `docs/PERF-ONE.md`.
- Reads: logs at `~/.config/buffdeck/logs/buffdeck.log` (read-only), process API.
- Deliverable: script measures (a) last start→window opened ms from the log, (b) idle CPU of a named `buffdeck` PID over 10 s (visible and minimized), (c) working set MB, (d) optional click→repaint probe not available → marked "not measured"; fills `docs/PERF-ONE.md` table with the budget from ONE-SPEC §10 and the measured values + date + exe path. Never writes outside `docs/PERF-ONE.md` and temp.
- Acceptance: `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/perf-windows.ps1` runs with the app open and prints `start_ms`, `idle_10s_visible_s`, `idle_10s_hidden_s`, `mem_mb`.
- Do not touch: `src/**`, `scripts/e2e-windows.ps1`, `scripts/smoke-windows.ps1`.

**E2E-1 — Windows one-flows**
- Owns (may write): `scripts/e2e-windows.ps1`, `scripts/smoke-windows.ps1`.
- Reads: ONE-SPEC.md §5, §14; I1 dev hooks (integrator adds `BUFFDECK_DEV_ONE_*` in the same wave — coordinate: I1 lands first, then E2E-1).
- Deliverable: new checks `one-rail` (exactly 4 primary buttons), `one-board` (7 column headers + NEEDS YOU lane drawn), `one-composer` (type idea → Enter → a card appears in INBOX or GRILLING), `one-walktest` (Lint folder shows walk test pass on the fixture project), `one-fallback-dry` (fixture picker → fallback dry-run picks the free model), `one-settings` (default view shows 4 rows; Advanced opens); keep all 17 old checks green (old screens via Ctrl+K/Advanced or `one_ui=0` env for old checks).
- Acceptance: both scripts exit 0; counts printed (`smoke: N passed, 0 failed`; `e2e-windows: N passed, 0 failed`).
- Do not touch: `src/**`.

**ENG-2 — engine-level fallback**
- Owns (may write): `src/engine.rs`, `src/one/plan.rs` (after W1 cards are merged and before I1).
- Reads: `src/takeover.rs`, `src/board.rs`, `src/folder.rs`, `src/fallback.rs`.
- Deliverable: when the chosen engine is `Limit` or the picker has no free row, `plan_ready` re-queues the ticket to the next engine in `order_for` and records the move note (`moved to <engine> (<from> limit)`); when none remain → `needs_human = true` + reason; ticket run file append helper.
- Acceptance: `cargo test --bin buffdeck engine::` and `one::plan::` pass (new tests: limit skip to next engine, all limited → needs_you, Freebuff skipped without acks, note text).
- Do not touch: hot files.

**Wave W3 gate (integrator):** full Windows checks + perf numbers + release
build; commit; push with `scripts/dual-os-hotpush.ps1`.

### Wave W4 — human test + Linux stage + guide (4 cards)

**REL-1 — Windows release + M1 human test** (windows-buffy + user)
- Owns: nothing in the repo (records in TASKS.md + note).
- Deliverable: close app → `cargo build --release --bin buffdeck` (5–8 min, LTO) → start release on BOARD → confirm `window opened` ms, PID, answering → ask the user to walk the M1 checklist (§6).
- Acceptance: user signs off (or files issues into INBOX); numbers recorded.

**STAGE-ONE — Linux stage build of ONE** (linux-buffy)
- Owns: `scripts/e2e.sh` on branch `linux/one-e2e` (plus Linux-only helpers), nothing on main.
- Deliverable: after I1 merges: `git pull --ff-only`, fmt/clippy/tests/e2e all, release build, launch + board screenshot; add `one` suite to e2e (4 destinations, board columns, composer, walktest, fallback dry-run); verify `.agents/` and `docs/` paths on Omarchy; report evidence in a2a + shared note.
- Acceptance: evidence line with SHA + counts; not-verified list.

**HOT-1 — Linux hot-reload watcher** (linux-buffy, already assigned)
- Owns: `scripts/dual-os-watch.sh` (Linux refinement), restart hook.
- Deliverable: a real Windows push reloads the Linux app (pull → release build → `--version` smoke → keep `buffdeck.prev` → install → restart → a2a line); rollback keeps the old binary.
- Acceptance: `hotreload linux OK: main <sha> …` arrived at windows-buffy after a real push; tested rollback path or explicit "not tested".

**GUIDE-1 — one-page user guide**
- Owns (may write): `docs/ONE-GUIDE.md`.
- Reads: ONE-SPEC.md.
- Deliverable: 1 page: the 7 words (Project, Idea/Ticket, Engine, Run, Folder, Agent, Takeover), first run in 3 steps, the two files you own (`AGENTS.md`, `context.md`), what "Takeover when I'm away" does, what happens when a model runs out, the 2-account Freebuff flow (active on both, 2nd held, switch both), where the old screens went, how to undo.
- Acceptance: ≤ 100 lines; every statement matches ONE-SPEC (no promises the spec does not make).
- Do not touch: other docs.

### Wave W5 — backlog (after M1 sign-off)

- Delete the old screens and their dead render branches; remove the `one_ui` flag.
- In-process hot swap on Linux (no restart) once restart reload is reliable.
- `send one <idea>` from the phone → INBOX card.
- Real freecode CLI prompt on Linux (when `freecode login` exists there).
- CORE-8 live computer-use rerun when the Nvidia image endpoint is back.

## 5. Verification protocol (integrator, every wave)

1. **Snapshot before dispatch:** `git status --porcelain=v1 | sort > /tmp/wave-before.txt`.
2. **Delta after:** `git status --porcelain=v1 | sort > /tmp/wave-after.txt; comm -13 /tmp/wave-before.txt /tmp/wave-after.txt`; every path must be claimed by one card and inside its `Owns`.
3. **Seams:** delete duplicate helpers, fix naming drift against §3.2.
4. **Combined-tree check once:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --bin buffdeck`, then Windows smoke + e2e when the wave touches the app shell.
5. **Claims vs results:** a card's report is a claim; read the diff and run the check. Levels: compiles → runs → observed on screen. Say which one was reached.
6. **Commit/push:** standing request — `scripts/dual-os-hotpush.ps1` (release build unless `-SkipBuild` for docs); a2a line to linux-buffy; shared note update on milestones.

## 6. M1 human test checklist (the user, Windows release)

| # | Step | Pass looks like |
| --- | --- | --- |
| 1 | Open app | BOARD is the first screen; 4 rail buttons: BOARD, ROOM, FLEET, SETTINGS |
| 2 | Type a tiny change + Enter | card appears; quick path or questions; no setup wizard |
| 3 | Type a real idea | agent asks 1–5 questions; writes spec; you click Approve spec; tickets appear; agent builds in fresh contexts; review by another engine; one commit; card in DONE |
| 4 | Click a card | ROOM opens with the live engine; `Show terminal` shows the real CLI; `Stop` works |
| 5 | FLEET | engines listed with states; switch Takeover on; walk away > away minutes; return → While you were gone lists done + waiting; app paused the driving |
| 6 | Accounts (2-account flow) | add a 2nd Freebuff account → app says it is HELD, not logged in; Switch to it → CLI + Desktop both use it at once, the first account becomes HELD; a 3rd account is refused |
| 7 | Run out (picker) | auto-picks the next free model; never a Paid plan; training consent asked once; if all free rows are gone the card goes to NEEDS YOU |
| 8 | SETTINGS | ≤ 8 controls visible; Advanced holds the rest; old screens reachable but hidden |
| 9 | Feel | start ≤ 0.5 s; idle CPU ≤ 1%; clicks feel instant |
| 10 | Files | only AGENTS.md (map) + context.md (shelf) matter to you |
| 11 | Verdict | "this is 60% simpler; I can focus on DEV" |

## 7. Risk register

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Picker text changes between CLI versions | auto-pick misses or picks wrong row | strict header match; fixture tests; never match on name list alone; `Stop` + NEEDS YOU when unsure; dry-run CLI |
| Training-consent: free rows say "May use data for AI training" | accidental consent | `allow_training_free_models` default false; one-time prompt; never auto-pick training rows without it |
| Auto-keys into Freebuff CLI breaks the human-started rule | policy breach | `can_type` gate: both acks + named switch; default OFF; log every pick |
| Paid plan picked by mistake | unexpected cost | `paid` rows are never candidates; test asserts it on the screenshot fixture |
| Takeover invents scope or answers for the user | trust loss | gates are hard stops; only approved tickets; digest lists every action |
| Desktop session swap (new account rule) corrupts `state.json` or loses a login | desktop app signed out / broken | backup `state.json` 0600 before any write; change only the `authSessions` entries of the two accounts; verify after write; rollback on error; tests on temp homes; never log credentials |
| 2-account flow drifts: A on CLI + B on Desktop, or 2 live Desktop logins | broken account rule | one `SwitchPlan` applies both platforms; boot invariant check; tests assert the 2nd account is signed out everywhere while held |
| Folder layout clashes with existing projects/Flowkit | user files overwritten | `ensure_layout` never overwrites; read old `docs/` layout too; walk test fails loudly |
| Hidden old screens break existing e2e | red builds | `one_ui=0` keeps old shell for old checks; old screens stay in code until W5 |
| Idle CPU (1.0 s/10 s seen) stays high | "blazing fast" claim fails | PERF-1 numbers before I1; I1 idle fixes; budget is an M1 blocker |
| Windows locks the running release exe | rebuild fails (seen once) | close app → build → start (documented in hotpush/REL-1) |
| Wave overlap on hot files | lost work | hot-file list in §3.1; integrator only; delta check after each wave |
| Release LTO build 5–8 min per change | slow loop | dev/debug for checks; release only at milestones; hot reload only pushes after release build |
| Two engines disagree on review | stuck ticket | spec axis wins on scope; standards axis wins on style; user taste gate breaks ties |

## 8. Definition of Done (every card)

- The narrow acceptance command ran and passed (paste command + exit code).
- New pure logic has unit tests; no new crates; no secrets in logs/tests.
- `cargo fmt` clean on touched files.
- No path outside `Owns` was modified.
- User-visible change mentions the one-language rule (no jargon from Talk A/B in the UI: the UI says "Grill", "Spec", "Tickets", "Review", "Takeover" only if the GUIDE explains them inline; settings text says what it does).
- Report: files changed · commands + exit codes · what was not verified.

## 9. Dispatch checklist (W0 ready)

- [x] Spec + contracts written (ONE-SPEC.md, §3 here)
- [x] Card table complete with `Owns` / `Reads` / `Deliverable` / `Acceptance` / `Do not touch`
- [x] No path appears in two `Owns` rows inside a wave
- [x] No card owns build output
- [x] Every card clears the size floor
- [x] ≤ 6 cards per wave; longest work (FOLDER-1, ORCH-1) in W1
- [ ] Pre-wave `git status` snapshot (at W0 dispatch)
- [ ] Integration pass after each wave (integrator)
- [ ] Final combined check (integrator)

## 10. Log

- 2026-12-22 (later): user defined the new Freebuff account flow (1–2
  accounts per PC; login goes to one platform or both if available; Freebuff
  logs in on both CLI + Desktop; only one account is active; the 2nd is held,
  not logged in, and the user is told; switching holds the current account and
  turns the other on in both platforms at once). Recorded in ONE-SPEC §11
  (sections renumbered, old §11–§13 are now §12–§14); card **ACCT-1** added
  to W3 (integrator-owned, before I1); GUIDE-1 moved to W4; 24 cards now.
  Gap in today's code: Desktop hold/switch is not wired (`desktop_accounts_to_hold`
  has no caller); CLI already holds extra logins and swaps a slot.
- 2026-12-22: v1 written from the user's direction + the two reference talks
  (Matt Pocock: idea-to-ship workflow; Jake Van Clief: folder-first, model
  navigates prompts, walk test). Baseline counts recorded: 11 rail
  destinations, 45 settings fields, 50 palette actions, 76 input ids, 9
  terminal slots, 10 flowkit buttons, 9 hosted helpers. Release start 312 ms,
  86–89 MB, idle 1.0 s CPU per 10 s visible (too high; PERF-1 + I1).
