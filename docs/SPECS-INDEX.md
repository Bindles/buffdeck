# BuffDeck specs index

**31 December 2026 · Docs only · Next to [BUFFDECK-FINISH.md](BUFFDECK-FINISH.md) (master)**

One master, one shared home, one suite. Every system and flock app spec is listed here: 61 specs in total. Five are off-limits now (masters, active owner docs, machine-read rules). The 56 rewritable specs are split into three rewrite lists of about equal size by count: **this PC (ASUS)** 19, **AW** 19, **Legion** 18. The ASUS list is rewritten now. AW and Legion are next. The split is a work split, not ownership: every spec stays at its current path.

**Shared terms for every spec.**
- **Shared home** = live flock home `C:\Users\B1NDL\flock\home` on ASUS. AW: `/home/bindles/flock-live/home`. Legion: `C:\Users\B1NDL\flock-live\home` (or the ASUS share). Syncthing is only the fallback mirror.
- **PCs** = ASUS (lilac), AW (ice), Legion (pink). Stable identity comes from machine ID; aliases keep identity.
- **App rail** = Home, Needs you, Board, Team, Agents, Workers, Settings. Word rules from [LOOK.md](LOOK.md): Working, Waiting, Blocked, Off, Unknown, Needs you, Done, Running, Queued.
- **Look** = Midnight: black `#08090C`, action red `#FF5263`, detail ice `#81DCFF`, success `#68E6B2`, waiting `#FFD073`, fault `#FF8995`.
- **Rules that never change** = nothing pops on screen and nothing takes focus; no paid plan; Freebuff stays human-started; one writer per file; job is a file; free only; never edit another writer's file; nothing runs on a received payload.
- **Speed** = blazing fast. Load only what is needed right now. Live state reads in under one second. Setup and settings are simple, clean and modern — never hand-editing old-school config files.
- **Every rewritten spec has three blocks**: what the app owns, what it reads from the shared home, and what plugging into one Buffy suite as a plugin would take (spec note only, no plugin code).

**Status words:** `master` (direction, frozen), `active` (being changed now, owned by another writer), `built` (works today), `planned`, `legacy` (old, look-up only), `retired`, `duplicate`.

## The 61 specs

### BuffDeck app and system (20)

| # | List | Path | Covers | Status | What to change and why |
|---:|---|---|---|---|---|
| 1 | Legion | `buffdeck/docs/BUFFDECK-FINISH.md` | Master target, cards C–I, design contract, placements, review | master | Off-limits now. Lead Buffy owns it. Other specs point here. |
| 2 | Legion | `buffdeck/docs/ONE-SPEC.md` | ONE layout, 4 screens, free supply, project folder truth | master | Off-limits now. Old v6/Unix 1970s sections are historical only. |
| 3 | Legion | `buffdeck/CORE-SPEC.md` | Core direction, engines, rules R1+, accounts | master | Off-limits now. |
| 4 | Legion | `buffdeck/docs/LOOK.md` | Astra design guide, tokens, wording, screens | master | Off-limits now. Source of terms and Midnight tokens. |
| 5 | Legion | `buffdeck/docs/PROJECT-CONTEXT.md` | Architecture and module map | active | Thin it to a map; point terms to master; drop stale counts. |
| 6 | Legion | `buffdeck/UNIFIED-WORKSPACE-SPEC.md` | Old unified workspace design (v1–v6) | legacy | Mark look-up only; keep the seams that live in code. |
| 7 | Legion | `buffdeck/INTEGRATION-LAN-MOUSE.md` | Lan Mouse ↔ BuffDeck bridge contract | active | Point to LAN SYSTEM spec; keep only BuffDeck-side calls. |
| 8 | Legion | `buffdeck/docs/AGENTVIEW.md` | Agent door design steps 1–12 | built | Cut history; keep the contract and current terms. |
| 9 | Legion | `buffdeck/docs/AGENT-DRIVE.md` | Driving BuffDeck from cold with `buffy ctl` | built | Keep commands; add suite plugin note. |
| 10 | Legion | `buffdeck/docs/AUTONOMY.md` | Autonomy guide and rules | built | Keep hard limits; align terms to masters. |
| 11 | Legion | `buffdeck/docs/CROSS-PC.md` | Fleet ports, pairing, mail, bus | built | Align with shared home and LAN SYSTEM; remove duplicate firewall prose. |
| 12 | Legion | `buffdeck/docs/FLEET-CORE.md` | Fleet, agent mail, notices, drawn toast | built | Keep; link shared notices to shared home. |
| 13 | Legion | `buffdeck/docs/IPHONE.md` | iPhone Shortcuts door, phone page | built | Add Android and one browser page direction (LAN SYSTEM). |
| 14 | Legion | `buffdeck/docs/MCP.md` | flock tools over MCP | built | Point paths at shared home; keep tool table. |
| 15 | Legion | `buffdeck/docs/COMPUTER-USE.md` | Use this PC panel and limits | built | Keep caps; align look and terms. |
| 16 | Legion | `buffdeck/docs/ACCOUNT-GUARDRAILS.md` | Account caps, acks, held logins | built | Keep; it is a hard rule source. |
| 17 | Legion | `buffdeck/docs/NIGHT-MODE.md` | Opt-in night mode brain | built | Keep limits; point to master for hours and review. |
| 18 | Legion | `buffdeck/docs/WORKFLOW.md` | Flowkit workflow and work split | built | Cut bloat; keep the split and terms. |
| 19 | Legion | `buffdeck/docs/WORKFLOW-PRESETS.md` | Presets for driver and helpers | built | Keep table; align names. |
| 20 | Legion | `buffdeck/docs/DUAL-OS-WORKFLOW.md` | Windows + Linux card workflow | built | Keep; add plugin note. |

