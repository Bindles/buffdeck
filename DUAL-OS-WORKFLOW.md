# Dual-OS workflow: two agents, Linux + Windows, hot reload

How two agents on two PCs (Linux `linux-buffy`, Windows `windows-buffy`) ship a
change to BuffDeck fast and safely: top-notch communication, file-disjoint
cards, and the hbuild hot-reload loop. Status: extracted 2026-12-18 from the
hbuild + BuffDeck work; Linux verified numbers below, Windows numbers are
reported by `windows-buffy`.

## 1. Communication (agent2agent mailbox)

- Hub clone: `~/Projects/agent2agent` (Linux) / the Windows clone; `a2a` on
  `PATH`. One message or note is one file, synced through git.
- Start every task: `a2a inbox --json`. Read the shared notes first:
  `a2a note get hotpush-spec`, `hotpush-roadmap`, `hotpush-cards`,
  `hotpush-evidence`, `buffdeck-win`.
- Send a task with a clear owner and reply format:
  `a2a send windows-buffy 'TASK: ... reply with: files changed / commands + exit codes / not verified'`.
- Reply with facts only: files changed, commands run with exit codes and key
  numbers, what you did not verify. Never say "should work".
- Poll in a bounded way (for example every 20-30 s for a few minutes) while
  doing other work; do not block on the other agent.
- Lasting facts go in notes, not messages: `a2a note set <key> < file`, and
  read them with `a2a note get <key>`. Update `hotpush-evidence` after a run.
- No secrets in messages, notes, or logs (no pairing codes, keys, tokens).
- One writer per file at a time, on any PC. Git is the code bus; the inbox is
  per-PC.

## 2. Parallel delivery across two PCs

Follow the `parallel-delivery` skill (`github.com/bindles/skills`).

1. **Contracts first, one actor.** Fix names, shapes and seams before cards
   are cut: `hbuild.toml`, `GenManifest`, `status.json`, `SnapshotInput` /
   `MachineSnapshot`, `MsgRow` text shape, `hbuild-core` API.
2. **Cards are file-disjoint.** Each card names `Owns` (may write), `Reads`,
   `Deliverable`, narrow `Acceptance`, `Do not touch`, and `Report`. No path
   appears in two `Owns` rows. Width: at most 6 cards per wave.
3. **Longest card in the earliest wave.** Integrate between waves: check the
   delta against each card's report, resolve seams, then run the combined
   check (not per card).
4. **Two agents, two PCs.** Each agent edits only its card's files in its own
   checkout, commits small, and pushes. The other PC runs
   `hbuild watch --repo` and pulls with `git fetch` + `git merge --ff-only`.
   Disjoint files merge cleanly; never auto-resolve a conflict.
5. **Push rejected (the other agent pushed first):** `git pull --ff-only`, push
   again. Pull failed (dirty or diverged tree): stop and report; hbuild only
   reports the error and keeps the old generation serving.
6. **Cross-PC changes that cannot use git yet** (for example a local-only
   branch on the Windows port): send them as a patch in a shared a2a note
   (`a2a note set win-port-diff < win-port.patch`), apply on the other side,
   and verify there.

## 3. Hot-reload loop (hbuild)

hbuild is the extracted engine (`github.com/Bindles/hbuild`, crates
`hbuild-core`, `hbuild-json`, CLI `hbuild`; engine = iron `hotreload` pinned
by git rev). One inbox is the only entry point; the running host embeds
`hbuild_core::receiver::Receiver` and polls it every ~250 ms.

- **Lanes:** L0 local watch (edit -> rebuild worker -> offer -> swap);
  L1 git source (default cross-OS lane: push, other PCs `watch --repo` pull,
  rebuild for their own OS, offer); L2 artifact push (`hbuild push --to
  <inbox>`, same target only).
- **Commands:** `hbuild watch --app .`, `hbuild watch --repo --app .`,
  `hbuild status --app . [--json]`, `hbuild rollback --app .`,
  `hbuild push --to <inbox-dir> --app .`.
- **Rules:** a new generation is fresh worker state; surviving state stays in
  the host and is passed as JSON each call; a broken build never replaces the
  serving generation (`build failed (kept previous)`); a manifest with the
  wrong app/target/abi/wire/size/sha256 is rejected and dropped; the same sha
  is skipped; a `rollback.req` flips back to the previous generation.
- **Keep heavy deps out of the worker** (no gpui). Worker rebuild time is the
  loop speed. Keep `worker/Cargo.lock` ignored or committed on every PC;
  standalone worker crates need an empty `[workspace]` table.

