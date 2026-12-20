# Architecture review: <scope>

- Date: <YYYY-MM-DD>
- Scope: <folder, module, or "recently changed modules">
- Report file: <docs/reviews/arch-...>

## Summary

<One paragraph: the main structural problem and the single refactor proposed
this round. Do not edit code in this pass.>

## Findings

| # | Module | Why it is shallow | Proposed deep interface | Hidden details | Tests at the seam | Merge danger |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | <path> | <what leaks or repeats> | <smallest operations callers need> | <state, ordering, formats, retries, storage> | <tests that prove behavior through the new seam> | <one-way/two-way · blast radius> |

## Proposed deep module

- **Interface:** <the small set of operations callers get>
- **Hidden inside:** <what callers no longer need to know>
- **Seams and tests:** <which tests move to the new seam and what they assert>
- **Migration:** <expand → migrate callers → contract; each step keeps checks green>
- **Merge danger:** <Door: one-way or two-way · Blast radius: small | medium | large>
- **Effort:** <medium default | high only for deep analysis>

## Do not do

- <Out of scope: behavior changes, drive-by refactors, speculative abstractions,
  and more than one refactor per PR>
