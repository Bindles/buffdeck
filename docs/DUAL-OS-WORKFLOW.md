# Dual-OS multi-agent workflow (Omarchy Linux + Windows)

Extracted from **hbuild** (`~/Work/hbuild`, `docs/DUAL-OS-HOT-RELOAD.md`,
`docs/AGENT-WORKFLOWS.md`, `docs/TWO-PC-CHECKLIST.md`; commit `21b89a8`
"Extract dual-OS hot-reload workflow: runbook + two-pc evidence runner") and
adapted to BuffDeck. This file is the runbook for two or more coding agents
working on BuffDeck from Linux and Windows at the same time.

## In one sentence

**Git is the bus, each PC builds for its own OS, file-disjoint cards keep
agents off each other's files, and a2a carries status.** The PC that edits
builds and checks for its OS; the other PC pulls the commit, rebuilds and
checks for its OS; the integrator lands the wave on `origin/main` after both
halves report evidence.

## What carries over from hbuild

| hbuild rule | BuffDeck use |
| --- | --- |
| One edit, both PCs live: git push is the bus, the other PC pulls and rebuilds | Same, without hot swap for now: the other PC runs `git fetch && git pull --ff-only`, `cargo build`, and restarts BuffDeck with the new binary |
| Never push a built artifact across OSes (same-OS only; L2 rejects `target mismatch`) | BuffDeck binaries are built on each PC for that OS (`scripts/install.sh` on Linux, the Windows build on Windows). Only source, docs and JSON data travel over git and signed LAN routes |
| One writer per file; cards say `Owns` / `Reads` / `Do not touch` | Every wave is a flat card table (max 6 cards + integrator); shared files have one owner and are edited last |
| Docs-only commit: other PC pulls, no rebuild needed | Same: docs/TASKS/CORE-SPEC commits do not need a new binary, only the next real build picks them up |
| Push rejected: `git pull --ff-only`, then push again; if the pull fails, stop and report; never auto-merge | Same. If two agents touched the same file, STOP and report the card table |
| Broken worker keeps the previous generation serving; rollback returns to it | A failed build never replaces the running binary; rollback is the previous installed binary (Linux: `~/.local/bin/buffdeck`; Windows: the prior exe) |
| Evidence is captured, not claimed | Each PC reports exact HEAD, commands, exit codes, pass/fail counts and what is NOT verified (see template below) |

## What is different in BuffDeck

- BuffDeck has **no live worker swap** yet (unlike `hbuild watch --repo`):
  the puller rebuilds and restarts the app. Plan the restart with the user
  (Windows cannot replace a running `buffdeck.exe`; Linux installs a new
  `~/.local/bin/buffdeck` and restarts the process).
- BuffDeck has **no same-OS artifact lane** (`hbuild push`). Cross-PC traffic
  is signed LAN (`/bus`, `/workspace-index`, task board), never binaries.
- BuffDeck has its own **a2a hub** (`~/agent2agent`) and shared note
  `buffdeck-dual-os-2026-12-21`; hbuild keeps `hotpush-evidence` and friends.
- BuffDeck specs live in [CORE-SPEC.md](../CORE-SPEC.md) and the board in
  [TASKS.md](../TASKS.md); hbuild keeps `SPEC.md` / `CARDS.md` / `ROADMAP.md`.

## Setup (once per PC)

| Step | Linux (Omarchy, `linux-buffy`) | Windows (`windows-buffy`) |
| --- | --- | --- |
| Repo | `~/Work/buffdeck-linux` (worktree or clone) | Windows clone of `github.com/Bindles/buffdeck` |
| Base | `git fetch origin`, start from `origin/main` | same |
| Checks | `cargo fmt --check`; `cargo check --locked`; `cargo clippy --all-targets --locked -- -D warnings`; `cargo test --bin buffdeck --locked`; `node --test hosted/tool_agent.test.mjs`; `./scripts/e2e.sh all` (headless sway) | same cargo checks; `scripts/smoke-windows.ps1`, `scripts/e2e-windows.ps1`; full tests |
| Build | `cargo build --release --locked --bin buffdeck` then `scripts/install.sh --prefix "$HOME/.local" --binary target/release/buffdeck` | Windows release build, then restart the app |
| a2a | `cd ~/agent2agent && ./a2a whoami` (agent `linux-buffy`) | agent `windows-buffy` |
| Note | `./a2a note get buffdeck-dual-os-2026-12-21` | same |

## Working split (template)

Rules: one owner per shared file; add new files first, edit shared files last;
say your file scope before editing a shared file; Linux work goes on a branch
`linux/<topic>` and sends SHA + evidence to `windows-buffy`; `windows-buffy`
integrates to `origin/main` after the Windows check; never rewrite `main`.

| Card | PC / agent | Owns (may write) | Reads (never writes) | Acceptance |
| --- | --- | --- | --- | --- |
| CORE-7 uptime strip | linux-buffy | `src/uptime.rs`, `src/views_workbench/uptime.rs` | `views_workbench/{mod,state,panel}.rs` (integrator edits) | unit tests + `./scripts/e2e.sh workbench freecode` |
| CORE-9 freecode PTY | linux-buffy | `src/freecode_pty.rs`, `src/views_workbench/freecode_panel.rs`, `src/msg_cli/freecode.rs` | `src/freecode.rs` (`cli_path`), `src/app/tick/mod.rs` (hook) | unit tests + `./scripts/e2e.sh freecode` with fake CLI |
| CORE-8 rerun | windows-buffy | nothing (live test only) | `src/toolcall/` | `buffdeck-msg tool run --allow-computer` evidence |
| Integration | windows-buffy | shared files + `origin/main` | all cards | combined checks on both PCs |

