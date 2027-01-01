# finish-E2: evidence capture contract, manifest, validation and recovery

Owner: Lead Buffy (second-PC card done on the lead PC this wave). Wave E. Base: ab2ea84. Status: implemented, no review UI.

## Scope (allowed files)

- `src/finish/evidence.rs` (new)
- `src/finish/mod.rs` (module list)
- `docs/tickets/finish-E2.md` (this ticket)

Astra integration adds CLI dispatch and help, sha2 and tempfile. No UI or navigation changes.

## Deliverable (BUFFDECK-FINISH section 7.1–7.3, 7.9)

- `CaptureContract`: goal, exclusions, acceptance checklist, baseline revision (missing stays `None`, never invented), required scenarios, target OS, viewports, proof type, approver, created time.
- `Manifest` version 1: project/ticket/run/attempt ids, owner, source and candidate revisions, environment (OS, locale, timezone, font, scale, viewport, scroll anchor, theme, reduced motion, sample-data label), scenario ids, times, relative artifact paths, byte sizes, SHA-256 digests, redaction status, command summaries, exit status, changed files, limitations, rollback reference, review status.
- `seal_artifact`: relative-path guard (no absolute, no `..`, forward slashes only), executable extensions refused (exe, dll, bat, cmd, ps1, sh, js, vbs, lnk, so, ...), size cap 20 MB, SHA-256 recorded.
- `validate_manifest`: version, required ids, missing baseline, duplicate artifact id/path, path and executable rules, size, digest shape, and ready-for-review needs at least one artifact plus finished redaction.
- `missing_scenarios`: contract coverage; image pairs need both Before and After per scenario; other proof types need one delivered artifact per scenario.
- `verify_artifacts`: canonicalizes each artifact under the evidence root (refuses links escaping the root), checks regular file, exact size and exact digest; the manifest is not trusted.
- `write_manifest_atomic`: temp file + rename for `manifest.json`, then `.complete` as the last step; refuses to overwrite an already complete attempt (immutable); invalid manifests write no marker.
- `mark_capture_failed` and `recovery_plan`: failed capture is an explicit `capture_failed` state; resume keeps verified artifacts and retries only missing/corrupt scenarios.
- Synthetic fixture pairs for `empty`, `populated`, `long`, `offline`, `error`, `keyboard_focus`, `narrow` with labelled sample data.

## Acceptance cases (tests in `src/finish/evidence.rs`)

1. `sha256_matches_standard_vectors` — empty, "abc", 448-bit message.
2. `fixture_pair_validates_and_verifies_on_disk` — 14 synthetic artifacts, 7 scenario pairs, clean verification.
3. `path_traversal_absolute_links_and_executables_are_refused`.
4. `tampered_bytes_size_and_digest_are_caught`.
5. `symlink_escaping_root_is_refused` (asserted when the OS allows the link).
6. `ready_for_review_needs_artifacts_and_finished_redaction`.
7. `missing_baseline_stays_missing_not_invented`.
8. `contract_reports_missing_scenario_pairs` — missing narrow After and missing offline scenario.
9. `atomic_write_sets_marker_and_refuses_second_write`.
10. `invalid_manifest_is_not_written_and_leaves_no_marker`.
11. `failed_capture_is_explicit_and_resume_keeps_valid_items` — corrupt artifact retried, 13 valid kept; deleted artifact also retried.
12. `recovery_with_all_valid_and_ready_is_ready_and_keeps_everything`.
13. `unsupported_schema_version_stays_read_only_and_explained`.

## Evidence

`cargo test --bin buffdeck finish::` (log `C:\Users\B1NDL\flock\tmp\finish-e-test.log`).

## Known gaps

- Capture itself (real window screenshots, isolated worktrees, temp profiles) is not implemented here; this card owns the contract, manifest, validation, fixtures and recovery.
- Symlink escape test is skipped on Windows without symlink privilege.

## Astra integration after a225f33

Run `buffdeck-msg evidence verify ROOT ATTEMPT` against ROOT/manifests/ATTEMPT. Exit 0 means the manifest and artifact bytes passed local integrity checks. Exit 1 indicates an invalid attempt and 2 indicates incorrect usage. This does not prove provenance, approval or scenario coverage. Publication verifies files before renaming a staged directory. Test missing and altered files before publication and reject inconsistent redaction labels.
