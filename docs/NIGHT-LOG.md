# Night smoke-test log

Manual checks for the desktop build. Record only pass/fail lines and short
notes. **No secrets, tokens, pairing codes, or emails.**

Status: these checks are not all run yet. Every line starts as "not run".
Change a line to pass or fail only after you run it and see the result.

## Checklist

| # | Check | How to check | Result | Note |
| --- | --- | --- | --- | --- |
| 1 | Quick prompt to a local account | Fleet → QUICK PROMPT: pick a local logged-in account, send, see the reply in Agent Messages | not run | needs a live UI click; skipped in night mode so working chats are not disturbed; quick prompt fallback/waiting states have unit tests |
| 2 | Quick prompt to a paired PC (if online) | Same card, pick `PC/aN` on an online paired PC | not run | needs a live UI click; `scripts/e2e.sh link` covers pairing, mail and bus between two loopback instances |
| 3 | NIGHT MODE on | Click **NIGHT MODE** in the top bar; chip shows **NIGHT MODE · ON**; brain away starts | pass | 2026-12-18 10:50: `buffdeck-msg night status` shows `night: on`, `brain: on`, `away: on`; log line `night mode on (brain away, keep-awake on, first instruction queued)`; `scripts/e2e.sh clicks` clicked the chip in a test instance and `night status` showed `night: on` |
| 4 | NIGHT MODE keep-awake | While night mode is on, `systemd-inhibit` is running (for example `pgrep -a systemd-inhibit`) | pass | 2026-12-18: `pgrep -a systemd-inhibit` shows `systemd-inhibit --what=idle:sleep --who=BuffDeck --why=Night mode: the brain is working` while night is on |
| 5 | NIGHT MODE off | Click the chip again; inhibitor ends; away mode turns off | pass | 2026-12-18 `scripts/e2e.sh clicks`: a second real click on NIGHT MODE set `night: off` in the headless test instance; the live inhibitor end is not clicked while the brain is working |
| 6 | History FIND CURRENT CHAT | History screen: button clears filters, selects the open chat, sorts open chats first | pass | 2026-12-18 `scripts/e2e.sh clicks`: real pointer click on FIND CURRENT CHAT kept the app on History (selection is visual only); unit tests cover filter clear and open-chat-first order |
| 7 | Account caps on free plan | Max 2 CLI + 1 desktop signed in; ALLOW MORE ACCOUNTS greyed with PAID PLAN; extra CLI credentials held under `held-accounts/` | pass | 2026-12-18 free plan: `settings.json` `enabled_accounts` is `[true, true, false, false]`, 2 local CLI accounts live (a1, a2), `held-accounts/` has `account-3` and `account-4`; `cargo test account_limits` passes |
| 8 | Mail round trip | `buffdeck-msg mail send a2 "test"` then `buffdeck-msg mail read --all` | pass | 2026-12-18: `mail send a2 "night log test"` exit 0; `mail read --all --peek` listed it (4 unread, not marked read); `mail status` showed a2 4 unread |
| 9 | Bus round trip | `buffdeck-msg bus post test "hello"` then `buffdeck-msg bus read --topic test` | pass | 2026-12-18: `bus post test "hello"` posted seq 4, pushed to 1 PC; `bus read --topic test` showed seq 4; `bus wait --since 4 --timeout 1` timed out with exit 2 |
| 10 | Auto-pair between PCs | Windows and Linux both sharing; Fleet shows paired within about 10 s with no code | pass | log line `auto-paired with ASUS-TUF-Z790` (earlier run); `mail read --all --peek` showed 2 mails from ASUS-TUF-Z790; `bus post` pushed to 1 PC |
| 11 | C2 Windows smoke: apply main-local-diff, build, test, /bus-pull, coord, claims, mail and bus both ways | On ASUS-TUF-Z790: apply a2a note `main-local-diff`; `cargo build --bin buffdeck`; `cargo test --bin buffdeck`; `buffdeck-msg bus pull <linux>`, `coord claim/status/release`, `claim` / `claims` / `release`, mail and bus both ways | pass | 2026-12-18: Windows HEAD db3cdda (note 08:29Z applied at 283d4f9 on origin/main e9795e4, Windows test fix 550df4e), build 1.0.0 exit 0; `cargo test --bin buffdeck`: 374 passed, 0 failed, 2 ignored; `bus pull bindles-alienware-aurorar13` pulled 36 events (head 36); coord claim/status/release pass; claim/claims/release pass; mail Windows->Linux read on Linux, mail Linux->Windows read on Windows; bus Windows->Linux seq 38 read on Linux, bus Linux->Windows seq 39 read on Windows; ran as test instance on port 18791 with a separate home because 8791 hosted the old 0.2.0 session; night mode was on on Linux while Windows stayed paired; no push |

## Log

- 2026-12-18, linux-buffy (smoke card), build head cefbc89, binary 0.2.0 (`buffdeck --version` exit 0): mail round trip pass, bus round trip pass, night status off, auto-pair evidence pass. UI checks 1-7 not run.
- 2026-12-18 night, linux-buffy/brain, main head e31a8b2 (new 1.0.0 release staged; desktop app still runs 123c398): NIGHT MODE on + keep-awake pass; `scripts/e2e.sh clicks` pass (NIGHT MODE chip on/off, FIND CURRENT CHAT, HOLD); `scripts/e2e.sh lan`, `link`, `coord`, `claims` pass; account caps on free plan pass. Rows 1-2 (quick prompt live clicks) not run.
- 2026-12-18 C2, linux-buffy + windows-buffy, Windows HEAD db3cdda (1.0.0 build from `main-local-diff` note 08:29Z): Windows build pass, `cargo test --bin buffdeck` 374 passed / 0 failed / 2 ignored; `/bus-pull` (36 events), coord lease, file claims, mail both ways, bus both ways all pass; Linux->Windows signed `/mail` and `/bus` to the Windows 1.0.0 test instance (port 18791) ok; no blockers.
