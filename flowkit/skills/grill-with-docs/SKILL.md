# Grill with docs

Use this skill when the user has an idea, feature, or fix that is still fuzzy
and you want to align before any code is written. The goal is a shared design
and shared vocabulary, not a first draft.

## Before asking anything

1. Read `GLOSSARY.md`, `docs/adr/`, and `docs/CODING_STANDARDS.md`.
2. Explore the codebase enough to know what exists: entry points, the modules
   involved, existing tests, and any prior art.
3. Use the project's glossary terms in every question. If a term is missing or
   vague, treat naming it as part of the grill.

## The grilling loop

Map the open decisions as a tree. A question is **on the frontier** when every
decision it depends on is already settled. Ask only the frontier.

- Ask the whole frontier in one round. Number each question and give a
  recommended answer:

  ```
  ❓ Q1 - <short title>: <question>

  ➡️ <your recommended answer>
  ```

- Wait for the user's answers before asking the next round. Never ask a
  dependent question early and never answer it yourself.
- Keep rounds small: 2–5 frontier questions. If the user answers only some,
  carry the rest into the next round.
- When an answer settles a term, update `GLOSSARY.md` as described below.

## Domain language

- Check every new or fuzzy word against `GLOSSARY.md`. Challenge vague terms,
  synonyms for the same idea, and words that mean one thing in the UI and
  another in the data.
- Test relationships with concrete edge cases ("if a teleprompter segment is
  split while scrolling, what owns the selection?").
- When a term resolves, add or update it in `GLOSSARY.md` under `## Language`:
  one or two tight sentences, bold the term and any other glossary terms it
  uses, and add `_Avoid_: <competing term>` when a competing word is common.
  Keep domain language only: no implementation notes, specs, or scratchpad
  decisions.

## ADRs during a grill

Offer an ADR only for a decision that passes **all three** tests:

1. **Hard to reverse** — changing it later costs real work or breaks callers.
2. **Surprising without context** — a careful reader would ask "why like this?"
3. **A real trade-off** — a credible alternative was considered and rejected.

If any test fails, do not write an ADR. When all three pass, write the next
numbered file `docs/adr/NNNN-slug.md` (title plus 1–3 sentences: context,
decision, and why). Do not blend several decisions into one ADR.

## Choose the path at the end

When the design is settled, say which path fits and why:

- **Small change** — fits in this same session (roughly under 150k tokens of
  work): use the `implement` skill directly on the current branch.
- **Larger change** — does not fit safely in one session: run the `to-spec`
  flow to write `docs/specs/<slug>.md`, then `to-tickets` to cut it into
  tickets and implement each ticket in a fresh session in its own worktree.

Do not start implementation during the grill unless the user explicitly asks.
Default effort is medium; high only for deep tasks.
