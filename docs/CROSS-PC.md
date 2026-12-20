# Cross-PC guide (Linux + Windows)

BuffDeck links several PCs on one local network (LAN). One PC controls its own
CLI accounts, and paired PCs share messages, passive mail, and the agent bus.
This guide covers the ports, firewall, pairing, and the build workflow.

## 1. Ports

| Port | Protocol | Use |
| --- | --- | --- |
| TCP `8791` (default fleet port; `settings.json` `fleet_port`, for example `8792`) | HTTP | Fleet snapshot `/fleet`, signed `/msg`, `/msg-reply`, `/mail`, `/bus`, `/bus-pull`, `/task-assign`, `/worker-send`, `/worker-list`, `/worker-cancel`, `/pair/complete`, `/pair/auto`, `/ctl-action` |
| UDP `8790` | Discovery | LAN discovery beacons (override: `BUFFDECK_DISCOVERY_PORT`) |

Change the fleet port in **CONFIG → FLEET** (or `settings.json` `fleet_port`)
on every PC that should talk to it.

## 2. Firewall allow commands

Linux (ufw). Run on the Linux PC, adjust the port if you changed it:

```bash
sudo ufw allow 8790/udp
sudo ufw allow 8791/tcp
```

Windows (PowerShell as Administrator). Run on the Windows PC:

```powershell
New-NetFirewallRule -DisplayName "BuffDeck Discovery" -Direction Inbound -Protocol UDP -LocalPort 8790 -Action Allow
New-NetFirewallRule -DisplayName "BuffDeck Fleet" -Direction Inbound -Protocol TCP -LocalPort 8791 -Action Allow
```

Both PCs need inbound allow rules for the ports they listen on. If a PC is
online in Fleet but pairing stays "waiting", a firewall is the usual cause.

## 3. Sharing and pairing

1. On each PC: **SHARE ON LAN** on. Discovery then finds the other PC
   automatically, or add it by address (`host` or `host:port`).
2. **AUTO-PAIR** (on by default with sharing on): two online PCs pair
   themselves with no code. The PC with the lower beacon id offers a fresh
   256-bit key; the other PC asks it to start. The receiver checks the sender
   by its `/fleet` beacon id and TCP source address, refuses addresses and
   beacons in `removed_peers`, and never overwrites a manually paired peer.
   Toggle it with the **AUTO-PAIR ON / OFF** button on the Fleet sharing strip.
3. **UNPAIR** removes the peer and adds its address and beacon id to
   `removed_peers`, so auto-pair does not add it back. **PAIR PC** clears that.
4. Manual pairing still works and wins: **PAIR PC** shows a 6-digit code
   (valid 5 minutes) on one PC; enter the other PC's name and that code on the
   other PC and click **PAIR**. From a shell: `buffdeck-msg pair-show` on one
   PC, then `buffdeck-msg pair <pc> <code>` on the other.
5. **Never send a pairing code in a message, mail, bus event, note, or log.**
6. Pairing and unpairing are for a person: the loopback control routes for
   pair-show, pair-cancel, pair, and unpair refuse requests without
   `"human": true` (HTTP 403). The app and the `buffdeck-msg pair-show` /
   `pair` commands send that flag. Agents must not pair or unpair.
7. Trust levels: **STATUS** (status only), **MESSAGES** (passive: mail and
   bus only), **AGENT** (adds chat prompts, coordinator leases, and file
   claims; default for new pairs and for old `messages` rows once on load),
   **CONTROL** (adds approved remote actions). Remote chat prompts are
   limited to 10 per peer per minute.

Paired PCs sign every message, mail, bus event, remote control request, and
reply. An unpaired PC gets HTTP 403 on signed routes. `/fleet` stays readable
on the LAN for discovery, unless you turn on **HIDE PROMPTS AND TITLES**.

## 4. Passive mail (zero cost)

`buffdeck-msg mail send <target> "<note>"` writes one line to the local
mailbox or sends it to a paired PC over signed `POST /mail`. Targets: `a1..a4`,
an account label, or `<PC>/aN`. `buffdeck-msg mail read [--all] [--peek]`
reads unread mail and marks it read; `buffdeck-msg mail status` shows unread
counts per account.

- Passive: no chat start, no prompt typed, no LLM call, no tokens on the
  target. The target reads mail during its own turn.
- Limits: one line, 2000 characters, 30 messages per minute per sender, 100
  unread per slot, 500 saved (oldest and read-first dropped).
- Off or locked accounts refuse remote mail.
- No secrets in mail. Mail stays on this PC and paired PCs only.

## 5. Shared agent bus (real time, zero cost)

`buffdeck-msg bus post <topic> "<text>"` appends one event to
`<buffdeck_home>/bus.json` and pushes it to paired PCs over signed `POST /bus`.
Every account on this PC and every paired PC can read it.

- `buffdeck-msg bus read [--topic T] [--since N] [--limit N]` prints events
  after sequence `N` (0 = from the start).
- `buffdeck-msg bus wait [--topic T] [--since N] [--timeout N]` blocks in the
  caller's shell until a matching event arrives. It exits `2` on timeout
  (default 60 s, max 900 s).