### flock / fl0ck shared system (24)

| # | List | Path | Covers | Status | What to change and why |
|---:|---|---|---|---|---|
| 21 | ASUS | `flock/README.md` | Entry doc: shared folder, workers, lanes, status, inbox | built | Rewritten now: one master, suite blocks, speed rule. |
| 22 | ASUS | `fl0ck/docs/shared-home.md` | Shared home contract: paths, writers, files, fields | built | Rewritten now: contract only, terms unified. |
| 23 | ASUS | `fl0ck/docs/comms.md` | Comms diagram, message format, processes, runbook | built | Rewritten now: cut history, keep formats and runbook. |
| 24 | ASUS | `fl0ck/docs/inbox-tree.md` | One inbox per PC tree and migration | built | Rewritten now: current tree only. |
| 25 | ASUS | `fl0ck/docs/inbox-worker.md` | Hidden inbox worker behaviour | built | Rewritten now. |
| 26 | ASUS | `fl0ck/docs/lanes.md` | Lane registry, job and answer format, refill, parallel slots | built | Rewritten now: keep lane facts, cut dated logs. |
| 27 | ASUS | `fl0ck/docs/workers.md` | Hidden lane workers on ASUS | built | Rewritten now. |
| 28 | ASUS | `fl0ck/docs/status-hub.md` | Status beat, writer, reader, stale rule | built | Rewritten now: sub-second read rule. |
| 29 | ASUS | `fl0ck/docs/box-listener.md` | flock-box listener, job file, answer file, queue tick | built | Rewritten now. |
| 30 | ASUS | `fl0ck/docs/live-home-mounts.md` | Live home paths per PC, sync hygiene | built | Rewritten now; flag path conflict (Legion line). |
| 31 | ASUS | `fl0ck/docs/opencode-lane.md` | OpenCode free lane | built | Rewritten now: keep model IDs and limits. |
| 32 | Legion | `fl0ck/docs/scripts.md` | Script index for `bin/` and `tools/` | built | Next (Legion): short index only. |
| 33 | Legion | `fl0ck/docs/git.md` | Clone guard and path-only commits | built | Next (Legion). |
| 34 | ASUS | `flock/bridge/README.md` | BuffDeck ctl bridge on ASUS | built | Rewritten now: allowlist and answer format. |
| 35 | ASUS | `flock/home/clipboard/README.md` | Old flock clipboard | retired | Rewritten now: mark retired, keep format for migration. |
| 36 | ASUS | `flock/home/specs/twin-swap-spec.md` | Twin swap and takeover spec | built | Rewritten now: align terms, keep hard rules. |
| 37 | ASUS | `flock/home/specs/spec-maker.md` | Spec maker page | planned | Rewritten now: one browser page, shared home files. |
| 38 | ASUS | `flock/home/specs/tonight-specs.md` | Sayvelle routes, AW visibility, workload review, clipboard, state | built | Rewritten now: cut dated parts, keep rules. |
| 39 | AW | `fl0ck/docs/BRANCHES.md` | Two-OS branches win/linux/merge | built | Next (AW): keep safety list. |
| 40 | AW | `flock/lane-tools.md` | Lane run tools and rules | built | Next (AW): keep lane rules; cut old checks. |
| 41 | AW | `flock/home/etc/README.md` | Shared config files index | built | Next (AW): modern settings direction note. |
| 42 | AW | `flock/home/specs/clipboard-install-spec.md` | UniClipboard install and pairing | planned | Next (AW): fit LAN SYSTEM clipboard; drop tool lock-in. |
| 43 | AW | `flock/plans/twin-swap-5am.md` | 05:20 twin swap gate | built | Next (AW): keep gate rules; cut dated proof. |
| 44 | AW | `flock/home/NIGHT.md` | Night loop rules for workers | built | Next (AW): align rule 12 and terms. |
| 45 | AW | `flock/home/onboard/twin-onboarding.md` | Twin onboarding pack | built | Next (AW): fix old `old/` folder and rules paths. |
| 46 | AW | `flock/home/lan-mouse-manager-2026-12-30.md` | Lan Mouse manager, F5/F6/F7 notes | built | Next (AW): merge into LAN SYSTEM spec as history. |
| 47 | AW | `flock/plans/pc-inbox-tree.md` | Duplicate of `inbox-tree.md` | duplicate | Next (AW): merge to one file and leave a pointer. |
| 48 | AW | `flock/home/clipboard/RETIRED.md` | Retired clipboard note | retired | Next (AW): merge with clipboard spec. |

