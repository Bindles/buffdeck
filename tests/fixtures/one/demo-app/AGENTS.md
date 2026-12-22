# demo-app — agent map

Start here. This file is a map, not a manual. Open only what you need.

## Start

1. Read [context.md](context.md) for the goal and the current state.
2. Read [.agents/README.md](.agents/README.md) to see when to open which file.
3. Pick the next ticket from [docs/tickets/](docs/tickets/).

## Where things live

| Need | Open |
| --- | --- |
| Goal, state, glossary | [context.md](context.md) |
| Coding standards (review axis) | [docs/CODING_STANDARDS.md](docs/CODING_STANDARDS.md) |
| Specs and acceptance | [docs/specs/001-checkout-timeout.md](docs/specs/001-checkout-timeout.md) |
| Tickets (one file each) | [docs/tickets/](docs/tickets/) |
| Reviews | [docs/reviews/](docs/reviews/) |
| Step prompts in order | [.agents/README.md](.agents/README.md) |
| Run evidence | [.buffdeck/runs/](.buffdeck/runs/) |

## Rules

- Files are the source of truth. The board is built from them.
- One ticket = one bounded unit of work. Keep a fresh context per ticket.
- Do not edit this map past 60 lines.
- Record decisions in `docs/adr/` and evidence in `.buffdeck/runs/`.
