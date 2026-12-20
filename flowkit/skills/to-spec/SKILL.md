# To spec

Use this skill after a grill (or when the design is already settled) to turn
the known decisions into one written specification. Do **not** run another
interview.

## Steps

1. Read `GLOSSARY.md`, `docs/adr/`, `docs/CODING_STANDARDS.md`, and the
   conversation or notes that hold the decisions.
2. Explore the codebase only enough to confirm where the seams and tests will
   go. Use glossary terms; respect ADRs.
3. Propose the test seams (public boundaries where behavior will be verified)
   and confirm them with the user in a short message.
4. Write `docs/specs/<slug>.md` with every section below filled in.
5. Publish it locally (the file path) and tell the user the next step is
   `to-tickets`.

## Template

```markdown
# <Feature title>

## Problem Statement

<What problem does this solve, for whom, and why now?>

## Solution

<The shape of the solution from the user's perspective.>

## User Stories

- As a <role>, I want <capability>, so that <outcome>.

## Implementation Decisions

- <Decision, naming the glossary terms and ADRs it follows.>

## Testing Decisions

- <Test seam and the behavior it proves.>

## Out of Scope

- <What this spec deliberately does not cover.>

## Further Notes

- <Open questions, links, or context.>
```

## Rules

- Write **behavior and decisions**, not a file-by-file implementation plan.
  Ordinary file paths and code snippets do not belong in the spec; a small
  decision-rich prototype snippet is the one exception.
- Every requirement must be testable from the outside. If you cannot describe
  how it will be verified, the decision is not settled yet.
- Make **Out of Scope** explicit so agents do not expand the work.
- Use glossary terms exactly. Bold or name the terms a reader needs.
- If an ADR constrains the design, cite it. If a new hard-to-reverse decision
  appears, write an ADR first.
- Keep the spec focused on one feature. If it grows past what one agent or one
  context window can hold, split it into separate specs.
- Default reasoning effort is medium; high only for deep tasks.
