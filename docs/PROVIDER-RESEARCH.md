# Multi-provider workbench research

Status: research record, checked **2026-12-18** by parallel web research.
This is not legal advice. Provider terms and free rosters change often, so
re-check every provider before an adapter ships.

## Executive answer

1. **There is no perfect free Freebuff twin.** The closest free coding agents
   in December 2026 are **OpenCode** (official client with a rotating free
   roster, plus BYOK and local models), **Kilo Code** (`kilo-auto/free`),
   **Google Antigravity CLI** (the consumer successor to Gemini CLI), and
   **JetBrains Junie Lite** (currently runs OpenAI GPT-6 Luna). None has
   Freebuff's ad-funded daily-hour pool.
2. **Freebuff is one account per person, used across its own products.**
   Duplicate accounts, account rotation, third-party wrappers, and automated
   free sessions violate its Terms. The CLI is interactive only: no supported
   headless, JSON, ACP, or SDK mode for free access. BuffDeck must keep the
   official CLI in a PTY for human-started sessions and must not proxy it.
   **Caveat:** the Terms broadly ban third-party wrappers/custom clients to
   operate the product, so a PTY host like BuffDeck may itself be viewed as a
   wrapper under strict enforcement. BuffDeck should stay a passive terminal,
   never auto-submit, tell the user this risk plainly, and not claim approval.
3. **Some items on the wish list are not good fits:**
   - Consumer **Gemini CLI** free access ended on 18 June 2026; use Antigravity
     or an API key/enterprise account instead.
   - **Qwen Code** ended its free OAuth allowance on 15 April 2026; it needs a
     paid Qwen plan or a billed API key.
   - **OmniRush** is free, but its Terms explicitly ban wrappers, custom
     clients, scripts, and automated submission. Do not embed it without
     written permission.
4. **Luna is an OpenAI model family, not a separate free CLI vendor.** Free
   access is through JetBrains Junie Lite (`mix.lite`) or the Codex desktop app
   on Free/Go with rollout limits. Direct `gpt-6-luna` API use is paid.
5. **Paid ChatGPT is plan-only for now (user choice, 2026-12-18).** Write the
   future connection plan; add no ChatGPT slot. Do not log in, read
   `auth.json` or cookies, open a socket, or send requests until the user
   explicitly enables it later. Plan: [CONNECT-CHATGPT.md](CONNECT-CHATGPT.md).
   Official routes later are Codex CLI login or Sign in with ChatGPT with
   explicit plan scope.
6. **Hermes gets a limited trial, not the hot path (user choice, 2026-12-18).**
   Nous Research's Hermes Agent is a separate autonomous agent runtime with
   ACP/MCP, not a Freebuff wrapper. Trial it only as an optional,
   disabled-by-default bridge for non-Freebuff providers that support ACP
   (OpenCode/Kilo). Never route Freebuff through Hermes; keep direct official
   CLI PTYs plus a thin internal provider adapter. Research shows Hermes's ACP
   client is Copilot-specific and multi-agent ACP orchestration is still a
   proposal, so the spike must first prove Hermes can drive `opencode acp` or
   `kilo acp`; if not, stop or use a direct ACP client instead.

## Provider comparison

