# BuffDeck performance notes

Measured 2026-12-18 on `bindles-alienware-aurorar13` (Linux, Hyprland).
Source head `9a245e7`; the running release binary was built at 02:14
(`target/release/buffdeck`, 43,339,640 bytes, installed at
`~/.local/bin/buffdeck`). All numbers below are observed values, not targets.

## Cold start (log timestamps)

Method: paired each `BuffDeck <ver> starting (pid N)` line with the following
`window opened` line in `~/.config/buffdeck/logs/buffdeck.log` (real home,
real desktop session).

- Paired starts: 21 (all 21 starts in the log paired)
- Min: 214.0 ms
- Median: 273.0 ms
- Max: 641.0 ms
- Last 5 starts: 282.0, 264.0, 235.0, 279.0, 267.0 ms

This covers process start through window creation. It does not include the
time until the first history scan finishes on screen.

## Terminal snapshot (`snapshot_bench`, ignored test)

Command: `cargo test -- --ignored --nocapture snapshot_bench` (exit 0).
Grid 36x112, 73 runs, 2668 text bytes, debug/test profile:

| Measure | Result |
| --- | --- |
| `build_snapshot` x200 | 108.3 µs per call |
| Cached `snapshot()` x5000 | 30 ns per call (same pointer) |
| `snapshot()` with focus flips x400 | 107.0 µs per rebuild |

## History scan cache (`buffdeck --scan-bench 200`)

Command: `BUFFDECK_HOME=<temp dir> buffdeck --scan-bench 200` (exit 0).
200 synthetic chats built in a temp fixture, release binary:

| Measure | Result |
| --- | --- |
| Cold full scan | 20.19 ms (200 chats parsed) |
| Warm full scan | 0.98 ms (0 chats parsed, same snapshot) |
| One-chat change scan | 1.95 ms (1 chat parsed) |
| Live chat refresh | 1.30 ms (updated chat found) |
| Stats recompute | 0.14 ms (200 chats, 200 projects) |
| Steady-state speedup | 20.5x |

Scan and desktop cache tests: `cargo test scan::` 4 passed (exit 0),
`cargo test desktop::` 3 passed (exit 0). `src/scan_bench.rs` builds the
fixture with large `run-state.json` files (hundreds of KB, like the CLI).

## Running process memory

Read from `/proc/294521/smaps_rollup` for the installed BuffDeck (pid 294521):

- RSS: 233,044 kB (~228 MB)
- PSS: 158,262 kB (~155 MB)
- Private clean: 32,024 kB
- Private dirty: 108,228 kB

This is one sample at idle with no live chat tabs. It is higher than the
older 141 MB baseline noted in the workspace spec, likely because more
screens and features are loaded; that baseline was not re-measured here.

## Tick and render file reads

Measured 2026-12-18 after commit `92bca43`.

The background tick runs every 80 ms while a session works, 200 ms with a
live session, and 450 ms at idle. It called `config::load_settings()` on every
tick, and renders read settings, mail, peers, tasks and memory each frame.
`util::TextCache` now compares the file bytes with the last parsed text, so the
JSON parse runs only when the file changes and an external rewrite (CLI or
another process) is still seen at once.

Commands: `cargo test --release -- --ignored --nocapture bench_unread_counts_cache`
(exit 0) and `cargo test --release -- --ignored --nocapture bench_load_settings_cache`
(exit 0).

| Path | Before | After |
| --- | --- | --- |
| DECK unread counts, 400-message mail log (86 KB) | 112.8 µs/call (parse + count + clone) | 7.4 µs/call (cached counts) |
| `config::load_settings`, 1.3 KB settings | 3.9 µs/call for raw serde parse alone (old path also parsed a JSON `Value`, sanitized and migrated) | 2.0 µs/call end to end |

`unread_counts` also stops cloning the whole message list on every frame.
The same cache now covers `mail::load`, `peers::load_peers_from`,
`autopilot::load_file` and `memory::load_file`.

Idle CPU of the installed app, 450 ms tick, no live chat, measured from
`/proc/<pid>/stat` over 20 s: 1.07% before (pid 425320), 0.75% after the release
built from `e8471c2` (pid 484402), about 30% lower. RSS at that idle sample:
219 MB. These are single samples on one PC, not a benchmark average.

Tests: `cargo test util::text_cache` (4) and
`config::tests::load_settings_sees_external_same_length_rewrite` prove cached
reads do not re-parse, same-length rewrites and deletions are seen at once,
concurrent readers never see a torn value, and keys do not share entries.

## What was not measured

- First history scan time against the full real profile (only the 200-chat
  synthetic fixture was timed).
- Memory over long sessions with many live chats or Freebuff Desktop open.
- Windows start or memory (no Windows machine here).
- The effect of the in-progress cross-PC sync work on startup time.
