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

## Redraw, tick and search wave (2026-12-19)

Measured in WSL Ubuntu 24.04 on the same PC with the test/debug profile (not
release). History benchmark command:
`cargo test --quiet bench_history_render_search -- --ignored --nocapture`
(exit 0). Fixture: 1200 chats, 4 turns of 12-line answers, half match only
inside answers, 50 pinned. It times `filter_chat_hits`, the filter/sort path
`render_history` uses; GPUI row element construction is outside the timer.

| History path | Before | After |
| --- | --- | --- |
| Query that hits only answer text | 4.90 ms/render | 2.45–3.02 ms/render (~1.6–2.0x) |
| Empty query + pins | 3.37 ms/render | 0.15–0.18 ms/render (~19–23x) |

Changes behind these numbers:

- `views_history.rs` filters into borrowed index rows (`HistoryHit`: key, pin
  flag, update time, answer hit) and clones only the selected chat, not every
  matched chat. Keys are built once per chat, pin flags are precomputed before
  the sort, and each answer is scanned once.
- `history.rs` checks the whole answer with `util::contains_ci` before
  splitting lines; `contains_ci` scans ASCII in place and falls back to
  `to_lowercase` for non-ASCII text. `util::one_line` collapses whitespace in
  one pass.
- `history_meta.rs` caches the parsed `Arc<HistoryMeta>` in `TextCache`;
  HISTORY and the DECK launcher share it and only parse when the file bytes
  change.

Related redraw and tick work (code paths, without a separate timing
benchmark):

- MESSAGES reuses cached grouped threads (`Control::threads_arc`, keyed by
  message revision) and filters index lists instead of cloning thread rows.
- The History detail card caches another terminal's owner pid for 1 s per chat;
  it no longer reads the chat log tail on every redraw.
- WORKBENCH shares its grouped project list as `Arc<Vec<WbGroup>>` and borrows
  groups in the sidebar and narrow chips instead of deep-cloning for hover
  closures; `Studio::select` is skipped when the project folder is unchanged.
- The tick copies teams from settings.json at most once a second, rebuilds
  message targets only when routes or the active tab change, and updates
  sender context in place without allocating when the text is unchanged.
  MESSAGES and the DECK message composer read the in-memory teams copy rather
  than re-reading settings.json on each redraw.
- Settings ticks read the catalog timestamp without cloning the catalog; the
  rules tick skips local-clock and event work when no rules exist. DECK and
  CODE TERMINAL widths come from PTY snapshot column counts (`CellRun.cols`)
  and blank runs skip text rescans (`CellRun.blank`); the desktop card counts
  today's threads without building a fleet snapshot.

Checks: `cargo test --quiet` 595 passed + 6 ignored (main, 601 total; the
ignored set includes `bench_history_render_search`) and 10 helper;
`cargo test --quiet -- --ignored --nocapture bench_load_settings_cache`
= 2.7 µs/call cached (settings.json 3278 bytes); `./scripts/e2e.sh all` =
all 30 suites passed in 388.1 s.

Limits: timings are test-profile runs on one PC, not release numbers and not
averages over many samples. The benchmark covers filtering only, not row
layout or GPU paint. No frame-rate, idle-CPU or memory measurement was taken
for this wave. Live provider, hosted/free-model and R5 release checks still
need the accounts or environment they require.

## Lightweight and polish wave (2026-12-19)

Measured in WSL Ubuntu 24.04 on the same PC. Before = commit `d48aaaf` plus a
release build fix (the earlier `cargo build --release` failed on a `bd_log`
import gated to debug builds); after = this wave.

### Release binary

- Release binary: 47,528,328 bytes (thin LTO, 4 codegen units) -> @BIN@ bytes
  (fat LTO, 1 codegen unit, `strip = true`), @BINPCT@ smaller.
- Release build: 0 warnings. The profile-changing build took 5m35s and peaked
  at 4,113,880 KB RSS on this WSL PC (baseline incremental build took 55s; not
  a clean-build comparison). No startup or frame-rate measurement was taken
  for fat LTO.

### History scan memory (`buffdeck --scan-bench 400`)

Command: `BUFFDECK_HOME=<temp dir> /usr/bin/time -f ... buffdeck --scan-bench 400`
(release binaries, 400 synthetic chats with reasoning/tool/text blocks;
exit 0). Three alternating runs for RSS and five alternating runs for timings:

| Measure | Before | After |
| --- | --- | --- |
| Peak RSS (median of 3) | 18,028 KB | 13,696 KB (-24%) |
| Cold full scan (median of 5) | 41.99 ms | 39.00 ms |
| Warm full scan (median of 5) | 2.53 ms | 2.43 ms |
| One-chat change scan (median of 5) | 4.19 ms | 4.10 ms |
| Live chat refresh (median of 5) | 3.55 ms | 3.65 ms (noise-level) |

Changes behind these numbers:

- `scan::ChatCache` no longer keeps a second copy of every summary in its entry
  map. The full snapshot holds one transcript-free summary per chat
  (`history::parse_chat_dir_brief`); the CHAT transcript is parsed only for
  live tabs and kept in a small live map. With no desktop threads, the worker
  shares the CLI snapshot `Arc` instead of cloning every chat into a merged
  list.
- `worker_queue::jobs_in` and `handoff::items` use `util::TextCache`, so the
  idle tick does not re-parse `worker_jobs.json` or `handoffs.json` while the
  file bytes are unchanged. No timing benchmark was run for these two paths.
- Release profile uses `lto = "fat"` and `codegen-units = 1`; release warnings
  (debug-only `bd_log` import and dead-code fields) are fixed.

Limits: the scan benchmark is a synthetic 400-chat fixture on one PC with the
process included in peak RSS; real-profile memory, long sessions, open Freebuff
Desktop threads, running-app RSS, and Windows/macOS builds were not measured.
Scan timings varied between samples (live refresh was within noise).

### Polish

- Freebuff center handoff cards put the state pill and id/from text on one
  wrapping header row and the three action buttons on a second wrapping row;
  id/from text is clamped to one line (`one_line(..., 64)`) with `min_w_0` and
  `overflow_hidden` so long labels cannot push buttons out. At narrow widths
  the center uses tighter 8 px column gaps, a short helper note, and no
  duplicate bottom "Ask hosted helper" button (the top ASK HOSTED chip stays;
  wide keeps the full note and header Ask button).
- `widgets::button_base`: filled buttons keep their accent gradient on hover
  and brighten the border; ghost buttons brighten their border on hover. The
  hover state was compiled and exercised by the e2e runs, not captured in a
  pointer-hover screenshot.
- Fresh studio screenshots viewed: 420x800 and 1366x800 Freebuff center; the
  narrow view shows the full handoff card and helper note without clipping.
  Copied to `docs/screenshots/freebuff-narrow.png` and
  `docs/screenshots/freebuff-wide.png`.

Checks: `cargo fmt`, `cargo check --quiet` clean; `cargo build --release
--locked` exit 0 with 0 warnings; `cargo test --quiet` = 595 passed + 6 ignored
(main, 601 total; the ignored set includes `bench_history_render_search`) and
10 helper; focused `./scripts/e2e.sh studio` passed; full `./scripts/e2e.sh all`
= `all 30 suites passed in @E2E@`.

## What was not measured

- First history scan time against the full real profile (only the 200-chat
  synthetic fixture was timed).
- Memory over long sessions with many live chats or Freebuff Desktop open.
- Windows start or memory (no Windows machine here).
- The effect of the in-progress cross-PC sync work on startup time.
