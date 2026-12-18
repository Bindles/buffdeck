# Autonomy guide: how Buffy runs the command center

BuffDeck lets one signed-in CLI account run as the **brain** (Buffy). With the
task list, shared memory, mail, and the agent bus, Buffy can keep the whole
command center moving with little or no human input. The human stays in
charge of goals, caps, and risky decisions.

No new LLM backend, API key, or daemon is added. The brain is a normal chat in
the account the user already signed in, using `buffdeck-msg` on PATH.

## 1. What Buffy can do alone

- Read the task list, claim the next pending task, and dispatch it.
- Send work to an idle signed-in account (`buffdeck-msg send` / `ask`) or open
  a project folder (`buffdeck-msg open-folder <folder>`).
- Create a simple project (`buffdeck-msg new-project <name> --idea "..."`).
- Check and leave passive mail (`buffdeck-msg mail ...`) and read or post on
  the shared agent bus (`buffdeck-msg bus ...`).
- Record what was decided or done in shared memory (`buffdeck-msg memory ...`).
- Queue prompts for a tab (`buffdeck-msg queue add ...`) and shape a rough
  prompt with `buffdeck-msg queue assist`.
- Go quiet with `buffdeck-msg brain idle`, and wake on the next ask or tick.

The brain needs a human for: adding new goals to the task list, answering
risky or unclear decisions, account login and plan changes, pairing and
remote-control approval, and anything that needs a secret.

## 2. The loop

Buffy works one step per turn (away tick, night tick, or a direct ask):

1. Read mail: `buffdeck-msg mail read` (and `bus read` for new bus events).
2. Read memory for the project: `buffdeck-msg memory read --project <name>`
   or `memory search <words>`.
3. Claim the next task: `buffdeck-msg task next` (or pick one from
   `task list --status pending`).
4. Do the task, or dispatch it to an idle account with `ask` / `send`, and
   wait for the answer when needed.
5. Record the outcome: `task done <id> <result>` or `task fail <id> <why>`,
   then `memory add <kind> <text> --project <name>` for what others need.
6. When nothing useful is left, run `buffdeck-msg brain idle`.

Away mode sends a tick while the brain is idle. Night mode keeps the PC awake
and rechecks after `brain idle`. See [NIGHT-MODE.md](NIGHT-MODE.md).

Each tick prompt carries a compact `Work:` block (pending and claimed tasks,
the next task, unread mail, queued prompts, idle accounts, recent memory), so
the brain starts with the current state. The tick points at tasks first, then
mail, then the general next step.

A sleeping brain (`brain idle`) wakes by itself when new work arrives: a new
pending task, unread mail for its account, or a new bus message. When night
mode ends without a fresh `MORNING.md`, BuffDeck writes a simple report from
the task list and recent memory so there is always a summary to read.

The brain dialog shows the same work state with **WAKE BRAIN**, **RUN NEXT
TASK** and **AUTO-DISPATCH** buttons; `buffdeck-msg brain status` prints the
work line too.

Auto-dispatch: while away mode or night mode is on, BuffDeck sends the next
pending task to the best idle signed-in account on its own, at most once every
15 seconds. It skips tasks that used all 3 tries (`MAX_TASK_TRIES`). The
prompt names the task, up to 3 recent memory notes for its project, and the
`task done` / `task fail` commands. Turn it off with `buffdeck-msg brain
auto-dispatch off` or the **AUTO-DISPATCH** button in the brain dialog.

Closing a task (`task done` or `task fail`) writes a `status` note to shared
memory on its own, so the brain and other accounts see the outcome without a
separate `memory add`.

## 3. Tasks: one line from the human, closed by Buffy

File: `<buffdeck_home>/tasks.json`. Status values: `pending`, `claimed`,
`done`, `failed`.

```text
buffdeck-msg task add <title> [--detail <text>] [--project <name>] [--priority high|normal|low]
buffdeck-msg task list [--status pending|claimed|done|failed] [--project P]
buffdeck-msg task next
buffdeck-msg task dispatch [--to aN]
buffdeck-msg task done <id> [result]
buffdeck-msg task fail <id> [result]
buffdeck-msg task reopen <id>
buffdeck-msg task rm <id>
```

- A new task starts `pending`. `claim` moves a pending task to `claimed`,
  sets its account, and raises its try count.
- `priority` is `high`, `normal` (default) or `low`. `task next` and `task
  dispatch` pick high first, then normal, then low; oldest first inside the
  same priority. `task list` marks non-normal tasks with `[high]` or `[low]`.
- `task next` claims the next pending task for an idle signed-in account
  and prints it. See section 5 for how the account is picked.