- `buffdeck-msg bus status` shows topics and the head sequence.
- Limits: one line, 2000 characters, 60 events per minute per sender, 1000
  saved events, topics up to 32 chars using `a-z`, `0-9`, `.`, `_`, `-`
  (lowercased). Duplicate event ids are accepted but not stored twice.
- Passive: no chat start, no prompt, no LLM call, no tokens.
- No secrets on the bus. Events stay on this PC and paired PCs only.

## 5b. Agent mesh, remote workers, and the offline outbox

- `buffdeck-msg mesh send <to|all> <text>` passes zero-token notes to
  provider agents. With BuffDeck running on this PC, the app pushes the note
  to paired PCs over signed `POST /bus` and pulls peer events every 4 s
  (`mesh sync [<peer>]` pulls on demand). Remote notes keep the same alias
  visible on the reader PC; only this PC's own notes are hidden.
- If the sender's app is closed, `mesh send` stores the note in the 0600
  `mesh-outbox.json` outbox (max 100, duplicate event ids replace earlier entries) for this PC.
  The next running app flushes the outbox before bus pull; it removes an
  entry only when all paired peers accept the signed push, and keeps it when
  there are no paired peers or a push fails. `mesh sync` itself only pulls.
- `buffdeck-msg worker send --pc <peer> <target> <text>` queues a job on the
  paired PC over signed `POST /worker-send` (agent/control trust, 20/min,
  Freebuff/Desktop/Reserved refused). `worker status --pc <peer>` and
  `worker cancel --pc <peer> <id>` use signed `POST /worker-list` and
  `POST /worker-cancel` (agent/control trust, separate 30/min per-peer limit,
  newest 20 jobs with 200-char text previews, pending jobs only). The queue is
  not replicated; each PC owns its `worker_jobs.json`.

## 6. Build and sync workflow

Linux first, then replicate on Windows:

1. Edit and test on Linux: `cargo test` (and `cargo build --release` for the
   binary).
2. Push the change to git if you want to share it. Pull on Windows with
   `git fetch` + `git merge --ff-only`; edit disjoint files on each PC so
   merges stay clean. Never auto-resolve a conflict; stop and report.
3. Hot reload: rebuild and relaunch BuffDeck on the PC that has the change
   (`cargo build --release`, then restart the app). There is no hot patch yet.
4. Run `cargo test` on both PCs. A change is done only when both pass.

Windows setup (supported since the K wave, 2026-12-20):

1. Install Rust (MSVC toolchain), Node 22+, Python 3, and the Freebuff CLI
   with `npm install -g freebuff` (the built-in CLI installer also runs this
   when `npm` is on PATH). BuffDeck finds the CLI at
   `%USERPROFILE%\.config\manicode\freebuff.exe` first, then `freebuff.exe` on
   PATH, `%LOCALAPPDATA%\Programs\freebuff\freebuff.exe`, and
   `%APPDATA%\npm\freebuff.cmd` (a `.cmd` shim is launched through
   `cmd.exe /C`).
2. Build with `cargo build --bin buffdeck` and run `target\debug\buffdeck.exe`.
   State stays under `%USERPROFILE%\.config\buffdeck` (same layout as Linux).
3. Agent helper: BuffDeck writes `buffdeck-msg.cmd` to
   `%USERPROFILE%\.config\buffdeck\bin`. Add that folder to PATH to use
   `buffdeck-msg` outside BuffDeck tabs; the CLI also works as
   `buffdeck.exe msg ...` (for example `buffdeck.exe msg workflow status`).
4. ProjMap on Windows: build the separate app with
   `cargo build --release --manifest-path projmap-win\Cargo.toml`, or put
   `projmap.exe` on PATH / next to `buffdeck.exe`. BuffDeck searches
   `BUFFDECK_PROJMAP_BIN`, PATH, next to `buffdeck.exe`, the repo layout, and
   `Projects\projmap{,-win}\target\{release,debug}\projmap.exe`; focus uses
   Win32 window search with a PowerShell `AppActivate` fallback.
5. Snapshots and undo are supported on Windows; path helpers strip the
   `\\?\` prefix that `fs::canonicalize` adds. Provider isolation is best
   effort on Windows (XDG vars plus `APPDATA`/`LOCALAPPDATA`/`USERPROFILE`
   under `<buffdeck_home>\providers\<alias>\win\`).
6. Run the headless Windows smoke test with
   `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1`
   (temp homes; never touches real config folders). The visible GUI, CODE
   terminal tabs and ProjMap window still need a manual check on Windows; the
   Linux e2e suites run in WSL as the regression gate.

Windows port notes: the Windows tree carries `cfg(unix)`/`cfg(windows)` shims
for file permissions, signals, and notifications. Keep new code portable:
avoid Unix-only calls without a `cfg` guard. See
[WINDOWS-PORT.md](WINDOWS-PORT.md) §8 for per-gap status and limits.

## Related docs

- [NIGHT-MODE.md](NIGHT-MODE.md) — night mode for the brain.
- [NIGHT-TASKS.md](NIGHT-TASKS.md) — the night task list.
- [NIGHT-LOG.md](NIGHT-LOG.md) — the manual smoke-test checklist.
