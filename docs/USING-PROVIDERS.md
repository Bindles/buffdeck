# Using multiple providers in BuffDeck

BuffDeck runs coding agents through their official CLIs. It does not proxy
provider APIs, does not store API keys, and never reads token files during
detection or launch.

## The 8 fixed slots

Open **CONFIG → PROVIDERS & FAIR USE** to see and toggle the slots.

| Slot | Provider | Default | What to install / use |
| --- | --- | --- | --- |
| 1 | Freebuff CLI | On | Official Freebuff CLI (existing login flow). Hard max 1 CLI account. |
| 2 | Freebuff Desktop | Off | Read-only monitor of the official Desktop app. Never launched by BuffDeck. Hard max 1 Desktop account; 2 Desktop accounts are never allowed. |
| 3 | OpenCode | Off until used | Official `opencode` binary on PATH. Isolated per-slot config folder. Free models are promotional; verify third-party host rules or use BYOK/local. |
| 4 | Kilo Code | Off until used | `kilo` or `kilocode` binary on PATH. Kilo Auto Free routes some free models; free routes may log data. |
| 5 | Antigravity CLI | Off until used | `antigravity`, `antigravity-cli`, or `agy` on PATH. Quota is unpublished; verify login/terms before relying on it. |
| 6 | Junie Lite | Off until used | `junie` on PATH. Choose Junie Lite / GPT-6 Luna in the TUI. Interactive only; Lite offer availability can change. |
| 7 | Local / BYOK | Off until used | Your own local command/endpoint (Ollama, llama.cpp, OpenAI-compatible). BuffDeck stores no keys. Safe for unattended work. |
| 8 | Reserved | Off | Disabled future slot. No ChatGPT slot now (plan only: `docs/CONNECT-CHATGPT.md`). |

Every non-Freebuff provider is limited to **1 slot per PC**. Total ceiling is
8 slots. There is no consumer Gemini CLI, Qwen Code, or OmniRush free slot.

## Reasoning effort and cost

Cost-efficiency effort policy (`src/effort.rs`):

- **Medium by default, and for code exploration.** Normal tasks and reading
  or searching code (locating files, tracing calls, small fixes, docs) use
  `/reasoning medium`.
- **High only for deep tasks: research, debugging, performance work, and
  verification.** Use `/reasoning high` for hard bugs, architecture and
  multi-file design, performance investigations, verification, and deep
  reviews. Not for routine edits.
- **Max/Ultra reserved.** `/reasoning max` (or the `ultra` alias) is for rare,
  hardest work only. It is never the default.

The Freebuff CLI accepts `/reasoning <level>` (aliases `/effort`, `/think`)
inside a chat; the levels offered depend on the model and the server clamps
the request. Other provider CLIs may use their own effort setting. BuffDeck
shows this policy in every provider model hint (`Model hint: <model> · effort:
medium by default and for code exploration; high only for deep tasks
(research, debugging, performance, verification); max/ultra reserved`), in
the `/reasoning` hints on the CONFIG → PROVIDERS & FAIR USE card, in a running
non-Desktop provider's WORKBENCH header, and beside the live MODEL readout in
DECK NOW (which adds a reserved-level reminder when max/ultra is active).
BuffDeck never changes the level for you; check the effort shown in the status
bar. Full cost policy: [`docs/COST.md`](COST.md).

## Freebuff rules (strict, by design)

- **Hard caps on every plan:** 1 Freebuff CLI login + 1 Freebuff Desktop
  sign-in per PC. Extra CLI logins are held, not deleted, and are never
  restored automatically. Paid/more-accounts no longer raises the cap.
- **2 Freebuff Desktop accounts: NEVER.** BuffDeck shows CAP EXCEEDED and
  refuses launch; sign out the extra account in Freebuff Desktop yourself.
  BuffDeck never edits Desktop sign-in files.
- **1 CLI + 1 Desktop at the same time:** allowed at the hard cap. On the
  **same account** it is fine and shows **no warning**. If the signed-in CLI
  and Desktop accounts differ, `ACCOUNT_MISMATCH_WARNING` says that a different
  account on each platform is risky; sign in to the same account on both, or
  use one at a time (user direction 2026-12-21).
