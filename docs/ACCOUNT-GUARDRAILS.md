# Account guardrails

BuffDeck keeps Freebuff use strictly inside safe limits and never deletes
credentials to make room. Full provider guide:
[USING-PROVIDERS.md](USING-PROVIDERS.md). Core direction:
[CORE-SPEC.md](../CORE-SPEC.md).

## Provider workers (non-Freebuff)

`buffdeck-msg worker send <alias|heavy|support> <text>` is the safe unattended
path for providers other than Freebuff. Freebuff, Desktop, Reserved and
broadcast targets are refused before any process starts or any text is typed;
role targets use `target_for_role(..., false)` so Freebuff is never selected.
Non-Freebuff worker jobs do not require `freebuff_ack` or
`freebuff_automation_ack`, and Freebuff's own automatic paths stay behind both
acks. Jobs are stored per PC in an owner-only queue (`worker_jobs.json`, 0600). A paired PC with agent/control trust can enqueue a job over signed `POST /worker-send` (20/min per peer) or `worker send --pc`, read a bounded queue snapshot over signed `POST /worker-list`, and cancel a pending job over signed `POST /worker-cancel` (both admin routes use a separate 30/min per-peer limit, show at most the newest 20 jobs with 200-char previews, and audit without prompt text). Text is sanitized (one line, control bytes stripped, common secrets redacted) and paced per slot. Away/night/autonomy auto-dispatch and task dispatch route
ready tasks to an idle enabled worker slot through this queue when Freebuff
automation is off or no idle signed-in worker exists; Freebuff tabs stay
blocked unless both acknowledgements are on.

## Hard caps (all plans)

| Provider | Maximum per PC | Notes |
| --- | --- | --- |
| Freebuff CLI | **1** signed-in account | Extra CLI logins are held, never deleted, never auto-restored |
| Freebuff Desktop | **1** signed-in account | Read-only monitor; **2 Desktop accounts are NEVER allowed**; off by default |
| OpenCode | 1 slot | Official CLI in PTY; isolated config folder |
| Kilo Code | 1 slot | Official CLI in PTY; isolated config folder |
| Antigravity CLI | 1 slot | Official CLI in PTY; isolated config folder |
| Junie Lite | 1 slot | Official CLI in PTY; isolated config folder |
| Local / BYOK | 1 slot | User's local command/endpoint; BuffDeck stores no keys |
| Reserved | 0 usable | Disabled future slot |

Total ceiling is 8 slots. The caps live in `src/account_limits/` and
`src/providers/`:

- `FREE_CLI_LIMIT = 1`, `FREE_DESKTOP_LIMIT = 1`
- `limits()` returns 1 CLI + 1 Desktop for every plan; `more_accounts` and
  `paid_plan_active()` no longer raise the limits.
- `MAX_FREEBUFF_CLI = 1`, `MAX_FREEBUFF_DESKTOP = 1`,
  `MAX_FREEBUFF_ACCOUNTS = 2`, `NON_FREEBUFF_SLOT_CAP = 1`.
- `MAX_ENABLED_ACCOUNTS = 1`; default enabled accounts are
  `[true, false, false, false]`.

## CLI + Desktop together

- 1 Freebuff CLI account + 1 Freebuff Desktop account signed in at the same
  time is at the hard cap. On the **same account** it is **fine and shows no
  warning** (user direction 2026-12-21). When the signed-in CLI email and the
  signed-in Desktop email are **different** (`freebuff_identity_warning`,
  trimmed and ASCII case-insensitive), `ACCOUNT_MISMATCH_WARNING` says that a
  different account on each platform is risky: sign in to the same account on
  both, or use one at a time. `freebuff_account_warning_for` no longer depends
  on the preset; only 2 Desktop accounts warn there. The Desktop monitor slot
  is still **off by default**.
- 2 or more distinct Desktop sign-in emails show **CAP EXCEEDED**. BuffDeck
  blocks launch/promotion and tells the user to sign out the extra account in
  Freebuff Desktop. BuffDeck never edits Desktop sign-in files and never signs
  out Desktop automatically.

## Fair-use acknowledgement and automation opt-in

- `freebuff_ack` (default **false**): required before Freebuff launch/sign-in
  and before enabling risky automation. The card shows the fair-use warning
  (one CLI account + one Desktop account only; the same account on Desktop and
  CLI is fine; a different account on each platform is risky; extra free usage
  is unfair, breaks Freebuff's terms, and can suspend the account; a
  third-party terminal host may itself be viewed as a wrapper, so BuffDeck
  stays passive and human-started).
- `freebuff_automation_ack` (default **false**): separate explicit acceptance of
  ban risk. All automatic Freebuff sends (away/night ticks, auto-dispatch,
  prompt queues, Fleet/agent injections) require **both** acks. Without them,
  config sanitization forces `auto_dispatch = false` and runtime guards block
  those paths.
- Turning `freebuff_ack` off clears `freebuff_automation_ack` and
  `auto_dispatch`.

## Held credentials and restore

When more CLI accounts are signed in than the hard cap allows, BuffDeck signs
the extra accounts out by moving their `credentials.json` into:

```text
<buffdeck-home>/held-accounts/account-N/credentials.json
```

