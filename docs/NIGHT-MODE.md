# Night mode

Night mode is an opt-in mode the user turns on when going to bed. It lets the
AI brain account keep the command center working while the user is asleep.

## Turn it on or off

- Top bar: click **NIGHT MODE**. It shows **NIGHT MODE · ON** while active.
- Shell: `buffdeck-msg night on`, `buffdeck-msg night off`,
  `buffdeck-msg night status`.
- Schedule: `buffdeck-msg night schedule 23:00 07:00` starts night mode at
  23:00 local time and ends it at 07:00; `buffdeck-msg night schedule off`
  clears it. Both times must be valid `HH:MM` and different; an invalid pair
  is refused with a message and nothing is saved. A window that crosses
  midnight works. The brain dialog shows the schedule. A scheduled start needs
  a signed-in brain account or an enabled non-Freebuff provider; if neither is
  available, BuffDeck tries again in a minute.
- Control API: `POST /ctl/brain` with `{"action":"night","on":true|false}`
  or `{"action":"night-schedule","start":"23:00","end":"07:00"}`.

AUTONOMOUS MODE has its own separate local-time window:
`buffdeck-msg autonomy schedule 22:00 07:00` (`schedule off` clears it); see
[AUTONOMY.md](AUTONOMY.md). The two schedules are independent and neither
changes login or pairing.

Night mode is powered by one signed-in agent, or by enabled non-Freebuff
worker slots when Freebuff automation is off. If the current brain slot is not
signed in, BuffDeck picks the signed-in slot with the most free usage today.
To choose the lead agent yourself, open **BRAIN** (or `Ctrl+Shift+B`), click a
signed-in account (A1–A4), then click **START NIGHT MODE**. The top bar chip
shows **NIGHT · A2** (for example) while that account leads.

BuffDeck enables the brain and away mode, sends one first instruction that
points to the task list in the brain folder (`NIGHT-TASKS.md`, copied from
`docs/NIGHT-TASKS.md`), and starts a keep-awake helper:

```text
systemd-inhibit --what=idle:sleep --who=BuffDeck --why="Night mode: the brain is working" ...
```

The helper ends when night mode turns off or when BuffDeck exits. On systems
without `systemd-inhibit`, night mode still turns on and the UI/toast says
keep-awake is unavailable.

## What happens while it runs

- The brain gets away ticks as usual and knows NIGHT MODE is on in its prompt.
- The first instruction makes it the **lead agent**: work the night task list
  one small task at a time, then keep real work moving with `buffdeck-msg
  list`, `task next`, `memory read`, `mail read`, `bus read --topic agents`
  and `queue list`, and give work to other signed-in accounts with `ask` /
  `send`.
- It keeps `MORNING.md` in the brain folder up to date: what it finished, what
  is running, and what to check first. When night mode ends, BuffDeck says
  whether the morning report is ready and where it is.
- If the brain chat ends on its own during the night, BuffDeck restarts it up
  to 3 times (`NIGHT_MAX_RESTARTS`), so one crash does not stop the night. The
  restart budget resets after a working away tick.
- If the brain runs `buffdeck-msg brain idle`, night mode wakes it again after
  10 minutes to look for new work and queues a tick right away, so a dead or
  slow brain tab cannot stall the night. A new pending task, unread mail for
  the brain account, a new bus message, or a task change wakes it at once.
- If the brain hits a quota or rate-limit error twice in a row, BuffDeck first
  tries to switch the brain to another signed-in idle account (failover,
  shown in NIGHT and `night status`) and keeps night mode on. Only when no
  account is left does the quota guard end night mode.
- Auto-dispatch: while night mode (or away mode) is on, BuffDeck sends the
  next pending task to the best idle signed-in account on its own, at most
  once every 15 seconds. When Freebuff automation is off or no idle signed-in
  account exists, it routes the task to an idle enabled non-Freebuff worker
  slot through the worker queue (Freebuff never receives automation while acks
  are off). Tasks that used all 3 tries are skipped. The prompt names the task,
  recent project memory, and the `task done` / `task fail` commands. Turn it
  off with `buffdeck-msg brain auto-dispatch off` or the **AUTO-DISPATCH**
  button in the brain dialog.
- Provider-only night: with an enabled non-Freebuff provider and Freebuff acks
  off, NIGHT MODE starts without a signed-in brain account or brain instruction
  (the 6-hour cap and morning fallback report still apply).
- Closing a task writes a `status` note to shared memory on its own.
- If the brain did not write a fresh `MORNING.md`, BuffDeck writes a simple
  report from the task list and recent memory when night mode ends. The report
  is only treated as ready when it is non-empty and was written at or after
  the night started, and the fallback names why the night ended.
- Night mode ends by itself after 6 hours, when the brain is disabled, when
  the quota guard has no account left, when the brain chat ends, or when the
  user turns it off. The reason is stored (`night_end_reason`), shown in
  `buffdeck-msg night status` as `last ended: ...`, and the fallback report
  includes it.
- If night mode cannot queue its first instruction, it rolls back instead of
  staying on with no lead instruction, and says so in a toast.
- Turning night mode off also turns away mode off; the brain chat stays open.

## Safety limits

- No secrets, tokens, credentials, or pairing codes in prompts, messages,
  mail, notes, logs, or commits.
- The night instruction forbids changing account login, fleet sharing, pairing,
  trust, or remote-control settings, and forbids approving remote control.
- The night instruction forbids `git push`; night work stays local.
- No new LLM backend, API key, daemon, or internet path is added. The brain is
  the same CLI account and chat the user already signed in.
