# Night smoke-test log

Manual checks for the desktop build. Record only pass/fail lines and short
notes. **No secrets, tokens, pairing codes, or emails.**

Status: these checks are not all run yet. Every line starts as "not run".
Change a line to pass or fail only after you run it and see the result.

## Checklist

| # | Check | How to check | Result | Note |
| --- | --- | --- | --- | --- |
| 1 | Quick prompt to a local account | Fleet → QUICK PROMPT: pick a local logged-in account, send, see the reply in Agent Messages | not run | needs UI click |
| 2 | Quick prompt to a paired PC (if online) | Same card, pick `PC/aN` on an online paired PC | not run | needs UI click |
| 3 | NIGHT MODE on | Click **NIGHT MODE** in the top bar; chip shows **NIGHT MODE · ON**; brain away starts | not run | not clicked; `buffdeck-msg night status` shows `night: off`, `brain: off`, `away: off` (exit 0) |
| 4 | NIGHT MODE keep-awake | While night mode is on, `systemd-inhibit` is running (for example `pgrep -a systemd-inhibit`) | not run | night off; only the desktop's Omarchy suspend-monitor inhibitor runs, no BuffDeck one |
| 5 | NIGHT MODE off | Click the chip again; inhibitor ends; away mode turns off | not run | needs UI click |
| 6 | History FIND CURRENT CHAT | History screen: button clears filters, selects the open chat, sorts open chats first | not run | needs UI click |
| 7 | Account caps on free plan | Max 2 CLI + 1 desktop signed in; ALLOW MORE ACCOUNTS greyed with PAID PLAN; extra CLI credentials held under `held-accounts/` | not run | unit tests only |
| 8 | Mail round trip | `buffdeck-msg mail send a2 "test"` then `buffdeck-msg mail read --all` | pass | 2026-12-18: `mail send a2 "night log test"` exit 0; `mail read --all --peek` listed it (4 unread, not marked read); `mail status` showed a2 4 unread |
| 9 | Bus round trip | `buffdeck-msg bus post test "hello"` then `buffdeck-msg bus read --topic test` | pass | 2026-12-18: `bus post test "hello"` posted seq 4, pushed to 1 PC; `bus read --topic test` showed seq 4; `bus wait --since 4 --timeout 1` timed out with exit 2 |
| 10 | Auto-pair between PCs | Windows and Linux both sharing; Fleet shows paired within about 10 s with no code | pass | log line `auto-paired with ASUS-TUF-Z790` (earlier run); `mail read --all --peek` showed 2 mails from ASUS-TUF-Z790; `bus post` pushed to 1 PC |

## Log

- 2026-12-18, linux-buffy (smoke card), build head cefbc89, binary 0.2.0 (`buffdeck --version` exit 0): mail round trip pass, bus round trip pass, night status off, auto-pair evidence pass. UI checks 1-7 not run.
