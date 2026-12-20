# Domain modeling

Use this skill to keep the project's domain language precise and its hard
decisions recorded. It has two outputs: `GLOSSARY.md` and
`docs/adr/NNNN-slug.md`. Write either only when it is earned.

## Glossary (`GLOSSARY.md`)

The glossary lives at the repository root for one bounded context. For several
bounded contexts, a root `GLOSSARY-MAP.md` can point at per-context
`GLOSSARY.md` files; create it only when a second context exists.

Format:

```markdown
# <Context name> glossary

<One or two sentences: what this context is and what language it uses.>

## Language

- **Term**: One or two tight sentences defining the term. _Avoid_: competing word
```

Rules:

- Record **domain language only**: things the product, its users, and its code
  all need one word for. Not implementation notes, not a spec, not a
  scratchpad of decisions.
- One term per line, bolded, defined in one or two tight sentences.
- Bold other glossary terms when a definition uses them.
- Add `_Avoid_: <word>` when a competing word is common in code, UI, or
  conversation. The goal is one name for one idea across database, UI, and
  product logic.
- Challenge vague words, synonyms, and overloaded words. Ask concrete edge-case
  questions to test whether two words mean different things.
- Update terms in `GLOSSARY.md` as soon as they resolve; do not hoard changes
  for later.

## Architectural decision records (`docs/adr/`)

Code shows the current state. It does not say why a hard-to-reverse choice was
made. ADRs are short Markdown files that do.

Write an ADR only when **all three** are true:

1. The decision is hard to reverse (costly or breaking to change later).
2. It is surprising without context (a careful reader would ask "why?").
3. It is the result of a real trade-off (a credible alternative was rejected).

If any one fails, do not write an ADR — say which test failed and put the fact
in the glossary, the spec, or a code comment instead.

Format (`docs/adr/NNNN-slug.md`):

- Number by incrementing the highest existing number in `docs/adr/` (`0001`,
  `0002`, …). Use a short lowercase slug after the number.
- Start with a title, then `- Date: YYYY-MM-DD`, `- Status: accepted` (or
  `proposed`), then 1–3 sentences covering context, decision, and why.
- Add `## Alternatives` or `## Consequences` only when they carry real context.

Do not edit an accepted ADR to reverse it. Write a new ADR that supersedes it
and mention the old one.
