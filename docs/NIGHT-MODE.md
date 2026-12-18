# Night mode

Night mode is an opt-in mode the user turns on when going to bed. It lets the
AI brain account keep the command center working while the user is asleep.

## Turn it on or off

- Top bar: click **NIGHT MODE**. It shows **NIGHT MODE · ON** while active.
- Shell: `buffdeck-msg night on`, `buffdeck-msg night off`,
  `buffdeck-msg night status`.
- Control API: `POST /ctl/brain` with `{"action":"night","on":true|false}`.

Turning it on needs a signed-in brain account. BuffDeck enables the brain and
away mode, sends one first instruction with the task list path
(`docs/NIGHT-TASKS.md`), and starts a keep-awake helper:

```text
systemd-inhibit --what=idle:sleep --who=BuffDeck --why="Night mode: the brain is working" ...
```

The helper ends when night mode turns off or when BuffDeck exits. On systems
without `systemd-inhibit`, night mode still turns on and the UI/toast says
keep-awake is unavailable.

## What happens while it runs

- The brain gets away ticks as usual and knows NIGHT MODE is on in its prompt.
- The first instruction tells it to read `docs/NIGHT-TASKS.md` and work one
  small task at a time, run each task's check, and keep notes short.
- If the brain runs `buffdeck-msg brain idle`, night mode wakes it again after
  10 minutes to look for new work.
- Night mode ends by itself after 10 hours.
- It also ends when the brain is disabled or the user turns night mode off.
  Turning it off also turns away mode off; the brain chat stays open.

## Safety limits

- No secrets, tokens, credentials, or pairing codes in prompts, messages,
  mail, notes, logs, or commits.
- The night instruction forbids changing account login, fleet sharing, pairing,
  trust, or remote-control settings, and forbids approving remote control.
- The night instruction forbids `git push`; night work stays local.
- No new LLM backend, API key, daemon, or internet path is added. The brain is
  the same CLI account and chat the user already signed in.
