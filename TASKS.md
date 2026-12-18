# BuffDeck master task board

Status date: **2026-12-18**. Planning complete for the multi-provider workbench;
decisions are locked and **WB1 is READY**. No feature code has changed yet.
The old task list is archived at
[docs/archive/TASKS-0.2.md](docs/archive/TASKS-0.2.md).

## North star

Make BuffDeck the only daily app the user needs: a simpler, more elegant
Freebuff-Desktop-like workbench with the grouped left sidebar, provider-neutral
account slots, strict Freebuff limits, and the best free/paid coding agents.
Keep BuffDeck's Fleet, history, automation, CODE workspace, and safety
strengths. Follow each provider's rules as closely as possible.

## Goals (bigger picture)

| ID | Goal | Measure |
| --- | --- | --- |
| G1 | One simple workbench with the Freebuff Desktop-style grouped sidebar | New default WORKBENCH: grouped left sidebar + Chat/Code switch + main pane; DECK kept; 1280×720 and 420×800 screenshots |
| G2 | Capped provider slots, not a Freebuff farm | Max 8 slots; Freebuff hard max 1 CLI + 1 Desktop (2 accounts per PC); every other provider max 1 slot per PC; tests prove caps |
| G3 | Four+ strong free options plus local/BYOK | OpenCode, Kilo, Antigravity, Junie Lite (GPT-6 Luna), Local/BYOK; 8th slot reserved; no ChatGPT slot yet |
| G4 | Calm, simple provider management | One compact Accounts manager; one primary action per slot; advanced folded; no secrets shown |
| G5 | Safe, compliant provider use | Official CLIs/PTYs; hard Freebuff caps + fair-use warning checkbox; no automatic sends to Freebuff; Hermes trial only for non-Freebuff ACP providers |
| G6 | Keep the platform strong | No regressions in existing 10 screens, CODE workspace, Fleet, autonomy, history; all checks green |

## Guardrails

- No commit, push, reset, or deploy unless the user asks. Current work is
  uncommitted on `main`.
- Never touch real credential folders in tests or spikes: use temporary
  `HOME`/`BUFFDECK_HOME` and fake CLI binaries.
- No secrets/tokens/cookies/credentials in logs, UI, docs, tests, or commits.
- Provider terms come first. Do not add wrappers, API proxies, headless
  automation, account rotation, or credential import for providers that ban
  them (Freebuff, OmniRush, consumer Gemini OAuth, OpenCode free API).
- Freebuff hard cap: 1 CLI login + 1 Desktop account per PC. A second Freebuff
  account is not allowed in BuffDeck. Same account in CLI and Desktop is the
  intended 1+1 flow. Never edit Desktop sign-in files or sign out automatically.
- Freebuff automatic sends are blocked by default (away/night ticks, queue
  auto-dispatch, Fleet remote prompts). Manual, human-started prompts only.
- No ChatGPT slot now. Only the future connection plan exists
  ([docs/CONNECT-CHATGPT.md](docs/CONNECT-CHATGPT.md)); do not log in, open a
  socket, read token files, or consume plan usage.
- Hermes is only an optional, disabled-by-default trial for non-Freebuff
  providers that support ACP (OpenCode/Kilo). Freebuff stays direct official
  PTY. Never send Freebuff through Hermes.
- BuffDeck cannot force Freebuff Desktop to sign out outside the app. It can
  count, warn, gate, and refuse to help exceed the cap; it must not edit
  Desktop sign-in files.

## Where we are now

- 10 screens: DECK, CODE, FLEET, AGENTS, HISTORY, CONFIG, plus MORE (STATS,
  MESSAGES, PROMPTS, VISUAL).
- 4 Freebuff CLI profile slots + desktop monitor today; free caps are 2 CLI +
  1 desktop (paid opt-in 4 CLI + 2 desktop).
- CODE workspace (files, diffs, RUN, worktrees, CLI, docs, e2e) delivered in
  the previous pass; all work is uncommitted on `main`.
- Planned change (not implemented yet): 8-slot ceiling with 2 Freebuff slots
  (CLI + Desktop), OpenCode, Kilo, Antigravity, Junie Lite, Local/BYOK, and one
  reserved slot; simple Accounts manager; new default WORKBENCH with grouped
  left sidebar and Chat/Code switch; optional Hermes ACP trial for non-Freebuff
  providers.
- This pass changed planning docs only.

## Active boards

