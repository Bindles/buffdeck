# finish-D2: pure metrics calculations

Owner: Lead Buffy (second-PC card done on the lead PC this wave). Wave D. Base: ab2ea84. Status: implemented, no UI edits.

## Scope (allowed files)

- `src/finish/metrics.rs` (new)
- `src/finish/mod.rs` (module list)
- `docs/tickets/finish-D2.md` (this ticket)

No UI files, no file writes, no model calls. `src/dashboard.rs` untouched.

## Deliverable (BUFFDECK-FINISH section 5)

Pure functions over spans/events, UTC milliseconds:

- `spans_from_events`: `work` events to spans; negative span -> `MetricsError::NegativeSpan`, never clamped.
- `work_time`: total covered active PC-minutes = sum of per-PC interval unions; parallel intervals on one PC split evenly across distinct active projects (and agents); unknown project slice kept in `unassigned_ms` so the total adds up.
- `outcomes`: accepted headline groups per ticket (superseded revisions roll into one), distinct accepted revisions, reported/reopened/failed/reverted counts.
- `trend`: hourly and daily stacked bars split at bucket boundaries; a job spanning midnight lands in both days.
- `previous_window` and `percent_delta`: no percent delta from zero or missing history.
- `coverage`: per-PC verified, observed, unobserved, offline and unknown time; offline and unobserved are never counted as work; a PC with no events reports `unknown_ms`, not zero work.
- `forecast_depletion`: hidden unless at least 3 comparable samples in one allowance period, positive burn, known allowance units; label `estimate`.
- `since_last_review` and `review_report`: review cursor window plus outcomes and work time after the last review.
- `Filter`: project, PC and agent slices persist through drill-down.

## Acceptance cases (tests in `src/finish/metrics.rs`)

1. `worked_example_from_section_five`: A 01:00-01:40 on P1 and 01:20-02:00 on P2, B 01:10-01:30 -> total 80 PC-minutes; A 60, B 20; P1 50 (A 30 + B 20), P2 30; B unobserved 40 min; missing PC C unknown 60 min.
2. `parallel_projects_and_unassigned_preserve_the_total`: overlapping P1+P2 on A and P1 on B -> total 120, P1 60, P2 30; project-less span -> unassigned 30 and total 30.
3. `negative_spans_are_refused_not_clamped`.
4. `two_accepted_copies_and_superseded_revisions_count_once_per_ticket`: t1 rev-a and rev-b -> 1 headline outcome, 2 revisions; t2 -> 2 outcomes, 3 revisions; doubled events give the same summary.
5. `trend_splits_midnight_and_one_completion_counts_once`: 23:40-00:20 -> 20 + 20 minutes in two day bars; one completion; clipped to each day still lands in both.
6. `dst_spring_forward_and_fall_back_keep_elapsed_time_exact`: US spring 2026-03-08 06:30Z-07:30Z -> 60 min; fall 2026-11-01 05:30Z-07:30Z -> 120 min.
7. `trend_previous_period_has_no_percent_from_zero_or_missing`.
8. `quota_forecast_needs_three_samples_one_period_positive_burn_known_units`: 10 units/h, 30 used of 150 -> 12 h left, label estimate; 2 samples, flat burn and unknown allowance are hidden.
9. `review_cursor_and_report_use_the_window_after_the_last_review`: only outcomes and work after the cursor; first review covers all.
10. `filters_slice_by_pc_project_and_agent`.

## Evidence

`cargo test --bin buffdeck finish::` (log `C:\Users\B1NDL\flock\tmp\finish-d-test.log`).

## Known gaps

- Today, overnight, 7-day and 30-day presets are plain windows the caller passes; the F1 view wires them.
- Local-time day boundaries are not a parameter yet; every bucket is UTC-aligned and elapsed time is wall-clock independent.
