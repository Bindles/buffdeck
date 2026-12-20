# <Short title: what changed and why>

## Visual summary

<Before/after in two to four lines, a small table, or a diagram. Link a
screenshot when the behavior is visible.>

## Execution evidence

Paste the real commands and results from this branch. Do not hide failures.

| Command | Exit code | Result |
| --- | --- | --- |
| <test command> | <0> | <e.g. 123 passed, 0 failed> |
| <typecheck / lint / build> | <0> | <...> |

- Checks not run and why: <...>
- What this proves: <behavior covered by the commands above>

## Merge danger

- **Door:** <one-way or two-way>
- **Blast radius:** <small | medium | large>
- **Rollback:** <how to revert safely>

## Human review note

<What must be checked by hand before merge, and what can rely on automated
checks. Merge and deploy stay the human's call.>
