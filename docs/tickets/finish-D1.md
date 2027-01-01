# finish-D1: event journal and integration seams

Owner: Lead Buffy. Wave D. Base revision: ab2ea84 (main). Status: implemented in this wave.

## Scope (allowed files)

- `src/finish/mod.rs`, `src/finish/events.rs` (new module `finish`)
- `src/main.rs` (one line: `mod finish;`)
- `docs/tickets/finish-D1.md` (this ticket)

No UI files, no navigation, no settings, no dependency changes (rusqlite and serde already in `Cargo.toml`). Existing dashboard schema 1 output in `src/dashboard.rs` is unchanged and stays readable.

## Deliverable (BUFFDECK-FINISH section 5)

- Versioned local journal event (`schema = 1`): origin, sequence, outcome_id, pc, project, ticket, run, attempt, agent, kind, occurred_at (UTC ms), observed_at (UTC ms), span_ms, evidence reference, coverage quality, redacted summary.
- Storage: SQLite (`rusqlite`, bundled already present). Unique `(origin, sequence)` for replay and verbatim mirrors; `outcomes(outcome_id)` table so an accepted logical outcome counts once across revisions/mirrors.
- Validation: negative spans refused; evidence paths must stay inside the allowed root and refuse `..` and absolute paths outside it; summaries are redacted (paths, emails, long secret-like tokens) and capped at 200 chars.
- Coverage quality per event: verified, observed, unobserved, offline, missing.
- Visible gaps: sequence holes per origin (`Journal::gaps`), clock skew over 5 minutes (`Journal::skewed`), occurrence time going backwards inside one origin (`Journal::clock_changes`).
- Retention: detailed events 30 days, rolled into daily aggregates; aggregate days 365 days; clear deletion control `Journal::delete_all`.
- Migration: `migrate_legacy_row` maps an old schema-1 activity row into a journal event; negative legacy spans are refused too.

## Acceptance cases (tests in `src/finish/events.rs` and `src/finish/fixtures.rs`)

1. `replay_and_mirror_copies_do_not_inflate_totals`: same event twice -> one stored row; accepted mirror with same outcome_id -> DuplicateOutcome; event_count 1, outcome_count 1.
2. `replay_fixture_does_not_inflate_journal_or_totals`: replay fixture stores 3, drops 3 duplicates, work stays 90 min.
3. `negative_span_and_bad_evidence_are_refused`: negative span -> `NegativeSpan(-5)`; `../../etc/passwd` -> `EvidenceOutsideRoot`; nothing stored.
4. `summary_is_redacted_before_storage`: path, email and 40+ char token are replaced before storage.
5. `gaps_skew_and_clock_changes_stay_visible`: sequence 1,2,5 -> gap missing 2; 5 with old occurrence -> one skewed row and one clock change.
6. `retention_rolls_detail_into_daily_aggregates_and_honours_the_window`: a 23:40-00:20 span rolls 40 min into two day rows; detail deleted after 30 days; aggregates kept at 31 days, dropped at 366 days; delete_all clears both.
7. `legacy_row_migration_keeps_schema_one_readable`: legacy row -> work event span 60000; negative legacy row refused.

## Evidence

`cargo test --bin buffdeck finish::` (log in `C:\Users\B1NDL\flock\tmp\finish-d-test.log`).

## Known gaps

- Existing snapshot counters are not yet fed into the journal by a periodic job; `migrate_legacy_row` is the seam and a later wave (E/F) calls it.
- Aggregates are written by retention only (no read API exposed yet; wave F1 reads them).
