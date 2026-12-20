# Coding standards

The Standards axis of every Flowkit review checks a diff against this file.
Add project rules here as the retro ratchets them in. Keep each rule short and
checkable.

## Baseline

- **Small deep modules.** Put behavior behind a narrow, testable seam; hide the
  details. Prefer deleting a shallow wrapper over keeping it.
- **Tests first at seams.** Prove each new seam with a focused test before
  building on it. Do not write tests that only repeat the implementation.
- **Focused checks while working; full suite before handoff.** Run the smallest
  check that covers the change, then the full suite once.
- **No drive-by refactors.** Keep a change scoped to its ticket or spec.
- **Use the glossary.** Names in code, tests, and docs use the terms recorded in
  `GLOSSARY.md`; do not add a second name for the same idea.
- **Respect ADRs.** If a change contradicts an ADR, stop and write a new ADR
  instead of silently reversing the decision.
- **No secrets in code, tests, logs, or docs.** Use placeholder values and local
  test fixtures.
- **Errors are actionable.** Say what failed, where, and what the user can do
  next. Never swallow errors silently.
- **No dead code or commented-out blocks.** Delete it; git keeps history.
- **Formatting and lint stay clean.** Match the project's formatter and lint
  rules; do not reformat unrelated files.
