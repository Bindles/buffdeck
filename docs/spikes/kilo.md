# Kilo Code live spike note

Status: **partial — local binary check only; live sign-in, prompt, quota and terms checks NOT RUN (needs Nick). Kilo CLI is not installed on the ASUS.**
Checked date: 2026-12-24 on the ASUS (Windows user B1NDL, Git Bash).
Related: [2026-12-19-provider-spikes.md](2026-12-19-provider-spikes.md), [PROVIDER-RESEARCH.md](../PROVIDER-RESEARCH.md), [WORKBENCH-ROADMAP.md](../WORKBENCH-ROADMAP.md) WB8b.

## URLs (checked 2026-12-24)

- https://kilo.ai/docs/cli — Kilo Code CLI install (`npm install -g @kilocode/cli`) and configuration
- https://kilo.ai/pricing — free, Auto Free, BYOK, local and Kilo Pass plans
- https://kilo.ai/landing/free-models — current free model list
- https://github.com/Kilo-Org/kilocode — Kilo CLI source (Kilo CLI 1.0)

## Local check (temp home, no real user config)

Commands:

```sh
command -v kilo
command -v kilocode
```

Observed on the ASUS:

- Neither `kilo` nor `kilocode` is on PATH (both lookups exit 1). No binary ran, so no version output and no temp-home run were possible.

## Limits and free routes (from docs and project research, checked 2026-12-24; not verified live)

- Kilo Code CLI installs with `npm install -g @kilocode/cli`. Kilo CLI 1.0 is built from Kilo-Org/kilocode and is a fork of OpenCode, so it supports the same configuration options as OpenCode.
- Free route: Kilo Auto Free routes to free models through Kilo Gateway where available. The $0/month plan needs no hosted credit and also allows BYOK or local models with Ollama or LM Studio.
- Limit: per-account free allowance is unpublished; HTTP 429 on exhaustion. The free catalog rotates (kilo.ai/landing/free-models listed Nemotron 3.5 Super VL and Nemotron 3 Ultra as free on 2026-12-24).
- Auth and terms: browser sign-in or device login. One account per person. Automated use is supported, and Gateway OAuth is allowed for third-party apps. Some free models log data, so show a data-use warning for free routing.
- BuffDeck route: official `kilo` CLI in a PTY; show a data-use warning for free routing.

## Live steps still open (needs Nick)

- Install the CLI on the ASUS with `npm install -g @kilocode/cli`.
- In a temporary home, run `kilo --version`, sign in by hand, confirm Auto Free routes, the current free models, data logging, quota reset behavior and terms, and record the date, commands and results.
- Keep credentials out of the repo and delete the temporary home after the check.
