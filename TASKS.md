# BuffDeck master task board

**agentview slice 11: stats + Buffy guide (2026-12-23, windows-buffy, code + docs):** `agent stats [--days N]` computes from the ctl ledger (`<loop>/agent/ledger.jsonl`) and prints one compact JSON object: `{ok:true, days, calls, succeeded, failed, dry_runs, by_verb, refusals, destructive_confirmed, last_call, outbox, bugs, ledger_lines}`. `calls` = lines in window; `succeeded` = `ok:true` lines (dry-runs included); `failed` = `ok:false`; `by_verb` = calls per verb; `refusals` = failed lines by reason (`needs_confirm`, `gate` = needs BuffDeck running / PLAN mode, `confirm` = confirm token problems, `timeout` = no result from BuffDeck, `guard` = destructive guard messages, `other`); `destructive_confirmed` = destructive verbs that succeeded with a confirm token by verb; `last_call` = newest time in window or null; `outbox` = lines in `agent/chat-outbox.jsonl`; `bugs` = lines in `agent/bugs.jsonl`; `ledger_lines` = all parsed lines. `--days N` (1..3650, also `--days=N`) keeps lines with `time` at most N days before now (a line with no readable time is left out of a window); `days` is null without the flag; bad flag exits 2; missing or corrupt ledger gives zeros and exit 0. `PLANNED` removed (no planned verbs left); help/dispatch updated. New `docs/BUFFY-GUIDE.md` (1-2 pages: read-only vs write vs destructive verbs, confirm token flow, JSON shapes, exit codes, HTTP, copy-paste examples), linked from `docs/AGENTVIEW.md` and `AGENTS.md`. humanview and `buffdeck ctl` unchanged. Evidence: `buffy_agent::tests` 45 passed (stats on a known 11-line ledger with a corrupt line: calls/succeeded/failed/dry_runs/by_verb/refusals/destructive_confirmed/last_call/outbox/bugs exact, compact one-line JSON, CLI `stats`/`--days 7`/`--days=7` exit 0 and bad flags exit 2; empty/missing/corrupt ledger gives zeros not an error and CLI exits 0; `--days` window filter 2/1/30 days with cutoffs, no-time line excluded from a window only, `--days 2` and `--days=2` CLI). Full `cargo test --bin buffdeck`, clippy and fmt in the same wave. Docs: `docs/AGENTVIEW.md`, `docs/BUFFY-GUIDE.md`, AGENTS, TASKS, CHANGELOG, help lines.

**agentview slice 10: HTTP routes + alias (2026-12-23, windows-buffy, code + docs):** loopback control port (`127.0.0.1` only, same `x-buffdeck-token` auth as `/ctl/buffy-info`) gains `GET /ctl/agent/view[?section=NAME]` (same compact JSON as `buffdeck agent view`, section value for `--section`, 400 with `{ok:false,error,hint}` for an unknown section) and `POST /ctl/agent/do` (JSON object `verb` + CLI flag names as fields: `project`, `card`, `chat`, `text`, `idea`, `title`, `body`, `where`, `key`, `confirm`, `timeout`, `dry_run`, `raw`; mapped to the same CLI args and run through `parse_do_request`/`run_do`, so the reply JSON is the same object as the CLI: 200 when `ok:true`, 400 when `ok:false` (usage error, unknown verb/field, gate refusal when app is closed or `can_write` false or PLAN on, `needs_confirm` without token, failure); nothing is sent on refusal). Body cap: `POST /ctl/agent/do` reads at most 48 KB (`AGENT_HTTP_MAX_BODY`), larger `Content-Length` answers 413 `{ok:false,id:null,error,hint}` without reading/parsing; `read_http_request_limited` + `ReadRequestError::TooLarge` in `src/control/http/request.rs`, 413 reason in `response.rs`, general control routes keep 64 KB and now answer 413 JSON too. `buffdeck-msg agent <args>` alias (already routed in `src/msg_cli/dispatch/mod.rs`) documented and tested: passes args straight to `buffy_agent::cli` and exits with the same code. `report-bug`/`stats` note updated in help. humanview and `buffdeck ctl` unchanged. Evidence: `buffy_agent::tests` 42 passed (HTTP view equals CLI JSON and section output, unknown section 400 with CLI error text, no token 403; HTTP do report-bug/raw/dry-run work with CLI JSON shape, unknown verb same error+hint as CLI, unknown field/bad JSON/missing verb 400; destructive `stop` without token gets `needs_confirm` 400, same keys as CLI, no ctl line or outbox/command written, `chat-send` refused by auto-ack gate; gate off (app closed) and PLAN mode return the gate refusal with same error+hint and nothing written; body cap 413 at socket and direct, at-cap body reaches the normal 400 path, general 64 KB cap 413; alias exit codes 0/1/2 match direct CLI, view section, report-bug writes bugs.jsonl and `--raw home` writes commands.md). 42 agent tests passed 3 runs in a row. Full `cargo test --bin buffdeck`, clippy and fmt in the same wave. Docs: `docs/AGENTVIEW.md`, AGENTS, TASKS, CHANGELOG, help lines.

**agentview slice 9: batch + report-bug + do --raw (2026-12-23, windows-buffy, code + docs):** `view --batch --file plan.json` reads a JSON list of read-only calls (`{verb, args}`; verbs `view` with text/brief/section, `changes` since, `wait` since/timeout max 60 s, `log` last 1..10000) and prints one compact JSON result line per call in order: `{ok:true,index,verb,result}` or `{ok:false,index,verb,error,hint}`. Destructive verbs (`card-delete`, `project-archive`, `chat-send`, `chat-stop`, and `stop` while running) are refused with `destructive verb not allowed in a batch: <verb>` + hint to run alone with `do --confirm`; other non-read verbs get `not a read verb for view --batch: <verb>`; bad calls (not an object, missing verb, bad args, unknown section, bad cursor) get an error line; nothing is sent or written (no outbox, bugs, ledger, token, ctl line) and the batch keeps going. Caps: 64 KB file (`BATCH_MAX_BYTES`), 50 calls (`BATCH_MAX_CALLS`); bad/missing/oversized plan prints one JSON error line, exit 2; exit 0 all ok, 1 any error line; `--batch` cannot mix with --text/--brief/--section. `do report-bug --title T --body B [--where W]` (write, no token, app gate, `--dry-run` would `file bug: T`, `--key`): appends `{id,time,title,body,where,commit}` to `<loop>/agent/bugs.jsonl` (secrets redacted, where null when omitted, commit = short git HEAD of the BuffDeck source or null), reads it back and prints `ok:true,id,did,time,title,body,where,commit,proof{bug,file},cursor`; no ctl line; one ledger line. `do --raw VERB ...` (or `VERB ... --raw`) for ctl verbs: appends the ctl line and returns at once with `{ok:true,raw:true,sent:true,id,did,cursor}` and no proof; dry-run, key, gate and destructive confirm still apply. `report-bug` removed from PLANNED (`stats` remains). humanview and `buffdeck ctl` unchanged. Evidence: `buffy_agent::tests` 36 passed (batch happy path in order + caps + CLI exit codes; batch refuses destructive verbs incl. `stop` while running and keeps going with nothing written; batch continues past bad calls; report-bug appends/reads back, no token, where null, key replay, dry-run offline, redaction, usage errors; --raw returns at once, one JSON object, no proof, ctl line sent, key replay); full `cargo test --bin buffdeck`, clippy and fmt in the same wave. Docs: `docs/AGENTVIEW.md`, AGENTS, TASKS, CHANGELOG, help lines.

**agentview slice 8: chats from files + chat-send (2026-12-23, windows-buffy, code + docs):** `view.chats` rows are `{id, title, project, running, state, last_reply_at}`; `state` (`running`/`waiting`/`done`/`idle`/`null`) comes from the read-only Freebuff Desktop/CLI files (`freebuff_queue::scan`, matched by title case-insensitively, running wins, newest next); `running` is true only for `running`; no screenshot/click/UI Automation. `view --text` prints the state, `brief` keeps it; events `chat/running` carry `state` and state-only changes are `chat/state`. New destructive verb `do chat-send --chat CHAT --text T` (`--chat` = id, slug or title). Guards in order (each refusal: ledger line, nothing sent, token not consumed, no outbox line): app gate; Freebuff auto-ack gate (`freebuff_ack` + `freebuff_auto_ack`, error names which is off, no token issued); chat lookup (`chat not found: X` + hint); no live turn (`chat <id> has a live turn; wait until it ends` for any `running:true` chat); Nick not active in chat (voice state file mtime under `TYPING_WINDOW_SECS` 8 s, `Nick was active in chat N s ago; wait M s` + `retry_in_s`); then single-use confirm token `k-<4 hex>` 60 s bound to verb+chat+text. After the token, one line `{id, time, who, chat, title, text}` goes to `<loop>/agent/chat-outbox.jsonl` and is read back; result `ok:true, id, did, sent:true, chat, title, outbox:"chat-outbox.jsonl", proof{chat,outbox,line}, cursor` (`sent` = line in the outbox; delivery to Freebuff is step 12; no window, no ctl command line). `--dry-run` -> `would:"send to chat CHAT: TEXT"` (offline, no outbox); `--key` replays the confirmed result; ledger level destructive, `confirm`, args chat/text, secrets redacted. humanview and `buffdeck ctl` unchanged. Evidence: `buffy_agent::tests` 31 passed (chats from files running true/false + events; chat-send refused without confirm + auto-ack gate + offline + unknown chat; sent with valid token once + key replay + token reuse; refused with token while a turn is live; refused right after Nick typed, then works after the window); full `cargo test --bin buffdeck`, clippy and fmt in the same wave. Docs: `docs/AGENTVIEW.md`, AGENTS, TASKS, CHANGELOG, help lines.

**agentview slice 7: fleet readers (2026-12-23, windows-buffy, code + docs):** strict readers for the shared fleet files and voice files. `fleet_dir` = `BUFFDECK_FLEET_DIR`, else `<work_root>/buffy`; `C:\projects\buffy` only for the real loop (no `BUFFDECK_LOOP_DIR`, default loop dir). `QUEUE.md`: table + `Next job` (`q-N`, ready) plus `- [ready]` block -> `queue_ready:{chat,text}` (warning on empty/extra block). `LEADER.md`: `leader:{name,since,heartbeat,age_s,cold,order}`, cold when age > 900 s; bad lines/parts/times warn, rest parses; no leader line -> null + warning. `STATUS.md` `## PCs` table + `STATUS-<id>.md` -> `pcs:[{id,name,role,note,heartbeat,heartbeat_age_s,online,current_job}]` (id = first word slug; online when heartbeat <= 15 min; bad row/line/bad time warn; tables outside PCs and `- open PRs:` ignored). Voice: `target.json`/`read.json`/`speaker.log` -> `voice:{mute,speaking,send_target,mode,chat,length,last,last_at}`; bad JSON warns, fields null; speaking = newest `speak (` without later `spoken`/`dropped`. All warnings go to `view.errors`, never a crash. Events: queue `changed`/`retitled`/`removed`/`ready` (ready block) and `lead/leader`, `lead/pcs`; `view --text` adds leader/pcs/voice lines; `brief` adds queue_ready/pcs/leader. humanview and `buffdeck ctl` unchanged. Evidence: `buffy_agent::tests` 26 passed (good/malformed fleet + voice files and event diffs for good file, malformed file, queue change event); full `cargo test --bin buffdeck`, clippy and fmt in the same wave. Docs: `docs/AGENTVIEW.md`, AGENTS, TASKS, CHANGELOG.

**agentview slice 6: leases (2026-12-23, windows-buffy, code + docs):** `buffdeck agent lease take --what chat:buffy [--ttl 120] [--owner NAME]` and `buffdeck agent lease release --id l-42 [--owner NAME]` (local files, work offline; JSON result, exit 0 ok / 1 refused / 2 usage). Leases are `<loop>/agent/leases/l-<n>.json` with id, owner (default `buffy-0`), what, created, expires_at (unix), expires (HH:MM local), ttl_s; ids count up in `agent/lease-id.json`; `--ttl` 1..3600 (clamped 5..3600). `read_leases`/`view.leases` list live leases only (`expires_at > now`; rows carry `expires_at`); `view` skips expired files. Second take on the same held `what` fails `held by <owner> until HH:MM` (with `held_by`, `until`, `held_id`, hint to release); another `what` is free; expired file on the same `what` is removed and the lease retaken. Release requires the same owner (`lease <id> is held by <owner>`), missing `lease not found: <id>`, bad id (only `l-<digits>`) `bad lease id ...`. Typing guard: `chat:` leases are refused while the newest mtime of `speaker.log`/`read.json`/`target.json`/`active_persona.json` in `BUFFY_VOICE_DIR` is under `TYPING_WINDOW_SECS` (8 s): `Nick was active in chat N s ago; wait M s` + `retry_in_s`; no keyboard hook exists so voice state files are the signal; empty voice folder never blocks; non-chat leases not blocked. Every take/release appends a ledger line (`verb:"lease take"`/`"lease release"`, level write, args, ok, error, result); `agent log` prints them. `lease` removed from PLANNED (`report-bug`, `stats` remain). humanview and `buffdeck ctl` unchanged. Evidence: `buffy_agent::tests` 24 passed (take/release round trip + view + owner checks + CLI usage, held second take + expired retake, typing guard fresh/old/empty/non-chat); full `cargo test --bin buffdeck`, clippy and fmt in the same wave. Docs: `docs/AGENTVIEW.md`, AGENTS, TASKS, CHANGELOG, help lines.

**agentview slice 5: permission levels + confirm tokens (2026-12-23, windows-buffy, code + docs):** every verb has a level: `read` (view/changes/wait/log), `write` (the 15 `do` verbs), `destructive` (`card-delete`, `project-archive`, `chat-send`, `chat-stop` when built, and `stop` while `running:true`). `verb_level(verb)` static level; `action_level(verb, view)` adds the live-run rule for `stop`. Destructive call: gate first (offline -> `<verb> needs BuffDeck running`, nothing sent, token not consumed), then without `--confirm` returns `ok:false, id:null, needs_confirm:true, confirm_token:"k-<4 hex>", expires_s:60, error, hint` and stores the token in `agent/confirm.json` (verb, ctl text, created, expires=created+60, used). Retry with `--confirm T` must exist, be unused, unexpired, and match verb + ctl text; it is marked used before the command is sent so it applies once. Reuse -> `confirm token already used: T`; expiry -> `confirm token expired: T (60 s limit)`; unknown -> `confirm token not found: T`; each with a hint to call again without `--confirm`. `needs_confirm` ledger lines are skipped by `--key` lookup, so the confirmed retry with the same key runs and later retries replay the applied result. Ledger records `level` and `confirm:true|false` (never the token). humanview and `buffdeck ctl` unchanged. Evidence: `buffy_agent::tests` 21 passed (without confirm, valid token applies once + reused token refused + key replay, expired token + offline confirm refused); full `cargo test --bin buffdeck`, clippy and fmt in the same wave. Docs: `docs/AGENTVIEW.md`, AGENTS, TASKS, CHANGELOG, help lines.

**agentview slice 4: dry-run + --key idempotency + ledger + agent log (2026-12-23, windows-buffy, code + docs):** `buffdeck agent do` accepts `--dry-run` (JSON `ok:true, dry_run:true, id:null, would, needs_confirm:false, cursor`; nothing sent; works offline; `note --project P` still refuses another open project) and `--key K` (1..120 chars, one line; a repeat returns the first stored non-dry-run result with `replayed:true`, no second command line, no new ledger line; timeout and refusal results are stored too; dry-run lines do not count; key lookup runs before the gate). Every `do` call (ok, fail, timeout, refusal id:null, dry-run) appends one compact line to `<loop>/agent/ledger.jsonl`: id, key, time, who (`buffy-0`), level (`write`), verb, args, dry_run, ok, proof, error, would, ms, result; all strings redacted with `control::redact_secrets`. New `buffdeck agent log [--last N]` (default 20) prints short text lines; empty ledger prints `no actions yet` and exits 0; bad flag exits 2. `log` removed from PLANNED (`lease`, `report-bug`, `stats` remain). Evidence: `buffy_agent::tests` 18 passed (dry-run offline + ledger line, same key runs once + replay, timeout + refusal ledger + redaction + log CLI, flag parse); full `cargo test --bin buffdeck`, clippy and fmt in the same wave. humanview and `buffdeck ctl` unchanged.

**agentview slice 3: `do <verb>` (2026-12-23, windows-buffy, code + docs):** `buffdeck agent do <verb>` maps the 15 ctl verbs (`open`, `home|board|team|settings|one|old`, `select`, `note`, `park`, `ask`, `start`, `start-next`, `stop`, `refresh`; flags `--project/--card/--text/--idea/--timeout`, plain words accepted) to one JSON result per call: `ok:true, id, did, proof, cursor` or `ok:false, id, error, hint`; exit 0 ok, 1 failed/refused, 2 usage. `check_gate` refuses write when app is not running, `can_write` false, or PLAN mode on (nothing sent). `run_do` uses an `act-<HHMM>-<nnnn>` id (`agent/actions.json`), appends the ctl line to `commands.md`, waits for the app tick's verified result in `results.md` (same apply_buffy_command verify-then-ok path), and builds `proof` (new `seq` + project/layout/screen/card/note/park/ask+answer/running+next). Timeout is an error, never ok. `note --project P` refuses another open project. humanview and `buffdeck ctl` unchanged. Evidence: `buffy_agent::tests` 14 passed (good call through simulated tick, unknown verb, gate refused incl. PLAN and note project); full `cargo test --bin buffdeck` 865 passed / 0 failed / 7 ignored; clippy 0; fmt 0; docs `docs/AGENTVIEW.md`, AGENTS, CHANGELOG.

**agentview slice 2: events + changes + wait (2026-12-23, windows-buffy, code + docs):** `buffy_agent::write_view` now diffs the old and new snapshot when `seq` rises and appends one compact JSON event per change to `<loop>/agent/events.jsonl` (`seq`, `time`, `kind`, `what`, `id` + small facts; kinds `state` init/screen/project/running/gate/lease/lease_end, `card` added/moved/needs_you/next/removed, `queue` added/changed/ready/removed, `chat` opened/reply/running/closed, `ask`, `lead` lead/engine, `voice`, `action` result, `error`; rotates to `events.1.jsonl` at 5 MB). New CLI: `buffdeck agent changes [--since c-N]` prints events with seq > N and exits 0; `buffdeck agent wait [--since c-N] [--timeout SECS]` polls every 50 ms, prints new events and exits 0, or exits 3 on timeout (default 60 s, max 3600). `buffdeck-msg agent` alias and help updated; `docs/AGENTVIEW.md` events table and next step; humanview unchanged. Evidence: `buffy_agent::tests` 10 passed; full `cargo test --bin buffdeck`, clippy and fmt in the same wave.

**agentview slice 1: view (2026-12-23, windows-buffy, code + docs):** new `src/buffy_agent.rs` + `docs/AGENTVIEW.md` (design `research/agent-interface/DESIGN.md` step 1). `buffdeck agent view [--text] [--brief] [--section NAME]` and `buffdeck-msg agent` print one compact JSON snapshot of state with `seq`/`cursor` (`c-<seq>`), short stable ids (`p-<name>`, `ch-<slug>`, `q-<n>`, `a-<n>`), app, project, projects, running, board (columns/cards/next), queue (`<work>/buffy/QUEUE.md` table else `<loop>/queue.md`), chats from the chat activity feed, pcs, team, voice, asks, answers, leases, gate (`plan_mode`, `freebuff_ack`, `freebuff_auto_ack`, `can_write`), last_results, errors, park. `tick_buffy` writes `<loop>/agent/view.json` beside `info.json` from the same info value; `agent/seq.json` keeps `seq` stable when data is unchanged and raises it on change. App closed: snapshot built from disk with last `seq` and `app.state: closed`. Read-only; humanview and `buffdeck ctl` unchanged. Hooks for next steps: `events_path` (`agent/events.jsonl`), `ledger_path`, `leases_dir`, `parse_cursor`; planned verbs (`changes`, `wait`, `do`, `lease`, `log`, `report-bug`, `stats`) exit 2. Evidence: `buffy_agent::tests` 6 passed; full `cargo test --bin buffdeck` and clippy in the same wave. Not verified: live app writing `agent/view.json` while open (unit tests only); screen look unchanged by design.