- **Fair-use acknowledgement:** required before Freebuff launch/sign-in.
- **Automatic sends are blocked by default** (away, night, auto-dispatch,
  prompt queues, Fleet/agent injections). Enabling the separate Freebuff
  automation opt-in accepts the ban risk; leave it off unless you understand
  the risk. Freebuff still needs a person present; there is no local
  unattended trigger and no exception. A free Buffy schedule can run at most
  once every 15 minutes. A free scheduled worker with the OpenCode model
  answered a job with nobody logged in (job 0009, answer 64 at 23:22:41 on
  2026-12-27). The provider worker queue below sends prompts to enabled
  non-Freebuff
  providers with Freebuff acks OFF. Away/night/autonomy auto-dispatch and task
  dispatch route to those worker slots when Freebuff automation is off or has
  no idle signed-in worker; Freebuff automation stays blocked unless both
  acknowledgements are on, and the Freebuff brain loop is skipped while it is
  blocked.
- A third-party terminal host may itself be viewed as a wrapper by Freebuff.
  BuffDeck stays passive for Freebuff: human-started prompts in a real PTY,
  no API calls, no automatic prompt injection.

## Working in WORKBENCH

WORKBENCH is the default screen and Freebuff is its center workflow:

- **FREEBUFF block:** the top of the sidebar opens the Freebuff CLI tab (with
  the fair-use acknowledgement and the 1 CLI + 1 Desktop hard cap). The default
  Chat pane is the Freebuff center: state card with **Open Freebuff CLI** and
  **Open CONFIG**, the open Freebuff tabs (click one to jump to DECK), and
  **Ask hosted helper** and **Use this PC** (the opt-in computer-use agent:
  free vision+tool models with fallback, 24 steps / 10 min, STOP; PC ACCESS,
  WRITE FILES and SHELL default off; see [COMPUTER-USE.md](COMPUTER-USE.md)).
  Hosted agents are a text-only helper behind **ASK**;
  they have no computer use. A **Freebuff** button returns from the helper.
  Below the tabs, **HANDOFFS · FOR FREEBUFF** lists computer-use requests from
  other agents (see below); the sidebar FREEBUFF block shows how many wait.
- **Left sidebar:** project folders with item counts and click-to-open, split
  into Working/Settled session groups. Chevrons collapse or expand a project;
  the selected project shows its path and W/S counts. Use the search box
  (`wbsearch`) to filter projects, NEW to create a project, ASK to open the
  hosted helper, and MAP for ProjMap. Freebuff tabs and provider terminal
  sessions are grouped under their project folder. Below 980 px the sidebar is
  replaced by a compact PROJECTS strip with the same search box, a MAP button,
  and clickable project chips, then a **FREEBUFF / ASK HOSTED** switch and one
  chip per enabled or running provider. Hovering a project or session row on
  the wide layout shows a hover card (full title/path, W/S counts, status, and
  branch/age/computer); at 420x800, hovering a project chip shows the same
  project hover card above the provider controls. Narrow session rows and
  per-slot tooltips are not tested.
- **Chat / Code switch:** Chat shows the Freebuff center, the hosted helper,
  or a live provider terminal; Code opens the existing CODE workspace.
- **PROVIDERS rows:** one row per enabled or running non-Freebuff slot (with
  the pending worker count in the header). A row launches or focuses that
  provider in a built-in PTY with isolated config folders and
  `BUFFDECK_AGENT=<alias>` set; STOP ends it and RELAUNCH starts it again.
  Non-Freebuff slots start off; turn them on in CONFIG → PROVIDERS & FAIR USE
  first. Real CLI launches work again since WB11 (the Free-only guard was
  removed).
- **Prompt composer:** type in the WORKBENCH prompt box (`wbprompt`) while a
  provider terminal is showing. It autosaves as a draft; a failed send keeps
  the text. Enter sends; newlines from multiline paste are preserved.

## Computer-use handoffs (for Freebuff)

Hosted helpers and provider terminals cannot use the mouse or screen. They
ask Freebuff instead:

```sh
buffdeck-msg handoff send "open the browser and download the invoice PDF"
buffdeck-msg handoff send --from kilo "check the release page in the browser"
buffdeck-msg handoff status
buffdeck-msg handoff done <id>
buffdeck-msg handoff cancel <id>
buffdeck-msg handoff clear
```

- In **ASK**, press **Hand to Freebuff** on a hosted reply to make a handoff
  from that reply. Provider terminals use `buffdeck-msg handoff send`; the
  iPhone shortcut uses `handoff <task>` ([docs/IPHONE.md](IPHONE.md)).
