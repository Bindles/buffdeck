# BuffDeck master task board

Status date: **2026-12-19**. **WB1–WB7 and WB9 core are implemented and
committed.** WB9 added the durable non-Freebuff provider worker queue
(`buffdeck-msg worker send|status|cancel|clear`), automatic provider PTY launch
and paced delivery, Working/Settled sidebar groups, collapse, search, New chat
and Map controls, provider sessions grouped under projects, and a 420 px
compact workbench layout. **WB8a is DONE:** the legacy e2e suites are migrated
to the 1 CLI + 1 Desktop hard cap and the brain/worker reality, and
`./scripts/e2e.sh all` passes all 30 suites in headless sway (WSL Ubuntu 24.04,
temp homes + fake CLIs). **WB10** added the hosted, zero-price Studio (nine
agents on Kilo AI Gateway / AI Horde), the bounded build queue,
`buffdeck-msg ask-free`, the restricted `phone` SSH command, and the hosted web
workbench (`hosted/`). **WB11 (this wave, user direction 2026-12-19)** makes
**Freebuff the center workflow** again: the default WORKBENCH Chat pane is the
Freebuff center, hosted Studio opens only under ASK as a text-only helper (no
computer use), and the Free-only PTY guard is removed so the real Freebuff CLI
and provider CLIs can launch again. WB11 also finishes **iPhone support**:
`docs/IPHONE.md`, `scripts/iphone-ssh-setup.sh`, `help` in `buffdeck-msg
phone`, and Home Screen support for `hosted/` (manifest + icons). **WB12 (this
wave, 2026-12-19)** adds the computer-use **handoff queue** (D22): hosted
replies (**Hand to Freebuff** in ASK), provider terminals, and the iPhone can
ask Freebuff to use the computer; the Freebuff center lists every handoff and
**Use in Freebuff** loads it into the Freebuff chat composer (the human presses
Enter). `docs/COMPUTER-USE.md` records the workflow and the computer-use
alternatives (Open Interpreter is the best next candidate; none is wired yet).
**PD wave (2026-12-19, parallel delivery, user direction "/pd continue the
tasklist")** ran four file-disjoint cards in one wave: **PD-W1** parallel
provider-worker delivery (`plan_tick`, multi-slot auto-launch), **PD-W2 / AM8**
autonomy digest (`AUTONOMY.md` written on STOP), **PD-W3 / DP10** MCP server
manager (CODE → MCP tab), and **PD-W4 / DP12** cross-platform packaging
(`scripts/package.sh`, `docs/PACKAGING.md`, CI package checks).
**RD wave (2026-12-19, parallel delivery, user direction "Ultra effort: ...
continue with roadmap")** ran four file-disjoint cards in one wave:
**RD-W1 / AM7** auto-recovery reviewer (one capped recovery pass per task and
build per day, `RECOVERED` pill, `recovery` memory note), **RD-W2 / DP8**
PLAN/BUILD composer guard (read-only prompt prefix + control plan gate),
**RD-W3 / DP11** embedded shell **TERMINAL** tab in CODE (max 4 live shells,
LRU eviction), and **RD-W4 / WB9 polish** (selected-project details line
`branch · age · computer` and a `MESH n` unread pill).
**PF wave (2026-12-19, parallel delivery, user direction "continue and polish
tasks")** ran three file-disjoint cards in one wave: **PF-W1 / AM5**
scheduled autonomy hours, **PF-W2 / DP9** incognito chats, and **PF-W3 /
DP-B1** CODE project-wide search.
**WB9 follow-up routing wave (2026-12-19):** away/night/autonomy
auto-dispatch and task dispatch now route to enabled non-Freebuff worker slots
while Freebuff stays double-ack gated, with provider-only away/night and busy
worker guards.
**PD2 wave (2026-12-19, parallel delivery):** ran four file-disjoint cards in
one wave: **PD2-W1 / AM6** autonomy limits (parallel-worker and daily dispatch
caps with a visible blocker and CLI/status/card controls), **PD2-W2 / DP-B2**
safe CODE file editing (snapshot save, new file, external-change refusal),
**PD2-W3 / DP-B3** CONFIG shortcut remapping (capture, conflict checks, reset),
and **PD2-W4 / DP-B4** DECK launcher polish (RECENT PROJECTS, WT badges, CODE
buttons on chat rows and VISUAL cards).
**PD3 wave (2026-12-19, parallel delivery):** ran three file-disjoint cards in
one wave: **PD3-W1 / DP6** embedded local-only CODE preview, **PD3-W2 / DP7**
per-turn snapshots and UNDO TURN, and **PD3-W3 / AM10** goal-to-project.
**AM9 wave (2026-12-19, user direction "Continue with autonomys features"):**
**AM9** multi-PC task board is DONE: home-PC `task-board` bus events and a
0600 remote cache with duplicate, stale, conflict, one-home, and tombstone
rules; merged WAITING / RUNNING / NEEDS YOU / DONE board in the VISUAL
AUTONOMY card (HOME pill, worker PC/account, CLAIMS row, 4 s background
sync), `buffdeck-msg task board [--json]`, and `buffdeck-msg task assign <id>
<PC>/aN` over signed `agent` trust with a 10/min per-peer limit on `/task-
assign` and no new remote settings path. The `link` e2e covers a task from
both PCs in the right columns, a cross-PC claim, and signed remote assign.
After the single audit pass, task-board events are redacted/byte-capped on the
sender and sanitized as structured JSON on `/bus` and `/bus-pull` (no valid
task vanishes on the 2000-byte bus line and free-text redaction cannot corrupt
the JSON), duplicate `/bus` events re-run side effects after a trust upgrade,
remote claims are pulled and replayed from the local bus before local claim
checks, and the drafts test uses the shared env lock. Unit tests are green
(564 passed + 5 ignored main, 10 helper); `hosted` Node tests pass (2);
`./scripts/e2e.sh all` = `all 30 suites passed in 372.6s`.
**GT wave (2026-12-19, user direction "Continue with tasklist/raodmap"):**
**GT-W1 / AM-B1 / DP-B5** goal templates is DONE: a local 0600
`<home>/goal_templates.json` store (`src/goal_templates.rs`; max 50 templates,
up to 12 tasks x 120 chars, id/name/goal validation, redaction before limits,
atomic temp+rename) with `buffdeck-msg goal template list [--json]`,
`save <id> [--name <label>] --goal "<text>" [--task "<title>"]...`, and
`rm <id>` (works when BuffDeck is closed). `buffdeck-msg autonomy goal <name>
--template <id>` (goal optional, `--idea` overrides the template goal) and
`POST /ctl/autonomy` apply a template to a new project folder; template tasks
become pending `stage:"build"` tasks on the new build with
`goal-template:<id>:<build>:<n>` sources, chained after the build's plan task
(`depends_on`), so they stay blocked until the plan is done and verified.
`build create --template <id>` and `POST /ctl/build-create` do the same in an
existing folder, and `POST /ctl/goal-templates` exposes list/save/rm. The
VISUAL autonomy card adds a `GOAL TEMPLATES` row (every saved template; click
prefills the goal and project name; START FROM GOAL adds the template tasks;
CLEAR TEMPLATE drops the selection and stays visible with a MISSING pill if
the selected template was removed) and CODE FILES adds a bottom `GOAL
TEMPLATES` row (click starts a build with plan + template tasks in the open
folder). Seven new unit tests cover the store, redaction-before-limits,
validation/caps/corruption, control save/list/apply/build-from-template/PLAN
refusal, the HTTP route, and CLI parsing; `cargo test --quiet` = 571 passed +
5 ignored (main), 10 helper. `autonomy` e2e covers save/list/apply/
build-create/missing/update/rm, plan-task dependencies, and mode 0600; `code`
e2e covers a template build from the open folder with plan-task dependencies.
After the single audit pass, the fixes were: redact secrets before enforcing
store limits so a saved template always reloads; chain template tasks after
the plan task; always show CLEAR TEMPLATE for a stale/missing selection; list
all templates in both UI rows (no 6-template cutoff); refuse a missing/empty
`build create --template` value; derive the build project from the canonical
folder; forward `from_slot`; and unit-test the `/ctl/goal-templates` route.
Full `./scripts/e2e.sh all` = `all 30 suites passed in 384.6s`.
**PO wave (2026-12-19, user direction "Lets get all features fullly polishd up and optimized"):**
closed the optional autonomy backlog with **AM-B2** autonomy notifications,
**AM-B3** adaptive brain tick gaps, and **AM-B4** board filters plus older
saved-report history, and added two hot-path caches (goal templates JSON parse
cache, saved-report history directory cache). `EventKind::Autonomy` +
`notify_autonomy` (CONFIG `AUTONOMY` switch, default on) send generic notices
with no task text for cap stops and newly NEEDS YOU tasks (seeded lazily on the
first active tick, so enabling autonomy or night mode never replays old
failures); `brain status` shows `tick gap: Ns (quiet|active|verifying)`
(quiet 4x base capped at 4 h, verifying half base floor 100 ms; new work pulls
a long gap forward); `task board [--json] [--project P] [--build ID]
[--history]` and `/ctl/task-board` filter by exact project/build and list
finished builds older than 24 h from `<home>/builds/*.md` (head-only regular
file reads, cached by directory mtime, up to 200 files / 6 rows shown); the
VISUAL card adds filter chips (ALL, project/build chips, CLEAR FILTER) and an
`OLDER REPORTS · 24H+` row. Unit tests: 575 passed + 5 ignored (580 total) and
10 helper; focused `autonomy`, `autonomy-mode`, `brain`, `code` e2e pass; full
`./scripts/e2e.sh all` = `all 30 suites passed in 372.1s`.
**NX wave (2026-12-19, user direction "Use this context to create your modified tasklist with new work and tasks"):**
new tasklist work from the PO audit gaps and open-board context: **NX-W1**
remote-aware adaptive brain sleep (merged local + cached remote board state
for gap/status, tested; `remote_tasks.json` parse now cached with `TextCache`),
**NX-W2** direct `/ctl/task-board` HTTP route helper + unit test
(project/build/history/combined/invalid types) and combined-filter +
history-by-build CLI e2e, **NX-W3** VISUAL filter/history verification (seeded
old report in `autonomy-mode`, `P · E2E` chip clicked before the 1280x720
screenshot, viewed `FILTER` row with `ALL`, `P · A2A`, `P · E2E` selected,
`B · OLD-SHIP`, `CLEAR FILTER`, and `OLDER REPORTS · 24H+` pill
`OLD-SHIP · OLD SHIP · DONE`; chips `ALL` / `P · E2E` / `B · OLD-SHIP` /
`CLEAR FILTER` pointer-clicked with log assertions; filter chip actions log
`board filter: project=... build=...` with one-line sanitized values), and
**NX-W4** documentation consistency sweep (stale board/tasklist status, counts,
and limits updated). Unit tests: 576 passed + 5
ignored (581 total) and 10 helper; focused `autonomy`, `autonomy-mode`, `brain`
pass; full `./scripts/e2e.sh all` = `all 30 suites passed in 378.7s`.
**PD4 wave (2026-12-19, parallel delivery, user direction "Implement all those
open tasks with /pd"):** four file-disjoint cards landed together: **PD4-W1**
LAN mesh note sync + remote worker dispatch (`POST /ctl/mesh-send`, signed
`POST /worker-send` with agent/control trust and 20/min rate limit,
`buffdeck-msg worker send --pc <peer>`, `mesh sync [<peer>]`, app 4 s peer
bus sync, remote same-alias mesh notes visible), **PD4-W2** CODE PREVIEW
`OPEN IN BROWSER` for loopback HTTP/HTTPS (system browser handles real
rendering/HTTPS; embedded preview stays local HTTP-only text), **PD4-W3**
WB8b provider-spike harness (`scripts/provider-spikes.sh`,
`docs/spikes/2026-12-19-provider-spikes.md`; opencode 1.19.6 and kilo 7.10.0
found, antigravity/junie/hermes missing, Freebuff WSL binary lacks node; live
login/quota/terms and hosted live review NOT RUN), and **PD4-W4** WORKBENCH
hover cards using GPUI `on_hover` (project and WORKING/SETTLED rows, full
path/counts/details, `wb-hover-card`, `[workbench] hover:` log and clear).
Unit tests: 585 passed + 5 ignored (590 total) and 10 helper; focused `link`,
`code`, `workbench` pass; full `./scripts/e2e.sh all` = `all 30 suites passed
in 387.3s` on the final PD4 tree. After the single audit pass: `worker
send` now parses `--pc`/`-p` only before the target so prompt text keeps such
words, `open_in_browser` reaps its child on a background thread and the note
says `Sent to your browser` (spawn success only), and the provider harness
runs `env -i` in fresh temp homes, strips ANSI/control bytes, and states that
`--version` is not sandboxed. The `login` e2e fallback fixture now waits 1.5 s
(was 300 ms, shorter than one app tick) and polls 15 s for the fallback URL,
so the full run no longer races that URL; focused `login` passed twice. New/refreshed viewed screenshots in
`docs/screenshots/`: `code-preview-1280x720.png` (OPEN IN BROWSER),
`code-preview-https-1280x720.png`, and `workbench-hover-1280x720.png`.
**PD5 wave (2026-12-19, parallel delivery, user direction "Kep gogin down the
rabbit hole"):** closed the three PD4 limits in file-disjoint work.
**Remote worker admin:** signed `POST /worker-list` and `POST /worker-cancel`
require agent/control trust (`messages` is 403) and share a separate 30/min
per-peer admin limit; the list is bounded to the newest 20 jobs with 200-char
text previews and audit rows omit prompt text; local `POST /ctl/worker-list`
and `POST /ctl/worker-cancel` accept an optional `peer` and proxy signed
requests, preserving 403/429 errors; `buffdeck-msg worker status [--pc NAME]`
and `worker cancel [--pc NAME] <id>` add remote status and pending-job cancel
(local behavior is unchanged when the app is closed). **Mesh offline outbox:**
when the sender app is closed, `mesh send` queues the note in a 0600 atomic
`mesh-outbox.json` (max 100, duplicate event ids replace earlier entries,
corrupt-file quarantine on read/write, cross-process `mesh-outbox.lock`); the
running app flushes it before every bus pull (4 s background tick and `mesh
sync`), and removes an entry only when all paired peers accept it; no peers, a
route-less paired peer, or a failed peer keeps the entry. **420x800 hover cards:** the narrow PROJECTS chips use
GPUI `on_hover` and show the same project hover card through a shared
`wb_hover_card_el`; selecting a chip or moving away clears it. Unit tests: 590
passed + 5 ignored (595 total) and 10 helper. `link` e2e checks remote status,
remote pending cancel, unsigned `/worker-list` and `/worker-cancel` 403, and
offline queue + automatic 4 s tick flush after restart; `workbench` checks
narrow hover logs and takes `hover-420x800.png` (viewed at 420x800 and copied
to `docs/screenshots/workbench-hover-420x800.png`). Focused `link` and
`workbench` pass; full `./scripts/e2e.sh all` = `all 30 suites passed in
387.3s`. After the single audit pass: the outbox requires an acknowledgement
from every paired peer (a route-less paired peer keeps the entry), uses the
cross-process file lock, and quarantines corrupt JSON on read and write; the
`link` outbox check waits for the automatic 4 s tick flush instead of calling
`mesh sync`; `VPTR_W`/`VPTR_H` are local to the workbench suite; docs state
event-id dedupe and that the narrow overlay covers the provider controls
below the chip.
**Perf wave (2026-12-19, user direction "Make the app much faster and perf
optimized"):** lowered per-render and per-tick work without new features.
HISTORY filters into borrowed index rows and scans answers once (ignored
test-profile benchmark `bench_history_render_search`, 1200 chats: answer-only
search 4.90 -> 2.45–3.02 ms/render, empty query + pins 3.37 -> 0.15–0.18
ms/render ~19–23x), with a shared parsed `history_meta` `Arc` cache and
single-pass `one_line`/`contains_ci`. MESSAGES uses cached `threads_arc` and
index filtering; History caches the external owner pid for 1 s per chat;
WORKBENCH shares project groups as `Arc` and stops deep-cloning hover data;
tick teams sync is 1 Hz, message-target sync is change-gated, sender context
updates skip allocations when unchanged, and MESSAGES/DECK composers read the
in-memory teams copy; settings ticks avoid catalog clones and empty rules
work; DECK and CODE terminal run widths and blank checks use PTY snapshot
columns. Unit tests: 595 passed
+ 6 ignored (601 main, includes the ignored bench) and 10 helper; full
`./scripts/e2e.sh all` = `all 30 suites passed in 388.1s`. Limits: timings are
test-profile filter-only on one PC, not release; no frame-rate or memory
numbers; teams in the MESSAGES/DECK pickers follow the 1 s tick copy.
Open: live provider login/quota/terms verification (WB8b harness is DONE
but CLIs/accounts are missing in this environment), the R5 release gate
(user OK, tag, push, CI, real Windows/macOS build), and the blocked WB-B1
ChatGPT slot.
The old task list is archived at [docs/archive/TASKS-0.2.md](docs/archive/TASKS-0.2.md).

Current records to keep updated:

- [AGENTS.md](AGENTS.md) — agent rules, checks, Astra 6.3 handoff
- [docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md) — architecture, file map, gaps
- [docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md) — WB cards and evidence
- [docs/USING-PROVIDERS.md](docs/USING-PROVIDERS.md) — plain provider/mesh guide

## North star

Make BuffDeck the only daily app the user needs: a fast, simple, elegant
workbench that runs many official coding agents (not just Freebuff), keeps
agent communication invisible and zero-cost, protects prompt drafts, stays
strictly inside provider rules to avoid bans, and keeps BuffDeck's Fleet,
history, CODE workspace, and safety strengths. Keep the roadmap and context in
the repo so a future Astra 6.3 UI pass can start without rediscovering it.

## Goals (bigger picture)

| ID | Goal | Measure | Status |
| --- | --- | --- | --- |
| G1 | Workbench with grouped sidebar | Default WORKBENCH: grouped project folders + Chat/Code switch + main pane; DECK kept; 1280×720 and 420×800 screenshots | DONE: Working/Settled groups, collapse/expand, search, New chat/Map, selected-project path + W/S counts, provider sessions grouped; 1280×720 and 420×800 screenshots checked with grim (WORKBENCH narrow layout wraps controls) |
| G2 | Capped provider slots, not a Freebuff farm | Max 8 slots; Freebuff hard max 1 CLI + 1 Desktop; every other provider max 1 slot per PC; tests prove caps | DONE |
| G3 | Four new providers plus local/BYOK | OpenCode, Kilo, Antigravity, Junie Lite (GPT-6 Luna), Local/BYOK; 8th slot reserved; no ChatGPT slot | DONE (adapters + unit tests); live CLI spikes pending |
| G4 | Calm, simple provider management | One compact Providers & Fair Use card; one primary action per slot; no secrets shown | DONE (unit tests); visual check pending |
| G5 | Safe, compliant provider use | Official CLIs/PTYs; hard Freebuff caps + fair-use ack; no automatic Freebuff sends by default; Hermes trial disabled/non-Freebuff only | DONE |
| G6 | Keep the platform strong | No regressions in existing screens, CODE workspace, Fleet, autonomy, history; checks green | DONE (571 + 10 tests; check/fmt clean; debug build succeeds) |
| G7 | Blazing-fast, low-cost agent communication | Zero-token mesh notes on existing bus; passive, per-agent cursors, CLI works without app; no prompt injection; LAN sync when BuffDeck runs | DONE (LAN mesh push/pull sync in PD4-W1; offline outbox flushed by the next running app in PD5) |
| G10 | Non-Freebuff provider workers | Role/alias worker queue that auto-launches enabled provider PTYs and delivers prompts while Freebuff stays human-only; works with Freebuff acks OFF | DONE: `src/worker_queue.rs`, `buffdeck-msg worker ...`, app tick delivery with startup grace + pacing, remote dispatch/admin (PD4/PD5), provider `e2e` suite with acks OFF |
| G8 | Never lose a long prompt | Durable autosave + backup + journal; restore on startup; clear only after success | DONE |
| G9 | No ban risk / 6 h night | Night max 6 h; Freebuff automation requires explicit acks; 1 CLI + 1 Desktop warned and non-default; 2 Desktop never | DONE |
| G11 | Zero-cost hosted agents in WORKBENCH | Nine hosted models on fixed public endpoints, zero-price check before any prompt, peer review by a second model, local history, build queue, browser workbench; no keys, no shell, no automatic tool calls | DONE (unit + hosted Node tests; live inference only via ignored test) |

## Guardrails

- Commit and push often and at the end of every cycle (standing user request).
  Do not reset/deploy without a request.
- Never touch real `~/.config/freebuff-desktop`, `~/.config/manicode`,
  `~/.config/buffdeck`, `~/.local`, or `~/.codex` in tests/spikes; use temp
  `BUFFDECK_HOME`/`HOME` and fake binaries.
- No secrets/tokens/cookies/credentials in logs, UI, docs, tests, or commits.
- Provider terms come first. No wrappers, API proxies, headless automation,
  account rotation, or credential import for providers that ban them.
- Freebuff hard cap on every plan: **1 CLI + 1 Desktop per PC**. Extra CLI
  logins are held, never deleted, never auto-restored. **2 Desktop accounts:
  NEVER**; never edit Desktop sign-in files or sign out for the user.
- 1 CLI + 1 Desktop signed in together is allowed at the hard cap but warned
  and **not the default workflow**; Desktop monitor slot is off by default.
- All Freebuff automatic sends are blocked by default (away/night ticks, queue
  auto-dispatch, Fleet/remote prompts, injections). They require both
  `freebuff_ack` and `freebuff_automation_ack` (explicit risk acceptance).
- Night/away maximum is **6 hours**. Use non-Freebuff providers for
  unattended work.
- No ChatGPT slot now; only the plan in
  [docs/CONNECT-CHATGPT.md](docs/CONNECT-CHATGPT.md).
- Hermes ACP trial: non-Freebuff ACP providers only (OpenCode/Kilo), disabled
  by default, not wired to launch; Freebuff stays direct official PTY.
- Never auto-inject mesh notes or prompts into Freebuff.

## Where we are now

- **11 screens / 40 actions:** WORKBENCH (default), DECK, CODE, FLEET, AGENTS,
  HISTORY, CONFIG, plus MORE (STATS, MESSAGES, PROMPTS, VISUAL).
- **8 slots:** 0 Freebuff CLI, 1 Freebuff Desktop (read-only, off by default),
  2 OpenCode, 3 Kilo Code, 4 Antigravity CLI, 5 Junie Lite, 6 Local/BYOK,
  7 Reserved. `MAX_ENABLED_ACCOUNTS = 1`; default enabled `[true,false,false,false]`.
- **Providers & Fair Use card** in CONFIG: fair-use text + acks, hard caps,
  CLI/Desktop counters, simultaneous warning, CAP EXCEEDED for 2 Desktop
  emails, 8 slot rows with ON/OFF, role targets, Hermes note.
- **WORKBENCH (Freebuff center, WB11):** project-folder sidebar with
  Working/Settled session groups, collapse/expand chevrons, item counts,
  selected-project path + W/S counts, case-insensitive search (`wbsearch`),
  NEW, ASK (hosted helper), MAP (ProjMap), click-to-open. A **FREEBUFF** block
  at the top of the sidebar (and the default Chat pane) is the center
  workflow: it opens the Freebuff CLI tab (`wb_launch_provider(0)` → DECK),
  lists open Freebuff tabs (click = jump to that tab), and links to CONFIG
  when the CLI slot or fair-use acknowledgement is off. The hosted Studio
  opens only under **ASK** / agent roster / `fb-ask` (`wb_ui.hosted_open`) and
  is labeled "HELPER · NO COMPUTER USE"; a **Freebuff** button returns.
  PROVIDERS rows show enabled/running non-Freebuff slots and focus their PTY.
  **HANDOFFS · FOR FREEBUFF** lists computer-use requests from other agents
  (`src/handoff.rs`; **Hand to Freebuff** on ASK replies, `buffdeck-msg handoff
  send`, phone `handoff <text>`); **Use in Freebuff** opens VISUAL → CHAT with
  the text in the Freebuff composer. Header pills show the handoff and
  provider-job counts; the sidebar FREEBUFF block shows waiting handoffs.
  Chat/Code switch reuses existing chat/CODE rendering; built-in PTY with
  STOP/RELAUNCH; autosaved `wbprompt` composer. Narrow (<980 px) mode replaces
  the sidebar with a compact PROJECTS strip, a FREEBUFF / ASK HOSTED switch
  and (only under ASK) the wrapping roster; terminal controls wrap and the
  composer hides the draft badge so 420×800 does not clip.
- **Provider workers (WB9 core):** `buffdeck-msg worker send <alias|heavy|support> <text>`
  queues a durable job in `<buffdeck-home>/worker_jobs.json` (0600, stale-lock
  recovery, corrupt-file quarantine, max 32 pending, 8 KB one-line text with
  control bytes stripped and common secrets redacted); `worker status|cancel <id>|clear` reads
  it even when the app is closed. The running app resolves aliases or role
  targets (`target_for_role`, Freebuff skipped), auto-launches an enabled
  non-Freebuff provider PTY, then marks the job `sending` before typing and
  delivers after a 1.5 s startup grace with 1.8 s per-slot pacing so a failed
  queue write can never deliver twice. Freebuff/Desktop/Reserved/all are
  refused before anything launches or types; Freebuff acks are not needed for
  non-Freebuff jobs. Disabled or missing providers become a clear job error.
  The WORKBENCH PROVIDERS header shows the pending job count.
  Away/night/autonomy auto-dispatch and `buffdeck-msg task dispatch` /
  `/ctl/task-dispatch` now route ready tasks to an idle enabled non-Freebuff
  worker slot (Heavy before Support; busy aliases skipped; explicit
  `--to <alias|heavy|support>` also works) through the worker queue when
  Freebuff automation is off or no idle signed-in Freebuff account exists.
  Freebuff still needs both acknowledgements and its brain loop is skipped
  while they are off; provider-only away and night start with Freebuff acks
  off. Provider tasks stay leased while their PTY is alive. The worker queue
  file stays local to each PC (no full queue replication); paired peers can
  call the signed `/ctl/task-dispatch` endpoint and the signed `/worker-send`
  endpoint (agent/control trust, 20/min per peer) or use
  `buffdeck-msg worker send --pc <peer> <target> <text>` from a running app.
  Remote jobs land in the target PC's local queue. Paired peers can read that
  bounded queue and cancel a pending job with
  `buffdeck-msg worker status --pc <peer>` and
  `worker cancel --pc <peer> <id>` (signed `/worker-list` and
  `/worker-cancel`, agent/control trust, separate 30/min admin limit).
- **Agent mesh:** `buffdeck-msg mesh send|inbox|wait|list|whoami|status|sync` on
  the shared bus topics `agent.<alias>` / `agent.all`; per-agent cursors;
  excludes own-PC notes and broadcasts (remote notes from another PC with the
  same alias stay visible); zero tokens. With BuffDeck running, `mesh send`
  pushes the note to paired PCs over signed `/bus`, the app pulls peer bus
  events every 4 s, and `mesh sync [<peer>]` pulls on demand. When the sender
  app is closed, `mesh send` queues the note in the 0600 `mesh-outbox.json`
  outbox (max 100, duplicate event ids replace earlier entries, cross-process
  `mesh-outbox.lock`, corrupt JSON quarantined on read/write); the next running
  app flushes it before bus pull, removes it only after all paired peers
  accept it, and keeps it while no peer is available, a paired peer has no
  route, or a push fails. `mesh sync` itself still only pulls.
- **Drafts:** `drafts.json` (atomic, 0600) + `.bak` + flushed `drafts.journal`;
  autosaves 15 prompt/notes inputs with 250 ms coalescing + tick/shutdown
  flush; clears only after successful send; `.bak` is never overwritten by a
  corrupt main file.
- **Night mode:** max 6 h; provider-only night/away start with an enabled
  non-Freebuff provider while Freebuff acks stay off; Freebuff automation
  stays double-ack gated in autonomy, away, night, auto-dispatch, prompt
  queues, and injections.
- **Provider-worker routing:** away/night/autonomy auto-dispatch and task
  dispatch route to enabled non-Freebuff OpenCode, Kilo, Antigravity,
  Junie/Luna, and Local worker sessions via the worker queue; Freebuff
  automation stays blocked unless both acks are on (and the brain loop is
  skipped while blocked). Explicit `task dispatch --to <aN|provider|heavy|support>`;
  explicit provider targets refuse a busy alias; provider tasks stay leased
  while their PTY is alive. **Limit:** each PC keeps its own worker queue;
  remote dispatch uses signed `/worker-send` (agent/control trust, 20/min),
  and remote admin uses signed `/worker-list` and `/worker-cancel`
  (agent/control trust, 30/min, newest 20 jobs); remote Freebuff prompt
  injections remain ack-gated.
- **Audit fixes applied:** plain-login Freebuff gate; Freebuff CLI OFF blocks
  Deck/WORKBENCH/login; `LOG OUT ALL` resets one enabled account; provider PTY
  sessions stop in `shutdown()` and have STOP; provider saves flushed on
  shutdown; non-Freebuff slots default off; draft saves debounced + backup
  guard; stale paid-uplift messaging replaced; docs corrected to match UI.
- **Hosted Studio helper (WB10, ASK only since WB11):** the hosted, zero-price
  Studio (`src/studio.rs`, `src/views_studio.rs`) is a text-only helper behind
  **ASK** in WORKBENCH Chat: nine zero-price agents (Ultra/Super/Lightning/Nano
  on Kilo AI Gateway `:free` models, Qwen on AI Horde, Flint/Solar/Glyph/Liquid),
  a zero-price catalog check before every prompt, peer review by a second
  model, prompts capped at 16,000 characters, history in
  `<home>/studio.sqlite3`, and a bounded build queue (`src/studio/builds.rs`,
  max 24 queued) that saves generated files to `<home>/builds/`.
  `buffdeck-msg ask-free <agent> <text>` calls the same helper headlessly.
  Hosted agents get no shell and no computer use; they are not the default
  pane, and the Free-only guard is gone (`check_provider_binary` was removed
  in WB11), so real Freebuff CLI and provider CLIs launch again. The browser
  workbench in `hosted/` offers the same roster with browser-local history,
  Node tests, a web manifest and Home Screen icons for iPhone.
- **iPhone support (WB11):** `buffdeck-msg phone` is an SSH forced command
  that reads `SSH_ORIGINAL_COMMAND` as data and accepts only `help`, `status`,
  `send <provider> <prompt>` (enabled non-Freebuff worker slots; max 8,000
  chars), and `cancel <id>`. `scripts/iphone-ssh-setup.sh` prints the
  Shortcuts fields (`--print`), installs one restricted `authorized_keys` line
  (`command="…buffdeck-msg phone",restrict`, idempotent, refuses a malformed
  key or an existing unrestricted copy), and removes it (`--uninstall`).
  `docs/IPHONE.md` covers SSH server setup, WSL2 reachability, Shortcuts
  recipes, limits, and the hosted Home Screen page.
- **Checks (RD wave, 2026-12-19):** `cargo fmt --check` clean; `cargo check`
  clean; `cargo test --quiet`: 506 passed, 5 ignored (main) + 10 passed
  (helper); `node --test hosted/providers.test.mjs`: 2 passed;
  `./scripts/e2e.sh all` (WSL Ubuntu 24.04, headless sway, 2026-12-19):
  `all 30 suites passed in 338.2s` — the `build` suite proves one recovery pass reopens a task
  (`pending`, one `recovery` note) and a second exhaustion hits the same-day
  cap (`failed`, note count stays 1); the `ui` suite clicks PLAN in the chat
  composer, checks the `[PLAN MODE` prompt prefix and a refused `build
  create`, then clicks BUILD and checks the build is allowed; the `code`
  suite clicks the TERMINAL tab and checks a real shell running
  `printf 'shell-ok\n'; exit` (exit 0, screen text); the `workbench` suite
  seeds `.git/HEAD` and a mesh note. The `studio` suite renders
  the Freebuff center (with a seeded handoff row) and ASK helper at 1366×800
  and 420×800, clicks **Ask hosted helper** and **Freebuff** with a real pointer
  at 1280×720, and checks the handoff → `loaded tab 0` → chat draft → VISUAL
  CHAT screenshot flow; the `phone` suite covers `help`, handoffs, the setup
  script and the installed forced command; the `code` suite checks the CODE
  tabs, the `providers` suite checks non-Freebuff worker delivery with Freebuff
  acks off, and   `autonomy-mode` checks STOP → `AUTONOMY.md`. `cargo clippy`
  was not run (component not installed in the WSL toolchain).
- **Checks (PF wave, 2026-12-19):** `cargo fmt --check` clean; `cargo check`
  clean; `cargo test --quiet`: 519 passed, 5 ignored (main) + 10 passed
  (helper); `bash -n scripts/e2e.sh` clean; `./scripts/e2e.sh all` (WSL
  Ubuntu 24.04, headless sway, 2026-12-19): `all 30 suites passed in
  337.4s` (0 FAIL). Focused PF runs: `autonomy-mode` passed the new
  `autonomy-sched` window start/stop check (6.1s), `code` passed the new
  `search` hook check (21.7s), and `lifecycle` passed the new `incognito`
  check (10.3s). Screenshots viewed: `lifecycle/incognito.png` (INCOGNITO
  chip and pills, NEW INCOGNITO button, NOW note), `code/search.png`
  (search row, `1 hits in 1 files`, README preview), and
  `autonomy-mode/visual.png` (`SCHEDULE off` line). New screenshot copies:
  `docs/screenshots/incognito-1280x720.png` and
  `docs/screenshots/code-search-1280x720.png`. After the single audit pass,
  the privacy and schedule fixes (Workbench/brain/handoff hiding, manual-off
  suppression, bare `schedule` refusal, false `CAPPED` fix, long-line preview
  window) added two tests and kept `cargo fmt --check`/`cargo check` clean;
  `cargo test --quiet` = 519 + 10; focused `autonomy-mode` (3x), `code`,
  `lifecycle`, and `workbench` passed; `./scripts/e2e.sh all` =
  `all 30 suites passed in 337.4s` (0 FAIL).
- **Checks (WB9 follow-up routing wave, 2026-12-19):** `cargo fmt --check`
  clean; `cargo check` clean; `cargo test --quiet`: 521 passed, 5 ignored
  (main) + 10 passed (helper); `bash -n scripts/e2e.sh` clean; focused
  `./scripts/e2e.sh providers` PASS (12.6s; new `worker-away` and
  `worker-night` checks route tasks to Kilo/OpenCode with Freebuff acks off,
  `brain_enabled: true`, and no Freebuff brain start) and `autonomy-mode` PASS
  (6.3s); full `./scripts/e2e.sh all` = `all 30 suites passed in 344.3s`. After the single audit
  pass, the Freebuff brain gate, busy provider accounting, explicit-target
  busy refusal, provider PTY lease, provider-only night, and e2e guards were
  fixed and the checks rerun.
- **Checks (PD2 wave, 2026-12-19):** `cargo fmt --check` clean; `cargo check`
  clean; `cargo test --quiet`: 540 passed, 5 ignored (main) + 10 passed
  (helper); `bash -n scripts/e2e.sh` clean. The single audit pass then fixed
  the keymap conflict resolver (takeover across reload, RESET re-resolves),
  case-insensitive CODE skip-folder checks, the CODE dirty-buffer guard,
  stale VISUAL cap-block display when AUTO-DISPATCH is off, `commondir`-based
  worktree detection (no WT pill on submodules), and launcher log evidence
  asserted by the `workbench` e2e; checks were rerun on the fixed tree.
  Full `./scripts/e2e.sh all` = `all 30 suites passed in 359.0s` (0 FAIL);
  suite timings in that run: `autonomy` 8.3s (worker cap 1/1 stopped task two
  with one `limits stop:` log line and a visible blocker; a second RUN NOW was
  a no-op; raising the cap to 2 dispatched it to OpenCode), `workbench` 12.5s
  (launcher log evidence `recent_projects=2 worktrees=1` with both branches),
  `code` 22.1s (FILES editor saved README.md through the safe path), `ui`
  43.0s (CONFIG shortcut remap saved `keymap.json`, conflicting remap
  refused). Screenshots viewed: `code/edit.png` (EDITING FILE
  pane, saved note), `ui/shortcuts.png` (1280x8000 tall CONFIG with the
  SHORTCUTS rows, `Ctrl+Alt+P` remap, RESET and RESET ALL),
  `workbench/launcher/launcher.png` (RECENT PROJECTS for `main-repo` and `wt1`
  with branch, `WT` pill and CODE buttons, plus seed chat CODE/RESUME rows),
  and `autonomy-mode/visual.png` (LIMITS line and caps inputs); new copies in
  `docs/screenshots/`: `code-edit-1280x720.png`,
  `config-shortcuts-1280x1200.png` (crop of the SHORTCUTS card), and
  `deck-launcher-1280x720.png`.

## Active boards

| Board | Scope | Status / next |
| --- | --- | --- |
| [docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md) | 8-slot registry, caps, Accounts UI, WORKBENCH, adapters, mesh, drafts | WB1–WB7 DONE; WB8a DONE; WB8b harness DONE, live provider checks blocked; PD4 done |
| [docs/PROJECT-CONTEXT.md](docs/PROJECT-CONTEXT.md) | Architecture, file map, protocols, Astra 6.3 handoff | Current as of 2026-12-19 (PD5 wave) |
| [docs/USING-PROVIDERS.md](docs/USING-PROVIDERS.md) | Plain user guide for providers, mesh, drafts, safety | DONE |
| [docs/PROVIDER-RESEARCH.md](docs/PROVIDER-RESEARCH.md) | Checked provider evidence and sources | DONE; re-verify in live spikes |
| [docs/CONNECT-CHATGPT.md](docs/CONNECT-CHATGPT.md) | Future paid ChatGPT connection plan | PLAN ONLY; no slot/login/usage |
| [docs/DESKTOP-PARITY.md](docs/DESKTOP-PARITY.md) | CODE workspace parity | DP1–DP12, DP-B1–DP-B5 all done |
| [docs/AUTONOMY-ROADMAP.md](docs/AUTONOMY-ROADMAP.md) | Autonomous mode | AM1–AM10 and AM-B1–AM-B4 done; backlog closed |
| [docs/ROADMAP-1.0.md](docs/ROADMAP-1.0.md) | 1.0 release gate R5 | Active; R5 waits for user go-ahead |

## Current cycle

| ID | Deliverable | Status | Evidence / next |
| --- | --- | --- | --- |
| PLAN-1 | Provider research and Hermes analysis | DONE | docs/PROVIDER-RESEARCH.md |
| PLAN-2 | Master board, decisions, roadmap | DONE | TASKS.md updated 2026-12-18 |
| PLAN-3 | Future ChatGPT plan (no slot) | DONE (docs) | docs/CONNECT-CHATGPT.md |
| WB0 | Lock decisions and boards | DONE | Decisions D1–D18 recorded |
| WB1 | Provider registry + 8-slot contract | DONE | `src/providers/`; `cargo test providers::` green; 8-slot normalize tests |
| WB2 | Caps, fair-use gate, account limits | DONE | `src/account_limits.rs`, `src/config.rs`; 1 CLI + 1 Desktop hard cap on every plan; `more_accounts` ignored; held never auto-restore |
| WB3 | Simple Accounts manager UI | DONE | `src/views_accounts.rs`, `views_settings.rs`; Providers & Fair Use card + slot toggles/tests |
| WB4 | Workbench grouping + role model | DONE | `src/workbench.rs`; pure grouping/rows/targets tests |
| WB5 | WORKBENCH screen + grouped sidebar | DONE | `src/views_workbench.rs`, `app.rs`, `actions.rs`, `ui_state.rs`, `main.rs`; default screen `workbench`; sidebar detail UI completed in WB9; 1280×720 + 420×800 screenshots checked in `workbench` e2e |
| WB6.0 | Provider launch + slot gate | DONE | `src/pty_session.rs` `spawn_program`; `LaunchContext`/`LaunchDecision` wired in WORKBENCH for non-Freebuff slots; Freebuff gate in app spawn |
| WB6.1 | OpenCode adapter | DONE (unit-tested) | `src/providers/opencode.rs`; isolated XDG; live CLI spike pending |
| WB6.2 | Kilo Code adapter | DONE (unit-tested) | `src/providers/kilo.rs`; live CLI spike pending |
| WB6.3 | Antigravity CLI adapter | DONE (unit-tested) | `src/providers/antigravity.rs`; live terms/quota spike pending |
| WB6.4 | Junie Lite adapter | DONE (unit-tested) | `src/providers/junie.rs`; Lite offer/date spike pending |
| WB6.6 | Freebuff adapter + human-in-loop guard | DONE | `src/providers/freebuff.rs`, `autonomy.rs`, `brain.rs`, `night.rs`, `app.rs`; automation guards tested |
| WB6.7 | Hermes ACP trial helper | DONE (helper only) | `src/providers/hermes_acp.rs`; disabled by default; non-Freebuff only; live Hermes capability spike not run |
| WB7 | Slots across app/CLI/control + mesh | DONE | `agent_mesh.rs`, `msg_cli.rs`, `control.rs` `from_agent`, draft wiring in `app.rs`, guard wiring; provider worker queue added in WB9 |
| WB8 | e2e, docs, spikes, screenshots | DONE (a); WB8b harness DONE, live verification open | `./scripts/e2e.sh all` = 30 suites pass in headless sway (WSL Ubuntu 24.04) with `scripts/fake-provider`/`fake-freebuff`; legacy fixtures migrated to 1 signed-in CLI account, `DEV_START=none`, debounced `ui_state` waits and new rail/dialog/button coordinates; `scripts/provider-spikes.sh` + `docs/spikes/2026-12-19-provider-spikes.md` record local binary/version checks only; live login/quota/terms not run |
| WB10 | Hosted Studio workbench, builds, phone, hosted web app | DONE (superseded in part by WB11) | `src/studio.rs`, `src/views_studio.rs`, `src/studio/builds.rs`, `src/phone.rs`, `hosted/`; 473 + 10 unit tests, 2 Node tests; `studio` and `phone` e2e suites pass |
| WB11 | Freebuff center workflow + iPhone support | DONE (this wave) | `src/views_workbench.rs`, `src/views_studio.rs`, `src/pty_session.rs`, `src/phone.rs`, `scripts/iphone-ssh-setup.sh`, `docs/IPHONE.md`, `hosted/`; unit + Node tests, `phone`/`studio`/`workbench`/`providers` e2e suites; see Backlog entry |
| WB9 | Provider-worker automation + sidebar detail UI | DONE | `src/worker_queue.rs`, `buffdeck-msg worker send [--pc NAME]`, app tick delivery/auto-launch, Working/Settled + collapse/search/New chat/Map sidebar, provider sessions grouped; e2e `providers` + `workbench` pass; PD4 adds LAN mesh sync, remote worker dispatch, and hover cards |
| PD-W1 | Parallel non-Freebuff worker delivery | DONE | `worker_queue::plan_tick` + per-slot auto-launch in `deliver_worker_jobs`; one job per ready slot per tick across slots, 1.8 s per-slot pacing; tests; `providers` e2e passes |
| PD-W2 | AM8 autonomy digest | DONE | `autonomy.rs` `digest_text` / `AUTONOMY.md` written on STOP and away/night/brain end; `autonomy status` shows `digest:`; card shows `DIGEST:`; `autonomy-mode` e2e passes |
| PD-W3 | DP10 MCP server manager | DONE | `src/mcp.rs`, CODE → MCP tab (`code-tab-mcp`), project `.agents/mcp.json` + read-only user `mcp.json`, confirmed add/remove, env names only, 7 tests; MCP panel viewed in the `code` screenshots and add/remove clicked in the `code` e2e |
| PD-W4 | DP12 packaging and installers | DONE | `scripts/package.sh` (Linux tar.gz, optional `.deb`, Windows zip), `docs/PACKAGING.md`, CI package jobs, release.yml staging; dry-run in WSL; CI never ran on GitHub |
| RD-W1 | AM7 auto-recovery reviewer | DONE | `recovery.json` daily cap (1 per task/build/day, 0600, atomic), `recover_failed_task` + `recovery` memory note, `reopen_recovered` fresh tries, failed-finalize and stale-lease reclaim hooks, board `RECOVERED` pill + cap hint; unit tests + `build` e2e exhaustion/cap check (`build-recover`); failed reopen releases its pass, corrupt file quarantined |
| RD-W2 | DP8 PLAN/BUILD composer guard | DONE | `src/plan.rs` `wrap_prompt` + `PlanUi`, VISUAL CHAT MODE row/pills/labels, DECK PLAN state, atomic control plan gate blocks build/a2a/build-task/task-dispatch writes, plain tasks allowed; 4 tests + `ui` e2e real clicks and refused/allowed `build create` (`plan-mode`); send-time wrap covers DECK MESSAGE and queue drain, closing a chat clears PLAN and the gate follows the visible chat (off with no chat); DECK queue composer paused in PLAN, prompts queued in PLAN keep the prefix after switching to BUILD |
| RD-W3 | DP11 embedded shell terminal tabs | DONE | `src/views_terminal.rs`, `pty_session::spawn_shell`/`pick_shell`, CODE → TERMINAL tab after MCP (cap 4 shells, LRU evict unattached, copy/close/scroll, no-sandbox note); tests (incl. `encode_key`, `scroll_offset_after`) + `code` e2e real tab click and `printf 'shell-ok\n'; exit` via dev hook (`term-tab`, `terminal`); wheel direction matches DECK, PTY size resynced on shell switch; keyboard path and 5-shell UI LRU not e2e |
| RD-W4 | WB9 Polish: project details + mesh unread | DONE | `workbench.rs` `ProjectDetails` (`branch · age · computer` under the selected project), `agent_mesh::unread_count` + `wb_poll` 2 s refresh, `MESH n` pill in the sidebar FREEBUFF row and Freebuff center header; details computed in `wb_poll` (selection change, then every 2 s) and cached in `WorkbenchUi.details`; unit tests + `workbench` e2e seeds; screenshots viewed. Hover cards were added later in PD4-W4; per-slot model editor already existed |
| PF-W1 | AM5 scheduled autonomy hours | DONE | `autonomy_schedule_start`/`end` settings, `ScheduledAutonomy`/`scheduled_autonomy_action`/`AutonomyScheduleInfo`, `autonomy_schedule_tick` from `night_tick` (60 s throttle, signed-in brain needed), status JSON schedule fields, `/ctl/autonomy` `schedule`, `buffdeck-msg autonomy schedule HH:MM HH:MM|off`, card `SCHEDULE` line + `SCHEDULED` pill, any manual off suppresses until window end, bare `schedule`/missing fields refused, status shows suppressed/overdue next; unit tests in `autonomy`/`night`/`config`; `autonomy-mode` e2e `autonomy-sched` |
| PF-W2 | DP9 incognito chats | DONE | `pty_session::IncognitoTabs`, DECK **NEW INCOGNITO** + `INCOGNITO` pills, `history::HiddenChat`/`filter_hidden_chats`, `ScanRequest.hidden` filtering before stats + hidden live lookups, `live_for_exposed`/`exposed_live_tab` hiding from Fleet, `buffdeck-msg list`, Workbench, brain context and handoff targets, queue refusal/sanitize/status, restore filtering, close clears marks; unit tests; `lifecycle` e2e `incognito` check + `docs/screenshots/incognito-1280x720.png` |
| PF-W3 | DP-B1 CODE project-wide search | DONE | `code::search_tree` (skip rules, binary/1 MiB limits, case-insensitive, per-file hit counts, 100 files / 500 hits cap, truncated flag), FILES search row (`codesearch`, `code-search-go`, `code-search-clear`), hit summary/rows, click opens preview, empty/no-match/error states; 5 unit tests; file cap counts matches only; long-line previews keep the match; `BUFFDECK_DEV_CODE_SEARCH*`; `code` e2e `search` check + `docs/screenshots/code-search-1280x720.png` |
| PD2-W1 | AM6 autonomy limits | DONE | `autonomy_max_parallel` 1–4 / `autonomy_daily_cap` 1–999 settings, durable 0600 `autonomy_limits.json` local-day ledger, worker/daily cap checks in auto-dispatch + RUN NOW/DISPATCH NEXT, one toast/log `limits stop:`, `autonomy limits` CLI, status `limits:` + `BLOCKED:`, VISUAL LIMITS card; `autonomy` e2e cap stop/resume |
| PD2-W2 | DP-B2 safe CODE file editing | DONE | `code::load_edit`/`save_edit`/`create_file` (200 KiB UTF-8 regular files, exact snapshot, external-change refusal, atomic writes, safe paths), FILES EDIT/editor/RELOAD DISK/NEW FILE UI, 4 tests, `code` e2e edit check + screenshot |
| PD2-W3 | DP-B3 CONFIG shortcut remapping | DONE | `src/keymap.rs` (0600 `keymap.json`, canonical keys, sanitize, conflict checks), `actions::effective_key*`/shortcut rows, CONFIG REMAP/RESET/RESET ALL capture UI, 6 tests, `ui` e2e remap + conflict checks |
| PD2-W4 | DP-B4 DECK launcher polish | DONE | `workbench::ProjectBadge`/`recent_projects`/`chat_project_folder`, DECK RECENT PROJECTS with branch + WT badge + CODE, CODE buttons on pinned/recent chats and VISUAL cards, 8 workbench tests, `workbench` e2e launcher screenshot |
| GT-W1 | AM-B1 + DP-B5 goal templates | DONE | `src/goal_templates.rs` (0600 `goal_templates.json`, max 50, 12 tasks x 120 chars, redact-before-limits, atomic), `goal template list|save|rm` CLI (works app closed), `/ctl/goal-templates`, `autonomy goal --template` + `/ctl/autonomy`, `build create --template` + `/ctl/build-create`, pending `stage:"build"` tasks chained after the plan task with `goal-template:<id>:<build>:<n>` source, VISUAL + CODE `GOAL TEMPLATES` rows listing all templates, stale-selection clear; 7 unit tests; `autonomy` + `code` e2e; single audit fixes applied |
| PO-W1 | AM-B2 autonomy notifications | DONE | `EventKind::Autonomy` + `EventTarget::visual()`, `Settings.notify_autonomy` (default true), CONFIG `notify-autonomy` switch, generic `autonomy_notice` (no task titles) for cap stops and newly NEEDS YOU tasks, bell click opens VISUAL, lazily armed on the first active tick (autonomy or night) and cleared when both are off; unit + `autonomy` / `autonomy-mode` e2e (`[autonomy] notify:` log lines) |
| PO-W2 | AM-B3 adaptive brain sleep | DONE | `BrainTickState` (verifying/active/quiet), `board_tick_state`, `adaptive_interval_ms` (quiet 4x base capped 4 h, verifying half base floor 100 ms), gap used when queueing away ticks and after user instructions, new active work pulls a quiet gap forward, `tick_state`/`tick_gap_ms` in brain status JSON and `tick gap: Ns (state)` in CLI; unit + `brain` e2e check; quota stop unchanged |
| PO-W3 | AM-B4 board filters and history | DONE | `BoardFilter` + `filter_board_view`, filtered snapshot with filter echo, `/ctl/task-board` `project`/`build`/`history`, `task board [--json] [--project P] [--build ID] [--history]` with missing-value errors, `ReportSummary`/`report_history` from `<home>/builds/*.md` (head-only regular files, directory-mtime cache, finished statuses older than 24 h, newest first), VISUAL filter chips + `OLDER REPORTS · 24H+` row; unit + `autonomy` e2e `board-filter`; report cache test |
| NX-W1 | Remote-aware adaptive brain sleep | DONE | `board_tick_state_merged(local, remote)` in `src/brain.rs` classifies local tasks + cached remote tasks (verifying wins, pending/claimed active, done/failed quiet); `brain_board_tick_state` feeds `brain_adaptive_gap`, quiet-gap pull-in, and brain status `tick_state`/`tick_gap_ms`; `autonomy::load_remote_file` now uses `TextCache` (skips JSON parse while bytes are unchanged, still re-reads file text); unit test covers remote pending/claimed/verifying and quiet; quota stop unchanged |
| NX-W2 | `/ctl/task-board` route + combined filter coverage | DONE | `handle_task_board_http` helper used by the POST route (default/filter/history/invalid types/malformed JSON), control test `task_board_http_route_filters_projects_builds_and_old_history` checks project/build/combined/history and old reports; `autonomy` e2e adds combined `--project e2e --build b-none` and `--build old-build --history` checks |
| NX-W3 | VISUAL filter/history UI verification | DONE | `autonomy-mode` seeds an old e2e report, clicks P · E2E, takes/views 1280x720 `visual.png` (FILTER chips + OLDER REPORTS pill), then pointer-clicks ALL, B · OLD-SHIP, ALL, P · E2E, CLEAR FILTER and checks `[autonomy] board filter:` log lines; `autonomy_board_filter_set` logs one-line sanitized filter state |
| NX-W4 | Docs consistency sweep + tasklist update | DONE | TASKS.md new NX wave/rows/evidence, AUTONOMY-ROADMAP AM-B2–B4/NX notes, AUTONOMY.md remote-aware ticks and tested UI, PROJECT-CONTEXT current state/verified/unverified/source map, README/CHANGELOG/AGENTS counts and feature notes, ROADMAP-1.0 R5 gate, WORKBENCH-ROADMAP status, DESKTOP-PARITY footer; stale backlog links fixed |
| PD4-W1 | LAN mesh note sync + remote worker dispatch | DONE | `agent_mesh::messages_for` excludes only own-PC posts (remote same-alias notes visible); `POST /ctl/mesh-send` stores + best-effort signed `/bus` pushes to paired peers; `buffdeck-msg mesh send` uses the app endpoint with local fallback; `mesh sync [<peer>]`; app tick runs the existing 4 s peer bus sync; `RP` signed `POST /worker-send` requires agent/control trust (messages 403), 20/min per peer, uses `worker_queue::enqueue` so Freebuff/Desktop/Reserved refusal, text cleaning/redaction and caps hold; `POST /ctl/worker-send` + `worker send --pc <peer> <target> <text>` (needs local app, never falls back local); audit log without prompt text; unit tests in agent_mesh/control/worker_queue; `link` e2e mesh A->B, remote same-alias, own hidden, `mesh sync`, remote worker job delivered by LINK-B fake Kilo, unsigned `/worker-send` 403 |
| PD4-W2 | CODE PREVIEW `OPEN IN BROWSER` + HTTPS loopback | DONE | `preview::validate_browser_url` accepts loopback http/https only with strict checks; `browser_open_command`/`open_in_browser` spawns the system opener with null stdio and reaps the child on a background thread (Linux `xdg-open`, macOS `open`, Windows `rundll32.exe url.dll,FileProtocolHandler`; `BUFFDECK_PREVIEW_BROWSER` test override); `ok=true` means the process spawned (later exit status not checked); readable preview stays HTTP-only text and points HTTPS users to OPEN IN BROWSER; CODE button `code-preview-open`, `Sent to your browser` note row, updated hints; 10 preview unit tests (6 DP6 + 4 browser handoff); `code` e2e clicks OPEN IN BROWSER for an HTTP page and an HTTPS loopback URL with a temp fake browser, checks logs + browser arg, screenshot viewed; no embedded webview, real browser launch tested only via fake program on Linux/WSL |
| PD4-W3 | WB8b provider spike harness + dated notes | DONE (harness); live checks blocked | `scripts/provider-spikes.sh` checks documented binary candidates in fresh temp homes, runs only `--version` under `timeout 10s env -i` (current PATH/LANG, `TERM=dumb`, temp HOME/XDG/TMPDIR), strips ANSI/control bytes from output, records missing CLIs and NOT RUN live status, supports `--out`/`--date`/`--force`, refuses overwrite and bad dates; `docs/spikes/2026-12-19-provider-spikes.md` generated (WSL: opencode 1.19.6, kilo 7.10.0 found; antigravity/junie/hermes missing; Freebuff binary found but `node` missing); manual steps + ignored `studio::tests::live_review` command documented; harness makes no network calls and reads no real home, but `--version` is not sandboxed |
| PD5-W1 | Remote worker admin + mesh offline outbox | DONE | signed `POST /worker-list` and `/worker-cancel` (agent/control trust, `messages` 403, separate 30/min per-peer limiter, newest 20 jobs, 200-char text previews, audit without prompt text); `/ctl/worker-list` + `/ctl/worker-cancel` optional `peer` proxy preserving 403/429; `worker status [--pc]` and `worker cancel [--pc] <id>` (pending only, local behavior unchanged); `mesh-outbox.json` (0600 atomic, max 100, dedupe, corrupt quarantine) queues sender-closed `mesh send`, flushes before bus pull (4 s tick + `mesh sync`), removes only after all paired peers accept; unit tests; `link` e2e checks remote status/cancel, unsigned 403s, offline queue + restart flush + clear |
| PD5-W2 | 420x800 WORKBENCH hover cards | DONE | shared `wb_hover_card_el`, narrow `wb-nproj-*` chips use `on_hover`, `main_col` relative overlay at top 96 left/right 8 (wide top 146 unchanged), select/leave clears; `workbench` e2e narrow vptr extents, alpha-app chip hover log/clear log, viewed `hover-420x800.png` copied to `docs/screenshots/workbench-hover-420x800.png`; narrow project chip checked only, session rows/per-slot tooltips untested |
| PD4-W4 | WORKBENCH hover cards (GPUI `on_hover`) | DONE | `workbench::HoverCard` + `project_hover_card`/`session_hover_card` + stable keys and unit test; project rows (`wb-proj-*`) and working/settled rows (`wb-work-*`/`wb-settled-*`) use `on_hover(cx.listener(...))`; `wb-hover-card` overlay near top of sidebar shows title, full path/project, `W n · S n`, `STATUS`, and `branch · age · computer`; stale hover cleared on select/filter; `[workbench] hover: <kind> · <title>` and `hover: clear` log lines; `workbench` e2e moves the real pointer over a project row, views 1280x720 `hover.png`, checks working-row hover log and clear after moving away; selected-project details line unchanged |
| WB-B1 | Future ChatGPT/Codex slot | BACKLOG | Blocked until user explicitly enables later |

## Decision log (locked 2026-12-18)

| ID | Decision | Status | Basis |
| --- | --- | --- | --- |
| D1 | **8-slot ceiling:** Freebuff CLI, Freebuff Desktop, OpenCode, Kilo, Antigravity, Junie Lite, Local/BYOK, one reserved disabled slot | DONE | User lineup |
| D2 | **Freebuff hard cap:** 1 CLI + 1 Desktop per PC on every plan; no second Desktop; every other provider max 1 slot per PC | DONE | Updated by latest user request; `more_accounts`/paid uplift ignored |
| D3 | **Fair-use gate:** warning + required checkbox before Freebuff sign-in/launch; no bypass; never edit Desktop files | DONE | Terms safety |
| D4 | **Provider lineup:** OpenCode, Kilo, Antigravity, Junie Lite (GPT-6 Luna), Local/BYOK; no Qwen Code, consumer Gemini CLI, or OmniRush free slots | DONE | Research |
| D5 | **No rule-breaking providers:** exclude ended free tiers and wrappers-banned terms | DONE | Research |
| D6 | **ChatGPT:** plan only; no slot, login, network, credential read, or plan usage | DONE | docs/CONNECT-CHATGPT.md |
| D7 | **Hermes:** trial helper only for non-Freebuff ACP providers (OpenCode/Kilo), disabled by default; never Freebuff | DONE (helper) | Research caveat; spike pending |
| D8 | **Workbench:** default WORKBENCH screen with grouped left sidebar + Chat/Code switch + main pane; keep DECK | DONE | User layout |
| D9 | **Sidebar groups:** project folders with counts; Working/Settled groups, collapse/expand, selected-project details, Map/Search, New chat | DONE | `workbench.rs` grouping + `views_workbench.rs` sidebar; tests + `workbench` e2e screenshots |
| D10 | **Heavy roles:** provider + model preference per role; live model shown; no single hard-coded volatile model | DONE | `model_preference` + role targets |
| D11 | **Tracking:** TASKS.md + board files + project context + decision log + update ritual | DONE | This pass adds AGENTS.md and PROJECT-CONTEXT.md |
| D12 | **Freebuff automation:** all automatic sends blocked by default; manual human-started prompts only | UPDATED by D15 | Latest user request allows explicit opt-in risk acceptance |
| D13 | **1 CLI + 1 Desktop simultaneous:** allowed at hard cap, shows a warning, **not the default workflow**; Desktop monitor off by default; **2 Desktop NEVER** | DONE | `freebuff_account_warning`, `SIMULTANEOUS_WARNING`, `TWO_DESKTOP_WARNING`, cap tests |
| D14 | **Night/away limit:** maximum **6 hours**, overnight only | DONE | `NIGHT_MAX_MS = 6h` in `src/night.rs` |
| D15 | **Freebuff automation opt-in:** requires `freebuff_ack` AND `freebuff_automation_ack`; otherwise `auto_dispatch=false` and away/night/queue/injection blocked | DONE | `config.rs` sanitize + guards in `brain.rs`/`autonomy.rs`/`night.rs`/`app.rs`; default false |
| D16 | **Agent mesh:** zero-token passive notes on shared bus (`agent.<alias>`, `agent.all`), per-agent cursors, CLI works without app; no Freebuff prompt injection; Desktop cannot send/receive; LAN push/pull when app runs (`mesh send` via `/ctl/mesh-send`, `mesh sync`, 4 s tick sync) | DONE (LAN sync via PD4-W1; sender-closed local fallback) | `agent_mesh.rs`, `msg_cli.rs`, `control.rs`; unit tests; `link` e2e mesh A->B/sync/remote worker |
| D17 | **Durable drafts:** autosave every prompt/notes input atomically with backup + flush journal; recover at startup; clear only after successful send | DONE | `drafts.rs`, `app.rs`, `views_chat.rs`, `views_workbench.rs`; tests |
| D18 | **Astra 6.3 context:** keep roadmap, kanban, decisions, and architecture in-repo and update them every cycle | ONGOING | AGENTS.md, PROJECT-CONTEXT.md, TASKS.md, WORKBENCH-ROADMAP.md |
| D19 | **Hosted Studio:** hosted zero-price Studio (Kilo AI Gateway / AI Horde); fixed endpoints, zero-price check before each prompt, no user keys, no shell, no automatic tool calls, no computer use. Default-pane part and the Free-only guard are UPDATED by D20: Studio is the ASK helper only since WB11. | UPDATED by D20 | `src/studio.rs`, `src/studio/builds.rs`, `src/views_studio.rs`, `hosted/providers.mjs` |
| D20 | **Freebuff center workflow (user direction 2026-12-19):** Freebuff is the center of BuffDeck until the user finds another AI that can really use the computer (the hosted agents do not do the trick). WORKBENCH default Chat pane is the Freebuff center; hosted Studio opens only under ASK as a text-only helper (no computer use); the Free-only PTY guard is removed so the real Freebuff CLI and provider CLIs launch again. Do not put hosted chat back as the default pane, and do not treat a hosted agent as a computer-use agent, without a new user request. | DONE (this wave) | User message 2026-12-19; `wb_freebuff_panel`, `wb_ui.hosted_open`, sidebar `wb-freebuff`, `pty_session.rs` guard removed |
| D21 | **iPhone support:** SSH forced command `buffdeck-msg phone` (`help`, `status`, `send`, `cancel`, `handoff`) plus `scripts/iphone-ssh-setup.sh` (one restricted key), `docs/IPHONE.md`, and Home Screen support for `hosted/`. `send` targets stay non-Freebuff worker slots; `handoff` saves a computer-use request for Freebuff; Freebuff tabs stay manual on the PC. | DONE (this wave) | User message 2026-12-19; `phone` and `studio` e2e suites |
| D22 | **Computer-use handoffs (user direction 2026-12-19):** the user wants one place to manage everything and either one good computer-use alternative or delegation back to Freebuff. Hosted helpers (**Hand to Freebuff** on replies), provider terminals (`buffdeck-msg handoff send`), and the iPhone (`handoff <text>`) save computer-use requests in a durable local queue (`src/handoff.rs`, `handoffs.json`); the Freebuff center lists them and **Use in Freebuff** loads the text into the Freebuff chat composer (VISUAL → CHAT) for the human to press Enter; tabs stay human-started. `docs/COMPUTER-USE.md` records the alternatives (Open Interpreter = best next candidate; none wired yet). | DONE (this wave) | User message 2026-12-19; `handoff` unit tests; `phone`/`studio` e2e suites |

## User requirements recorded (2026-12-18, latest pass)

- Run the app on many agents, not just Freebuff; make communication between
  agents flawless, seamless, mostly hidden, never overwhelming, blazing fast,
  easy to use.
- Be careful about ban risk: away only for 6 hours at night, do not push luck,
  but keep power.
- Communication must be simple, cost-effective (zero-token/passive), efficient,
  modern, and have no chance of a ban.
- Extract small headaches away from the user.
- Keep detailed roadmap/kanban/context records in the repo and update them
  often, including for a future Astra 6.3 UI pass; commit and push fully and
  often, and at the end.
- 1 Freebuff Desktop + 1 Freebuff CLI logged in simultaneously must warn and
  not be the default workflow; 2 Freebuff Desktop accounts: NEVER.
- A 1000+ word prompt was lost: make sure it can never happen again.
- (2026-12-19) "Get iPhone support working." Done in WB11: forced-command
  SSH key, setup script, guide, Home Screen web workbench.
- (2026-12-19) "Make my Freebuff the center workflow until we can find another
  AI that can actually use computer-use skills — these don't seem to do the
  trick. Keep that in mind." Recorded as D20: Freebuff is the center; hosted
  agents are text-only helpers.
- (2026-12-19) "I need to have a good workflow that I can manage everything in
  one place. I can currently get by with just Freebuff if we can get just one
  good alternative that can use computer-use. Otherwise we'll just have to have
  it delegate back to Freebuff to use computer use." Recorded as D22: the
  handoff queue is the one place; `docs/COMPUTER-USE.md` lists alternatives.

## Risk register (top items)

| Risk | Owner | Mitigation | Status |
| --- | --- | --- | --- |
| Freebuff terms violation / account suspension (extra accounts, wrappers, automation) | WB2, WB6.6, WB7 | Hard 1 CLI + 1 Desktop; fair-use ack; automatic sends off unless double opt-in; passive human-started PTY; honest host caveat | DONE in code |
| Desktop sign-ins exceed cap outside the app | WB2, WB3 | Read-only count; CAP EXCEEDED; block launch/promote; user signs out in Desktop; never edit files | DONE |
| Prompt loss (long prompts, crash, failed send) | drafts | Atomic drafts.json + `.bak` + flushed journal; clear only after success; tests | DONE |
| Agent comms spam/overwhelm or accidental Freebuff injection | mesh | Bus notes only; own notes excluded; cursors prevent replay; no Freebuff injection; CLI passive | DONE |
| Free tiers/terms change (Antigravity, Junie Lite, Kilo, OpenCode roster) | WB6.1–6.4/WB8 | Adapters have warnings; `scripts/provider-spikes.sh` checks local binaries/versions in temp homes; live login/quota/terms verification still needed (WB8b notes date 2026-12-19); model roles not hard-coded | OPEN (harness DONE; live checks blocked) |
| Hermes ACP trial fails or adds risk | WB6.7/WB8 | Disabled by default; non-Freebuff ACP only; harness records Hermes missing in this environment; live capability spike not run | OPEN (harness only) |
| Legacy e2e suites assume 2+ CLI accounts and 10 h night | WB8 | Migrated to 1 signed-in CLI account / 6 h night; `./scripts/e2e.sh all` passes 30/30 in headless sway (WSL Ubuntu 24.04, 2026-12-19) | CLOSED |
| Hosted free endpoints change price, rate limit, or logging | WB10 | Fixed public endpoints, zero-price catalog check before each prompt, model identity check on the reply, 150 s timeout, no keys, data-use warning in UI; ignored live review test documented in `docs/spikes/2026-12-19-provider-spikes.md` (NOT RUN) | OPEN (re-verify live) |
| Hosted helper has no computer use; hosted chat becomes the default again | WB11 | Freebuff is the center workflow (D20): default Chat pane is the Freebuff center, Studio opens only under ASK, Free-only guard removed so real CLIs launch; revisit only when the user names another computer-use-capable agent | BY USER DIRECTION (2026-12-19) |
| No computer-use alternative is wired; other agents need the desktop | WB12 | Handoff queue to Freebuff in the Freebuff center (`Use in Freebuff` → chat composer, human presses Enter); `docs/COMPUTER-USE.md` lists alternatives and the live-test rule before Open Interpreter could take slot 7 | MITIGATED (2026-12-19) |
| iPhone SSH key too broad or leaked | WB11 | Setup script installs one key with `command="…buffdeck-msg phone",restrict`; the helper accepts only help/status/send/cancel as data; status never shows prompt text; LAN-only SSH advice in `docs/IPHONE.md` | MITIGATED |
| UI overwhelm / unviewed Workbench rendering | WB5/WB8 | 1280×720 and 420×800 WORKBENCH screenshots were taken and inspected via headless sway + grim; narrow clipping fixed; selected-project details line (`branch · age · computer`) and `MESH n` unread pill added (RD-W4); PD4-W4 adds real `wb-hover-card` hover details for project and session rows (1280×720 `hover.png` viewed; 420×800 hover not tested) | CLOSED for WORKBENCH basics; hover covered on wide layout |
| PLAN mode is a rule-based guard, not a sandbox; prompts queued in PLAN keep the prefix after a switch to BUILD; the DECK queue composer is paused in PLAN | DP8 | The composer, DECK MESSAGE box, and queue drain prefix prompts with the chat's current PLAN mode and the control gate blocks build/task writes; a closed chat drops its PLAN mode, the gate follows the visible chat (off when no chat or another screen is shown), and chats start in BUILD; the UI states the CLI agent is not sandboxed | KNOWN LIMIT (2026-12-19) |
| Auto-recovery could loop or burn tries/limits | AM7 | One recovery per task and build per day (`recovery.json`, 0600, atomic, capped); when the cap holds the task and build stay `failed`; a failed reopen releases its reservation and a corrupt file is quarantined; manual RETRY is unchanged; recovery writes a memory note | DONE |
| Embedded shell runs with user permissions; extra idle shells | DP11 | Tab says shells run as the user, not in a sandbox; max 4 live shells, least recently used unattached closes first; shells stop on app shutdown and workspace clear | DONE |
| Future ChatGPT plan accidentally consumes usage | WB-B1 | No slot now; plan-only doc; explicit user enable later | Deferred |
| Away/night/brain auto-dispatch reaches enabled provider workers while Freebuff stays ack-gated | WB9 follow-up (DONE 2026-12-19) | `worker_queue::pick_auto_worker` chooses an idle enabled Heavy/Support provider slot; `tick_auto_dispatch`, `brain_set_away`, `autonomy_enable`, `night_set`, and `tick_brain` route ready tasks there when Freebuff automation is off or no idle signed-in worker exists; explicit `task dispatch --to <alias|heavy|support>` refuses busy aliases; provider tasks stay busy while their PTY is alive; Freebuff brain loop is skipped while blocked. Unit tests + `providers` e2e (`worker-away` Kilo, `worker-night` OpenCode, acks off, no Freebuff start) and `autonomy-mode` pass; PD4-W1 adds remote worker dispatch (`worker send --pc` / `/worker-send`) and LAN mesh sync; live provider CLIs remain unverified | DONE (routing + LAN dispatch), OPEN (live provider checks) |
| Remote worker dispatch or mesh notes could be abused or leak across PCs | WB9 follow-up / PD4-W1 / PD5 | Mesh notes use passive bus events + signed `/bus` push/pull with existing peer trust; `/worker-send` is signed, requires agent/control trust (`messages` is 403), limited to 20 requests per peer per minute, runs through `worker_queue::enqueue` (Freebuff/Desktop/Reserved refusal, redaction, 8 KB one-line, 32 pending cap), logs peer/target/job id only. `/worker-list` and `/worker-cancel` are signed, require agent/control trust, share a separate 30/min per-peer admin limit, bound output to the newest 20 jobs with 200-char text previews, and audit without prompt text. Sender-app-closed mesh notes wait in the 0600 `mesh-outbox.json` (max 100, dedupe) and flush only when all paired peers accept them | DONE (remote admin + offline outbox); remote queue is still per-PC (no replication), cancel applies to pending jobs only, and offline flush needs at least one paired peer with both apps available |
| Unread mesh notes are easy to miss | RD-W4 | Sidebar FREEBUFF row and Freebuff center header show a violet `MESH n` pill when the local `freebuff` alias has unread notes; `unread_count` peeks only (no cursor move) and `wb_poll` refreshes it at most every 2 s; local alias only | DONE (local) |

## Backlog / next cards

- **WB8a (DONE 2026-12-19):** legacy e2e suites migrated to the 1 CLI + 1
  Desktop hard cap, 6 h night, `DEV_START=none`, debounced `ui_state` waits,
  new rail/dialog/button coordinates, and brain-vs-worker reality. Evidence:
  `./scripts/e2e.sh all` = "all 30 suites passed in 317.6s" in WSL Ubuntu 24.04
  headless sway; `coord` owner race fixed in `control.rs`
  (`local_actor_label` falls back to the saved machine name before routes sync).
- **WB10 (DONE 2026-12-19):** hosted Studio workbench (`src/studio.rs`,
  `views_studio.rs`, `studio/builds.rs`), `buffdeck-msg ask-free`, `phone`
  forced command, `hosted/` browser workbench + Node tests, Free-only PTY
  guard, NEON palette refresh, CODE preview "Add to draft". Evidence: 473 + 10
  unit tests, 2 Node tests, `studio`/`phone` e2e suites, refreshed `workbench`/`studio`/`providers`
  screenshots in `docs/screenshots/`. Studio is now the ASK helper only and the
  Free-only guard is removed (WB11).
- **WB11 (DONE 2026-12-19):** Freebuff center workflow + iPhone support.
  WORKBENCH default Chat pane is the Freebuff center (`wb_freebuff_panel`:
  state card, Open Freebuff CLI, open Freebuff tabs, Ask hosted helper); a
  `wb-freebuff` sidebar block launches Freebuff; PROVIDERS rows focus provider
  PTYs; hosted Studio opens only under ASK (`wb_ui.hosted_open`) with a
  "HELPER · NO COMPUTER USE" label and a Freebuff back button. Removed the
  Free-only PTY guard (`check_provider_binary`) so real Freebuff CLI and
  provider CLIs launch again. iPhone: `buffdeck-msg phone` adds `help`;
  `scripts/iphone-ssh-setup.sh` (`--print`, `--key`, `--uninstall`);
  `docs/IPHONE.md`; `hosted/` web manifest, apple-touch-icon, 192/512 icons,
  safe-area CSS. `BUFFDECK_DEV_WB_ASK=1` dev hook renders the helper pane.
  Evidence: 473 + 10 unit tests, 2 Node tests; `phone` and `studio` e2e suites
  (`studio` includes real pointer clicks Ask hosted helper ↔ Freebuff at
  1280×720); `./scripts/e2e.sh all` = "all 30 suites passed in 321.4s" (WSL
  Ubuntu 24.04, headless sway, 2026-12-19); screenshots
  `docs/screenshots/freebuff-wide.png`, `freebuff-narrow.png`, refreshed
  `studio-wide.png`, `studio-narrow.png`, `workbench-1280x720.png`,
  `workbench-420x800.png`.
- **WB12 (DONE 2026-12-19):** computer-use handoffs for Freebuff + alternatives
  record. `src/handoff.rs` durable queue (`handoffs.json`, 0600, lock, 8,000
  chars, line breaks kept, secrets redacted, 32 open, corrupt quarantine);
  `buffdeck-msg handoff send [--from NAME]|status|done <id>|cancel <id>|clear`;
  phone `handoff <text>` (+ `N handoffs for Freebuff` in `status`, help text);
  **Hand to Freebuff** button on ASK replies; Freebuff center **HANDOFFS ·
  FOR FREEBUFF** rows with **Use in Freebuff** (opens VISUAL → CHAT, loads
  the chat composer, marks `loaded`), **Done**, **Cancel**; header pills
  (handoffs, provider jobs); sidebar count; `BUFFDECK_DEV_HANDOFF=<id>` dev
  hook; `docs/COMPUTER-USE.md`. Evidence: 479 + 10 unit tests (6 handoff),
  `phone` and `studio` e2e suites (studio also checks the seeded handoff
  render and the handoff → loaded tab 0 → chat draft → VISUAL CHAT screenshot
  flow), `./scripts/e2e.sh all` = `all 30 suites passed in 319.1s`; screenshots
  `docs/screenshots/freebuff-wide.png`, `freebuff-narrow.png`,
  `handoff-chat.png`.
- **PD wave (DONE 2026-12-19, parallel delivery):** four file-disjoint cards
  cut from this task list and run together, contracts fixed first, then one
  combined check pass (489 + 10 unit tests, `all 30 suites passed in 326.7s`, plus the audit fixes below):
  - **PD-W1 (WB9 follow-up):** parallel provider-worker delivery.
    `worker_queue::plan_tick` gives at most one job per ready slot per tick in
    queue order (unit test covers two slots in one tick, same-slot hold, busy
    slot skip, bad target skip); `deliver_worker_jobs` auto-launches every
    stopped enabled non-Freebuff slot with a pending job in the same tick (once
    per slot) and types one job per ready slot in parallel while keeping the
    1.5 s startup grace, 1.8 s per-slot pacing, `begin_send`-before-typing, and
    the Freebuff/Desktop/Reserved refusals. `providers` e2e passes.
  - **PD-W2 (AM8):** autonomy digest. `AppView::write_autonomy_digest` writes
    `<home>/brain/AUTONOMY.md` on STOP (`autonomy_disable`) and when away/night/
    brain end clears an active mode (`autonomy_mark_off`); content = mode,
    runs, last action, board counts, blockers, next step (no task titles or
    prompt text, capped 60 lines / 8,000 chars). `autonomy status` prints
    `digest: <path>` (`none yet`); the card shows `DIGEST: <path>`. 2 new unit
    tests; `autonomy-mode` e2e checks the file and status line.
  - **PD-W3 (DP10):** MCP server manager. `src/mcp.rs` reads project
    `.agents/mcp.json` (`mcpServers` or `servers`) and user `<home>/mcp.json`,
    shows env variable names only (never values), adds/removes one project
    server with path-scope and symlink guards and atomic writes, never touches
    the user file or starts a server. CODE gains the **MCP** tab
    (`code-tab-mcp`, `render_code_mcp`) with the trust note, project/user rows,
    and confirmed ADD/REMOVE (`mcpname`/`mcpcmd` inputs; `INPUT_IDS` is 66).
    7 unit tests; the panel was viewed in the `code` screenshots and the `code`
    e2e clicks the MCP tab, ADD SERVER twice, and REMOVE twice against a temp
    repo, checking `.agents/mcp.json` after each step (one click only arms).
  - **PD-W4 (DP12):** packaging. `scripts/package.sh` builds
    `buffdeck-<version>-x86_64-linux.tar.gz` (+ `.sha256`), an optional
    `dpkg-deb` `.deb` (`--deb`), and a Windows zip from a supplied `.exe`; no
    downloads, signing, or publishing. `docs/PACKAGING.md`, README install /
    platform sections, CI Linux + Windows package jobs (artifacts only, 14-day
    retention), and `release.yml` archive staging use it (archive name is now
    versioned). Dry-run in WSL: tar/deb/zip listed, install from the extracted
    tar printed `buffdeck 1.0.0`, workflows parsed with `yaml.safe_load`.
    Workflows never ran on GitHub; no real Windows build or macOS app.
- **RD wave (DONE 2026-12-19, parallel delivery, "Ultra effort"):** four
  file-disjoint cards run together with one combined check pass (506 + 10 unit
  tests, `all 30 suites passed in 338.2s`, plus audit fixes):
  - **RD-W1 (AM7):** auto-recovery reviewer. `<home>/recovery.json` (0600,
    atomic, capped) with `recovery_path`, `recovery_allowed`,
    `reserve_recovery(keys, now)`, and `recover_failed_task(task, now, reason)`
    (writes a `recovery` memory note); `Task` gains `recovered_at` and
    `recoveries`; `autopilot::reopen_recovered(id, now)` resets tries;
    `verify_fail` calls it at `MAX_TASK_TRIES`; `try_recover_failed_build`
    runs after every failed finalize for `build:<id>` and each `task:<id>` and
    reactivates the build; the stale-lease reclaim in `brain.rs` recovers too.
    The board shows a **RECOVERED** pill and cap hint; manual RETRY is
    unchanged. A failed reopen calls `release_recovery` so the pass is not burned, and a
    corrupt `recovery.json` is quarantined. Unit tests in `autopilot` (10),
    `autonomy` (8), `build` (11);
    `build` e2e claims a failing verify task three times (`pending`, one note),
    claims it three more times (`failed`, note count still 1, cap held).
  - **RD-W2 (DP8):** PLAN/BUILD guard. `src/plan.rs`: `PlanMode {Build, Plan}`,
    `PlanUi` per chat tab (`mode`/`set_mode`), `wrap_prompt` (idempotent
    `[PLAN MODE - READ-ONLY: ...]` prefix), `PLAN_BLOCK_MESSAGE`,
    `PLAN_NOTICE`; VISUAL CHAT composer MODE row (`plan-mode-plan`,
    `plan-mode-build`), PLAN pill/notice, `SEND PLAN`/`QUEUE PLAN` labels, PLAN
    badge in chat; DECK shows PLAN and pauses its queue composer; atomic
    `control::plan_block`/`set_plan_block`/`plan_gate` blocks build
    create/set/step, a2a build, build-task add/claim/reopen/remove/done/fail,
    and task next/dispatch; plain tasks and lists still work. Tests: plan 3,
    control 40, views_chat 1. `ui` e2e clicks PLAN (151, 614), checks a
    refused `build create` and the wrapped prompt in the fake turn log, then
    clicks BUILD (219, 591 after the notice grows the composer) and checks the
    build is allowed. The DECK MESSAGE box and the queue drain use the chat's current PLAN mode
    at send time (idempotent prefix), so prompts queued in BUILD (including
    `/ctl/queue` entries) are wrapped when sent during PLAN. Closing a chat
    clears its PLAN mode; `refresh_plan_gate` follows the visible chat (DECK
    active chat or shown VISUAL CHAT) and unlocks it when no chat or another
    screen is shown; `render_chat_mode` unlocks the gate on the empty state.
    **Limit:** the DECK queue composer pauses in PLAN, prompts queued in PLAN
    keep their prefix after switching to BUILD, and the guard is rule-based,
    not a sandbox.
  - **RD-W3 (DP11):** embedded shell terminal. `src/views_terminal.rs`:
    `ShellTab`, `ShellTabs` (cap 4, LRU eviction of unattached shells, close
    and drain), `TermView` (visible text, scroll, keys); `pty_session.rs`:
    `pick_shell`, `user_shell`, `shell_args`, `PtySession::spawn_shell`; CODE
    gains **TERMINAL** as its last tab after MCP with shell chips, `+ NEW
    SHELL`, `COPY`, `CLOSE`, ended state, and the no-sandbox note; shells stop
    on app shutdown and workspace clear. `BUFFDECK_DEV_CODE_TERM=1` and
    `BUFFDECK_DEV_CODE_TERM_CMD` drive the e2e shell; `[term]` app-log lines
    record the shell pid, exit code, and evidence. `code` e2e clicks TERMINAL
    (485, 250) and runs `printf 'shell-ok\n'; exit`, checking
    `dev shell evidence: exit=Some(0) saw_shell_ok=true` and the screen text.
    Wheel/PageUp scrolling uses the same direction as the DECK terminal
    (`scroll_offset_after`, unit-tested), PageUp/PageDown signs match it, and
    selecting or reusing a shell resets its PTY size to the stored grid
    (`code_term_sync_size`); `encode_key` has a unit test for control keys,
    navigation, modifiers, and UTF-8 text.
    **Limit:** typing with synthetic keys and live 5-shell LRU in the UI were
    not exercised by e2e.
  - **RD-W4 (WB9 polish):** `workbench.rs`: `ProjectDetails`, `parse_git_head`,
    `git_branch`, `compact_age`, `project_details` (`branch · age · computer`
    under the selected project); `agent_mesh::unread_count(alias)` (peek, no
    cursor move); `WorkbenchUi.mesh_unread` refreshed at most every 2 s by
    `wb_poll`; violet `MESH n` pill in the sidebar FREEBUFF row and Freebuff
    center header when n > 0. Project details are computed in `wb_poll` on
    selection change and at most every 2 s, cached in `WorkbenchUi.details`
    (no file reads in the sidebar render path). `workbench` e2e seeds `.git/HEAD` and a mesh
    note; screenshots viewed (`wb-main · now · WB-PC`, `MESH 1`). Hover
    tooltips were not rendered at RD time; PD4-W4 added real GPUI `on_hover`
    hover cards later.
  - **Audit hardening (after one audit pass):** PLAN wraps at send time for
    DECK MESSAGE and queue drain (idempotent), closing a chat clears PLAN and
    refreshes the gate, the empty CHAT view unlocks the gate; terminal wheel
    direction matches DECK and is unit-tested (`scroll_offset_after`),
    PageUp/PageDown signs fixed, PTY size resynced on shell select/reuse,
    `encode_key` unit test added; failed recovery reopens release the reserved
    pass (`release_recovery`), corrupt `recovery.json` is quarantined; project
    details computed in `wb_poll` (selection change, then every 2 s) and
    cached in `WorkbenchUi.details`; `docs/BUILD-LOOP.md` verify step covers
    the recovery pass.
- **PF wave (DONE 2026-12-19, parallel delivery, "continue and polish tasks"):**
  three file-disjoint cards run together with one combined check pass (519 + 10
  unit tests, `all 30 suites passed in 337.4s`, plus audit fixes):
  - **PF-W1 (AM5):** scheduled autonomy hours. Settings
    `autonomy_schedule_start` / `autonomy_schedule_end` (empty = off);
    `ScheduledAutonomy`, `scheduled_autonomy_action`, `AutonomyScheduleInfo` /
    `autonomy_schedule_info` in `src/autonomy.rs` (overnight windows supported,
    end-exclusive, `Stop` only for a schedule-owned run); `autonomy_schedule_tick`
    runs from `night_tick` at most once a minute, needs a signed-in eligible
    brain account (`autonomy_ready` + `brain_auto_candidate`), sets
    `autonomy_sched_owned`, and logs/toasts start and stop; status JSON adds
    `schedule_on/start/end/in_window/next/next_at/owned`; `POST /ctl/autonomy`
    accepts `{"action":"schedule","start":"22:00","end":"07:00"}`
    (both fields empty/off clears; missing fields or invalid pairs refused);
    `buffdeck-msg autonomy schedule HH:MM HH:MM` and `schedule off` (a bare
    `schedule` prints the usage error instead of clearing); `autonomy status` prints
    `  schedule: 22:00 → 07:00 · outside window · next: start at 22:00` (or
    `  schedule: off`); the VISUAL card shows a `SCHEDULE …` line and a
    `SCHEDULED` pill. Any manual off inside a window (STOP, brain/away/night
    off, brain chat close) suppresses the schedule until the window ends
    (`autonomy_sched_suppressed`); status shows `next: none` while suppressed
    and `stop at now` for an overdue schedule-owned run; clearing the schedule
    never stops a running mode; login and pairing are untouched. New tests in
    `autonomy`, `night`, and `config`; the `autonomy-mode` e2e sets a window
    around the current local minute and then moves it away, checking start and
    stop in `autonomy status` and the app log (`autonomy-sched`).
  - **PF-W2 (DP9):** incognito chats. `pty_session::IncognitoTabs` (in-memory
    mask) + `AppView.incognito_tabs`; DECK **NEW INCOGNITO** button
    (`deck-newincognito`) and `INCOGNITO` pills in the chat strip and NOW
    panel; the `PROMPT QUEUE` panel shows `INCOGNITO · NO PROMPT QUEUE`. Hidden
    chats: `history::HiddenChat` / `filter_hidden_chats`, `ScanRequest.hidden`
    filters chats before `stats::compute_stats` and skips live lookups, and
    `apply_scan_output` filters defensively and clears `live.chat` / title.
    `live_for_exposed` keeps Fleet, `update_routes` (`buffdeck-msg list`), and
    agent injections from seeing or typing into incognito tabs (an account
    whose only live tab is incognito is dropped from `Routes`);
    `exposed_live_tab` also hides incognito tabs from WORKBENCH project groups
    and OPEN FREEBUFF TABS, the brain prompt context, and handoff targets (Use
    in Freebuff starts a normal tab instead of reusing an incognito one). The
    queue rejects add/edit commands on incognito tabs, `save_queues` skips them, and
    `publish_queue_status` marks `"incognito": true` with `items: []` and
    excludes them from `total`; the VISUAL composer also bypasses the queue.
    `shutdown` filters incognito tabs from `restore.json` (an incognito-only
    session writes none), and closing clears every BuffDeck mark. New tests
    cover the tab mask, hidden-chat filtering, scan engine hiding and
    restoring, queue refusal, and restore filtering; the routes, Fleet,
    Workbench, brain-context and handoff skips are checked by the `lifecycle`
    e2e and code paths, not dedicated unit tests. `lifecycle`
    e2e launches `BUFFDECK_DEV_INCOGNITO=1`, checks the hidden-chat evidence
    line (`visible_chats=0 hidden=1 queue_items=0 restore_incognito=false`),
    `buffdeck-msg list`, queue refusal, no `restore.json` after close, a live
    CLI-owned `log.jsonl` still on disk, and takes `incognito.png`.
    **Limit:** BuffDeck hides incognito chats only in its own views, stats,
    Fleet, routes, Workbench, brain prompts, handoff targets, queues, and restore file; the CLI's own chat folders and logs
    are unchanged and are not deleted, and once the tab closes (or the app
    restarts) those CLI files can appear in History again.
  - **PF-W3 (DP-B1):** CODE project-wide search. `code::search_tree` walks the
    same skip rules as `scan_tree`, skips symlinks, binary/non-UTF-8 files, and
    files over 1 MiB, matches case-insensitive substrings per line, counts hits
    per file, stores up to 20 matching lines per file, and caps at 100 files /
    500 hits (`truncated`), sorted by path then line. The FILES tab has a search
    row (`codesearch` input, `code-search-go` SEARCH, `code-search-clear`
    CLEAR), an `N hits in M files` summary (+ `CAPPED` pill), result rows with
    hit pills and matching lines, and click-to-open the file preview; empty,
    no-match, and error states; folder changes clear results. Five new unit
    tests (matching/skip rules, caps, false-cap regression, long-line preview
    window, empty/bad-root). The file cap counts only matching files, and
    long-line previews show a window around the match.
    `BUFFDECK_DEV_CODE_SEARCH` / `BUFFDECK_DEV_CODE_SEARCH_OPEN=1` prefill
    and run a search, log `dev search evidence: query=… hits=… files=…
    capped=…`, and open the first result; the `code` e2e searches `BuffDeck`
    (`hits=1 files=1`, `README.md` opened) and takes `search.png`.
    **Limit:** the search runs synchronously on the UI thread, shows up to 6
    lines per result file, and does not highlight matched substrings.
- **PD2 wave (DONE 2026-12-19, parallel delivery, "Ultra effort: ... /pd continue with tasklist"):**
  four file-disjoint cards run together with one combined check pass (540 + 10
  unit tests, `all 30 suites passed in 359.0s`, plus audit fixes):
  - **PD2-W1 (AM6):** autonomy limits. Settings `autonomy_max_parallel` (default
    4, valid 1–4) and `autonomy_daily_cap` (default 100, valid 1–999) in
    `src/config.rs` (sanitize/clamp + tests). `src/autonomy.rs` keeps a durable
    0600 local-day ledger `<home>/autonomy_limits.json` (corrupt file reads as
    zero), `normalize_limits`, `limits_block_reason` (daily cap first, then
    worker cap), `busy_worker_count` (unique busy CLI slots plus unique
    `claimed`/`verifying` task owners: Freebuff slots and provider aliases),
    `AutonomyLimitsInfo` / `limits_status`, `record_dispatch`, and
    `autonomy_limits_check` / `autonomy_note_dispatch` / `autonomy_limits_save`.
    The guards run in automatic dispatch (`tick_auto_dispatch`,
    `brain_dispatch_next` for RUN NOW / DISPATCH NEXT), so reaching a cap sets
    `autonomy_cap_block`, emits one toast and one `limits stop:` log line per
    distinct reason, and leaves pending tasks untouched; raising the cap or the
    next local day clears the blocker and resumes work. Explicit human
    `task dispatch` is not capped. Status JSON adds a `limits` object and
    blockers; `autonomy status` prints
    `limits: 1/2 workers · 2/10 dispatches today (2026-12-19) · BLOCKED: ...`;
    `POST /ctl/autonomy` accepts `limits` (aliases `parallel` / `daily`);
    `buffdeck-msg autonomy limits [--parallel 1..4] [--daily 1..999]` sets or
    prints caps. The VISUAL card shows a `LIMITS:` line, NEEDS YOU / BLOCKED
    line, `autolimpar` / `autolimdaily` inputs, and SAVE LIMITS; the cached
    blocker shows only while AUTONOMOUS MODE is active and AUTO-DISPATCH is on,
    and turning AUTO-DISPATCH off clears the cached block and one-shot note
    (RUN NOW / DISPATCH NEXT still check caps live). New unit tests
    cover defaults/clamping, cap reasons, busy-worker dedup, day reset, and
    corrupt/atomic ledger behavior. The `autonomy` e2e enables Kilo + OpenCode
    with acks off, sets `--parallel 1`, runs once (task one claims Kilo, task
    two stays pending, status shows `BLOCKED: WORKER CAP 1/1 workers busy`, log
    has one `limits stop:` line), runs a second time (no-op, still one log
    line), raises `--parallel 2` (blocker clears), runs again (task two claims
    OpenCode, `limits: 2/2 workers · 2/10 dispatches today`), and checks both
    fake providers received their prompt. **Limits:** the ledger counts
    recorded autonomous dispatches only; explicit human `task dispatch` does
    not increment the daily count; busy workers come from claimed/verifying
    task owners and live CLI slots, not provider PTY status; the VISUAL inputs
    and SAVE LIMITS button are checked by unit paths and the CLI e2e, not by
    pointer clicks.
  - **PD2-W2 (DP-B2):** safe CODE file editing. `src/code.rs` adds
    `CODE_MAX_EDIT_BYTES` (200 KiB), `EditSnapshot`, `load_edit`, `save_edit`,
    and     `create_file`: only regular UTF-8 files under the project root,
    symlinks and skipped build folders refused (folder names compared ASCII
    case-insensitively and without trailing dots/spaces, so `.GIT`/`Target` are
    refused on case-insensitive filesystems), paths rejected when they leave
    the folder, save writes atomically through a temp file + rename only when
    the bytes on disk exactly match the opened snapshot (an external change
    returns a refusal, and the UI asks for RELOAD DISK), and `create_file`
    refuses an existing target (`create_new`). Four unit tests cover load,
    save, external-change refusal, new-file guards, and path checks. FILES has
    an EDIT button (`code-edit-start`), an `EDITING FILE` pane with `codeedit`
    multiline editor (`views_common::multi_input_box`), SAVE / CANCEL / RELOAD
    DISK, a NEW FILE row (`codefile` input, `code-new-file`), character count,
    an `UNSAVED` pill when the buffer differs from the open snapshot, error/note
    lines, and Enter adds a line break instead of submitting. Switching files,
    creating a file, or changing/closing the folder or worktree is blocked with
    a note and toast while edits are unsaved.
    `BUFFDECK_DEV_CODE_EDIT=<rel>` (with `BUFFDECK_DEV_CODE_EDIT_TEXT` and
    `BUFFDECK_DEV_CODE_EDIT_SAVE=1`) opens, replaces, and saves a file and logs
    `dev edit evidence: file=... opened=... saved=... changed=... err=...`;
    the `code` e2e saves README.md to `Edited safely by BuffDeck.`, checks the
    disk content, and takes `edit.png`. **Limits:** the editor is a plain
    multiline buffer with no syntax highlighting, no inline diff, and no undo;
    files over 200 KiB, binary/non-UTF-8 files, and symlinks are refused;
    create writes only one new plain-text file inside the folder; the e2e
    drives the save path through the dev hook, so SAVE/CANCEL/RELOAD/NEW FILE
    pointer clicks and the dirty-buffer guard are not exercised (covered by
    unit paths and compile).
  - **PD2-W3 (DP-B3):** CONFIG shortcut remapping. `src/keymap.rs` stores
    overrides in `<home>/keymap.json` (version 1, atomic 0600 save),
    canonicalizes combos (`ctrl`/`alt`/`shift`/`meta` order), sanitizes
    unknown actions, invalid keys, defaults, and conflicts, and exposes
    load/save/atomic, `set_key` (invalid/conflict refusal), `clear_key`,
    `reset_all`, and runtime cache helpers. Resolution considers all raw
    overrides together: a takeover of a freed default key (`go-code=Ctrl+K`
    while `open-palette` moves to `Ctrl+Alt+P`) survives save and reload; on a
    collision a default holder wins over an override and registry order breaks
    ties among overrides; `clear_key` re-resolves remaining overrides so
    restoring a default key drops a dependent takeover. `src/actions.rs`
    resolves effective keys dynamically (`effective_key`, `by_key_with`,
    `by_key`, `shortcut_rows_with/rows`); the palette, shortcut sheet, and all
    keyboard handlers use effective keys. `AppView` capture intercepts the next
    combo (`shortcut_capture`) before normal shortcuts, clears or resets keys,
    and logs `BUFFDECK_DEV_KEYMAP_REMAP="action=key"` evidence
    (`dev keymap evidence: action=... key=... ok=... err=...`);
    `BUFFDECK_DEV_SETTINGS_ADV=1` opens the advanced CONFIG cards. CONFIG →
    ABOUT & SHORTCUTS lists each action that has a shortcut with its effective
    key, REMAP (`shortcut-remap-<id>`), RESET (`shortcut-clear-<id>`), a capture
    hint, and RESET ALL (`shortcut-reset-all`). Seven `keymap` tests plus
    updated `actions` tests cover canonical keys, sanitize, save/load,
    conflicts, takeover round-trip, clear with dependency, and reset. The `ui`
    e2e remaps `open-palette` to `Ctrl+Alt+P`
    (checks the log and `keymap.json`), takes a tall 1280x8000 `shortcuts.png`
    with advanced cards on (docs copy cropped to the SHORTCUTS card), then
    launches with a conflicting `go-code=Ctrl+Alt+P` remap and checks refusal
    plus an unchanged keymap file. **Limits:** remaps apply to keyboard
    shortcuts and palette labels, not terminal/CLI input; the e2e drives
    remapping through the startup hook rather than synthetic capture keys;
    RESET/RESET ALL buttons are covered by unit tests, not pointer clicks;
    only modifier combos accepted by `canonical_key` are allowed.
  - **PD2-W4 (DP-B4):** DECK launcher polish. `src/workbench.rs` adds
    `ProjectBadge`, `RecentProject`, `is_linked_worktree`, `project_badge`,
    `chat_project_folder`, and `recent_projects` (existing absolute project
    folders from recent chats, de-duplicated, max 5; branch from `.git/HEAD`;
    `WT` badge for a `.git` file pointing at a worktree admin dir with a
    `commondir` file, so submodules do not get the pill). The DECK launcher
    shows a RECENT PROJECTS block with folder name, `branch · path`, a `WT`
    pill for linked worktrees, and a CODE button (`launch-project-code-<idx>`);
    pinned and recent chat rows get CODE buttons (`pinned-code-<id>`,
    `launch-code-<id>`), and VISUAL OVERVIEW recent cards get a CODE button
    (`visual-code-<key>`). `open_folder_in_code` sets the CODE folder and
    switches to CODE. Eight workbench tests cover worktree detection (including
    a submodule-shaped fixture), badges, chat folder filtering, and
    recent-project ordering/limits. The `workbench` e2e seeds a main repo, a
    linked worktree (with `commondir`), and two recent chats under
    `<home>/.config/manicode/projects/<project>/chats/<chat>/`, launches DECK
    with `BUFFDECK_DEV_LAUNCHER_LOG=1`, asserts `dev launcher evidence:` shows
    `recent_projects=2 worktrees=1`, `main-repo:main`, and `wt1:topic/wt1`, and
    takes `launcher.png` (usable 1280x720; the image was viewed by hand to
    confirm RECENT PROJECTS, the `WT` pill, and CODE/RESUME buttons).
    **Limits:** recent projects come from recent chat
    rows only (max 5, existing folders), not arbitrary files; branch/worktree
    data reads `.git` files directly (no git subprocess); CODE buttons share
    `open_folder_in_code` with the existing CODE flow, but the launcher e2e
    verifies the rendered screenshot and does not pointer-click those buttons.
- **PD3 wave (DONE 2026-12-19, parallel delivery):** three file-disjoint
  cards ran together with one combined check pass (559 + 10 unit tests,
  `all 30 suites passed in 363.9s`, plus audit fixes):
  - **PD3-W1 (DP6):** embedded local-only CODE preview. `src/preview.rs` adds
    loopback-only URL validation (`127.0.0.1`, `localhost`, `[::1]`; refuses
    remote hosts, credentials, HTTPS, scheme-relative URLs, bad ports, spaces,
    and control/non-ASCII characters), a raw `TcpStream` HTTP/1.1 GET with a
    single 1.5 s deadline covering connect, write, and the whole read (a
    trickled body cannot hold the UI thread past it), 256 KiB body cap,
    32 KiB header cap, chunked decoding, loopback-only redirects (max 3),
    and an error for a 3xx response with no `Location`; local file reads
    inside the project root refuse absolute/parent paths, symlinks, `.git`,
    skipped build folders, and binary files; files over 512 KiB are cut to
    512 KiB and marked truncated; HTML becomes readable lines (600 lines,
    400 chars/line) with scripts/styles stripped and common entities decoded;
    candidates come from local HTML files, `package.json` scripts (explicit
    ports and framework defaults), and common local ports. CODE adds the
    PREVIEW tab (`code-tab-preview`) after TERMINAL with the `codepreview`
    target input, RELOAD (`code-preview-reload`), candidate buttons
    (`code-preview-candidate-<idx>`), status line, error state, and scrollable
    pane (`code-preview-scroll`). Six unit tests cover URL refusal/loopback
    acceptance, paths, redirects, no-location 3xx, total read deadline, HTML
    text, and candidates; `BUFFDECK_DEV_CODE_PREVIEW` loads a target
    through the real path and logs `dev preview evidence: ...`; the `code`
    e2e serves a temp page with `python3 -m http.server` on a free loopback
    port (`HTTP 200`, title `LocalPreview`, `preview.png`, viewed; saved as
    `docs/screenshots/code-preview-1280x720.png`) and checks a second launch
    with the server stopped (`ok=false`, `err=Server is not running...`).
    **Limits:** no webview (JavaScript, CSS layout, and images do not run;
    text only); HTTPS is not fetched; the request runs synchronously on the UI
    thread; `localhost` connects to IPv4; candidate detection is heuristic;
    typing, RELOAD, and candidate clicks are not pointer-driven in e2e (dev
    hook and unit paths cover them).
  - **PD3-W2 (DP7):** per-turn snapshots and UNDO TURN. `src/snapshots.rs`
    captures a capped baseline under `<home>/turn_snapshots/<turn-id>/`
    (manifest + blobs, 0600 files / 0700 dirs, atomic manifest; max 200 files,
    2 MiB per file, 20 MiB stored including baseline and result data, newest
    20 snapshots; up to 10,000 git-listed paths, 200 changed entries, and 400
    skipped rows) from `git ls-files -co --exclude-standard -z`; it records
    every baseline path (including skipped ones) so a skipped baseline file
    (binary, oversized, conflicted, symlinked) changed by the turn is never
    misreported as created or removed by undo. It skips `.git`/build folders,
    symlinks, conflicted paths (`git ls-files -u`), binary/non-UTF-8 files,
    and over-cap files; projects with more than 10,000 paths skip snapshots
    with a note. Finalize compares against baseline and records
    `modified`/`created`/`deleted` with result blobs and hashes, enforcing
    the changed-file cap and the baseline+result byte cap. Undo restores
    modified/deleted files and removes created files only when the current
    size and bytes exactly match the turn result (size is checked before the
    read, so a huge manual replacement is skipped without loading it);
    manually changed, binary, conflicted, oversized, symlinked, and failed
    files are reported, not forced; per-file writes are atomic temp+rename
    and never use `git reset`, `checkout`, or `clean`. CHAT and queue delivery
    snapshot before typing; a follow-up sent while the CLI is still working
    keeps the active baseline instead of replacing it mid-turn; a working→idle
    edge finalizes; the TURN SNAPSHOT panel lists changed files, skipped and
    left-alone rows, and **UNDO TURN** (`chat-undo-turn`); incognito tabs and
    non-git folders are skipped without blocking sends. Ten unit tests cover
    caps/skip rules, skipped-baseline classification, result caps, bounded
    undo reads, mid-turn send policy, binary/symlink/conflict handling,
    changed lists, inverse restore, manual-change skip, prune, corrupt/tampered
    input, and path safety. `BUFFDECK_DEV_CHAT_UNDO=1` (5 s delay in e2e) and
    `FAKE_FREEBUFF_TURN_EDITS` drive the real path: the `ui` e2e runs a fake
    turn editing `a.txt` and `b.txt`, checks `finalized changed=2`, overwrites
    `b.txt` with `manual-b`, then checks the log
    `turn snapshot undone: ... restored=1 skipped=1 failed=0` and
    `skipped_files=b.txt:changed since the turn`, `a.txt` back to `before-a`,
    `b.txt` still `manual-b`, and takes `undo.png` (viewed; saved as
    `docs/screenshots/chat-undo-1280x720.png`). **Limits:** git work trees
    only; capture/finalize/undo run synchronously on the UI thread; queue
    delivery is wired to the same path but the e2e covers the composer send;
    empty parent folders left after removing a created file are not deleted;
    no CLI/control undo; an interrupted active snapshot is left to prune.
  - **PD3-W3 (AM10):** goal-to-project. `src/project.rs` adds
    `GOAL_MAX_CHARS` (1,000), `GoalProject`, `prepare_goal_project` (uses
    `validate_name`/`preflight`, normalizes whitespace, refuses traversal,
    existing folders, symlinks, and empty/too-long goals, confirms one direct
    child under the projects root before `create_project_simple` writes the
    folder + `.projmap.json`, and creates a missing projects root only when
    its own parent already exists; a symlink/non-folder root or missing parent
    is refused), and `rollback_created_project`.
    `Control::handle_goal_project_in` checks the PLAN gate, holds a
    process-wide goal lock so concurrent requests for one name cannot both
    pass, makes the folder, reuses `handle_build_create` for an active build
    with its pending `plan` task, and rolls back the folder/map entry on build
    failure.
    `POST /ctl/autonomy` accepts
    `{"action":"goal"|"project","name":"...","idea"|"goal":"..."}`
    synchronously; `buffdeck-msg autonomy goal <name> --idea "<short goal>"`
    (aliases `--goal`, `--name`, `-n`, `-g`) prints the folder/build/task ids
    and updates help; VISUAL AUTONOMY adds a wrapping `GOAL → PROJECT` row
    (`autonomy-goal-name`, `autonomy-goal-text`, `autonomy-goal-start`) and
    `INPUT_IDS` registers both inputs. Unit tests in project/control/msg_cli
    cover validation, normalized goals, traversal/duplicate refusals, the
    root-parent rule, a concurrent duplicate race, build-failure rollback,
    JSON, and CLI parsing. The `autonomy` e2e runs
    `autonomy goal goal-demo --idea "make a small notes app"` with
    `PROJMAP_ROOT` under its temp dir, checks the folder, `.projmap.json`
    entry, active `plan` build, pending `plan` task tied to the build/folder,
    and `goal project: created` log; it then checks `../escape` and a duplicate
    `goal-demo` are refused and the build count stays 1. **Limits:** goal is
    plain short text (no goals/templates store at AM10; saved goal templates
    were added in the GT wave below); the VISUAL row and button were viewed in
    the 1280x720 and 420x800 screenshots but are not pointer-clicked in e2e;
    duplicate/traversal/build checks run through the CLI/control route.
  - **GT wave (2026-12-19): AM-B1 / DP-B5 goal templates.**
    `src/goal_templates.rs` adds `GoalTemplate { id, name, goal, tasks,
    created_at, updated_at }` in local `<home>/goal_templates.json` (0600,
    atomic temp+rename, process lock for read-modify-write). Limits: 50
    templates, id <= 32 chars `[a-z0-9][a-z0-9_-]*` (normalized lowercase),
    name <= 60 chars (empty falls back to id), goal <= 1,000 chars (same as
    goal-to-project), up to 12 task titles x 120 chars; titles are
    whitespace-collapsed, de-duplicated case-insensitively, and all text is
    secret-redacted before the length checks (so a value that passes save also
    passes load, even when `password: x` grows to `password: [redacted]`).
    Loading is forgiving (missing/corrupt file = empty;
    invalid/duplicate entries dropped), saving refuses at the cap for new ids
    while still allowing updates, and replace keeps `created_at`.
    `buffdeck-msg goal template list [--json] | save <id> [--name <label>]
    --goal "<text>" [--task "<title>"]... | rm <id>` edits the file directly so
    it works when BuffDeck is closed; `POST /ctl/goal-templates` exposes
    `list`, `save`/`add`/`upsert`/`set`, and `rm`/`remove`/`delete`.
    `Control::handle_goal_project_with_template_in` resolves the template
    before creating anything (a missing/bad template makes no folder), uses
    the template goal when `--idea` is empty (an explicit idea overrides it),
    then adds each template task through `handle_task_add_full` as a pending
    `stage:"build"` task on the new build/folder/project with detail
    `From goal template <name> (<id>)`, unique source
    `goal-template:<id>:<build_id>:<n>` (autopilot refuses duplicate sources),
    and `depends_on` set to the build's `plan_task_id` so ready/dispatch and
    `task claim` keep template work blocked until the plan task is done and
    verified. `handle_build_from_template` does the same in an existing folder
    with a default title from the template name, the project from the
    canonical folder via `handle_build_create`, an optional goal override,
    and forwarded `from_slot`. `autonomy_command_from_json` accepts
    `template` and requires either an idea or template; the CLI parser adds
    `--template`/`-t` (goal optional; extra words with `--template` refused).
    `build create --template <id>` uses the same path via `/ctl/build-create`;
    a missing, empty, or invalid id is refused by the CLI before the request.
    `POST /ctl/goal-templates` actions go through `handle_goal_template_http`.
    VISUAL AUTONOMY adds a wrapping `GOAL TEMPLATES` row after `GOAL →
    PROJECT`: a button for every saved template (`autonomy-goal-tpl-<id>`)
    sets the goal text, prefills the name when empty or still the previous
    template id, marks the selection, and START FROM GOAL calls the template
    path; CLEAR TEMPLATE (`autonomy-goal-template-clear`) is shown whenever a
    selection exists (also outside the non-empty list, with a `<id> MISSING`
    pill when the saved template was removed), so a stale selection is never
    a dead end. CODE FILES adds a bottom `GOAL TEMPLATES` row shown only when
    templates exist (a `code-goal-tpl-<id>` button for every template);
    clicking calls `code_goal_template_use` and starts a build in the loaded
    folder with a plan task plus the template tasks. Unit tests (7): store
    validation/redaction including redaction-before-limits round trip,
    save/update/remove/caps and 0600 file, corrupt/partial load, control
    save/list/apply/override/build-from-template/PLAN refusal plus template
    tasks blocked until the plan is done, the `/ctl/goal-templates` route
    (JSON/actions/types/round trip), and CLI/autonomy parsing.
    `autonomy` e2e saves/lists (text + JSON)/applies `tpl-demo` from `notes`
    (checks folder, build goal, plan task, 2 pending build tasks with folder/
    project/source/detail/plan-task dependency, log `template=notes
    template_tasks=2`), runs `build create --template notes` in a second
    folder (checks build/project/goal + 2 chained tasks), refuses missing/bad
    templates and a bare `--template` with no value, updates, removes, and
    checks mode 0600. `code` e2e launches CODE in the seeded repo with
    `BUFFDECK_DEV_CODE_GOAL_TEMPLATE=code-tpl` (same handler as the row click),
    checks the build + plan task + 2 pending template tasks with the plan-task
    dependency, logs evidence, and takes `goal-template.png` (viewed: bottom
    GOAL TEMPLATES row with `USE CODE TEMPLATE (2)` and toast).
    `autonomy-mode` passed with the empty row (`visual.png` viewed: GOAL
    TEMPLATES hint line fits at 1280x720 without moving START/STOP
    coordinates). **Audit hardening (after one audit pass):** redaction now
    runs before name/goal/task length checks (a secret-heavy input that grows
    past the cap is refused instead of saving and vanishing on reload);
    template tasks are chained after the plan task; stale selections render a
    MISSING pill plus CLEAR TEMPLATE; both UI rows list all templates instead
    of the first 6 with a dead `+N MORE` pill; `build create --template`
    validates its id and rejects a trailing flag with no value; the build
    project comes from the canonical folder; `from_slot` is forwarded; and
    the HTTP route has a unit test. **Limits:** the template UI buttons are
    driven through the dev hook / render checks, not pointer-clicked in e2e;
    templates are authored through the CLI or `/ctl/goal-templates` (no
    in-card editor); CODE row only starts builds in the already-open folder
    (no new-folder form there); templates are local to this PC with no LAN
    sync; task lists have no per-task detail/priority/verify fields; if adding
    a template task fails after the build exists (disk error), the build stays
    and the call returns an error naming the build instead of rolling it back.
  - **PO wave (2026-12-19): AM-B2, AM-B3, AM-B4 + caches.** **AM-B2
    notifications:** `EventKind::Autonomy`, `NotifyPrefs.autonomy`,
    `Settings.notify_autonomy` (default true; CONFIG switch `notify-autonomy`),
    `EventTarget::visual()` (bell click opens VISUAL), and
    `AppView::autonomy_notice` (`[autonomy] notify: <text>` log + bell/desktop
    event) with generic text only (no task titles). Cap stops emit
    `Auto-dispatch paused: <reason>` once per distinct stop; NEEDS YOU emits
    `Needs you: N task(s) need you.` once per newly failed/exhausted task. The
    arming is lazy inside `autonomy_needs_you_tick` (first tick of an active
    autonomy or night spell seeds the board; leaving both clears it), so night
    mode cannot replay old failures. **AM-B3 adaptive sleep:** pure
    `BrainTickState { Verifying, Active, Quiet }`, `board_tick_state`,
    `adaptive_interval_ms` (verifying = half base with 100 ms floor, active =
    base, quiet = 4x base capped at 4 h); `brain_adaptive_gap` is used when
    queuing away ticks and after user instructions; new active work pulls a
    long quiet gap forward to the active/verifying gap; `brain_status_json`
    adds `tick_state` + `tick_gap_ms` and `buffdeck-msg brain status` prints
    `tick gap: Ns (state)`; the quota stop is unchanged. **AM-B4 filters and
    history:** `BoardFilter { project, build }` (case-insensitive exact match,
    empty = all), `filter_board_view`, `board_snapshot_json_filtered` (echoes
    `filter` only when set), `handle_task_board_filtered` with `history`
    (`history` + `history_total`), `/ctl/task-board` reads `project`, `build`,
    `history`; `build::ReportSummary` + `report_history` reads only the head
    (8 KiB) of regular `*.md` files in `<home>/builds` (up to 200 per scan,
    skips symlinks, cache keyed by directory path + mtime, invalidated by the
    temp+rename report writes) and returns done/failed/cancelled reports older
    than 24 h, newest first, filtered before the display limit. CLI `task board
    [--json] [--project P] [--build ID] [--history]` refuses missing/empty or
    dash-prefixed flag values and prints `FILTER:` + `HISTORY · 24H+ (n)` in
    text mode. VISUAL adds a wrapping `FILTER` chip row (`ALL`, up to 4 project
    and 4 build chips drawn from board tasks and old reports, `CLEAR FILTER`)
    and an `OLDER REPORTS · 24H+` pill row filtered by the active filter.
    **Caches:** `goal_templates::load_from` uses `TextCache` (still re-reads
    file text so CLI edits show at once, skips re-parse); report history uses
    the directory-mtime cache. **Audit fixes applied:** lazy NEEDS YOU arming
    for night mode, report filtering before the 100-row scan cap (now scans up
    to 200), old-report projects/builds offered as UI chips, quiet-gap pull-in
    when work arrives, reset-all NotifyPrefs sync, top-level CLI help update,
    `--build` missing-value e2e. Unit tests: 5 new (needs-you helpers, board
    filter, report history/cache, adaptive gap) = 575 passed + 5 ignored (580)
    + 10 helper. **Limits (unviewed UI):** the filter chips and history pill
    row are rendered in the `autonomy-mode` screenshot path but are not
    pointer-clicked or visually inspected in this wave, and `/ctl/task-board`
    filter/history is covered through the CLI/e2e path rather than a separate
    HTTP unit test; report cache assumes reports are written via temp+rename
    (an in-place edit does not move directory mtime); UI chips cap at 4
    options per kind (CLI has no cap); history needs a project/build chip
    value from the current board or old reports.
  - **NX wave (2026-12-19): new work and tasks.** **NX-W1 remote-aware
    adaptive brain sleep:** `board_tick_state` now shares
    `tick_state_from_statuses` with `board_tick_state_merged(local, remote)`
    in `src/brain.rs`; a cached remote pending/claimed task makes the gap
    active, a remote verifying task makes it verifying, and done/failed-only
    remote rows stay quiet. `AppView::brain_board_tick_state` feeds
    `brain_adaptive_gap`, the quiet-gap pull-in and `brain_status_json`, so
    `tick gap:` reflects the merged board; `load_remote_file` uses `TextCache`
    so repeated remote board reads skip the JSON parse while bytes are
    unchanged (the text is still re-read so peer events apply at once). Unit
    test extended with remote cases. **NX-W2 `/ctl/task-board` HTTP coverage:** extracted
    `handle_task_board_http(ctl, body)` (default pull true, project/build
    strings, history bool, non-object JSON and wrong field types fall back
    to defaults) and called it from the POST route; new control test
    `task_board_http_route_filters_projects_builds_and_old_history` seeds two
    projects and two old reports, then checks project filter + history,
    combined project+build filter, build-only history lookup, unfiltered
    history order/counts, default shape, wrong types, and malformed JSON.
    `autonomy` e2e adds `--project e2e --build b-none` (empty counts) and
    `--build old-build --history` (matches the old report). **NX-W3 VISUAL
    verification:** `autonomy-mode` seeds an older saved report (`old-ship.md`,
    project e2e, done, 3 days old); before the 1280x720 screenshot it clicks
    the `P · E2E` chip at (278,510), waits for `[autonomy] board filter:
    project=e2e build=`, and the viewed screenshot shows `FILTER` chips `ALL`,
    `P · A2A`, selected `P · E2E`, `B · OLD-SHIP`, `CLEAR FILTER`, the filtered
    board (one e2e waiting task) and `OLDER REPORTS · 24H+` pill `OLD-SHIP ·
    OLD SHIP · DONE`. Then it pointer-clicks ALL (155,510), B · OLD-SHIP
    (346,510), ALL, P · E2E, CLEAR FILTER (451,510) and checks the
    `[autonomy] board filter:` log lines (three cleared states) so every chip
    kind and the clear path use real clicks. `autonomy_board_filter_set` logs
    one-line trimmed `project=... build=...` values (max 40 chars each) so
    control characters never enter the log. Tiny 420x800 copy includes the
    seeded reports. **NX-W4 docs sweep:** this TASKS wave/rows,
    AUTONOMY-ROADMAP and AUTONOMY.md notes, PROJECT-CONTEXT state/verified/
    source map, README/CHANGELOG/AGENTS counts, ROADMAP-1.0 R5 gate,
    WORKBENCH-ROADMAP header, and DESKTOP-PARITY footer link (still said
    AM-B2–AM-B4 were backlog). **Limits:** the bell panel `visual` target and
    CONFIG `AUTONOMY` switch remain unclicked; report cache still assumes
    temp+rename writes; live provider spikes (WB8b), LAN mesh/job sync,
    webview/HTTPS preview and R5 release steps stay open human/external work.
- **PD4 wave (DONE 2026-12-19, parallel delivery, "Implement all those tasks
  with /pd"):** four file-disjoint cards landed together:
  - **PD4-W1 (LAN mesh + remote worker dispatch):** `agent_mesh::messages_for`
    hides only this PC's posts so remote notes from another PC with the same
    alias appear; `POST /ctl/mesh-send` stores the note via existing
    mesh validation/redaction and best-effort pushes it to paired peers over
    signed `/bus`; `buffdeck-msg mesh send` uses the app endpoint when
    running and falls back to local-only when closed; `mesh sync [<peer>]`
    pulls through `/ctl/bus-pull`; the app tick calls the existing 4 s
    background peer sync so incoming notes arrive without opening AUTONOMY.
    Signed `POST /worker-send` requires paired agent/control trust (`messages`
    403), allows 20 requests per peer per minute, and calls
    `worker_queue::enqueue` (Freebuff/Desktop/Reserved refusal, redaction,
    caps unchanged); `POST /ctl/worker-send` and
    `buffdeck-msg worker send [--pc NAME] <target> <text>` dispatch remotely
    from a running app and never silently fall back to a local job. `--pc` /
    `-p` options parse only before the target so prompt text that contains
    them stays text. Audit log rows omit prompt text. Tests: agent_mesh (7),
    `mesh_send_handler` (1), `remote_worker_send` (1), worker_queue (8), and
    `worker_send_options_parse_only_before_target` (1); `link` e2e checks A->B mesh
    note, remote same-alias visibility, own note hidden, `mesh sync`,
    `worker send --pc LINK-B kilo` delivered by LINK-B's fake Kilo provider
    and shown in B's queue, and unsigned `/worker-send` 403. **PD5 follow-up:**
    remote `worker status`/cancel and mesh outbox below close these limits;
    dispatch still needs a running local app for `--pc` and agent trust.
  - **PD4-W2 (CODE preview external browser):** `src/preview.rs` adds a shared
    loopback parser, `validate_browser_url` (loopback HTTP/HTTPS only),
    `browser_open_command` (Linux `xdg-open`, macOS `open`, Windows
    `rundll32.exe url.dll,FileProtocolHandler`, no shell), and
    `open_in_browser` spawning with null stdio, reaping the child on a
    background thread, and using the `BUFFDECK_PREVIEW_BROWSER` test override;
    `ok=true` means the opener process spawned (its later exit status is not
    checked). Embedded readable preview stays HTTP-only text and tells HTTPS
    users to use OPEN IN BROWSER. CODE adds the `code-preview-open` button,
    `preview_browser_note` row (`Sent to your browser: ...`), and updated
    placeholder/hint text; logs `[code] preview open in browser ok=... url=...
    err=...`. Tests: 10 preview tests (4 browser handoff); `code` e2e clicks
    OPEN IN BROWSER for HTTP and HTTPS loopback URLs with a temp fake browser,
    checks the log and browser argument, and takes `preview-https.png` (viewed:
    error guidance, sent note, both buttons fit at 1280x720; copied to
    `docs/screenshots/code-preview-https-1280x720.png`, and
    `code-preview-1280x720.png` refreshed). **Limits:** not an embedded
    webview (external browser only; spawn success is not proof the browser
    opened); tested with a fake browser in WSL/Linux; real Windows/macOS
    browser launch not exercised.
  - **PD4-W3 (WB8b spike harness):** `scripts/provider-spikes.sh` checks
    documented provider binary candidates in fresh temp homes with timeout,
    runs only `--version` under `env -i` (current `PATH`/`LANG`, `TERM=dumb`,
    temp `HOME`/`XDG_*`/`TMPDIR`), strips ANSI/control bytes from captured
    output, records absent CLIs and NOT RUN live status, supports
    `--out`/`--date`/`--force`, refuses overwrite and invalid dates, and writes
    dated Markdown with manual steps and the ignored
    `studio::tests::live_review` command. Generated
    `docs/spikes/2026-12-19-provider-spikes.md`: OpenCode 1.19.6 and Kilo
    7.10.0 found, Antigravity/Junie/Hermes missing, Freebuff WSL launcher
    failed because `node` is missing. **Limits:** the harness makes no network
    calls and reads no real home, but `--version` is not sandboxed (the CLI can
    still read system files or use the network); live login/quota/terms/pricing
    checks remain blocked.
  - **PD4-W4 (WORKBENCH hover cards):** `src/workbench.rs` adds `HoverCard`,
    stable keys, `project_hover_card`/`session_hover_card` (full label, path,
    `W/S` counts, status, details; one-line caps) and a unit test;
    `src/views_workbench.rs` adds `WorkbenchUi.hover_card`/`hover_key` and
    GPUI `on_hover(cx.listener(...))` on project, working, and settled rows
    (`on_hover` is available through `gpui_kit::*`; earlier "no hover event"
    notes were wrong). `wb-hover-card` is an absolute overlay near the top of
    the sidebar (no layout shift, no pointer block); stale hover clears on
    select/filter; logs `[workbench] hover: <kind> · <title>` and
    `[workbench] hover: clear`. `workbench` e2e uses a new pointer-move-only
    virtual-pointer mode to hover a project row and a WORKING row, checks the
    log/clear lines, and takes 1280x720 `hover.png` (viewed: `HOVER` card for
    alpha-app with full path, `W 0 · S 0`, `no git · now · WB-PC`; copied to
    `docs/screenshots/workbench-hover-1280x720.png`).
    **PD5 narrow hover:** `views_workbench.rs` extracts shared
    `wb_hover_card_el`; narrow `wb-nproj-*` project chips get `on_hover`,
    `main_col` is relative, and the narrow overlay renders at top 96,
    left/right 8 only while hovered (wide stays top 146). `workbench` e2e moves
    the virtual pointer (real 420x800 extents) to the alpha-app chip, checks
    `[workbench] hover: project`, takes `hover-420x800.png` (viewed: HOVER card
    overlays the provider controls below the chip; the chip row stays visible),
    and checks
    `hover: clear` after moving away; copied to
    `docs/screenshots/workbench-hover-420x800.png`.
    **Limits:** narrow hover is checked for a project chip only; narrow session
    rows are still wide-only, and per-slot tooltips are not tested.
- **PD5 wave (DONE 2026-12-19, parallel delivery, "Kep gogin down the rabbit
  hole"):** closed the three PD4 limits.
  - **PD5-W1 (remote worker admin + mesh offline outbox):** `src/fleet.rs`
    allows signed `POST /worker-list` and `POST /worker-cancel`;
    `src/control.rs` requires agent/control trust (`messages` is 403), applies
    a separate `REMOTE_WORKER_ADMIN_PER_MIN = 30` per-peer limiter, caps the
    snapshot at the newest 20 jobs with 200-char text previews, logs audit rows
    without prompt text, and exports only the already-redacted job queue;
    `POST /ctl/worker-list` and `POST /ctl/worker-cancel` accept an optional
    `peer`, sign the peer request, and preserve 403/429 errors;
    `src/msg_cli.rs` adds `worker status [--pc NAME]` and
    `worker cancel [--pc NAME] <id>` (options only before the positional;
    local behavior unchanged without the app). Cancel refuses non-pending jobs
    with `no pending worker job`. `src/agent_mesh.rs` adds `OutboxEntry`,
    `MAX_OUTBOX = 100`, 0600 atomic `mesh-outbox.json`, duplicate event ids
    replace earlier entries, corrupt-file quarantine on read and write, a
    cross-process `mesh-outbox.lock` (shared `worker_queue::with_lock_named`),
    and `outbox_enqueue/pending/remove/clear`; the CLI fallback prints
    `queued for LAN sync when BuffDeck starts`; `Control::push_bus_event` is
    shared by bus posts, mesh sends, `mirror_bus`, and outbox flush;
    `handle_bus_pull` flushes first (so the 4 s `ensure_task_board_sync`
    thread and `mesh sync` both flush), and `flush_mesh_outbox` marks an entry
    done only when every paired peer acknowledged (a paired peer with no
    current route is missing from the pushed set and keeps the entry). Tests:
    `remote_worker_list_and_cancel_require_trust_and_rate_limit`,
    `worker_admin_proxy_signs_peer_requests_and_maps_trust`,
    `mesh_outbox_flush_keeps_on_no_peer_or_failure_and_pushes_signed_bus`,
    `mesh_outbox_persists_caps_dedupes_and_quarantines_corrupt`, and
    `worker_pc_options_parse_only_before_positional`. `link` e2e checks
    `worker status --pc LINK-B`, remote cancel of a pending job before B's
    1.8 s pacing sends it (and B's local status shows it cancelled), unsigned
    `/worker-list` and `/worker-cancel` 403 (`missing signature`), and stopping
    LINK-A, queueing an offline mesh note, restarting A, waiting for the
    automatic 4 s tick to flush it to B, and clearing the outbox entry. Unit
    coverage of the outbox flush adds no-peer, dead-route, reachable-plus-
    route-less-paired-peer (entry kept), and retry-after-removing-blockers
    cases; the outbox test also runs two concurrent enqueue threads to prove
    the file lock loses no note. **Limits:** the remote admin list is newest 20
    jobs only (truncation flag); admin calls need both apps and agent/control
    trust; cancel works only while a job is pending; the outbox flushes only
    when every paired peer accepts, a failed, route-less, or offline peer keeps
    the entry for retry, `mesh sync` itself still only pulls, and the e2e
    flush uses one reachable peer (three-PC delivery and real separate PCs are
    unit-tested only).
  - **PD5-W2 (420x800 hover card):** `src/views_workbench.rs` only: shared
    `wb_hover_card_el(card, top, left, right)`, narrow `wb-nproj-*` chips get
    `on_hover`, `main_col` becomes `relative()`, and the narrow overlay is
    rendered at `(96., 8., 8.)` only when `narrow && hover_card.is_some()`;
    selecting a chip clears hover via the existing `wb_select_project`.
    `workbench` e2e builds the virtual pointer for narrow too (vptr now takes
    `VPTR_W`/`VPTR_H` output extents, default 1280x720, 420x800 for narrow),
    moves to the alpha-app chip at (177,259), checks the project hover log and
    clear log, and takes `hover-420x800.png` (viewed: HOVER card for alpha-app
    with path, counts, `no git · now · WB-PC`, readable and clear of the chip;
    copied to `docs/screenshots/workbench-hover-420x800.png`). **Limits:**
    narrow project chip only; narrow session rows, settled-row hover, and
    per-slot tooltips are not tested; the overlay covers content below the chip
    while hovered by design.
- **WB8b (next):** harness DONE (PD4-W3); live provider verification still
  open in temp homes (OpenCode, Kilo, Antigravity, Junie Lite offer, Hermes
  ACP) with dated notes in `docs/spikes/`; re-verify hosted endpoint
  pricing/logging with the ignored `studio::tests::live_review` test in a
  temp home. No provider CLIs except OpenCode/Kilo versions were available,
  and no live login/quota/terms check was run.
- **WB9 follow-ups:** away/night/autonomy auto-dispatch, task dispatch, LAN
  mesh sync, remote worker dispatch/admin, WORKBENCH hover cards, and the
  offline mesh outbox are DONE (PD4-W1/W4, PD5); live provider CLIs remain
  unverified. Done in RD-W4: selected-project details line and `MESH n` pill.
  The per-slot model preference editor already exists in CONFIG
  (`views_accounts.rs` `SLOT_INPUT_IDS`). Never auto-inject Freebuff; never 2
  Desktop.
- **WB-B1:** future ChatGPT/Codex slot; blocked until user asks.

## Card template

Every new card must state **Owns**, **Reads**, **Do not touch**,
**Deliverable** in one observable sentence, **Acceptance** command with
expected result, **Size**, **Depends**, **Status**, and **Evidence** (date,
files, command, exit code, what was not verified).

## Board update ritual

1. **Before a wave:** read AGENTS.md + TASKS + board; snapshot `git status`.
2. **Per card:** set IN PROGRESS; record files; run narrow acceptance; record
   exact command and exit code.
3. **Integrate:** check files on disk; rerun combined `cargo check` and
   `cargo test --quiet`; fix seams.
4. **Close a card:** DONE only with evidence; update current cycle, decisions,
   board, and docs; commit and push.
5. **Keep history:** archive completed waves; never delete goals, decisions,
   or risks. Update context before ending a cycle.

Status values: **DONE**, **READY**, **NEXT**, **IN PROGRESS**, **BLOCKED**,
**BACKLOG**, **DROPPED**. Evidence beats reports.
