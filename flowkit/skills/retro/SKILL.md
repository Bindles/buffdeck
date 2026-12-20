# Retro

Use this skill after a session, ticket, or feature to improve the agent's
**environment** so the next run is cheaper and safer. Do not fix the code in a
retro.

## Steps

1. Look at the session and its diff (and the two-axis review report if there is
   one). Find concrete struggles: time lost searching, a mistake a check could
   have caught, a judgment call the reviewer missed, a rule written twice, a
   no-op instruction, a tool that wasted tokens, information the agent could
   not reach.
2. Tie every finding to a specific event. Rank a short list of candidate
   improvements.
3. Wait for the user to select **one** candidate before changing anything.
4. Apply only the selected change, then write the short note to the given path
   under `docs/retros/`.

## Route the fix by kind

- **Agent took too long to find something** → add a **navigation pointer** in a
  file the agent already reads (keep it short).
- **A tool could have caught the mistake** → add or wire a **deterministic
  check**: lint, typecheck, test, pre-commit, or CI.
- **Reviewer missed a genuine judgment call** → add or adjust
  `docs/CODING_STANDARDS.md` (the reviewer reads it).
- **Mechanical rule** (banned API, import pattern, file location) → prefer a
  check over prose.
- **Oversized `AGENTS.md` / `CLAUDE.md`** → move steering into standards or
  checks; keep those files mostly for navigation pointers.

Also look for unwired existing checks, missing guardrails, wasteful tools,
no-op instructions, and information the agent could not access.

## Limits

- Never install hooks automatically and never change CI settings without the
  user's explicit choice.
- Do not fix code; do not keep a history of retro findings in the agent
  instructions — the ratchet is the change itself.
- Write the note using the retro template: Session, Struggles, Candidates,
  Chosen change, Routed as, Files changed.
