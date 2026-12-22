---
id: 001
title: Speed up checkout timeout
stage: building
spec: docs/specs/001-checkout-timeout.md
depends_on: []
engine: freecode
run: .buffdeck/runs/001-checkout-timeout.md
attempts: 1
needs_human: false
---
Cut the payment call timeout to 8 seconds and show a retry button.
Evidence goes to `.buffdeck/runs/001-checkout-timeout.md`.
