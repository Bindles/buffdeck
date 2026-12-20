# Implement

Use this skill in a **fresh session** for one ticket (or one agreed small
change from a grill). You get a fresh context on purpose: keep it small and
keep the agent sharp.

## Before code

1. Confirm where you are working. For a ticket, work only in its git worktree
   (branch `flow/<feature>-<NN>`), never in the main checkout.
2. Read the ticket, the spec (`docs/specs/<feature>.md`), `GLOSSARY.md`,
   `docs/adr/`, and `docs/CODING_STANDARDS.md`. If the project docs are not in
   the worktree yet, read them from the main checkout path given in the prompt.
3. Restate the ticket's acceptance criteria to yourself and check the ticket is
   on the frontier (blockers done). If something is missing or blocked, stop
   and report it instead of guessing.

## Context hygiene

- Stay in the smart zone: keep this session's context under roughly 150k
  tokens.
- Delegate broad exploration ("where is X used?", "how does this module
  work?") to fresh sub-agents or a separate exploration session, and keep only
  their findings in this session.
- Start a new session when the context is full or the task changes. Do not
  carry a whole feature in one session when fresh ticket sessions are cheaper.

## Build

- Use **TDD at the agreed seams**: write or update a focused failing test,
  make it pass, then keep the change small.
- Prefer small, deep modules with narrow seams. Delete dead code instead of
  commenting it out.
- Stay inside the ticket. Do not refactor unrelated code, reformat unrelated
  files, or add features the spec puts out of scope.
- Run focused tests and checks as you go. Before handoff, run the **full
  suite** plus the project's formatter/lint, and record the exact commands,
  exit codes, and test counts.
- Commit your work on the ticket branch with a clear message that names the
  ticket.

## Review and finish

1. Run the two-axis code review (`code-review` skill) on the session's commits
   (`git diff <base>...HEAD`): automated checks first, then Standards ("Is it
   built right?") and Spec ("Is it the right thing?"), reported separately.
2. Fix real findings, rerun the affected checks, and commit the fixes.
3. Prepare the PR body with the `PR.md` template: visual summary, execution
   evidence (exact commands, exit codes, test counts), merge danger, rollback,
   and the human review note.
4. Update the ticket: set **Status: review** in the ticket file in the main
   checkout, or run the kit's `ticket set <feature>/<NN> --status review`
   command (the implement prompt prints the full command for this machine).
   Leave **done** to the human after merge.
5. Report: what changed, the checks you ran with results, the review outcome,
   and anything you could not verify.

Effort: medium by default, also for code exploration. Use high only for deep
work such as debugging a hard failure, research, performance work, or
verifying a tricky change; keep max/ultra reserved.
