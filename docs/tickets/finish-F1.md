# F1 · Home review and first run

Astra owns the integration branch, starting at 4d5f3c3. Buffy supplied two
read-only audits. The Windows installer has its own finish/win-setup worktree.

## Home

The dashboard reads jobs from the existing flock ledger and records done,
blocked, parked and failed states in review-history.sqlite3 under the local
BuffDeck profile. Neither the raw reason nor the source file is copied.
A job, state and attempt form one report even when the timestamp or PC changes.
A source without attempt IDs cannot distinguish two completions of one job.
The ledger gives no proof of approval, duration or current availability.

Home shows unreviewed rows, Today, Overnight, 7 days and 30 days using the
local calendar. Overnight runs from 22:00 until 08:00, clipped while running.
Mark reviewed acknowledges only rendered rows. Late arrivals remain unread.
Settings → Privacy and consent pauses or clears local history. Resuming may
import recent reports again. Shared dashboard schema 1 stays unchanged.

## Related first-run work

The Home tour uses sample data only. Skip saves the step. Settings → Advanced
can resume or restart. Ctrl+F2 through Ctrl+F7 open Home, Board, Team, Agents,
Workers and Settings respectively. Ctrl+Shift+N opens Needs you. Classic screen
commands reveal their destination. An inaccessible project folder no longer
silently becomes the active project. Phone sessions start explicitly in
Settings. See [phone access](../IPHONE.md) and [packaging](../PACKAGING.md).

## Checks and next steps

Run `cargo test --locked --bin buffdeck`, `cargo fmt --check` and
`cargo clippy --all-targets -- -D warnings`. See the [Home captures](../screens/finish-home/README.md).
Rollback with a reviewed revert. Older builds ignore the extra settings and
local database. Reverting the phone changes also restores automatic LAN startup.

Remaining work includes trusted cross-PC review synchronization, verified
execution spans and project attribution, approval receipts, review comparisons,
hardware and overnight trials, Windows visual checks, and release signing decisions.
Do not turn a reported job into an accepted ticket. Resume at §7 of BUFFDECK-FINISH.md.
