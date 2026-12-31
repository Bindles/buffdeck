# BuffDeck performance baseline and after

Measured 2026-12-30/31 on the ASUS PC (B1NDL), Windows, release build
(`opt-level=3`, fat LTO, one codegen unit, stripped). Live app binary:
`system/fleet/target/release/buffdeck.exe` (linked worktree `codex/fleet-core`).

All numbers are measured, not estimated. "One core" means one logical CPU
(20 logical CPUs on this PC). Final live app: PID 14164, started hidden.

## Before any change

### Live running app (PID 5884, 60 s sample)

| Metric | Before |
| --- | --- |
| Idle CPU, 60 s | 0.828 CPU-seconds = **1.38% of one core** (0.069% of all 20 cores) |
| Working set | start 78.84 MB, end 78.89 MB, peak 86.12 MB |
| Private bytes | start 80.95 MB, end 81.00 MB, peak 88.30 MB |
| Handles / threads | 569 / 47 |
| Startup (log, pid -> window opened) | 19:38:54.941 -> 19:38:55.221 = **280 ms** |

### Hidden-desktop harness, same release exe + copied realistic config/work root (12 s windows)

| Metric | Before |
| --- | --- |
| Spawn -> window | 208.5 ms |
| Spawn -> first frame | 386.5 ms |
| HOME idle renders | **12 renders / 12 s = 1.00/s** |
| HOME render time | median 1.15 ms, max 12.8 ms |
| TEAM renders | **75 renders / 12 s = 6.25/s** |
| TEAM render time | median 0.50 ms, max 13.7 ms |
| HOME idle CPU | 2.47% of one core (includes first 3 s tick stall) |
| TEAM CPU | 2.47% of one core |
| First tick blocked UI thread (`wb_poll`) | **3351.5 ms** of a 3354.9 ms tick |
| First frame (profile) | 125.6 ms |
| Idle heavy scan in background (every ~15 s) | ~22 ms |
| Snapshot write (background, ~60 s) | ~18-20 ms |
| Freebuff shared scan | ~109 ms desktop 90.8 ms + CLI 17.9 ms, 491 chats |

### SQLite read time (Python, 100 opens + query)

| File | Before | After |
| --- | --- | --- |
| `fleet_state.sqlite3` table `pc_state` | median **0.747 ms**, p95 0.824 ms, max 1.371 ms | median **0.732 ms**, p95 0.830 ms, max 1.265 ms |
| `fleet.sqlite3` open/schema | median 0.144 ms | not changed |

`fleet_state.sqlite3` is written by the flock tools; the BuffDeck UI does not
read it. PC status reads `<flock home>/status/*.txt` and shared files.

## Real costs found before editing code

1. **TEAM repainted unconditionally.** `tick_interval_ms()` returned 150 ms on
   ONE TEAM when `reduce_motion` was off, and the tick set `dirty = true` on
   every tick. Measured: 75 renders / 12 s (6.25/s) against 12 renders / 12 s
   on HOME.
2. **ALL ENGINES index built on the UI thread at first tick.** `wb_poll` called
   `workspace_sync::merged_index(now)` synchronously, even in ONE layout.
   Measured: **3351.5 ms** blocked tick on startup.
3. **Idle redraw every second on HOME.** The NEEDS YOU title blink set
   `dirty = true` on every 1 s blink. Measured: 12 repaints / 12 s.
4. **Idle polling loops woke up ~75 times a second.** Control server accept
   loop 40 ms, LAN fleet accept loop 40 ms, discovery 120 ms, peer shutdown
   check 100 ms, retry loop 150 ms; app tick 450 ms. Measured live idle CPU
   1.38% of one core.
5. **Freecode SQLite scan ran in render every 2 s.** Measured render spikes
   of 12-13 ms against 0.5-1 ms median.
6. **Freebuff first scan blocked the first frame for ~109 ms.**
7. **PC rows cloned on every render.** `live_hub()` returned an owned `Vec`
   by clone; each render also built four detail lines per PC.
8. **Live command wrote state twice.** App time 8 ms, ctl wall 40-49 ms.

## Changes made

- Tick: ONE TEAM repaints only while `pc_status::animation_active()` (a live
  leader or rainbow row) and then at 500 ms (2 fps); idle tick raised from
  450 ms to 1000 ms. PC beat refresh stays every 2 s.
- NEEDS YOU title: steady `● NEEDS YOU (N) · BuffDeck` while items wait. No
  timed title flip, so no idle repaint.
- ALL ENGINES index: skipped in ONE layout; in CLASSIC it runs on a worker
  thread (`all_engines::spawn_index_refresh`) and `wb_poll` takes the result.