- `task dispatch [--to aN]` claims the next pending task and sends it to the
  best idle signed-in account (or `aN`) as a prompt that names the task and
  the `task done` / `task fail` commands. If the send fails, the task goes
  back to `pending`. Tasks with 3 tries (`MAX_TASK_TRIES`) are skipped and
  stay pending for a human.
- `task done` / `task fail` close a claimed or pending task with a short one
  line result. `task reopen` puts it back to `pending` and clears account and
  result.
- Limits: 500 tasks kept (oldest finished tasks drop first), title up to 200
  characters, detail and result up to 2000 characters, one line each.

## 4. Memory: what humans and agents forget

File: `<buffdeck_home>/memory.json`. Kinds: `note`, `decision`, `status`,
`handoff`, or any lowercase token (`a-z`, `0-9`, `-`, up to 24 chars; anything
invalid becomes `note`).

```text
buffdeck-msg memory add <kind> <text> [--project <name>]
buffdeck-msg memory read [--project P] [--kind K] [--limit N]
buffdeck-msg memory search <words> [--project P]
```

- `read` shows notes newest last; `--limit N` keeps the newest N. `search` is
  a case-insensitive substring match on text, project, kind, or sender.
- Limits: one line, 2000 characters, 1000 notes kept (oldest dropped).
- Memory is local to this PC. It is a file write: no chat start, no prompt,
  no LLM call, no tokens.

Store: decisions and why, current status of a project, handoffs to the next
account or the next day, project facts and setup steps, links between tasks.

Never store: passwords, tokens, cookies, credentials, pairing codes, or
personal data. Memory is not encrypted and can be read by any account on
this PC.

## 5. Multi-account abstraction

The human does not need to track which of the four accounts is free. Buffy
asks BuffDeck to choose:

- Candidates are `(slot, logged_in, busy, tokens_today)` for each CLI slot.
- `pick_account` chooses a **signed-in, not-busy** slot with the **lowest
  tokens used today**. Ties go to the lowest slot. `None` when every account
  is offline or busy.
- Account states: signed in and idle (usable), signed in and busy (skip),
  logged out or held (skip; see [ACCOUNT-GUARDRAILS.md](ACCOUNT-GUARDRAILS.md)).
- To give work to an account: `buffdeck-msg ask aN "<task>"` or
  `buffdeck-msg send aN "<task>"`. To start a project instead of a prompt:
  `buffdeck-msg open-folder <folder>`.

The brain itself uses the reserved chat tab of its account, so its primary
chat stays free for messages and routing. Free plan caps are 2 signed-in CLI
accounts and 1 desktop account; paid opt-in allows 4 CLI and 2 desktop.

## 6. Safety limits and hard stops

- No secrets in prompts, mail, bus events, memory notes, logs, messages, or
  commits. Never print or copy tokens, credentials, cookies, or pairing codes.
- Never change account login, fleet sharing, pairing, trust, or remote-control
  settings from automation. Never approve remote control.
- Never edit or delete files inside `held-accounts/`, vendor folders
  (`~/.config/freebuff-desktop`, Freebuff Desktop data), or BuffDeck's own
  config files.
- Never run `git push`, `git reset`, or deploy from automation.
- Stay inside the task list and the folders named by the task. Ask the human
  for risky or unclear decisions; in away mode, leave a note and pick the
  safe option.
- Passive mail, the bus, memory, and tasks never start a chat, type a prompt,
  or spend tokens on another account.
- Never send a pairing code in a message, mail, bus event, note, or log.

## 7. Quick examples

Add work in one line:

```bash
buffdeck-msg task add "Fix the login retry toast" --detail "Repro: toggle login on a1 while away" --project buffdeck
```

Buffy's turn:

```bash
buffdeck-msg mail read
buffdeck-msg memory read --project buffdeck --limit 5
buffdeck-msg task next
# ... do the task or send it with: buffdeck-msg ask a2 "Fix the login retry toast in <folder>"
buffdeck-msg task done t12ab34cd "Fixed; tests pass"
buffdeck-msg memory add decision "Login retry toast now waits for the CLI prompt" --project buffdeck
buffdeck-msg brain idle
```

Check status as a human:

```bash
buffdeck-msg task list
buffdeck-msg memory search login
buffdeck-msg mail status
buffdeck-msg bus status
```

## Related docs

- [NIGHT-MODE.md](NIGHT-MODE.md) — opt-in night mode for the brain.
- [NIGHT-TASKS.md](NIGHT-TASKS.md) — the night task list.
- [CROSS-PC.md](CROSS-PC.md) — LAN pairing, mail, and bus across PCs.
- [ACCOUNT-GUARDRAILS.md](ACCOUNT-GUARDRAILS.md) — account caps and held logins.
