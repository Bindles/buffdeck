# Night smoke-test log

Manual checks for the desktop build. Record only pass/fail lines and short
notes. **No secrets, tokens, pairing codes, or emails.**

Status: these checks have NOT been run yet. Every line starts as "not run".
Change a line to pass or fail only after you run it and see the result.

## Checklist

| # | Check | How to check | Result | Note |
| --- | --- | --- | --- | --- |
| 1 | Quick prompt to a local account | Fleet → QUICK PROMPT: pick a local logged-in account, send, see the reply in Agent Messages | not run | |
| 2 | Quick prompt to a paired PC (if online) | Same card, pick `PC/aN` on an online paired PC | not run | |
| 3 | NIGHT MODE on | Click **NIGHT MODE** in the top bar; chip shows **NIGHT MODE · ON**; brain away starts | not run | |
| 4 | NIGHT MODE keep-awake | While night mode is on, `systemd-inhibit` is running (for example `pgrep -a systemd-inhibit`) | not run | |
| 5 | NIGHT MODE off | Click the chip again; inhibitor ends; away mode turns off | not run | |
| 6 | History FIND CURRENT CHAT | History screen: button clears filters, selects the open chat, sorts open chats first | not run | |
| 7 | Account caps on free plan | Max 2 CLI + 1 desktop signed in; ALLOW MORE ACCOUNTS greyed with PAID PLAN; extra CLI credentials held under `held-accounts/` | not run | |
| 8 | Mail round trip | `buffdeck-msg mail send a2 "test"` then `buffdeck-msg mail read --all` | not run | |
| 9 | Bus round trip | `buffdeck-msg bus post test "hello"` then `buffdeck-msg bus read --topic test` | not run | |
| 10 | Auto-pair between PCs | Windows and Linux both sharing; Fleet shows paired within about 10 s with no code | not run | |

## Log

Add one line per run: date, who ran it, build head, result.