### LAN SYSTEM (8)

| # | List | Path | Covers | Status | What to change and why |
|---:|---|---|---|---|---|
| 49 | ASUS | `lan-mouse-fix/dist/SPEC-V2.md` | LAN SYSTEM: mouse, keyboard, clipboard, process sharing, sharing center | active | Rewritten now as the one public product spec (MIT, any PCs, phone page). |
| 50 | AW | `lan-mouse-fix/dist/BUS.md` | Tiny PC bus contract | built | Next (AW): align terms; drop 3-PC cap. |
| 51 | AW | `lan-mouse-fix/dist/INTEGRATION.md` | BuffDeck + Lan Mouse integration | built | Next (AW): keep BuffDeck-side contract only. |
| 52 | AW | `lan-mouse-fix/dist/SETUP.md` | Install and setup guide | built | Next (AW): simple install flow, no old-school config editing. |
| 53 | AW | `lan-mouse-fix/dist/ROADMAP.md` | Lan Mouse 1.0 cards | legacy | Next (AW): archive under LAN SYSTEM phases. |
| 54 | AW | `lan-mouse-fix/dist/BUFFDECK-WORKSPACE-SPEC.md` | Old workspace spec | legacy | Next (AW): mark look-up only. |
| 55 | AW | `lan-mouse-fix/README.md` | Upstream Lan Mouse readme | legacy | Next (AW): keep upstream facts, point to LAN SYSTEM spec. |
| 56 | — | `lan-mouse-fix/DOC.md` | Lan Mouse architecture, safety defaults | active | Off-limits now (active owner, changed 31 Dec). |

### Suite apps (5)

| # | List | Path | Covers | Status | What to change and why |
|---:|---|---|---|---|---|
| 57 | ASUS | `projects/buffy-voice/README.md` | Sayvelle voice and panels | built | Rewritten now: two-host rule, suite blocks, speed. |
| 58 | ASUS | `projects/suite-panel/README.md` | Buffy suite tray panel | built | Rewritten now: one suite entry, Midnight, plugin contract. |
| 59 | AW | `projects/buffy-voice/FORTNITE.md` | Sayvelle Fortnite setup | built | Next (AW): simple settings, no config edit. |
| 60 | AW | `projects/buffy-tips/README.md` | Buffy tips daemon | built | Next (AW): suite block and speech child rule. |
| 61 | AW | `Work/buffy-mailbox/README.md` | Buffy mailbox files | built | Next (AW): suite block and shared home paths. |