| Option | Free reality (Dec 2026) | Limits | Auth | Wrapper / automation terms | BuffDeck route | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| **Freebuff CLI + Desktop** | Ad-funded daily hour pool; US 30 h/day, other regions lower (21/12/5/4 h) | One account per person; paid plans add hours; "free accounts on one device share daily allowance" is mirror-only detail | Freebuff account; CLI login stored in OS keychain or owner-only file | Duplicate accounts, wrappers, direct inference calls, and automated free sessions prohibited; human must start each session | Official `freebuff` CLI in PTY; Desktop read-only monitor | Keep, hard-cap: 1 CLI + 1 Desktop; no second Desktop; fair-use warning checkbox; no automatic sends |
| **OpenCode + Zen** | MIT client; rotating free promo models in official client; BYOK/local supported | Free quota unpublished and capacity-based; free models restricted to OpenCode clients | No account needed for free models; paid Zen/Go or BYOK for other routes | Free-tier third-party/direct API rejected; bulk/multiple accounts to evade limits banned | Official `opencode` CLI in PTY; BYOK/local for reliable use | Include as flexible slot + local/BYOK path |
| **Kilo Code CLI** | Free account and `kilo-auto/free` / `:free` models | Unpublished per-account allowance, HTTP 429 on exhaustion; some free models log data | Browser sign-in or device login; BYOK/Gateway token | One account per person; automated use explicitly supported; Gateway OAuth allowed for third-party apps | Official `kilo` CLI in PTY; show data-use warning for free routing | Include as a heavy-role candidate |
| **Google Antigravity CLI** | $0 personal plan; consumer successor to Gemini CLI | "Baseline agent quota refreshed weekly", exact number unpublished | Google account; verify CLI login flow before shipping | Check current terms before adapter; old Gemini CLI OAuth wrappers banned | Official CLI in PTY after a live spike | Include after verification; replaces Gemini CLI |
| **JetBrains Junie Lite (Luna)** | Free baseline tier; currently runs GPT-6 Luna | No published number; normal-use limit; offer page says valid until 31 Dec 2026, docs call it standing (unverified after 2026) | JetBrains account; Lite preset `mix.lite`; interactive CLI | Lite excluded from API-key auth; no documented free headless route; check JetBrains terms | Official Junie CLI in PTY only | Include as Luna slot after live check |
| **ChatGPT / Codex (paid)** | Paid ChatGPT plan required; no free Luna API | Plan-dependent; Plus shares usage across apps; exact limits vary | Codex CLI login or Sign in with ChatGPT with explicit plan scope | Must use official flow; no credential sharing, cookie import, or account pooling | Future plan only ([CONNECT-CHATGPT.md](CONNECT-CHATGPT.md)) | No slot now; zero login/network/usage until user enables later |
| **Qwen Code** | No free tier since 15 Apr 2026 | Paid Qwen Plus/Pro or billed API key | Qwen OAuth for paid plans or API key | Account sharing/bots/evasion banned | Optional paid/BYOK later via API key | Drop from free lineup |
| **Gemini CLI** | Consumer free access ended 18 Jun 2026 | Enterprise/API only | Google OAuth for eligible enterprise or API key | OAuth wrappers banned | Do not add as free | Drop; Antigravity is the replacement |
| **OmniRush** | Free ad-funded daily token pool, weekly cap | Exact tokens unpublished | Email/Discord + GitHub account 7+ days old; browser/device login | Explicitly bans wrappers, custom clients, scripts, automation; one account per person | Not embeddable without written permission | Exclude |
| **Local / BYOK** (Ollama, llama.cpp, OpenAI-compatible keys) | User pays only for model/API or uses local hardware | User-controlled | None or user API key | Governed by chosen provider; local is fully under user control | OpenCode provider config or dedicated optional slot | Optional fallback, not a "free hosted" promise |

## Key evidence and caveats

### Freebuff

- **One account per person, across products.** Terms updated 25 Nov 2026
  (effective 26 Dec 2026) prohibit creating, controlling, or operating more
  than one account, duplicate/shared accounts, and say limits apply per person,
  not per account. The earlier terms (effective 2 Sep 2026) have the same core
  rules. CLI and Desktop are designed to use the same account.
  Sources: <https://freebuff.com/terms-of-service>,
  <https://freebuff.ai/terms-of-service>,
  <https://freebuff.com/docs/install>.
- **No wrappers or automated free sessions.** Terms prohibit direct inference
  calls, bots/scripts/wrappers/third-party software, and say a human must
  initiate each session and remain actively present. Automation performed by
  Freebuff's own product after a human starts is allowed.
  Sources: <https://freebuff.com/terms-of-service>,
  <https://freebuff.com/trust>.
- **CLI is interactive only.** Official CLI docs list login/continue/cwd/
  trust/doctor/version/help; no initial prompt argument, no JSON mode.
  ACP/headless proposals and PRs were closed or unmerged as of 17 Dec 2026.
  Sources: <https://freebuff.com/docs/cli>,
  <https://github.com/CodebuffAI/freebuff/issues/1799>,
  <https://github.com/CodebuffAI/freebuff/pull/1789>,
  <https://github.com/CodebuffAI/freebuff/issues/947>,
  <https://github.com/CodebuffAI/freebuff/pull/1871>.
- **Daily hours and paid plans.** Pricing lists Free $0 with 30 h refilled
  daily (regional tiers lower), Starter $8/50 h, Plus $25/80 h, Pro $60/130 h.
  Sources: <https://freebuff.com/pricing>,
  <https://docs.freebuff.page/plans-and-allowances/>,
  <https://freebuff.com/blog/how-is-freebuff-free>.
