# 001 — Speed up checkout timeout

## Problem

When the payment call hangs, checkout waits too long and the user sees a
blank button with no feedback.

## Destination

- A slow payment call fails after 8 seconds instead of 30.
- The user sees a clear message and a retry button.
- An expired card shows its own error screen, not a generic failure.

## Acceptance

- [ ] Timeout fires at 8 seconds (test with a fake slow provider).
- [ ] Retry button resends the same cart without duplicate charges.
- [ ] Expired-card error screen has a clear next step.
- [ ] Existing happy-path checkout test still passes.