| Board | Scope | Status / next |
| --- | --- | --- |
| [docs/WORKBENCH-ROADMAP.md](docs/WORKBENCH-ROADMAP.md) | Multi-provider slots, Freebuff caps, Accounts manager, WORKBENCH sidebar, provider adapters, Hermes trial | **Decisions locked — WB1 READY**; cards WB0–WB8 + backlog |
| [docs/PROVIDER-RESEARCH.md](docs/PROVIDER-RESEARCH.md) | Checked evidence on providers, Luna, ChatGPT, Hermes, terms, sources | **DONE**; re-verify in adapter spikes |
| [docs/CONNECT-CHATGPT.md](docs/CONNECT-CHATGPT.md) | Future paid ChatGPT connection plan | **PLAN ONLY**; no slot, no login, no usage now |
| [docs/DESKTOP-PARITY.md](docs/DESKTOP-PARITY.md) | CODE workspace parity; DP1–DP5 done, DP6–DP12 next | Active board; DP6+ not started |
| [docs/AUTONOMY-ROADMAP.md](docs/AUTONOMY-ROADMAP.md) | Autonomous mode; AM1–AM4 done, AM5–AM10 next | Active board; AM5+ not started |
| [docs/ROADMAP-1.0.md](docs/ROADMAP-1.0.md) | 1.0 release gate R5 and delivered waves | Active; R5 waits for user go-ahead |

## Current cycle

| ID | Deliverable | Status | Blocked by / next |
| --- | --- | --- | --- |
| PLAN-1 | Provider research and Hermes analysis | DONE | Re-check terms in each adapter spike |
| PLAN-2 | Master board, decisions, roadmap | DONE | Keep updated each wave |
| PLAN-3 | Future ChatGPT connection plan (no slot) | DONE (docs) | Do not execute until user enables later |
| WB0 | Lock decisions from user answers | DONE | Answers recorded below |
| WB1 | Provider registry + 8-slot contract | READY | First code wave; runs alone |
| WB2 | Caps, fair-use gate, account limits | NEXT | After WB1; W2 with WB3/WB4/WB6.1/WB6.2 |
| WB3 | Simple Accounts manager UI | NEXT | After WB1; W2 |
| WB4 | Workbench grouping + model roles model | NEXT | After WB1; W2 |
| WB5 | WORKBENCH screen + grouped sidebar | NEXT | After WB3/WB4; W3; owns app/actions/ui_state/main |
| WB6.0 | Provider launch + slot gate (`pty_session.rs`, `login.rs`) | NEXT | After WB1/WB6.1/WB6.2; W3 |
| WB6.1–6.2 | OpenCode and Kilo adapters | NEXT | After WB1; W2 |
| WB6.3–6.4 | Antigravity and Junie Lite adapters | NEXT | W3; spike first |
| WB6.6 | Freebuff guard + adapter | NEXT | W3 |
| WB6.7 | Hermes ACP trial for non-Freebuff providers | NEXT | W3; spike first; disabled by default |
| WB7 | Slots across app/CLI/control/brain/fleet + Freebuff guard wiring | NEXT | Serial after WB5/WB6.6; W4 |
| WB8 | e2e, docs, migration proof | NEXT | Serial after WB7; W5 |
| WB-B1 | Future ChatGPT/Codex slot | BACKLOG | Blocked until user asks to enable later |

## Decision log (locked 2026-12-18)

User answers are recorded as ACCEPTED. Q8 was left blank, so the safe default
applies: block automatic sends for Freebuff.

| ID | Decision | Status | Basis |
| --- | --- | --- | --- |
| D1 | **8-slot ceiling:** Freebuff CLI, Freebuff Desktop, OpenCode, Kilo, Antigravity, Junie Lite, Local/BYOK, plus one reserved disabled slot | ACCEPTED | Q3 + reconciled with Q1/Q4 |
| D2 | **Freebuff hard cap:** 1 CLI + 1 Desktop per PC (2 Freebuff accounts per PC); no second Desktop; every other provider max 1 slot per PC | ACCEPTED | Q1 + Q2 |
| D3 | **Fair-use gate:** plain warning and required checkbox before Freebuff sign-in ("one account only; extra free usage is unfair and breaks the terms; accounts can be suspended"); no bypass; never edit Desktop files | ACCEPTED | Q1, Q8 default + terms research |
| D4 | **Provider lineup:** OpenCode, Kilo, Antigravity CLI, Junie Lite (GPT-6 Luna), Local/BYOK; heavy trio = Freebuff top current model, Kilo Auto Free, Antigravity Gemini 4 Hydrogen; support = OpenCode free roster + Junie Lite Luna + Local/BYOK; no Qwen Code, consumer Gemini CLI, or OmniRush as free slots | ACCEPTED | Q3 + research |
| D5 | **No rule-breaking providers:** exclude providers whose free tier ended or whose terms ban wrappers; revisit only with paid/BYOK or written permission | ACCEPTED | Research |
| D6 | **ChatGPT:** write the future connection plan only; add no ChatGPT slot, no login, no network, no credential read, no plan usage now | ACCEPTED | Q4; docs/CONNECT-CHATGPT.md |
| D7 | **Hermes:** trial Hermes Agent only for non-Freebuff providers that support ACP (OpenCode/Kilo), disabled by default; Freebuff stays direct PTY; if the spike fails, stop or use a direct ACP client | ACCEPTED | Q7 + research caveat |
| D8 | **Workbench:** new default WORKBENCH screen: grouped left sidebar + Chat/Code switch + main pane; keep DECK and all existing screens | ACCEPTED | Q5 |
| D9 | **Sidebar groups:** by project, with Working/Settled groups, counts, collapse/expand, hover details, Map pinned like screenshot | ACCEPTED | Q6 |
| D10 | **Heavy roles:** provider + model preference per role, live model shown; defaults in D4; never hard-code one volatile model ID as the only choice | ACCEPTED | Q3; model roles in WORKBENCH-ROADMAP |
| D11 | **Tracking:** TASKS.md index + board files + research record + decision log + update ritual | DONE | This pass |
| D12 | **Freebuff automation:** block all automatic sends to Freebuff slots (away/night, queue auto-dispatch, Fleet remote prompts); manual prompts only; other providers keep automation | ACCEPTED default | Q8 blank; terms require human-started sessions |