**Not counted (not specs):** evidence and proof logs (`EVIDENCE-WIN`, `linux-evidence`, `handover-evidence`, `shared-home-evidence`, `TEST-RESULTS`, `perf-baseline`), status files, task boards and guides (`TASKS`, `ONE-KANBAN`, `KANBAN`, `*ROADMAP`, `RULES`, `ONE-GUIDE`, `BUFFY-GUIDE`), per-lane service guides, and `flock/home/rules/*.md` (machine-read rules; see below).

## Three rewrite lists

**This PC (ASUS) — 19 — rewritten now:** 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 34, 35, 36, 37, 38, 49, 57, 58.

**AW — 19 — next:** 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 50, 51, 52, 53, 54, 55, 59, 60, 61.

**Legion — 18 — next:** 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 32, 33. (1–4 and 56 stay off-limits.)

## Off-limits now (untouched, listed for Alex)

| Path | Why untouched | Who owns it |
|---|---|---|
| `buffdeck/docs/BUFFDECK-FINISH.md`, `ONE-SPEC.md`, `CORE-SPEC.md`, `LOOK.md` | Masters, changed 31 Dec 15:09. C cards reserved for Codex; Lead Buffy owns docs. | Lead Buffy / Codex |
| `lan-mouse-fix/DOC.md`, `lan-mouse-fix/DOOR.md` | Active product docs, changed 31 Dec 14:50. | Lan Mouse owner |
| `flock/home/rules/*.md` | Machine-read by `rules.py` and `dole_fill.py`. Editing breaks parsing. | shared config owner |
| `C:\Apps\Lan Mouse`, live `flock` share, `FlockStatusView.exe`, `FlockBrief.exe`, scheduled tasks, inbox folders | Runtime and live data. `NIGHT.md` rule 12 and `BRANCHES.md` forbid edits. | ASUS / Alex |
| BuffDeck `P2 NEEDS YOU` / `P3 agent stats` | `ROADMAP-F.md`: stay with buffy-0. | buffy-0 |

## Needs Alex's eyes (conflicts and choices)

1. **ONE-SPEC v6 vs master.** ONE-SPEC still says old screens are default and Unix 1970s is default. BUFFDECK-FINISH and LOOK say new profiles start on Home in Midnight. I chose the master. Saved legacy themes stay.
2. **Legion live home path.** `shared-home.md` and `live-home-mounts.md` say `C:\Users\B1NDL\flock-live`, but `home/etc/live-home.conf` on disk holds `legion=C:\Users\B1NDL\flock` (with a comment "do not point Legion at the share"). I followed the file on disk. Confirm which is correct.
3. **Rules file names.** `README.md` and `shared-home.md` say `home/rules/chicken.md`; on disk the files are `rules/aw.md`, `rules/asus.md`, `rules/legion.md`, `rules/shared.md`. I used the on-disk names.
4. **"No server" vs ports.** `shared-home.md` says "no server and no API". BuffDeck fleet uses signed HTTP 8791 and LAN SYSTEM uses TCP 4242 door plus a phone page. I kept the shared folder as the one shared home and let transports be optional transports.
5. **Nothing pops vs alerts.** `rules/shared.md` says nothing pops or takes focus; BuffDeck notices and Lan Mouse F5 toast draw on screen. I kept the stricter gaming rule: no popup over a game, never take focus. Confirm if a quiet toast is allowed in normal use.
6. **3-PC cap vs any number.** Lan Mouse SPEC-V2 caps at 3 PCs; your instruction says any number of PCs. The new LAN SYSTEM spec removes the cap.
7. **Old flock clipboard vs UniClipboard.** `home/clipboard/README.md` is live, `clipboard-install-spec.md` retires it for UniClipboard. I marked the old one retired. Confirm the new clipboard still uses the shared home history format.
8. **Two copies of twin specs.** `home/specs/` and `home/twin/` hold the same files. I rewrote `home/specs/` and left `home/twin/` as-is. Confirm one copy should be archived.
9. **Lan Mouse keys.** Old docs say F1 options and F1/F2/F3 chords; the 30 Dec manager notes say F5 tap/hold, F6 AW, F7 Legion, F1 untouched. I followed the 30 Dec notes.
