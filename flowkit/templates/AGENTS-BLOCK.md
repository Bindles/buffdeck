<!-- flowkit:start -->
## Flowkit workflow

This project uses Flowkit (the standalone AI coding workflow kit).

- Domain language: `GLOSSARY.md`
- Decisions: `docs/adr/`
- Specs: `docs/specs/`
- Tickets: `docs/tickets/`
- Reviews: `docs/reviews/` (reviews and architecture passes)
- Retros: `docs/retros/`
- Standards: `docs/CODING_STANDARDS.md`

Loop: grill with docs → spec → tickets → implement each ticket in a fresh
session in its own git worktree → two-axis code review (Standards + Spec, with
automated checks and PR evidence) → retro; run the deep-modules architecture
pass on a schedule, one approved refactor per PR. Start each step with the
Flowkit kit (`flowkit/flow.py`): `prompt <step>` or `implement <ticket>`; the
generated prompt gives the exact command for this machine. Keep this block
short: move rules into checks or `docs/CODING_STANDARDS.md`.

Default reasoning effort: medium, also for code exploration. Use high only for
deep tasks; keep max/ultra reserved.
<!-- flowkit:end -->
