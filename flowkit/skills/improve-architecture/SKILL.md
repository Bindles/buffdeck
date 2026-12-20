# Improve codebase architecture (deep modules)

Use this skill to find modules whose interface is almost as complex as their
implementation (**shallow modules**) and replace them with **deep modules**: a
small interface over a large amount of hidden implementation. This is an
original summary written for Flowkit, aligned with the
`improve-codebase-architecture` skill in Matt Pocock's method.

## Deep modules

- A **deep module** gives callers a small, stable interface and hides a large
  implementation: state, ordering rules, formats, retries, storage, parsing.
  Callers do not need to know the details; tests at the seam prove behavior
  without reaching inside.
- A **shallow module** exposes almost as much as it hides: pass-through
  wrappers, many parameters or boolean flags, callers repeating the same
  orchestration recipe, internal records or raw storage rows returned to
  callers, tests that mock many collaborators, or "must call init before use"
  traps.
- Making a module deeper is a win even when the code gets longer. Prefer
  deleting a shallow wrapper to keeping it "for later".

## Find candidates

1. Read `GLOSSARY.md`, `docs/adr/`, and `docs/CODING_STANDARDS.md` first.
2. Pick a scope: one folder, one module, or the most recently changed modules.
   If wide exploration would fill more than about half of the smart zone
   (keep context under roughly 150k tokens), delegate the search to fresh
   sub-agents and bring back only their findings.
3. Collect shallow-module signals: pass-through layers, wide interfaces,
   leaked internals, repeated caller recipes, hidden ordering, hard-to-test
   seams, one change that edits many files.
4. Pick at most three findings. Rank by how much complexity each one hides
   from callers, not by line count.

## Seams and tests

- Design the **new interface first**: the smallest set of operations callers
  need. Hide everything else inside.
- Put tests at the new seam: observable behavior through the interface, not
  private helpers. Move tests from old seams to the new one as callers move.
- Add an abstraction only when a test or a second caller needs it.

## One refactor per PR

- Write the review report with the `ARCH-REVIEW.md` template: module, why it
  is shallow, proposed deep interface, hidden details, tests at the seam,
  migration steps, merge danger.
- Propose **one** refactor to do next. Do not edit code in the review pass;
  wait for the human to approve one finding.
- After approval, implement it separately with expand (add the deep module
  beside the old path) → migrate callers in small batches that keep checks
  green → contract (delete the old path). Do not mix in behavior changes.
- Open the PR with the `PR.md` template: visual summary, execution evidence
  (exact commands, exit codes, test counts), merge danger, rollback, human
  review note.

## Daily architecture loop

- Run this pass on a schedule (for example once a day) from the default branch,
  scoped to keep the context small.
- Each run may open at most **one** small PR, and only for a finding the human
  approved. Never merge, never deploy, and never open another PR while the
  previous one is still open or was rejected.
- The gate is deterministic: types, tests, and linters must pass and are pasted
  as execution evidence. Prose in the PR does not replace checks.
- Trust ladder: read-only report first, then a draft PR, then an opened PR
  after approval. Automate only what the human has approved twice.

## Limits

- This skill writes reports, prompts, and PR text only. It never calls a model
  by itself, never merges, and never touches CI settings without the user.
- Effort: medium by default (also for code exploration); high only for a
  genuinely deep analysis; keep max/ultra reserved.
