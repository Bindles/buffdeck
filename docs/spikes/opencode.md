# OpenCode live spike note

Status: **partial — local binary check only; live sign-in, prompt, quota and terms checks NOT RUN (needs Nick).**
Checked date: 2026-12-24 on the ASUS (Windows user B1NDL, Git Bash).
Related: [2026-12-19-provider-spikes.md](2026-12-19-provider-spikes.md), [PROVIDER-RESEARCH.md](../PROVIDER-RESEARCH.md), [WORKBENCH-ROADMAP.md](../WORKBENCH-ROADMAP.md) WB8b.

## URLs (checked 2026-12-24)

- https://opencode.ai/docs/ — intro and install methods (curl, Homebrew, npm, bun, pnpm, yarn)
- https://opencode.ai/docs/console/models/#free-models — free models page linked from opencode.ai
- https://opencode.ai/console/go — OpenCode Go plan page; states free models have a daily request limit
- https://opencode.ai/docs/models/ — supported model providers

## Local check (temp home, no real user config)

Commands:

```sh
tmp="$(mktemp -d)"
mkdir -p "$tmp/home" "$tmp/config" "$tmp/cache" "$tmp/data"
HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache" \
  XDG_DATA_HOME="$tmp/data" opencode --version </dev/null
rm -rf "$tmp"
```

Observed on the ASUS:

- `command -v opencode` -> `/c/Users/B1NDL/AppData/Local/pnpm/bin/opencode` (pnpm shim, 3035 bytes).
- `opencode --version` exited 1 with:

```text
Error: @opencode/cli's postinstall script was not run.

This occurs when installation scripts are disabled.
Run the package postinstall script or reinstall with scripts enabled.
```

So no version was printed and no model roster was listed. The CLI needs a repair or reinstall with install scripts allowed (for example `pnpm add -g --allow-build=@opencode/cli @opencode/cli`) before a live run.

## Limits and free routes (from docs and project research, checked 2026-12-24; not verified live)

- OpenCode is an open-source coding agent (MIT client) with a terminal interface; official install includes `npm install -g @opencode/cli` and `pnpm add -g --allow-build=@opencode/cli @opencode/cli`.
- Free models are promotional, rotating models on OpenCode Zen. The opencode.ai home page listed free models including Big Pickle and DeepSeek V4.1 Flash Free on 2026-12-24; the roster changes, so recheck it in the app with `/models`.
- Free models need no account. Paid routes are OpenCode Go ($10/month), Go Plus ($40/month), BYOK, or local models.
- Limit: free models have a daily request limit. The number is not published and is dynamic with capacity and demand. At the cap, requests fail with a free usage limit message (HTTP 429 in community reports) until the reset time.
- Terms: free models are restricted to use inside OpenCode clients; third-party hosts, scripts, proxies and direct API calls are rejected. Some free models may use prompts for training or keep them for a period; check each model note before use. One account per person; no bulk accounts to evade limits.
- BuffDeck route: official `opencode` CLI in a PTY; BYOK or local for reliable use.

## Live steps still open (needs Nick)

- Repair or reinstall the official OpenCode CLI on the ASUS with install scripts enabled.
- In a temporary home, run `opencode --version`, sign in by hand if needed, run `/models`, record the exact free models, one live prompt, the quota reset message and the current terms URLs.
- Keep credentials out of the repo and delete the temporary home after the check.