- **Shared per-device allowance [mirror-only, not independently verified].**
  The documentation mirror says free accounts on one device share the daily
  allowance, while paid plans/top-ups are not shared. Listed as a caveat, not
  a confirmed contract term. Source:
  <https://docs.freebuff.page/plans-and-allowances/>.
- **Device-level anti-abuse.** Privacy policy describes installation/machine
  identifiers and device cookies compared across accounts, with limits or
  suspension possible. Sources: <https://freebuff.com/privacy-policy>,
  <https://freebuff.com/trust>.

**Consequence for BuffDeck:** do not add account rotation, proxy login,
headless Freebuff calls, or automatic multi-account farming. Enforce a hard cap
of one Freebuff CLI login and one Freebuff Desktop account (2 accounts max per
PC; no second Desktop). Require a fair-use checkbox before Freebuff sign-in
stating that extra accounts/free usage are unfair, break Freebuff's terms, and
can suspend the account. Block automatic sends to Freebuff slots. BuffDeck
cannot stop a user from signing in outside the app; it can show the count,
refuse to help exceed the cap, and never touch Desktop login files. Also be
honest that a third-party PTY host may be seen as a wrapper under the Terms;
BuffDeck is passive, human-started only, and does not send requests on its own.

### OpenCode

- Official free model roster is promotional and changes weekly (12 zero-price
  models listed on 17 Dec 2026). No fixed free quota published. Use OpenCode
  v2 for free models. Sources: <https://opencode.ai/docs/console/models>,
  <https://github.com/anomalyco/opencode/issues/59387>,
  <https://github.com/anomalyco/opencode/issues/55816>.
- Free-tier chat models require OpenCode clients; direct API and third-party
  clients get `403 FreeTierError`. Paid Zen/Go or BYOK/local are allowed.
  Whether spawning the official `opencode` CLI inside a third-party PTY host
  counts as an OpenCode client is **not clarified**; check before enabling
  free Zen in BuffDeck, or default to BYOK/local if blocked.
  Sources: <https://opencode.ai/docs/console/models>,
  <https://github.com/anomalyco/opencode/issues/56702>,
  <https://opencode.ai/legal/terms-of-service>.
- Client is MIT; supports `opencode run`, `opencode serve` (OpenAPI/HTTP),
  `@opencode-ai/sdk`, and `opencode acp` (ACP v1 over stdio). Custom/local
  providers work; `OPENCODE_DISABLE_FREE_MODELS=1` hides free models.
  Sources: <https://opencode.ai/docs/cli>,
  <https://opencode.ai/docs/server>,
  <https://opencode.ai/docs/cli/acp>,
  <https://opencode.ai/docs/providers>,
  <https://github.com/anomalyco/opencode/blob/dev/LICENSE>.
- Free promos may retain data (stealth/feedback models); paid/zero-retention
  models differ. Show a data warning for free routing.
  Sources: <https://opencode.ai/docs/console/models>,
  <https://opencode.ai/legal/terms-of-service>.

### Kilo Code

- Free account and `kilo-auto/free` / `:free` models; allowance is per account
  signed in (per IP anonymous), numeric limit unpublished, HTTP 429 when
  exhausted. Some free routes log data. Sources:
  <https://kilo.ai/docs/code-with-ai/agents/free-and-budget-models>,
  <https://github.com/Kilo-Org/kilocode/blob/main/packages/kilo-docs/pages/gateway/usage-and-billing.md>.
- One account per person; automated use is explicitly supported; third-party
  Gateway API/OAuth allowed. CLI supports `kilo run --auto`, `kilo serve`,
  `kilo acp`, device login. Sources: <https://kilo.ai/terms>,
  <https://kilo.ai/docs/cli>,
  <https://kilo.ai/docs/getting-started/setup-authentication>,
  <https://kilo.ai/docs/gateway/authentication>.

### Google Gemini CLI and Antigravity

- Google ended free consumer Gemini CLI access on 18 June 2026 and moved
  consumers to Antigravity CLI. Sources:
  <https://developers.googleblog.com/an-important-update-transitioning-gemini-cli-to-antigravity-cli/>,
  <https://geminicli.com/docs/quota-and-pricing>.
- Gemini CLI OAuth wrappers are prohibited; headless use needs API key or
  Vertex. Sources: <https://geminicli.com/docs/tos-privacy/>,
  <https://geminicli.com/docs/cli/tutorials/automation>.