- Freebuff / freecode scans: worker thread with Arc cache, started at the
  first frame. The first frame shows `Loading ...`; fresh data marks the UI
  dirty. Freecode refreshes every 15 s, Freebuff every 60 s, both off the
  render thread.
- PC STATUS: one line per PC (dot, crown above leader, name, workload or
  state, time since last beat, pill). Cached rows are handed out as `Arc`, not
  cloned. No beat shows `Off`; stale shows `Out of usage · Nm old`; unknown
  workload says `workload unknown`, never guessed. Rainbow text stays for
  trusted CPU > 50%; crown flashes above the leader.
- Assistant brief panel is pinned in its own right column on HOME (360 px)
  when the window is at least 1000 px wide; left content scrolls alone.
- Control and LAN servers use blocking accept; discovery 500 ms; retry 500 ms;
  peer shutdown check 500 ms.
- Dead PC card code removed (four-line detail renderer, `detail_line`).

## After (same methods, same PC)

### Live running app (PID 14164, final build, 60 s sample)

| Metric | Before | After | Change |
| --- | --- | --- | --- |
| Idle CPU, 60 s | 1.38% one core (0.828 CPU-s) | **1.016% one core (0.609 CPU-s)** | **-26%** |
| CPU, all 20 cores | 0.069% | **0.051%** | -26% |
| Working set end | 78.89 MB | **73.59 MB** | **-5.30 MB (-6.7%)** |
| Working set peak | 86.12 MB | 83.30 MB | -2.82 MB |
| Private bytes end | 81.00 MB | 80.22 MB | -0.78 MB |
| Private bytes peak | 88.30 MB | 90.01 MB | +1.71 MB |
| Handles / threads | 569 / 47 | 522 / 40 | -47 / -7 |
| Startup (log, pid -> window opened) | 280 ms | **223 ms** | **-57 ms (-20%)** |

An earlier 60 s sample of the same build family measured 0.500 CPU-s
(0.833% one core). Final sample is 0.609 CPU-s (1.016%).

### Hidden-desktop harness, same release exe + copied realistic config/work root

| Metric | Before | After |
| --- | --- | --- |
| Spawn -> window | 208.5 ms | 210.6 ms |
| Spawn -> first frame | 386.5 ms | **273.5 ms (-29%)** |
| HOME idle renders | 12 / 12 s (1.00/s) | **3 / 12 s (0.25/s)** |
| HOME render time | median 1.15 ms, max 12.8 ms | median **0.9 ms, max 1.0 ms** |
| TEAM renders | 75 / 12 s (6.25/s) | **23 / 12 s (1.92/s)** |
| TEAM render time | median 0.50 ms, max 13.7 ms | median **0.9 ms, max 2.5 ms** |
| HOME after 8 s | 9 / 8 s, median 1.0 ms | **2 / 8 s, median 0.75 ms, max 0.8 ms** |
| First tick blocked (`wb_poll`) | 3351.5 ms | **~97 ms (-97%)** |
| First frame (profile) | 125.6 ms | **0.7 ms**, freebuff scan lands at 351 ms |

## Gap 1: full test suite

Run on the final source in `system/fleet` with `cargo test` (debug profile,
all three bins):

| Test target | Passed | Failed | Ignored |
| --- | --- | --- | --- |
| `buffdeck` (src/main.rs) | 1325 | 0 | 9 |
| `buffdeck_mcp` | 19 | 0 | 0 |
| `fbacct` | 10 | 0 | 0 |
| **Total** | **1354** | **0** | **9** |

First full run: 1324 passed, 1 failed. Failure:
`pc_status::tests::old_beat_shows_stale_with_minutes` expected
`Last beat: Out of usage · 6m old`; `last_beat_line()` still returned
`Last beat: STALE · 6m old`. Fixed the code (not the assertion) so stale rows
say `Last beat: Out of usage · ...`. Re-run: 1354 passed, 0 failed.

Tests changed earlier in this job, and why:
- `src/pc_status.rs` wording assertions changed from `no beat seen` / `STALE`
  to `Off` / `Out of usage` because the requested product words changed.
- `src/needs_you.rs` attention test changed from a blinking title to a steady
  title because the 1 s title-blink repaint was removed for idle CPU.

## Gap 2: memory floor (60 MB not reached)

Final working set is **73.59 MB**; target was about 60 MB. The floor is set by
the GPUI window, D3D11/NVIDIA renderer, Windows DLLs and fonts, not by app
caches. Measured on live PID 14164 (WS 73.59 MB):

### Working-set pages by file type (QueryWorkingSetEx + mapped file names)

