# finish-E1: placement, leases, handoff and audit

Owner: Lead Buffy (twin). Wave E. Base: ab2ea84 (main). Status: implemented in this wave; existing modules untouched.

## Scope (allowed files)

- `src/finish/placement.rs` (new, pure decision layer)
- `src/finish/mod.rs` (module list)
- `docs/tickets/finish-E1.md` (this ticket)

No edits to `src/folder.rs`, `src/worker_queue.rs`, `src/fleet_core/`, `views_one/*`, settings, Cargo files or `src/main.rs` beyond the `mod finish;` line from wave D. The adapters read existing types through their public functions only (`folder::root_key`, `worker_queue::WorkerJob`). Every write of leases goes through `apply_plan`; dry-run calls never mutate.

## Deliverable (BUFFDECK-FINISH section 3)

- Inventory record `PcInventory`: machine id, alias, OS/arch, trusted flag, last heartbeat, allowed work classes, capacity, approved tool id/version/state (Preferred, Allowed, Missing, Forbidden, Unknown), project access, quotas, policy revision, active/warm projects, priority rank.
- `check_pc`: hard guards with every reason recorded: untrusted, stale heartbeat (90 s), unauthorized path/consent, human-only start, work class not allowed, no project access, existing-project write away from home (no silent rehoming), tool missing/unknown/forbidden/version too old, exhausted or paid-only quota, paid route, capacity full, conflicting active lease on the same project. Unknown quota passes for a zero-price readiness check only and adds a receipt note, never a budget assumption.
- Writes conflict only with writes on the same project. A read/review on another PC against an immutable revision is allowed while a build lease is active.
- `score_pc`: urgent pin first, then preferred tool, headroom, priority rank, warm cache, similar project ownership, stable machine-id tie break.
- `plan_batch`: global dry-run comparison for up to four requests (`MAX_BATCH = 4`), maximising the number of jobs kept running, then total score, then a stable order. `writes_enabled` is always false.
- `AuditReceipt`: chosen route, tool versions, notes, every rejected PC with reasons, next retry trigger; `to_text` is a plain receipt.
- `LeaseBook`: monotonic generation, one lease per job, stable request-id dedupe (`AcquireError::DuplicateRequest`), renew only on a valid heartbeat and current attempt, reject stale attempts/generations, refuse completion on an expired lease unless a late artifact exists (then `Quarantined` for review), `sweep_expired`, and a `frozen` state that refuses new writes.
- `reconcile_leaders`: stale claims ignored, higher generation wins, two fresh claims with the same generation give `Frozen`.
- `plan_handoff`: requires verified snapshot, drained writers, explicit approval, verified destination, recoverable old binding and eligible new owner; returns numbered steps and rollback.
- `apply_plan`: all-or-nothing, re-runs every hard guard against the live book before acquiring any lease.
- Adapters: `project_id_for_directory` (uses `folder::root_key`, so a matching basename elsewhere is not enough) and `request_from_worker_job` (job id is the stable request id).

## Acceptance cases (tests in `src/finish/placement.rs`)

1. `tool_specialization_reserves_a_for_build_and_allows_review_elsewhere` — A Node / B Python / C Rust; Node build goes to A; B/C rejected with missing/unknown tool; review after the lease goes to B or C, A is capacity full.
2. `a_disappears_never_installs_node_elsewhere_and_explains_the_unblock` — A stale heartbeat; no Node build anywhere; B still has Node Missing (no install); receipt names "A heartbeat returns".
3. `duplicate_request_delivery_and_repeated_completion_are_folded` — second acquire is `DuplicateRequest`; second completion is `NotActive`; one lease row.
4. `stale_completion_is_rejected_and_late_artifact_is_quarantined` — expired without artifact is refused; with a late artifact the lease becomes `Quarantined`, never accepted.
5. `renewal_needs_valid_heartbeat_and_current_attempt`.
6. `generation_is_monotonic_and_old_attempt_is_rejected` — generations 1, 2, 3; old attempt after reassign fails `StaleAttempt`; late old artifact quarantined.
7. `write_conflicts_with_write_but_read_is_allowed_on_another_pc`.
8. `two_leaders_freeze_new_conflicting_writes_until_reconciled` — Frozen, higher generation wins, stale claim ignored, frozen book refuses acquire.
9. `existing_project_stays_at_home_for_writes_only`.
10. `quota_rules_unknown_is_readiness_only_and_exhausted_is_rejected` — unknown allowed with note; exhausted, PaidOnly and paid route refused.
11. `human_only_start_untrusted_and_unauthorized_are_hard_guards`.
12. `urgent_pin_overrides_soft_ranking_only` — pin changes the pick but never overrides untrusted.
13. `batch_plan_keeps_most_jobs_running_across_up_to_four_workers`.
14. `dry_run_does_not_mutate_and_apply_rechecks_hard_guards` — compare leaves book empty; stale PC between plan and apply fails all-or-nothing.
15. `handoff_needs_every_precondition`.
16. `adapters_use_stable_folder_key_and_worker_job_id`.
17. `version_compare_is_numeric_and_tolerates_prefixes`.
18. `receipt_text_lists_route_tools_rejections_and_retry`.

## Evidence

`cargo test --bin buffdeck finish::` (log `C:\Users\B1NDL\flock\tmp\finish-e-test.log`).

## Known gaps

- The planner is not yet called from the live worker queue or autonomy loop; `apply_plan` is ready for that seam. No live lease file is written yet.
- Provider quota inventory from `account_limits` is passed in by the caller; this module does no probing.

## Astra integration after a225f33

Batch application checks request identity, project and work class, stages grants on a cloned lease book and commits only after all assignments pass. Regression case covers overlapping writes and stale assignments. No live dispatch enabled.
