# Cost efficiency

BuffDeck is tuned to spend as little as possible while still doing the work:
free or zero-price models first, short bounded requests, and high reasoning
effort only where it pays off. This page is the single cost policy for the app.

## Reasoning effort

The effort policy lives in `src/effort.rs` and is shown in every model hint,
in CONFIG → PROVIDERS, in a running provider's WORKBENCH header, and beside
the live MODEL readout in DECK NOW.

| Level | When to use it |
| --- | --- |
| `/reasoning medium` | **Default**, and for code exploration: reading or searching code, locating files, tracing calls, small fixes, docs |
| `/reasoning high` | **Deep tasks only**: research, debugging, performance work, verification and review of tricky changes |
| `/reasoning max` or `/reasoning ultra` | **Reserved** for rare, hardest work. Never the default |

BuffDeck never changes the level for you; check the effort shown in the
status bar. Only CLIs that accept `/reasoning` (aliases `/effort`, `/think`)
react to the hint; the levels the server offers can be clamped.

Context hygiene is part of the cost policy (see
[`docs/WORKFLOW.md`](WORKFLOW.md)): stay inside the smart zone (about 150k
tokens), keep exploration in subagents or a separate session, start a fresh
session when context is full, and size Flowkit tickets to fit one session
budget.

## Free and zero-price first

- **Hosted Studio** (`hosted/providers.mjs`, `src/studio.rs`) uses only the
  fixed public zero-price roster on Kilo AI Gateway and AI Horde. Every Kilo
  request verifies the model's pricing is zero (prompt, completion, and any
  extra fee) before it is sent. There is no paid fallback, no user key, and no
  model override.
- **Native tool loop** (`src/toolcall.rs`, `hosted/tool_agent.mjs`; see
  [`docs/NATIVE-TOOLS.md`](NATIVE-TOOLS.md)) defaults to zero-price Kilo
  models and verifies pricing the same way. A custom OpenAI-compatible
  endpoint is opt-in (`--base-url` plus `BUFFDECK_TOOL_API_KEY`), so BYOK
  stays the user's choice. Screenshot images are sent only when a
  vision-capable model is chosen, and only the newest 2 stay in one request.
  The in-app **Use this PC** panel uses the same zero-price vision+tool
  candidates with fallback (up to 4 attempts per step), 24 steps and a
  10-minute wall cap per run, and STOP; PC ACCESS stays off by default.
- **Freebuff Desktop and Freebuff CLI** stay human-started and gated. They are
  never driven by automatic loops, away mode, or tool calls, so free quota is
  not burned by background automation. Hard caps stay 1 Freebuff CLI + 1
  Freebuff Desktop; 2 Desktop is never allowed.
- **Workflow presets** (`docs/WORKFLOW-PRESETS.md`) send bulk and support work
  to free or cheap providers that have the native tool loop, and keep heavy
  calls for deep tasks only.

## Hard caps

| Surface | Cap |
| --- | --- |
| Studio reply | `max_tokens` 2048 by default, 3072 for the review pass, hard ceiling 4096 |
| Studio history | Last 8 turns, 4000 characters per turn, 24,000 characters total; the newest turn is always kept |
| Hosted web workbench | Same `trimMessages` caps and 2048-token default as Studio |
| Native tool loop | `max_steps` 6, tool output 8000 characters, 2048 `max_tokens`, zero-price check on the gateway, 60 s tool timeout (120 s model call), at most 2 screenshot images per request (PNG attach limit 2,000,000 bytes, downscaled with PowerShell on Windows when larger; older screenshots become a text note) |
| Budgets | Daily token and credit budgets live in `src/budgets.rs` (CONFIG → BUDGETS) |

Items trimmed or capped are marked so the model knows text is missing; nothing
is silently truncated without a marker where the model reads it.

## Where costs show up

- CONFIG → PROVIDERS: effort policy line, per-slot model hints (short form),
  and the workflow preset selector.
- WORKBENCH provider terminal header: model hint plus all `/reasoning` hints.
- DECK NOW: live effort readout with a max/ultra reminder.
- `buffdeck-msg tool run --json`: step count and per-tool output previews.
- [`docs/USING-PROVIDERS.md`](USING-PROVIDERS.md): slots, roles, and Freebuff
  rules. [`docs/WORKFLOW.md`](WORKFLOW.md): the Flowkit workflow and context
  hygiene.