| Part | Working set |
| --- | --- |
| Images (exe + DLLs) | **47.91 MB** |
| - `buffdeck.exe` (touched pages of 45 MB exe) | 10.60 MB |
| - NVIDIA D3D11 driver (`nvwgf2umx.dll` 8.65 + `nvgpucomp64.dll` 4.57) | **13.22 MB** |
| - DirectWrite (`DWrite.dll`) + D3D11 (`d3d11.dll`) | 2.19 MB |
| - other Windows DLLs | 21.90 MB |
| Private pages (heap, GPUI, D3D11 driver memory, glyph cache, app caches) | **24.54 MB** |
| Other mapped files | 1.19 MB |
| Mapped font files (`CascadiaMono.ttf`, `segoeuib.ttf`) | **0.12 MB** |

The Windows `Working Set - Private` counter read 28.92 MB at the same moment;
the page walk found 24.54 MB private (difference is large-page/other pages).
Font file pages are only 0.12 MB; DirectWrite glyph/font heap sits inside the
private 24.54 MB and cannot be split out with per-process counters.

### GPU surfaces (Windows GPU Process Memory counters, PID 14164)

| Counter | Measured |
| --- | --- |
| Dedicated GPU usage | **7.77 MB** (8,146,944 bytes) |
| Shared GPU usage | 0.72 MB (757,760 bytes) |
| Total GPU committed | **27.99 MB** (29,347,840 bytes) |

This is WDDM GPU accounting, separate from the process working set.

### Startup memory stages (hidden-desktop probe, 5 ms sampling)

| Moment | WS | Private |
| --- | --- | --- |
| Process just started, before window | 25.04 MB | 4.13 MB |
| First frame rendered (`render n=1`, 241 ms) | **71.19 MB** | 73.15 MB |
| Freebuff scan done (351 ms, 491 chats) | 86.14 MB | 94.39 MB |
| After first heavy tick (~1.36 s) | 85.14 MB | 93.14 MB |
| Settled (2.5 s onward) | 72.5-74.5 MB | 80.1-82.4 MB |

So the GPUI window + D3D11 renderer + DirectWrite/Windows DLLs + first frame
cost **+46 MB working set** over the bare process before any live cache loads
(25.04 -> 71.19 MB). All live caches together (Freebuff 491 chats, Freecode
workers, heavy agent stats/view, PC beat cache, loop/state buffers) add only
**+1.4 to +3.3 MB working set** and **+7.0 MB private** over the first frame
in steady state. They add a transient **+15 MB working set** while the first
Freebuff scan runs; it falls back by 2.5 s.

Per-cache split was not measurable with Windows per-process counters; the app
does not hold a separate large history buffer (the old ALL ENGINES index and
history cache are no longer built in ONE layout).

### What would have to go to reach 60 MB

- Dropping every live cache would save about 1.4-3.3 MB WS (and ~7 MB
  private). That still leaves ~70 MB WS, and loses the Freebuff chat list,
  Freecode workers, agent stats, and PC beats.
- The remaining gap is the rendering stack: 13.2 MB NVIDIA D3D11 driver pages
  in WS + 2.2 MB D3D11/DirectWrite DLLs + 7.8 MB dedicated GPU memory + D3D11
  driver allocations inside the 24.5 MB private block, plus the 45 MB GPUI
  binary (10.6 MB touched) and ~22 MB other Windows DLLs. Replacing D3D11 GPUI
  with a native Win32/GDI or webview shell would be needed to drop under
  60 MB. That loses GPU-smooth drawing, the rainbow text/crown animation and
  the current theme/widget toolkit. I did not do that: it is a worse product
  for this target.

## Live command proof on the final running app (PID 14164, hidden window)

Exact command: `C:\Users\B1NDL\.config\buffdeck\bin\buffy.cmd ctl <command>`
(or `buffy ctl <command>` on PATH).

```
$ buffy ctl state
app: running (pid 14164)
view: one · home

$ buffy ctl show team
- c-20261230-231612 | 2026-12-30 23:16:12 | ok: view changed: HOME -> TEAM · took 6 ms (live)
(wall 61 ms)

$ buffy ctl state
app: running (pid 14164)
view: one · team

$ buffy ctl show home
- c-20261230-231612-2 | 2026-12-30 23:16:12 | ok: view changed: TEAM -> HOME · took 6 ms (live)
(wall 62 ms)

$ buffy ctl state
app: running (pid 14164)
view: one · home
```

The reply comes after the app state shows the change. No window is shown or
focused by the command.

## Not viewed

- Visual check of the one-line PC STATUS card, rainbow/crown, and pinned
  right brief column: **not viewed** (app runs hidden, no focus change).
- The app runs hidden (started with `BUFFDECK_START_HIDDEN=1`). Click the
  BuffDeck tray icon to show it.
