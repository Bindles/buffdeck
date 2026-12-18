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

## Log out and clear logins

BuffDeck has three different account actions. They are intentionally separate:

- **HOLD** (CONFIG) signs a signed-in slot out but keeps its login file in
  `held-accounts/account-N/credentials.json` so **USE** / **USE THIS SLOT**
  can swap it back later.
- **LOG OUT** (CONFIG, one slot) first click arms **CONFIRM LOG OUT**; the
  second click deletes both the live `credentials.json` and the held
  `credentials.json` for that slot, then turns the slot off. Logged-in and
  held slots both show it. A slot with a live chat is refused until its chats
  stop. If the slot runs the brain, the brain turns off (and night mode stops
  when it depends on that brain).
- **LOG OUT ALL** (CONFIG → LOGIN LIMITS) first click arms **CONFIRM LOG OUT
  ALL**; the second click removes every CLI slot's live and held
  `credentials.json`. It refuses while any account has running chats. On
  success it resets enabled slots to the defaults (slots 1–2 on, slots 3–4
  off), clears the lock, and turns the brain and night mode off when they were
  active.

Only the two `credentials.json` paths for a slot are removed (the slot's
profile folder, chats, and settings stay). The DECK launcher also shows
**LOG OUT** / **CONFIRM LOG OUT** for logged-in or held slots that are not
running. Desktop sign-ins are not touched by any of these actions.

## Any slot can be active (cap is a count, not slot 1–2)

The lock is on how many accounts are signed in at once (2 CLI + 1 desktop on
the free plan), not on which slot numbers. You can use A3 or A4 in place of A1
or A2.

- Accounts 1 and 2 are **on** by default; accounts 3 and 4 are **off**
  (opt-in). At most 2 accounts can be on at once (`MAX_ENABLED_ACCOUNTS`).
- **CONFIG → CLI ENGINE & ACCOUNTS** lists every slot. An on slot has
  **HOLD** (signed in), **USE** / **SIGN IN** (not signed in), **LOCK** /
  **UNLOCK**, **TURN OFF**, and **LOG OUT** (signed in or held). An off slot
  has **TURN ON** and, when it has a held login, **LOG OUT**.
- **HOLD** signs a signed-in slot out, moves its login to held-accounts (mode
  0600), and turns the slot off. **LOG OUT** signs out and deletes the saved
  login, live and held (see [Log out and clear logins](#log-out-and-clear-logins)).
  **USE** / **SIGN IN** turns the slot on; when 2 accounts are already on, it
  first holds the lowest on slot that has no live chat (`pick_slot_to_hold`),
  then restores the chosen slot's held login if there is one. If every on slot
  has a live chat, it refuses with a clear message.
- **TURN ON** makes room the same way: it turns off the lowest on account with
  no live chat. **TURN OFF** holds that slot's login.
- **LOCK** keeps an on account from starting, getting messages, or being
  picked by the brain until you **UNLOCK** it. A locked slot cannot be used
  with USE / SIGN IN.
- The DECK launcher for a held slot shows **USE THIS SLOT** and **LOG OUT**.
  Logged-in launchers show **LOG OUT** (two clicks). A slot with a live chat
  cannot be held or logged out until its chats stop.
- Holding, turning off, or logging out the slot that runs the brain turns the
  brain off (and ends night mode when it depends on that brain) so no worker
  points at a signed-out slot.

## Desktop accounts

- BuffDeck counts distinct signed-in desktop accounts from the Freebuff
  Desktop `state.json` (`desktop_signed_in`, `desktop_signed_in_in`).
- `desktop_accounts_to_hold(limits, signed_in, active, pinned)` picks the
  desktop profiles that must be signed out to stay within the desktop cap.
  It never picks the active profile or a pinned profile. If protected accounts
  alone exceed the cap, the cap is exceeded rather than signing out a
  protected account.
- BuffDeck does not sign out desktop accounts by itself: the desktop app owns
  its sign-in state and would overwrite a change made while it runs. CONFIG →
  LOGIN LIMITS lists the signed-in desktop account emails and shows the count
  against the limit. Sign out extra accounts in Freebuff Desktop (Settings →
  Account). BuffDeck never reads tokens or changes desktop sign-in files.

## Turning on the paid plan

A paid plan is active when either is true:

- the environment variable `BUFFDECK_PAID_PLAN` is `1`, `true`, `yes`, or `on`
  (case-insensitive), or
- the marker file `<buffdeck-home>/paid_plan` exists.

Then turn on `more_accounts` (**ALLOW MORE ACCOUNTS** in CONFIG) to raise the
caps to 4 CLI and 2 desktop.

## Rules for automation and the night brain

Automation and the night brain must never:

- change account login, fleet sharing, pairing, trust, or remote-control
  settings;
- call LOG OUT, LOG OUT ALL, HOLD, or USE/SIGN IN actions;
- approve remote control requests;
- print, log, copy, or commit credentials, tokens, cookies, or pairing codes;
- edit or delete files inside `held-accounts/`.

Only the user's manual clicks on BuffDeck's account buttons change logins or
remove held credentials. These rules match `docs/NIGHT-TASKS.md` and
`docs/NIGHT-MODE.md`.
