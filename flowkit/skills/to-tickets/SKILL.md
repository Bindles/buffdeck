# To tickets

Use this skill to split an approved spec into small, independently verifiable
tickets that fresh agents can implement without guessing.

## Steps

1. Read the spec (`docs/specs/<slug>.md`), `GLOSSARY.md`, `docs/adr/`, and
   `docs/CODING_STANDARDS.md`.
2. Draft the tickets as **vertical tracer bullets**: each ticket is a complete,
   independently demoable path through the layers it touches, not a layer-only
   task ("add the API" or "write the CSS" are not tracer bullets). Each ticket
   should be small enough for one fresh session: aim for a ticket that fits in
   about 150k tokens of context and work. If a ticket looks bigger, split it.
3. Put **prefactoring** first: a ticket that makes the change easy before the
   change itself, when the spec needs one.
4. State the blocking edges. A ticket is on the **frontier** when all of its
   blockers are done; frontier tickets can start in any order.
5. Quiz the user on the ticket list, scope, and `Blocked by` edges. Explain
   what each ticket delivers and which tickets unblock which. Write files only
   after the user approves.

## Ticket files

Write one file per ticket at `docs/tickets/<feature>/NN-slug.md`, numbered from
`01` in blocker-first order:

```markdown
# <NN>: <Ticket title>

**What to build:** <end-to-end behavior from the user's perspective>

**Blocked by:** <NN, NN | None (can start immediately)>

**Status:** ready-for-agent

- [ ] <Acceptance criterion 1>
- [ ] <Acceptance criterion 2>
```

Rules:

- `What to build` describes observable behavior, not file paths or stale line
  numbers.
- Acceptance criteria are independently verifiable and specific. An agent must
  be able to prove each one with a test or a concrete check. Prefer an
  automated check (types, tests, linters) over prose when a rule can be
  checked mechanically.
- `Blocked by` lists ticket numbers (or `feature/NN` across features) or
  `None (can start immediately)`.
- `Status` is `ready-for-agent` for a fully specified ticket. Other statuses:
  `in-progress`, `review`, `done`, `blocked`.
- Ticket text is self-contained: a fresh session gets the ticket, the spec, and
  the project docs, not your current conversation. Keep tickets small enough
  that one fresh session stays in the smart zone (under roughly 150k tokens).

## Wide mechanical refactors

Do not force fake vertical slices onto a wide mechanical change. Use:

1. **Expand** — add the new shape beside the old one.
2. **Migrate** in blast-radius-sized batches, each batch a ticket that keeps
   the suite green.
3. **Contract** — delete the old shape once nothing uses it.

Effort: medium by default, also for exploration; high only for deep work;
keep max/ultra reserved.