- The **HANDOFFS · FOR FREEBUFF** section in the Freebuff center lists open
  handoffs with **Use in Freebuff**, **Done**, and **Cancel**. **Use in
  Freebuff** opens VISUAL → CHAT for a live Freebuff tab and puts the text in
  the Freebuff chat composer; if no Freebuff tab is open it runs the normal
  Freebuff gate first (slot on, fair-use acknowledgement, 1 CLI / 2 Desktop
  limit). You check the text, press **Enter** to send it, then press **Done**.
- A handoff never types into Freebuff by itself, so Freebuff tabs stay
  human-started. Limits: 8,000 characters, line breaks kept, control bytes
  stripped, common secrets redacted, 32 open handoffs, 40 finished kept.
  Files: `<buffdeck-home>/handoffs.json` (0600).
- [docs/COMPUTER-USE.md](COMPUTER-USE.md) compares the computer-use
  alternatives (Open Interpreter is the best next candidate; none is wired
  yet) and explains why Freebuff stays the center.

## Provider workers (non-Freebuff, zero tokens)

Queue prompts for a provider without switching tabs or touching Freebuff:

```sh
buffdeck-msg worker send kilo "fix the failing tests and report back"
buffdeck-msg worker send heavy "review src/app.rs for lifecycle bugs"   # role target
buffdeck-msg worker send opencode "second provider in parallel"
buffdeck-msg worker status
buffdeck-msg worker cancel <id>
buffdeck-msg worker clear
```

- **Targets:** provider aliases `opencode`, `kilo`, `antigravity`, `luna`
  (Junie Lite), `local` (Local/BYOK), or roles `heavy` / `support`.
  `heavy` is for hard work and `support` for lighter tasks.
- **Freebuff is never a worker target:** `freebuff`, `desktop`, `reserved`, and
  `all` are refused when you queue. Role targets skip Freebuff and choose the
  next enabled non-Freebuff provider (`target_for_role(..., false)`). Freebuff
  acknowledgements are not needed for non-Freebuff jobs, and no Freebuff
  process is launched or typed into.
- **How it runs:** jobs are saved in `<buffdeck-home>/worker_jobs.json` (0600)
  so queueing works even when BuffDeck is closed. The running app resolves the
  target, auto-launches that provider's PTY in its isolated profile folder if
  needed (every stopped provider with a pending job launches in the same tick),
  waits 1.5 s for startup, types the prompt, and paces bursts to the
  same slot 1.8 s apart. Jobs for different providers deliver in parallel in
  the same tick, with at most one job per provider per tick. A job waits as
  pending while the provider starts or
  during pacing; a disabled slot or missing binary becomes a job `error` with
  a clear note (fix it in CONFIG → PROVIDERS & FAIR USE and re-send).
- **Limits:** one prompt per job, 8,000 characters max, collapsed to one line
  (so a job cannot submit multiple prompts by accident), terminal control
  bytes are stripped, and common secret shapes (Bearer tokens, API keys,
  `token=...`) are redacted before storing; 32 pending jobs max; last 40
  finished jobs kept. A leftover lock from a crashed process is reclaimed and
  a corrupt queue file is moved to `worker_jobs.json.corrupt-<ms>`. A job is
  marked `sending` before the prompt is typed, so a failed status write never
  retypes it. The WORKBENCH PROVIDERS header shows the pending
  count. To dispatch to a paired PC with BuffDeck running on both sides, run
  `buffdeck-msg worker send --pc <peer> <alias|heavy|support> <text>`; it uses
  signed `POST /worker-send` (agent/control trust only; `messages` trust is
  refused; 20 requests per peer per minute) and the same cleaning/redaction,
  Freebuff refusal, and queue caps on the target PC. Remote job results stay
  on the target PC, which keeps its own queue (no replication). From a running
  app you can read and cancel remote jobs with
  `buffdeck-msg worker status --pc <peer>` and
  `buffdeck-msg worker cancel --pc <peer> <id>`: these use signed
  `POST /worker-list` and `/worker-cancel` (agent/control trust, separate
  30/min per-peer limit), show at most the newest 20 jobs with 200-char text
  previews, and cancel only a pending job (a job already sent or finished
  cannot be cancelled).
