# Account guardrails

BuffDeck keeps a cap on signed-in Freebuff accounts so a free plan is never
over-used, and extra logins stay safe until a paid plan is available.

## Caps

| Plan | CLI accounts signed in | Desktop accounts signed in |
| --- | --- | --- |
| Free (default) | at most 2 | at most 1 |
| Paid with **ALLOW MORE ACCOUNTS** on | up to 4 | up to 2 |

The caps live in `src/account_limits.rs`:

- `FREE_CLI_LIMIT = 2`, `FREE_DESKTOP_LIMIT = 1`
- `PAID_CLI_LIMIT = 4` (the 4 CLI slots), `PAID_DESKTOP_LIMIT = 2`

Even with the **ALLOW MORE ACCOUNTS** setting (`more_accounts`) on, the caps
stay at the free values unless a paid plan is active.

## Held credentials

When more CLI accounts are signed in than the cap allows, BuffDeck signs the
extra accounts out by moving their `credentials.json` into:

```text
<buffdeck-home>/held-accounts/account-N/credentials.json
```

- The folder is `0700` and the file is `0600` (owner only).
- Slot 1 keeps `~/.config/manicode/credentials.json`; slots 2-4 use
  `<buffdeck-home>/profiles/account-N/freebuff/credentials.json`.
- Held accounts are **not logged in**: they have no live credentials file
  until they are restored.
- On the free plan, held logins are never restored automatically.
- With a paid opt-in, held logins move back when the cap allows. Turning the
  paid opt-in off holds the extra logins again.
- A fresh login replaces an old held copy for that slot.

## Any slot can be active (cap is a count, not slot 1–2)

The lock is on how many accounts are signed in at once (2 CLI + 1 desktop on
the free plan), not on which slot numbers. You can use A3 or A4 in place of A1
or A2.

- **CONFIG → CLI ACCOUNTS** lists every slot with one button: **HOLD** signs a
  signed-in slot out and moves its login to held-accounts (mode 0600); **USE**
  restores a held login; **SIGN IN** starts the browser login for that slot.
- When the CLI cap is full, **USE** / **SIGN IN** first holds the lowest
  signed-in slot that has no live chat (`pick_slot_to_hold`), then restores
  the chosen slot's held login if there is one. If every signed-in slot has a
  live chat, it refuses with a clear message.
- The DECK launcher for a held slot shows **USE THIS SLOT** instead of START
  SESSION. A slot with a live chat cannot be held until its chats stop.
- Holding the slot that runs the brain turns the brain off (and ends night
  mode) so no worker points at a signed-out slot.

## Desktop accounts (current state)

- BuffDeck counts distinct signed-in desktop accounts from the Freebuff
  Desktop `state.json` (`desktop_signed_in`, `desktop_signed_in_in`).
- `desktop_accounts_to_hold(limits, signed_in, active, pinned)` picks the
  desktop profiles that must be signed out to stay within the desktop cap.
  It never picks the active profile or a pinned profile. If protected accounts
  alone exceed the cap, the cap is exceeded rather than signing out a
  protected account.
- Today BuffDeck only **shows** the desktop count and cap in CONFIG. It does
  not sign out a desktop account by itself. The helper is ready for the app
  tick to call; until that wiring exists, a second desktop sign-in is not
  blocked or cleared by BuffDeck.

## Turning on the paid plan

A paid plan is active when either is true:

- the environment variable `BUFFDECK_PAID_PLAN` is `1`, `true`, `yes`, or `on`
  (case-insensitive), or
- the marker file `<buffdeck-home>/paid_plan` exists.

Then turn on `more_accounts` (**ALLOW MORE ACCOUNTS** in CONFIG) to raise the
caps to 4 CLI and 2 desktop.

## Rules for automation and the night brain

Automation must never:

- change account login, fleet sharing, pairing, trust, or remote-control
  settings;
- approve remote control requests;
- print, log, copy, or commit credentials, tokens, cookies, or pairing codes;
- edit or delete files inside `held-accounts/`.

These rules match `docs/NIGHT-TASKS.md` and `docs/NIGHT-MODE.md`.
