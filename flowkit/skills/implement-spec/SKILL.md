# Implement spec

Use this skill to run a whole ticket graph from a spec, fanning tickets out to
fresh implementers in their own git worktrees. Use the single-ticket
`implement` skill or the Flowkit `implement` step when only one ticket is
involved.

## Steps

1. Read the spec (`docs/specs/<feature>.md`), all tickets under
   `docs/tickets/<feature>/`, `GLOSSARY.md`, `docs/adr/`, and
   `docs/CODING_STANDARDS.md`.
2. Create one integration branch and worktree for the feature.
3. Compute the **frontier**: tickets with `Status: ready-for-agent` whose
   `Blocked by` tickets are all `done`.
4. For each frontier ticket, start a **fresh implementer session** in its own
   git worktree and branch (`flow/<feature>-<NN>`), based on the integration
   branch and caught up with it. Give the implementer the ticket, the spec, and
   the project docs. Each implementer uses the `implement` skill: TDD at the
   seams, focused checks, full suite, commit on its ticket branch, and its own
   two-axis review.
5. When a ticket is finished and reviewed, merge it into the integration
   branch, mark it `done`, and recompute the frontier. Dispatch newly unblocked
   tickets. Repeat until no tickets remain.
6. Review the integration branch once with the two-axis review (automated
   checks, then `Standards` + `Spec`) against the spec, and record the merge
   danger. Fix findings on the integration branch. Prepare the PR body from
   the `PR.md` template: visual summary, execution evidence, merge danger,
   rollback, human review note.
7. Clean up finished worktrees with the kit's `worktree rm <feature>/<NN>`
   command, keep the branches until the human confirms the merge, and report
   what landed.
8. Run a `retro` on the whole run so the next feature is cheaper.

## Rules

- One ticket, one fresh session, one worktree, one branch. Do not reuse a
  context across tickets.
- Keep the orchestrator in the smart zone: delegate exploration to fresh
  sub-agents, pass each implementer only its ticket, spec, and docs, and start
  a new session when the orchestrator's context is full or the ticket changes.
- Never let two implementers edit the same worktree.
- If a ticket turns out bigger than one session (roughly 150k tokens), stop
  and split it with the user instead of pushing through.
- Effort: medium by default (also for exploration); high only for deep work
  such as debugging, research, performance, or verifying a tricky change; keep
  max/ultra reserved.