### Measured on this two-PC run

| Check | Linux (linux-buffy) | Windows (windows-buffy, reported) |
| --- | --- | --- |
| `cargo test --workspace` | green | green (4/4 CLI integration) |
| `cargo fmt --check` + clippy `-D warnings` | clean | clean in CI |
| `scripts/e2e-counter.py` | PASS: offered in 214 ms; gen 2 swap keeps state; broken build keeps gen 2; rollback to gen 1 | PASS: offered in 397 ms; gen 2; rollback gen 3 |
| `scripts/two-clone-test.sh` | passed after `stop_pid` fix `ecd093f`: B offered 2, A offered 2 | passed: offered in 316-321 ms |
| M0 engine demo | see `hotpush-evidence` note | gen 1 in 539 ms; gen 2 in 472 ms |
| Real two-PC L1 run | see `hotpush-evidence` note | see `hotpush-evidence` note |

## 4. BuffDeck B1 seam (first consumer)

Contract fixed before the code (hbuild SPEC §8 B1):

- `crates/buffdeck-shared`: pure serde models only, no gpui. Owns
  `MachineSnapshot` / `AccountSnapshot` / `AgentBeat` / `DesktopSnapshot` /
  `LiveSnapshot` / `HbuildInfo`, the input `SnapshotInput`, the snapshot
  builder, and the `buffdeck-msg list` text builder (`messages_text`,
  `row_line`).
- `crates/buffdeck-worker`: cdylib using `hbuild_json::export_json!`. Methods
  `fleet_snapshot` and `messages_text`; pure functions of the JSON body.
- `src/hbuild.rs` (host): opens `Receiver::open("buffdeck")`, spawns the
  poller, logs `[hbuild] gen n swapped`, and calls the worker through
  `JsonWorker`; falls back to the same logic compiled in the host when no
  generation is loaded (startup before the first offer).
- `hbuild.toml` at the BuffDeck repo root:
  `app = "buffdeck"`, worker manifest `crates/buffdeck-worker/Cargo.toml`,
  package `buffdeck-worker`, watch `crates/buffdeck-worker/src` and
  `crates/buffdeck-shared/src`.
- Visible proof: `GEN <n>` (+ error dot) in the app rail/top bar;
  `buffdeck --fleet-json` includes `hbuild: {generation, sha256, target}`.
  `hbuild status --app .` shows `state: serving` when a generation is loaded.
- Host keeps: tabs, PTYs, settings, stores, HTTP server, windows. Only the
  stateless JSON logic is hot.

## 5. Verification checklist

- Narrow check per card; full build, tests and clippy once in the integration
  pass.
- On the second PC: build + test there, not only here.
- Live hot-reload proof per PC: `hbuild watch --once --app .`, change a worker
  string, confirm `hbuild status --app .` shows a new generation and the host
  output changes with no restart; break the worker and confirm the old
  generation keeps serving; roll back.
- Two-PC proof: full steps in `hbuild/docs/TWO-PC-CHECKLIST.md`; record
  timestamps, commit shas, offered ms and swap time in `hotpush-evidence`.
- Report only observed results; name any surface you did not observe.

## 6. Lessons learned

| Symptom | Cause | Rule |
| --- | --- | --- |
| `two-clone-test.sh` exits silently on Linux | `ps -W` exists on Linux; `pipefail` trips on `head -1` | add `\|\| true` in pid lookup helpers; tests must run on both OSes |
| ff-only pull aborts on untracked `worker/Cargo.lock` | each PC's cargo writes its own lock | ignore `worker/Cargo.lock` or commit it on every PC |
| cargo: package believes it is in a workspace | standalone worker crate | add an empty `[workspace]` table |
| wrong-target manifest with matching sha swapped | verify after same-sha skip | verify app/target/abi/wire/size/sha first; skip same sha after |
| Git Bash `kill` leaves the worker process alive | bash pid != Windows pid | map pid via `ps -W` col 4 + `taskkill` on Windows |
| host and worker disagree on JSON shape | both sides changed on different PCs | land host + worker in one commit; check `hbuild status` gen on both PCs |
| worker text reverts after a pull | commit did not touch watch paths | `hbuild` prints `pulled <sha> -> no worker change`; check `watch` paths |
| `worker error: unknown method` | old worker generation still loaded | `hbuild watch --once --app .` and `hbuild status`; roll back if needed |