- Antigravity personal plan is $0 with Gemini 4 Hydrogen and a weekly
  baseline agent quota (number unpublished), CLI + app + IDE. Need a live
  login/terms spike before shipping an adapter. Sources:
  <https://antigravity.google/pricing>,
  <https://developers.googleblog.com/an-important-update-transitioning-gemini-cli-to-antigravity-cli/>.

### Qwen Code

- Free Qwen OAuth allowance ended 15 April 2026. Qwen OAuth now needs a paid
  Qwen Plus/Pro subscription; API keys are billed by their provider.
  Sources: <https://github.com/QwenLM/qwen-code/blob/main/docs/users/support/tos-privacy.md>,
  <https://qwenlm.github.io/qwen-code-docs/en/users/configuration/auth>.
- Strong embed surface (`qwen -p`, SDKs, local server), but not a free
  provider. Keep as optional BYOK/paid later. Sources:
  <https://github.com/QwenLM/qwen-code/blob/main/README.md>,
  <https://qwenlm.github.io/qwen-code-docs/en/developers/rest-api-integration>.

### OmniRush

- Free ad-funded daily variable token pool with weekly cap; exact numbers are
  account-dependent. Terms keep one account per person and explicitly ban
  wrappers, custom clients, scripts, headless browsers, and automated
  submission. Sources: <https://omnirush.ai/guide>,
  <https://omnirush.ai/terms>,
  <https://omnirush.ai/docs>,
  <https://www.npmjs.com/package/omnirush>.

### Luna and paid ChatGPT

- JetBrains Junie Lite is a free baseline tier; docs (15 Dec 2026) say it
  currently runs OpenAI GPT-6 Luna and has no published quota; the product
  page says the offer is valid until 31 Dec 2026. Lite requires interactive
  JetBrains login, is excluded from API-key/headless auth, and exposes preset
  `mix.lite`. Sources: <https://junie.jetbrains.com/docs/junie-lite.html>,
  <https://junie.jetbrains.com/docs/junie-cli-model-selection.html>,
  <https://junie.jetbrains.com/docs/junie-headless.html>,
  <https://www.jetbrains.com/junie/>.
- OpenAI Codex pricing lists GPT-6 Luna on Codex desktop Free/Go with rollout
  limits; CLI is listed on Plus and above. API `gpt-6-luna` has no free tier.
  Sources: <https://developers.openai.com/codex/pricing>,
  <https://developers.openai.com/api/docs/models/gpt-6-luna>.
- Codex CLI supports ChatGPT sign-in (`codex login`, device auth) and API
  keys; it stores credentials in `~/.codex/auth.json` (or keyring).
  Sources: <https://developers.openai.com/codex/auth>.
- For another app, OpenAI's official route is **Sign in with ChatGPT** (SIWC).
  Identity-only sign-in can avoid plan usage; plan usage needs a separate
  OAuth scope (`chatgpt.tokens.use.direct`) and explicit user consent.
  Do not import `auth.json`, cookies, or tokens. SIWC tokens are local,
  user-controlled, owner-only, and requests must come from the user's runtime;
  closed-source/commercial apps may need partner approval. Sources:
  <https://developers.openai.com/siwc/token-sharing-open-source>,
  <https://developers.openai.com/siwc/token-sharing-open-source/sign-in>,
  <https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference>,
  <https://openai.com/policies/sign-in-with-chatgpt-terms>,
  <https://openai.com/policies/terms-of-use/>.

## Harness analysis: Hermes vs direct CLI

"Hermes" here means **Nous Research Hermes Agent** (open-source autonomous
agent with memory, skills, ACP server, MCP, gateways), not a thin Freebuff
wrapper. There is no evidence Hermes wraps Freebuff: Freebuff is absent from
Hermes docs/import targets, Freebuff has no shipped ACP or headless mode, and
Freebuff Terms ban third-party wrappers. Hermes has ACP/MCP and headless
commands (`hermes -z`, `hermes serve`, `hermes proxy`), but its ACP client is
Copilot-specific and multi-agent ACP orchestration is still a proposal.
Sources: <https://hermes-agent.nousresearch.com/docs>,
<https://github.com/NousResearch/hermes-agent>,
<https://hermes-agent.nousresearch.com/docs/reference/cli-commands>,
<https://hermes-agent.nousresearch.com/docs/user-guide/features/acp>,
<https://hermes-agent.nousresearch.com/docs/user-guide/features/mcp>,
<https://github.com/NousResearch/hermes-agent/issues/5257>,
<https://github.com/CodebuffAI/freebuff/issues/1799>.