- Folder mode `0700`, file mode `0600` (owner only).
- Slot 1 uses `~/.config/manicode/credentials.json`; slots 2–4 use
  `<buffdeck-home>/profiles/account-N/freebuff/credentials.json`.
- Held accounts are **not logged in**; they have no live credentials file
  until restored.
- Held logins are **never restored automatically** now, even with
  `more_accounts` or a paid marker. Only an explicit on-slot flow can restore
  one, and the hard cap still applies (slot 1 only).

## Log out and clear logins

- **HOLD** (CONFIG) signs a signed-in slot out and keeps its login file in
  `held-accounts/account-N/credentials.json`.
- **LOG OUT** (CONFIG, one slot) arms **CONFIRM LOG OUT** on first click; the
  second click deletes both the live and held `credentials.json` for that slot
  and turns the slot off. A slot with a live chat is refused until chats stop.
- **LOG OUT ALL** (CONFIG → LOGIN LIMITS) arms **CONFIRM LOG OUT ALL**; the
  second click removes every CLI slot's live and held credentials. It refuses
  while any account has running chats; on success it resets enabled accounts
  to the defaults and turns the brain and night mode off when needed.

Only the slot `credentials.json` paths are removed; no other files are touched.

## freecode (separate product)

- freecode (`freecode.sh`, by Freecode Inc.) is a separate product with its
  own accounts. **Never compare freecode emails with Freebuff emails.**
- Unified rule (CORE-SPEC.md v2): at most **2 accounts total** (1 logged in +
  1 held) and the **same account on every surface** (Desktop, CLI, web);
  never Desktop account A + CLI account B. BuffDeck only **reads** sign-in
  state: it never signs in, signs out, or edits freecode files.
- Where the sign-in state lives: Desktop
  `~/.freecode/native/desktop/session.json` (Windows wraps the token with
  DPAPI, so the email is often unknown); CLI auth store
  `%LOCALAPPDATA%\freecode\session.json` (Windows) or
  `~/.config/freecode/session.json` (Linux), plus `~/.freecode/native/terminal`;
  profile copies under `profiles/<profile>/session.json`. The freecode website
  keeps no sign-in file on this PC, so web state reads as unknown.
- `src/freecode.rs`: `read_freecode_accounts()` returns per-surface state;
  `accounts_warning(&accounts)` returns a short warning (no emails in the
  text) when one surface has more than one distinct email, or when Desktop
  and CLI use different emails. Equal emails (trimmed, ASCII
  case-insensitive) or unknown emails show no warning.
- Shown in CONFIG → PROVIDERS & FAIR USE at the bottom: **FREECODE · ACCOUNT
  STATE** block with desktop / CLI / web lines, the rule note, and a rose
  warning row when needed. `buffdeck-msg freecode status [--json]` adds the
  same `accounts` object, `account_warning`, and `desktop:` / `cli:` / `web:`
  lines.
- **freecode automatic sends + handoff (CORE-9):** the official interactive
  `freecode` CLI runs in a WORKBENCH terminal tab (virtual slot outside the
  fixed 8 slots) with the **real freecode account and data** — no isolated
  config folder, so the same account rule applies as Desktop. BuffDeck only
  types into the official CLI in a real PTY: no wrapper, no API proxy, no
  extra flags. `buffdeck-msg worker send freecode <text>` (and phone `send
  freecode`, `task dispatch --to freecode`) auto-launches the CLI, waits for
  its prompt, then types the text and Enter; away/night auto-dispatch never
  picks freecode. Handoffs with `--to freecode` get **Use in freecode**,
  which types the text into the freecode terminal **without Enter**; the
  human checks it and presses Enter. Check freecode's terms and
  session-licensing setting before sending sensitive code. A worker job types
  into the same freecode prompt line, so do not queue one while an unsent
  handoff text is in the freecode composer. Freebuff tabs stay human-started.
  `BUFFDECK_FREECODE_BIN` overrides the CLI binary (tests and custom
  installs); the Desktop Electron binary is never used as the CLI.
- **CLI sign-in:** the interactive CLI keeps its own sign-in after
  `freecode login` (it prints a device link
  `https://freecode.sh/activate?user_code=...`; approve it in the browser
  with the same freecode account as Desktop). BuffDeck never runs
  `freecode login`, never opens the link and never approves it; it only reads
  the state (`cli: signed in`, `~/.freecode/native/terminal/session.json`).
  Real check 2026-12-21: without sign-in the CLI exited after Enter and made
  no session; after sign-in, `worker send freecode` reached the real CLI and
  it answered `OK` in a new session.

## Night mode and unattended work

- Night mode ends by itself after **6 hours** (`NIGHT_MAX_MS`), when the brain
  is disabled, when the user clicks the chip, or when the brain chat ends.
- Night/away automation for Freebuff requires both acknowledgements and is off
  by default. Freebuff still needs a person present; there is no local
  unattended trigger and no exception. A free Buffy schedule can run at most
  once every 15 minutes. A free scheduled worker with the OpenCode model
  answered job 0009 (answer 64 at 23:22:41 on 2026-12-27) with nobody logged
  in. For unattended work, use non-Freebuff providers
  (OpenCode/Kilo/Antigravity/Junie/Local) where their own terms allow it.
- Night mode never approves remote control and never changes account, fleet,
  pairing, or trust settings.