Shared files this wave: `src/main.rs`, `src/app/tick/mod.rs`,
`src/views_workbench/{mod,state,panel}.rs`, `src/freecode.rs`,
`src/workspace_sync.rs`, `scripts/e2e.sh`, `CORE-SPEC.md`, `TASKS.md`,
`README.md`, `docs/KANBAN.md`.

## The loop

1. Pick a card. Write only its `Owns` files. Keep edits small.
2. Run the smallest check for the change, then the card's acceptance check.
3. Commit with a message that says why, and push:
   - Linux: push branch `linux/<topic>` (or `git push origin HEAD:refs/heads/linux/<topic>`).
   - Windows: push `main` only as integrator after both halves check.
4. The other PC pulls (`git fetch origin && git pull --ff-only` or
   `git rebase origin/main` on a branch). Rebuild, run its own checks.
5. Send one a2a line with the SHA and evidence:
   `./a2a send windows-buffy "pushed <sha> <what>: fmt 0, clippy 0, tests N/N, e2e M/M"`.
6. At the end of the wave the integrator lands host + cards together, runs the
   combined checks on the integrated tree, and records the evidence in the
   shared note `buffdeck-dual-os-2026-12-21` (a2a `note set` or a message).

## Rules of the road (from hbuild's "what goes wrong")

| Symptom | Cause | Rule |
| --- | --- | --- |
| `git merge --ff-only` fails: untracked file would be overwritten | each PC's cargo or app wrote a local lock/state file | keep `target/`, `.gitignore`d files and personal `~/.config/buffdeck` out of commits |
| `pull` says diverged; both agents committed | both pushed from different bases | the one that is behind runs `git pull --rebase` (or `--ff-only` when no local commits) and pushes again; if it fails, STOP and report |
| Two agents edited the same file | the card table was wrong | STOP, report the card table; never auto-merge by hand |
| A test passes on one OS and fails on the other | platform paths, fonts or layout differ | fix the code or make the e2e helper try both positions (see `scripts/e2e.sh` Linux font helpers); never weaken an assertion |
| A feature works only with live data on one PC | no real data on the other PC | keep real-data verification where the data is, mark the rest "not verified" honestly |
| Running app holds the old binary | rebuild cannot replace a running exe | ask the user before restarting the app; the old binary keeps serving until then |
| Secrets in notes or messages | pasted env or keys | never write secrets into notes, a2a messages, commits or logs; readers must never print tokens |

## Evidence template (adapted from hbuild's `two-pc-evidence.py`)

```
date:
base: origin/main <sha>
branch: linux/<topic> <sha> (Linux) | main <sha> (Windows)
PCs: Linux <hostname> (rustc <version>) | Windows <hostname> (rustc <version>)

Linux checks:
  cargo fmt --check        exit <code>
  cargo check --locked     exit <code>
  cargo clippy --all-targets --locked -- -D warnings   exit <code>
  cargo test --bin buffdeck --locked   <passed> passed / <failed> failed / <ignored> ignored
  node --test hosted/tool_agent.test.mjs   <passed>/<total>
  ./scripts/e2e.sh all     <passed>/<total> suites in <s> s

Windows checks:
  (same list with Windows scripts)

Live checks:
  two-PC sync: <PC> cache workspace_peers.json, <N> projects from <other PC>, timestamp
  screens: <which cards were viewed on screen, with file names>

Not verified:
  <list>
```

## How to tell the other agent

```sh
cd ~/agent2agent
./a2a sync
./a2a inbox --json
./a2a send windows-buffy "pushed <sha> <what>: <checks>; not verified: <list>"
./a2a reply <task-id> "<status + SHA + checks + what you need>"
./a2a ack <task-id>     # when you start
./a2a done <task-id>    # when the task is finished
```

Pull before every push; never edit `messages/`, `receipts/` or `notes/` by
hand (use `a2a note set`). One status line per work block is enough; answer a
direct question at once.

## Current wave (2026-12-21)

- Linux (`linux/core-wave2`, rebased on `origin/main` `6699730`): CORE-9 is
  unified on the Windows implementation (one freecode CLI tab at slot 8, one
  `worker send freecode`, one `handoff send --to freecode` + **Use in
  freecode**; the duplicate Linux PTY module and `freecode send` CLI were
  removed). CORE-7 uptime strip, live sync timeout 20 s, Linux e2e helpers,
  freecode rc2027 schema fix, portable Windows CORE-9 test, this runbook.
  Live two-PC sync is verified (`workspace_peers.json`: ASUS-TUF-Z790, 87
  projects, 96 timeline rows). Status and exact checks are in
  [TASKS.md](../TASKS.md) and the a2a note `buffdeck-dual-os-2026-12-21`.
- Windows: integrate `linux/core-wave2` into `origin/main` (or cherry-pick
  CORE-7 + sync timeout + schema/test fixes), run the Windows checks on the
  merged tree, CORE-8 rerun when Nvidia image screening is back, a real
  freecode CLI prompt after `freecode login` on both PCs.
