# demo-app — context

## Goal

Make checkout failures recoverable: a slow payment call times out, the user
sees a clear retry path, and an expired card gets its own error screen.

## Current state

- Ticket 001 (checkout timeout) is building.
- Ticket 002 (retry copy) is in review and needs the user's taste verdict.
- Ticket 003 (error screen) has a spec and is waiting for tickets.
- Ticket 004 (offline banner) is in the inbox.

## Glossary

- **Checkout** — the final pay step.
- **Retry copy** — the text shown when a payment call fails and can be retried.
- **Expired card** — a card the payment provider rejects as out of date.

## Decisions

- Decisions live in `docs/adr/` (one page per decision).
