# Code review (two axes)

Review a diff from a supplied fixed point, such as `git diff <base>...HEAD`.
If no fixed point is given, use the merge-base with `main` (or `master`).

Run **automated checks first**, then **two separate reviews** and report them
side by side. Never blend the axes, never rerank one axis above the other, and
never collapse them into a single winner.

## Automated checks first

Run the project's deterministic checks on the diff before writing prose:
types, tests, linters, and formatter checks (or the smallest set the project
documents). Record each exact command, its exit code, and the test counts. A
failing check is the first finding; do not paper over it with a summary.
Checks beat prose: a rule a linter, typechecker, or test can enforce belongs in
a check, not in a review comment.

## Axis 1 — Standards: "Is it built right?"

Check the diff against the repository's standards: `docs/CODING_STANDARDS.md`,
`AGENTS.md`/`CLAUDE.md` rules, and the smell baseline below.

- Cite the rule or named smell and the file/hunk for every finding.
- Smell baseline: duplicated logic, long functions or deep nesting, primitive
  obsession, unclear or synonym names that ignore `GLOSSARY.md`, hard-coded
  secrets, missing tests at new seams, swallowed errors, dead code, drive-by
  refactors, missing formatter/lint compliance.
- State the worst issue on this axis (or "No findings").

## Axis 2 — Spec: "Is it the right thing?"

Check the diff against the originating spec (`docs/specs/<slug>.md`), ticket,
or issue.

- Missing or partial requirements.
- Scope creep: behavior the spec puts out of scope.
- Incorrectly implemented requirements.
- Cite the spec or ticket line for every finding.
- State the worst issue on this axis (or "No findings").

If a spec line is ambiguous, say so as a finding instead of guessing.

## Merge danger (human triage)

After the two axes, describe how hard the **human** needs to review:

- **Door:** one-way or two-way. Can a revert undo the consequences? A cheap
  revert (two-way door) can get lighter review; irreversible effects (data
  loss, sends, public API changes, migrations) are one-way doors and need close
  review.
- **Blast radius:** how severe and widespread is the impact if this goes wrong?
  Small and local changes can rely on checks; wide or severe changes deserve
  an attempt to break them.

This is not a replacement for the two review axes.

## Report and PR body

Write the report to the given path under `docs/reviews/` using the
review template: header, automated checks, **Standards**, **Spec**, **Merge
danger** (Door, Blast radius), **Triage**. If the CLI supports sub-agents, run
the Standards and Spec reviews in two fresh parallel sub-agents and merge their
reports side by side.

Then fill in the PR body with the `PR.md` template: a visual summary
(what changed, before/after), execution evidence (exact commands, exit codes,
test counts), merge danger, rollback, and the human review note. Keep the PR
body ready to paste; the human opens, reviews, and merges the PR.

Findings only: **do not edit code in the review**. For a small change, the
implementer runs this review on its own commits and fixes real findings before
handoff.

Effort: medium by default (also for exploration); high only for deep work such
as security-sensitive changes, debugging, performance, or verifying a tricky
fix; keep max/ultra reserved.
