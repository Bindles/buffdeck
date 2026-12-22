# BuffDeck ONE — kanban, roadmap and tasklist

Status: **v3 (2026-12-22, third pass)** — `/pd` plan (parallel delivery:
contracts first, file-disjoint cards, one integrator, verify don't relay).
v3 answers the user's follow-up: a hot list from recent token use, up to 4
pinned factories that always stay in development, one home PC per project,
and less UI (≤ 3 blocks per screen).
Spec: [ONE-SPEC.md](ONE-SPEC.md). Core direction: [CORE-SPEC.md](../CORE-SPEC.md).
Dual-OS stages: [DUAL-OS-ROADMAP.md](DUAL-OS-ROADMAP.md).
Companion board (history): [KANBAN.md](KANBAN.md). Evidence: [TASKS.md](../TASKS.md).

## 1. Kanban board (now)

### NEEDS YOU (user decision — one line each, defaults apply if you say "go")

| # | Decision | Default |
| --- | --- | --- |
| N1 | Confirm defaults D1–D14 in [ONE-SPEC.md](ONE-SPEC.md) §13 | Takeover OFF until switched on (TEAM); Freebuff auto-fallback OFF until both acks + switch; training-notice models OFF until consent; old screens behind Advanced then deleted; 7 columns + NEEDS YOU; reviewer on another crew member; HOME/PROJECT/TEAM/SETTINGS; Buffy = `Auto — free first` (or built-in rules); Assistant = `Auto — free first` (other model when ready); factories in motion ON while present (4 slots, one run each), hot = > 50,000 estimated prompt tokens in 72 h, pin up to 4, rest Next up; home PC = PC with the most recent token use |

### IN PROGRESS

Nothing yet. W0 starts when the user says "go" (or approves N1).

### READY (scheduled cards, waves W0–W4 below)

| Wave | Cards | Count | Gate to next wave |
| --- | --- | --- | --- |
| W0 | C0 contracts (integrator) · F0 fixtures | 2 | contract stubs compile; flag off = no behavior change |
| W1 | BRAIN-1 · FALL-1 · ENGINE-1 · TAKE-1 · ORCH-1 · TEAM-1 | 6 | integrator: fmt, clippy, full `cargo test --bin buffdeck` |
| W1b | FACT-1 | 1 | integrator: fmt, clippy, full `cargo test --bin buffdeck` |
| W2 | UI-SHELL · UI-HOME · UI-PROJECT · UI-TEAM · UI-SETTINGS · UI-FALLBACK | 6 | integrator: build + unit tests + screen review |
| W3 | I1 wire (integrator) · ACCT-1 (integrator) · CLI-1 · PERF-1 · E2E-1 · ENG-2 | 6 | Windows smoke + e2e + perf budgets + release build |
| W4 | REL-1 (user test) · STAGE-ONE (linux-buffy) · HOT-1 (linux-buffy) · GUIDE-1 | 4 | user signs off M1; Linux stage evidence |
| W5 | backlog (deletions, hot swap, reruns) | — | after M1 sign-off |

Total: **25 cards**. Every card has a disjoint `Owns` inside its wave.

### BLOCKED

None. CORE-8 rerun (Nvidia image screening 503) and real freecode prompt on
Linux (needs CLI install + `freecode login`) stay blocked on outside factors;
neither blocks ONE.

### DONE this wave (docs, 2026-12-22)

| Card | What | Commit |
| --- | --- | --- |
| DOC-ONE | `docs/ONE-SPEC.md` v1, `docs/ONE-KANBAN.md` v1, board/docs pointers | `4c4affd` |
| DOC-ACC | Freebuff account flow (1–2 accounts, active on both, 2nd held, switch both at once): ONE-SPEC §11, ACCT-1 card | `558e165` |
| DOC-ONE2 | v2: HOME/PROJECT/TEAM/SETTINGS, Buffy + Assistant, TEAM as the only model place, flow ribbon + one primary button per screen, start/continue in one click | `90691f3` |
| DOC-ONE3 | v3: factories in motion (hot list from recent token use, 4 slots, pin up to 4, Next up, home PC), less UI (≤ 3 blocks, collapsed panels), FACT-1 card | this push |

### INBOX (ideas not scheduled)

- In-process hot swap on Linux (no restart) after restart-based reload works.
- Delete old screens (W5, after 2 releases behind Advanced).
- Ask any model: bigger hosted roster on TEAM → Crew.
- Phone one-liner: `send one <idea>` queues an INBOX card.
- Assistant voice: optional spoken "While you were gone" summary.

## 2. Roadmap (milestones)

| Milestone | When | Exit (seen, not claimed) |
| --- | --- | --- |
| M0 Contracts frozen | end of W0 | stubs + fixtures on `main`; flag off; all old tests still green |
| M1 ONE beta: **human-tested by the user on Windows** | end of W3 + REL-1 | release exe opens on HOME; §14 acceptance list of ONE-SPEC walked by the user; 60% scorecard green; perf budgets in §10 hit; user says "simpler, and it feels like a team" |
| M1.5 Simplification locked | W5 | old screens deleted; only 4 destinations remain |
| M2 Linux stage build of ONE | W4 STAGE-ONE | linux-buffy: fmt/clippy/tests/e2e all on `main`, release launch + screenshot, walk test on Omarchy paths, same 1–2 account rule |
| M3 Dual-PC ONE | after M2 | the other PC's project/ticket visible; remote worker/takeover handoff; hot reload reloads ONE on Linux |

Relative size: W0 ~0.5 day · W1 ~2 days · W2 ~3 days · W3 ~1.5 days ·
W4 user test + Linux stage ~1 day. Total to M1 beta: about one working week
of agent time.

## 3. Contracts (written in W0 by C0 — every card compiles against these)

### 3.1 Module layout and ownership

| Path | Owner | Kind |
| --- | --- | --- |
| `src/folder.rs`, `src/board.rs` | BRAIN-1 (stubs C0) | folder brain, tickets, walk test; board derived from folder |
| `src/engine.rs` | ENGINE-1, then ENG-2 | unified crew catalog/order |
| `src/fallback.rs` | FALL-1 (stub C0) | model picker detect + policy |
| `src/takeover.rs` | TAKE-1 (stub C0) | presence + takeover machine + digest |
| `src/team.rs` | TEAM-1 (stub C0) | Buffy/Assistant roles, model picks, next action, recent projects |
| `src/factory.rs` | FACT-1 (stub C0) | hot list from recent token use, 4 factory slots, Next up, home PC |
| `src/one/mod.rs` | integrator C0/I1 | module decls + re-exports only |
| `src/one/plan.rs` | ORCH-1, then ENG-2 | step machine + gates + next command |
| `src/views_one/mod.rs`, `src/views_one/state.rs` | UI-SHELL (stub C0) | OneUi state + screen dispatch |
| `src/views_one/home.rs` | UI-HOME | HOME: Start / Open / Continue + Assistant panel |
| `src/views_one/project.rs`, `src/views_one/card.rs` | UI-PROJECT | PROJECT: ribbon + kanban + work pane |
| `src/views_one/team.rs` | UI-TEAM | TEAM: Buffy, Assistant, Crew, fallbacks, digest |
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
`CORE-SPEC.md`, `AGENTS.md`, `docs/KANBAN.md`, `docs/ONE-*.md`,
`docs/DUAL-OS-*.md`.
No card owns a hot file (ACCT-1 and I1 are both integrator-owned and run in
order: ENG-2, then ACCT-1, then I1). Build output (`target/`) is never owned.

### 3.2 Rust seams (W0 stubs; names are fixed)

```rust
// src/folder.rs  (BRAIN-1)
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

// src/board.rs  (BRAIN-1)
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

// src/team.rs  (TEAM-1)
pub enum Role { Manager, Assistant }                                  // Buffy = Manager
pub const MANAGER_NAME: &str = "Buffy";
pub enum ModelChoice { AutoFreeFirst, Pinned(String), BuiltinRules }  // BuiltinRules: manager only
pub struct RolePick { pub role: Role, pub model: ModelChoice, pub fallbacks: Vec<String> }
pub fn role_pick(settings: &Settings, role: Role) -> RolePick;        // ids only, never keys
pub fn set_role_pick(settings: &mut Settings, role: Role, pick: RolePick);
pub fn resolve_role(pick: &RolePick, crew: &[EngineInfo], now: i64) -> Option<EngineId>;
pub enum FlowStep { Idea, Plan, Build, Review, Done }
pub struct ProjectNext { pub step: FlowStep, pub label: String, pub hint: String,
    pub needs_user: bool, pub ticket: Option<String> }
pub fn project_next(root: &Path) -> ProjectNext;                      // the ONE primary button
pub struct RecentProject { pub root: PathBuf, pub name: String, pub status: String,
    pub last_used_ms: i64 }
pub fn recent_projects(home: &Path, settings: &Settings) -> Vec<RecentProject>;  // max 6
pub fn new_project(root: &Path, idea: &str, now: i64) -> Result<ProjectBrain, String>; // folder + brain + first card
pub fn open_project(root: &Path) -> Result<ProjectBrain, String>;     // adds missing brain files, never overwrites

// src/factory.rs  (FACT-1)
pub const FACTORY_SLOTS: usize = 4;
pub const HOT_WINDOW_HOURS: i64 = 72;
pub const LITE_TOKENS: u64 = 50_000;          // below this a project is cold unless pinned
pub struct ProjectUse { pub root: String, pub tokens: u64, pub last_used_ms: i64, pub pc: String }
pub struct HotProject { pub root: String, pub name: String, pub tokens: u64, pub last_used_ms: i64,
    pub home_pc: String, pub pinned: bool }
pub fn project_use_from_chats(chats: &[ChatSummary], now: i64, pc: &str) -> Vec<ProjectUse>;
//   sums prompt_tokens per project_root for chats updated in the last HOT_WINDOW_HOURS; skips desktop chats
pub fn hot_projects(uses: &[ProjectUse], pins: &[String], now: i64) -> Vec<HotProject>;
//   > LITE_TOKENS in the window, or pinned; hottest first (tokens, then last_used_ms)
pub fn toggle_pin(pins: &mut Vec<String>, root: &str) -> Result<bool, String>;   // max 4; plain message on 5th
pub enum FactoryState { Building, Queued, NeedsYou, Waiting, Empty }
pub struct FactorySlot { pub index: usize, pub project: Option<HotProject>, pub state: FactoryState,
    pub next: Option<ProjectNext> }
pub fn factory_slots(hot: &[HotProject], boards: &[(String, Board)], now: i64) -> Vec<FactorySlot>;
//   pinned first (pin order), then hottest; max FACTORY_SLOTS; rest = next_up
pub fn next_up(hot: &[HotProject], slots: &[FactorySlot]) -> Vec<HotProject>;
pub fn home_pc(root: &str, local_pc: &str, uses: &[ProjectUse], pins: &[String],
    override_pc: Option<&str>) -> String;
pub fn motion_order(slots: &[FactorySlot], cursor: usize) -> Vec<usize>;   // runnable slots, round-robin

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
pub enum OneScreen { Home, Project, Team, Settings }
pub struct OneUi { pub screen: OneScreen, pub selected_ticket: Option<String>,
    pub composer: String, pub mode: ComposerMode, pub settings_query: String,
    pub assistant_open: bool, pub assistant_input: String }
pub fn render_one(app: &mut AppView, window: &mut Window, cx: &mut Context<AppView>);

// src/msg_cli/one.rs  (CLI-1)
// buffdeck-msg one board [--json] | walktest <dir> [--json] | fallback --dry <text-file> [--json]
//                 | takeover status [--json] | home [--json] | team [--json]
//                 | factories [--json]
```

### 3.3 File formats and settings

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
- Team settings (per PC, in `Settings`, never in the project folder):
  `team_manager_model` (`auto` | `pinned:<id>` | `rules`), `team_manager_fallbacks: Vec<String>`,
  `team_assistant_model`, `team_assistant_fallbacks`, `takeover_enabled`,
  `takeover_after_min`, `auto_model_fallback_freebuff`, `allow_training_free_models`,
  `factories_in_motion` (default `true`), `factory_pins: Vec<String>` (roots, max 4),
  `factory_home_pc: Vec<(String, String)>` (root → PC override),
  `last_project: String` (also used by HOME Continue). Stored ids only.
- Factory rule constants (`src/factory.rs`): `FACTORY_SLOTS = 4`,
  `HOT_WINDOW_HOURS = 72`, `LITE_TOKENS = 50_000`. Token source: the existing
  estimate (`ChatSummary.prompt_tokens` + `updated_at`, per `project_root`);
  desktop chats have no local tokens; peer PCs contribute `ProjectUse` rows
  from the fleet snapshot (`account.today_tokens` + `project`,
  `desktop.active_project`).
- `tests/fixtures/one/usage_projects.json`: `ProjectUse` rows for 6 projects
  (4 above lite in the window, 1 below lite, 1 old outside the window) +
  `expected_factories.json` (slot order, next up, home PCs).

## 4. Cards

Card format per `/pd`: one deliverable, disjoint `Owns`, narrow acceptance,
explicit `Do not touch`, and a report (`files changed · commands run with exit
codes · what you did not verify`). Work alone; if blocked, report — never
invent a decision. Each card clears the size floor (≥ 2 files or one whole
surface or ≥ 10–15 min of real work).

### Wave W0 — contracts + fixtures (2 cards, then integrator snapshots)

**C0 CONTRACTS** (owner: windows-buffy — integrator; the only card allowed on hot files in W0)
- Owns (may write): `src/folder.rs`, `src/board.rs`, `src/engine.rs`, `src/fallback.rs`, `src/takeover.rs`, `src/team.rs`, `src/factory.rs`, `src/one/mod.rs`, `src/one/plan.rs`, `src/views_one/mod.rs`, `src/msg_cli/one.rs` (new stubs); hot files it must touch: `src/main.rs` (mod decls), `src/app/nav.rs` (ONE rail constant: HOME, PROJECT, TEAM, SETTINGS + keys), `src/ui_state.rs` (`one` key accepted), `src/config/settings.rs` (new fields: `one_ui=false`, `takeover_enabled=false`, `takeover_after_min=10`, `auto_model_fallback=false`, `allow_training_free_models=false`, `team_manager_model="auto"`, `team_manager_fallbacks=[]`, `team_assistant_model="auto"`, `team_assistant_fallbacks=[]`, `factories_in_motion=true`, `factory_pins=[]`, `factory_home_pc=[]`, `last_project=""`), `src/app/consts.rs` (only if a new input id is unavoidable — prefer none).
- Reads (never writes): ONE-SPEC.md (incl. §5.7), this file, existing `src/uptime.rs`, `src/providers/`, `src/fleet.rs` (`MachineSnapshot` fields only), `src/stats.rs` (`projects_rank`), `src/history/types.rs` (`ChatSummary` token fields).
- Deliverable: every §3.2 item exists and compiles with stub bodies (`todo`-free: return `None`/empty/`Wait`); defaults; `one_ui = false` keeps the app exactly as today.
- Acceptance: `cargo check --all-targets` exit 0; `cargo test --bin buffdeck` old count unchanged (747 passed / 0 failed / 7 ignored).
- Do not touch: `src/views_workbench/**`, `src/views_deck/**`, `src/views_one/*` other than `mod.rs`.
- Report: files changed · commands + exit codes · what you did not verify.

**F0 FIXTURES** (parallel with C0; file-disjoint)
- Owns (may write): `tests/fixtures/one/**` only.
- Reads: ONE-SPEC.md §5.7, §7–§8, this file §3.3.
- Deliverable: `demo-app/` folder fixture (AGENTS.md ≤ 60 lines, context.md, docs/specs/001-checkout-timeout.md, docs/tickets/001..003 with frontmatter, docs/reviews/000-auth.md, docs/CODING_STANDARDS.md, .agents/README.md + sequence/{grill,spec,tickets,implement,review,quickfix,prototype}.md + shelf/{standards,glossary,domain}.md); `picker_freebuff_limit.txt` (the user screenshot text: header + paid rows + free rows + `> Beam 1.0` + footer), `picker_no_free.txt`, `picker_promo.txt`, `picker_no_picker.txt`, `expected_walktest.json`; `usage_projects.json` (`ProjectUse` rows: 4 projects above 50,000 tokens inside 72 h, 1 below lite, 1 old outside the window; two PCs named) + `expected_factories.json` (slot order, next up, home PCs).
- Acceptance: `find tests/fixtures/one -type f` lists all; `wc -l tests/fixtures/one/demo-app/AGENTS.md` ≤ 60; each picker text has ≥ 2 option rows; `usage_projects.json` has 6 rows and 4 above `LITE_TOKENS`.
- Do not touch: any `src/` or `docs/` path.
- Report: file list, line counts, anything from the screenshot that was unclear.

### Wave W1 — core model (6 cards, parallel; all start after W0)

**BRAIN-1 — folder brain + walk test + board derived from it**
- Owns (may write): `src/folder.rs`, `src/board.rs` (tests inside each file).
- Reads: `tests/fixtures/one/**`, `src/flowkit.rs` (kit names only).
- Deliverable: `ensure_layout` (idempotent; never overwrites a user file; adds missing files to an old project), ticket frontmatter parse/write (tolerant: bad ticket skipped + noted, never panics), `set_stage`, `agents_map_lines`, `walktest` (§7 rules: start, next step, ticket stages, acceptance + evidence; AGENTS.md ≤ 60 lines); `board_from_folder` (rebuilds from `read_tickets`; works with `.buffdeck/board.json` missing or corrupt), `needs_you`, column ordering, counts helper.
- Acceptance: `cargo test --bin buffdeck folder::` and `cargo test --bin buffdeck board::` → all pass (≥ 22 tests: layout, idempotency, old-project open, ticket round-trip, malformed ticket, map cap, walktest ok/fail ×4, evidence; 7 columns, needs_you sources, cache deleted equality, corrupt cache tolerated, depends_on unblocking, empty folder).
- Do not touch: `src/one/**`, `src/team.rs`, `tests/fixtures/one/**` (read-only), build output.
- Report: files · test names + counts · commands + exit codes · not verified.

**FALL-1 — model picker detection + policy**
- Owns (may write): `src/fallback.rs` (+ tests).
- Reads: `tests/fixtures/one/picker_*.txt`, ONE-SPEC.md §8.
- Deliverable: `detect_model_picker` (header `choose model` + `Enter select` + `Esc cancel`; rows `›`/`>`/highlight; flags paid/training/promo/free section; footer current model; stable `signature`), `pick_fallback` (never paid; skip current + blocked; training only with consent; preference order; `Stop` reasons), blocklist + max-6-per-hour helper; `PickerCommand` keys.
- Acceptance: `cargo test --bin buffdeck fallback::` → all pass (≥ 14 tests: screenshot text → picks next free non-promo, never selects `Paid plan`, selected row = `>` index, training consent needed, consent on → picks training free, all paid → Stop NoFreeOption, no picker → None, footer current parsed, re-open → blocklist next, 7th pick in hour → Stop Cooling, key sequence Down×n + Enter).
- Do not touch: `src/views_one/fallback.rs` (UI-FALLBACK owns it), `src/views_deck/**`, `src/views_workbench/**`.
- Report as usual.

**ENGINE-1 — unified crew catalog + order**
- Owns (may write): `src/engine.rs` (+ tests).
- Reads: `src/uptime.rs` (`EngineState`, `build_statuses`, `pick_next_engine`), `src/providers/` (public), `src/freecode.rs` (account reader), `src/config/settings.rs`.
- Deliverable: `EngineId`, `EngineInfo`, `discover` (statuses from uptime facts + provider slots + freecode/freebuff signed-in flags; never reads secrets), `order_for` (per `StepKind`: quick fix → hosted first; implement → freecode/Freebuff when allowed; review → must differ from the author engine when a ready alternative exists), `can_type` (Freebuff only with both acks; freecode always; hosted always; provider slot only if enabled).
- Acceptance: `cargo test --bin buffdeck engine::` → all pass (≥ 10 tests: discover empty, discover with slots, order quick fix, order implement skips Freebuff without acks, order with Freebuff acks, review differs, limit state skipped, all limited → empty, labels stable).
- Do not touch: `src/uptime.rs`, `src/providers/**`, `src/team.rs`, `src/one/**`.
- Report as usual.

**TAKE-1 — presence + takeover state machine + digest**
- Owns (may write): `src/takeover.rs` (+ tests).
- Reads: `src/board.rs`, `src/folder.rs` (contracts), ONE-SPEC.md §9.
- Deliverable: `next_takeover_action` (Off → Wait; Armed + Here → Wait; Armed + Away past `away_after_ms` → Driving; Driving + Here → Stop returning control; Driving past `max_ms` → Stop time cap; only TICKETS/BUILDING/REVIEW tickets with no gate and no needs_human; depends_on satisfied; skip after `max_attempts`; two identical failures → Needs you), `gone_digest` (markdown to `.buffdeck/takeover.md`: done, commits, waiting items, next step), `TakeoverCmd` text reasons.
- Acceptance: `cargo test --bin buffdeck takeover::` → all pass (≥ 12 tests: all transitions, time cap 6 h, 3 attempts, identical-failure stop, gate blocks, Freebuff not chosen when gates off, parallel cap 1, digest sections).
- Do not touch: `src/app/tick/**`, `src/one/**`, `src/team.rs`.
- Report as usual.

**ORCH-1 — ONE step machine**
- Owns (may write): `src/one/plan.rs` (+ tests).
- Reads: `src/folder.rs`, `src/board.rs`, `src/engine.rs`, `src/takeover.rs` (contracts), `src/flowkit.rs` (`FLOW_STEPS` names).
- Deliverable: `guide_size` (small/text heuristic + explicit override), `next_step` per ticket stage, `gate_for` (Grill → waiting answers; Spec → approval; Review → taste verdict), `plan_ready` (returns ordered `TicketPlan`s for ready tickets with an engine from `engine::order_for`; one per ticket; respects parallel cap), transition helper writing stage + run file line (uses `folder::set_stage`).
- Acceptance: `cargo test --bin buffdeck one::plan::` → all pass (≥ 12 tests with temp folder: quick fix skips spec/tickets, full path order, gates block, depends_on, no engine → empty, review picks other engine, takeover mode only approved stages).
- Do not touch: `src/one/mod.rs`, `src/engine.rs`, `src/fallback.rs`, `src/team.rs`.
- Report as usual.

**TEAM-1 — Buffy and the Assistant: roles, model picks, next action, recent projects**
- Owns (may write): `src/team.rs` (+ tests).
- Reads: `src/engine.rs`, `src/folder.rs`, `src/board.rs` (contracts), `src/config/settings.rs`, ONE-SPEC.md §5.1, §5.3, §5.6.
- Deliverable: `Role`, `ModelChoice`, `RolePick`, `role_pick`/`set_role_pick` (ids only, sanitize bad values to AutoFreeFirst; `BuiltinRules` manager only), `resolve_role` (AutoFreeFirst → first ready free crew from `engine::order_for`; Pinned → that engine if ready; never returns a gated-off Freebuff), `project_next` (the ONE primary button + label + hint + step for a project from its board/folder: answer questions, approve spec, start building, watch, review, all done), `recent_projects` (max 6, newest first, status line), `new_project` (folder + `ensure_layout` + first ticket from the idea + `last_project` handled by caller), `open_project` (adds missing brain files, never overwrites).
- Acceptance: `cargo test --bin buffdeck team::` → all pass (≥ 14 tests: role defaults auto; pinned resolution; pinned unavailable → fallback list then auto; BuiltinRules never resolves an engine and only for Manager; assistant/training free rules; project_next for each of the 6 states; new_project creates folder + ticket 001; open_project keeps existing AGENTS.md; recent list ≤ 6 sorted; no secrets).
- Do not touch: `src/folder.rs`, `src/board.rs`, `src/engine.rs`, `src/one/**`, `src/views_one/**`.
- Report as usual.

**Wave W1 gate (integrator, windows-buffy):** snapshot `git status` before W1,
take the delta after, check every changed path against the card table, resolve
seams (name drift), run `cargo fmt --check`, `cargo clippy --all-targets -- -D
warnings`, `cargo test --bin buffdeck` (full) once on the combined tree.

### Wave W1b — factories (1 card, after W1 gate)

**FACT-1 — hot list (recent token use), 4 factory slots, Next up, home PC**
- Owns (may write): `src/factory.rs` (+ tests).
- Reads: `src/history/types.rs` (`ChatSummary.prompt_tokens`, `updated_at`, `project_root`), `src/stats.rs` (token estimate rules), `src/team.rs` (`project_next`), `src/board.rs`, `tests/fixtures/one/usage_projects.json`, ONE-SPEC.md §5.7.
- Deliverable: constants `FACTORY_SLOTS = 4`, `HOT_WINDOW_HOURS = 72`, `LITE_TOKENS = 50_000`; `project_use_from_chats` (sum `prompt_tokens` per `project_root` for chats updated inside the window; skip desktop chats; empty root falls back to `project`); `hot_projects` (> lite in window, or pinned; hottest first, tie last use); `toggle_pin` (max 4, plain message "4 factories max — unpin one first."); `factory_slots` (pinned first in pin order, then hottest; max 4; state `Building` if a ticket in BUILDING/REVIEW, `NeedsYou` if the board needs you and nothing is building, `Queued` if `project_next` needs no user, `Waiting` otherwise, `Empty`; `next` from `team::project_next`); `next_up`; `home_pc` (override → pinned default local → PC of the most recent `ProjectUse` for that root → local); `motion_order` (runnable slots only, round-robin from cursor).
- Acceptance: `cargo test --bin buffdeck factory::` → all pass (≥ 16 tests: fixture → 4 hot, 1 cold below lite, 1 old outside work ignored; pinned cold project enters; 5th pin refused with message; pinned order before hotter; 5 hot → top 4 slots + 1 Next up; slot states building/needs-you/queued/waiting/empty; home pc = most recent use PC; pinned-default local; override wins; same factory never in two slots; desktop chats skipped; tokens summed across chats; window boundary).
- Do not touch: `src/team.rs`, `src/board.rs`, `src/one/**`, `src/views_one/**`, hot files, build output.
- Report as usual.

**Wave W1b gate (integrator):** same as W1 (fmt, clippy, full tests); then W2.

### Wave W2 — the four screens + fallback planner (6 cards, parallel; after W1b gate)

**UI-SHELL — OneUi state + screen switch + the layout rules**
- Owns (may write): `src/views_one/mod.rs`, `src/views_one/state.rs`.
- Reads: `src/one/plan.rs`, `src/board.rs`, `src/engine.rs`, `src/team.rs`, `src/takeover.rs`.
- Deliverable: `OneUi`, `OneScreen::{Home, Project, Team, Settings}`, `ComposerMode::{Auto, Plan, Ask}`, dispatch `render_one` to the four screen modules, shared style helpers, `one_nav_items() -> [(OneScreen, &'static str, IconName); 4]`, a shared `primary_button(...)` helper (exactly one per screen), the "who is working" read-only chip helper (opens Team), layout budget helpers (`blocks()` / `visible_default_controls()` tables ≤ 3 blocks and ≤ 12 controls per screen) and a `shown_when_needed(needed: bool)` collapse helper, tests for state transitions (select ticket → Project, home → Project, mode cycle, composer clear on send, assistant toggle) and for the budgets.
- Acceptance: `cargo test --bin buffdeck views_one::state::` → all pass (incl. ≤ 3 blocks, ≤ 12 default controls for each of the 4 screens); `cargo check` 0.
- Do not touch: the other `src/views_one/*.rs` files (siblings own them), `src/app/**`.
- Report as usual.

**UI-HOME — Start / Open / Continue + Assistant panel**
- Owns (may write): `src/views_one/home.rs`.
- Reads: `src/views_one/state.rs`, `src/team.rs`, `src/folder.rs`, `src/takeover.rs`, `src/factory.rs`.
- Deliverable: 3 blocks + one collapsible Assistant side panel. Continue card (`one-continue`: project name + next-action label from `team::project_next` + one click → Project); Start/Open block (`one-new-name`, `one-new-idea`, `one-new-go` → `team::new_project`, `one-open-folder`); **Factories in motion** block: 4 rows `one-factory-<n>` (name, state from `factory::factory_slots`, `one-pin-<n>`, home PC chip `one-factory-pc-<n>`), `+N next up` toggle `one-next-up` (opens the rest from `factory::next_up`), empty slots show `Empty` with a quiet `Start a project` hint; Assistant panel (`one-assistant-input`, `one-assistant-send`, whitelist intents: start/open project, add idea card, explain, open screen, summarize digest — pure `assistant_intent(text)` helper returning a typed action, no free-form side effects); "While you were gone" banner (`one-gone-banner`) only when a digest exists; empty-state one-liner; `one-primary-button` = Continue (top factory that `Needs you`, else last project) when one exists, else Start Go (exactly one primary).
- Acceptance: pure tests for `assistant_intent` (≥ 8: start, open, add card, explain, digest, unknown → explain help), `factory_rows` (4 slots max, state labels, next-up count, 5th pin refused message) and `primary_action` choice (Continue vs Start) + `visible_default_controls() ≤ 12` + `cargo check`.
- Do not touch: `src/views_one/mod.rs`, `state.rs`, other screens, `src/team.rs`.
- Report as usual.

**UI-PROJECT — ribbon + kanban + work pane (one screen)**
- Owns (may write): `src/views_one/project.rs`, `src/views_one/card.rs`.
- Reads: `src/views_one/state.rs`, `src/board.rs`, `src/folder.rs`, `src/one/plan.rs`, `src/team.rs`.
- Deliverable: header (project name, flow ribbon `1 Idea → 2 Plan → 3 Build → 4 Review → Done` with current step lit — pure `ribbon_step(board)` helper, pin toggle `one-pin`, home PC chip `one-home-pc`), the ONE primary button (`one-next`: label from `team::project_next`), 7 columns + NEEDS YOU lane, ticket card (title, "who" chip read-only, elapsed, needs-you mark), composer (`oneidea`, `one-mode-auto|plan|ask`, `one-go`), work pane for the selected card (hidden until a card is picked; `one-stop`, `one-takeover-here`, `one-show-terminal`, tabs `Files | Diff | Checks | Review | Chat`), `one-answer` box for NEEDS YOU, `one-lint` (walktest report in plain words) and `Why?` (`one-why`) in one `…` menu.
- Acceptance: pure tests for `ribbon_step`, column/lane data prep, tab selection, work pane hidden with no selection, `visible_default_controls() ≤ 12` + `cargo check`.
- Do not touch: `src/views_one/mod.rs`, `state.rs`, other screens, `src/views_deck/**`, `src/views_workbench/**` (integrator wires PTY rendering in I1 if needed).
- Report as usual.

**UI-TEAM — Buffy, Assistant, Crew, fallbacks, digest (the only model place)**
- Owns (may write): `src/views_one/team.rs`.
- Reads: `src/team.rs`, `src/engine.rs`, `src/uptime.rs`, `src/fallback.rs`, `src/takeover.rs`, `src/account_limits/` (active account line only).
- Deliverable: 3 blocks (+ digest only when one exists). **Buffy · Manager** (`one-buffy-model` picker: Auto — free first / pinned models / Built-in rules; fallback list; status; **Takeover when I'm away** switch `one-takeover` + `Away after` minutes `one-away-min`); **Assistant · Your helper** (`one-assistant-model` picker: Auto — free first / pinned models; fallback list; status); **Crew & factories**: crew rows (`one-crew-<key>` on/off + state pill + active account line), each row expands to its fallback switches (`one-auto-fallback-fc`, `one-auto-fallback-fb`, `one-allow-training`, `one-allow-fb-keys`) and the consent prompt appears only when needed; bottom line **Keep 4 factories in motion** (`one-motion` switch, default ON) + rule line + home PC list; `While you were gone` digest card (`one-digest`) with `Retry` / `Discard` / `Keep going` only when a digest exists; top live line (`one-team-live`). No slot numbers, aliases or acks visible by default; one primary button = `one-takeover` (the primary control on this screen).
- Acceptance: pure row-building tests from fake `EngineInfo`/`RolePick`/`FactorySlot` + `visible_default_controls()` ≤ 12 + collapsed-by-default checks (fallback switches, digest) + `cargo check`.
- Do not touch: `src/engine.rs`, `src/team.rs`, `src/uptime.rs`, `src/views_one/mod.rs`, other screens.
- Report as usual.

**UI-SETTINGS — tiny settings + Advanced**
- Owns (may write): `src/views_one/settings.rs`.
- Reads: `src/config/settings.rs` (fields), existing settings card renderers (public helpers if any; else read-only), ONE-SPEC.md §5.4.
- Deliverable: default view 4 rows — **Accounts** (summary + link to existing accounts UI; the 1–2 account flow lands there from ACCT-1), **Privacy & consent** (summary; switches on TEAM; freecode terms reminder), **Appearance**, **Advanced** (fold hosting old CONFIG renderers); `Find a setting` box; one line "Models and agents live on TEAM" with a button that opens TEAM; switch ids `one-advanced`.
- Acceptance: pure visibility tests (default view ≤ 8 controls via a `visible_default_controls()` table; no model/provider controls in default or Advanced except a link) + `cargo check`.
- Do not touch: old `src/views_settings/**` files (integrator wires them under Advanced in I1), other screens.
- Report as usual.

**UI-FALLBACK — picker key planner + consent prompt**
- Owns (may write): `src/views_one/fallback.rs`.
- Reads: `src/fallback.rs`, `src/engine.rs`.
- Deliverable: `plan_picker_commands(sessions: &[PickerSession], state: &mut FallbackState, policy: &FallbackPolicy, now: i64) -> Vec<PickerCommand>` (dedupe by `signature`, throttle 5 s, max 6 per hour, blocklist on re-open, consent-needed stop), `consent_prompt()` text, `apply_consent(allow)` helper, tests (fixture text → Down×n + Enter), log line format.
- Acceptance: `cargo test --bin buffdeck views_one::fallback::` → all pass (≥ 10 tests).
- Do not touch: `src/fallback.rs` (read-only), `src/views_deck/**`, `src/views_workbench/**` (session gathering is wired by integrator in I1), other screens.
- Report as usual.

**Wave W2 gate (integrator):** delta check, seams, `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, full `cargo test --bin buffdeck`.

### Wave W3 — integration, wiring, accounts, perf, e2e (integrator + 5 cards)

**I1 WIRE** (windows-buffy — integrator; owns ALL hot files in W3; runs last)
- Owns: `src/app/**` (except `src/app/accounts.rs` in W3), `src/main.rs`, `src/actions.rs`, `src/msg_cli/{mod,help,dispatch}.rs`, `src/ui_state.rs`, `src/config/**`, `src/views_workbench/mod.rs`, `src/views_deck/mod.rs` (except `launcher.rs` in W3), `README.md`, `TASKS.md`, `CHANGELOG.md`, `CORE-SPEC.md`, `AGENTS.md`, `docs/KANBAN.md`.
- Deliverable: `one_ui = true` default for the beta build (flag stays for rollback); nav shows 4 destinations (HOME default, PROJECT, TEAM, SETTINGS) when on; old screens behind Advanced + Ctrl+K; HOME Continue/Start/Open wired to `team::new_project`/`open_project`/`recent_projects` + `last_project`; **factories wired**: tick builds `ProjectUse` rows from `factory::project_use_from_chats` plus peer rows from fleet snapshots (`accounts[].today_tokens` + `project`, `desktop.active_project`), calls `factory::factory_slots` + `next_up` + `home_pc`, and schedules `plan_ready` in `factory::motion_order` (up to 4 runs, one per factory, only on the factory's home PC, only while present or takeover ON; `factories_in_motion` OFF = no auto runs); a signed per-factory lease via fleet (`/task-assign` or existing claim) so two PCs never run one factory; pin toggles persist `factory_pins` (max 4) and the home PC override persists `factory_home_pc`; a peer PC's factory is read-only `Runs on <PC>`; HOME's old recent list is replaced by the 4 factory slots; Project PTY rendering from existing terminal sessions inside the work pane (no slot UI); tick calls `views_one::fallback::plan_picker_commands` over live PTY snapshots (Freebuff DECK tabs only with acks + TEAM switch; freecode slot 8; enabled provider PTYs with TEAM switch) and writes `Down`/`Enter`; tick drives `one::plan::plan_ready` + `takeover::next_takeover_action` when the TEAM switch is on; presence from window input + OS idle; `msg_cli` dispatch for `one`; perf fixes from PERF-1 numbers (idle tick coalescing, hidden-window timers); SETTINGS → Advanced embeds the old CONFIG renderers (provider/model rows are reachable there only; TEAM owns the default model controls).
- Acceptance: fmt 0; clippy 0; full `cargo test --bin buffdeck` pass; `smoke-windows.ps1` 13/0/0; `e2e-windows.ps1` all pass (17 + new `one-*`, incl. `one-factories` + `one-home-pc`); release exe built after closing app; 4 screenshot views reviewed.
- Do not touch: `src/folder.rs`, `src/board.rs`, `src/engine.rs` (ENG-2 holds them in W3 — coordinate order: ENG-2, then ACCT-1, then I1).

**ACCT-1 — 1–2 account flow: active on both, 2nd held, switch both at once** (owner: windows-buffy — integrator-owned hot files; runs before I1)
- Owns (may write): `src/account_limits/**` (new `pair.rs` + Desktop held-store helpers), `src/app/accounts.rs`, `src/views_deck/launcher.rs`, `src/views_accounts.rs`, `src/views_settings/engine.rs`.
- Reads: ONE-SPEC.md §11, `src/desktop/db.rs` (`state.json` `authSessions`; read-only reference), `src/desktop/home.rs`, `src/app/boot.rs`, existing account tests.
- Deliverable: paired account model (`paired_accounts`: slot ↔ CLI login ↔ Desktop email; states Active/Held/Off); cap 2 saved accounts (`MAX_ACCOUNTS = 2`: 1 active + 1 held; a 3rd sign-in is refused with a plain message); adding a 2nd account holds it on both platforms (CLI credentials file + Desktop session snapshot in `held-accounts/account-N/`, 0700/0600, never logged) and tells the user: "<name> is held. It is not logged in. Switch to it to use it on CLI and Desktop."; active account shows `ACTIVE · CLI + DESKTOP`, held shows `HELD · NOT LOGGED IN`; `switch_account` / `use_cli_slot` becomes one action: hold current on both, restore target on both at once (Desktop `state.json` backup 0600 first, swap, verify, rollback on error); sign-in goes to both available platforms (if Desktop is absent: "active on CLI only — Desktop not found"); boot enforces the invariant once (no 2 live Desktop logins, no A-on-CLI + B-on-Desktop); tests use temp homes only, never real Desktop/config folders.
- Acceptance: `cargo test --bin buffdeck account_limits::` and the accounts test module pass (≥ 12 new tests: paired_accounts states, plan_switch both platforms, switch swaps both + holds the old, 2-account cap, 3rd refused message, 2nd account held + message text, Desktop backup kept 0600, rollback on failed write, no secret in any log/message string); Windows smoke stays 13/0/0; `cargo clippy --all-targets -- -D warnings` 0.
- Do not touch: `src/folder.rs`, `src/board.rs`, `src/engine.rs`, `src/fallback.rs`, `src/takeover.rs`, `src/team.rs`, `src/factory.rs`, `src/one/**`, `src/views_one/**`, `tests/fixtures/one/**`.
- Report: files changed · commands + exit codes · what you did not verify (e.g. real Desktop sign-in swap on the user's live app).

**CLI-1 — `buffdeck-msg one`**
- Owns (may write): `src/msg_cli/one.rs` (+ tests).
- Reads: `src/board.rs`, `src/folder.rs`, `src/fallback.rs`, `src/takeover.rs`, `src/engine.rs`, `src/team.rs`, `src/factory.rs`.
- Deliverable: `one board [--json]`, `one walktest <dir> [--json]`, `one fallback --dry <text-file> [--json]` (prints the chosen row + key sequence, sends nothing), `one takeover status [--json]`, `one home [--json]` (4 factory slots + next up + next action), `one team [--json]` (Buffy/Assistant picks + crew states, ids only), `one factories [--json]` (hot list, slots, Next up, home PCs, read-only; never starts anything); works with BuffDeck closed; human text + json.
- Acceptance: `cargo test --bin buffdeck msg_cli::one::` → all pass (≥ 12 tests with temp folders/fixtures, incl. `one factories` with `usage_projects.json`).
- Do not touch: `src/msg_cli/mod.rs`, `help.rs`, `dispatch.rs` (integrator adds the lines in I1).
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
- Deliverable: new checks `one-rail` (exactly 4 primary buttons: HOME, PROJECT, TEAM, SETTINGS; HOME is first), `one-home` (Start, Open, Continue visible), `one-start` (type idea → Go → project folder + card exist), `one-project` (ribbon + 7 columns + NEEDS YOU lane + work pane), `one-factories` (fixture usage → 4 factory slots, pin, `+N next up`, slot state; 4 hot in motion), `one-home-pc` (home PC chip shown; a non-home PC marks the factory read-only `Runs on <PC>`), `one-team` (Buffy row, Assistant row, crew rows + motion switch, model pickers, takeover switch, fallbacks folded), `one-primary-button` (exactly one primary button per screen), `one-team-only` (no provider/model picker on HOME/PROJECT/SETTINGS default), `one-blocks` (≤ 3 blocks / ≤ 12 default controls per screen; work pane hidden until a card is selected), `one-walktest` (Lint folder shows walk test pass on the fixture project), `one-fallback-dry` (fixture picker → picks the free model), `one-settings` (≤ 8 controls; Advanced opens); keep all 17 old checks green (old screens via Ctrl+K/Advanced or `one_ui=0` env for old checks).
- Acceptance: both scripts exit 0; counts printed (`smoke: N passed, 0 failed`; `e2e-windows: N passed, 0 failed`).
- Do not touch: `src/**`.

**ENG-2 — engine-level fallback (Buffy moves the ticket)**
- Owns (may write): `src/engine.rs`, `src/one/plan.rs` (after W1 cards are merged and before ACCT-1/I1).
- Reads: `src/takeover.rs`, `src/board.rs`, `src/folder.rs`, `src/fallback.rs`, `src/team.rs`.
- Deliverable: when the chosen crew member is `Limit` or the picker has no free row, `plan_ready` re-queues the ticket to the next crew member in `order_for` and records the move note (`moved to <engine> (<from> limit)`); when none remain → `needs_human = true` + reason; ticket run file append helper.
- Acceptance: `cargo test --bin buffdeck engine::` and `one::plan::` pass (new tests: limit skip to next engine, all limited → needs_you, Freebuff skipped without acks, note text).
- Do not touch: hot files.

**Wave W3 gate (integrator):** full Windows checks + perf numbers + release
build; commit; push with `scripts/dual-os-hotpush.ps1`.

### Wave W4 — human test + Linux stage + guide (4 cards)

**REL-1 — Windows release + M1 human test** (windows-buffy + user)
- Owns: nothing in the repo (records in TASKS.md + note).
- Deliverable: close app → `cargo build --release --bin buffdeck` (5–8 min, LTO) → start release on HOME → confirm `window opened` ms, PID, answering → ask the user to walk the M1 checklist (§6).
- Acceptance: user signs off (or files issues into INBOX); numbers recorded.

**STAGE-ONE — Linux stage build of ONE** (linux-buffy)
- Owns: `scripts/e2e.sh` on branch `linux/one-e2e` (plus Linux-only helpers), nothing on main.
- Deliverable: after I1 merges: `git pull --ff-only`, fmt/clippy/tests/e2e all, release build, launch + HOME screenshot; add `one` suite to e2e (4 destinations, HOME start/continue, PROJECT ribbon, TEAM rows, walktest, fallback dry-run, `one factories` dry-run with 4 slots / next up / home PC = this Linux PC); verify `.agents/` and `docs/` paths on Omarchy; same 1–2 account rule; report evidence in a2a + shared note.
- Acceptance: evidence line with SHA + counts; not-verified list.

**HOT-1 — Linux hot-reload watcher** (linux-buffy, already assigned)
- Owns: `scripts/dual-os-watch.sh` (Linux refinement), restart hook.
- Deliverable: a real Windows push reloads the Linux app (pull → release build → `--version` smoke → keep `buffdeck.prev` → install → restart → a2a line); rollback keeps the old binary.
- Acceptance: `hotreload linux OK: main <sha> …` arrived at windows-buffy after a real push; tested rollback path or explicit "not tested".

**GUIDE-1 — one-page user guide**
- Owns (may write): `docs/ONE-GUIDE.md`.
- Reads: ONE-SPEC.md.
- Deliverable: 1 page: the 6 words (Project (Factory), Idea/Ticket, Buffy, Assistant, Team, Takeover), start / open / continue in 3 steps, the two files you own (`AGENTS.md`, `context.md`), how the flow ribbon works and where the primary button is, **the 4 factory slots** (hot = recent use above lite tokens, pin keeps a slot, Next up, one home PC per factory, motion switch), TEAM = the one place for models and fallbacks, what "Takeover when I'm away" does, what happens when a model runs out, the 2-account Freebuff flow, where the old screens went (STATS → hot list), how to undo.
- Acceptance: ≤ 100 lines; every statement matches ONE-SPEC (no promises the spec does not make).
- Do not touch: other docs.

**Wave W5 — backlog (after M1 sign-off)**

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
| 1 | Open app | HOME is the first screen; 4 rail buttons: HOME, PROJECT, TEAM, SETTINGS; Start / Open / Continue are obvious; no setup wizard, no provider question |
| 2 | Start | Start a new project → type one sentence → Go → folder + first card appear + first step starts |
| 3 | Open + Continue | Open a recent project or a folder → board appears; close and reopen the app → HOME Continue card shows the next action; 1 click lands in the right spot |
| 4 | Flow | PROJECT shows the ribbon `Idea → Plan → Build → Review → Done`, one primary button, and the work pane; at every moment you can say what the next step is |
| 5 | Factories in motion | HOME shows 4 factory slots (pinned, then hot from recent > lite tokens) with state, pin and home PC chip; with 5+ hot projects the hottest 4 have a ticket building or queued and the rest show `+N next up`; 4 in motion = all 4 in development |
| 6 | Pin + home PC | pin a cold project → it keeps a slot; 5th pin refused with a plain message; each factory shows one home PC; on a second paired PC it reads `Runs on <PC>` and cannot be started there |
| 7 | Team | Type a real idea → Buffy asks 1–5 questions (Assistant explains if asked) → Approve spec → crew builds tickets in fresh contexts → another crew member reviews → one commit; you click Review OK |
| 8 | One model place + less UI | TEAM is the only screen with model/factory controls: Buffy, Assistant, Crew & factories (fallbacks folded in a crew row, motion switch), digest only when one exists; every screen shows ≤ 3 blocks; HOME/PROJECT/SETTINGS show no provider picker, only a read-only "who" chip and the home PC chip |
| 9 | Fun + team feel | Buffy and Assistant feel like a manager + helper (short plain lines, win line on done, standup-style digest); no jargon, no slot numbers |
| 10 | Takeover | TEAM: Takeover on; walk away > away minutes; return → HOME banner "While you were gone" → digest on TEAM lists done + waiting; app paused |
| 11 | Run out (picker) | auto-picks the next free model; never a Paid plan; training consent asked once; if all free rows are gone, the ticket moves crew or goes to NEEDS YOU |
| 12 | Accounts (2-account flow) | add a 2nd Freebuff account → app says it is HELD, not logged in; Switch to it → CLI + Desktop both use it at once, the first account becomes HELD; a 3rd account is refused |
| 13 | SETTINGS | ≤ 8 controls visible (Accounts, Privacy, Appearance, Advanced); old screens reachable but hidden |
| 14 | Feel | start ≤ 0.5 s; idle CPU ≤ 1%; clicks feel instant |
| 15 | Verdict | "this is simpler; I can focus on DEV — it feels like a real team, and my 4 factories keep moving" |

## 7. Risk register

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Layout / flow still unclear (user said so three times) | core goal missed again | one job per screen; one primary button per screen; ≤ 3 blocks and ≤ 12 controls per screen; flow ribbon on PROJECT; Continue card on HOME; Assistant explains ("Why?"); M1 steps 1–4 + 5–8 test only this; user veto on screen names/flow before W2 |
| Hot list thrashes (token estimate noisy; slots flip every tick) | factories jump in and out; user loses trust | hysteresis: a hot project leaves only after 2 ticks below lite (or window expiry); pinned never drops; slot changes shown as one activity line |
| 4 parallel runs overload one PC or one account | slow UI, limits, rate caps | 1 run per factory, 4 max, round-robin; idle/perf budgets still gate M1; free-first; limit moves to next crew |
| Two PCs run the same factory | git conflicts, double spend, broken board | one home PC per factory + signed per-factory lease renewed each tick; other PC read-only `Runs on <PC>`; lease ends with the run |
| Motion ignores gates or spends money | trust loss, cost | same hard gates as takeover (spec approval, answers, review taste, push); paid never; Freebuff acks + switch; training consent; `one-*` tests |
| Token estimate misses desktop chats (0 local tokens) | a hot desktop project is not detected | desktop use is not counted as hot on its own; pin keeps it; fleet `active_project`/`today_threads` only a tie-breaker; label stays "estimate" |
| Buffy's model is not available / all free models out | board stalls, user confused | `Auto — free first` with fallbacks; `Built-in rules` keeps the flow working; NEEDS YOU card with reset time; TEAM shows the true state |
| Assistant does something unexpected | loss of trust | Assistant only calls a small whitelist (start/open project, add idea card, explain, open screen, digest); never edits code or specs; every action is shown as a card |
| Hidden model settings in Advanced confuse "one place" | user sees duplicate providers | TEAM owns all model controls; Advanced CONFIG rows are read-only links or removed from default; e2e `one-team-only` |
| Old project opened by HOME loses or overwrites files | data loss | `open_project`/`ensure_layout` create missing files only; walktest reports; tests with pre-existing fixtures |
| Picker text changes between CLI versions | auto-pick misses or picks wrong row | strict header match; fixture tests; never match on name list alone; `Stop` + NEEDS YOU when unsure; dry-run CLI |
| Training-consent: free rows say "May use data for AI training" | accidental consent | `allow_training_free_models` default false; one-time prompt on TEAM; never auto-pick training rows without it |
| Auto-keys into Freebuff CLI breaks the human-started rule | policy breach | `can_type` gate: both acks + TEAM switch; default OFF; log every pick |
| Paid plan picked by mistake | unexpected cost | `paid` rows are never candidates; test asserts it on the screenshot fixture |
| Takeover invents scope or answers for the user | trust loss | gates are hard stops; only approved tickets; digest lists every action |
| Folder layout clashes with existing projects/Flowkit | user files overwritten | `ensure_layout` never overwrites; read old `docs/` layout too; walk test fails loudly |
| Hidden old screens break existing e2e | red builds | `one_ui=0` keeps old shell for old checks; old screens stay in code until W5 |
| Idle CPU (1.0 s/10 s seen) stays high | "blazing fast" claim fails | PERF-1 numbers before I1; I1 idle fixes; budget is an M1 blocker |
| Windows locks the running release exe | rebuild fails (seen once) | close app → build → start (documented in hotpush/REL-1) |
| Wave overlap on hot files | lost work | hot-file list in §3.1; integrator only; delta check after each wave |
| Release LTO build 5–8 min per change | slow loop | dev/debug for checks; release only at milestones; hot reload only pushes after release build |
| Two crew members disagree on review | stuck ticket | spec axis wins on scope; standards axis wins on style; user taste gate breaks ties |
| Desktop session swap (new account rule) corrupts `state.json` or loses a login | desktop app signed out / broken | backup `state.json` 0600 before any write; change only the `authSessions` entries of the two accounts; verify after write; rollback on error; tests on temp homes; never log credentials |
| 2-account flow drifts: A on CLI + B on Desktop, or 2 live Desktop logins | broken account rule | one `SwitchPlan` applies both platforms; boot invariant check; tests assert the 2nd account is signed out everywhere while held |

## 8. Definition of Done (every card)

- The narrow acceptance command ran and passed (paste command + exit code).
- New pure logic has unit tests; no new crates; no secrets in logs/tests.
- `cargo fmt` clean on touched files.
- No path outside `Owns` was modified.
- Every screen touched has one job and one primary action; no model/provider
  words outside TEAM (except the read-only "who" chip).
- User-visible change follows the plain-language rule (no jargon from Talk
  A/B, no slot numbers or acks outside Advanced).
- Every default screen has ≤ 3 blocks and ≤ 12 controls; extra panels stay
  collapsed until needed (ONE-SPEC §5).
- Factory rules covered: hot > lite in the window, pin cap 4, 4 slots + Next
  up, one home PC, never two slots for one project.
- Report: files changed · commands + exit codes · what was not verified.

## 9. Dispatch checklist (W0 ready)

- [x] Spec + contracts written (ONE-SPEC.md v3, §3 here)
- [x] Card table complete with `Owns` / `Reads` / `Deliverable` / `Acceptance` / `Do not touch`
- [x] No path appears in two `Owns` rows inside a wave
- [x] No card owns build output
- [x] Every card clears the size floor
- [x] ≤ 6 cards per wave; longest work (BRAIN-1, TEAM-1) in W1
- [ ] Pre-wave `git status` snapshot (at W0 dispatch)
- [ ] Integration pass after each wave (integrator)
- [ ] Final combined check (integrator)

## 10. Log

- 2026-12-22 (third pass): user said: put projects that used more than lite
  tokens recently on a list to keep them worked on constantly; pin up to 4
  factories; UI is too complex — abstract more away; use the token estimate
  screen to know that projects with recent tokens stay in motion; if 4
  projects are in motion, those 4 are always in development; heavy tool usage
  should tell us to keep certain projects on certain PCs. **v3** adds §5.7
  factories in motion: hot list from the existing token estimate (> 50,000
  estimated prompt tokens in 72 h), pin up to 4, 4 slots (pinned first, then
  hottest), rest on Next up, one run per factory (4 max, round-robin), one
  home PC per factory (auto = PC with most recent token use; other PC shows
  `Runs on <PC>` and cannot start it; signed lease), motion switch on TEAM
  (default ON while present; away only with takeover), D12–D14; UI rules ≤ 3
  blocks and ≤ 12 controls per screen with panels collapsed until needed
  (work pane, fallback switches, digest, consent); new `src/factory.rs` +
  card FACT-1 in W1b (25 cards); STATS is no longer a destination (its
  estimate feeds the hot list).
- 2026-12-22 (second pass): user said start/continue must be much easier,
  provider worry must live in one place only (models + fallbacks, mostly
  abstracted, optional to check), the layout/flow was too hard to figure out,
  and the app needs a team: Buffy or another (free-ish, limited) model as
  manager, another agent as assistant, fun + productive. **v2** rewrote the
  four screens to **HOME** (Start / Open / Continue + Assistant), **PROJECT**
  (flow ribbon + kanban + work pane), **TEAM** (Buffy, Assistant, Crew,
  fallbacks, digest — the only place models live), **SETTINGS**; added the
  flow rule (one job + one primary button per screen); added `src/team.rs`
  and card TEAM-1; merged folder+board into BRAIN-1; W1 is BRAIN-1, FALL-1,
  ENGINE-1, TAKE-1, ORCH-1, TEAM-1; W2 is UI-SHELL, UI-HOME, UI-PROJECT,
  UI-TEAM, UI-SETTINGS, UI-FALLBACK; still 24 cards.
- 2026-12-22 (account flow): user defined the new Freebuff account flow (1–2
  accounts per PC; login goes to one platform or both if available; Freebuff
  logs in on both CLI + Desktop; only one account is active; the 2nd is held,
  not logged in, and the user is told; switching holds the current account and
  turns the other on in both platforms at once). ONE-SPEC §11, card ACCT-1
  (W3), AGENTS.md. Gap in code: Desktop hold/switch is not wired.
- 2026-12-22: v1 written from the user's direction + the two reference talks
  (Matt Pocock: idea-to-ship workflow; Jake Van Clief: folder-first, model
  navigates prompts, walk test). Baseline counts recorded: 11 rail
  destinations, 45 settings fields, 50 palette actions, 76 input ids, 9
  terminal slots, 10 flowkit buttons, 9 hosted helpers. Release start 312 ms,
  86–89 MB, idle 1.0 s CPU per 10 s visible (too high; PERF-1 + I1).
