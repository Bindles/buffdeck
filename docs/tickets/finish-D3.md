# finish-D3: isolated fixture builders

Owner: Lead Buffy (reviewer card done on the lead PC this wave). Wave D. Base: ab2ea84. Status: implemented, no real credentials.

## Scope (allowed files)

- `src/finish/fixtures.rs` (test-only builders, `#[cfg(test)]`)
- `docs/finish-fixtures.md` (scenario table)
- `docs/tickets/finish-D3.md` (this ticket)

No live files, no chat ids, no credentials, no network.

## Deliverable

Deterministic builders with synthetic ids (`asus`, `aw`, `legion`, tickets `t*`, projects `buffdeck`/`flock`) and one test per scenario:

| Scenario | Builder | What it proves |
|---|---|---|
| Single PC | `single_pc()` | 90 min work, 1 accepted outcome |
| Three PC | `three_pc()` | 100 PC-minutes across 3 PCs, 3 outcomes, trend sums to total |
| Offline | `offline_scenario()` | AW offline 20 min, unobserved 90 min, offline never counted as work (70 min total) |
| No consent | `no_consent_scenario()` | reported completion with no work evidence -> 0 work, unobserved window |
| Quota | `quota_scenario()` | 3-sample period forecasts 10 units/h, 12 h left; 2-sample period is hidden |
| Review mismatch | `review_mismatch_scenario()` | accepted t9 with two reports and one reopen -> 1 accepted, 2 reported, 1 reopened |
| Localization | `localization_scenario()` | CJK and RTL summaries kept, control chars stripped, cap 200 chars |
| Replay | `replay_scenario()` | same events twice -> 3 stored, 3 duplicates, 90 min work, 1 outcome, no gaps |

## Evidence

`cargo test --bin buffdeck finish::` (log `C:\Users\B1NDL\flock\tmp\finish-d-test.log`).

## Known gaps

- Fixtures are Rust test builders, not on-disk JSON files; the E2 evidence manifest and F1 view can serialize them later if a file form is needed.