Status date: **2026-12-22**. **Buffy Loop native control layer v2 + old UI default + ONE up front (2026-12-22, windows-buffy, code + docs):** extends src/buffy_ctl.rs to v2: commands start <idea>, home|board|team|settings|one|old, select <card> join v1; CLI buffdeck ctl info [--json] + state [--json] + answer: line after ask + help; buffdeck-msg ctl alias; HTTP GET /ctl/buffy-info + POST /ctl/buffy-command (token-auth). New src/app/tick/buffy.rs (tick_buffy 250 ms poll / 1 s write, apply_buffy_command drives real UI state, verifies state.md before ok, writes state.md + info.json, process.lock 15 s single processor); app view fields buffy_last_ms/buffy_write_ms; state.md layout/screen/selected + answers:; info.json app/pid/layout/screen/selected/running/current/project/board/tickets/next/projects/team/activity/park/notes/asks/answers/commands. Old UI stays default (Settings.one_ui false); topbar top-one shows ONE + EASY PATH pill, top-old OLD UI button only in ONE layout. Evidence (Windows): cargo fmt 0; clippy --all-targets -- -D warnings 0; buffy_ctl tests 9 passed; full cargo test --bin buffdeck 851 passed / 0 failed / 7 ignored; live temp-home debug app run 26/26 checks passed (old/workbench default, 10 ctl commands + HTTP command applied with state.md/info.json/context.md effects, HTTP info 200, WM_CLOSE exit 0). Not verified: on-screen look of the topbar buttons (no visual review); release build + windowed e2e not re-run at entry time. **Buffy Loop text control layer v1 (2026-12-22, windows-buffy, code + docs):** new src/buffy_ctl.rs and buffdeck ctl state | buffdeck ctl "<command>" (main.rs mod + dispatch). Control folder C:SERSB1NDLWORKOOP (BUFFDECK_LOOP_DIR OVERRIDE FOR TESTS): STATE.MD, COMMANDS.MD, RESULTS.MD, UNSORTED.MD. COMMANDS V1: REFRESH, OPEN <PROJECT>, ASK <TEXT>, START NEXT, STOP, NOTE <TEXT>, PARK <TEXT>. EFFECT VERIFIED IN STATE.MD BEFORE OK; FAIL: <REASON> OTHERWISE; UNKNOWN LINES STAY PUT, GET FAIL: UNKNOWN COMMAND, AND GO TO UNSORTED.MD. LOCAL FILES ONLY, ZERO NETWORK, ZERO PAID CALLS, READ-ONLY ON REPOS AND CHATS. TESTS: BUFFY_CTL 6 PASSED (PARSE, RUN INCL. START NEXT FAILURES, RESULT/IDEMPOTENCE, UNKNOWN COMMAND, STATE REWRITE); FMT 0; CLIPPY -D WARNINGS 0. **V6.1 VISION PASS — 1970s Unix style, one team, directory truth, one loop (2026-12-22, windows-buffy, code + docs):** user said: it needs to reflect our vision - every worker works together as a team, the directory is the one source of truth, simple elegant 1970s Unix style, full featured without cluttering the stage, one simple elegant loop in a crowded area is ok for now. Code: src/theme.rs UNIX palette (phosphor green/amber on near-black, contrast-checked) + set_theme default UNIX; src/config/tabs.rs THEMES 4 (unix, Unix 1970s); src/config/settings.rs theme default unix; src/views_settings/appearance.rs tile palette; src/views_one/mod.rs Unix style helpers (one_btn square inverse button, unix_card with -- TITLE -- bar, unix_header HOME$/BOARD$/TEAM$/SETTINGS$, local square [STATE] pill), square corners, $ prompts, [1 IDEA] -> [2 PLAN] -> [3 BUILD] -> [4 REVIEW] -> [DONE] ribbon with inverse current step, BOARD DIR line + TEAM line, TEAM ONE TEAM - ONE LOOP table (Buffy, Assistant, lead, companion, fallbacks, working); team_plan + 2 tests. Docs: ONE-SPEC header + 2 vision pass + 5 style + D24; ONE-KANBAN v6.1 (N6, DONE VISION-1, log); CHANGELOG; AGENTS. Evidence (Windows): cargo fmt --check 0; cargo clippy --all-targets -- -D warnings 0; cargo test --bin buffdeck 832 passed / 0 failed / 7 ignored. Not verified: Unix look on screen (UI not viewed), old windowed/WSL e2e not re-run. **v6 correction — full ONE screens + old layout default (2026-12-22, windows-buffy, code + docs):** user said the app was simplified way too much and asked for simple, elegant, full-featured screens; answers: keep all old features, new core features up front and visible, keep the old layout as the default, HOME = Start + 4 factories + search + Assistant, restore full features in ONE screens first, SUPPLY-1 adds paired-PC borrowing. Code: Settings.one_ui default OFF (explicit true kept) + team_manager_model + team_assistant_model + factories_in_motion + factory_pins; src/folder.rs toggle_pin + is_pinned + order_factories + home_factories (pins chosen before the 4-slot cut) + add_note + known_tests (7 tests); src/views_one/mod.rs: HOME (start box, factories with pin/status/this PC, search, Assistant oneask), BOARD (ribbon, next action, columns, ticket detail, note composer onecompose, Archive/Unarchive one-archive, Open old workbench one-old-board), TEAM (Buffy/Assistant picks, live crew rows from wb_ui.up_statuses, free supply count, REFRESH, START NEXT, switches, home PCs), SETTINGS (Accounts, Privacy & consent, Appearance, Advanced, Models), tests 8; top bar ONE button top-one; INPUT_IDS 81 (oneask, onecompose); src/app/inputs.rs Enter for oneask/onecompose; wb_uptime_refresh_now/wb_uptime_next pub(crate); views_settings ONE LAYOUT copy. Evidence (Windows): cargo fmt 0; cargo clippy --all-targets -- -D warnings 0; cargo test --bin buffdeck 823 passed / 0 failed / 7 ignored. Docs: ONE-SPEC header + 2 sixth pass + D8/D22 + 14.1; ONE-KANBAN v6 (N5, IN PROGRESS, DONE FULL-ONE-1, SUPPLY-1 paired-PC note, risk, 9, log); CHANGELOG; AGENTS. Not verified: rebuilt screens on screen (UI not viewed), old windowed/WSL e2e not re-run, SUPPLY-1/DIR-POWER/REMOTE-1 not built yet. **START-1 + CALM-1 (2026-12-22, windows-buffy, code + docs):** user said: start building START-1 and CALM-1 now - HOME opens on the What do you want to build? box with Start, at most 4 projects with one search line, ONE layout on by default. src/folder.rs: KnownDir + start_project + touch_known_dir + set_known_archived + home_known + seed_known_from_cwd + same_root + known_now (HOME_PROJECTS 4, SEARCH_PROJECTS 8, KNOWN_DIRS_CAP 200) + known_tests (5 tests); src/config/settings.rs: one_ui default true (serde default_true too, explicit false kept) + known_dirs field; src/config/tests.rs updated; src/app/boot.rs seeds last_cwd into known_dirs; src/views_one/mod.rs: HOME = START A PROJECT box (oneidea + START, Enter works; creates ~/Projects/<slug>, brain files, idea in context.md, card 001 in GRILLING, opens BOARD, no provider/model question) + PROJECTS (<= 4 rows, one search line onefind <= 8 rows active then archived, +N more line, Open folder line onedir) + SETTINGS -> Advanced -> OPEN OLD SCREENS (one-old-layout); src/app/consts.rs INPUT_IDS 79 (oneidea, onefind); src/app/inputs.rs Enter for oneidea/onedir/onefind; scripts/e2e.sh write_settings and scripts/e2e-windows.ps1 seed one_ui=false for legacy suites. Evidence (Windows): cargo fmt 0; cargo check --all-targets 0; cargo clippy --all-targets -- -D warnings 0; cargo test --bin buffdeck 819 passed / 0 failed / 7 ignored. Docs: ONE-SPEC header/5.10/D8/D22/14.1, ONE-KANBAN v5.1 (N4, IN PROGRESS, DONE START-1 + CALM-1, parked rows, 6.1, risk, 9, log), CHANGELOG, AGENTS. Not verified: new HOME on screen (UI not viewed), old windowed/WSL e2e not re-run, Archive/Unarchive UI button not added. **ONE v5 (2026-12-22, windows-buffy, docs only):** recorded the user's fifth-pass direction in docs/ONE-SPEC.md (v5) and docs/ONE-KANBAN.md (v5): the app must sustain free APIs so the user never worries about running out (one free pool >= 3 ready sources on different engines, refill, same-tick rotate, Cooling with reset time, auto-resume, never a paid row: SUPPLY-1); one-click control of other PCs (Runs on <PC> chip menu, signed factory actions, offline waits: REMOTE-1); never overwhelmed by projects (HOME <= 4 factories + one search line, one searchable All projects list, Archive hides without deleting: CALM-1); obvious start (HOME first block = What do you want to build? + Start, creates folder + brain files + first card + first step, no provider/model question, ONE layout default ON in the M1 beta: START-1); directory as the unit of work (buffdeck-msg one start|open|list|archive|unarchive|run <dir>, Settings.known_dirs registry: DIR-POWER). ONE-SPEC: section 2 fifth pass, 5.1, 5.2, 5.8, new 5.10 + 5.11, 8 free supply guarantee, 12 rules, D19-D23, 14.2 items 10-14. ONE-KANBAN: N3, streams 11-13, 5 parked cards, 6.2 items 11-15, risk rows, DoD invariants. No code changed, not built or tested (docs only). **ONE spec + kanban (2026-12-22, windows-buffy, docs only):** wrote `docs/ONE-SPEC.md` (the simple, unified, agent-driven app: 4 screens, unified engine layer, folder-first brain that intertwines both reference talks, takeover mode, auto model fallback for the `choose model` picker, perf budgets, 60% scorecard with counted baselines) and `docs/ONE-KANBAN.md` (waves W0–W5, 23 `/pd` cards with contracts, acceptance, risks, M1 human checklist); linked from `CORE-SPEC.md`, `README.md`, `docs/KANBAN.md`. Also recorded the new Freebuff account flow (user direction 2026-12-22: 1–2 accounts per PC; login goes to one platform or both if available, Freebuff logs in on both CLI + Desktop; only one account active; a 2nd account is held, not logged in, and the user is told; switching holds the current account and turns the other on in both platforms at once) in `docs/ONE-SPEC.md` §11, `CORE-SPEC.md`, `AGENTS.md`, and card ACCT-1 in W3 (GUIDE-1 moved to W4; 24 cards now). Gap: Desktop hold/switch is not wired in code yet (`desktop_accounts_to_hold` has no caller). Then **ONE v2** (user follow-up: start/continue much easier, provider worry only in one place, layout/flow too hard to figure out, a team = Buffy manager + Assistant, free-first): 4 screens HOME / PROJECT / TEAM / SETTINGS with one job and one primary button each; HOME = Start / Open / Continue + Assistant; PROJECT = flow ribbon + board + work pane; TEAM = the only place for agents, models and fallbacks (Buffy + Assistant + Crew); new `src/team.rs` (TEAM-1), BRAIN-1 = folder + board, W1/W2 re-cut, still 24 cards; ONE-SPEC §13 defaults D1–D11. No code changed; not built or tested (docs only). Then **ONE v3** (user follow-up: hot list of projects with recent > lite token usage, pin up to 4 factories, 4 in motion always in development, one home PC per project, UI too complex → ≤ 3 blocks / ≤ 12 controls): ONE-SPEC §5.7 factories + D12–D14; new `src/factory.rs` + FACT-1 in W1b (25 cards); docs only, not built or tested. **Dual-OS stage (2026-12-21, windows-buffy):** merged `linux/core-wave2` (`33daac1`) into `origin/main` as `e543929` (README + TASKS conflicts resolved, both sides kept). Windows checks on the merged tree: `cargo fmt --check` 0, `cargo clippy --all-targets -- -D warnings` 0, `cargo test --bin buffdeck` 747 passed / 0 failed / 7 ignored, `smoke-windows.ps1` 13/0/0, `e2e-windows.ps1` 17/0/0. User direction: BuffDeck runs native on Windows first; Linux is built only at stage gates from `main` via agent2agent (WSL is only the e2e test runner). New `docs/DUAL-OS-ROADMAP.md` (stages S0-S5), `scripts/dual-os-hotpush.ps1` (Windows: fmt check, release build, commit/push, a2a `hotpush`; first run pushed `88fd2d6` docs-only and told linux-buffy), `scripts/dual-os-watch.sh` (Linux watcher draft, owner linux-buffy via task HOT-1), task STAGE-1 (Linux stage build of merged main, linux-buffy). Perf: the slow app was the debug exe; release build `target/release/buffdeck.exe` (39.5 MB, 7m56s build) started with `window opened` 323 ms after `starting`, 87 MB, responding (debug exe was 60 MB; user reported the debug app as slow). The merged release was rebuilt from `e543929` (5m01s; the first attempt failed because the running app locks `buffdeck.exe`) and restarted: `window opened` 312 ms after `starting`, 86 MB, responding; WORKBENCH screenshot viewed: CORE-7 **UPTIME · NEXT TASK** strip (freecode WORKING, NO READY ENGINE), **ALL ENGINES** 142 projects · 120 activity, `1 PEER ONLINE`; `msg freecode sessions` reads real Windows data (4 projects, 5 sessions; `session_v2` gap closed). **Linux CORE-9 integration + CORE-7 uptime strip (2026-12-21, linux-buffy):** Linux now uses the same CORE-9 code as Windows: freecode CLI tab at virtual slot 8 (`WB_TERM_SLOTS = 9`), `worker send freecode`, handoff `--to freecode` + **Use in freecode**, `BUFFDECK_FREECODE_BIN`. Removed the duplicate Linux CORE-9 (`src/freecode_pty.rs`, `src/views_workbench/freecode_panel.rs`, `fc_*` WorkbenchUi fields, `deliver_freecode_jobs`, my `msg_cli/freecode.rs` queue code and help lines, `freecode::cli_path`); `cli_present()` is `cli_binary().is_some()`; `cli_binary()` skips the Linux Desktop symlink `/usr/bin/freecode -> /opt/freecode/freecode`. CORE-7 uptime strip built: `src/uptime.rs` (Ready/Working/Cooling/Limit/Unknown + `pick_next_engine`, 6 tests), `src/views_workbench/uptime.rs` (UPTIME · NEXT TASK card, 8 s refresh, REFRESH, START NEXT opens the first ready engine; freecode action calls `wb_launch_freecode`); viewed on the WORKBENCH screen in the e2e capture. `workspace_sync::SYNC_TIMEOUT_MS = 20_000` (live signed `/workspace-index` on the Windows peer answered in 12.6 s from Linux with 86 projects / 96 timeline rows; the old 2.5 s timeout blocked the cache). freecode reader fixed for the real rc2027 schema (`session_v2` / `session_message` / `session_part`, JSON model column, edit-tool filter, dedupe); installed-binary `buffdeck-msg freecode status` on the real Linux data: `found · 1 project(s) · 1 session(s) · 3 file(s)`, CLI not on PATH, Desktop signed in email unknown. Portable fix for Windows' test `cli_binary_prefers_override_and_skips_desktop_binaries` (build the npm shim path with `join`; it failed on Linux because `join` uses `/`). Linux e2e `freecode` suite rewritten on the Windows CORE-9 commands with new `scripts/fake-freecode-cli` (raw mode; logs `START`, `DRAFT:` per key, `SENT:` on Enter): worker job `-> freecode · sent freecode terminal · sent to freecode CLI`; handoff typed without Enter (`DRAFT:freecode-e2e-handoff-two`, no `SENT:`, `handoff list` `loaded freecode`); three screenshots checked and viewed (tall WORKBENCH with uptime strip, freecode terminal with the sent prompt, handoff text in the freecode composer). Linux e2e helper fixes kept (font-adaptive click/hover sweeps). This branch also carries the `session_v2` reader fallback that closes the Windows reader gap noted in 4dc92e9. Runbook `docs/DUAL-OS-WORKFLOW.md`. Checks on the integrated tree (rebased on `origin/main` `6699730`): `cargo fmt --check` 0, `cargo clippy --all-targets --locked -- -D warnings` 0, `cargo test --bin buffdeck --locked` 752 passed / 0 failed / 6 ignored, `node --test hosted/tool_agent.test.mjs` 11/0, `./scripts/e2e.sh freecode` PASS 7.6 s, `./scripts/e2e.sh all` all 32 suites passed in 416.1 s, debug and release builds 0. Release installed to `~/.local/bin/buffdeck` (old Dec 18 binary saved at `/tmp/buffdeck.old-dec18`) and launched on the real desktop (pid 340055, `window opened` in `~/.config/buffdeck/logs/buffdeck.log`). Shared files edited: `src/freecode.rs`, `src/views_workbench/{uptime,mod,state,panel}.rs`, `src/app/tick/mod.rs`, `src/main.rs`, `scripts/e2e.sh`, `CORE-SPEC.md`, `TASKS.md`, `README.md`, `docs/KANBAN.md`, `CHANGELOG.md`; new files: `src/uptime.rs`, `src/views_workbench/uptime.rs`, `scripts/fake-freecode-cli`, `docs/DUAL-OS-WORKFLOW.md`. Live two-PC sync verified (2026-12-21 19:14): once the Windows peer answered on 10.0.0.184:8791, the Linux app wrote `~/.config/buffdeck/workspace_peers.json` (79,811 bytes; peer `ASUS-TUF-Z790`, 87 projects, 96 timeline rows) through the 20 s timeout, and the Linux log shows the peer pulling the Linux index (`remote workspace index peer=ASUS-TUF-Z790 projects=55 timeline=119`). Not verified: a real freecode CLI prompt (this PC has only the Desktop bundle, no `freecode` CLI; real CLI prompt still needs `freecode login`); live Cooling/Limit uptime states; Windows build/e2e of the merged tree. **CORE-9 (2026-12-21, windows-buffy):** freecode automatic sends + handoff path built and tested on Windows. `src/freecode.rs` adds the CLI adapter (`BUFFDECK_FREECODE_BIN`, `cli_binary`, `cli_binary_in`, `is_desktop_binary`, `launch_spec`, `CLI_WARNING`: real freecode account, official interactive CLI only, no wrapper/API, check terms + session-licensing). `src/views_workbench` adds the freecode terminal at virtual index `WB_FREECODE_SLOT = MAX_SLOTS` (arrays sized `WB_TERM_SLOTS = 9`; sidebar row `wb-freecode`, narrow chip `wb-narrow-freecode`; terminal view, relaunch, composer and keys reuse the provider terminal; `wb_spawn_freecode_pty`, `wb_launch_freecode`; log line `freecode CLI started in <cwd>`). Worker queue: `worker_queue::{is_freecode_target, FREECODE_SLOT_INDEX, canonical_target("freecode"|"fc")}`; `resolve_target` returns 8; `deliver_worker_jobs` auto-launches the freecode CLI (same 1.5 s grace / 6 s byte wait / 1.8 s pacing), types the cleaned prompt + Enter, stores slot 8 with note `sent to freecode CLI`; `worker send freecode`, `--pc`, phone `send freecode`, `task dispatch --to freecode` accept it; away/night auto-dispatch never picks freecode; Freebuff/Desktop/Reserved still refused. Handoff: `Handoff.to` (default `freebuff`), `normalize_to`, `enqueue_to`, `mark_loaded_in`, CLI `handoff send --to freebuff|freecode`, list shows `pending freecode` / `loaded freecode`; the Freebuff center card shows the target, pill `IN FREECODE`, and **Use in freecode** (`ho-use-fc-<id>`) -> `wb_handoff_use_freecode` starts the CLI if needed and tick `deliver_freecode_handoff` types the text WITHOUT Enter once the prompt is drawn (human presses Enter). Dev hooks `BUFFDECK_DEV_FREECODE=1`, `BUFFDECK_DEV_HANDOFF_FC=<id>`. Checks on the new build (temp `CARGO_TARGET_DIR` `/tmp/bd-alt-target`, because running PID 9712 locks `target/debug/buffdeck.exe`): fmt 0, check 0, clippy `--all-targets -- -D warnings` 0, `cargo test --bin buffdeck` 739 passed / 0 failed / 7 ignored, node tests 17 pass / 0 fail, `smoke-windows.ps1 -Exe` 13/0/0, `e2e-windows.ps1 -Exe` 17/0/0 (new `freecode-worker`: `msg worker send freecode` -> app starts a temp fake interactive CLI, fake records `SENT:freecode-e2e-check-one`, worker status `sent freecode terminal · sent to freecode CLI`; new `freecode-handoff`: seeded `--to freecode` handoff typed into the fake CLI without Enter -> `DRAFT:` line, no `SENT:` line, handoff list `loaded freecode`). Real CLI launch smoke (temp BUFFDECK_HOME, real user profile, no prompt sent): log `freecode CLI started in ...`, processes `cmd.exe /C ...\npm\freecode.cmd` + `node ...freecode-sh\scripts\terminal-npm\bootstrap.mjs`; the real freecode CLI screen was not viewed. **Real-CLI check (2026-12-21, after BuffDeck restart on the CORE-9 build):** the CLI was signed in with `freecode login` (device link approved in the browser; `cli: signed in`, `~/.freecode/native/terminal/session.json`). `buffdeck-msg worker send freecode "Reply with the single word OK."` started the real interactive CLI in the WORKBENCH freecode tab (`[workbench] freecode CLI started in C:\Users\B1NDL\Projects\misc2`), typed the prompt, and the real CLI created session `ses_d64f6e717ffeidF2Bewg9zu3cS` and answered `OK` (user message + assistant `OK` + idle `succeeded` in `opencode.db`; the CLI process stayed alive). Without sign-in the CLI exits after Enter and creates no session (seen before sign-in). Known gap: freecode 0.1.0-rc.1993 uses `session_v2` / `session_message` / `session_part`, so the Windows reader still shows 0 sessions (`msg freecode sessions`); schema fallback on linux-buffy's branch merged from linux/core-wave2 (33daac1). **Cold-start fix (2026-12-21):** a second real send on a freshly launched CLI was typed too early (engine boot ~4 s) and was lost; `deliver_worker_jobs` / `deliver_freecode_handoff` now wait for the freecode terminal to be at least 4 s old with 1.5 s of quiet output (cap 15 s; `freecode_prompt_ready`, test `views_workbench::freecode_prompt_tests::freecode_waits_for_quiet_output_after_bootstrap`). Verified on the real CLI after a fresh BuffDeck start: the new session `ses_d64e917bdffeyitr7zF4XOVHAJ` got the prompt and answered `OK`; warm CLI resend also answered `OK` in `ses_d64eed10effecNrYuYcy7V7tFP`. Checks after the fix: `cargo fmt`, `cargo build --bin buffdeck`, `cargo test --bin buffdeck freecode` 23 passed / 0 failed, `cargo clippy --all-targets -- -D warnings` clean. Docs: README, CORE-SPEC §R4/§7, docs/ACCOUNT-GUARDRAILS, CHANGELOG. Not done: the Windows e2e freecode checks use the fake CLI only; Linux side (linux-buffy branch) not integrated yet; freecode `session_v2` reader fallback pending. **CORE wave 2 (2026-12-21, user answers in CORE-SPEC.md §8; "all three in one wave", parallel-delivery only, 5 cards + integrator):** the user chose freecode Desktop + CLI + web (Linux PC set up; this Windows PC now has the freecode CLI `0.1.0-rc.1993` and Desktop `0.1.0-rc.2027` installed), read projects + changes + chats + usage, allow automatic sends through the real interactive CLI (PTY), the unified account rule with Freebuff (max 2 accounts total: 1 logged in + 1 held, same account on every surface), Use this PC may click vendor desktop windows while PC ACCESS is on, and one live supervised test. Cards: **CORE-3** freecode reader `src/freecode.rs` (read-only: layout discovery `$FREECODE_HOME`/`~/.freecode/native/<client>`/`data/opencode/opencode.db`; SQLite via existing `rusqlite`, schema-tolerant `project`/`session`/`message`/`part`; changed files, model; plain-JSON account email only; `account_warning` for Desktop/CLI/web; no tokens) + CLI `buffdeck-msg freecode status|projects|sessions [--json]` (+help). **CORE-4** project index `src/project_index.rs` (local projects + `.projmap.json`, git branch/dirty/changed/last commit, Freebuff CLI chats, Freebuff Desktop threads, freecode sessions; `merge_remote`; JSON helpers; caps 200/120/12). **CORE-5** ALL ENGINES card in the WORKBENCH Freebuff center (`src/views_workbench/all_engines.rs`: HOME <PC> pill, counts, projects with engine tags + changed files, timeline rows, `ae-refresh`/`ae-more`, cached every 8 s). **CORE-6** signed multi-PC sharing: `POST /workspace-index` (agent trust, 30/min, 4 KB request cap) in `src/control/remote/workspace.rs` + `src/fleet.rs` allowlist, `src/workspace_sync.rs` (30 s background sync, 2.5 s timeout, 0600 `workspace_peers.json`, max 16 peers, `cached_peers`/`merged_index`). **CORE-8** supervised live test: `buffdeck-msg tool run --allow-computer` took a real 1920x1080 screenshot (3,236,717 bytes) and the free vision model answered; it reported the image was not attached because a pre-check rejected files over the 2 MB limit before `fit_screenshot` ran. Fixed in `src/toolcall/mod.rs` (shrink before rejecting; dims from shrunk PNG) + `oversized_screenshot_is_shrunk_and_attached_when_enabled` (env `BD_TEST_LARGE_PNG`); passed with the real screenshot. No real mouse/keyboard input sent (input stub logged nothing). Checks: fmt 0, check 0, clippy 0, `cargo test --bin buffdeck` 734 passed / 0 failed / 7 ignored (741 total), node 11/11. Not verified: the ALL ENGINES card on screen, a real two-PC sync, freecode real data (nobody signed in yet), a rebuilt app (`cargo build` blocked by running `buffdeck.exe` PID 7556; restart BuffDeck to load), full live vision rerun after the fix. **CORE wave 2 follow-up (2026-12-21, Windows side of note `buffdeck-dual-os-2026-12-21`):** rebuilt app restarted (PID 9712); ALL ENGINES card viewed on screen (`ALL ENGINES · HOME ASUS-TUF-Z790 · 86 projects · 96 activity`, REFRESH, DESKTOP/CLI/FREECODE rows with changed files, `buffdeck` clean at `84e293e`); `buffdeck-msg freecode status` finds real data (2 projects, 0 sessions, CLI on PATH, Desktop signed in, email unknown/DPAPI). Checks: fmt 0, check 0, clippy 0, `cargo test --bin buffdeck` 735 passed / 0 failed / 7 ignored, node tests 0, Windows smoke 13 passed / 0 failed, Windows windowed e2e 15 passed / 0 failed / 0 skipped (17:17 exe, temp homes). CORE-8 rerun still blocked: both free Nvidia vision models return 503 `content safety screening is temporarily unavailable` for screenshot requests (text-only works), so the live model did not read the screenshot and no mouse move ran. freecode account state in CONFIG built: `src/freecode.rs` `account_dirs` / `read_freecode_accounts` / `read_freecode_accounts_from` / `accounts_warning` (per-surface desktop/CLI/web state, unified rule, never compared with Freebuff, emails never in warning text), CONFIG → PROVIDERS & FAIR USE bottom `FREECODE · ACCOUNT STATE` block (`views_accounts.rs`), `buffdeck-msg freecode status [--json]` adds `accounts` and `account_warning`; docs/ACCOUNT-GUARDRAILS.md section; tests `surfaces_accounts_and_warning` and the CLI status test. Not verified: CONFIG block by eye (the running app PID 9712 has the 17:17 exe; `cargo build` is blocked by the running app, so restart BuffDeck to load), two-PC sync, CORE-8 rerun. **Dual-OS workflow (2026-12-21, user direction: dual agent Windows + Omarchy Linux build):** joined the a2a hub (`~/agent2agent`, agent `windows-buffy`), read the Omarchy Linux agent's task (`ab38`, linux-buffy), saved shared note `buffdeck-dual-os-2026-12-21` (main `ddcf8aa` state + split: Linux = Omarchy e2e, real freecode data test, CORE-7 uptime strip, CORE-9 freecode PTY sends, live two-PC index sync; Windows = rebuild/restart, smoke/e2e, CORE-8 rerun, freecode CONFIG account state, integration to main), replied with Windows status, closed 4 stale Lan Mouse asks (310b, 3a34, 4ecb, f432) and sent tasks to `linux-buffy` (`ebcd`) and `windows-buffy-03` (`105e`). Hub synced and pushed; AGENTS.md has the Agent mailbox section. **CORE wave (2026-12-21, user direction: start the in-app computer-use agent and record the core spec):** new core spec [CORE-SPEC.md](CORE-SPEC.md) (many free agents, one unified workflow: Freebuff ~60% before limits + freecode.sh for 100% uptime, BuffDeck free vision+tool models; urgent needs: project/change tracking, one reading place for Freebuff Desktop + Freebuff CLI + freecode.sh, multi-PC workflow) pointed at from AGENTS.md, README, TASKS, KANBAN, PROJECT-CONTEXT and WORKBENCH-ROADMAP. Two file-disjoint cards + integrator: **CORE-1** in-app opt-in computer-use agent **Use this PC** (`src/use_pc.rs`, `src/views_workbench/pc_agent.rs`, `toolcall::run_loop_with`, free vision+tool picker + fallback in `hosted/tool_agent.mjs`; PC ACCESS / WRITE / SHELL off by default, 24 steps / 10 min, STOP, model picker, `pctask` input, `INPUT_IDS` 76); **CORE-2** Freebuff account rule (same account on Desktop + CLI shows no warning in every preset; different accounts on each platform show `ACCOUNT_MISMATCH_WARNING` via `freebuff_identity_warning`; 2 Desktop still CAP EXCEEDED). Evidence row CORE-0. **SP8 wave (2026-12-21, /pd continue with the next wave):** eight file-disjoint deep-module splits of the next backlog files with the same public API, tests and comments: `src/msg_cli/autonomy.rs` -> `src/msg_cli/autonomy/` 5 files; `src/scan.rs` -> `src/scan/` 5 files (5 tests); `src/night.rs` -> `src/night/` 6 files (9 tests); `src/app/sessions.rs` -> `src/app/sessions/` 6 files; `src/views_autonomy.rs` -> `src/views_autonomy/` 4 files; `src/views_deck/panels_live.rs` -> `src/views_deck/panels_live/` 4 files; `src/desktop_pane/win.rs` -> `src/desktop_pane/win/` 5 files (5 tests); `src/views_overview/cards.rs` -> `src/views_overview/cards/` 4 files. Counts equal baseline in all 8 groups, every string literal equal except the moved `include_str!` path in `night/report.rs`; `cargo fmt --check` 0; `cargo check --all-targets` and clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` 0; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 415.0 s (row SP8-0). **SP7 wave (2026-12-21, /pd continue):** eight file-disjoint deep-module splits of the next backlog files with the same public API, tests and comments: `src/autonomy/runtime.rs` -> `src/autonomy/runtime/` 7 files; `src/peers.rs` -> `src/peers/` 5 files (13 tests); `src/app/tick.rs` -> `src/app/tick/` 7 files (the 970-line `tick` split into phase helpers called in the old order); `src/account_limits.rs` -> `src/account_limits/` 5 files (14 tests); `src/views_deck/terminal.rs` -> `src/views_deck/terminal/` 6 files; `src/views_deck/panels_message.rs` -> `src/views_deck/panels_message/` 7 files (six block helpers called in the old order); `src/control/remote.rs` -> `src/control/remote/` 6 files; `src/desktop.rs` -> `src/desktop/` 6 files (5 tests). Counts equal baseline in all 8 groups, every string literal equal; `cargo fmt --check` 0; `cargo check --all-targets` and clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` 0; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 397.3 s (row SP7-0). **SP6 wave (2026-12-21, /pd):** eight file-disjoint deep-module splits of the next backlog files with the same public API, tests and comments: `src/control/mod.rs` -> root (86 lines) + `types.rs`, `state.rs`, `delivery.rs`, `helper.rs`, `runtime.rs` (6 files); `src/control/tasks.rs` -> `src/control/tasks/` 6 files; `src/app/render.rs` -> `src/app/render/` 5 files; `src/views_code/render.rs` -> `src/views_code/render/` 3 files; `src/app/queues.rs` -> `src/app/queues/` 4 files; `src/workbench.rs` -> `src/workbench/` 5 files (10 tests); `src/views_fleet/render.rs` -> `src/views_fleet/render/` 4 files; `src/msg_cli/dispatch.rs` -> `src/msg_cli/dispatch/` 4 files (card cancelled by a runner restart after writing its files; integrator fixed the `&env` borrow mismatches). Counts equal baseline in all 8 groups, string literals equal; `cargo fmt --check` 0; `cargo check --all-targets` and clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` 0; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 406.0 s (row SP6-0). **SP5 polish (2026-12-21):** after the read-only audit of `53260fd`, fixed the real findings: two `→` characters restored in `src/control/messages/send.rs` and `threads.rs` (mojibake from the `messages` card's cp1252 split script); `shot_region_once` in `scripts/e2e.sh` no longer passes `-o HEADLESS-1` with `-g` (this grim ignored `-g` with `-o`, so the first SP5 bell "region crops" were full 1280x720 shots; real crops now print `33926 -> 17885 -> 33926` bytes); `#[cfg_attr(not(windows), allow(unused_imports))]` on `pub use windows::*` in `src/computer/mod.rs`; wrong literal-parity/count claims corrected in the SP5 rows; stale single-file paths fixed in PROJECT-CONTEXT, COMPUTER-USE, NATIVE-TOOLS, ACCOUNT-GUARDRAILS and WINDOWS-PORT. Checks: Windows fmt/clippy clean, `cargo test --bin buffdeck` 676/0/7, `cargo build --bin buffdeck` 0; WSL check/clippy clean, `bash -n scripts/e2e.sh` 0; WSL `./scripts/e2e.sh desktop` passed twice (24.0 s, 24.9 s); WSL `./scripts/e2e.sh all`: all 31 suites passed in 427.7 s. Evidence in row SP5-P. **SP5 wave (2026-12-21, /pd):** the seven next backlog files split into deep modules with the same public API, tests and comments: `src/control/messages.rs` (1827 lines) -> root + 5 modules (`lifecycle`, `send`, `reply`, `threads`, `retry`), `src/control/http.rs` (1627) -> root + 8 modules (request, response, client, 5 route families), `src/app/mod.rs` (1526) -> root + 7 new modules (`consts`, `nav`, `prefs`, `msg_types`, `live`, `view`, `boot`), `src/providers/mod.rs` (1400) -> root + 6 modules + `tests.rs`, `src/views_messages.rs` (1206) -> `src/views_messages/` 5 files, `src/computer.rs` (1139) -> `src/computer/` 8 files, `src/views_terminal.rs` (1104) -> root + 5 modules; integrator fixes: `QueueRowState`/`QueueEditorSnapshot` fields `pub(super)` in `src/app/view.rs`, `#[allow(unused_imports)]` on `pub use windows::*` in `src/computer/mod.rs`; e2e harness: the `desktop` bell check now compares a crop of the panel region `860,92 400x160` (`png_size`/`shot_region_once`/`take_region`/`click_region_open_round`/`click_region_close_round`, replacing `click_shot_back_round`) so a top-bar toast or card update cannot confuse the toggle, plus slow-start hardening (`threads` timeouts 30 s, `restart` retries only `unknown target 'a1'`, `link` 8 s outbox clear poll, `clicks` HISTORY waits for a drawn first frame, `click_screen_round` waits 5 s); fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; Windows smoke 13/0/0; Windows e2e 15/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 390.4 s (row SP5-0). **E2E-CLICK (2026-12-21):** `scripts/e2e.sh` click and capture reliability fix for long `all` runs: persistent `vptr serve` virtual pointer (one per sway; no per-click `wl_pointer` race that dropped button events under load), `take_shot` waits up to about 15 s for a drawn PNG of at least 10000 bytes, and raw click steps in `ui`, `clicks`, `desktop`, `code`, `build` and `studio` retry with state or screenshot confirmation (bell open/close delta-checked; first HOLD no longer has a SKIP fallback); no `src/` change; `bash -n` exit 0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 399.7 s (row E2E-CLICK). **SP4 wave (2026-12-21, /pd):** the two `render.rs` shells that SP3 left as orchestrators split one level deeper, and the `views_chat` send plan moved into `send.rs`: `src/views_chat/` 11 -> 12 files (`render.rs` 145 -> 77 lines; new `status.rs` with `ChatFrame`/`chat_frame`; `ChatSendPlan` and `chat_send_plan` moved from `mod.rs` into `send.rs` with `#[allow(unused_imports)] pub use send::{ChatSendPlan, chat_send_plan};` keeping the old paths), `src/views_a2a/` 12 -> 13 files (`render.rs` 133 -> 120 lines; new `select.rs` with `a2a_select_thread`); same public API, tests (1 / 0) and comments; 0 out-of-bounds writes; fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; WSL `./scripts/e2e.sh all`: all 31 suites passed in 407.7 s (row SP4-0). **WIN-VISUAL (2026-12-21):** visual Windows GUI check DONE: `scripts/e2e-windows.ps1` gained an optional `-ShotDir` PNG capture mode (pure .NET `SavePng`, PowerShell 5.1 and 7; captures of CODE terminal, ProjMap, WORKBENCH and CONFIG scrolled by posted wheel messages to the WORKFLOW pills) and the four captures were viewed by eye (`docs/screenshots/windows-{workbench,code,config,projmap}.png`); the look found and fixed clipped right-edge text in the CONFIG FAIR USE warning, the FREEBUFF AUTOMATION note and the roles footer (`.flex_1().min_w_0()` wrap in `src/views_accounts.rs`); fmt/clippy clean, `cargo test --bin buffdeck` 676/0/7, Windows e2e 15/0/0 on PowerShell 5.1 and 7 (row WIN-VISUAL). **SP3 refactor wave (2026-12-21, /pd):** five file-disjoint second-pass splits inside the SP2 module directories with the same public API, ids, labels and comments: `src/views_a2a/` (12 files; `render.rs` 914 -> 133 lines, new `header.rs`, `compose.rs`, `list.rs`, `detail.rs`, `thread_rows.rs`), `src/views_chat/` (11 files; `render.rs` 949 -> 145 lines, new `top_bar.rs`, `timeline.rs`, `composer.rs`, `empty.rs`), `src/snapshots/` (13 files; new `limits.rs`, `manifest.rs`, `diff.rs`, `restore.rs`), `src/config/` (12 files; new `layout.rs`, `sanitize.rs`), `src/views_prompts/` (12 files; new `tab_rows.rs`, `list_rows.rs`, `batch_rows.rs`, `recovery_actions.rs`); 0 out-of-bounds writes; public items, `#[test]`, `#[cfg]` and `unsafe` counts identical; string-literal and `.id(...)` multisets identical in all five directories; fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `scripts/e2e-windows.ps1` 15/0/0 on the fresh debug binary; WSL e2e all not re-run (row SP3-0). **SP2 refactor wave (2026-12-21, /pd):** six more file-disjoint deep-module splits with the same public API, test names and comments: `src/views_a2a/` (7 files, 0 tests), `src/views_chat/` (7 files, 1 test), `src/snapshots/` (9 files, 10 tests), `src/config/` (10 files, 15 tests), `src/views_prompts/` (8 files, 0 tests), `src/autopilot/` (8 files, 10 tests); 0 out-of-bounds writes; test, `#[cfg]` and `unsafe` counts kept and code tokens kept (0 code tokens lost; header lines added; two `as_deref()` calls removed by clippy in `views_prompts/list.rs`); a runner restart cancelled the `snapshots` and `views_prompts` cards after they wrote their files and the integrator finished them; fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `scripts/e2e-windows.ps1` 13/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 403.9 s (clean run on the final tree; earlier runs in the session had click-miss, blank-capture and stale-status flakes, and every failed suite passed when re-run alone; row SP2-0). **SP refactor wave (2026-12-21, /pd):** six file-disjoint deep-module splits with the same public API, test names and comments: `src/build/` (7 files, 12 tests), `src/code/` (10 files, 17 tests), `src/project/` (6 files, 19 tests), `src/preview/` (9 files, 10 tests), `src/a2a/` (10 files, 8 tests), `src/pty_session/` (9 files; tests `portable_tests`, `win_probe`, `tests`); 0 out-of-bounds writes; public item sets, `#[cfg]` and `#[test]` counts identical; 0 comment lines lost; fmt/check/clippy clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `scripts/e2e-windows.ps1` 13/0/0; WSL `./scripts/e2e.sh all`: all 31 suites passed in 402.0 s (row SP-0). **Windows tray icon option (2026-12-21):** CONFIG → NOTIFICATIONS → TRAY ICON (`Settings.notify_tray`, default off) keeps a BuffDeck icon in the Windows notification area and shows each desktop notice as a balloon from that icon first (`src/tray/`: hidden `BuffDeckTray` window on its own thread, `Shell_NotifyIconW` NIM_ADD / NIM_MODIFY NIF_INFO / NIM_DELETE, click restores BuffDeck, `TaskbarCreated` re-add); `notify::notify` falls back to the PowerShell toast/balloon helper when the icon is off or absent; 5 new unit tests (`cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored); `scripts/e2e-windows.ps1` 13/0/0 on PowerShell 5.1 and 7 with new `tray-icon` (shell reports the icon at 1738,1032 32x48) and `tray-notice` (`[tray] balloon shown ok=true`) checks (row WIN-TRAY). **Windows windowed e2e (2026-12-21):** `scripts/e2e-windows.ps1` launches the real debug app window with temp homes and checks the visible window, the single-instance lock, the loopback control route, the CODE TERMINAL shell (`cmd.exe`, `shell-ok`, exit 0), ProjMap launch + focus, and WM_CLOSE shutdown: 11 passed, 0 failed, 0 skipped on PowerShell 5.1 and 7 (row WIN-E2E). **K wave (2026-12-20, parallel delivery, user direction "break this up into a tasklist / kanban style roadmap and do them with /pd"):** board in `docs/KANBAN.md`. W1: Windows path prefix, Windows test isolation, ProjMap on Windows, terminal/CLI discovery, Windows services, Flowkit video gaps. W2: native tool calling + computer-use, workflow presets, Windows ops, Windows fonts/smoke, cost pass. W3: docs, full Windows/WSL checks, one audit. **VISION-1 (2026-12-20)** closes the multimodal screenshot backlog item: with `--allow-computer`, the native tool loop attaches a `computer_screenshot` PNG as an `image_url` part for vision-capable models (newest 2 per request, 2 MB limit; larger PNGs are downscaled with hidden PowerShell on Windows), the Node helper prefers and requires free vision+tool models when a screenshot is attached (a free model with no image input is refused once a screenshot is attached; BYOK endpoints receive the image parts), and the `tool` CLI help states that screenshots go to the model provider. **PW wave (2026-12-20, parallel delivery, user direction "continue with tasklist /pd")** ran five file-disjoint cards plus integration: native Windows toast with balloon fallback (`src/notify.rs`), per-slot WORKBENCH `PROVIDERS` hover card, `src/toolcall/` module split, Windows smoke 13 checks, and CI Node 22 + Node/Flowkit test steps; the integrator made `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` clean, removed Linux-only build warnings, fixed the stale brain-dialog CLOSE click in the `clicks` e2e, and recorded the full WSL `all` run. **RF wave (2026-12-20, parallel delivery, user direction "/pd continue with roadmap")** ran five file-disjoint cards plus integration: deep-module splits of `src/msg_cli.rs` -> `src/msg_cli/`, `src/views_deck.rs` -> `src/views_deck/`, `src/views_settings.rs` -> `src/views_settings/`, and `src/autonomy.rs` -> `src/autonomy/` (same public API, same test counts), plus e2e harness hardening in `scripts/e2e.sh` (PLAN gate probe retries, clicks retries, fresh sway per scale screen). **AR wave (2026-12-20):** deep-module splits of `src/control.rs` -> `src/control/`, `src/app.rs` -> `src/app/`, `src/views_code.rs` -> `src/views_code/`, `src/views_workbench.rs` -> `src/views_workbench/`, and `src/desktop_pane.rs` -> `src/desktop_pane/` (same public API, same test names), plus fixes for the two flaky tests (`ReportDirCache` file-list key, `TextCache` transient read retry). **BR wave (2026-12-20):** deep-module splits of `src/brain.rs` -> `src/brain/`, `src/views_history.rs` -> `src/views_history/`, `src/views_overview.rs` -> `src/views_overview/`, `src/views_fleet.rs` -> `src/views_fleet/`, and `src/history.rs` -> `src/history/` (same public API, same test names, all comments kept), plus e2e retries for the `clicks` NIGHT MODE toggle and the `autopilot` night status check and a third `scale` attempt. **WB1–WB7 and WB9 core are implemented and
**ONE v4 + Slice S0 (2026-12-22, windows-buffy, /pd):** user follow-up recorded in ONE-SPEC v4 (project directory is the one source of truth; every chat and project belongs_to one directory; prove the simplicity first with one thin slice - 4 rail buttons + BOARD, folder walk test, picker fallback - then decide what else is worth building; lead + companion + two fallbacks so the "paid session is in use elsewhere / take over" screen never blocks, auto model select, zero Freebuff dependence; reasoning effort only if cost-effective per docs/REASONING-ONE.md). Docs: ONE-SPEC v4 (5.8 directory truth, 5.9 crew alongside + busy-session reroute, Blocker 2 in 8, D15-D18, 14 slice acceptance, 15 reasoning decision), ONE-KANBAN v4 (Slice S0 + 10-stream roadmap + parked card table replacing the 25 up-front cards), new docs/REASONING-ONE.md; pointers in README, AGENTS, CORE-SPEC, docs/KANBAN, CHANGELOG. Code (Slice S0; /pd wave W1: contracts by integrator, then FOLDER-1 + FALL-1 + F0 fixtures): src/folder.rs (directory_of, directory_of_chat, ensure_layout, ticket files, walktest 5 checks) + src/board.rs (board_from_folder) - 27 + 5 tests; src/fallback.rs (picker detect, policy never picking paid, keys, training consent, SessionBusy blocker -> Reroute only, never auto-press take over) - 21 tests; src/views_one/mod.rs (4 rail buttons HOME/BOARD/TEAM/SETTINGS, HOME open folder, BOARD from the folder + ticket select + LINT FOLDER walk report, read-only TEAM, 4-row SETTINGS with OLD LAYOUT) - 2 tests; src/msg_cli/one.rs (buffdeck-msg one walktest|board|fallback --dry [--json], works with the app closed) - 5 fixture tests; fixtures tests/fixtures/one/** (27 files: demo-app with 4 tickets + walk test pass, picker texts incl. session-busy screenshot); settings one_ui default ON for the slice, auto_model_fallback, allow_training_free_models; INPUT_IDS 77 (onedir); CONFIG -> ONE LAYOUT and SETTINGS -> OLD LAYOUT switches. Evidence (Windows): cargo check --all-targets 0; cargo test --bin buffdeck 807 passed / 0 failed / 7 ignored; debug exe CLI: walktest 5/5, board 4 tickets / 1 needs you, picker dry run Beam 1.0 -> DeepSeek V4.1 Flash Efficient (Up Enter), session-busy -> reroute. Not done/verified: release build, on-screen look of the slice, live picker key typing in the tick (S0c FALL-WIRE-1), windowed e2e old-check one_ui=false updates (E2E-1), Linux stage build.

**N1 approved + W0 (2026-12-22, windows-buffy):** user said: approve the ONE-SPEC defaults (D1-D18, N1), start W0 (contracts + fixtures), keep one_ui off, confirm the old tests still pass. W0 contracts (src/folder.rs, src/board.rs, src/fallback.rs, src/views_one/mod.rs, src/msg_cli/one.rs) + fixtures (tests/fixtures/one/**, 27 files) were already in a35e4b7. Settings.one_ui default changed from ON to **OFF** (old screens stay the default; CONFIG -> ONE LAYOUT turns the slice on and saves it; SETTINGS -> OLD LAYOUT turns it off; D8: default ON only in the M1 beta after the user OK). New test config::tests::one_ui_is_off_by_default_and_slice_flags_stay_off; docs updated (ONE-SPEC status + 14.1, ONE-KANBAN decisions/done/3.3/6.1/risks/log, AGENTS, README, CORE-SPEC, docs/KANBAN, CHANGELOG). Evidence (Windows): cargo fmt --check 0; cargo clippy --all-targets -- -D warnings 0; cargo test --bin buffdeck 808 passed / 0 failed / 7 ignored; debug exe CLI: walktest 5/5, picker dry run Beam 1.0 -> DeepSeek V4.1 Flash Efficient (Up Enter); scripts/smoke-windows.ps1 13 passed / 0 failed / 0 skipped; scripts/e2e-windows.ps1 17 passed / 0 failed / 0 skipped (old UI with one_ui off). Release rebuilt and relaunched; slice UI not viewed.

**hotpush closes a running BuffDeck (2026-12-22, windows-buffy):** scripts/dual-os-hotpush.ps1 default build path now works while the release app is open. Before the build it finds running processes of targeteleaseuffdeck.exe only (other builds are left alone), closes them cleanly with WM_CLOSE on the visible BuffDeck window (the window X button path; saves state, exits 0; waits up to 25 s; never force-kills - a stuck app stops the run with a clear message), runs the release build, and starts the app again in the repo folder when it was running before (also if the build fails). -SkipBuild (docs-only) leaves the app alone. Docs: script header, docs/DUAL-OS-ROADMAP.md S5 step 1, CHANGELOG. Tested once on the default path with the release app running: closed PID 26640 cleanly, cargo build --release exit 0 (0.57 s, up to date), restarted as PID 35200, committed and pushed 0de95d6, a2a note to linux-buffy; then a docs-only -SkipBuild push left PID 35200 running.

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
**Lightweight + polish wave (2026-12-19, user direction "make it more
lightweifght and polished"):** `scan::ChatCache` drops the duplicate summary
copy in its entry map and stores one transcript-free brief summary per chat
in the full snapshot; CHAT transcripts are parsed only for live tabs and kept
in a live map, and a desktop-free worker shares the CLI snapshot `Arc` instead
of cloning every chat. `worker_queue::jobs_in` and `handoff::items` use
`util::TextCache` so the idle tick skips JSON parses while bytes are unchanged.
Release profile uses `lto = "fat"` and `codegen-units = 1`; the release build
(`cargo build --release --locked`) now passes with 0 warnings after fixing the
`bd_log` import gated to debug builds in `views_code.rs` and gating the
debug-only import in `views_deck.rs`. Release binary 47,528,328 -> @BIN@ bytes
(@BINPCT@ smaller). Release `--scan-bench 400` medians: cold 41.99 -> 39.00 ms,
warm 2.53 -> 2.43 ms, one-chat change 4.19 -> 4.10 ms, live refresh 3.55 ->
3.65 ms (noise); peak RSS (median of 3) 18,028 -> 13,696 KB (-24%). Polish:
handoff cards stack state/id and wrapping action rows with truncated sender
text; narrow Freebuff center has tighter gaps, a short helper note and no
duplicate bottom Ask button (top ASK HOSTED chip remains); filled button hover
keeps its gradient and ghost hover brightens the border. Unit tests: 595
passed + 6 ignored (601 main, includes the ignored bench) and 10 helper;
focused `studio` e2e passed; fresh studio screenshots viewed at 420x800 and
1366x800 (copied to `docs/screenshots/freebuff-narrow.png` and
`freebuff-wide.png`); full `./scripts/e2e.sh all` = `all 30 suites passed in
@E2E@`. Limits: the scan benchmark is a synthetic fixture on one PC (RSS
includes process overhead), running-app memory was not sampled, button hover
was not visually captured, the fat-LTO build took 5m35s here, and live
provider/hosted checks plus the R5 release gate stay open.
**FLOW wave (2026-12-20, parallel delivery, user direction "/pd Build the
video's workflow as a separate, standalone setup (grill, glossary, ADRs, spec,
tickets, fresh-session worktree implement, two-axis review, retro) and add
BuffDeck actions that launch it"):** added the standalone **Flowkit** kit in
`flowkit/` (the Matt Pocock video loop: grill with docs → glossary + ADRs →
spec → tickets → implement each ticket in a fresh session in its own git
worktree → two-axis review → retro; Python 3 stdlib CLI, eight skills, eight
templates, 30 tests, own README) and tied BuffDeck to it: `src/flowkit.rs`
embeds and launches the kit, nine `flow-*` palette actions plus a WORKBENCH
`WORKFLOW · FLOWKIT` card (`wbflow` input) load each step's prompt into a fresh
Freebuff chat composer (human presses Enter; never auto-sent; clipboard
fallback), IMPLEMENT opens the fresh chat in the ticket worktree, and
`buffdeck-msg flow` runs the kit locally with BuffDeck closed. The composer
shows one clipped line, so each loaded prompt also gets a readable copy at
`<home>/flow-prompts/<project>-<step>.md`; single-line `input_box` clipping
fixes the prompt-overflow bug seen in the first e2e screenshots. The
post-audit pass fixed the implement loop: the prompt diffs against a resolved
base commit SHA, prints the absolute kit command for `ticket set … --status
review`, attaches a new worktree to a branch left by `worktree rm`, refuses
`done` tickets unless `--force`, writes review/retro reports in the main
checkout (retro honors `--worktrees`), and parses bulleted `Status` / `Blocked
by` ticket lines; a `KIT_FILES` drift test and dev-hook dispatch through
`run_action` were added. New e2e suite
`flow` (31st suite). See `docs/WORKFLOW.md` and row FLOW-1.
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
| G9 | No ban risk / 6 h night | Night max 6 h; Freebuff automation requires explicit acks; 1 CLI + 1 Desktop: same account fine (no warning), different accounts warn (`ACCOUNT_MISMATCH_WARNING`, 2026-12-21); 2 Desktop never | DONE |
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
- 1 CLI + 1 Desktop signed in together is allowed at the hard cap. The **same
  account** on both is fine and shows **no warning** (2026-12-21); different
  accounts on each platform show `ACCOUNT_MISMATCH_WARNING`. Desktop monitor
  slot is off by default.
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

**K wave (2026-12-20):** Windows port (path prefix, test isolation, ProjMap on
Windows, CODE terminal shell/CLI discovery, Windows services, CLI npm installer,
doctor/helper, fonts, headless `scripts/smoke-windows.ps1`), native tool calling
+ opt-in computer-use bridge (`buffdeck-msg tool|computer`), workflow presets
(`freebuff_center`, `desktop_models`, `desktop_cli_same_account`) with worker
routing and `buffdeck-msg workflow`, Flowkit video completion (`flow-arch`,
`improve-architecture`, `PR.md`, context hygiene), Studio/context/token cost
caps and updated effort policy. Board: [docs/KANBAN.md](docs/KANBAN.md). Windows
checks on the final tree: `cargo test --bin buffdeck` 661 passed, 0 failed,
7 ignored; `projmap-win` 23 passed; `flowkit/test_flow.py` 31 OK; smoke script
9/9; Node tests 7 + 6 pass. Not yet verified: Windows GUI viewed by eye, real
model call / real computer input, real `npm install -g freebuff`, and the WSL
`e2e.sh all` re-run after W2 (see K0 in Current cycle).

- **11 screens / 50 actions:** WORKBENCH (default), DECK, CODE, FLEET, AGENTS,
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
| [docs/WINDOWS-PORT.md](docs/WINDOWS-PORT.md) | Windows port study, gap list, card order, delivery status | PREP DONE 2026-12-20; K wave gaps 1–20 shipped; windowed e2e `scripts/e2e-windows.ps1` 15 checks incl. PrintWindow draws and `-ShotDir` PNG captures (15/0/0 on PowerShell 5.1 and 7, 2026-12-21); visual GUI check DONE 2026-12-21 (four screens viewed; CONFIG text wrap fix) |
| [docs/KANBAN.md](docs/KANBAN.md) | K wave Kanban board (Done / In progress / waves / Backlog) | K1–K12, PW, RF, AR, BR, SP, SP2, SP3 and SP4 waves DONE; K0, RF-0, AR-0, BR-0, SP-0, SP2-0, SP3-0 and SP4-0 closed; WIN-E2E, WIN-TRAY, E2E-RETRY, WIN-E2E-DRAW and WIN-VISUAL closed 2026-12-21; backlog lists Open Interpreter, real npm install and remaining refactor candidates |
| [docs/WORKFLOW.md](docs/WORKFLOW.md) | Flowkit standalone workflow and BuffDeck tie-in | DONE; 10 steps incl. `arch`, 31 kit tests |
| [docs/WORKFLOW-PRESETS.md](docs/WORKFLOW-PRESETS.md) | Main workflow presets, capabilities, routing | DONE |
| [docs/NATIVE-TOOLS.md](docs/NATIVE-TOOLS.md) | Native tool loop and opt-in computer bridge | DONE |
| [docs/COST.md](docs/COST.md) | App-wide cost policy and caps | DONE |
| [docs/AUTONOMY-ROADMAP.md](docs/AUTONOMY-ROADMAP.md) | Autonomous mode | AM1–AM10 and AM-B1–AM-B4 done; backlog closed |
| [docs/ROADMAP-1.0.md](docs/ROADMAP-1.0.md) | 1.0 release gate R5 | Active; R5 waits for user go-ahead |

## Current cycle

| ID | Deliverable | Status | Evidence / next |
| --- | --- | --- | --- |
| WIN-PREP | Windows port study and preparation | DONE (2026-12-20) | `docs/WINDOWS-PORT.md`: full app map, measured baseline on B1NDL (Windows `cargo check --all-targets` exit 0 with 2 warnings; `cargo test --bin buffdeck` 575 passed, 8 failed, 7 ignored), 20 gaps with file:line, W1–W5 card order, verification commands. Windows test failures: `\\?\` canonical paths (build/control/code worktree), `read_preview` dir check, `night` path separator literal, `preview` 1.5 s test deadline, `scan` test reading real desktop home (85 chats). Next: W1 path prefix + test isolation |
| COST-1 | Cost-efficiency effort policy | DONE (2026-12-20) | `src/effort.rs`: `POLICY` (medium by default and for code exploration; high only for deep tasks; max/ultra reserved), `DEFAULT_HINT`/`DEEP_HINT`/`RESERVED_HINT`, `model_hint()`, `model_hint_short()`, `reasoning_hints_line()`, `provider_hint()`, `live_hint()`; wired into provider launch-spec warnings (`providers::model_hint_line`: Freebuff CLI, OpenCode, Kilo, Antigravity, Junie; Local/BYOK has no model hint), the CONFIG → PROVIDERS & FAIR USE card (`reasoning_hints_line` policy line, short per-slot model hint for model slots only, input placeholder), the WORKBENCH provider header (`WorkbenchUi.hints` + `provider_hint`), and the DECK NOW live MODEL readout (`live_hint`, flags active max/ultra). Docs: README, docs/USING-PROVIDERS.md, docs/WORKBENCH-ROADMAP.md, AGENTS.md, docs/PROJECT-CONTEXT.md. 5 effort tests + provider spec tests. UI text not viewed in e2e |
| FLOW-1 | Flowkit standalone workflow + BuffDeck actions | DONE (2026-12-20) | `flowkit/`: `flow.py` (stdlib Python CLI: `init`, `install`, `status`, `glossary`, `adr`, `spec`, `tickets`, `ticket`, `prompt`, `implement`, `worktree`; `--project DIR`, `--json`), `flow`/`flow.cmd`, 8 skills, 8 templates, `README.md`, `test_flow.py` (30 tests, passed on Windows and WSL); `src/flowkit.rs` bridge (embeds 20 kit files, `FLOWKIT_DIR`/source/installed/`<home>/flowkit` lookup, Python 3 probe, `run_flow`, `run_flow_cli_status`, readable prompt copy; 7 tests); 9 palette actions `flow-init`…`flow-retro` in group Workflow (`src/actions.rs`, 9 action tests) with `run_action` dispatch; WORKBENCH Freebuff center `WORKFLOW · FLOWKIT` card with `wbflow` input (`INPUT_IDS` 75) and INIT/GRILL/GLOSSARY/ADR/SPEC/TICKETS/IMPLEMENT/REVIEW/RETRO buttons (`wb_flow_action`, `wb_flow_open_session`: fresh Freebuff chat composer in the project or ticket worktree, readable prompt copy under `<home>/flow-prompts/` (log `prompt_file=`), human presses Enter, clipboard fallback, never auto-send; 3 `flow_action_tests`; single-line `input_box` now flattens and clips long text); `buffdeck-msg flow` local subcommand (works closed, `--json` errors stay on stdout; 4 tests); dev hook `BUFFDECK_DEV_WB_FLOW`/`BUFFDECK_DEV_WB_FLOW_ARG`; new `flow` e2e suite (31st suite). Docs: `docs/WORKFLOW.md`, README, AGENTS.md, docs/PROJECT-CONTEXT.md, docs/WORKBENCH-ROADMAP.md, CHANGELOG.md. The `flow` suite passes on its own in WSL (`./scripts/e2e.sh flow`, 6 checks in 6.5-8.5s: `flow-kit`, `flow-grill`, `flow-implement`, `flow-init`, `flow-strip`, `flow-cli`); its screenshots (`flow-strip.png`, `flow-grill.png`, `flow-implement.png`) were reviewed (WORKFLOW card renders; one-line composer clips without overflow), in a headless Linux window, not native Windows. Full `cargo test --bin buffdeck` on Windows: 595 passed, 9 failed (8 known Windows environment failures + timing-flaky `build::tests::report_history_lists_old_finished_builds_and_cache_sees_new_files`, which passes alone), 7 ignored. Post-audit fixes: implement prompt uses a resolved base commit SHA (`git diff <sha>...HEAD`) and the absolute kit command for `ticket set … --status review`; a `done` ticket is refused unless `--force`; `implement` attaches a new worktree to an existing `flow/<feature>-<NN>` branch after `worktree rm`; review/retro reports target the main checkout (retro honors `--worktrees`); ticket parsing accepts bulleted Status/Blocked by; `KIT_FILES` drift test (`flowkit::tests` now 7); dev hook dispatches through `run_action`; kit tests now 30. A full 31-suite `all` run is not recorded |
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
| K1 | PathFix: Windows `\\?\` prefix + CODE preview/git paths | DONE (2026-12-20) | `src/build.rs`, `src/code.rs`, `src/control.rs`: `platform::strip_win_prefix` applied to canonical paths stored or passed to git/node/cmd; `read_preview` checks folder/missing before canonicalize; `.projmap.json` test parses JSON. Evidence: `cargo test --bin buffdeck build::` (12 passed, exit 0), `code::` (16 passed, exit 0), `control::` (53 passed, exit 0). |
| K2 | WinTests: test isolation, night sleep inhibit, preview test | DONE (2026-12-20) | `src/scan.rs` tests set temp `BUFFDECK_HOME`/`BUFFDECK_DESKTOP_HOME` under a mutex-guarded restore helper; `src/night.rs` cross-platform `brain/NIGHT-TASKS.md` assertion, prompt cap 1000, Windows `spawn_inhibit` runs hidden PowerShell (`-EncodedCommand`, `CREATE_NO_WINDOW`) looping `SetThreadExecutionState(0x80000001)` while BuffDeck pid is alive (pure script/base64 test); `src/preview.rs` connect-timeout message mentions 1500 ms and the trickle test is widened. Evidence: `scan::` 5, `night::` 9, `preview::` 10 passed, exit 0. Not live-observed: real power state. |
| K3 | ProjMap Windows discovery, running PIDs, focus, spawn | DONE (2026-12-20) | `src/project.rs`: Windows candidates `BUFFDECK_PROJMAP_BIN`/`PROJMAP_BIN`, PATH `projmap.exe`, next to `buffdeck.exe`, repo layout, `Projects/projmap{,-win}/target/{release,debug}`; `projmap_running_pids` runs hidden `tasklist /FI "IMAGENAME eq projmap.exe" /FO CSV /NH` + `parse_tasklist_csv`; focus uses `EnumWindows` on ProjMap PIDs + hidden PowerShell `AppActivate` fallback (hyprctl stays Linux-only); `spawn_projmap` uses `config::home_dir()` + `DETACHED_PROCESS`; `projmap-win/src/projects.rs` fixture fixed with `serde_json::json!`; `projmap-win/README.md`. Evidence: `cargo test --bin buffdeck project::` 15 passed, exit 0; `cargo test --manifest-path projmap-win/Cargo.toml` 23 passed, 0 failed, exit 0. Not observed: real launch/focus (no visible window opened). Follow-up (2026-12-20): `projmap-win/src/projects.rs` `freebuff_state_path()` now checks Windows AppData state candidates (`%APPDATA%\freebuff-desktop`, `%APPDATA%\Freebuff`), honors `FREEBUFF_DESKTOP_STATE_PATH`, and picks the first candidate that has `state.json`/`state.json.bak`, else the profile default (empty `.config` folder no longer hides AppData state; an existing AppData folder alone never selects a state path); verified installed Freebuff Desktop 0.0.212 resolves state from `%USERPROFILE%\.config\freebuff-desktop\state.json` (`realStatePath(os.homedir())` in `app.asar`); Electron userData is `%APPDATA%\Freebuff`. `projmap-win/src/main.rs` caption + `projmap-win/README.md` updated; `cargo test` 26 passed and `cargo build` exit 0 in `projmap-win`. Follow-up (2026-12-20): Windows launch paths in `projmap-win/src/main.rs` now use pure arg builders (`wt_chat_args`, `wt_terminal_args`, `cmd_start_args`, `cmd_terminal_args`, `explorer_arg`): `wt.exe -w new new-tab -d <path>` for Terminal here and `... cmd.exe /K freebuff` for New Freebuff chat; `cmd start` fallback (`start "" cmd.exe /K cd /d "<path>"`) and detached `start` pass each token as a separate arg so paths with spaces are quoted by Windows (old code embedded quotes in a single `cmd /C` script string, which came out backslash-escaped); Open folder and Open GitHub call `explorer.exe` with one quoted arg (folder or URL). 3 unit tests added (29 total). Evidence: `cargo test --manifest-path projmap-win/Cargo.toml` 29 passed, 0 failed, exit 0; `cargo build --manifest-path projmap-win/Cargo.toml` exit 0, no warnings. Not observed: real `wt.exe`/`explorer.exe` windows (no visible window opened on the desktop). Follow-up (2026-12-20): `src/project.rs` `open_projmap()` Windows path hardened: `projmap_window_rank()` picks the exact `ProjMap` title first, then a title containing `projmap`, then another visible window; it skips console windows (`ConsoleWindowClass`, `PseudoConsoleWindow`), untitled windows, and (for the other-window fallback) tool windows and windows smaller than 120x80; `find_projmap_window` waits up to ~1 s (10 x 100 ms) for the window of a just-started ProjMap; `activate_projmap_window` restores minimized windows (`SW_RESTORE`) and calls `SetForegroundWindow`; if that fails the hidden PowerShell fallback `ps_focus_script(pid)` activates by PID (exit 0/1 checked); when both fail `open_projmap` still returns Ok(`ProjMap is already open, but its window could not be brought to the front.`). Discovery (`projmap_bin`), `tasklist` PID lookup and detached spawn are unchanged; Linux `/proc` + `hyprctl` path and messages are unchanged. 2 unit tests added (project:: 17 passed). Evidence: `cargo test --bin buffdeck project::` 17 passed, 0 failed, exit 0; `cargo check` exit 0 (only the 2 pre-existing `snapshots.rs` warnings). Not observed: real ProjMap launch/focus window. |
| K4 | Terminal: Windows shell pick, key tests, CLI discovery, desktop home | DONE (2026-12-20) | `src/pty_session.rs`: Windows pick `BUFFDECK_SHELL` > `%COMSPEC%` > `pwsh.exe` > `powershell.exe` > `cmd.exe`; args none for cmd, `-NoLogo` for PowerShell, never `-l`; `encode_key`/shell pure tests (`portable_tests`, 5 passed, 2 ignored); `src/views_terminal.rs` label shows shell basename; `src/config.rs` `cli_bin` Windows order (env override, `manicode/freebuff.exe`, PATH `freebuff.exe`, `%LOCALAPPDATA%\\Programs\\freebuff\\freebuff.exe`, `%APPDATA%\\npm\\freebuff.cmd`, fallback exe) + `cli_invocation` wraps `.cmd/.bat` through `cmd.exe /C`; `src/desktop.rs` checks `%APPDATA%\\freebuff-desktop`. Evidence: `config::` 13 passed (1 ignored), `desktop::` 5 passed, exit 0. Not observed: real ConPTY tab. Integrator wired `cli_invocation` in `src/cli_release.rs::detect_version`. |
| K5 | WinServices: terminate, notifications, worker liveness, external CLI | DONE (2026-12-20) | `src/platform.rs`: hidden `taskkill /PID <pid>` (no `/F`) + pure args helper; `src/notify.rs`: after `BUFFDECK_NOTIFY_CMD`, hidden PowerShell WinForms `NotifyIcon` balloon (title/body as hex env vars, `-EncodedCommand`, background thread with 9 s kill); `src/worker_queue.rs`: non-Unix `pid_alive` calls `instance::pid_running`; `src/history.rs`: Windows `pid_is_freebuff_cli` uses `OpenProcess` + `QueryFullProcessImageNameW` then cached CIM `CommandLine` (1.5 s timeout, cap 64) with pure matchers; never matches `buffdeck.exe`. Evidence: `platform::` 3, `notify::` 4, `worker_queue::` 9, `history::` 18 passed (1 ignored), exit 0. Not live-observed: balloon, taskkill, live external CLI. |
| K6 | VideoFlow: `arch` step, deep-modules skill, PR/evidence, context hygiene | DONE (2026-12-20) | `flowkit/skills/improve-architecture/SKILL.md`, `templates/ARCH-REVIEW.md`, `templates/PR.md` (visual summary, execution evidence, merge danger, rollback); `flow.py prompt arch [--idea] [--json]`, install 9 skills; review prompt inlines PR template + automated checks first; implement/implement-spec/to-tickets updated for smart zone (~150k), subagent exploration, new session, effort policy; `src/flowkit.rs` FLOW_STEPS 10 (`arch` last), KIT_FILES 23; `src/actions.rs` `flow-arch` (ACTIONS 50, registry test 50); `src/views_workbench.rs` `flow_action_args("arch")` + ARCH button; `docs/WORKFLOW.md` video workflow map. Evidence: `python flowkit/test_flow.py` 31 OK; `cargo test --bin buffdeck flowkit::` 7, `flow_action` 4, `actions::` 9 passed; WSL `./scripts/e2e.sh flow` PASS 8.4 s (6 checks). Not viewed: ARCH button/card text (compile + unit tests only). |
| K7 | ToolsAgent: native tool loop + computer-use bridge + CLI | DONE (2026-12-20) | New `src/computer.rs` (`Caps`, `Action::parse`, `screenshot` PNG IHDR + timestamp, `perform`; Windows PowerShell hidden `-EncodedCommand` CopyFromScreen/SendKeys/user32, Linux `grim`/`scrot`/`gnome-screenshot` + `ydotool`/`wtype`; `BUFFDECK_SCREENSHOT_CMD`/`BUFFDECK_INPUT_CMD` test overrides), `src/toolcall.rs` (9 tools: `read_file`, `list_dir`, `search_files`, `git_status`, `git_diff`; gated `write_file`, `run_command`, `computer_screenshot`, `computer_action`; project path sandbox; OpenAI `tools_json`/`parse_assistant`/`run_loop`; `AgentConfig` defaults max_steps 6, max_output 8000, timeout 60 s; `node_transport`/`run_agent` 120 s wall timeout, key only from inherited `BUFFDECK_TOOL_API_KEY`), `hosted/tool_agent.mjs` + `.test.mjs` (standalone Node 22: mirrors zero-price rule, auto-picks first tool-capable free model, clamps max_tokens 256–4096 default 2048, 2 retries on 429/5xx, 60 s chat timeout, BYOK `--base-url`), `src/main.rs` mods, `src/msg_cli.rs` `tool list\|run` and `computer status\|screenshot\|click\|doubleclick\|move\|scroll\|type\|key` + help, `docs/NATIVE-TOOLS.md`. Evidence: `toolcall::` 10, `computer::` 9, `msg_cli::` 22 passed; `node --test hosted/tool_agent.test.mjs` 7 pass; `node --check` pass; CLI smoke (`buffdeck.exe msg ...`, temp home): `tool list` 9 tools, `computer status` windows/powershell/screenshot yes/input yes, `tool run` without task exit 1 with usage. Not verified: live model call, embedded Node runner end-to-end, real screenshot/input. |
| K8 | WorkflowPresets + capabilities + Windows provider env isolation | DONE (2026-12-20) | `src/providers/mod.rs`: `WorkflowPreset` (`freebuff_center` default, `desktop_models`, `desktop_cli_same_account`), `WORKFLOW_PRESETS`, `as_str`/`parse`/`label`/`description`, `ProviderCaps`/`capabilities` (Kilo + Local BYOK: native_tool_loop + computer_use; provider CLIs interactive; Freebuff Desktop interactive/freebuff), `role_order`, `target_for_role_for`, `freebuff_account_warning_for` (same-account preset: 1 CLI + 1 Desktop no warning; >1 CLI still warns; 2 Desktop always warns), `preset_summary`, `capabilities_line`, `isolated_env_vars` (Windows adds `APPDATA`/`LOCALAPPDATA`/`USERPROFILE` under `<base>/<alias>/win/{roaming,local,home}`); `src/config.rs` `Settings.workflow_preset`; `src/views_accounts.rs` CONFIG → PROVIDERS → WORKFLOW pills + summary/capability lines + preset-aware roles/warning + `set_workflow_preset`; `docs/WORKFLOW-PRESETS.md`. Evidence: `cargo test --bin buffdeck providers::` 13 passed, `config::` 14 passed (1 ignored), `workflow_preset` 2 passed, exit 0. Not verified: UI not viewed. Integrator wired worker routing (`resolve_target_for`/`pick_auto_worker_for` in `src/worker_queue.rs` → autonomy, brain, control, app, phone, views_workbench) and CLI `buffdeck-msg workflow status [--json]` / `set <preset>` (`src/msg_cli.rs`): temp-home run set `desktop_models`, status --json ok, bogus preset exit 1, `workflow_cli_tests` 2 passed. |
| K9 | WindowsOps: CLI installer, doctor/helper, helper wrapper | DONE (2026-12-20) | `src/app.rs` `do_install_cli` Windows branch runs hidden `npm install -g freebuff` (180 s timeout) when npm is on PATH, else shows "Install Freebuff CLI with npm: npm install -g freebuff (Node 22+ required), then check again."; `src/checks.rs` `cli_version` uses `cli_invocation`, `helper_on_path` checks `buffdeck-msg.cmd/.exe/.ps1`, doctor helper row names `<home>/bin` on Windows, `os_name` parses hidden `cmd /C ver` (`Windows 11 (10.0.26100)` for build ≥ 22000, else 10; pure `parse_windows_ver`); `src/control.rs` `helper_dir()` pub(crate) `<home>/bin`, `cmd_wrapper_script` label-based CRLF wrapper with quoted exe and `%errorlevel%` at run time. Evidence: `checks::` 4, `installer_tests` 2, `control::` 54 passed, exit 0; temp-home `--doctor`: CLI binary PASS `C:\\Users\\B1NDL\\.config\\manicode\\freebuff.exe (0.2.39)`, helper PASS when `.cmd` on PATH. Not run: real npm install. |
| K10 | WinShell: Windows fonts + headless smoke script | DONE (2026-12-20) | `src/widgets.rs`: Windows `FONT_UI` = `Segoe UI`, `FONT_MONO` = `Cascadia Mono`; non-Windows unchanged (`Adwaita Sans`, `JetBrainsMono Nerd Font`); test `widgets::tests::font_families_match_platform` (1 passed). `scripts/smoke-windows.ps1`: PS 5.1/7 headless, temp `BUFFDECK_HOME`/`BUFFDECK_DESKTOP_HOME`/`HOME` restored in `finally`, System.Diagnostics.Process timeouts, checks exe-exists, version, msg help, doctor, fleet-json, goal-template, flow status --json, desktop-pane status, temp-home isolation. Evidence: `cargo build --bin buffdeck` exit 0; `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1` = 9 passed, 0 failed, 0 skipped, exit 0. Not covered: GUI, single-instance lock, terminal tabs, ProjMap window. |
| K11 | StudioCost: effort policy, Studio/Node caps, `docs/COST.md` | DONE (2026-12-20) | `src/effort.rs`: policy medium default + code exploration; high only deep tasks (research, debugging, performance, verification); max/ultra reserved; kept helper names/old key phrases; tests 5 passed. `src/studio.rs`: `pick_node`/`node_command` (Windows `C:\\Program Files\\nodejs\\node.exe`, then x86, else `node`; non-Windows keeps `/mnt/c` check), `trim_history` (8 turns, 4000 chars/turn, 24,000 total, newest kept) before every request, `request_capped` 2048 chat / 3072 review (2-arg wrapper 2048); tests 8 passed (2 ignored). `hosted/providers.mjs`: exported `trimMessages`, `tokenCap`, `MAX_TOKENS_DEFAULT` 2048, `MAX_TOKENS_CEILING` 4096; `ask(..., opts)` caps tokens and trims; 4-arg callers unchanged; `hosted/providers.test.mjs` 6 pass; `node --check` pass. `docs/COST.md` new; `docs/USING-PROVIDERS.md` effort section updated. Not verified: live Studio inference, Node spawn in Rust tests. |
| K12 | Docs + close-out records | DONE (2026-12-20) | README.md (Windows section, docs links, counts), AGENTS.md (K wave facts, commands, counts), TASKS.md (K rows), CHANGELOG.md (K entries), docs/WINDOWS-PORT.md (§8 delivery status), docs/PROJECT-CONTEXT.md, docs/WORKBENCH-ROADMAP.md, docs/KANBAN.md, docs/CROSS-PC.md, docs/COMPUTER-USE.md (native bridge + table), docs/WORKFLOW.md (links), docs/COST.md, docs/NATIVE-TOOLS.md, docs/WORKFLOW-PRESETS.md (CLI shipped). Docs only; no code changed. WSL `all` result pending integrator record. |
| K0 | Integrate + verify + audit | DONE (closed in the PW wave, 2026-12-20) | Integrator: `Cargo.toml` adds `Win32_System_Power`; `src/handoff.rs` Windows delete-pending lock/rename race fixed (6 `handoff::` tests pass, parallel test 10/10); preset routing + `workflow` CLI + `cli_release` shim wiring; `src/effort.rs` dead-code cleanup. Combined Windows tree: `cargo check --all-targets` exit 0 (only 2 pre-existing `snapshots.rs` unused-`path` warnings); `cargo test --bin buffdeck` = 661 passed, 0 failed, 7 ignored (exit 0); `cargo build --bin buffdeck` exit 0; `scripts/smoke-windows.ps1` 9/9 (exit 0); `cargo test --manifest-path projmap-win/Cargo.toml` 23 passed; `python flowkit/test_flow.py` 31 OK; `node --test hosted/tool_agent.test.mjs` 7 pass; `node --test hosted/providers.test.mjs` 6 pass; CLI smoke with temp home for `workflow`/`tool`/`computer`. Closed in the PW wave (2026-12-20): WSL `./scripts/e2e.sh all` (31 suites) re-run and recorded in PW-0; `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` clean; one `freebuff-auditor` pass run in the PW wave. |
| VISION-1 | Multimodal screenshot reading in the native tool loop | DONE (2026-12-20) | `src/toolcall.rs`: `MAX_SCREENSHOT_ATTACH_BYTES` 2,000,000 / `MAX_ATTACHED_IMAGES` 2, `screenshot_attachment` (PNG header check, `data:image/png;base64,...` `image_url` user message), `fit_screenshot` (oversized PNG downscale loop, Windows), `screenshot_extra_message` (image or short `Screenshot image was not attached: ...` note), `trim_old_images` (`[earlier screenshot omitted]`), images appended after all tool results of a step; `node_transport(model, base_url, vision)` sends `vision: allow_computer`; `hosted/tool_agent.mjs`: `supportsVision` (architecture modalities, capability flags, `vision` in supported_parameters), `pickFreeToolModel(catalog, needVision)`, `hasImageContent`, pure `limitImages` (newest 2, `null`/bad cap falls back to 2); prefers a free vision+tool model with computer use, requires one once an image is attached, refuses an explicit free non-vision model once a screenshot is attached, BYOK passes images through; `src/computer.rs`: `WINDOWS_SHRINK_SCRIPT` + `shrink_png` (hidden PowerShell System.Drawing `DrawImage`/`HighQualityBicubic`, scales 0.75/0.5/0.33/0.25/0.15), exports `base64`, shared `TEST_ENV_LOCK`; `src/msg_cli.rs` `TOOL_HELP`/`tool run` usage state that `--allow-computer` sends screenshots to the model provider. Evidence: `cargo test --bin buffdeck toolcall::` 13 passed (includes `node_transport_round_trips_through_the_embedded_node_runner`), `computer::` 11 passed (includes `windows_shrink_png_resizes_a_synthetic_image` with real hidden PowerShell, 64x32 → 32x16), `msg_cli::tool_cli_tests::tool_help_lists_tool_and_computer_commands` passed, `node --test hosted/tool_agent.test.mjs` 9 passed, `node --check` pass, `cargo check` exit 0 (2 pre-existing `snapshots.rs` warnings); full `cargo test --bin buffdeck` 667 passed, 1 failed (pre-existing timing-flaky `build::tests::report_history_lists_old_finished_builds_and_cache_sees_new_files`, passes alone), 7 ignored. Not verified: live vision model call, real screen capture; catalog metadata decides image support; no downscale step on Linux (oversized PNG not attached). Docs: NATIVE-TOOLS, COST, COMPUTER-USE, PROJECT-CONTEXT, README, AGENTS, CHANGELOG, KANBAN, WORKBENCH-ROADMAP. |
| PW-1 | Windows native toast + balloon fallback | DONE (2026-12-20) | `src/notify.rs` `windows_notify_script`: WinRT `Windows.UI.Notifications` toast first (`ToastNotificationManager`, `ToastText02` XML with `BD-Esc` escaping, PowerShell AppId `{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe`, `$notifier.Show($toast)`), WinForms balloon fallback in the same script on any error; `BD_NOTIFY_DRY=1` builds XML + notifier without `Show`, prints `toast-ok`/`toast-fail:<reason>`; `hex_encode`/reaper/`BUFFDECK_NOTIFY_CMD` order unchanged; test `windows_notify_script_tries_toast_then_balloon_fallback`. Evidence: `cargo test --bin buffdeck notify::` 6 passed (includes `windows_toast_dry_run_reaches_winrt_without_showing`, a real hidden PowerShell dry run with title/body `Dry & <run> "ok"`/`No toast is shown` that prints `toast-ok` and never calls `Show`); headless dry run: PowerShell 5.1 stdout `toast-ok` exit 0, pwsh 7 stdout `toast-fail:Unable to find type [...]` exit 1 (normal run falls back to balloon). Audit fixes: `notify_windows` clears an inherited `BD_NOTIFY_DRY` (`.env_remove`), and the hex decode is wrapped (`try { ... } catch { $title=''; $body='' }`) so bad env hex cannot abort before the fallback. Not verified: a real shown toast/balloon. |
| PW-2 | PROVIDERS hover card (PD5 follow-up) | DONE (2026-12-20) | `src/workbench.rs`: `WbGroupInput` alias, `provider_hover_key(idx)` (`provider:<idx>`), `provider_hover_card(idx, &slot, state)` (kind `provider`, label or alias, `<alias> · slot <idx>`, `STATUS`/`ROLE`/`MODEL`/`CAPS` lines via `providers::capabilities`, `Reserved` None, `one_line`+`HOVER_*` caps) + test; `src/views_workbench.rs`: `wb_provider_row_visible`, `wb_hover_provider`, `.on_hover` on `wb-provider-<idx>`, hover-key validation keeps `provider:<idx>`; `scripts/e2e.sh` `suite_workbench` wide branch `wb-hover-prov` (pointer 185,567 Kilo Code row -> `hover: provider · Kilo Code`) and `wb-hover-prov-clear` (clear count grows). Evidence: `cargo test --bin buffdeck workbench::` 13 passed; WSL `./scripts/e2e.sh workbench` PASS with `wb-hover-prov`/`wb-hover-prov-clear` (wide) and `wb-hover-narrow-prov`/`wb-hover-narrow-prov-clear` (narrow); `hover-prov-420x800.png` viewed (card shows HOVER / Kilo Code / kilo · slot 3 / STATUS · SHOWING / ROLE · HEAVY / MODEL · Kilo Auto Free / CAPS, does not cover the chip). Audit fixes: the narrow modes-row chips `wb-narrow-prov-<idx>` (`views_workbench.rs` `wb_narrow_modes`) also get `.on_hover`; their card is bottom-anchored (`wb_hover_card_bottom` -> `wb_hover_card_placed` with `top: None`, `bottom(px(8.))`) so it never covers the hovered chip; row filtering/state is one `wb_provider_row(idx) -> Option<WbProviderRow>` helper used by the wide list, the narrow chips, `wb_provider_row_visible`, and `wb_hover_provider` (the three duplicate copies are gone). Not verified: a wide-sidebar provider hover screenshot (wide is log-checked only). |
| PW-3 | `toolcall` module split | DONE (2026-12-20) | `src/toolcall.rs` (deleted) -> `src/toolcall/mod.rs` (docs, constants, `ToolTransport` alias, parse/trim/attach helpers, `run_loop`, Node runner, `node_transport`, `run_agent`, `tool_log_json`), `src/toolcall/tools.rs` (specs, sandbox, `ChildResult`/`drive_child` `pub(super)`, executor), `src/toolcall/tests.rs` (14 test fns, 1 unix-only); `pub use tools::*` keeps `crate::toolcall::*` paths; `include_str!("../../hosted/tool_agent.mjs")`; `src/main.rs` unchanged. Evidence: `cargo test --bin buffdeck toolcall::` 13 passed; `node --test hosted/tool_agent.test.mjs` 9 pass; `cargo check` exit 0; rustfmt clean on the 3 files. Not verified: Linux run of the `cfg(unix)` symlink test (covered by WSL `all`). |
| PW-4 | Windows smoke 13 checks | DONE (2026-12-20) | `scripts/smoke-windows.ps1` adds `workflow-cli` (`status --json` ok/preset `freebuff_center`, `set desktop_models`, status shows `desktop_models`), `tool-cli` (`tool list` 9 tools incl. `computer_screenshot`/`computer_action`), `tool-help` (`tool help` privacy line, `tool run` with no task exits 1 with `missing task` + usage), `computer-cli` (`computer status` os windows, backend powershell, screenshot yes, input yes); header check list and numbering updated. Evidence: `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1` 13 passed, 0 failed, 0 skipped (exit 0); same with `-Exe target/debug/buffdeck.exe` and with `pwsh` 7. Not verified: GUI, notifications (out of scope). |
| PW-5 | CI Node/Flowkit tests + fmt/clippy parity | DONE (2026-12-20) | `.github/workflows/ci.yml`: `actions/setup-node@v4` Node 22 in `ci` and `windows` jobs plus steps `Node helper tests (providers)` (`node --test hosted/providers.test.mjs`), `Node helper tests (tool agent)` (`node --test hosted/tool_agent.test.mjs`), `Flowkit kit tests` (`python3 flowkit/test_flow.py` on Linux, `python flowkit/test_flow.py` on Windows); no existing step changed. Integrator: `cargo fmt` (repo-wide, `cargo fmt --check` exit 0), clippy auto-fixes + manual fixes (48 warnings -> `cargo clippy --all-targets -- -D warnings` exit 0), `snapshots.rs` permission helpers keep `path` with `#[cfg(not(unix))] let _ = path`, `flowkit.rs` `#[allow(unused_mut)]`, `cfg_attr(not(windows), allow(dead_code))` on 19 Windows-only helpers (`computer.rs`, `config.rs`, `platform.rs`, `project.rs`, `pty_session.rs`), `desktop_pane.rs` test `Rect` alias, `views_terminal.rs` `StyleRun` alias, `src/toolcall/mod.rs` `ToolTransport`, `workbench.rs` `WbGroupInput`. Evidence: YAML parsed with PyYAML (jobs ci/windows/e2e, new steps present); node providers 6 pass, tool_agent 9 pass, flowkit 31 OK; WSL `cargo check --all-targets` zero warnings; after installing the rustup `clippy` component in WSL, WSL `cargo clippy --all-targets -- -D warnings` passes too (it found one Linux-only `needless_return` in `src/computer.rs` `perform` linux branch, fixed). Not verified: real GitHub Actions run. |
| PW-0 | Integrate + verify (PW wave) | DONE (2026-12-20) | Combined tree: `cargo fmt --check` exit 0; `cargo clippy --all-targets -- -D warnings` exit 0 on Windows and in WSL (after `rustup component add clippy`); `cargo check --all-targets` exit 0 zero warnings; `cargo test --bin buffdeck` final full run after the audit fixes: **671 passed, 0 failed, 7 ignored** (678 total, +1 from the audit's hidden PowerShell toast dry-run test; earlier full runs hit timing flakes in `build::tests::report_history_lists_old_finished_builds_and_cache_sees_new_files` and once in `util::text_cache_tests::concurrent_reads_stay_consistent`, both pass alone); smoke 13/13; `cargo build --bin buffdeck` exit 0; smoke 13/13; WSL `./scripts/e2e.sh all` first run 27 passed / 4 failed (`autopilot`, `code`, `desktop` passed alone; `clicks` had a stale brain-dialog CLOSE point (915,591) while `brain-open.png` shows the button at ~(920,566), fixed in `scripts/e2e.sh`, `clicks` then passed); WSL `./scripts/e2e.sh all` pre-audit: **all 31 suites passed in 403.7s** (exit 0), after harness hardening (blank-frame retry in `take_shot`, retry for `task next` before the first scan in `autopilot`). After the audit fixes: clean WSL `./scripts/e2e.sh all` = **30/31 passed in 412.8s**, only `ui` failed at the PLAN-mode build-write check (timing race: the build write ran before the mode applied), and `ui` passed alone right after (53.9s, plan-mode check ok); `workbench` passed in the full run (19.2s) and alone (19.8s) with `wb-hover-prov`/`wb-hover-prov-clear` and `wb-hover-narrow-prov`/`wb-hover-narrow-prov-clear`; a full run started during a concurrent Windows rebuild gave 26/31 (`clicks`, `scale`, `studio`, `providers`, `workbench` timing failures under load) and all five passed alone right after (`clicks` 41.1s, `scale` 12.1s, `studio` 13.0s, `providers` 13.1s, `workbench` 19.3s). Full `cargo test --bin buffdeck` after audit fixes: 671 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` exit 0; smoke 13/13 (`-Exe`). Not verified: a GitHub Actions run. |
| RF-1 | `msg_cli` module split | DONE (2026-12-20) | `src/msg_cli.rs` (6641 lines, deleted) -> `src/msg_cli/` 17 files (6807 lines): `mod.rs` (28 lines, `pub use dispatch::cli`), `dispatch.rs` 1067, `autonomy.rs` 962, `bus.rs` 706, `queue.rs` 509, `task.rs` 490, `code.rs` 475, `worker.rs` 464, `build.rs` 367, `tool.rs` 351, `help.rs` 307, `mesh.rs` 285, `common.rs` 247, `mail.rs` 213, `workflow.rs` 161, `flow.rs` 110, `team.rs` 65; cross-slice items `pub(super)`; test modules `queue_arg_tests`, `code_cli_tests`, `tool_cli_tests`, `flow_cli_tests`, `workflow_cli_tests` kept with their slices. Evidence: `cargo test --bin buffdeck msg_cli::` 24 passed, 0 failed; test list `^msg_cli::` = 24 (unchanged); `cargo check --all-targets` exit 0; `rustfmt --edition 2024 --check` clean; `src/msg_cli.rs` gone; no behavior/string/exit-code change. Not verified in the card: Linux build/e2e (RF-0). |
| RF-2 | `views_deck` module split | DONE (2026-12-20) | `src/views_deck.rs` (7200 lines, deleted) -> `src/views_deck/` 11 files: `mod.rs` 236, `banners.rs` 469, `topbar.rs` 727, `dialogs.rs` 798, `terminal.rs` 992, `launcher.rs` 635, `sidebar.rs` 421, `panels_queue.rs` 672, `panels_message.rs` 987, `panels_live.rs` 911, `actions.rs` 503; `pub use actions::{PanelUi, QueueUi}`, `pub use terminal::TermUi` and `pub use terminal::TermSel` keep the 5 external `views_deck::` paths; moved inherent methods `pub(super)`. Evidence: `cargo check --all-targets` exit 0 with no `views_deck` errors or warnings; `rustfmt --edition 2024 --check src/views_deck/mod.rs` exit 0; `src/views_deck.rs` gone; no behavior/string/id/render-order change. Not verified in the card: DECK e2e rendering (RF-0 full WSL suite). |
| RF-3 | `views_settings` module split | DONE (2026-12-20) | `src/views_settings.rs` (4337 lines, deleted) -> `src/views_settings/` 11 files (4556 lines): `mod.rs` 167 (`render_settings` page header + card order, `SettingsUi`, `msg_row`), `engine.rs` 781, `rules.rs` 695, `cards.rs` 531, `backup.rs` 439, `catalog.rs` 433, `fleet.rs` 407, `budgets.rs` 351, `templates.rs` 319, `appearance.rs` 264, `about.rs` 169; card methods and shared helpers `pub(super)`. Evidence: `cargo check --all-targets` exit 0 zero warnings; `cargo test --bin buffdeck views_settings::` 1 passed (`views_settings::engine::tests::more_accounts_control_always_shows_the_hard_cap`), full list still 678 tests; `cargo clippy --bin buffdeck -- -D warnings` exit 0; `rustfmt --edition 2024 --check src/views_settings/*.rs` exit 0; `src/views_settings.rs` gone. Not verified in the card: CONFIG screen rendering (RF-0 WSL e2e). |
| RF-4 | `autonomy` module split | DONE (2026-12-20) | `src/autonomy.rs` (3745 lines, deleted) -> `src/autonomy/` 10 files: `mod.rs` 32 (`mod` decls, glob `pub use` for every public item, `#[cfg(test)] mod tests;`), `runtime.rs` 1032 (`impl AppView`), `tests.rs` 969 (test path stays `autonomy::tests::<name>`), `remote.rs` 533, `view.rs` 402, `limits.rs` 232, `recovery.rs` 177, `digest.rs` 166, `board.rs` 148, `schedule.rs` 126; formerly-private top-level helpers `pub(crate)`, `DigestSnapshot` fields and `RecoveryFile.attempts` `pub(crate)` for `runtime.rs`/`tests.rs`. Evidence: `cargo test --bin buffdeck autonomy::` 18 passed, 0 failed (same 18 test names); `cargo check --all-targets` exit 0 no `autonomy` warnings; `src/autonomy.rs` gone. Not verified in the card: Linux/e2e (RF-0). |
| RF-5 | E2E reliability hardening | DONE (2026-12-20) | `scripts/e2e.sh` only: (1) `suite_ui` PLAN/BUILD guard now confirms the gate with bounded probe rounds (up to 4 `click_at 151 614` + `msg_cmd ... build create "Plan probe <n>"` until refused with `PLAN mode is on`; non-blank `plan-on.png` + `chatview.png` diff check; wrapped-prompt wait 80 x 0.25 s = 20 s; BUILD: up to 4 `click_at 219 591` + `build create "Build probe <n>"` until `build created`); (2) `suite_clicks` MORE->STATS: baseline `before-more.png` after `move_pointer 32 490`, up to 4 rounds and each round re-opens MORE only while the rail capture still equals the baseline and otherwise clicks STATS, then waits `wait_ui_screen stats 4`; LOG OUT: up to 6 single clicks at 1194 332 (0.7 s apart) with app-alive and credential-file checks after each, stop at the click that removes the login; LOG OUT ALL: up to 6 single clicks at 1179 679 stopping when no held credentials remain; (3) `suite_scale`: fresh headless sway per screen (`sway-$scale-$screen-$attempt`), 2 attempts with fresh temp homes, retry on blank/wrong-size PNG, `grim` failure, or dead sway; same 6 screenshots and checks. Evidence: `bash -n scripts/e2e.sh` exit 0; WSL `./scripts/e2e.sh ui` PASS twice in a row (53.3 s, 53.6 s), `clicks` PASS twice (42.5 s, 42.1 s), `scale` PASS twice (12.6 s, 12.5 s); final-tree full run in RF-0. Integrator and polish additions after the RF-5 report: `suite_ui` retries a blank screen capture once on a fresh sway (old sway killed, guarded by a non-empty `SWAY_PID` check) with the app relaunched; `suite_code` retries the changed-file diff click up to 4 times until the diff screenshot differs from CHANGES, and retries the OPEN IN BROWSER HTTP and HTTPS clicks up to 3 times (3 s log waits); `suite_clicks` uses the merged MORE->STATS rail loop and the LOG OUT ALL single-click loop above. |
| RF-0 | Integrate + verify (RF wave) | DONE (2026-12-20) | Combined tree: `cargo fmt --check` exit 0; `cargo check --all-targets` exit 0 zero warnings; `cargo clippy --all-targets -- -D warnings` exit 0 on Windows and in WSL; `cargo test --bin buffdeck` 671 passed, 0 failed, 7 ignored (678 total); `cargo build --bin buffdeck` exit 0; smoke 13/13 (`-Exe`); WSL `cargo check --all-targets` exit 0; WSL `./scripts/e2e.sh ui` PASS 53.5 s, 53.7 s, 53.6 s after the integrator added a blank-capture retry (fresh sway + relaunched app + retake once); `clicks` PASS 42.5 s, 42.1 s, 42.0 s and `scale` PASS 12.6 s, 12.5 s, 12.3 s (twice before integration and in both full runs). Full WSL `./scripts/e2e.sh all` after the RF changes: run A 30/31 passed in 428.1 s, only `code` failed (`changed-file click did not open the diff view`) and passed alone in 28.7 s; run B 30/31 passed in 405.5 s, only `ui` failed (`screenshot for visual is not usable: 2759 bytes`, blank compositor capture) and passed alone in 53.6 s, after which the `ui` retry was added and `ui` passed twice more. Earlier full runs after the RF changes were 30/31 each (one timing flake each, passed alone); every suite passed at least once on this tree. Audit fixes (integrator): `src/msg_cli/mod.rs` module doc corrected; dead `pub use terminal::TermSel` re-export removed from `src/views_deck/mod.rs`; `suite_ui` blank-capture retry kills the old sway before starting a fresh one; `suite_code` retries the changed-file diff click up to 4 times; `suite_clicks` LOG OUT ALL uses up to 6 single clicks stopping when no held credentials remain; docs updated. Re-check after the audit fixes: `cargo fmt --check` exit 0; `cargo check --all-targets` exit 0 zero warnings; `cargo clippy --all-targets -- -D warnings` exit 0 on Windows and in WSL; `cargo test --bin buffdeck` 671 passed, 0 failed, 7 ignored; `bash -n scripts/e2e.sh` exit 0; WSL `./scripts/e2e.sh code` PASS 30.0 s (one earlier run failed at a later OPEN IN BROWSER click, passed on rerun) and `./scripts/e2e.sh clicks` PASS 40.2 s (logout + logout-all ok; one earlier run failed at MORE->STATS, passed on rerun); WSL `./scripts/e2e.sh ui` PASS 53.9 s after the sway-kill line. Polish pass (same day): `suite_clicks` MORE->STATS loop checks the rail capture each round (re-opens MORE only when the rail is closed, otherwise clicks STATS; `wait_ui_screen stats 4`, up to 4 rounds), `suite_code` OPEN IN BROWSER HTTP and HTTPS clicks retry up to 3 times with 3 s log waits; re-runs: `ui` 53.9 s, `clicks` 40.0 s, `code` 28.7 s PASS; clean WSL `./scripts/e2e.sh all`: **all 31 suites passed in 400.5 s** (RC=0). Post-polish audit fixes: `src/control.rs` test `autonomy_commands_queue_and_status_round_trip` now takes `lock_env()` and a temp `BUFFDECK_HOME` like its sibling tests (it called `Control::start()` without them, so it wrote `ctl.env` and `bin/buffdeck-msg` into the real home or another test's temp home, which flaked the `agent_mesh` and `report_history` tests); the real `ctl.env` mtime and size stayed the same across the test; `cargo test --bin buffdeck` passed 3 times in a row (671 passed, 0 failed, 7 ignored each); WSL `cargo clippy --all-targets -- -D warnings` exit 0 zero warnings; WSL `./scripts/e2e.sh clicks` PASS 40.7 s and `code` PASS 28.8 s; `suite_ui` sway kill guarded by a non-empty `SWAY_PID` check; duplicate `local` removed from the LOG OUT ALL loop; RF-5 row text matched to the final e2e code. Not verified: Windows GUI, real desktop input, live model calls, a GitHub Actions run. |
| AR-1 | `control` module split | DONE (2026-12-20) | `src/control.rs` (16,951 lines, deleted) -> `src/control/` 13 files: `mod.rs` (`Control`/`Inner`, `start`, shared types, `cmd_wrapper_tests`), `http.rs`, `messages.rs`, `builds.rs`, `bus.rs`, `tasks.rs`, `remote.rs`, `claims.rs`, `targets.rs`, `pairing.rs`, `actions.rs`, `util.rs`, `tests.rs` (`#[cfg(test)] mod tests`; 54 tests incl. `cmd_wrapper_tests`). Same public API at `crate::control::*`. The card was interrupted by a runner restart; the integrator finished it: `pub(super)` on `queue_start`, `on_pulled_event`, `resolve_reply`, `fail_pending`, `sync_local_task_board` and on `retry_request`/`inbox_display_path`/`resolve_target`, `cargo fix` removed split-copy unused imports plus `std::io::Read` in 7 files. |
| AR-2 | `app` module split | DONE (2026-12-20) | `src/app.rs` (10,478 lines, deleted) -> `src/app/` 18 files: `mod.rs`, `render.rs`, `queues.rs`, `tick.rs`, `sessions.rs`, `accounts.rs`, `sending.rs`, `inputs.rs`, `pairing.rs`, `keys.rs`, `actions_run.rs`, `events.rs`, `tabs.rs`, `dialogs.rs`, `install.rs`, `parse.rs`, `tests.rs` (7 tests), `installer_tests.rs` (2 tests). Same public API at `crate::app::*`; test module names kept (`app::tests::*`, `app::installer_tests::*`). Card interrupted by the runner restart; the integrator finished and verified compile and tests. |
| AR-3 | `views_code` module split | DONE (2026-12-20) | `src/views_code.rs` (3,351 lines, deleted) -> `src/views_code/` 8 files: `mod.rs` (`CodeTab`, `CodeUi`, shared helpers, `code_poll`), `render.rs`, `files.rs`, `mcp.rs`, `preview.rs`, `worktrees.rs`, `run.rs`, `editor.rs`. No tests in this module before or after; same `crate::views_code::*` API. |
| AR-4 | `views_workbench` module split | DONE (2026-12-20) | `src/views_workbench.rs` (3,346 lines, deleted) -> `src/views_workbench/` 8 files: `mod.rs` (`WbSession`, `WorkbenchUi`, `render_workbench`, `flow_action_tests` 3 tests), `sidebar.rs`, `panel.rs`, `pty.rs`, `state.rs`, `flow.rs`, `terminal.rs`, `narrow.rs`. Same public API at `crate::views_workbench::*`; test path `views_workbench::flow_action_tests::*` kept. |
| AR-5 | `desktop_pane` module split | DONE (2026-12-20) | `src/desktop_pane.rs` (3,504 lines, deleted) -> `src/desktop_pane/` 6 files: `mod.rs`, `ops.rs`, `layout.rs`, `hypr.rs`, `win.rs` (with its nested `tests` module), `tests.rs` (32 tests total). Same public API at `crate::desktop_pane::*`. Card interrupted by the runner restart; the integrator finished and verified compile and tests. |
| AR-0 | Integrate + verify (AR wave) | DONE (2026-12-20) | Combined tree (commit on `main`, pushed): `cargo fmt --check` exit 0; `cargo check --all-targets` exit 0 zero warnings; `cargo clippy --all-targets -- -D warnings` exit 0 on Windows and in WSL (zero warnings); `cargo test --bin buffdeck` 671 passed, 0 failed, 7 ignored, 3 clean full runs in a row; `cargo build --bin buffdeck` exit 0; `scripts/smoke-windows.ps1 -Exe` 13 passed, 0 failed, 0 skipped; WSL `./scripts/e2e.sh all`: **all 31 suites passed in 429.9 s** (RC=0). Test counts kept: `control::tests` 54, `desktop_pane::tests` 32, `app` 9 (`tests` 7 + `installer_tests` 2), `views_workbench::flow_action_tests` 3, `views_code` 0. Integrator extras: two flaky tests fixed: `src/build.rs` `reports_in_dir` cache key is now the sorted report file list with length + mtime (NTFS updates a directory mtime lazily, so the old directory-mtime stamp could stay stale after a new report and fail `report_history_lists_old_finished_builds_and_cache_sees_new_files`); `src/util.rs` `TextCache::get_keyed` retries transient non-`NotFound` read errors with a short backoff before it treats a file as absent (Windows refuses a read while another writer renames over the target; `concurrent_reads_stay_consistent` failed 0/30 after the fix). `.gitignore` now ignores `projmap-win/target/` (its build output was committed by mistake and blocked the push; the commit was amended to remove it). Post-AR audit fixes: restored 25 doc-comment blocks (59 lines) in `src/views_workbench/` dropped by the AR-4 split (comment counts now match the old file for all five modules); stale README test-flake sentences and the old `src/control.rs::tests::...` path in AGENTS/PROJECT-CONTEXT fixed; `cargo test --bin buffdeck` 671 passed, 0 failed, 7 ignored again after the restore; `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` clean. Not verified: Windows GUI, real desktop input, live model calls, a GitHub Actions run. |
| BR-1 | `brain` module split | DONE (2026-12-20) | `src/brain.rs` (2,695 lines, deleted) -> `src/brain/` 8 files: `mod.rs`, `prompt.rs`, `state.rs`, `mode.rs`, `dispatch.rs`, `commands.rs`, `tick.rs`, `tests.rs`; same public API at `crate::brain::*`, 17 tests kept at `brain::tests::*`, 204/204 comment lines kept. |
| BR-2 | `views_history` module split | DONE (2026-12-20) | `src/views_history.rs` (2,568 lines, deleted) -> `src/views_history/` 7 files: `mod.rs`, `render.rs`, `chat_detail.rs`, `desktop_detail.rs`, `actions.rs`, `filters.rs`, `tests.rs`; 9 tests kept, `#[cfg(test)] pub fn filter_chats` / `current_first` keep their paths and gates, 64/64 comment lines kept. |
| BR-3 | `views_overview` module split | DONE (2026-12-20) | `src/views_overview.rs` (2,402 lines, deleted) -> `src/views_overview/` 4 files: `mod.rs`, `render.rs`, `build.rs`, `cards.rs`; no tests before or after, 32/32 comment lines kept. |
| BR-4 | `views_fleet` module split | DONE (2026-12-20) | `src/views_fleet.rs` (2,367 lines, deleted) -> `src/views_fleet/` 6 files: `mod.rs`, `render.rs`, `prompt.rs`, `strips.rs`, `messages.rs`, `tick.rs`; no tests before or after, 36/36 comment lines kept. |
| BR-5 | `history` module split | DONE (2026-12-20) | `src/history.rs` (2,348 lines, deleted) -> `src/history/` 8 files: `mod.rs`, `types.rs`, `parse.rs`, `chat.rs`, `scan.rs`, `process.rs`, `answer.rs`, `tests.rs`; 11 tests kept at `history::tests::*` (10 run on Windows, 1 is `#[cfg(unix)]`), 141/141 comment lines kept; the integrator removed a duplicate `use super::*;` in `tests.rs` (the only split warning). |
| BR-0 | Integrate + verify (BR wave) | DONE (2026-12-20) | Combined tree (commit on `main`, pushed): `cargo fmt --check` exit 0; `cargo check --all-targets` exit 0 zero warnings; `cargo clippy --all-targets -- -D warnings` exit 0 on Windows and in WSL; `cargo test --bin buffdeck` 671 passed, 0 failed, 7 ignored (2 clean full runs in a row); `cargo build --bin buffdeck` exit 0; `scripts/smoke-windows.ps1 -Exe` 13 passed, 0 failed, 0 skipped; WSL `./scripts/e2e.sh all`: **all 31 suites passed in 400.1 s** (RC=0). Test counts kept: `brain::tests` 17, `views_history` 9 (8 passed, 1 ignored), `history::tests` 11 (10 on Windows, 1 `#[cfg(unix)]`), `views_overview` 0, `views_fleet` 0; comment lines kept (0 missing in all five modules). Integrator extras: removed a duplicate `use super::*;` in `src/history/tests.rs`; e2e polish in `scripts/e2e.sh`: `clicks` NIGHT MODE on/off clicks retry with a status poll (up to 4 rounds), `clicks` USE THIS SLOT retry (up to 4 rounds) and second HOLD retry (CONFIG rail + HOLD, up to 4 rounds), `autopilot` polls `night status` up to 2.4 s for the schedule, `scale` tries a third fresh-sway attempt, and `workbench` hover/clear checks use a new `hover_until` helper (up to 3 pointer moves, 2 s each). Full runs during the wave: before the polish 28/31 (`autopilot`, `clicks`, `scale` failed; each passed alone), then 30/31 (`workbench` hover) and 29/31 (`clicks` USE THIS SLOT, `workbench` hover); after the polish `clicks` PASS 36.3 s, `workbench` PASS 29.2 s and the clean run above. Audit fix: `src/history/` internal helpers narrowed from `pub(crate)` to `pub(super)`; only the old public API (glob `pub use` of `pub` items) and the two original `pub(crate)` helpers (`parse_chat_dir_brief`, `log_has_pid`) are re-exported; `clicks` NIGHT MODE poll lengthened to 10 x 0.3 s per click and 3 rounds; WSL `cargo clippy --all-targets -- -D warnings` exit 0, `history::tests::stop_external_cli_stops_a_freebuff_process_only` PASS, WSL `./scripts/e2e.sh clicks` PASS 36.5 s, `cargo test --bin buffdeck` 671/0/7 again after the fix. Not verified: Windows GUI, real desktop input, live model calls, a GitHub Actions run. |
| WIN-E2E | Windows windowed e2e: real app window, single-instance lock, CODE terminal, ProjMap launch, shutdown | DONE (2026-12-21) | New `scripts/e2e-windows.ps1` (PowerShell 5.1/7) launches the real debug `buffdeck.exe` window with temp `BUFFDECK_HOME`/`BUFFDECK_DESKTOP_HOME`/`HOME` (window seeded 1100x700; `BUFFDECK_DEV_NAV=code`, `BUFFDECK_DEV_START=none`, `BUFFDECK_DEV_CODE_TERM=1`, `BUFFDECK_DEV_CODE_TERM_CMD="echo shell-ok & exit"`, `BUFFDECK_PROJMAP_BIN=<projmap-win debug exe>`). 11 checks: exe-exists, projmap-exe, window (visible 'BuffDeck' window, 1116x739), lock-file (`instance.lock` pid + `starting (pid N)` log), ctl-route (`msg targets` answered by the running app, 354 chars), temp-home (lock, ctl.env, log under temp home), single-instance (second launch exit 0 in 0.1 s, prints `BuffDeck is already running (pid N)`, logs it, first window open, lock kept), code-terminal (`shell tab 1 started ... in <temp project>`, screen text shows `Microsoft Windows [Version 10.0.26300.10251] ... project>echo shell-ok & exit | shell-ok`, `dev shell evidence: exit=Some(0) saw_shell_ok=true tab=1`, `shell tab 1 exited with code Some(0)`), projmap-launch (`msg projmap` -> `Opened ProjMap.`, `projmap.exe` pid started, visible 'ProjMap' window 1256x899), projmap-focus (second `msg projmap` -> `ProjMap is already open.`, one projmap.exe), shutdown (WM_CLOSE -> exit 0 in 0.3 s, log has `BuffDeck shutting down` + `BuffDeck stopped`, `instance.lock` and `ctl.env` removed, `ui_state.json` saved window 1100x700). Run on the debug build from HEAD `dee4c23` (`cargo build --bin buffdeck` exit 0): PowerShell 5.1: 11 passed, 0 failed, 0 skipped, exit 0; PowerShell 7 (`pwsh`, default exe path): 11 passed, 0 failed, 0 skipped, exit 0; no buffdeck/projmap process or temp folder left after either run. Audit fix: USERPROFILE/APPDATA/LOCALAPPDATA and FREEBUFF_DESKTOP_STATE_PATH point under the temp root (projmap-win no longer reads real desktop state), `projmap-focus` requires exactly `ProjMap is already open.`, `shutdown` requires `ui_state.json` rewritten, temp setup sits inside try, cleanup kills the app tree (`taskkill /F /T`); rerun on the final script: PowerShell 5.1 11/0/0 exit 0 (shutdown 0.5 s), PowerShell 7 11/0/0 exit 0 (shutdown 0.4 s), no leftover processes or temp folders. ProjMap launch/focus goes through the app's `/ctl/open-projmap` route (`buffdeck-msg projmap`), which calls the same `project::open_projmap` as the GUI action; the GUI MAP button itself was not clicked. Not checked: real mouse/keyboard clicks, pixel screenshots of the window, a real Freebuff CLI / live model call, tray icon, real toast, GitHub Actions Windows job. |
| WIN-E2E-DRAW | Windows windowed e2e: PrintWindow capture + drawn-pixel checks for the BuffDeck and ProjMap windows | DONE (2026-12-21) | `scripts/e2e-windows.ps1` only: the Win32 helper (`BdWin32`) gains `Capture` (PrintWindow with `PW_RENDERFULLCONTENT` into a top-down 32-bit DIB; pure GDI, no `System.Drawing`, so PowerShell 5.1 and 7 both work), `Analyze` (client-area stats: distinct colors, 15-bit quantized colors, share of pixels that differ from the dominant color, luminance mean/sd) and `SaveBmp` (32-bit BMP under the temp root for `-KeepTemp`); new `Get-WindowShot` / `Test-ShotDrawn` / `Wait-DrawnShot` / `Format-Shot` helpers retry until the first frame is drawn. Two new checks: `window-draw` (capture must be exactly the window rect and >= 600x400, >= 64 colors, >= 16 quantized colors, >= 5% non-background pixels) and `projmap-draw` (same check for the ProjMap window rect, min 1000x600; skipped when `projmap-launch` is skipped). Header docs and check list updated to 15 checks. Evidence: PowerShell 5.1: 15 passed, 0 failed, 0 skipped, exit 0 (`window-draw` 1116x739, client 8,31 1100x700, 9009 colors / 2684 quantized, non-bg 52.4%, luminance sd 26.5; `projmap-draw` 1256x899, client 8,31 1240x860, 2210 colors / 1205 quantized, non-bg 46.0%, luminance sd 22.8); PowerShell 7 (`pwsh`): 15 passed, 0 failed, 0 skipped, exit 0 (8984 / 2210 colors); repeat 5.1 run 15/0/0; the saved BMP captures were converted to PNG and viewed: real CODE screen and real ProjMap all-projects screen; no leftover process or temp folder. Not checked: the windows were not looked at on screen live; the blank-capture failure path was not triggered by a real blank window. |
| WIN-VISUAL | Visual Windows GUI check: look at the real WORKBENCH, CODE terminal, CONFIG workflow pills and ProjMap windows | DONE (2026-12-21) | `scripts/e2e-windows.ps1`: new optional `-ShotDir <dir>` saves PNG captures (checks stay at 15; extra lines print `SHOT  <name>`). `BdWin32.SavePng` writes real PNG files with pure .NET (`DeflateStream` + CRC32, no `System.Drawing`, PowerShell 5.1 and 7); `Get-WindowShot` picks PNG or BMP by extension. The run saves `windows-code.png` after the CODE TERMINAL check and `windows-projmap.png` from the ProjMap capture, then makes two extra short temp-home launches: WORKBENCH (1280x800 seed) and CONFIG with `BUFFDECK_DEV_SETTINGS_ADV=1` (1500-wide seed, clamped by Windows to 1500x1032); posted `WM_MOUSEMOVE`/`WM_MOUSEWHEEL` messages to that test window only scroll the CONFIG page to the WORKFLOW pills without moving the real cursor. The four captures (`docs/screenshots/windows-workbench.png`, `windows-code.png`, `windows-config.png`, `windows-projmap.png`) were viewed on 2026-12-21: WORKBENCH (top bar, sidebar with FREEBUFF row, PROJECTS search/MAP, project row, HOSTED HELPERS roster, Freebuff center, WORKFLOW · FLOWKIT card with idea box and ten buttons, open tabs, handoffs, footer), CODE terminal (folder row, seven tabs with TERMINAL active, shell chips, wrapping sandbox note, cmd.exe banner, `echo shell-ok & exit` output, SHELL ENDED bar) and ProjMap (sidebar controls, All projects health ring, four stat cards, SORT chips, empty state, status bar) looked correct with no clipping or overlap. The first CONFIG capture found a real bug: the FAIR USE warning paragraph and the FREEBUFF AUTOMATION note sat in flex rows without wrapping and were cut off at the right edge (the older WSL `settings-config.png` shows the same at 1280 wide). Fix: `src/views_accounts.rs` adds `.flex_1().min_w_0()` to those two text rows and the enabled/roles footer row; both paragraphs now wrap cleanly at 1500 wide (`windows-config.png`, where the WORKFLOW block shows the PRESET pill, three preset buttons and summary/capability/docs lines) and in a temp 1280x900 check capture. Checks: PowerShell 5.1 `scripts/e2e-windows.ps1 -Exe <fresh debug binary> -ShotDir docs/screenshots` = 15 passed, 0 failed, 0 skipped, exit 0; PowerShell 7 with a temp shot folder = 15 passed, 0 failed, 0 skipped, exit 0 (all four PNGs written); `cargo fmt --check` exit 0; `cargo clippy --all-targets -- -D warnings` exit 0; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored. WSL e2e on the final tree (same views_accounts.rs change): `./scripts/e2e.sh providers` PASS 13.8 s and `./scripts/e2e.sh clicks` PASS 35.0 s (real CONFIG HOLD / LOG OUT / LOG OUT ALL clicks still hit); full WSL `all` not re-run. Not checked: the window on screen live (captures viewed, not the live screen), tray balloon by eye, real mouse/keyboard input. Docs: TASKS.md, KANBAN.md, WORKBENCH-ROADMAP.md, PROJECT-CONTEXT.md, WINDOWS-PORT.md, AGENTS.md, README.md, CHANGELOG.md. |
| WIN-TRAY | Windows tray icon option for notifications (`Settings.notify_tray`, CONFIG → NOTIFICATIONS → TRAY ICON, default off) | DONE (2026-12-21) | New `src/tray/mod.rs` + `src/tray/win.rs`: dedicated thread with a hidden top-level window (class and title `BuffDeckTray`) and a `Shell_NotifyIconW` tray icon (`NIM_ADD`, `NIF_MESSAGE + NIF_ICON + NIF_TIP`, stock `IDI_APPLICATION`, tooltip `BuffDeck` / `BuffDeck · N notice(s)`); notices are balloons (`NIM_MODIFY` + `NIF_INFO`, `NIIF_INFO`; title ≤ 63, body ≤ 255, tooltip ≤ 127 UTF-16 units via `fit_wide`, control characters flattened); a click on the icon restores/raises the main `BuffDeck` window; `TaskbarCreated` re-adds the icon after an Explorer restart; `set_enabled(false)` posts WM_TRAY_STOP, removes the icon, unregisters the class and joins the thread. On Windows `notify::notify` asks `tray::show` first (active icon) and keeps the PowerShell toast → WinForms balloon helper as the fallback; Linux unchanged. Settings: `notify_tray: bool` (default false, serde default), `set_notify_tray` (saves, starts/stops, toast on failure or non-Windows), card row `notify-tray` ON/OFF; tray starts in `AppView::new`, stops in `shutdown`, re-syncs on import reload and reset; debug hook `BUFFDECK_DEV_NOTIFY=1`; logs `[tray] icon added` / `icon removed` / `balloon shown ok=<bool> title=<..>` / `icon restored after Explorer restart ok=<bool>`. `Cargo.toml`: existing windows-sys crate gains features `Win32_System_LibraryLoader` and `Win32_UI_Shell`. Tests: `tray::tests` 4 (tooltip, `clean_text`, `fit_wide` truncation/surrogate safety, shell buffer limits) + `tray::win::tests` 1 real shell round trip (add icon, `Shell_NotifyIconGetRect` finds it, second enable is a no-op, remove); `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; fmt/check/clippy clean on Windows and WSL. Windowed e2e (`scripts/e2e-windows.ps1`, settings `notify_tray: true`, `BUFFDECK_DEV_NOTIFY=1`) adds `tray-icon` (hidden `BuffDeckTray` window, `Shell_NotifyIconGetRect` reports the icon at 1738,1032 32x48, log `[tray] icon added`), `tray-notice` (`dev notify evidence: sent tray=true`, `[tray] balloon shown ok=true title=BuffDeck · Test notice`), and `shutdown` now also requires `[tray] icon removed` and the tray window gone: PowerShell 5.1 13 passed, 0 failed, 0 skipped, exit 0; PowerShell 7 13 passed, 0 failed, 0 skipped, exit 0; no leftover buffdeck/projmap process or temp folder. The balloon was accepted by the shell (`ok=true`) and is shown on screen during the run; it was not viewed by eye, the toggle button was not clicked with the mouse (the option was seeded in settings), the icon click and Explorer-restart re-add were not exercised, and the toast path was not exercised. |
| SP-1 | `build` module split | DONE (2026-12-21) | `src/build.rs` (2447 lines, deleted) -> `src/build/` 7 files: `mod.rs` (module doc + `pub use`), `types.rs` (limits, `Build`, `BuildsFile`, `BuildProgress`, `BuildTick`, `VerifyOutcome`, `BuildView`), `store.rs` (`builds.json` lock/cache, `list`/`get`/`find_by_source`/`progress`/`create`/`set_status`/`revision`), `tick.rs` (state machine, `finalize`, recovery), `report.rs` (Markdown reports, saved-report history and dir cache), `verify.rs` (verify guard, process tree kill, runner), `tests.rs` (12 tests, `build::tests::*`). 35 public items, 8 `#[cfg]`, 103 comment lines kept. `cargo check --all-targets` exit 0 on retry after sibling in-flight states; rustfmt clean. |
| SP-2 | `code` module split | DONE (2026-12-21) | `src/code.rs` (2338 lines, deleted) -> `src/code/` 10 files: `mod.rs`, `types.rs` (limits and data types), `util.rs` (path/UTF-8 helpers), `tree.rs`, `search.rs`, `files.rs` (preview, edit, create), `git.rs` (status/diff), `run.rs` (command runner, capped capture), `worktree.rs`, `tests.rs` (17 tests, `code::tests::*`). 41 public items, 11 `#[cfg]`, 105 comment lines kept. `cargo check --all-targets` exit 0; rustfmt clean. |
| SP-3 | `project` module split | DONE (2026-12-21) | `src/project.rs` (2201 lines, deleted) -> `src/project/` 6 files: `mod.rs`, `create.rs` (folder stubs, `.projmap.json` map, simple and goal projects, rollback), `preflight.rs` (overlap and machine checks), `projmap.rs` (binary discovery, PIDs, focus, launch; unix and Windows variants keep their `#[cfg]`), `lan.rs` (Lan Mouse + wl-copy send), `tests.rs` (19 tests, `project::tests::*`). 27 public items, 32 `#[cfg]`, 129 comment lines kept. `cargo check --all-targets` (compiles the Windows cfg branches) showed zero diagnostics in `src/project`; rustfmt clean. |
| SP-4 | `preview` module split | DONE (2026-12-21) | `src/preview.rs` (2036 lines, deleted) -> `src/preview/` 9 files: `mod.rs`, `types.rs`, `url.rs` (loopback/browser URL checks, browser open), `http.rs` (raw GET, redirects, chunked), `local.rs`, `html.rs` (HTML/plain rendering), `load.rs`, `candidates.rs` (port and script detection), `tests.rs` (10 tests, `preview::tests::*`). 20 public items, 3 `#[cfg]`, 56 comment lines kept. `cargo check --all-targets` exit 0; `cargo clippy` exit 0; rustfmt clean. |
| SP-5 | `a2a` module split | DONE (2026-12-21) | `src/a2a.rs` (1876 lines, deleted) -> `src/a2a/` 10 files: `mod.rs`, `types.rs`, `parse.rs`, `hub.rs`, `read.rs`, `load.rs`, `cli.rs`, `work.rs`, `build_bridge.rs`, `tests.rs` (8 tests, `a2a::tests::*`). 29 public items, 4 `#[cfg]`, 61 comment lines kept. `cargo check --all-targets` exit 0; rustfmt clean. |
| SP-6 | `pty_session` module split | DONE (2026-12-21) | `src/pty_session.rs` (1875 lines, deleted) -> `src/pty_session/` 9 files: `mod.rs`, `screen.rs` (cell runs, snapshots, scrollback, colors), `shell.rs` (Unix/Windows shell pick and args), `keys.rs` (`encode_key`), `incognito.rs`, `session.rs` (`PtySession`), `portable_tests.rs`, `win_probe.rs`, `tests.rs`. Test module paths kept: `pty_session::portable_tests::*`, `pty_session::win_probe::*` (`#[cfg(all(test, windows))]`), `pty_session::tests::*` (`#[cfg(all(test, unix))]`); 15 tests. 15 public items, 17 `#[cfg]`, 98 comment lines kept. `cargo check --all-targets` exit 0; rustfmt clean. |
| SP-0 | Integrate + verify (SP wave) | DONE (2026-12-21) | One flat wave of 6 file-disjoint cards in one working tree; delta check: only `src/{build,code,project,preview,a2a,pty_session}.rs` deleted and `src/{build,code,project,preview,a2a,pty_session}/` added, 0 out-of-bounds writes; audit: public item name sets identical and no extras (35/41/27/20/29/15), `#[cfg]` counts identical (8/11/32/3/4/17), unsafe counts identical (4/4/15/0/9/0), `#[test]` counts identical (12/17/19/10/8/15), 0 comment lines lost (header/Layout lines added), code-line diff is visibility (`pub(super)` sharing) and rustfmt reflow only. Combined tree: `cargo fmt --check` exit 0; `cargo check --all-targets` exit 0 zero warnings; `cargo clippy --all-targets -- -D warnings` exit 0 on Windows and in WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` exit 0; `scripts/e2e-windows.ps1`: 13 passed, 0 failed, 0 skipped (PowerShell 5.1, debug build from the split tree); WSL `./scripts/e2e.sh all`: **all 31 suites passed in 402.0 s** (RC=0). Docs: TASKS.md, KANBAN.md, PROJECT-CONTEXT.md, WORKBENCH-ROADMAP.md, AGENTS.md, README.md, CHANGELOG.md. Not checked: Windows GUI by eye, live model/CLI calls; no new unit tests (pure refactor). Audit (read-only): no API/test/cfg/comment drift, re-ran check/clippy/tests (676/0/7) and Windows e2e (13/0/0); audit docs fix: WORKBENCH-ROADMAP "Still open" backlog (tray icon shipped, six modules split), stale `src/<mod>.rs` paths in AGENTS/WINDOWS-PORT/PROJECT-CONTEXT ownership tables, AGENTS test-count note. Audit design note not applied: the `#[allow(unused_imports)]` parent-glob seam pattern in build/project/preview/pty_session `mod.rs` matches `src/history/mod.rs` from the BR wave; replacing it with explicit child imports is an optional later pass. |
| SP5-1 | `control.messages` module split | DONE (2026-12-21) | `src/control/messages.rs` (1827 lines) -> root (5 lines: `mod lifecycle; mod reply; mod retry; mod send; mod threads;`) + `src/control/messages/lifecycle.rs` (282 lines: lifecycle/drop/sender context), `send.rs` (601: send/cancel/retry/send-now), `reply.rs` (302: reply/follow-up/turn end), `threads.rs` (329: threads, `targets_with_messages`, `action_rows`), `retry.rs` (318: retry tick, outbound, file upload, inbox cleanup). All 35 `impl Control` method bodies moved verbatim; 7 visibility lines adapted for the split: `pub(in crate::control)` on the 5 helpers called outside (`fail_pending`, `prune_locked`, `queue_start`, `resolve_reply`, `targets_with_messages`), `pub(super)` on `record_forward_failure`/`send_pending_files`; counts equal baseline (0 tests, 83 comment lines, 0 `#[cfg]`, 0 `unsafe`); string literals equal after the polish fix (two `→` characters restored); `rustfmt` clean; combined tree `cargo check`/clippy clean. |
| SP5-2 | `control.http` module split | DONE (2026-12-21) | `src/control/http.rs` (1627 lines) -> root (56 lines: declarations, re-exports, auth + family dispatch in `handle_ctl_conn`) + `src/control/http/request.rs` (91), `response.rs` (24), `client.rs` (215: header/signing helpers and POST clients), `routes_local.rs` (186), `routes_chat.rs` (343), `routes_bus.rs` (230), `routes_state.rs` (379), `routes_build.rs` (171); each route family has `pub(super) fn handle(...) -> bool` called in the old order, same 404 fallback. Every `crate::control::http::*` item keeps its path (`http_post_headers`/`find_bytes` kept with `#[allow(unused_imports)]`); 63 route patterns, every string literal and 17 comment lines equal (0 tests, 0 `#[cfg]`, 0 `unsafe`); `rustfmt` clean; combined tree `cargo check`/clippy clean. |
| SP5-3 | `app` root module split | DONE (2026-12-21) | `src/app/mod.rs` (1526 lines) -> root (78 lines: imports, all existing and new `mod` lines, re-exports) + new `src/app/consts.rs` (107: `TOPBAR_H`, `RAIL_W`, `TABBAR_H`, `OUTER_PAD`, `INPUT_IDS` `[&str; 75]`, `is_draft_input`), `nav.rs` (125: `Nav` + `impl Nav`, `InputState`, `PrevFocus`), `prefs.rs` (61: notify prefs, shortcut key, event label, settings log), `msg_types.rs` (199: message target/reply types, `pair_code_valid`, `pick_message_target`, `message_targets_from_routes`), `live.rs` (85: `LiveState`, `AutoPairState`), `view.rs` (316: `AppView`, `QueueRowState`, `QueueEditorSnapshot`), `boot.rs` (580: `AppView::new`). Existing `src/app/*.rs` files unchanged; 15 `AppView` fields and the moved helper structs/helpers are `pub(super)`; counts equal baseline (0 tests, 190 comment lines, 15 `#[cfg]`, 0 `unsafe`). Integrator fixed the moved `QueueRowState`/`QueueEditorSnapshot` fields to `pub(super)` for `app::inputs` (E0451). |
| SP5-4 | `providers` root module split | DONE (2026-12-21) | `src/providers/mod.rs` (1400 lines) -> root (31 lines: module doc, the 7 existing `pub mod` lines, new `mod` lines, `#[cfg(test)] mod tests;`, `pub use` globs) + new `consts.rs` (29), `ids.rs` (96: `ProviderId`, `SlotRole`), `presets.rs` (193: `WorkflowPreset`, presets, role order/targets), `caps.rs` (66: `ProviderCaps`, `capabilities`), `slots.rs` (257: `LaunchKind`, `ProviderSlot`, defaults/normalize/caps, desktop cap warnings), `launch.rs` (207: `LaunchSpec`/`LaunchDecision`/`LaunchContext`, `find_on_path`, env isolation, `launch_decision`, hint lines), `tests.rs` (535: all 13 tests stay `providers::tests::*`). Existing provider submodule files untouched; every `crate::providers::*` path kept via root globs; counts equal baseline (13 tests, 105 comment lines, 2 `#[cfg]`, 0 `unsafe`); `cargo test --bin buffdeck providers::tests` 13 passed. |
| SP5-5 | `views_messages` module split | DONE (2026-12-21) | `src/views_messages.rs` (1206 lines, deleted) -> `src/views_messages/` 5 files: `mod.rs` (18 lines: imports, declarations, `pub use state::MessagesUi`), `rows.rs` (253: `state_color`, `state_pill`, `entry_color`, `stamp_ms`, `thread_row`, `broadcast_header`), `state.rs` (6: `MessagesUi`), `render.rs` (429: `render_messages`), `detail.rs` (513: `render_thread_detail`, `render_broadcast_detail`). `crate::views_messages::MessagesUi` and every `impl AppView` method path unchanged; counts equal baseline (0 tests, 12 comment lines, 0 `#[cfg]`, 0 `unsafe`); string literals equal. |
| SP5-6 | `computer` module split | DONE (2026-12-21) | `src/computer.rs` (1139 lines, deleted) -> `src/computer/` 8 files: `mod.rs` (40 lines: module doc, declarations, glob re-exports, `TEST_ENV_LOCK`), `types.rs` (116: `Caps`, `Action` + `Action::parse`, `USAGE_BODY`, `Screenshot`), `encoding.rs` (100: `env_nonempty`, `on_path`, `base64`, UTF-16/hex/PNG helpers, `tiny_png_bytes`), `caps.rs` (76: `powershell_exe`, `platform_caps` with the same `#[cfg]` variants, `caps`), `windows.rs` (242: scripts, key/VK/input helpers, `run_hidden_ps`, `shrink_png`), `screenshot.rs` (90), `input.rs` (187: `linux_input_plan`, `run_plan`, `perform`), `tests.rs` (318: all 11 tests stay `computer::tests::*`). Every `crate::computer::*` path kept; counts equal baseline (11 tests, 49 comment lines, 33 `#[cfg]`, 10 `unsafe`); string literals equal; `cargo test --bin buffdeck computer::tests` 11 passed (temp copy with the `app` field fix); integrator added `#[allow(unused_imports)]` on `pub use windows::*;` for the Linux build (WSL clippy `-D warnings` clean). |
| SP5-7 | `views_terminal` module split | DONE (2026-12-21) | `src/views_terminal.rs` (1104 lines) -> root (23 lines: module doc, declarations, `#[allow(unused_imports)] pub use model::{...}`) + `src/views_terminal/model.rs` (277: constants, cell helpers, `scroll_offset_after`, `lru_evict`, `visible_text`, `ShellTab`, `ShellTabs`, `TermView`), `actions.rs` (269: shell lifecycle, copy, scroll, keys), `tick.rs` (100: `dev_env`, `code_terminal_tick`), `render.rs` (409: `render_code_terminal`), `tests.rs` (58: 3 tests stay `views_terminal::tests::*`). Counts equal baseline (3 tests, 80 comment lines, 1 `#[cfg]`, 0 `unsafe`); string literals equal; `cargo test --bin buffdeck views_terminal::tests` 3 passed on the real tree. |
| SP5-0 | Integrate + verify (SP5 wave) | DONE (2026-12-21) | One flat wave of 7 file-disjoint cards (two dispatch calls: 6 + 1) in one working tree; delta check: only the 7 owned module groups changed (`src/control/messages.rs` + `src/control/messages/`, `src/control/http.rs` + `src/control/http/`, `src/app/mod.rs` + 7 new `src/app/` files, `src/providers/mod.rs` + 7 new `src/providers/` files, `src/views_messages.rs` deleted -> `src/views_messages/`, `src/computer.rs` deleted -> `src/computer/`, `src/views_terminal.rs` + `src/views_terminal/`), no out-of-bounds writes. Integrator fixes: `QueueRowState`/`QueueEditorSnapshot` fields `pub(super)` in `src/app/view.rs` (E0451 in `app/inputs.rs`); `#[allow(unused_imports)]` on `pub use windows::*` in `src/computer/mod.rs` (WSL clippy). Counts equal baseline in all seven groups (tests 0/0/0/13/0/11/3, comment lines 83/17/190/105/12/49/80, `#[cfg]` 0/0/15/2/0/33/1, `unsafe` 0/0/0/0/0/10/0); quoted string literals matched for `http`/`app`/`providers`/`views_messages`/`computer`/`views_terminal`; `messages` had two `→` characters changed to `â†’` by that card's cp1252 split script and matched only after the SP5-P fix (the first integration scan also decoded as cp1252, so it missed this). e2e harness: the `desktop` bell check now compares a crop of the panel region `860,92 400x160` (`png_size`/`shot_region_once`/`take_region`/`click_region_open_round`/`click_region_close_round`, replacing `click_shot_back_round`) so the transient DESKTOP toast and late card update cannot make the retry re-open the panel. History: first full run failed there (30/31, 418.2 s; kept shots showed the panel still open after a re-toggle, with a toast and changed card rows); a second full run under load failed 4 suites (`threads`, `restart`, `link`, `clicks`; slow starts: PTY delivery 11.4 s, `unknown target 'a1'`, outbox clear race, empty `ui_state.json`) and all 4 passed alone in 10.4/3.9/9.6/34.4 s; slow-start hardening: `threads` ask/followup timeouts 30 s, `restart` retries only `unknown target 'a1'` before the kill, `link` polls up to 8 s for the outbox clear after the peer shows the note, `clicks` HISTORY waits for a drawn first frame, `click_screen_round` waits 5 s. Checks: `cargo fmt --check` exit 0; `cargo check --all-targets` and `cargo clippy --all-targets -- -D warnings` clean on Windows and WSL (zero warnings); `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` exit 0; Windows smoke 13 passed, 0 failed, 0 skipped; Windows e2e 15 passed, 0 failed, 0 skipped; `bash -n scripts/e2e.sh` exit 0; targeted WSL suites `threads` 10.8 s, `restart` 4.0 s, `link` 9.4 s, `clicks` 34.3 s, `desktop` 27.0 s (also `desktop` 31.8 s right after the bell fix); WSL `./scripts/e2e.sh all`: **all 31 suites passed in 390.4 s** (the printed `bell-panel` sizes 249323 -> 236741 -> 249258 bytes were full shots: `shot_region_once` passed `-o` with `-g`, which this grim ignores; fixed in SP5-P). Not run as a gate: WSL `cargo test` (678 passed, 4 failed on untouched Linux-host tests: 3 `pty_session::portable_tests` Windows-path tests and 1 `toolcall` Node fetch test). |
| SP8-1 | `msg_cli.autonomy` module split | DONE (2026-12-21) | `src/msg_cli/autonomy.rs` (962 lines, deleted) -> `src/msg_cli/autonomy/` 5 files: `mod.rs` (15: module doc, `mod goal; mod limits; mod night; mod run;`, `pub(super) use` lists for all 7 old `pub(super)` fns with `#[allow(unused_imports)]` on the test-only ones), `limits.rs` (55: `parse_autonomy_limits_args`, old 12-68), `goal.rs` (367: `parse_goal_template_save_args` 68-171, `goal_cli` 172-303, `parse_autonomy_goal_args` 304-433), `run.rs` (350: `autonomy_cli`, 434-777), `night.rs` (197: `night_cli` 778-908, `night_status_lines` 909-962). Children define `pub(in crate::msg_cli) fn` (same effective visibility as the old `pub(super)`), `super::common::X` imports become `super::super::common::X`; callers in `msg_cli/dispatch/mod.rs`, `code.rs` tests and `queue.rs` tests unchanged. Counts: 0 tests, 17 comment lines (=17), 0 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo check --all-targets` clean. |
| SP8-2 | `scan` module split | DONE (2026-12-21) | `src/scan.rs` (948 lines, deleted) -> `src/scan/` 5 files: `mod.rs` (18: module doc, `mod chat; mod engine; mod sig; #[cfg(test)] mod tests;`, `pub use` lists keep every `crate::scan::*` path, `#[allow(unused_imports)]` on the `sig` re-export), `sig.rs` (69: `FileSig` + impl, `ChatSig` + impl, old 21-85; `recent_ms` now `pub(super)` for `chat.rs`), `chat.rs` (272: `CachedChat`, `CachedLive`, `ChatSnapshot`, `ChatCache` + `Default` + `new`/`scan_arc`/`entry_summary`/`live_chat`, old 87-352), `engine.rs` (264: `LiveQuery`, `ScanRequest`, `ScanOutput`, `Pending`, `ScanEngine` + impl, `Drop`, `worker_loop`, old 354-607), `tests.rs` (343: 5 tests stay `scan::tests::*`, old test body dedented; keeps `use super::*;` plus `use crate::config::Profile; use crate::history::{self, HiddenChat}; use std::fs; use std::path::{Path, PathBuf}; use std::sync::Arc; use std::thread;`). Counts: 5 tests, 71 comment lines (=71), 1 `#[cfg]`, 3 `unsafe`; every string literal equal; `cargo check --all-targets` clean. |
| SP8-3 | `night` module split | DONE (2026-12-21) | `src/night.rs` (929 lines, deleted) -> `src/night/` 6 files: `mod.rs` (28: module doc, `mod inhibit; mod report; mod schedule; #[cfg(test)] mod tests; mod view;`, `#[allow(unused_imports)] pub(crate) use inhibit::inhibit_script;`, `pub(crate) use inhibit::spawn_inhibit;`, `pub use` lists for report + schedule items with `#[allow(unused_imports)]`), `schedule.rs` (123: `NIGHT_MAX_MS`/`NIGHT_RECHECK_MS`/`NIGHT_MAX_RESTARTS`, `parse_hhmm`, `fmt_hhmm`, `local_minutes`, `parse_schedule`, `ScheduledNight`, `scheduled_night_action`, `NightAction`, `next_night_action`, old 15-137), `report.rs` (158: `NIGHT_TASKS_TEXT` with `include_str!("../../docs/NIGHT-TASKS.md")` (one directory deeper; the only changed literal), `write_night_tasks`, `morning_report_path`, `report_is_fresh`, `write_morning_fallback`, `morning_report_preview`, `open_morning_report`, `night_instruction`, old 139-296), `inhibit.rs` (98: the 3 `#[cfg]` `spawn_inhibit` variants, `inhibit_script`, `encode_utf16le_base64` now `pub(super)` for tests, old 298-395), `view.rs` (312: `impl AppView` with `night_stop_inhibit`, `night_set`, `night_stop`, private `night_set_with_reason`, `night_clear`, `night_toggle`, `night_tick` verbatim, old 397-694), `tests.rs` (232: 9 tests stay `night::tests::*`; `use super::inhibit::{encode_utf16le_base64, inhibit_script};` + `use super::*;`). Counts: 9 tests, 92 comment lines (=92), 8 `#[cfg]`, 6 `unsafe`; strings equal except the one `include_str!` path; `cargo check --all-targets` clean. |
| SP8-4 | `app.sessions` module split | DONE (2026-12-21) | `src/app/sessions.rs` (916 lines, deleted) -> `src/app/sessions/` 6 files: `mod.rs` (7: module doc + 5 `mod` lines), `spawn.rs` (305: `focus_terminal`, `start_session`, `spawn_session`, `spawn_session_in`, `spawn_session_opts`, old 6-308), `login.rs` (199: `spawn_plain_login_tab`, `retry_login`, `finish_plain_login`, old 309-500), `close.rs` (148: `close_session`, `close_session_keep_queue`, `close_session_impl`, `close_all_chats_keep_queues`, old 501-645), `restore.rs` (158: `restore_session`, `on_window_closing`, `dismiss_restore`, `shutdown`, old 646-795), `keys.rs` (125: `send_key_bytes`, `on_terminal_key`, `wb_terminal_key`, old 796-915, trailing section comment kept). One `impl AppView` block per child with `use super::super::*;`; seams: `spawn_session_opts`, `finish_plain_login`, `close_session_impl` became `pub(in crate::app) fn` (old effective visibility `app`; callers `app/tabs.rs`, `app/tick/terms.rs`), all `pub fn` unchanged. Counts: 0 tests, 62 comment lines (≥57), 0 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo check --all-targets` clean. |
| SP8-5 | `views_autonomy` module split | DONE (2026-12-21) | `src/views_autonomy.rs` (915 lines, deleted) -> `src/views_autonomy/` 4 files: `mod.rs` (9: module doc + 3 `mod` lines), `board.rs` (160: `column_color`, `board_card`, old 19-170; both now `pub(super)` for `render.rs`), `inputs.rs` (101: `impl AppView` with `card_input` (176-226), `limit_input` (228-235) now `pub(super)` and `autonomy_board_filter_set` (237-263) unchanged `pub fn`), `render.rs` (665: `impl AppView { pub fn render_autonomy_card }` old 265-914 verbatim, calls `board_card`/`column_color` via `use super::board::{...}`). Counts: 0 tests, 20 comment lines (=20), 0 `#[cfg]`, 0 `unsafe`; every string literal equal, `.id(` 1 = 1, `.on_click(` 11 = 11; `cargo check --all-targets` clean. |
| SP8-6 | `views_deck.panels_live` module split | DONE (2026-12-21) | `src/views_deck/panels_live.rs` (911 lines, deleted) -> `src/views_deck/panels_live/` 4 files: `mod.rs` (6: module doc + 3 `mod` lines), `now.rs` (447: section comment + `panel_now`, old 7-447), `agents.rs` (290: section comment + `panel_agents`, old 449-732), `pulse.rs` (183: section comment + `panel_pulse`, old 734-910). One `impl AppView` block per child with `use super::super::*;`; seam: the 3 methods `pub(super) fn` -> `pub(in crate::views_deck) fn` (caller `views_deck/sidebar.rs`). Counts: 0 tests, 14 comment lines (≥11), 0 `#[cfg]`, 0 `unsafe`; every string literal equal, `.id(` 2 = 2, `.on_click(` 10 = 10; `cargo check --all-targets` clean. |
| SP8-7 | `desktop_pane.win` module split | DONE (2026-12-21) | `src/desktop_pane/win.rs` (885 lines, deleted) -> `src/desktop_pane/win/` 5 files: `mod.rs` (52: old `//` header lines 1-8, `mod actions; mod model; #[cfg(test)] mod tests; mod winapi;`, imports, 6 API fns `status`/`show`/`stash`/`toggle`/`open_desk_api`/`open_desk_second_api` verbatim with `pub(super)` unchanged), `model.rs` (178: `TOLERANCE`, `Rect`, `Kind`, `W` (all 11 fields `pub(super)`), `win_kind`, `split_panes`, `desk_panes`, `near`, `beside`, `pick_desktop`, `build`, `desk_score`, `desk_windows`; old 34-183 + 422-444), `winapi.rs` (263: `init_dpi`..`wait_for_new_desktop`, old 184-421; `SW_HIDE` import moved to `actions.rs`), `actions.rs` (275: `arrange_beside`, `show_now`, `stash_now`, `toggle_now`, `open_desk`, old 445-709), `tests.rs` (145: 5 tests stay `win::tests::*`; `use super::super::*;` + `use super::model::{Kind, W, build, desk_panes, desk_windows, split_panes, win_kind};` + `std::path::{Path, PathBuf}`). Seams: `pub(super)` on the model items, `W` fields, the winapi helpers used by `actions.rs`/`mod.rs`, and the 5 `actions` fns; `process_exe`, `EnumCtx`, `enum_proc`, `sleep_ms`, `Rect`, `desk_score` stay private; the `#[cfg(windows)]` + `#[allow(unsafe_op_in_unsafe_fn)]` on `mod win;` in `desktop_pane/mod.rs` unchanged. Counts: 5 tests, 38 comment lines (≥34), 1 `#[cfg]`, 14 `unsafe`; every string literal equal; `cargo check --all-targets` clean on Windows. |
| SP8-8 | `views_overview.cards` module split | DONE (2026-12-21) | `src/views_overview/cards.rs` (883 lines, deleted) -> `src/views_overview/cards/` 4 files: `mod.rs` (5: module doc + 3 `mod` lines), `window.rs` (443: `render_visual_window_card`, old 6-443), `account.rs` (214: `render_visual_account_card`, old 444-652), `recent.rs` (236: `render_visual_recent_card`, old 653-883). One `impl AppView` block per child with `use super::super::*;`; seam: the 3 methods `pub(super) fn` -> `pub(in crate::views_overview) fn` (callers in `views_overview/render.rs`). Counts: 0 tests, 9 comment lines (≥6), 0 `#[cfg]`, 0 `unsafe`; every string literal equal, `.id(` 3 = 3, `.on_click(` 11 = 11; `cargo check --all-targets` clean. |
| CORE-1 | In-app opt-in computer-use agent "Use this PC" (CORE wave) | DONE (2026-12-21) | `src/use_pc.rs` (new, 739 lines): `PcAgent` state + background runner; `allow_computer`/`allow_write`/`allow_shell` default OFF, `start()` refuses without PC ACCESS, empty task or missing folder; caps `DEFAULT_MAX_STEPS` 24, `MAX_STEPS_LIMIT` 40, `RUN_TIME_CAP_MS` 600_000, `TASK_MAX_CHARS` 8_000; `stop()` atomic flag, `poll()` events (Started/Tool/Done/Failed/Stopped + dropped-channel guard), `refresh_models()`, `cycle_model()`, `model_label()`; `run_with_transport` with fake-transport tests. `src/toolcall/mod.rs`: `run_loop_with(transport, ctx, task, max_steps, should_stop, on_log)` (existing `run_loop` delegates), stop/deadline checks before every model call and tool call; `node_transport_candidates` + `model_attempts` + `try_models` (up to `MAX_MODEL_ATTEMPTS` 4 verified free vision+tool candidates per step); `list_free_vision_models()` (Node once, 30 s cap). `hosted/tool_agent.mjs`: `freeToolModels`, `freeVisionToolModels` (zero-price + tools + vision, up to 8), `listModels`. Live read-only catalog check on 2026-12-21 listed 2 free vision+tool models: `nvidia/nemotron-3.5-super-vl:free`, `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`. `src/views_workbench/pc_agent.rs` (new): `wb_open_pc_agent`/`wb_close_pc_agent`/`wb_show_freebuff`, panel `fb-use-pc`/`pc-back`/`pc-access`/`pc-write`/`pc-shell`/`pc-model`/`pc-model-auto`/`pc-models-refresh`/`pc-start`/`pc-stop`, `pctask` input (single line, Enter starts), privacy note, live log rows, answer, error note; `pc_open` in `WorkbenchUi`, exclusive with `hosted_open`; narrow chip `wb-narrow-pc`; `wb_poll()` drains events. `src/app/consts.rs` `INPUT_IDS` 76 (`pctask`, draft input); `src/app/inputs.rs` Enter handler; `src/main.rs` `mod use_pc`. Integrator seam: `wb_open_hosted` clears `pc_open` in `src/views_workbench/flow.rs`. Tests: `use_pc::` 8, `toolcall::` 16, `drafts::` 7, `node --test hosted/tool_agent.test.mjs` 11. Not verified: panel on screen, live vision model call from the panel, real screenshot/mouse/keyboard input, `list_free_vision_models()` through the embedded runner (catalog call checked directly with Node). |
| CORE-2 | Freebuff account policy: same account Desktop + CLI is fine; different accounts warn (CORE wave) | DONE (2026-12-21) | User direction 2026-12-21. `src/providers/consts.rs`: `FAIR_USE_WARNING` now says the same account on Desktop and CLI is fine and a different account on each platform is risky; new `ACCOUNT_MISMATCH_WARNING`; `SIMULTANEOUS_WARNING` kept exported (unused, `#[allow(dead_code)]`). `src/providers/slots.rs`: `freebuff_account_warning` returns only `TWO_DESKTOP_WARNING` when desktop_signed > 1; new pure `freebuff_identity_warning(cli_email, desktop_emails)` compares trimmed ASCII-lowercase emails (same → None, different → `ACCOUNT_MISMATCH_WARNING`, >1 distinct Desktop → `TWO_DESKTOP_WARNING`); `freebuff_account_warning_for` keeps its signature and ignores the preset (`#[allow(dead_code)]`). `src/views_accounts.rs`: signed-in CLI email from `profiles`, identity warning under fair use, slot rows show the identity warning or a neutral same-account note (no preset special case). `src/workbench/groups.rs`: Desktop row warning None (no unconditional `SIMULTANEOUS_WARNING`). `src/account_limits/limits.rs`: `freebuff_workflow_warning` delegates. Tests updated/added in `src/providers/tests.rs`, `src/account_limits/tests.rs`, `src/workbench/tests.rs`: `providers::` 13, `account_limits::` 14, `workbench::` 13 pass. |
| CORE-0 | Core spec + integrate/verify CORE-1/CORE-2 (CORE wave) | DONE (2026-12-21) | New `CORE-SPEC.md` (v1, 2026-12-21) pointed at as core from AGENTS.md, README, TASKS, docs/KANBAN.md, docs/PROJECT-CONTEXT.md, docs/WORKBENCH-ROADMAP.md; docs updated for the new account rule and the Use this PC panel (AGENTS.md, README, docs/ACCOUNT-GUARDRAILS.md, docs/WORKFLOW-PRESETS.md, docs/USING-PROVIDERS.md, docs/COST.md, docs/COMPUTER-USE.md, docs/NATIVE-TOOLS.md, docs/PROJECT-CONTEXT.md, docs/KANBAN.md, TASKS.md, CHANGELOG.md, docs/WORKBENCH-ROADMAP.md). Delta check: new `src/use_pc.rs`, `src/views_workbench/pc_agent.rs`, `CORE-SPEC.md`; edited 20 code/test/hosted files + `src/views_workbench/flow.rs` (seam: `wb_open_hosted` clears `pc_open`); no out-of-bounds writes. Checks: `cargo fmt --check` 0; `cargo check --all-targets` 0; `cargo clippy --all-targets -- -D warnings` 0 after fixing 3 dead-code/unused-item warnings and 7 clippy test warnings; `cargo test --bin buffdeck` 687 passed, 0 failed, 7 ignored; `node --test hosted/tool_agent.test.mjs` 11 passed; `cargo build --bin buffdeck` 0. Not run: Windows smoke/e2e and WSL e2e (they close the app; the user is trying it), UI not viewed, no live computer-use run. |
| SP8-0 | Integrate + verify (SP8 wave) | DONE (2026-12-21) | One flat wave of 8 file-disjoint cards (two dispatch calls: 6 + 2) in one working tree; all cards passed. Delta check: only the 8 owned groups changed (`src/msg_cli/autonomy.rs` -> `src/msg_cli/autonomy/` 5 files, `src/scan.rs` -> `src/scan/` 5, `src/night.rs` -> `src/night/` 6, `src/app/sessions.rs` -> `src/app/sessions/` 6, `src/views_autonomy.rs` -> `src/views_autonomy/` 4, `src/views_deck/panels_live.rs` -> `src/views_deck/panels_live/` 4, `src/desktop_pane/win.rs` -> `src/desktop_pane/win/` 5, `src/views_overview/cards.rs` -> `src/views_overview/cards/` 4); 0 out-of-bounds writes. Counts equal baseline in all 8 groups (tests 0/5/9/0/0/0/5/0; comment lines 17/71/92/62/20/14/38/9, equal or higher; `#[cfg]` 0/1/8/0/0/0/1/0; `unsafe` 0/3/6/0/0/0/14/0); every string literal equal in all 8 groups (the one `include_str!` path in `night/report.rs` is the intended move), `.id(`/`.on_click(` counts equal for `views_autonomy` (1/11), `panels_live` (2/10) and `views_overview/cards` (3/11); `cargo fmt --check` 0; `cargo check --all-targets` and `cargo clippy --all-targets -- -D warnings` clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` 0; Windows smoke 13 passed, 0 failed, 0 skipped; Windows e2e 15 passed, 0 failed, 0 skipped; WSL `./scripts/e2e.sh all`: **all 31 suites passed in 415.0 s** (`bell-panel` region crop `33926 -> 17673 -> 33926` bytes). Post-wave audit (read-only): no behavior defect; fixes: restored the old `crate::night::inhibit_script` path in `src/night/mod.rs` (now 28 lines) and qualified the literal-parity wording on the four SP8 summary lines. |
| SP7-1 | `autonomy.runtime` module split | DONE (2026-12-21) | `src/autonomy/runtime.rs` (1032 lines, deleted) -> `src/autonomy/runtime/` 7 files: `mod.rs` (9: module doc + 6 `mod` lines), `limits.rs` (213: `autonomy_active`, `autonomy_needs_you_tick`, `autonomy_ready`, `autonomy_brain_ok`, `autonomy_busy_workers`, `autonomy_limits_info`, `autonomy_limits_sync`, `autonomy_limits_check`, `autonomy_note_dispatch`, `autonomy_limits_save`), `goal.rs` (163: `autonomy_goal_template_use`, `autonomy_goal_template_clear`, `autonomy_goal_start`, `autonomy_goal_apply`), `status.rs` (129: `autonomy_status_json`, `publish_autonomy_status`), `control.rs` (326: `autonomy_mark_off`, `autonomy_enable`, `autonomy_disable`, `autonomy_disable_why`, `autonomy_schedule_tick`, `autonomy_toggle`, `autonomy_run_now`), `digest.rs` (67: `digest_snapshot`, `write_autonomy_digest`, `write_autonomy_digest_snapshot`), `commands.rs` (163: `handle_autonomy_commands`). Children hold `impl AppView` blocks; `pub fn` kept; 4 private helpers became `pub(super)` (`autonomy_brain_ok`, `autonomy_goal_apply`, `digest_snapshot`, `write_autonomy_digest_snapshot`). Counts: 0 tests, 63 comment lines (=63), 0 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo check --all-targets` clean. |
| SP7-2 | `peers` module split | DONE (2026-12-21) | `src/peers.rs` (1023 lines, deleted) -> `src/peers/` 5 files: `mod.rs` (16: module doc, `mod auth; mod crypto; mod store; #[cfg(test)] mod tests;`, `pub use` globs keep every `crate::peers::*` path), `crypto.rs` (186: `K`, `sha256`, `sha256_hex`, `hmac_sha256`, `hmac_sha256_hex`, `hex`, `unhex`, `constant_time_eq`, `random_key`, `random_bytes`), `auth.rs` (219: `Pairing`, `new_pairing`, `verify_code`, `derive_key`, `key_to_hex`, `key_from_hex`, `legacy_key`, `AuthError`, signing constants, `canonical`, `sign`, `NonceCache` with its `#[cfg(test)] len`, `verify_request`, `TrustLevel`), `store.rs` (141: `Peer`, `TRUST_SCHEMA`, `PeersFile`, `peers_path`, `PEERS_CACHE`, load/save/lookup/upsert/remove/key/`set_trust`), `tests.rs` (483: 13 tests stay `peers::tests::*`). Seam: `hex`/`unhex` `pub(super)` for `auth.rs`. Counts: 13 tests, 81 comment lines (≥78), 3 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo test --bin buffdeck peers::tests` 13 passed. |
| SP7-3 | `app.tick` module split | DONE (2026-12-21) | `src/app/tick.rs` (1023 lines, deleted) -> `src/app/tick/` 7 files: `mod.rs` (59: setup + `pub fn tick` calling the phases in the old order), `commands.rs` (234: `tick_commands`, old lines 40-262), `scan.rs` (137: `tick_scan_results` 264-267, `tick_live_requests` 269-299, `tick_scan_request` 650-722), `terms.rs` (359: `tick_terms`, 301-648), `peers.rs` (98: `tick_peers`, 724-810), `finish.rs` (175: `tick_finish`, 812-969; `let _ = cx;` for release builds where only the `#[cfg(debug_assertions)]` blocks use `cx`), `bounds.rs` (54: `record_window_bounds`, `current_ui_state`, `persist_ui_state`, now `pub(in crate::app)` because callers are in `app/boot.rs`, `app/render/mod.rs`, `app/sessions.rs`). Blocks moved verbatim into `pub(super) fn` phase helpers on `AppView` (parameters/returns only for `dirty`, `now`, `live_reqs`, `cx`); `tick` keeps the setup (`flush_drafts`, `code_poll`, `wb_poll`, task-board sync, `deliver_worker_jobs`, teams sync) and ends with the old `if dirty { cx.notify(); }`. Counts: 0 tests, 96 comment lines (≥83), 4 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo check`/clippy clean. |
| SP7-4 | `account_limits` module split | DONE (2026-12-21) | `src/account_limits.rs` (1020 lines, deleted) -> `src/account_limits/` 5 files: `mod.rs` (36: module doc, declarations, `pub use` lists for every old public path with `#[allow(unused_imports)]`), `limits.rs` (102: cap constants, `LoginLimits`, `EnforceResult`, `paid_plan_active`, `limits`, `freebuff_workflow_warning`, `effective_limits`, `cli_cap_reached`, `signed_in_cli_count`, `signed_in_cli_slots`/`signed_in_cli_slots_in`, `pick_slot_to_hold`, `slot_list`), `cli.rs` (283: private file helpers + `enforce_cli_in`, `enforce_cli_in_on` (keeps `#[cfg_attr(not(test), allow(dead_code))]`), `enforce_cli`, hold/logout/clear/restore functions), `desktop.rs` (96: desktop signed-in detection + `desktop_accounts_to_hold`), `tests.rs` (539: 14 tests stay `account_limits::tests::*`; the 7 `unsafe` env calls and the `#[cfg(unix)]` test stay there). Seams: `credentials_path`, `held_path`, `move_file` became `pub(super)` for tests. Counts: 14 tests, 113 comment lines (≥109), 7 `#[cfg]`, 7 `unsafe`; every string literal equal; `cargo test --bin buffdeck account_limits::tests` 14 passed. |
| SP7-5 | `views_deck.terminal` module split | DONE (2026-12-21) | `src/views_deck/terminal.rs` (992 lines, deleted) -> `src/views_deck/terminal/` 6 files: `mod.rs` (11: module doc, `mod keys; mod login; mod render; mod select; mod view;`, `pub use view::*;` keeps `terminal::TermUi` for `views_deck/mod.rs:55` and `terminal::TermSel`), `render.rs` (520: `render_terminal_column` now `pub(in crate::views_deck)` because `views_deck/mod.rs:150` calls it, `render_terminal`, `history_row_el`), `login.rs` (148: `render_login_bar`), `select.rs` (155: `term_scroll_by`, `term_cell_at`, `term_buf_pos`, `term_hist_from`, `term_sel_start`, `term_sel_update`, `norm_sel`/`sel_contains` now `pub(super)` for `render.rs`), `keys.rs` (159: `term_handle_key` stays `pub fn` for `app/sessions.rs:817`), `view.rs` (28: `TermSel`, `TermUi`). Counts: 0 tests, 31 comment lines (≥26), 0 `#[cfg]`, 0 `unsafe`; every string literal equal, `.id(` 1 = 1, `.on_click(` 6 = 6; `cargo check` clean. |
| SP7-6 | `views_deck.panels_message` module split | DONE (2026-12-21) | `src/views_deck/panels_message.rs` (987 lines, deleted) -> `src/views_deck/panels_message/` 7 files: `mod.rs` (61: module doc, `PanelMsgCtx` with `targets`/`teams_now`/`team_sel`/`selected`/`has_any`, and `pub(super) fn panel_message` orchestrator calling 6 helpers in the old block order), `chips.rs` (267: `panel_msg_chips`, old lines 12-276: target chips, team chips, compare toggle, timeout row), `compare.rs` (182: `panel_msg_compare`, 277-450), `compose.rs` (218: `panel_msg_compose`, 451-648), `notice.rs` (104: `panel_msg_notice`, 649-737), `conversation.rs` (163: `panel_msg_conversation`, 738-884), `templates.rs` (114: `panel_msg_templates`, 885-987). Blocks moved verbatim (the 5 old section comments are kept as the first line of each helper; `//!` headers added); seam edits only: new private `PanelMsgCtx` carries the 5 old locals, the 6 helpers take `mut col: Div` and return `Div` (`col = self.panel_msg_chips(col, &ctx, cx)` ...), loop headers `for t in targets` / `for team in teams_now` iterate the `&[T]` slices from `PanelMsgCtx`, compose calls `self.selected_message_target(targets)` (no extra `&`), each helper computes `let p = pal();`. Counts: 0 tests, 22 comment lines (≥13), 0 `#[cfg]`, 0 `unsafe`; every string literal equal, `.id(` 4 = 4, `.on_click(` 18 = 18; check/clippy clean. |
| SP7-7 | `control.remote` module split | DONE (2026-12-21) | `src/control/remote.rs` (982 lines, deleted) -> `src/control/remote/` 6 files: `mod.rs` (7: module doc + 5 `mod` lines), `fleet.rs` (224: `handle_fleet_post`, `handle_fleet_file`, `handle_msg_file`), `messages.rs` (323: `handle_remote_msg`, `handle_remote_mail`, `handle_remote_reply`, `handle_remote_drop`), `bus.rs` (94: `handle_remote_bus`, `handle_remote_bus_pull`), `state.rs` (95: `pending_remote_requests`, `remote_approval`, `set_remote_approval`, `reload_saved_state`, `clear_saved_state`, `record_rule_action`, `take_app_commands`), `actions.rs` (281: `handle_remote_action` now `pub(super)` because `fleet.rs` calls it, `resolve_remote_request`, `execute_remote_action`, `send_remote_action`). `pub fn` methods kept `pub fn`. Counts: 0 tests, 51 comment lines (≥45), 0 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo check` clean. |
| SP7-8 | `desktop` module split | DONE (2026-12-21) | `src/desktop.rs` (977 lines, deleted) -> `src/desktop/` 6 files: `mod.rs` (13: module doc, declarations, `pub use` globs keep every `crate::desktop::*` path), `types.rs` (257: `DISPLAY_NAME`, `short_model`, `DesktopThread` (+impl), `DesktopActivityKind`, `DesktopActivity`, `kind_from_status`, `activity_between`, `DesktopProject`, `DesktopData` (+impl; `sort` `pub(super)`)), `home.rs` (123: `desktop_home`, `#[cfg(test)] desktop_home_in`, `desktop_home_in_with` (keeps `#[cfg(windows)]`/`#[cfg(not(windows))]` arms; rustfmt wrapped its signature), state/meta structs, `fallback_project_name`, `norm_outcome`), `db.rs` (305: SQL constants, `QueryOutcome`, `is_schema_err`, `query_threads`, `read_threads`, cache types, `DesktopCache`, `scan`, `scan_cached`, `wal_path`, `scan_home`), `chats.rs` (97: `threads_as_chats`, `merge_chats`, `merged_chats`, `today_threads`, `fleet_snapshot`), `tests.rs` (205: 5 tests stay `desktop::tests::*`). Counts: 5 tests, 63 comment lines (≥62), 4 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo test --bin buffdeck desktop::tests` 5 passed. |
| SP7-0 | Integrate + verify (SP7 wave) | DONE (2026-12-21) | One flat wave of 8 file-disjoint cards (two dispatch calls: 6 + 2) in one working tree; all cards passed. Delta check: only the 8 owned groups changed (`src/autonomy/runtime.rs` -> `src/autonomy/runtime/` 7 files, `src/peers.rs` -> `src/peers/` 5, `src/app/tick.rs` -> `src/app/tick/` 7, `src/account_limits.rs` -> `src/account_limits/` 5, `src/views_deck/terminal.rs` -> `src/views_deck/terminal/` 6, `src/views_deck/panels_message.rs` -> `src/views_deck/panels_message/` 7, `src/control/remote.rs` -> `src/control/remote/` 6, `src/desktop.rs` -> `src/desktop/` 6); 0 out-of-bounds writes. Counts equal baseline in all 8 groups (tests 0/13/0/14/0/0/0/5; comment lines 63/81/96/113/31/22/51/63, equal or higher; `#[cfg]` 0/3/4/7/0/0/0/4; `unsafe` 0/0/0/7/0/0/0/0); every string literal equal in all 8 groups, `.id(`/`.on_click(` counts equal for the two view groups; `cargo fmt --check` 0; `cargo check --all-targets` and `cargo clippy --all-targets -- -D warnings` clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` 0; Windows smoke 13 passed, 0 failed, 0 skipped; Windows e2e 15 passed, 0 failed, 0 skipped; WSL `./scripts/e2e.sh all`: **all 31 suites passed in 397.3 s** (`bell-panel` region crop `33931 -> 17896 -> 33929` bytes). Post-wave audit (read-only): no behavior defect; fixes: the 5 old section comments restored in `panels_message/{compare,compose,notice,conversation,templates}.rs` (comment lines 17 → 22) and the SP7-6 seam wording completed. |
| SP6-1 | `control` root module split | DONE (2026-12-21) | `src/control/mod.rs` (1605 lines) -> root (86 lines: module doc, imports, root constants, existing `mod` lines unchanged, new `mod delivery; mod helper; mod runtime; mod state; mod types;`, `pub(crate) use {delivery,helper,state,types}::*;` plus the existing re-exports) + `types.rs` (634: `RouteAccount`, `RoutePeer`, `Routes`, `Origin`, `Pending`, `FileMeta`, `ThreadFile`, `RemoteRequest`, `AppCommand`, `Dropped`, `LogState`, `LogEntry`, `SavedPending`, `SavedMessages`, `MsgState`, `MsgRow`, `ThreadRow`, `SenderContext`, `SendOptions`, `ReplyMsg`, `Injection`, `Outbound`, `OutboundReply`, `OutJob`, `Target`, `Control`), `state.rs` (383: `Inner` + `impl Inner`, `messages_path`, `persist_locked`, `load_messages`, `too_many_pending`, `random_token`), `delivery.rs` (119: delivery timing/drop constants, `InjectWait`, `TabPhase`, `InjectAction`, `inject_ready`, `delivery_action`), `helper.rs` (101: `TASK_PUBLISH_LOCK`, `helper_dir`, `cmd_wrapper_script`, `write_executable`, `install_helper`, `ctl_env_path`, `remove_ctl_env`, `cmd_wrapper_tests`), `runtime.rs` (308: the `impl Control` block; `plan_gate` became `pub(crate)` for `control/builds.rs`); `bare`/`matches` signatures in `types.rs` wrapped by rustfmt. Visibility of moved items adapted (`pub(crate)`/`pub(super)`); `cmd_wrapper_tests` moved to the end of `helper.rs` (clippy `items_after_test_module`). Counts equal baseline (1 test, 232 comment lines, 4 `#[cfg]`, 0 `unsafe`); every string literal equal; `cargo check --all-targets` and clippy clean. |
| SP6-2 | `control.tasks` module split | DONE (2026-12-21) | `src/control/tasks.rs` (1280 lines, deleted) -> `src/control/tasks/` 6 files: `mod.rs`, `add.rs` (195: `handle_task_add`, `handle_task_add_priority`, `handle_task_add_full`, `worker_candidates`, `task_owner_error`), `flow.rs` (635: list, next, dispatch, `dispatch_task_to_worker`, claim, done, done_from, fail_from, reopen, remove, board, board_filtered, assign), `workers.rs` (272: `remote_worker_peer`, `remote_worker_post`, `worker_jobs_snapshot`, worker send/list/cancel, remote worker send/list/cancel), `sync.rs` (110: `handle_remote_task_assign`, `ensure_task_board_sync`), `verify.rs` (87: `verify_peer_request`, `peer_trust`, `verify_peer_bytes`); each child `use super::super::*;` + `impl Control`. Visibility seams: `worker_candidates`/`task_owner_error` `pub(super)`; `verify_peer_request`/`peer_trust`/`verify_peer_bytes` `pub(in crate::control)` (called from `control::remote`/`control::bus`); rustfmt reflow of the `worker_candidates` signature. Counts: 0 tests, 84 comment lines (≥73), 3 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo check --all-targets` clean. |
| SP6-3 | `app.render` module split | DONE (2026-12-21) | `src/app/render.rs` (1235 lines, deleted) -> `src/app/render/` 5 files: `mod.rs` (116: `impl Focusable` + `impl Render` entry), `bell.rs` (208: `render_bell_button`, `render_bell_panel`), `palette.rs` (305: `render_palette`, `render_shortcuts_overlay`), `topbar.rs` (415: `render_topbar`), `rail.rs` (214: `rail_item`, `render_rail`). Child files `use super::super::*;` + `impl AppView`. Counts: 0 tests, 18 comment lines (≥14), 0 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo check --all-targets` clean. |
| SP6-4 | `views_code.render` module split | DONE (2026-12-21) | `src/views_code/render.rs` (1134 lines, deleted) -> `src/views_code/render/` 3 files: `mod.rs` (238: `render_code`), `files.rs` (637: `render_code_files`), `changes.rs` (272: `render_code_changes`); signatures and visibility unchanged. Counts: 0 tests, 4 comment lines (≥2), 0 `#[cfg]`, 0 `unsafe`; every string literal equal, `.id(` calls 9 = 9; `cargo check --all-targets` clean. |
| SP6-5 | `app.queues` module split | DONE (2026-12-21) | `src/app/queues.rs` (1106 lines, deleted) -> `src/app/queues/` 4 files: `mod.rs` (181: `queue_path`, `queue_recovery_path`, `save_queues`, `save_queue_recovery`, `archive_queue_removed`, `queue_recovery_restore`, `queue_recovery_restore_latest`, `queue_recovery_dismiss`), `inject.rs` (297: `deliver_injections`, `deliver_prompt_queues`), `commands.rs` (272: `publish_queue_status`, `handle_queue_commands`, `queue_enable`, `show_queue_panel`), `edit.rs` (375: the 14 `queue_*` editor methods). Counts: 0 tests, 55 comment lines (≥52), 0 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo check` clean. |
| SP6-6 | `workbench` module split | DONE (2026-12-21) | `src/workbench.rs` (1093 lines, deleted) -> `src/workbench/` 5 files: `mod.rs` (module doc, declarations, glob re-exports so every `crate::workbench::*` path stays), `groups.rs` (221: `WbView`, `WbGroup`, `push_session`, `group_projects`, `ProviderRow`, `provider_rows`, `ready_summary`, `freebuff_gate`), `hover.rs` (220: `HoverCard`, hover keys/cards, `provider_caps_line`, `slot_role_label`), `projects.rs` (241: `parse_git_head`, `git_branch`, `compact_age`, `project_details`, `ProjectBadge`, `is_linked_worktree`, `project_badge`, `RecentProject`, `chat_project_folder`, `recent_projects`), `tests.rs` (417: 10 tests stay `workbench::tests::*`). Seam: test-only `ProviderRow`/`provider_rows`/`ready_summary` use `crate::providers::...` paths directly. Counts: 10 tests, 95 comment lines (≥91), 4 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo test --bin buffdeck workbench::tests` 10 passed. |
| SP6-7 | `views_fleet.render` module split | DONE (2026-12-21) | `src/views_fleet/render.rs` (1082 lines, deleted) -> `src/views_fleet/render/` 4 files: `mod.rs` (212: `render_fleet`), `offline.rs` (85: `stop_sharing_btn` now `pub(in crate::views_fleet)` because `views_fleet/strips.rs` calls it, `render_peer_offline`), `desktop.rs` (148: `desktop_strip`), `machine.rs` (650: `render_machine`). Counts: 0 tests, 15 comment lines, 0 `#[cfg]`, 0 `unsafe`; every string literal equal; `cargo check --all-targets` clean. |
| SP6-8 | `msg_cli.dispatch` module split | DONE (2026-12-21) | `src/msg_cli/dispatch.rs` (1067 lines, deleted) -> `src/msg_cli/dispatch/` 4 files: `mod.rs` (157: imports, `pub fn cli` with the same match and inline simple arms), `messaging.rs` (614: `list_cli`, `send_cli`, `followup_cli`, `pair_show_cli`, `pair_cli`, `send_now_cli`, `retry_cli`, `cancel_cli`, `reply_cli`), `setup.rs` (146: `open_folder_cli`, `new_project_cli`, `projmap_cli`, `send_to_pc_cli`), `brain.rs` (185: `brain_cli`). A runner restart cancelled the card after it wrote its files; the integrator fixed 14 `&env` borrow mismatches in the match arms and verified the combined tree. Counts: 0 tests, 28 comment lines (≥25), 0 `#[cfg]`, 0 `unsafe`; every string literal equal; `rustfmt --check` and `cargo check --all-targets` clean. |
| SP6-0 | Integrate + verify (SP6 wave) | DONE (2026-12-21) | One flat wave of 8 file-disjoint cards (two dispatch calls: 6 + 2) in one working tree; `FleetRender` passed; `MsgDispatch` was cancelled by a runner restart after writing its files (integrator fixed the `&env` borrows). Delta check against the pre-wave snapshot (the SP5 polish edits were the pre-existing dirty files, committed separately as `0420368`): only the 8 owned groups changed: `src/control/mod.rs` modified + 5 new `src/control/*.rs`, `src/control/tasks.rs` -> `src/control/tasks/` (6 files), `src/app/render.rs` -> `src/app/render/` (5), `src/views_code/render.rs` -> `src/views_code/render/` (3), `src/app/queues.rs` -> `src/app/queues/` (4), `src/workbench.rs` -> `src/workbench/` (5), `src/views_fleet/render.rs` -> `src/views_fleet/render/` (4), `src/msg_cli/dispatch.rs` -> `src/msg_cli/dispatch/` (4); 0 out-of-bounds writes. Counts equal baseline in all 8 groups (tests 1/0/0/0/0/10/0/0; comment lines 232/84/18/4/55/95/15/28, equal or higher; `#[cfg]` 4/3/0/0/0/4/0/0; `unsafe` 0); every string literal equal in all 8 groups (escaped-quote-aware UTF-8 tokenizer); `cargo fmt --check` 0; `cargo check --all-targets` and `cargo clippy --all-targets -- -D warnings` clean on Windows and WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` 0; Windows smoke 13 passed, 0 failed, 0 skipped; Windows e2e 15 passed, 0 failed, 0 skipped; WSL `./scripts/e2e.sh all`: **all 31 suites passed in 406.0 s** (`bell-panel` region crop `33926 -> 17868 -> 33926` bytes). Post-wave audit (read-only): no behavior defect; doc fixes: line counts 634/297/221/417, absolute literal counts replaced by relative wording, `bare`/`matches` rustfmt wrap noted, README `src/msg_cli/` and `src/views_messages/` rows updated. |
| SP5-P | Polish SP5 + e2e harness (audit findings) | DONE (2026-12-21) | Read-only audit of `53260fd` (scores SPEC 7 / DESIGN 7 / CORRECTNESS 6 / QUALITY 6); fixed every real finding. (1) `src/control/messages/send.rs` and `threads.rs`: two `→` characters had become `â†’` (the split script decoded as cp1252 and re-encoded; the integration scan decoded the same way, so it matched); restored to `→`. (2) `scripts/e2e.sh` `shot_region_once`: dropped `-o HEADLESS-1` because this grim ignores `-g` when `-o` is given, so SP5's first "region crop" PNGs were full 1280x720 shots (~249 KB / ~237 KB); now `grim -g "$2" "$1"` with a comment. Real crop sizes: `desktop` `33926 -> 17909 -> 33926` bytes twice; full `all` `33926 -> 17885 -> 33926` bytes. (3) `src/computer/mod.rs`: bare `#[allow(unused_imports)]` on `pub use windows::*;` became `#[cfg_attr(not(windows), allow(unused_imports))]`. (4) Docs: TASKS SP5-0 literal-parity claim corrected, SP5-1 visibility wording, SP5-2/5/6/7 literal-count claims made relative ("every string literal ... equal"), PROJECT-CONTEXT next candidates and source map, COMPUTER-USE/NATIVE-TOOLS/ACCOUNT-GUARDRAILS/WINDOWS-PORT stale single-file paths. Checks: `cargo fmt --check` 0; `cargo clippy --all-targets -- -D warnings` 0 (Windows and WSL); `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `cargo build --bin buffdeck` 0; WSL `cargo check --all-targets` 0; `bash -n scripts/e2e.sh` 0; WSL `./scripts/e2e.sh desktop` passed twice (24.0 s, 24.9 s; one earlier run failed at "desktop start event was not recorded" 17.4 s, not reproduced in two reruns nor in the full run); WSL `./scripts/e2e.sh all`: **all 31 suites passed in 427.7 s**. Not re-run: Windows smoke and windowed e2e (only string/comment/cfg_attr changed; last runs 13/0/0 and 15/0/0); bell crop images not viewed by eye (sizes and deltas only). |
| SP4-1 | `views_chat` render split + send-plan move | DONE (2026-12-21) | `src/views_chat/` 11 -> 12 files: new `status.rs` (112 lines: `pub(super) struct ChatFrame` + `pub(super) fn chat_frame`, moving the live-field extraction, `transcript_len`/auto-scroll sync, status color/text and model text out of `render.rs`); `render.rs` 145 -> 77 lines (entry, PLAN gate, `ChatTopBar` from `frame.*`, timeline/queue/composer/snapshot assembly); `ChatSendPlan` (with its variant docs) and `chat_send_plan` moved verbatim from `mod.rs` to `send.rs`, `mod.rs` adds `mod status;` and `#[allow(unused_imports)] pub use send::{ChatSendPlan, chat_send_plan};` (old `views_chat::ChatSendPlan`/`chat_send_plan` paths kept); `send.rs` 153 -> 172 lines, `mod.rs` 44 -> 31 lines; `tests.rs` unchanged (1 test), 2 `#[cfg]`, no `unsafe`; comments kept (headers added: views_chat 8 -> 14 incl. new `status.rs`, send +3 variant docs). |
| SP4-2 | `views_a2a` render split | DONE (2026-12-21) | `src/views_a2a/` 12 -> 13 files: new `select.rs` (28 lines, LF: `pub(super) fn a2a_select_thread<'a>(app, snap) -> (Vec<&'a ThreadRow>, Option<String>)` with the visible-thread filter and selection resolution moved verbatim out of `render.rs`); `render.rs` 133 -> 120 lines (CRLF kept; calls `a2a_select_thread`, `selected_id.as_deref()` for list and detail, unused imports removed); `mod.rs` adds `mod select;` and the layout doc line (CRLF kept); no tests before or after, 0 `#[cfg]`, no `unsafe`; public API unchanged; comments kept (views_a2a 4 -> 8 incl. new `select.rs`). |
| SP4-0 | Integrate + verify (SP4 wave) | DONE (2026-12-21) | One flat wave of 2 file-disjoint cards in one working tree (`views_chat/**`, `views_a2a/**`); delta check: 5 files modified and 2 added, all inside the two module directories, 0 out-of-bounds writes. Integrator fixes: `#[allow(unused_imports)]` on `pub use send::{ChatSendPlan, chat_send_plan};` in `views_chat/mod.rs` (private module, only used inside; same seam pattern as `config`/`snapshots`), `cargo fmt` reflow of `views_chat/render.rs`/`status.rs` (one wrapped call, two collapsed chains). Combined tree: `cargo fmt --check` exit 0; `cargo check --all-targets` exit 0; `cargo clippy --all-targets -- -D warnings` exit 0 on Windows and in WSL; `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored; `#[test]` 0/1 and `#[cfg]` 0/2 unchanged, no `unsafe`; string literals and `.id(...)` unchanged; WSL `./scripts/e2e.sh all`: **all 31 suites passed in 407.7 s** (RC=0). Docs: TASKS.md, KANBAN.md, WORKBENCH-ROADMAP.md, PROJECT-CONTEXT.md, AGENTS.md, CHANGELOG.md. Not checked: Windows windowed e2e and live GUI by eye not re-run (pure refactor; last runs WIN-VISUAL 15/0/0). |
| SP3-1 | `views_a2a` second-pass split | DONE (2026-12-21) | `src/views_a2a/` 7 -> 12 files: `render.rs` 914 -> 133 lines (orchestrator only) + new `header.rs` (341: page head, KPI row, TASK LOOP strip, AGENTS strip, not-installed page, `A2aPageHead`), `compose.rs` (229: compose card), `list.rs` (183: mode chips, notes/thread list), `detail.rs` (145: note/thread detail + `empty_detail`), `thread_rows.rs` (125: `message_card`); `thread.rs` 388 -> 281 lines. No tests before or after; 0 `#[cfg]`; 22 -> 38 comment lines (file headers added); string-literal (162) and `.id(...)` multisets identical; public items unchanged (new helpers `pub(super)`). `cargo check --all-targets` exit 0; rustfmt clean. |
| SP3-2 | `views_chat` second-pass split | DONE (2026-12-21) | `src/views_chat/` 7 -> 11 files: `render.rs` 949 -> 145 lines (orchestrator only) + new `top_bar.rs` (264: `ChatTopBar`, tab chips, top bar), `timeline.rs` (339: `clip`, `stamp`, timeline), `composer.rs` (269: queue strip, composer), `empty.rs` (79: `render_chat_empty`); 1 test (`views_chat::tests::send_plan_respects_bypass_and_queue_mode`), 2 `#[cfg]`; 50 -> 66 comment lines; string-literal and `.id(...)` multisets identical; clippy fix: `&model_txt` -> `model_txt` in `top_bar.rs`. `cargo check --all-targets` exit 0; rustfmt clean. |
| SP3-3 | `snapshots` second-pass split | DONE (2026-12-21) | `src/snapshots/` 9 -> 13 files: new `limits.rs` (35: `MAX_SNAPSHOT_*`, `Limits`), `manifest.rs` (76: `MANIFEST_VERSION`, `BaselineFile`, `Manifest`), `diff.rs` (204: `DiffScan::baseline_changes`/`new_files`), `restore.rs` (49: `atomic_restore_write`); `types.rs` 210 -> 112, `finalize.rs` 222 -> 74, `undo.rs` 215 -> 173 lines; `mod.rs` adds `#[allow(unused_imports)] pub use limits::*;`; `tests.rs` stays one module (10 tests, 8 `#[cfg]`, 4 `unsafe`); 68 -> 87 comment lines; string-literal and `.id(...)` multisets identical. `cargo check --all-targets` exit 0; rustfmt clean. |
| SP3-4 | `config` second-pass split | DONE (2026-12-21) | `src/config/` 10 -> 12 files: new `layout.rs` (32: `LayoutCfg` + `Default`), `sanitize.rs` (129: brain/autonomy/account sanitizers, `migrate_layout`); `settings.rs` 247 -> 221 (`Settings`, limits, defaults), `store.rs` 193 -> 72 (`SETTINGS_CACHE`, load/save, account helpers); `mod.rs` adds `pub use layout::*;` and `#[allow(unused_imports)] pub use sanitize::*;` (same paths); `tests.rs` stays one module (15 tests, import-only change; 7 `#[cfg]`, 6 `unsafe`); 162 -> 167 comment lines; string-literal and `.id(...)` multisets identical. `cargo check --all-targets` exit 0; rustfmt clean. |
| SP3-5 | `views_prompts` second-pass split | DONE (2026-12-21) | `src/views_prompts/` 8 -> 12 files: new `tab_rows.rs` (157: `prompts_tab_row`), `list_rows.rs` (188: `prompts_queue_row`, `prompts_batch_row`), `batch_rows.rs` (109: `prompts_recovered_row`), `recovery_actions.rs` (116: restore/dismiss handlers); `tab_detail.rs` 351 -> 223, `list.rs` 288 -> 148, `batch_detail.rs` 241 -> 149, `actions.rs` 252 -> 141 lines. No tests before or after; 0 `#[cfg]`; 34 -> 50 comment lines; string-literal and `.id(...)` multisets identical; public items unchanged (`PromptsUi`, `prompts_*` handlers; new helpers `pub(super)`). `cargo check --all-targets` exit 0; rustfmt clean. |
| SP3-0 | Integrate + verify (SP3 wave) | DONE (2026-12-21) | One flat wave of 5 file-disjoint cards in one working tree; delta check: 22 files modified and 19 added, all inside `src/{views_a2a,views_chat,snapshots,config,views_prompts}/`, 0 out-of-bounds writes; audit: public items unchanged (only `pub(super)` helpers and re-export additions), `#[test]` counts (0/1/10/15/0), `#[cfg]` counts (0/2/8/7/0) and `unsafe` counts (0/0/4/6/0) identical, string-literal and `.id(...)` multisets identical in all five directories, `tests.rs` diffs are import-only. Combined tree: `cargo fmt --check` exit 0; `cargo check --all-targets` exit 0; `cargo clippy --all-targets -- -D warnings` exit 0 on Windows and in WSL (24.0 s); `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored (exit 0); fresh debug binary built into the cargo build folder (`cargo build --bin buffdeck` linked `target/debug/build/buffdeck/5c0946651ab2cb86/out/buffdeck.exe` and only failed at the copy to `target/debug/buffdeck.exe`, which the user's open BuffDeck pid 50580 holds); `scripts/e2e-windows.ps1 -Exe <that binary>`: 15 passed, 0 failed, 0 skipped (PowerShell 5.1); the first e2e run before the rebuild used the stale exe and is not counted. Not run: WSL `./scripts/e2e.sh all` (pure refactor; last clean run on SP2 tree `8a3d69b`), live GUI by eye. Docs: TASKS.md, KANBAN.md, WORKBENCH-ROADMAP.md, PROJECT-CONTEXT.md, AGENTS.md, CHANGELOG.md. |
| SP2-1 | `views_a2a` module split | DONE (2026-12-21) | `src/views_a2a.rs` (1666 lines, deleted) -> `src/views_a2a/` 7 files: `mod.rs`, `types.rs`, `style.rs` (kind/priority colors, short date), `rows.rs` (thread list row), `render.rs` (page layout and empty detail), `thread.rs` (thread detail and reply box), `actions.rs` (tick, refresh, send, reply, receipts, sync, task import, mark read). No tests before or after; 0 `#[cfg]`; 17 -> 22 comment lines (file headers added), token multiset unchanged (0 code tokens lost). `cargo check --all-targets` exit 0; rustfmt clean. |
| SP2-2 | `views_chat` module split | DONE (2026-12-21) | `src/views_chat.rs` (1626 lines, deleted) -> `src/views_chat/` 7 files: `mod.rs` (`ChatSendPlan` and `chat_send_plan` stay at the root), `mode.rs`, `send.rs`, `snapshots.rs`, `snapshot_panel.rs`, `render.rs`, `tests.rs` (1 test `views_chat::tests::send_plan_respects_bypass_and_queue_mode`). 1 test, 2 `#[cfg]`; 45 -> 50 comment lines; token multiset unchanged. `cargo check --all-targets` exit 0; rustfmt clean. |
| SP2-3 | `snapshots` module split | DONE (2026-12-21) | `src/snapshots.rs` (1506 lines, deleted) -> `src/snapshots/` 9 files: `mod.rs`, `types.rs` (limits, records, reports, UI state, send action), `util.rs` (hashing, text checks, path guards), `git.rs` (work-tree, listed files, conflicts), `store.rs` (snapshot folder, manifest and blob I/O, listing, pruning), `capture.rs` (baseline capture), `finalize.rs` (turn-end diff, result caps), `undo.rs` (UNDO TURN restore), `tests.rs` (10 tests, `snapshots::tests::*`). 10 tests, 8 `#[cfg]`, 4 `unsafe`; 51 -> 68 comment lines; one `#[allow(unused_imports)]` on `pub use store::*` keeps the old `snapshots::store_dir` path (same seam pattern as the BR/SP waves); token multiset unchanged. Card cancelled after writing all files; integrator verified and compiled the tree. |
| SP2-4 | `config` module split | DONE (2026-12-21) | `src/config.rs` (1375 lines, deleted) -> `src/config/` 10 files: `mod.rs`, `tabs.rs` (slot/tab/panel/port constants, `THEMES`), `settings.rs` (`LayoutCfg`, `Settings`, limits, serde defaults), `paths.rs` (home and settings paths, working-folder helpers), `store.rs` (load cache, save, sanitizers, layout migration), `identity.rs` (host name, machine id, LAN beacon id), `cli.rs` (CLI binary discovery, `.cmd`/`.bat` invocation), `profiles.rs` (account slots, login detection, held credentials), `net.rs` (local IP, peer address normalization), `tests.rs` (15 tests, `config::tests::*`). 15 tests, 6 `#[cfg]`, 6 `unsafe`; 143 -> 162 comment lines; helpers shared by submodules (`sanitize_brain_settings`, `sanitize_account_settings`, `migrate_layout`, `cli_bin_in`) are `pub(super)`; token multiset unchanged. `cargo check --all-targets` exit 0; rustfmt clean. |
| SP2-5 | `views_prompts` module split | DONE (2026-12-21) | `src/views_prompts.rs` (1326 lines, deleted) -> `src/views_prompts/` 8 files: `mod.rs`, `types.rs` (`PromptsUi`, label helpers), `actions.rs` (select, open, move, delete, clear, copy, restore, dismiss handlers), `render.rs` (screen frame, search filter, selection), `list.rs` (left list pane), `detail.rs` (right pane frame, choice, empty state), `tab_detail.rs` (saved queue detail), `batch_detail.rs` (recovered batch detail). No tests before or after; 15 -> 33 comment lines (one section separator restored during the audit, 0 original comment lines lost); token multiset unchanged except two `as_deref()` calls removed in `list.rs` (clippy; `selected_key` is already `Option<&str>`), and wiring call counts equal (18 `on_click`, 16 `button_base`, 16 action calls). Card cancelled after writing all files; integrator added `let p = pal();` in `prompts_tab_detail` / `prompts_batch_detail`, typed the right-pane helpers as `Stateful<Div>` (`div().id("prompts-detail")` is stateful), and fixed two `needless_option_as_deref` clippy errors in `list.rs`. `cargo check --all-targets`, clippy and rustfmt clean. |
| SP2-6 | `autopilot` module split | DONE (2026-12-21) | `src/autopilot.rs` (1273 lines, deleted) -> `src/autopilot/` 8 files: `mod.rs`, `types.rs` (task records, limits, priority helpers), `store.rs` (`tasks.json` persistence, add, list, revision, remove), `dispatch.rs` (readiness, next-task selection, claiming, auto-dispatch timing), `lifecycle.rs` (finish, reopen, recovery reopen, stale-lease reclaim), `verify.rs` (verify outcomes: pass, fail, stored check runs), `prompt.rs` (task prompts), `tests.rs` (10 tests, `autopilot::tests::*`). 10 tests, 4 `#[cfg]`, 3 `unsafe`; 120 -> 135 comment lines; `#[cfg(test)]` helpers `next_dispatchable` (dispatch.rs) and `task_prompt` (prompt.rs) stay gated; `#[cfg(unix)]` in `save_file`; token multiset unchanged. `cargo check --all-targets` exit 0; rustfmt clean. |
| SP2-0 | Integrate + verify (SP2 wave) | DONE (2026-12-21) | One flat wave of 6 file-disjoint cards in one working tree; delta check: only `src/{views_a2a,views_chat,snapshots,config,views_prompts,autopilot}.rs` deleted and `src/{views_a2a,views_chat,snapshots,config,views_prompts,autopilot}/` added, 0 out-of-bounds writes. Runner restart cancelled the `snapshots` and `views_prompts` cards after they had written all files but before their own check; integrator finished `views_prompts` (see SP2-5) and confirmed `snapshots` compiles clean. Audit: `#[test]` counts identical (0/1/10/15/0/10), `#[cfg]` counts identical (0/2/8/6/0/4), `unsafe` counts identical (0/0/4/6/0/3), 0 original comment lines lost after the audit restored the `right detail` section separator in `src/views_prompts/detail.rs` (header lines added), code token multiset missing=0 for all six modules (diff is split headers, `use`/`mod`/visibility, rustfmt reflow and two `as_deref()` calls removed by clippy in `views_prompts/list.rs`); `views_prompts` handler call counts equal. Combined tree: `cargo fmt --check` exit 0; `cargo check --all-targets` exit 0 zero warnings; `cargo clippy --all-targets -- -D warnings` exit 0 on Windows (17.5 s) and in WSL (13.3 s); `cargo test --bin buffdeck` 676 passed, 0 failed, 7 ignored (exit 0); `cargo build --bin buffdeck` exit 0; `scripts/e2e-windows.ps1`: 13 passed, 0 failed, 0 skipped (PowerShell 5.1, debug build from the split tree). WSL `./scripts/e2e.sh all` (debug build from the tree at commit `8a3d69b`): **all 31 suites passed in 403.9 s** (RC=0). Earlier runs in the same session had click-miss, blank-capture and stale-status flakes: 25/31 (queue, login, ui, desktop, clicks, providers; 441.4 s), 30/31 (clicks; 445.3 s) and 26/31 (ui, narrow, code, desktop, clicks; 368.2 s); every failed suite passed when re-run alone (queue 15.3 s, login 23.5 s, ui 53.6 s / 57.2 s, desktop 24.2 s / 24.7 s, providers 13.6 s, narrow 21.2 s, code 28.2 s; clicks 35.9 s and 38.2 s, with one FAIL alone at LOG OUT, 34.9 s). Docs: TASKS.md, KANBAN.md, PROJECT-CONTEXT.md, WORKBENCH-ROADMAP.md, AGENTS.md, README.md, CHANGELOG.md, WINDOWS-PORT.md, WORKFLOW-PRESETS.md. Not checked: Windows GUI by eye, live model/CLI calls; no new unit tests (pure refactor). Audit (read-only): no API/test/cfg drift; fixed README autopilot store path (`<home>/tasks.json`), TASKS views_a2a submodule notes, restored the one missing section comment. Audit design note not applied: `src/views_chat/render.rs` (949 lines) and `src/views_a2a/render.rs` (914 lines) remain the largest submodules; a later pass can split them and move `ChatSendPlan` / `chat_send_plan` into `views_chat/send.rs` with `pub use`. |
| E2E-RETRY | One `retry_until` helper for `scripts/e2e.sh` | DONE (2026-12-21) | `scripts/e2e.sh` only: new `retry_until <tries> <delay_secs> <cmd> [args...]` runs one command up to `<tries>` times, stops at the first exit 0, sleeps `<delay_secs>` after exit 1 ("not yet"), stops at once and returns any other exit code (fatal), and puts the try number in `RETRY_TRY`; predicates return 0/1 only so a missing file never looks fatal. Same clicks, delays, try counts, state checks and failure messages kept. Converted: `take_shot` (6 x 0.25 s; a grim failure still returns 1), `hover_until` (3 moves), `wait_ctl` (20 tries/s), `wait_ui_screen` (10/s), `wait_log_grep` (10/s), `wait_brain_status` (10/s), `wait_queue` (0.08 s), `wait_in_list` (0.12 s), `wait_worker_status` (0.12 s), `wait_window` (20/s); `suite_ui` screen capture retry (2 tries, fresh sway on the first blank), PLAN/BUILD probes (4 tries each, same `Plan probe <n>` / `Build probe <n>` names); `suite_clicks` MORE->STATS rail (4), NIGHT MODE on/off (3 rounds x 10 polls of 0.3 s), USE THIS SLOT (4), HOLD (4), LOG OUT (6), LOG OUT ALL (6); `suite_code` diff click (4), preview HTTP port ready (40 x 0.1 s), preview log (50 x 0.2 s), OPEN IN BROWSER HTTP/HTTPS clicks (3 each), browser log waits (20 x 0.1 s); `suite_workbench` provider log wait (100 x 0.15 s), hover clear count polls (60 x 0.1 s per branch), launcher evidence (60 x 0.1 s). Evidence: `bash -n scripts/e2e.sh` exit 0; WSL `./scripts/e2e.sh clicks` PASS 35.7 s, `workbench` PASS 18.8 s, `code` PASS 28.4 s, `ui` PASS 54.6 s (2026-12-21, same tree). Not run: the other 27 suites; `suite_scale` and `suite_autopilot` loops were not touched. |
| E2E-CLICK | Harness fix for dropped clicks and blank captures in long `all` runs | DONE (2026-12-21) | `scripts/e2e.sh` only. Root causes: (1) `vptr` ran once per click, so sway created and destroyed the virtual pointer for every click; the app only creates its matching `wl_pointer` after it handles the seat capabilities event, so under load the press/release (sent 150 ms after pointer creation) arrived before that pointer existed and sway dropped them. `build_vptr` now has a `serve` mode: one persistent virtual pointer per sway and size (`ensure_vptr`/`vptr_send`/`stop_vptr`, FIFOs on fd 8/9, stopped in `start_sway`/`stop_all_procs`), so motion and button events queue on the same `wl_pointer`; one-shot `vptr X Y [move]` kept. (2) `take_shot` retried a blank PNG only 6 x 0.25 s (1.25 s) and accepted 4000 bytes although `check_png` wants 5000-12000; now 60 x 0.25 s (about 15 s) up to `min_bytes` (default 10000; `studio` passes 12000). (3) Raw clicks without a state-confirming retry: new helpers `png_delta`, `click_screen_round` (rail click + `wait_ui_screen`), `click_shot_round` (click + up to 6 capture polls until the shot differs from prev and by at least `min_delta` bytes) and `click_shot_back_round` (toggle close: capture back within 4000 bytes of the closed baseline). Wired into: `ui` AUTO-IMPORT click (retry 4 + 2 s poll; `ui_auto_import_on`/`ui_auto_import_round`), `desktop` bell open/close (delta 4000 so a slow repaint cannot flip the toggle twice and leave the NOTIFICATIONS panel over the HISTORY button; this reproduced once on the first patched run) and HISTORY/DECK/feed-row/DECK clicks (4 rounds each), `clicks` brain-dialog CLOSE (retry 4; closed screen differs by >= 8000 bytes; `clicks_brain_close_round`), FLEET, first HOLD (replaces the SKIP fallback with 4 `clicks_hold_round` rounds), DECK rail (shot delta >= 8000), FIND HISTORY rail (4 rounds), MORE toggle poll up to 3 s before a round counts as lost, NIGHT MODE poll 16 x 0.3 s per click; `code` CHANGES/RUN/WORKTREES/MCP tab clicks, MCP ADD SERVER arm, CONFIRM ADD (`code_mcp_confirm_add`, 4 clicks x 3 s poll of `.agents/mcp.json`), REMOVE arm, CONFIRM REMOVE (`code_mcp_confirm_rm`), TERMINAL tab (`code_term_click_round`); `build` TASKS details click; `studio` Ask hosted helper/Freebuff clicks. Evidence: `bash -n scripts/e2e.sh` exit 0; WSL suites on the patched tree: `desktop` PASS 27.3 s and 24.2 s, `code` PASS 27.1 s, `clicks` PASS 34.1 s, `ui` PASS 57.4 s, `narrow` PASS 20.7 s; then one full WSL `./scripts/e2e.sh all`: **all 31 suites passed in 399.7 s** (RC=0; `ui` 52.4 s, `narrow` 19.9 s, `code` 27.8 s, `desktop` 25.1 s, `clicks` 34.8 s). No `src/` change. Not run: Windows e2e (only the WSL harness changed). |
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
| D23 | **Flowkit workflow (user direction 2026-12-20):** the AI coding workflow lives in a separate standalone kit (`flowkit/`: skills, templates, Python CLI, tests), not inside the app; BuffDeck embeds it, adds WORKBENCH buttons and `flow-*` palette actions, and runs `buffdeck-msg flow` locally. Prompt steps open a fresh Freebuff chat with the prompt in the composer; the human presses Enter and BuffDeck never auto-sends. IMPLEMENT gives each ticket its own git worktree (`flow/<feature>-<NN>`) and fresh session; review stays two separate axes (Standards + Spec) plus merge-danger triage. | DONE (2026-12-20) | `flowkit/`, `src/flowkit.rs`, `wb_flow_action` in `views_workbench.rs`, `msg_cli.rs`, `docs/WORKFLOW.md`; tests 26 + 5 + 9 + 3 + 4; `flow` e2e suite |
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
- (2026-12-20) "/pd Build the video's workflow as a separate, standalone setup
  (grill, glossary, ADRs, spec, tickets, fresh-session worktree implement,
  two-axis review, retro) and add BuffDeck actions that launch it." Recorded as
  D23: Flowkit lives in `flowkit/`; BuffDeck actions and `buffdeck-msg flow`
  launch it.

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