- **Away, night, and task dispatch:** when Freebuff acks are off or no idle
  signed-in Freebuff worker exists, `buffdeck-msg task dispatch` and
  away/night/autonomy auto-dispatch send ready tasks to an idle enabled
  non-Freebuff worker slot through this queue (`--to <alias|heavy|support>`
  chooses one; explicit busy aliases are refused). Freebuff automation still
  needs both acknowledgements, and the Freebuff brain loop is skipped while
  they are off. Prompts go into a real provider TUI, so the provider's own
  terms and free-tier rules still apply.

## Talking between agents (agent mesh)

The agent mesh is a zero-token, zero-API, passive note bus on the shared
BuffDeck bus. Notes never inject prompts into Freebuff slots and cost nothing.

```sh
buffdeck-msg mesh list
buffdeck-msg mesh whoami
buffdeck-msg mesh send opencode "task 1 done; files touched: src/app.rs"
buffdeck-msg mesh send all "tests are green on main"
buffdeck-msg mesh inbox          # new notes for this agent; moves cursor
buffdeck-msg mesh inbox --peek   # read without moving cursor
buffdeck-msg mesh wait --timeout 30
buffdeck-msg mesh status
buffdeck-msg mesh sync [<peer>]   # pull LAN bus/mesh events now (needs app running)
```

- Addressable aliases: `freebuff`, `opencode`, `kilo`, `antigravity`, `luna`,
  `local`; `all` broadcasts. `desktop` (read-only monitor) and `reserved`
  cannot send or receive mesh notes. Freebuff notes are passive only and are
  never auto-injected as prompts.
- The sender is taken from `BUFFDECK_AGENT` when running inside a provider tab
  (or set `BUFFDECK_AGENT=<alias>` in your shell); otherwise it is `user`.
- When BuffDeck is running, `mesh send` uses the app endpoint so the note is
  pushed to paired PCs over signed `/bus`, and the app pulls peer bus events
  every 4 s; `mesh sync [<peer>]` pulls on demand. Remote notes from another PC
  show even when they use your alias; only this PC's own notes are hidden.
  With the app closed, `mesh send` queues the note in the owner-only
  `mesh-outbox.json` outbox (max 100, duplicate event ids replace earlier entries); the next
  running app flushes it before bus pull (4 s tick or `mesh sync`) and removes
  an entry only after all paired peers accept it. With no paired peer or a
  failed push the note stays queued for retry; `mesh sync` itself only pulls.
- Commands work with or without the BuffDeck app running; state is files under
  `BUFFDECK_HOME`.
- Inbox shows direct notes for your alias plus broadcasts, oldest first, and
  excludes this PC's own notes. Each alias has its own cursor, so nothing is
  replayed.
- For structured handoff that needs a prompt or reply, use the existing
  `buffdeck-msg send` mailbox/router (Freebuff targets remain guarded).

## Night and away use

- Night mode turns itself off after at most **6 hours**.
- Freebuff automation requires both acknowledgements and is off by default.
  Freebuff still needs a person present; there is no local unattended trigger
  and no exception. A free Buffy schedule can run at most once every 15
  minutes. A free scheduled worker with the OpenCode model answered job 0009
  (answer 64 at 23:22:41 on 2026-12-27) with nobody logged in.
- For unattended prompts on non-Freebuff providers, use `buffdeck-msg worker`
  or `buffdeck-msg task dispatch`; away/night/autonomy auto-dispatch routes to
  enabled non-Freebuff worker slots when Freebuff automation is off. Freebuff
  stays double-ack gated and its brain loop is skipped while acks are off.
  1 CLI + 1 Desktop on the same account shows no warning; different accounts
  on each platform show `ACCOUNT_MISMATCH_WARNING`.

## Drafts: no lost prompts

Every prompt/notes input autosaves to `<buffdeck-home>/drafts.json` with a
backup and an append-only journal, and is restored on startup. Saves are
coalesced for 250 ms and flushed on the app tick and on shutdown, so a long
prompt does not sync on every keystroke. A draft is cleared only after its
message/action succeeds; a crash or failed send keeps the text. `.bak` is
never overwritten by a corrupt main file. Files are owner-only (`0600`).

## Future ChatGPT / Codex

There is no ChatGPT slot and no usage now. The future plan is in
[docs/CONNECT-CHATGPT.md](CONNECT-CHATGPT.md); enabling it later requires a new
decision and slot-cap review.