## User answers (2026-12-18)

| Q | Answer |
| --- | --- |
| Q1 Freebuff cap | 1 CLI + 1 Desktop hard cap; no second Desktop |
| Q2 "6 absolute max" | Clarified: 1–2 Freebuff accounts per PC; every other provider 1 per PC max; follow provider rules |
| Q3 Lineup | Recommended lineup + 3 heavy roles (reconciled: second Desktop and ChatGPT slot removed per Q1/Q4, Local/BYOK + reserved slot added) |
| Q4 Paid ChatGPT | Write the future connection plan only; add no ChatGPT slot yet |
| Q5 Layout | New default WORKBENCH: grouped sidebar + Chat/Code switch + main pane; keep DECK |
| Q6 Sidebar | By project, with Working/Settled groups like screenshot |
| Q7 Hermes | Trial Hermes Agent only for non-Freebuff providers that support ACP |
| Q8 Freebuff automation | No answer; safe default chosen: block automatic sends for Freebuff |

## Open questions

None block WB1. Deferred user choices:
- When (if ever) to enable a paid ChatGPT/Codex slot; see
  [docs/CONNECT-CHATGPT.md](docs/CONNECT-CHATGPT.md).
- Whether to fill the reserved 8th slot later with a verified provider.
- Hermes trial outcome from WB6.7 spike (if blocked, stop or use direct ACP).

## Risk register (top items)

| Risk | Owner | Mitigation | Status |
| --- | --- | --- | --- |
| Freebuff terms violation / account suspension (extra accounts, wrappers, automation; a third-party PTY host may itself be viewed as a wrapper) | WB2, WB6.6, WB7 | Hard 1 CLI + 1 Desktop; fair-use checkbox; no automatic sends; passive human-started PTY; state caveat honestly | Planned |
| Desktop sign-ins exceed cap outside the app | WB2, WB3 | Read-only count; CAP EXCEEDED message; block launch/promote; user signs out in Desktop; never edit Desktop files | Planned |
| Free tiers/terms change (Antigravity, Junie Lite, Kilo, OpenCode roster) | WB6.1–6.4 | Spike first; record checked date/source in docs/spikes; disable-able slot; roles not hard-coded | Open |
| Hermes ACP trial fails or adds risk | WB6.7 | Disabled by default; non-Freebuff ACP providers only; temp HOME spike; stop/fallback to direct ACP if Hermes cannot drive them | Open |
| Expanding 4 slots to 8 breaks history, targets, Fleet, brain | WB1, WB3, WB7, WB8 | Contract first; legacy aliases; migration fixtures; held credentials kept | Planned |
| Shared-file collisions (`app.rs`, `config.rs`, `control.rs`) | integrator | Serial waves; one owner per file; integration pass between waves | Planned |
| UI overwhelm (the original problem) | WB3, WB5 | Compact Accounts manager; advanced folded; only relevant states; 420×800 e2e | Planned |
| Future ChatGPT plan accidentally consumes usage | future WB-B1 | No slot now; plan-only doc; explicit user enable + official login later | Deferred |

## Card template

Every new card must state:
- **Owns** (files this card may write), **Reads** (never writes),
  **Do not touch** (sibling paths)
- **Deliverable** in one observable sentence
- **Acceptance** command with expected result
- **Size** (S/M/L) and **Depends** / **Status**
- **Evidence** (date, files, command, exit code, what was not verified)

## Board update ritual

1. **Before a wave:** confirm decisions; snapshot
   `git status --porcelain=v1`; check no two cards own the same file.
2. **Per card:** set IN PROGRESS; record files; run the narrow acceptance
   check; record exact command and exit code.
3. **Integrate:** check files on disk yourself; rerun acceptance on the
   combined tree; fix seams before the next wave.
4. **Close a card:** DONE only with evidence; update current cycle, decision
   log, and board; update docs if behavior changed; run combined check.
5. **Keep history:** archive completed waves; never delete the bigger-picture
   goals, decisions, or risks.

Status values: **DONE**, **READY**, **NEXT**, **IN PROGRESS**, **BLOCKED**,
**BACKLOG**, **DROPPED**. Evidence beats reports.
