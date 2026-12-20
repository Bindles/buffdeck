# Two-axis code review: <feature / ticket>

- Scope: <base>...HEAD
- Reviewed at: <YYYY-MM-DD>
- Report file: <docs/reviews/...>

The two axes are separate reviews. Keep them side by side. Do not blend them
and do not rank one axis above the other.

## Automated checks

| Command | Exit code | Result |
| --- | --- | --- |
| <types / tests / linters / formatter> | <0> | <e.g. 123 passed, 0 failed> |

<Run deterministic checks before prose. A failing check is the first finding.
Note any check that could not run and why.>

## Standards — Is it built right?

<Findings against repo standards and docs/CODING_STANDARDS.md. Cite the rule or
named smell and the file/hunk for each finding. State the worst issue on this
axis. Write "No findings" when clean.>

## Spec — Is it the right thing?

<Findings against the spec or ticket: missing or partial requirements, scope
creep, incorrectly implemented requirements. Cite the spec or ticket line for
each finding. State the worst issue on this axis. Write "No findings" when
clean.>

## Merge danger

**Door:** <one-way or two-way>

<Can a revert undo the consequences? One-way doors (data loss, sends, public
APIs, migrations) need close review; two-way doors can be lighter.>

**Blast radius:** <small | medium | large>

<If this goes wrong, how severe and how widespread is the impact?>

## Triage

<Human review plan driven by merge danger, not diff size. What must be checked
by hand before merge, and what can rely on automated checks.>

## PR body (for PR.md)

<PR-ready summary for the pull request: visual summary (before/after),
execution evidence (commands, exit codes, test counts from above), merge
danger (door, blast radius), rollback, and the human review note. See the PR
template in the Flowkit kit.>