| Area | How Hermes could help | How Hermes could hurt |
| --- | --- | --- |
| Provider reach | ACP/MCP can connect ACP-capable agents later | Does not make Freebuff scriptable; no Freebuff bridge |
| Memory / skills | Built-in memory, skills, session recall | Duplicates BuffDeck brain, task board, history, queue |
| Policy | Central approval bridge | Second approval flow and second UI; user must learn two systems |
| Automation | Headless/proxy modes for non-Freebuff CLIs | Freebuff bans wrappers/automated free sessions; account risk |
| Operations | Python runtime and plugins are easy to install | Extra dependency, updates, latency, debugging surface, more secrets paths |
| Control | Could orchestrate multiple tools | BuffDeck would lose direct PTY/terminal control and provider-specific UX |

There is also a separate desktop project called **Hermes IDE** (a coding-CLI
terminal workspace), which is a BuffDeck-like app rather than a bridge:
<https://github.com/hermes-hq/hermes-ide>.

**Decision (user, 2026-12-18): limited Hermes trial only.** Keep BuffDeck's
direct official-CLI PTY sessions for Freebuff and for every CLI that works
interactively. Put provider detection, limits, launch specs, and status behind
one small internal adapter contract. Trial Hermes Agent only as an optional,
disabled-by-default bridge for non-Freebuff providers that support ACP
(OpenCode and Kilo). Never route Freebuff through Hermes; do not make Hermes a
required layer. The trial must prove Hermes can actually drive an ACP provider
(its ACP client is Copilot-specific today and multi-agent ACP orchestration is
an open proposal); if it cannot, stop and use a direct ACP client for those
providers instead. Cloud Hermes Desktop is not involved in this trial.

## Accepted 8-slot lineup and model roles

The canonical 8-slot map and model-role table live in
[WORKBENCH-ROADMAP.md](WORKBENCH-ROADMAP.md#proposed-8-slot-map-canonical).
Summary: slots are Freebuff CLI, Freebuff Desktop (hard 1 CLI + 1 Desktop, no
second Desktop), OpenCode, Kilo Code, Antigravity CLI, Junie Lite (GPT-6
Luna), Local/BYOK, and one reserved disabled slot. Heavy trio: Freebuff top
current model, Kilo Auto Free, and Antigravity Gemini 4 Hydrogen (pending live
spikes); OpenCode free-roster models, Junie Lite Luna, and Local/BYOK are
support/fallback. There is no ChatGPT slot now; its future plan is in
[CONNECT-CHATGPT.md](CONNECT-CHATGPT.md). Roles are user-configurable because
free rosters and quotas change.

- **Excluded by default:** OmniRush (wrapper ban), consumer Gemini CLI (free
  access ended), Qwen Code (no free tier). They stay in docs, not in the UI.
- **Local/BYOK:** dedicated optional slot plus OpenCode provider config
  (Ollama, llama.cpp, OpenAI-compatible endpoints).

## Evidence gaps to verify in adapter spikes

- Antigravity CLI: install method, login flow, exact terms on wrapper/PTY
  hosting, live free quota behavior in December 2026.
- Junie Lite: whether the free tier continues past 31 Dec 2026; whether the
  CLI accepts the Lite preset in a normal terminal without an API key.
- Kilo: real signed-in free-model availability and data routing notices.
- OpenCode: current free model roster at implementation time;
  OpenAI-compatible local config path; whether the official CLI inside a
  third-party PTY host counts as an OpenCode client for free Zen.
- Freebuff: clarify how enforcement treats a passive third-party PTY host
  with human-started sessions (currently a terms risk); never auto-submit.
- Freebuff: final Terms effective 26 Dec 2026 (this pass cites the 25 Nov
  version); whether paid plans change automation rules (assume no unless
  documented).
- Hermes ACP trial (WB6.7): whether Hermes Agent can drive `opencode acp` or
  `kilo acp` at all in a temp HOME; its ACP client is Copilot-specific today
  and multi-agent ACP orchestration is an open proposal. Test in a temp HOME,
  off by default, non-Freebuff only.
- ChatGPT: eligibility of this local app for SIWC plan scopes; Codex CLI login
  behavior on the user's paid plan. Do not test this until the user says yes;
  see [CONNECT-CHATGPT.md](CONNECT-CHATGPT.md).
