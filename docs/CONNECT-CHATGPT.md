# Future plan: connect a paid ChatGPT plan (do not execute yet)

Status: **PLAN ONLY.** Decision D6 (2026-12-18): write the future connection
plan only; add no ChatGPT slot, do not log in, do not read credential files,
do not send requests, and do not use plan usage until the user explicitly asks
to enable it later.

Research sources: [PROVIDER-RESEARCH.md](PROVIDER-RESEARCH.md).

## Rules for now

- No ChatGPT/Codex slot in the 8-slot map. Slot 8 stays a disabled reserved
  placeholder for a future verified provider; it is not a secret ChatGPT slot.
- Do not run `codex login`, any browser OAuth, or any network probe now.
- Do not read `~/.codex/auth.json`, OS keyrings, cookies, or environment keys.
- Do not import Codex CLI credentials into BuffDeck, proxy ChatGPT tokens, or
  pool/share a plan across users or accounts.
- No automation may enable this slot or send a prompt.

## Preferred connection path when the user enables it later

### Option A — official Codex CLI in a dedicated slot (simplest)

1. Add a dedicated, disabled-by-default slot only after the user says yes.
   Use an isolated `CODEX_HOME` under the BuffDeck profile folder with owner-
   only permissions; never copy an existing `auth.json`.
2. Run the official `codex login` browser flow (or `--device-auth` if the user
   prefers and has enabled device-code login). Do not ask for passwords or
   cookies inside BuffDeck.
3. Keep the slot **Parked / prompts disabled** until the user explicitly
   switches usage on. While parked, start no child process and make no network
   call.
4. When enabled, send prompts only through the official Codex CLI PTY or its
   documented app-server interface. Show a plan-usage notice and let the user
   open ChatGPT usage settings from a link.
5. On logout, remove only the slot's own login files (held-account pattern) and
   never touch other Codex profiles.

### Option B — Sign in with ChatGPT (SIWC) for a native integration

Use this only if a native (non-CLI) integration is needed and the app is
eligible. OpenAI's detailed self-serve SIWC docs are for open-source/local apps;
commercial/closed-source eligibility needs confirmation.

1. Register a local loopback OAuth client per OpenAI SIWC docs.
2. First sign-in: **identity only** (no plan scope). This must not consume plan
   usage. Store tokens locally, owner-only (`0600`), under the user's control.
3. Plan usage later needs a second, explicit OAuth consent that includes
   `chatgpt.tokens.use.direct` (re-consent only as OpenAI documents). If the
   scope is absent, treat plan usage as disabled and send no requests.
4. Use the token only from the user's local runtime, with `store: false` and
   streaming where required, or through `codex app-server` as documented.
   Refresh tokens are serialized and rotated; sign-out revokes the refresh
   token.
5. Never expose a general-purpose ChatGPT API proxy; requests must be for the
   authenticated user and expressly authorized automation only.
6. Make credits opt-in separate from plan usage; do not enable credits
   automatically.

## Enablement checklist (later card WB-B1)

- [ ] User explicitly asks to add the paid ChatGPT slot.
- [ ] Fresh terms/SIWC eligibility check recorded with date and source.
- [ ] Slot added disabled; no network/login in parked state (sentinel test).
- [ ] User completes official login; no `auth.json`/cookie import.
- [ ] User explicitly enables prompts and accepts a plan-usage warning.
- [ ] Local secret storage is owner-only; logs/UI never show tokens.
- [ ] Tests cover parked no-op, enable toggle, logout cleanup, and automation
      blocked for the paid slot unless the user opts in.
- [ ] Docs and slot cap (8 total, one account per provider) updated.

## Key references

- Codex authentication: <https://developers.openai.com/codex/auth>
- Codex CLI auth in CI (advanced, trusted private runners only):
  <https://developers.openai.com/codex/auth/ci-cd-auth>
- SIWC open-source docs: <https://developers.openai.com/siwc/token-sharing-open-source>
- SIWC sign-in: <https://developers.openai.com/siwc/token-sharing-open-source/sign-in>
- SIWC models/inference: <https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference>
- SIWC limitations: <https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations>
- SIWC terms: <https://openai.com/policies/sign-in-with-chatgpt-terms>
- OpenAI Terms of Use: <https://openai.com/policies/terms-of-use/>
