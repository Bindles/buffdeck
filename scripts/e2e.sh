#!/usr/bin/env bash
# BuffDeck end-to-end checks.
#
# Usage: scripts/e2e.sh [tabs|open-folder|chats|brain|queue|login|new-project|project-tools|ui|narrow|tiny|threads|restart|lan|lifecycle|autonomy|autonomy-mode|autopilot|build|code|link|coord|claims|desktop|clicks|scale|studio|phone|providers|workbench|flow|all]   (default: all)
#
# Each suite runs the real debug binary (target/debug/buffdeck) under its own
# headless sway compositor in a temp dir with a private HOME, BUFFDECK_HOME and
# the fake CLI (scripts/fake-freebuff). Nothing in your real ~/.config/buffdeck,
# ~/.config/manicode or ~/.local is read or changed, and the script only kills
# the PIDs it started itself.
#
# Suites:
#   tabs     start one tab; buffdeck-msg ask a1; the auto-reply arrives
#   open-folder buffdeck-msg open-folder starts the next free tab in that folder
#   chats    up to 3 live chats per account (primary + 2 extra); new chat; open-folder fills extra chats
#   brain    brain mode: one account reserves a chat tab; ask, away ticks, idle/wake, stop
#   queue    opt-in prompt queue: pause, add, spell fix + undo, edit/reorder/delete, resume
#            after a slow turn, hold until each turn ends, screenshot, restart persistence
#   new-project buffdeck-msg new-project creates a simple project folder (or --full ProjMap structure) and opens it
#   login    a logged-out tab signs in by itself (auto Enter, browser link, one toast)
#   project-tools new-project checks (overlap + machine fit), ProjMap launch, send-to-pc via Lan Mouse clipboard
#   ui       open each screen (incl. MESSAGES), take a grim screenshot, check the app is alive
#   narrow   open the main screens at 960x700, take a grim screenshot, check sizes
#   tiny     open key screens at 420x800 (tiled window size), take a grim screenshot, check sizes
#   threads  follow-ups stay in one thread; timeline; --with-context; @team broadcast
#   restart  a pending message becomes dropped on restart; retry gets an answer
#   lan      two instances on loopback: poll, ask both ways, busy pair, cancel,
#            offline drop and retry
#   lifecycle single-instance lock, window close shutdown, restore session,
#            stale lock, and SIGTERM
#   autonomy passive mail round trip, shared bus post/read/wait timeout,
#            signed /pair/auto route present, night status
#   autonomy-mode one-switch AUTONOMOUS MODE: status off, on (brain, away,
#            auto-dispatch, a2a auto-import), auto-import + dispatch, run, off;
#            VISUAL OVERVIEW 1280x720 screenshot with the autonomy card/board
#   autopilot shared memory notes add/read/search and autopilot task list
#            add/list/next claim/done/fail/reopen/rm
#   build    build loop: plan -> build task -> verify pass -> review -> done;
#            failing verify keeps the error and reopens the task; VISUAL screenshots
#   code     CODE workspace: seeded git repo, code CLI status/files/diff,
#            worktree create/list/remove, and a 1280x720 CODE screenshot
#   link     two paired instances on loopback: LAN mail, shared bus, /pair/auto route,
#            shared task board (task + claim from both PCs), signed remote assign,
#            /task-assign signature check, no remote settings path
#   coord    coordinator lease claim/renew/status/release, bus pull with no
#            peers, signed /bus-pull route present
#   claims   shared file claims: claim, conflict refused, list, wrong-owner
#            release refused, owner release, list empty
#   desktop  desktop activity card in DECK: baseline stays silent, then a
#            working and a new desktop thread notify in the log; finished follows
#   clicks   real mouse clicks through sway: MORE rail -> STATS, NIGHT MODE chip,
#            brain dialog CLOSE, HOLD in Config, FIND CURRENT CHAT in History
#   scale    UI scale 90% and 125% render checks on deck, visual and settings
#   phone    forced-command worker help, status, send, cancel, refusal checks,
#            and the iphone-ssh-setup.sh key install / refuse / uninstall checks
#   studio   WORKBENCH renders the Freebuff center (default) and the hosted
#            helper (ASK) at 1366x800 and 420x800; no provider starts by itself
#   providers CONFIG screen render (Providers card is below the fold, covered by
#            unit tests); provider worker
#            queue delivers to enabled Kilo/OpenCode PTYs with Freebuff acks OFF;
#            role target heavy skips Freebuff; Freebuff/Desktop/Reserved/all are
#            refused; disabled slot becomes a clear error; no Freebuff CLI starts
#   workbench WORKBENCH renders at 1280x720 and 420x800 with project groups,
#            compact project chips/search/MAP on narrow, provider session and
#            Worker job; screenshots checked with grim
#   freecode WORKBENCH freecode card: send + handoff through the real freecode CLI
#            PTY (fake CLI on PATH), refusal without a CLI on PATH, queue status,
#            and a tall capture with the uptime strip and freecode card
#   flow     standalone Flowkit workflow: Python kit tests, WORKBENCH GRILL and
#            IMPLEMENT actions (docs + skills scaffolded, prompt in a fresh
#            Freebuff composer, never sent, ticket worktree), INIT, and
#            buffdeck-msg flow with BuffDeck closed
#
# Env: E2E_KEEP=1 keeps the temp work dir even when all suites pass.
set -u -o pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1
BIN="$(realpath -m "${CARGO_TARGET_DIR:-$ROOT/target}/debug/buffdeck")"
FAKE="$ROOT/scripts/fake-freebuff"

if [ ! -x "$FAKE" ]; then
  echo "e2e: missing $FAKE" >&2
  exit 1
fi
for tool in sway swaymsg grim python3 cargo; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "e2e: missing required tool: $tool" >&2
    exit 1
  fi
done

WORK="$(mktemp -d "${TMPDIR:-/tmp}/bd_e2e.XXXXXX")" || exit 1
SUITE_REASON=""
declare -a TRACKED_PIDS=()
PASS_COUNT=0
FAIL_COUNT=0
SWAY_PID=""
SWAY_WD=""
SWAY_RT=""
VPTR_PID=""
VPTR_KEY=""
VPTR_IN=""
VPTR_OUT=""

# ------------------------------------------------------------------ lifecycle

fail() {
  printf '%s' "$1" > "$SUITE_REASON"
  printf '  %s\n' "$1" >&2
  return 1
}

now_ms() { date +%s%3N; }

# Run one command up to <tries> times and stop at the first exit 0. Exit 1 from
# the command means "not yet, try again" and sleeps <delay_secs> before the next
# try; any other exit code stops the retry at once and is returned as is. The
# try number (1..<tries>) is in RETRY_TRY for commands that need it.
retry_until() { # retry_until <tries> <delay_secs> <cmd> [args...]
  local tries="$1" delay="$2" rc try
  shift 2
  try=1
  while [ "$try" -le "$tries" ]; do
    RETRY_TRY="$try"
    "$@"
    rc=$?
    [ "$rc" -eq 0 ] && return 0
    [ "$rc" -ne 1 ] && return "$rc"
    [ "$try" -lt "$tries" ] && sleep "$delay"
    try=$((try + 1))
  done
  return 1
}

stop_vptr() { # stop the persistent virtual pointer helper and close its pipes
  if [ -n "${VPTR_PID:-}" ]; then
    exec 8>&- 2>/dev/null || true
    exec 9<&- 2>/dev/null || true
    kill "$VPTR_PID" 2>/dev/null || true
    wait "$VPTR_PID" 2>/dev/null || true
    VPTR_PID=""
  fi
  [ -n "${VPTR_IN:-}" ] && rm -f "$VPTR_IN" 2>/dev/null || true
  [ -n "${VPTR_OUT:-}" ] && rm -f "$VPTR_OUT" 2>/dev/null || true
  VPTR_IN=""
  VPTR_OUT=""
  VPTR_KEY=""
}

# Kill every process this script started (apps, fake CLIs, sway). Never touches
# processes outside this script's own tree.
stop_all_procs() {
  local p f i any
  local -a fakes=()
  stop_vptr
  if [ -n "${WORK:-}" ] && [ -d "$WORK" ]; then
    while IFS= read -r f; do
      [ -n "$f" ] || continue
      while IFS= read -r p; do
        [ -n "$p" ] && fakes+=("$p")
      done < "$f"
    done < <(find "$WORK" -type f -name 'fake-pids' 2>/dev/null)
  fi
  for p in "${TRACKED_PIDS[@]:-}" "${fakes[@]:-}"; do
    [ -n "${p:-}" ] && kill "$p" 2>/dev/null || true
  done
  # Give apps a moment for their clean shutdown (stop tabs, remove ctl.env and
  # the lock) before the hard kill.
  for i in $(seq 1 30); do
    any=0
    for p in "${TRACKED_PIDS[@]:-}" "${fakes[@]:-}"; do
      [ -n "${p:-}" ] || continue
      if kill -0 "$p" 2>/dev/null; then any=1; fi
    done
    [ "$any" -eq 0 ] && break
    sleep 0.05
  done
  for p in "${TRACKED_PIDS[@]:-}" "${fakes[@]:-}"; do
    [ -n "${p:-}" ] && kill -9 "$p" 2>/dev/null || true
  done
  if [ -n "${WORK:-}" ] && [ -d "$WORK" ]; then
    find "$WORK" -type f -name 'fake-pids' -delete 2>/dev/null || true
  fi
  TRACKED_PIDS=()
  wait 2>/dev/null || true
}

stop_fakes_of() { # stop the fake CLI processes recorded inside one BUFFDECK_HOME
  local f="$1/fake-pids" p
  if [ -f "$f" ]; then
    while IFS= read -r p; do
      [ -n "$p" ] && kill -9 "$p" 2>/dev/null || true
    done < "$f"
    rm -f "$f"
  fi
}

final_cleanup() {
  local rc=$?
  trap - EXIT INT TERM
  stop_all_procs
  if [ -n "${WORK:-}" ] && [ -d "$WORK" ]; then
    if [ "$rc" -eq 0 ] && [ "${E2E_KEEP:-0}" != "1" ]; then
      rm -rf "$WORK"
    else
      printf 'e2e work dir kept: %s\n' "$WORK" >&2
    fi
  fi
  exit "$rc"
}
trap final_cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

ensure_binary() {
  local stale=""
  if [ -x "$BIN" ]; then
    stale="$(find "$ROOT/src" "$ROOT/flowkit" "$ROOT/Cargo.toml" "$ROOT/Cargo.lock" -type f -newer "$BIN" -print -quit 2>/dev/null)"
  fi
  if [ ! -x "$BIN" ] || [ -n "$stale" ]; then
    echo "building $BIN ..."
    if ! cargo build --locked >"$WORK/build.log" 2>&1; then
      tail -n 30 "$WORK/build.log" >&2
      echo "e2e: cargo build failed" >&2
      exit 1
    fi
  fi
}

start_sway() { # start_sway <dir> [WxH]: sets SWAY_PID, SWAY_WD, SWAY_RT
  local d="$1" res="${2:-}" i
  stop_vptr
  mkdir -p "$d/run"
  chmod 700 "$d/run"
  printf 'output * bg #000000 solid_color\n' > "$d/sway.conf"
  if [ -n "$res" ]; then
    printf 'output * resolution %s\n' "$res" >> "$d/sway.conf"
  fi
  XDG_RUNTIME_DIR="$d/run" WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    sway -c "$d/sway.conf" > "$d/sway.log" 2>&1 &
  SWAY_PID=$!
  TRACKED_PIDS+=("$SWAY_PID")
  SWAY_WD=""
  for i in $(seq 1 120); do
    SWAY_WD="$(ls "$d/run" 2>/dev/null | grep '^wayland-' | grep -v '\.lock$' | head -1 || true)"
    if [ -n "$SWAY_WD" ] && [ -S "$d/run/$SWAY_WD" ]; then
      break
    fi
    sleep 0.05
  done
  if [ -z "$SWAY_WD" ] || [ ! -S "$d/run/$SWAY_WD" ]; then
    fail "headless sway did not start: $(head -c 200 "$d/sway.log" | tr '\n' ' ')"
    return 1
  fi
  SWAY_RT="$d/run"
}

launch_app() { # launch_app <home> <cfg> <logfile> [ENV=VALUE ...]
  local home="$1" cfg="$2" logfile="$3"
  shift 3
  mkdir -p "$home/desk" "$cfg"
  env -i \
    PATH="$PATH" LANG="${LANG:-C.UTF-8}" USER="${USER:-user}" \
    HOME="$home" \
    XDG_RUNTIME_DIR="$SWAY_RT" WAYLAND_DISPLAY="$SWAY_WD" \
    BUFFDECK_HOME="$cfg" \
    BUFFDECK_DESKTOP_HOME="$home/desk" \
    BUFFDECK_CLI_BIN="$FAKE" \
    BUFFDECK_NO_DISCOVERY=1 \
    BUFFDECK_PAID_PLAN=1 \
    FAKE_FREEBUFF_PIDFILE="$cfg/fake-pids" \
    "$@" \
    "$BIN" > "$logfile" 2>&1 &
  LAST_PID=$!
  TRACKED_PIDS+=("$LAST_PID")
}

msg_cmd() { # msg_cmd <home> <cfg> <buffdeck msg args...>
  local home="$1" cfg="$2"
  shift 2
  env HOME="$home" BUFFDECK_HOME="$cfg" BUFFDECK_CLI_BIN="$FAKE" BUFFDECK_NO_DISCOVERY=1 \
    "$BIN" msg "$@"
}

list_out() { # list_out <home> <cfg>
  msg_cmd "$1" "$2" list 2>/dev/null || true
}

ctl_ready() { # ctl_ready <cfg>: ctl.env has the loopback port and token
  { grep -q '^BUFFDECK_CTL_PORT=[1-9]' "$1/ctl.env" 2>/dev/null \
    && grep -q '^BUFFDECK_CTL_TOKEN=.' "$1/ctl.env" 2>/dev/null; } || return 1
}

wait_ctl() { # wait_ctl <cfg> <secs>
  retry_until "$(( $2 * 20 ))" 0.05 ctl_ready "$1"
}

ui_screen_is() { # ui_screen_is <cfg> <screen>: saved ui_state.json shows that screen
  grep -Eq "\"screen\":[[:space:]]*\"$2\"" "$1/ui_state.json" 2>/dev/null || return 1
}

wait_ui_screen() { # wait_ui_screen <cfg> <screen> <secs>: ui_state.json is debounced (900 ms)
  retry_until "$(( $3 * 10 ))" 0.1 ui_screen_is "$1" "$2"
}

log_has() { # log_has <logfile> <fixed string>
  grep -Fq -- "$2" "$1" 2>/dev/null || return 1
}

wait_log_grep() { # wait_log_grep <logfile> <secs> <fixed string>
  retry_until "$(( $2 * 10 ))" 0.1 log_has "$1" "$3"
}

brain_status_has() { # brain_status_has <home> <cfg> <fixed string>
  msg_cmd "$1" "$2" brain status 2>/dev/null | grep -Fq -- "$3" || return 1
}

wait_brain_status() { # wait_brain_status <home> <cfg> <secs> <fixed string>
  retry_until "$(( $3 * 10 ))" 0.1 brain_status_has "$1" "$2" "$4"
}

queue_json() { # queue_json <home> <cfg>
  msg_cmd "$1" "$2" queue list --json 2>/dev/null
}

queue_check() { # queue_check <home> <cfg> <python expr with d>
  local raw
  raw="$(queue_json "$1" "$2")" || return 1
  printf '%s' "$raw" | python3 -c 'import json,sys; d=json.load(sys.stdin); sys.exit(0 if eval(sys.argv[1]) else 1)' "$3" 2>/dev/null
}

wait_queue() { # wait_queue <secs> <home> <cfg> <python expr with d>
  retry_until "$(( $1 * 100 / 8 ))" 0.08 queue_check "$2" "$3" "$4"
}

queue_last_id() { # queue_last_id <home> <cfg>: id of the last queued prompt in the active tab
  queue_json "$1" "$2" | python3 -c 'import json,sys; d=json.load(sys.stdin); t=d["tabs"][d["active_tab"]]; print(t["items"][-1]["id"])' 2>/dev/null
}

brain_away_count() { # brain_away_count <turns.log>: finished away-tick turns
  python3 - "$1" 2>/dev/null <<'PY' || echo 0
import json, sys
n = 0
try:
    for line in open(sys.argv[1]):
        try:
            t = json.loads(line)
        except Exception:
            continue
        if "away tick #" in t.get("prompt", ""):
            n += 1
except OSError:
    pass
print(n)
PY
}

list_has() { # list_has <home> <cfg> <grep flags> <pattern>
  local out
  out="$(list_out "$1" "$2")"
  # shellcheck disable=SC2086
  printf '%s\n' "$out" | grep -q $3 -- "$4" || return 1
}

wait_in_list() { # wait_in_list <secs> <home> <cfg> <grep flags> <pattern>
  retry_until "$(( $1 * 100 / 12 ))" 0.12 list_has "$2" "$3" "$4" "$5"
}

worker_status_has() { # worker_status_has <home> <cfg> <fixed pattern>
  local out
  out="$(msg_cmd "$1" "$2" worker status 2>/dev/null || true)"
  printf '%s\n' "$out" | grep -Fq -- "$3" || return 1
}

wait_worker_status() { # wait_worker_status <secs> <home> <cfg> <fixed pattern>
  retry_until "$(( $1 * 100 / 12 ))" 0.12 worker_status_has "$2" "$3" "$4"
}

dump_list() { # print the current list (for failure messages)
  printf '\n--- buffdeck-msg list ---\n%s\n------------------------\n' "$(list_out "$1" "$2")" >&2
}

seed_login() { # seed_login <home> <cfg> <name>: only a1 logged in (fake credentials)
  local home="$1" cfg="$2" name="$3"
  mkdir -p "$home/.config/manicode" "$cfg"
  printf '{"email":"%s@e2e.test"}\n' "$name" > "$home/.config/manicode/credentials.json"
}

write_settings() { # write_settings <cfg> <json>
  mkdir -p "$1"
  # Legacy e2e suites exercise Freebuff automation explicitly, so opt in to the
  # fair-use and automation acknowledgements. The hard 1 CLI + 1 Desktop caps
  # still apply even when a legacy fixture explicitly requests more accounts.
  python3 - "$2" "$1/settings.json" <<'PY'
import json, sys
d = json.loads(sys.argv[1])
d.setdefault("more_accounts", False)
d.setdefault("freebuff_ack", True)
d.setdefault("freebuff_automation_ack", True)
# Legacy suites drive the old screens; the ONE layout is the default since v5.
d.setdefault("one_ui", False)
open(sys.argv[2], "w").write(json.dumps(d))
PY
}

check_png() { # check_png <file> <min-bytes> [min-w] [min-h]; prints "WxH, N bytes"
  python3 - "$1" "$2" "${3:-640}" "${4:-480}" <<'PY'
import struct, sys
path, min_bytes = sys.argv[1], int(sys.argv[2])
min_w, min_h = int(sys.argv[3]), int(sys.argv[4])
try:
    data = open(path, "rb").read()
except OSError as e:
    sys.exit(f"cannot read {path}: {e}")
if data[:8] != b"\x89PNG\r\n\x1a\n":
    sys.exit("not a PNG file")
if len(data) < 24:
    sys.exit("PNG is truncated")
w, h = struct.unpack(">II", data[16:24])
if w < min_w or h < min_h:
    sys.exit(f"image is too small: {w}x{h}")
if len(data) < min_bytes:
    sys.exit(f"image is only {len(data)} bytes (a blank screen compresses to about 1 KB)")
print(f"{w}x{h}, {len(data)} bytes")
PY
}

shot_once() { # shot_once <file> <min_bytes>: one grim capture; 0 when the PNG looks drawn, 2 when grim failed
  env XDG_RUNTIME_DIR="$SWAY_RT" WAYLAND_DISPLAY="$SWAY_WD" grim -o HEADLESS-1 "$1" || return 2
  local size
  size=$(wc -c < "$1" 2>/dev/null || echo 0)
  size=${size//[!0-9]/}
  [ "${size:-0}" -ge "${2:-10000}" ]
}

take_shot() { # take_shot <file> [min_bytes]
  # A capture can land before the first frame is drawn (a blank screen is
  # about 1-3 KB, while a drawn BuffDeck screen is usually 100 KB or more, so
  # 10000 bytes safely separates the two). A slow first frame on a heavy screen
  # (VISUAL OVERVIEW) can take many seconds in a long `all` run, so retake a
  # small PNG for up to about 15 s; the last capture is kept for the caller's
  # check_png. Pass the same minimum the caller's check_png wants.
  local rc
  retry_until 60 0.25 shot_once "$1" "${2:-10000}"
  rc=$?
  [ "$rc" -eq 2 ] && return 1
  return 0
}

sway_cmd() { # sway_cmd <swaymsg args...>
  local sock
  sock="$(ls "$SWAY_RT"/sway-ipc.*.sock 2>/dev/null | head -1)"
  env XDG_RUNTIME_DIR="$SWAY_RT" WAYLAND_DISPLAY="$SWAY_WD" SWAYSOCK="$sock" swaymsg "$@" >/dev/null 2>&1
}

build_vptr() { # build_vptr <dir>: compile a tiny wlr virtual-pointer click helper into <dir>/vptr
  # Headless sway has no pointer device (seat capabilities 0), so swaymsg seat
  # cursor commands are accepted but send no pointer events. A wlr virtual
  # pointer gives the seat a real pointer; motion_absolute + button + frame
  # then reach the app as normal mouse input.
  local d="$1"
  mkdir -p "$d"
  cat > "$d/vptr.xml" <<'XML'
<protocol name="wlr_virtual_pointer_unstable_v1">
  <interface name="zwlr_virtual_pointer_v1" version="2">
    <request name="motion"><arg name="time" type="uint"/><arg name="dx" type="fixed"/><arg name="dy" type="fixed"/></request>
    <request name="motion_absolute"><arg name="time" type="uint"/><arg name="x" type="uint"/><arg name="y" type="uint"/><arg name="x_extent" type="uint"/><arg name="y_extent" type="uint"/></request>
    <request name="button"><arg name="time" type="uint"/><arg name="button" type="uint"/><arg name="state" type="uint"/></request>
    <request name="axis"><arg name="time" type="uint"/><arg name="axis" type="uint"/><arg name="value" type="fixed"/></request>
    <request name="frame"/>
    <request name="axis_source"><arg name="axis_source" type="uint"/></request>
    <request name="axis_stop"><arg name="time" type="uint"/><arg name="axis" type="uint"/></request>
    <request name="axis_discrete"><arg name="time" type="uint"/><arg name="axis" type="uint"/><arg name="value" type="fixed"/><arg name="discrete" type="int"/></request>
    <request name="destroy" type="destructor"/>
  </interface>
  <interface name="zwlr_virtual_pointer_manager_v1" version="2">
    <request name="create_virtual_pointer"><arg name="seat" type="object" interface="wl_seat" allow-null="true"/><arg name="id" type="new_id" interface="zwlr_virtual_pointer_v1"/></request>
    <request name="destroy" type="destructor"/>
  </interface>
</protocol>
XML
  cat > "$d/vptr.c" <<'C'
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <wayland-client.h>
#include "vptr-client-protocol.h"
static struct wl_seat *seat = NULL;
static struct zwlr_virtual_pointer_manager_v1 *mgr = NULL;
static void reg_global(void *d, struct wl_registry *r, uint32_t name, const char *iface, uint32_t ver) {
    (void)d;
    if (strcmp(iface, "wl_seat") == 0) seat = wl_registry_bind(r, name, &wl_seat_interface, ver < 5 ? ver : 5);
    else if (strcmp(iface, "zwlr_virtual_pointer_manager_v1") == 0) mgr = wl_registry_bind(r, name, &zwlr_virtual_pointer_manager_v1_interface, ver < 2 ? ver : 2);
}
static void reg_remove(void *d, struct wl_registry *r, uint32_t name) { (void)d; (void)r; (void)name; }
static const struct wl_registry_listener rl = { reg_global, reg_remove };
int main(int argc, char **argv) {
    int serve = argc > 1 && strcmp(argv[1], "serve") == 0;
    struct wl_display *dpy = wl_display_connect(NULL);
    if (!dpy) { fprintf(stderr, "no display\n"); return 1; }
    struct wl_registry *reg = wl_display_get_registry(dpy);
    wl_registry_add_listener(reg, &rl, NULL);
    wl_display_roundtrip(dpy);
    if (!mgr) { fprintf(stderr, "no virtual pointer manager\n"); return 1; }
    struct zwlr_virtual_pointer_v1 *vp = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(mgr, seat);
    wl_display_roundtrip(dpy);
    uint32_t t = 1000;
    const char *ew = getenv("VPTR_W"), *eh = getenv("VPTR_H");
    uint32_t ext_w = (ew && atoi(ew) > 0) ? (uint32_t)atoi(ew) : 1280;
    uint32_t ext_h = (eh && atoi(eh) > 0) ? (uint32_t)atoi(eh) : 720;
    if (!serve) {
        if (argc < 3) { fprintf(stderr, "usage: vptr X Y [move] | vptr serve\n"); return 2; }
        int x = atoi(argv[1]), y = atoi(argv[2]);
        int move_only = argc > 3 && strcmp(argv[3], "move") == 0;
        zwlr_virtual_pointer_v1_motion_absolute(vp, t, x, y, ext_w, ext_h);
        zwlr_virtual_pointer_v1_frame(vp);
        wl_display_roundtrip(dpy);
        usleep(150000);
        if (!move_only) {
            zwlr_virtual_pointer_v1_button(vp, t + 150, 0x110, 1);
            zwlr_virtual_pointer_v1_frame(vp);
            wl_display_roundtrip(dpy);
            usleep(80000);
            zwlr_virtual_pointer_v1_button(vp, t + 230, 0x110, 0);
            zwlr_virtual_pointer_v1_frame(vp);
            wl_display_roundtrip(dpy);
            usleep(100000);
        }
    } else {
        /* One persistent virtual pointer per sway: the app keeps the same
           wl_pointer, so motion and button events wait in its queue instead of
           racing a fresh wl_pointer creation on every click. */
        char line[256];
        unsigned x = 0, y = 0;
        int dx = 0, dy = 0;
        printf("ready\n");
        fflush(stdout);
        while (fgets(line, sizeof line, stdin)) {
            t += 500;
            if (sscanf(line, "move %u %u", &x, &y) == 2) {
                zwlr_virtual_pointer_v1_motion_absolute(vp, t, x, y, ext_w, ext_h);
                zwlr_virtual_pointer_v1_frame(vp);
                if (wl_display_roundtrip(dpy) < 0) break;
                usleep(60000);
                printf("ok\n");
                fflush(stdout);
            } else if (sscanf(line, "click %u %u", &x, &y) == 2) {
                zwlr_virtual_pointer_v1_motion_absolute(vp, t, x, y, ext_w, ext_h);
                zwlr_virtual_pointer_v1_frame(vp);
                if (wl_display_roundtrip(dpy) < 0) break;
                usleep(150000);
                zwlr_virtual_pointer_v1_button(vp, t + 150, 0x110, 1);
                zwlr_virtual_pointer_v1_frame(vp);
                if (wl_display_roundtrip(dpy) < 0) break;
                usleep(80000);
                zwlr_virtual_pointer_v1_button(vp, t + 230, 0x110, 0);
                zwlr_virtual_pointer_v1_frame(vp);
                if (wl_display_roundtrip(dpy) < 0) break;
                usleep(60000);
                printf("ok\n");
                fflush(stdout);
            } else if (sscanf(line, "scroll %u %u %d %d", &x, &y, &dx, &dy) == 4) {
                /* Scroll the pointer at X,Y by DX/DY wheel notches. Positive
                   DY scrolls the document down (content moves up). */
                zwlr_virtual_pointer_v1_motion_absolute(vp, t, x, y, ext_w, ext_h);
                zwlr_virtual_pointer_v1_frame(vp);
                if (wl_display_roundtrip(dpy) < 0) break;
                usleep(60000);
                if (dy != 0) {
                    zwlr_virtual_pointer_v1_axis(vp, t + 100, 0, wl_fixed_from_double((double)dy));
                    zwlr_virtual_pointer_v1_frame(vp);
                    if (wl_display_roundtrip(dpy) < 0) break;
                }
                if (dx != 0) {
                    zwlr_virtual_pointer_v1_axis(vp, t + 100, 1, wl_fixed_from_double((double)dx));
                    zwlr_virtual_pointer_v1_frame(vp);
                    if (wl_display_roundtrip(dpy) < 0) break;
                }
                usleep(100000);
                printf("ok\n");
                fflush(stdout);
            } else if (strncmp(line, "quit", 4) == 0) {
                break;
            }
        }
    }
    zwlr_virtual_pointer_v1_destroy(vp);
    wl_display_roundtrip(dpy);
    wl_display_disconnect(dpy);
    return 0;
}
C
  ( cd "$d" && wayland-scanner client-header vptr.xml vptr-client-protocol.h \
      && wayland-scanner private-code vptr.xml vptr-protocol.c \
      && gcc -O2 -o vptr vptr.c vptr-protocol.c $(pkg-config --cflags --libs wayland-client) ) >/dev/null 2>&1
}

ensure_vptr() { # keep one live virtual pointer for the current sway and size; start it on first use
  local key="$SWAY_RT|$SWAY_WD|$VPTR|${VPTR_W:-1280}x${VPTR_H:-720}"
  if [ -n "${VPTR_PID:-}" ] && [ "$VPTR_KEY" = "$key" ] && kill -0 "$VPTR_PID" 2>/dev/null; then
    return 0
  fi
  stop_vptr
  [ -x "$VPTR" ] || return 1
  local d in out line=""
  d="$(dirname "$VPTR")"
  in="$d/vptr-in.$$"
  out="$d/vptr-out.$$"
  rm -f "$in" "$out"
  mkfifo "$in" "$out" || return 1
  env XDG_RUNTIME_DIR="$SWAY_RT" WAYLAND_DISPLAY="$SWAY_WD" VPTR_W="${VPTR_W:-1280}" VPTR_H="${VPTR_H:-720}" "$VPTR" serve < "$in" > "$out" 2>/dev/null &
  VPTR_PID=$!
  VPTR_IN="$in"
  VPTR_OUT="$out"
  exec 8>"$in"
  exec 9<"$out"
  if ! IFS= read -r -t 5 line <&9 || [ "$line" != "ready" ]; then
    stop_vptr
    return 1
  fi
  VPTR_KEY="$key"
  return 0
}

vptr_send() { # vptr_send <command>: one command to the live virtual pointer; waits for "ok"
  ensure_vptr || return 1
  printf '%s\n' "$1" >&8 || return 1
  local line=""
  IFS= read -r -t 10 line <&9 || return 1
  [ "$line" = "ok" ]
}

click_at() { # click_at X Y: real mouse click at ${VPTR_W:-1280}x${VPTR_H:-720} screen coordinates via $VPTR
  vptr_send "click $1 $2" || return 1
  sleep 0.35
}

scroll_at() { # scroll_at X Y DY: scroll DY wheel notches at screen coordinate X,Y (positive = document down)
  vptr_send "scroll $1 $2 $3" || return 1
  sleep 0.35
}

move_pointer() { # move_pointer X Y: real pointer move without a click via $VPTR
  vptr_send "move $1 $2" || return 1
  sleep 0.35
}

hover_once() { # hover_once <log> <x> <y> <secs> <pattern>: one pointer move, then wait for the log pattern
  move_pointer "$2" "$3"
  wait_log_grep "$1" "$4" "$5"
}

hover_until() { # hover_until <log> <x> <y> <secs> <pattern>: up to 3 pointer moves until the log shows pattern
  retry_until 3 0 hover_once "$@"
}

png_delta() { # png_delta <a> <b>: absolute byte-size difference of two PNG files (0 when missing)
  local a b d
  a=$(wc -c < "$1" 2>/dev/null); a=${a//[!0-9]/}; a=${a:-0}
  b=$(wc -c < "$2" 2>/dev/null); b=${b//[!0-9]/}; b=${b:-0}
  d=$((a - b)); [ "$d" -lt 0 ] && d=$((-d))
  printf '%s' "$d"
}

click_screen_round() { # click_screen_round <cfg> <pid> <screen> <x> <y>: one rail click, then wait for the debounced ui_state screen; 2 when the app died
  click_at "$4" "$5"
  sleep 0.3
  if ! kill -0 "$2" 2>/dev/null; then
    fail "app exited after clicking for screen $3"
    return 2
  fi
  wait_ui_screen "$1" "$3" 5
}

click_shot_round() { # click_shot_round <out.png> <prev.png> <x> <y> [min_bytes] [sleep] [min_delta]: click, poll the capture up to 6 times (about 3 s), 0 when the drawn shot differs from prev by at least min_delta bytes
  local x="$3" y="$4" min_b="${5:-10000}" pause="${6:-0.5}" delta="${7:-0}" i
  click_at "$x" "$y"
  sleep "$pause"
  for i in 1 2 3 4 5 6; do
    take_shot "$1" "$min_b" || { fail "grim failed after clicking $x,$y"; return 2; }
    if ! cmp -s "$2" "$1" && [ "$(png_delta "$1" "$2")" -ge "$delta" ]; then
      return 0
    fi
    sleep 0.5
  done
  return 1
}

png_size() { # png_size <file>: PNG byte size of a file (0 when missing)
  local s
  s=$(wc -c < "$1" 2>/dev/null)
  s=${s//[!0-9]/}
  printf '%s' "${s:-0}"
}

shot_region_once() { # shot_region_once <file> <geometry> <min_bytes>: one grim crop of a screen region; 0 when the PNG is at least min_bytes, 2 when grim failed
  # Do not pass -o here: this grim ignores -g when -o is given and captures the
  # whole output. With one headless output, -g "x,y wxh" needs no -o.
  env XDG_RUNTIME_DIR="$SWAY_RT" WAYLAND_DISPLAY="$SWAY_WD" grim -g "$2" "$1" || return 2
  [ "$(png_size "$1")" -ge "${3:-2000}" ]
}

take_region() { # take_region <file> <geometry> [min_bytes]: grim crop with a short retry (a crop can land before the frame updates)
  local rc
  retry_until 20 0.25 shot_region_once "$1" "$2" "${3:-2000}"
  rc=$?
  [ "$rc" -eq 2 ] && return 1
  return 0
}

click_region_open_round() { # click_region_open_round <out.png> <prev.png> <crop.png> <base_crop.png> <geometry> <x> <y> [min_bytes] [sleep] [min_delta]: click, poll the full shot and a region crop up to 6 times; 0 when the shot changed and the crop is at least min_delta bytes smaller than base_crop (a flat panel now covers the region, as the NOTIFICATIONS panel does)
  local x="$6" y="$7" min_b="${8:-10000}" pause="${9:-0.5}" delta="${10:-6000}" i
  click_at "$x" "$y"
  sleep "$pause"
  for i in 1 2 3 4 5 6; do
    take_shot "$1" "$min_b" || { fail "grim failed after clicking $x,$y"; return 2; }
    take_region "$3" "$5" 2000 || { fail "grim region failed after clicking $x,$y"; return 2; }
    if ! cmp -s "$2" "$1" && [ "$(png_delta "$3" "$4")" -ge "$delta" ] && [ "$(png_size "$3")" -lt "$(png_size "$4")" ]; then
      return 0
    fi
    sleep 0.4
  done
  return 1
}

click_region_close_round() { # click_region_close_round <out.png> <crop.png> <open_crop.png> <geometry> <x> <y> [min_bytes] [sleep] [min_delta]: click, poll the full shot and a region crop up to 6 times; 0 when the crop is at least min_delta bytes larger than open_crop (the panel closed and the card content is back in the region)
  local x="$5" y="$6" min_b="${7:-10000}" pause="${8:-0.4}" delta="${9:-6000}" i
  click_at "$x" "$y"
  sleep "$pause"
  for i in 1 2 3 4 5 6; do
    take_shot "$1" "$min_b" || { fail "grim failed after clicking $x,$y"; return 2; }
    take_region "$2" "$4" 2000 || { fail "grim region failed after clicking $x,$y"; return 2; }
    if [ "$(png_delta "$2" "$3")" -ge "$delta" ] && [ "$(png_size "$2")" -gt "$(png_size "$3")" ]; then
      return 0
    fi
    sleep 0.4
  done
  return 1
}

window_mapped() { # window_mapped: a buffdeck window is mapped in sway
  local sock
  sock="$(ls "$SWAY_RT"/sway-ipc.*.sock 2>/dev/null | head -1)"
  env XDG_RUNTIME_DIR="$SWAY_RT" WAYLAND_DISPLAY="$SWAY_WD" SWAYSOCK="$sock" \
    swaymsg -t get_tree 2>/dev/null | grep -Fq '"app_id": "buffdeck"' || return 1
}

wait_window() { # wait_window <secs>: wait until a buffdeck window is mapped in sway
  retry_until "$(( $1 * 20 ))" 0.05 window_mapped
}

# ------------------------------------------------------------------ suites

suite_tabs() {
  local D="$WORK/tabs"
  mkdir -p "$D/work"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"TAB-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 12 "$D/home" "$D/cfg" -E '^  TAB-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 tab did not become live"
    return 1
  fi

  local out rc
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "e2e ping" --timeout 10 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: e2e ping"; then
    dump_list "$D/home" "$D/cfg"
    fail "ask a1 did not get the auto-reply (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_in_list 5 "$D/home" "$D/cfg" -E 'answered .*fake-reply: e2e ping'; then
    dump_list "$D/home" "$D/cfg"
    fail "buffdeck-msg list does not show the answered row"
    return 1
  fi
  if ! grep -Fq "fake-reply: e2e ping" "$D/cfg/messages.json" 2>/dev/null; then
    fail "messages.json does not hold the saved reply"
    return 1
  fi
  # The helper wrapper BuffDeck installs in <home>/bin must reach the app too.
  local helper_out
  if ! helper_out="$(env HOME="$D/home" BUFFDECK_HOME="$D/cfg" "$D/cfg/bin/buffdeck-msg" list 2>&1)"; then
    fail "installed helper wrapper failed: $(printf '%s' "$helper_out" | head -c 200)"
    return 1
  fi
  if ! printf '%s\n' "$helper_out" | grep -Fq "fake-reply: e2e ping"; then
    fail "installed helper wrapper list misses the reply"
    return 1
  fi
  return 0
}

suite_open_folder() {
  local D="$WORK/open-folder"
  local proj="$D/project-two"
  mkdir -p "$D/work" "$proj"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"OPEN-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 12 "$D/home" "$D/cfg" -E '^  OPEN-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 tab did not become live"
    return 1
  fi
  # ProjMap checks the helper help text for `open-folder`.
  local help_out
  help_out="$(msg_cmd "$D/home" "$D/cfg" help 2>&1)"
  if ! printf '%s\n' "$help_out" | grep -Fq "open-folder"; then
    fail "buffdeck-msg help does not mention open-folder"
    return 1
  fi
  # A missing folder is rejected with a clear error.
  local bad_out rc
  bad_out="$(msg_cmd "$D/home" "$D/cfg" open-folder "$D/missing" 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$bad_out" | grep -Fq "folder not found"; then
    fail "open-folder on a missing folder should fail cleanly (exit $rc): $(printf '%s' "$bad_out" | head -c 200)"
    return 1
  fi
  local out
  if ! out="$(msg_cmd "$D/home" "$D/cfg" open-folder "$proj" 2>&1)"; then
    fail "open-folder failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  # The extra chat shares the single signed-in account.
  if ! wait_log_grep "$D/app.log" 15 "in a1 chat 2"; then
    fail "OPEN: no extra chat started"
    return 1
  fi
  local i opened_dir="$D/home/.config/manicode/projects/project-two/chats"
  for i in $(seq 1 80); do
    [ -d "$opened_dir" ] && break
    sleep 0.1
  done
  if [ ! -d "$opened_dir" ]; then
    fail "extra chat did not start in project-two"
    return 1
  fi
  return 0
}

suite_new_project() {
  local D="$WORK/new-project"
  local root="$D/projects"
  local proj="$root/demo"
  mkdir -p "$D/work" "$root"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"NEW-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0 "PROJMAP_ROOT=$root"
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 12 "$D/home" "$D/cfg" -E '^  NEW-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 tab did not become live"
    return 1
  fi
  # The helper must advertise the command.
  local help_out
  help_out="$(msg_cmd "$D/home" "$D/cfg" help 2>&1)"
  if ! printf '%s\n' "$help_out" | grep -Fq "new-project"; then
    fail "buffdeck-msg help does not mention new-project"
    return 1
  fi
  # A bad name is rejected cleanly and creates nothing.
  local bad_out rc
  bad_out="$(msg_cmd "$D/home" "$D/cfg" new-project ".bad" 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$bad_out" | grep -Fq "dot"; then
    fail "new-project on a dot name should fail cleanly (exit $rc): $(printf '%s' "$bad_out" | head -c 200)"
    return 1
  fi
  if [ -e "$root/.bad" ]; then
    fail "new-project created a folder for an invalid name"
    return 1
  fi
  # Default: SUPER SIMPLE. The folder is the project: an empty folder + map entry.
  local out
  if ! out="$(msg_cmd "$D/home" "$D/cfg" new-project demo 2>&1)"; then
    fail "new-project failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if [ ! -d "$proj" ]; then
    fail "new-project demo did not create the folder"
    return 1
  fi
  local f
  for f in README.md AGENTS.md TODO.md .git .freebuff; do
    if [ -e "$proj/$f" ]; then
      fail "simple new-project wrote $f; the folder should be the whole project"
      return 1
    fi
  done
  if [ "$(find "$proj" -mindepth 1 -maxdepth 1 | wc -l)" -ne 0 ]; then
    fail "simple new-project folder is not empty"
    return 1
  fi
  if ! grep -Fq '"name": "demo"' "$root/.projmap.json" || ! grep -Fq "\"path\": \"$proj\"" "$root/.projmap.json"; then
    fail "ProjMap map has no demo entry: $(head -c 300 "$root/.projmap.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  # The extra chat shares the single signed-in account.
  if ! wait_log_grep "$D/app.log" 15 "in a1 chat 2"; then
    fail "NEW: no extra chat started"
    return 1
  fi
  local i opened_dir="$D/home/.config/manicode/projects/demo/chats"
  for i in $(seq 1 80); do
    [ -d "$opened_dir" ] && break
    sleep 0.1
  done
  if [ ! -d "$opened_dir" ]; then
    fail "extra chat did not start in the new project demo"
    return 1
  fi
  # --full keeps the ProjMap structure (README/AGENTS/TODO, git, project-id).
  local full="$root/full-proj" full_out
  if ! full_out="$(msg_cmd "$D/home" "$D/cfg" new-project full-proj --full 2>&1)"; then
    fail "new-project --full failed: $(printf '%s' "$full_out" | head -c 200)"
    return 1
  fi
  for f in README.md AGENTS.md TODO.md .git .freebuff/project-id .freebuff/.gitignore; do
    if [ ! -e "$full/$f" ]; then
      fail "new-project full-proj is missing $f"
      return 1
    fi
  done
  if [ "$(head -n 1 "$full/README.md")" != "# full-proj" ]; then
    fail "README.md does not start with '# full-proj'"
    return 1
  fi
  return 0
}

suite_chats() {
  local D="$WORK/chats"
  mkdir -p "$D/work"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"CHAT-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  local env_fast=(FAKE_FREEBUFF_READY_MS=300 FAKE_FREEBUFF_THINK_MS=150 FAKE_FREEBUFF_SLOW_MS=2000)
  local out rc i n

  # 1. Primary chat + 2 extra chats in one account (also checks the New Chat path).
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0 BUFFDECK_DEV_EXTRA=2 "${env_fast[@]}"
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 12 "$D/home" "$D/cfg" -E '^  CHAT-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 primary chat did not become live"
    return 1
  fi
  for i in $(seq 1 100); do
    n="$(wc -l < "$D/cfg/fake-pids" 2>/dev/null | tr -d ' ')"
    [ "${n:-0}" -ge 3 ] && break
    sleep 0.1
  done
  if [ "${n:-0}" -ne 3 ]; then
    fail "expected 3 live chats in a1 (primary + 2 extra), got ${n:-0}"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "extra ping" --timeout 15 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: extra ping"; then
    dump_list "$D/home" "$D/cfg"
    fail "ask a1 failed while extra chats are live (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # One primary and two extra chats fill the single-account pool.
  local D2="$D/full"
  mkdir -p "$D2/work"
  start_sway "$D2" || return 1
  seed_login "$D2/home" "$D2/cfg" "alpha"
  write_settings "$D2/cfg" "{\"machine_name\":\"FULL-PC\",\"last_cwd\":\"$D2/work\",\"share_fleet\":false}"
  launch_app "$D2/home" "$D2/cfg" "$D2/app.log" BUFFDECK_DEV_START=0 "${env_fast[@]}"
  wait_ctl "$D2/cfg" 12 || { fail "app did not start (full pool): $(head -c 300 "$D2/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  local s
  for s in 1; do
    if ! wait_in_list 20 "$D2/home" "$D2/cfg" -E "^  FULL-PC/a${s}  .*\[(idle|working)\]"; then
      dump_list "$D2/home" "$D2/cfg"
      fail "a$s primary chat did not become live"
      return 1
    fi
  done
  local k folder
  for k in 1 2; do
    folder="$D2/folder-$k"
    mkdir -p "$folder"
    if ! out="$(msg_cmd "$D2/home" "$D2/cfg" open-folder "$folder" 2>&1)"; then
      fail "open-folder folder-$k failed: $(printf '%s' "$out" | head -c 200)"
      return 1
    fi
  done
  local expect=("a1 chat 2" "a1 chat 3")
  local idx
  for idx in 0 1; do
    k=$((idx + 1))
    folder="$D2/folder-$k"
    if ! wait_log_grep "$D2/app.log" 15 "opened folder $folder in ${expect[$idx]} (open-folder)"; then
      fail "folder-$k did not open in ${expect[$idx]}: $(grep -F 'open-folder' "$D2/app.log" 2>/dev/null | tail -3 | tr '\n' '|')"
      return 1
    fi
  done
  for i in $(seq 1 100); do
    n="$(wc -l < "$D2/cfg/fake-pids" 2>/dev/null | tr -d ' ')"
    [ "${n:-0}" -ge 3 ] && break
    sleep 0.1
  done
  if [ "${n:-0}" -ne 3 ]; then
    fail "expected 3 live chats (1 primary + 2 extra), got ${n:-0}"
    return 1
  fi
  local proj pdir="$D2/home/.config/manicode"
  for proj in folder-1 folder-2; do
    for i in $(seq 1 60); do
      [ -d "$pdir/projects/$proj/chats" ] && break
      sleep 0.1
    done
    if [ ! -d "$pdir/projects/$proj/chats" ]; then
      fail "extra chat did not start in $proj under $pdir"
      return 1
    fi
  done
  mkdir -p "$D2/folder-3"
  msg_cmd "$D2/home" "$D2/cfg" open-folder "$D2/folder-3" >/dev/null 2>&1 || true
  if ! wait_log_grep "$D2/app.log" 8 "no free chat tab to open folder $D2/folder-3 (open-folder)"; then
    fail "open-folder with a full chat pool did not fail cleanly"
    return 1
  fi
  out="$(msg_cmd "$D2/home" "$D2/cfg" ask a1 "full pool ping" --timeout 15 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: full pool ping"; then
    dump_list "$D2/home" "$D2/cfg"
    fail "ask a1 failed with a full chat pool (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  return 0
}

suite_brain() {
  local D="$WORK/brain"
  mkdir -p "$D/work" "$D/other"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"BRAIN-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  local env_fast=(FAKE_FREEBUFF_READY_MS=300 FAKE_FREEBUFF_THINK_MS=150 FAKE_FREEBUFF_SLOW_MS=2000 FAKE_FREEBUFF_TURN_LOG="$D/turns.log")
  local out rc i n before after s

  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0 BUFFDECK_BRAIN_TICK_MS=500 "${env_fast[@]}"
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  for s in 1; do
    if ! wait_in_list 20 "$D/home" "$D/cfg" -E "^  BRAIN-PC/a${s}  .*\[(idle|working)\]"; then
      dump_list "$D/home" "$D/cfg"
      fail "a$s primary chat did not become live"
      return 1
    fi
  done

  # 1. Default is off; enabling reserves a1 chat 2 for the brain.
  out="$(msg_cmd "$D/home" "$D/cfg" brain status 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "brain: off"; then
    fail "brain status before enable was wrong (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! out="$(msg_cmd "$D/home" "$D/cfg" brain on a1 2>&1)"; then
    fail "brain on a1 failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_brain_status "$D/home" "$D/cfg" 8 "brain: on"; then
    out="$(msg_cmd "$D/home" "$D/cfg" brain status 2>&1 || true)"
    fail "brain did not turn on: $(printf '%s' "$out" | tr '\n' '|' | head -c 300)"
    return 1
  fi
  if ! msg_cmd "$D/home" "$D/cfg" brain status 2>/dev/null | grep -Fq "tab: a1 chat 2"; then
    fail "brain did not reserve a1 chat 2"
    return 1
  fi
  # AM-B3: adaptive away tick state and gap are shown (empty board -> quiet).
  out="$(msg_cmd "$D/home" "$D/cfg" brain status 2>/dev/null || true)"
  if ! printf '%s\n' "$out" | grep -Fq "tick gap:" \
    || ! printf '%s\n' "$out" | grep -Eq 'tick gap: [0-9]+s \((quiet|active|verifying)\)'; then
    fail "brain status did not show the adaptive tick gap: $(printf '%s' "$out" | tr '\n' '|' | head -c 300)"
    return 1
  fi

  # 1b. Auto account: picks the signed-in account with lowest usage today
  #     (all zero -> tie goes to a1); a manual pick clears auto.
  if ! out="$(msg_cmd "$D/home" "$D/cfg" brain on auto 2>&1)"; then
    fail "brain on auto failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_brain_status "$D/home" "$D/cfg" 8 "[auto: lowest usage today]"; then
    out="$(msg_cmd "$D/home" "$D/cfg" brain status 2>&1 || true)"
    fail "brain on auto did not set auto status: $(printf '%s' "$out" | tr '\n' '|' | head -c 300)"
    return 1
  fi
  if ! msg_cmd "$D/home" "$D/cfg" brain status 2>/dev/null | grep -Fq "account: a1"; then
    fail "brain auto did not pick a1 on a zero-usage tie"
    return 1
  fi
  if ! out="$(msg_cmd "$D/home" "$D/cfg" brain on a1 2>&1)"; then
    fail "brain on a1 (after auto) failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  for i in $(seq 1 50); do
    msg_cmd "$D/home" "$D/cfg" brain status 2>/dev/null | grep -Fq "[auto:" || break
    sleep 0.1
  done
  if msg_cmd "$D/home" "$D/cfg" brain status 2>/dev/null | grep -Fq "[auto:"; then
    fail "manual brain on a1 did not clear auto"
    return 1
  fi

  # 2. Ask the brain: it starts in <buffdeck-home>/brain with AGENTS.md and
  #    gets one single-line prompt with the workspace state.
  if ! out="$(msg_cmd "$D/home" "$D/cfg" brain ask "plan the next step for project one" 2>&1)"; then
    fail "brain ask failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_log_grep "$D/turns.log" 25 "plan the next step for project one"; then
    fail "brain chat did not get the instruction: $(tail -c 300 "$D/turns.log" 2>/dev/null | tr '\n' '|')"
    return 1
  fi
  if ! wait_log_grep "$D/app.log" 8 "started CLI for a1 chat 2"; then
    fail "brain chat did not start in the reserved tab: $(grep -F 'brain' "$D/app.log" | tail -3 | tr '\n' '|')"
    return 1
  fi
  if ! grep -Fq "in $D/cfg/brain" "$D/app.log"; then
    fail "brain chat did not start in the brain folder"
    return 1
  fi
  if [ ! -f "$D/cfg/brain/AGENTS.md" ] || ! grep -Fq "BuffDeck Brain" "$D/cfg/brain/AGENTS.md"; then
    fail "brain office AGENTS.md was not written"
    return 1
  fi
  if ! wait_brain_status "$D/home" "$D/cfg" 8 "pending: 0"; then
    fail "brain instruction stayed pending"
    return 1
  fi
  if ! python3 - "$D/turns.log" <<'PY'
import json, sys
hits = []
for line in open(sys.argv[1]):
    try:
        t = json.loads(line)
    except Exception:
        continue
    if "[BuffDeck brain" in t.get("prompt", ""):
        hits.append(t)
if not hits:
    sys.exit("no brain turn in turns.log")
p = hits[0]["prompt"]
if "\n" in p:
    sys.exit("brain prompt is not single-line")
for s in ["[BuffDeck brain \u00b7 user] plan the next step", "State: account", "away off", "buffdeck-msg"]:
    if s not in p:
        sys.exit(f"brain prompt missing {s!r}: {p[:200]}")
PY
  then
    fail "brain prompt shape was wrong (single-line + state)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "primary ping" --timeout 15 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: primary ping"; then
    fail "ask a1 failed with the brain chat live (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  # A reply to a message sent from an extra chat (the brain tab) returns to
  # that tab, not to the account primary.
  if ! out="$(env HOME="$D/home" BUFFDECK_HOME="$D/cfg" BUFFDECK_CLI_BIN="$FAKE" BUFFDECK_NO_DISCOVERY=1 BUFFDECK_SLOT=1 BUFFDECK_TAB=4 "$BIN" msg send a1 "brain dispatch check" 2>&1)"; then
    fail "send from the brain tab failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_log_grep "$D/turns.log" 20 "BuffDeck reply #"; then
    fail "reply to the brain-tab message never arrived: $(tail -c 300 "$D/turns.log" 2>/dev/null | tr '\n' '|')"
    return 1
  fi
  if ! python3 - "$D/turns.log" "$D/app.log" <<'PY'
import json, re, sys
turns = []
for line in open(sys.argv[1]):
    try:
        turns.append(json.loads(line))
    except Exception:
        pass
log = open(sys.argv[2], errors="replace").read()
m = re.search(r"started CLI for a1 chat 2 \(pid Some\((\d+)\)\) in .*?/cfg/brain\b", log)
if not m:
    sys.exit("brain chat pid not found in app.log")
brain_pid = m.group(1)
replies = [t for t in turns if "BuffDeck reply #" in t.get("prompt", "")]
if not replies:
    sys.exit("no reply turn in turns.log")
if not any(str(t.get("pid")) == brain_pid for t in replies):
    sys.exit(f"reply went to pid {[t.get('pid') for t in replies]}, expected brain pid {brain_pid}")
PY
  then
    fail "reply to the brain-tab message went to the wrong chat"
    return 1
  fi

  # Chat 2 is reserved, leaving only chat 3.
  local k folder expect
  for k in 1; do
    folder="$D/other-$k"
    mkdir -p "$folder"
    if ! out="$(msg_cmd "$D/home" "$D/cfg" open-folder "$folder" 2>&1)"; then
      fail "open-folder $k failed with the brain on: $(printf '%s' "$out" | head -c 200)"
      return 1
    fi
    expect="a1 chat 3"
    if ! wait_log_grep "$D/app.log" 15 "opened folder $folder in $expect (open-folder)"; then
      fail "open-folder $k did not land in $expect (reserved brain tab check): $(grep -F 'open-folder' "$D/app.log" | tail -3 | tr '\n' '|')"
      return 1
    fi
  done

  # 4. Away mode: the brain gets a tick, can sleep with idle, wakes on ask,
  #    and stops ticking when away goes off.
  if ! out="$(msg_cmd "$D/home" "$D/cfg" brain away on 2>&1)"; then
    fail "brain away on failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_brain_status "$D/home" "$D/cfg" 8 "away: on"; then
    fail "away mode did not turn on"
    return 1
  fi
  for i in $(seq 1 200); do
    n="$(brain_away_count "$D/turns.log")"
    [ "${n:-0}" -ge 1 ] && break
    sleep 0.1
  done
  if [ "${n:-0}" -lt 1 ]; then
    fail "away mode did not send tick #1: $(tail -c 300 "$D/turns.log" 2>/dev/null | tr '\n' '|')"
    return 1
  fi
  if ! out="$(msg_cmd "$D/home" "$D/cfg" brain idle 2>&1)"; then
    fail "brain idle failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_brain_status "$D/home" "$D/cfg" 8 "sleeping: yes"; then
    fail "brain did not go idle"
    return 1
  fi
  sleep 0.5
  before="$(brain_away_count "$D/turns.log")"
  sleep 2.0
  after="$(brain_away_count "$D/turns.log")"
  if [ "$before" != "$after" ]; then
    fail "away ticks kept coming while the brain was idle ($before -> $after)"
    return 1
  fi
  if ! out="$(msg_cmd "$D/home" "$D/cfg" brain ask "wake and check" 2>&1)"; then
    fail "brain ask (wake) failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_brain_status "$D/home" "$D/cfg" 8 "sleeping: no"; then
    fail "ask did not wake the brain"
    return 1
  fi
  if ! wait_log_grep "$D/turns.log" 20 "wake and check"; then
    fail "wake instruction did not reach the brain"
    return 1
  fi
  for i in $(seq 1 200); do
    n="$(brain_away_count "$D/turns.log")"
    [ "${n:-0}" -gt "${before:-0}" ] && break
    sleep 0.1
  done
  if [ "${n:-0}" -le "${before:-0}" ]; then
    fail "away ticks did not resume after wake ($before -> ${n:-0})"
    return 1
  fi
  if ! out="$(msg_cmd "$D/home" "$D/cfg" brain away off 2>&1)"; then
    fail "brain away off failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_brain_status "$D/home" "$D/cfg" 8 "away: off"; then
    fail "away mode did not turn off"
    return 1
  fi
  sleep 0.6
  before="$(brain_away_count "$D/turns.log")"
  sleep 1.6
  after="$(brain_away_count "$D/turns.log")"
  if [ "$before" != "$after" ]; then
    fail "away ticks kept coming after away off ($before -> $after)"
    return 1
  fi

  # 5. Brain off: no reservation, but the chat tab stays open as a normal chat.
  if ! out="$(msg_cmd "$D/home" "$D/cfg" brain off 2>&1)"; then
    fail "brain off failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_brain_status "$D/home" "$D/cfg" 8 "brain: off"; then
    fail "brain did not turn off"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" brain status 2>&1 || true)"
  if ! printf '%s\n' "$out" | grep -Fq "tab: a1 chat 2 (running"; then
    fail "brain chat did not stay open after brain off: $(printf '%s' "$out" | tr '\n' '|' | head -c 300)"
    return 1
  fi
  return 0
}

suite_queue() {
  local D="$WORK/queue"
  local turns="$D/turns.jsonl"
  mkdir -p "$D/work"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"QUEUE-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false,\"queue_enabled\":true}"
  local fake=(FAKE_FREEBUFF_READY_MS=500 FAKE_FREEBUFF_THINK_MS=250 FAKE_FREEBUFF_SLOW_MS=1400 FAKE_FREEBUFF_TURN_LOG="$turns")
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0 BUFFDECK_DEV_QUEUE=1 \
    BUFFDECK_DEV_QUEUE_TEXT="fix teh speling in my draft" BUFFDECK_DEV_QUEUE_FIX=1 "${fake[@]}"
  local app="$LAST_PID"
  if ! wait_ctl "$D/cfg" 12; then
    fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! wait_in_list 15 "$D/home" "$D/cfg" -E '^  QUEUE-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 tab did not become live"
    return 1
  fi
  if ! wait_queue 6 "$D/home" "$D/cfg" 'd["enabled"] is True and d["active_tab"] == 0'; then
    fail "queue status was not enabled on the active tab: $(queue_json "$D/home" "$D/cfg" | head -c 300)"
    return 1
  fi

  # 1) Hold the queue, then add/edit/fix/undo/reorder/delete through the helper.
  msg_cmd "$D/home" "$D/cfg" queue pause --tab 1 >/dev/null 2>&1 || { fail "queue pause failed"; return 1; }
  if ! wait_queue 6 "$D/home" "$D/cfg" 'd["tabs"][0]["paused"] is True'; then
    fail "queue did not enter hold state"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" queue add --tab 1 "speling task three" >/dev/null 2>&1 || { fail "queue add failed"; return 1; }
  if ! wait_queue 6 "$D/home" "$D/cfg" 'len(d["tabs"][0]["items"]) == 1'; then
    fail "queued prompt did not appear in status"
    return 1
  fi
  local p_fix p_slow p_second p_drop
  p_fix="$(queue_last_id "$D/home" "$D/cfg")"
  [ -n "$p_fix" ] || { fail "could not read queued prompt id"; return 1; }
  msg_cmd "$D/home" "$D/cfg" queue fix --tab 1 "$p_fix" >/dev/null 2>&1 || { fail "queue fix failed"; return 1; }
  if ! wait_queue 6 "$D/home" "$D/cfg" '[i["text"] for i in d["tabs"][0]["items"]] == ["spelling task three"] and d["tabs"][0]["items"][0]["can_undo"] is True'; then
    fail "local spell fix did not correct the queued prompt: $(queue_json "$D/home" "$D/cfg" | head -c 300)"
    return 1
  fi
  if ! msg_cmd "$D/home" "$D/cfg" queue list --tab 1 2>/dev/null | grep -Fq "[undo available]"; then
    fail "queue list does not show the free undo badge after a spelling fix"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" queue undo --tab 1 "$p_fix" >/dev/null 2>&1 || { fail "queue undo failed"; return 1; }
  if ! wait_queue 6 "$D/home" "$D/cfg" '[i["text"] for i in d["tabs"][0]["items"]] == ["speling task three"] and d["tabs"][0]["items"][0]["can_undo"] is False'; then
    fail "queue undo did not restore the exact earlier text"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" queue fix --tab 1 "$p_fix" >/dev/null 2>&1 || { fail "second queue fix failed"; return 1; }
  if ! wait_queue 6 "$D/home" "$D/cfg" 'd["tabs"][0]["items"][0]["text"] == "spelling task three" and d["tabs"][0]["items"][0]["can_undo"] is True'; then
    fail "second local spell fix did not stick"
    return 1
  fi

  msg_cmd "$D/home" "$D/cfg" queue add --tab 1 "slow: first queue task" >/dev/null 2>&1 || { fail "queue add slow failed"; return 1; }
  wait_queue 6 "$D/home" "$D/cfg" 'len(d["tabs"][0]["items"]) == 2' || { fail "slow prompt was not queued"; return 1; }
  p_slow="$(queue_last_id "$D/home" "$D/cfg")"
  msg_cmd "$D/home" "$D/cfg" queue add --tab 1 "second queue task" >/dev/null 2>&1 || { fail "queue add second failed"; return 1; }
  wait_queue 6 "$D/home" "$D/cfg" 'len(d["tabs"][0]["items"]) == 3' || { fail "second prompt was not queued"; return 1; }
  p_second="$(queue_last_id "$D/home" "$D/cfg")"
  msg_cmd "$D/home" "$D/cfg" queue add --tab 1 "drop this queue task" >/dev/null 2>&1 || { fail "queue add drop failed"; return 1; }
  wait_queue 6 "$D/home" "$D/cfg" 'len(d["tabs"][0]["items"]) == 4' || { fail "drop prompt was not queued"; return 1; }
  p_drop="$(queue_last_id "$D/home" "$D/cfg")"
  if [ -z "$p_slow" ] || [ -z "$p_second" ] || [ -z "$p_drop" ]; then
    fail "could not read queued prompt ids"
    return 1
  fi

  msg_cmd "$D/home" "$D/cfg" queue edit "$p_second" "second queue task edited" >/dev/null 2>&1 || { fail "queue edit failed"; return 1; }
  wait_queue 6 "$D/home" "$D/cfg" 'any(i["text"] == "second queue task edited" for i in d["tabs"][0]["items"])' || { fail "queue edit did not apply"; return 1; }
  msg_cmd "$D/home" "$D/cfg" queue up "$p_slow" >/dev/null 2>&1 || { fail "queue up failed"; return 1; }
  if ! wait_queue 6 "$D/home" "$D/cfg" "[i['id'] for i in d['tabs'][0]['items']] == [$p_slow, $p_fix, $p_second, $p_drop]"; then
    fail "queue reorder did not move the slow prompt to the top: $(queue_json "$D/home" "$D/cfg" | head -c 400)"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" queue delete "$p_drop" >/dev/null 2>&1 || { fail "queue delete failed"; return 1; }
  if ! wait_queue 6 "$D/home" "$D/cfg" "[i['id'] for i in d['tabs'][0]['items']] == [$p_slow, $p_fix, $p_second] and d['tabs'][0]['paused'] is True"; then
    fail "queue delete did not remove the deleted prompt: $(queue_json "$D/home" "$D/cfg" | head -c 400)"
    return 1
  fi
  sleep 0.7
  if [ -s "$turns" ]; then
    fail "a paused queue sent a prompt before resume"
    return 1
  fi
  if ! python3 - "$D/cfg/prompt_queue.json" <<'PY'
import json, sys
q = json.load(open(sys.argv[1]))
tabs = q.get("queues", [])
if len(tabs) != 1 or tabs[0].get("tab") != 0 or tabs[0].get("paused") is not True:
    sys.exit(f"saved queue state is wrong: {q}")
items = tabs[0].get("items", [])
if len(items) != 3 or items[0].get("id") is None:
    sys.exit(f"saved queue items are wrong: {items}")
PY
  then
    fail "prompt_queue.json does not hold the three paused prompts"
    return 1
  fi

  # 2) Resume: the slow head starts; the other two stay queued during that turn.
  msg_cmd "$D/home" "$D/cfg" queue resume --tab 1 >/dev/null 2>&1 || { fail "queue resume failed"; return 1; }
  if ! wait_queue 4 "$D/home" "$D/cfg" "d['tabs'][0]['paused'] is False and d['tabs'][0]['inflight'] is True and [i['id'] for i in d['tabs'][0]['items']] == [$p_fix, $p_second]"; then
    fail "queue did not send the head prompt and hold the other two during the turn: $(queue_json "$D/home" "$D/cfg" | head -c 400)"
    return 1
  fi
  if ! python3 - "$D/cfg/prompt_queue.json" <<'PY'
import json, sys
q = json.load(open(sys.argv[1]))
items = q.get("queues", [{}])[0].get("items", [])
if len(items) != 2:
    sys.exit(f"expected 2 held prompts while the first turn runs, got {len(items)}: {q}")
PY
  then
    fail "queued prompts were released while the first turn was still running"
    return 1
  fi
  local deadline n
  deadline=$(( $(now_ms) + 15000 ))
  n=0
  while [ "$(now_ms)" -lt "$deadline" ]; do
    n=0
    [ -f "$turns" ] && n="$(wc -l < "$turns" | tr -d ' ')"
    [ "$n" -ge 3 ] && break
    sleep 0.1
  done
  sleep 0.4
  n=0
  [ -f "$turns" ] && n="$(wc -l < "$turns" | tr -d ' ')"
  if [ "$n" -ne 3 ]; then
    fail "expected exactly 3 queued turns, got $n: $( [ -f "$turns" ] && head -c 400 "$turns" )"
    return 1
  fi
  if ! python3 - "$turns" <<'PY'
import json, sys
rows = [json.loads(line) for line in open(sys.argv[1]) if line.strip()]
want = ["slow: first queue task", "spelling task three", "second queue task edited"]
got = [r.get("prompt", "") for r in rows]
if got != want:
    sys.exit(f"queued turns arrived in the wrong order or text: {got}")
if any(r.get("early_input") for r in rows):
    sys.exit(f"a queued prompt was typed while the prior turn still ran: {rows}")
for i, r in enumerate(rows):
    if r.get("end_ms", 0) < r.get("start_ms", 0):
        sys.exit(f"turn {i} has bad times: {r}")
for i in range(1, len(rows)):
    if rows[i]["start_ms"] + 100 < rows[i - 1]["end_ms"]:
        sys.exit(f"turns {i-1} and {i} overlap: {rows}")
PY
  then
    fail "queued turn log check failed"
    return 1
  fi
  if ! wait_queue 6 "$D/home" "$D/cfg" 'd["total"] == 0 and d["tabs"][0]["items"] == []'; then
    fail "queue did not empty after all three turns"
    return 1
  fi
  if ! wait_queue 6 "$D/home" "$D/cfg" 'd["tabs"][0]["inflight"] is False and d["tabs"][0]["working"] is False'; then
    fail "queue status stayed stale after the turns ended: $(queue_json "$D/home" "$D/cfg" | head -c 300)"
    return 1
  fi

  # 3) Populate the panel for a screenshot, then restart and check persistence.
  msg_cmd "$D/home" "$D/cfg" queue pause --tab 1 >/dev/null 2>&1 || { fail "queue pause for screenshot failed"; return 1; }
  wait_queue 6 "$D/home" "$D/cfg" 'd["tabs"][0]["paused"] is True' || { fail "queue did not pause again"; return 1; }
  msg_cmd "$D/home" "$D/cfg" queue add --tab 1 "audit teh login flow" >/dev/null 2>&1 || { fail "queue add screenshot prompt failed"; return 1; }
  wait_queue 6 "$D/home" "$D/cfg" 'len(d["tabs"][0]["items"]) == 1' || { fail "screenshot prompt 1 missing"; return 1; }
  local p_audit
  p_audit="$(queue_last_id "$D/home" "$D/cfg")"
  msg_cmd "$D/home" "$D/cfg" queue fix --tab 1 "$p_audit" >/dev/null 2>&1 || { fail "queue fix screenshot prompt failed"; return 1; }
  wait_queue 6 "$D/home" "$D/cfg" 'd["tabs"][0]["items"][0]["text"] == "audit the login flow" and d["tabs"][0]["items"][0]["can_undo"] is True' || { fail "screenshot fix failed"; return 1; }
  msg_cmd "$D/home" "$D/cfg" queue add --tab 1 "write the release notes" >/dev/null 2>&1 || { fail "queue add screenshot prompt failed"; return 1; }
  wait_queue 6 "$D/home" "$D/cfg" 'len(d["tabs"][0]["items"]) == 2' || { fail "screenshot prompt 2 missing"; return 1; }
  msg_cmd "$D/home" "$D/cfg" queue add --tab 1 "run the full e2e suite" >/dev/null 2>&1 || { fail "queue add screenshot prompt failed"; return 1; }
  wait_queue 6 "$D/home" "$D/cfg" 'len(d["tabs"][0]["items"]) == 3' || { fail "screenshot prompt 3 missing"; return 1; }
  sleep 0.9
  if ! wait_window 8; then
    fail "BuffDeck window did not appear for the queue screenshot"
    return 1
  fi
  local png="$D/queue.png" info
  if ! take_shot "$png"; then
    fail "grim failed on the queue panel"
    return 1
  fi
  if ! info="$(check_png "$png" 10000 2>&1)"; then
    fail "screenshot for the queue panel is not usable: $info"
    return 1
  fi
  printf '  %-9s %s\n' "queue" "$info"

  # Clean window close keeps saved queues; startup restores them paused.
  if ! sway_cmd -t command '[app_id="buffdeck"] kill'; then
    fail "swaymsg could not close BuffDeck after the queue test"
    return 1
  fi
  local i
  for i in $(seq 1 120); do
    kill -0 "$app" 2>/dev/null || break
    sleep 0.05
  done
  if kill -0 "$app" 2>/dev/null; then
    fail "app did not exit after closing on the queue test"
    return 1
  fi
  wait "$app" 2>/dev/null || true
  if ! python3 - "$D/cfg/prompt_queue.json" <<'PY'
import json, sys
q = json.load(open(sys.argv[1]))
items = q.get("queues", [{}])[0].get("items", [])
names = [i.get("text") for i in items]
if names != ["audit the login flow", "write the release notes", "run the full e2e suite"]:
    sys.exit(f"saved queue changed on close: {names}")
PY
  then
    fail "prompt_queue.json lost prompts on clean close"
    return 1
  fi
  launch_app "$D/home" "$D/cfg" "$D/app2.log" BUFFDECK_DEV_START=0 "${fake[@]}"
  local app2="$LAST_PID"
  if ! wait_ctl "$D/cfg" 12; then
    fail "app did not restart for the queue persistence check: $(head -c 300 "$D/app2.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! wait_in_list 15 "$D/home" "$D/cfg" -E '^  QUEUE-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 tab did not become live after the queue restart"
    return 1
  fi
  if ! wait_queue 8 "$D/home" "$D/cfg" 'd["enabled"] is True and d["tabs"][0]["paused"] is True and [i["text"] for i in d["tabs"][0]["items"]] == ["audit the login flow", "write the release notes", "run the full e2e suite"]'; then
    fail "queued prompts were not restored after restart: $(queue_json "$D/home" "$D/cfg" | head -c 400)"
    return 1
  fi
  # Turning the queue off keeps saved prompts held; it never types them.
  msg_cmd "$D/home" "$D/cfg" queue off >/dev/null 2>&1 || { fail "queue off failed"; return 1; }
  if ! wait_queue 6 "$D/home" "$D/cfg" 'd["enabled"] is False and d["total"] == 3'; then
    fail "queue off did not hold the saved prompts"
    return 1
  fi
  sleep 0.6
  n=0
  [ -f "$turns" ] && n="$(wc -l < "$turns" | tr -d ' ')"
  if [ "$n" -ne 3 ]; then
    fail "queue off or restart sent extra prompts (turns: $n)"
    return 1
  fi
  kill "$app2" 2>/dev/null || true
  return 0
}

suite_login() {
  local D="$WORK/login"
  mkdir -p "$D/work" "$D/proj" "$D/bin" "$D/home/.config/manicode" "$D/home/.config/manicode"
  start_sway "$D" || return 1
  cat > "$D/bin/open-url" <<'EOS'
#!/usr/bin/env bash
printf '%s\n' "$1" >> "$OPEN_URL_LOG"
EOS
  chmod +x "$D/bin/open-url"
  write_settings "$D/cfg" "{\"machine_name\":\"LOGIN-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  launch_app "$D/home" "$D/cfg" "$D/app.log" \
    BUFFDECK_DEV_START=0 \
    FAKE_FREEBUFF_LOGIN=1 FAKE_FREEBUFF_LOGIN_DROP=1 FAKE_FREEBUFF_LOGIN_WAIT_MS=1200 \
    FAKE_FREEBUFF_READY_MS=300 \
    FAKE_FREEBUFF_LOGIN_LOG="$D/login.log" \
    "BUFFDECK_OPEN_URL_BIN=$D/bin/open-url" OPEN_URL_LOG="$D/open-urls.log"
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  local out
  local creds="$D/home/.config/manicode/credentials.json" i
  for i in $(seq 1 150); do
    grep -q '@example.test' "$creds" 2>/dev/null && break
    sleep 0.1
  done
  if ! grep -q '@example.test' "$creds" 2>/dev/null; then
    fail "a1 credentials were not written (login markers: $(tr '\n' ' ' < "$D/login.log" 2>/dev/null))"
    return 1
  fi
  local full_url='https://example.test/login/verify?flow=wrapped&state=abc123'
  for i in $(seq 1 30); do
    grep -Fq "$full_url" "$D/open-urls.log" 2>/dev/null && break
    sleep 0.1
  done
  if ! grep -Fq "$full_url" "$D/open-urls.log" 2>/dev/null; then
    fail "wrapped login link was not opened in full (log: $(tr '\n' ' ' < "$D/open-urls.log" 2>/dev/null); markers: $(tr '\n' ' ' < "$D/login.log" 2>/dev/null))"
    return 1
  fi
  if ! wait_in_list 15 "$D/home" "$D/cfg" -E '^  LOGIN-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 did not become live after login"
    return 1
  fi
  if ! out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "login ok" --timeout 10 2>&1)"; then
    fail "ask a1 after login failed: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if ! printf '%s\n' "$out" | grep -Fq "fake-reply: login ok"; then
    fail "a1 reply after login was wrong: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  # Auto Enter: the first press is dropped by the fake CLI, the retry is accepted.
  local marker
  for marker in prompt enter-dropped enter url creds ready; do
    if ! grep -qx "$marker" "$D/login.log" 2>/dev/null; then
      fail "login marker '$marker' missing: $(tr '\n' ' ' < "$D/login.log" 2>/dev/null)"
      return 1
    fi
  done
  if grep -qx "timeout" "$D/login.log" 2>/dev/null; then
    fail "login automation timed out"
    return 1
  fi
  if [ "$(grep -c '^prompt$' "$D/login.log")" -ne 1 ]; then
    fail "login screen should appear only for a1: $(tr '\n' ' ' < "$D/login.log")"
    return 1
  fi
  # The browser link opens once (not once per tick), with the complete auth URL.
  if [ "$(wc -l < "$D/open-urls.log")" -ne 1 ] || [ "$(cat "$D/open-urls.log")" != "$full_url" ]; then
    fail "login URL was wrong or opened several times: $(tr '\n' ' ' < "$D/open-urls.log")"
    return 1
  fi

  # 3. Fallback: a TUI login prompt that never accepts Enter switches by itself
  #    to plain `freebuff login`; its wrapped URL is opened in full, credentials
  #    are written and the normal CLI starts again.
  local D2="$WORK/login-fallback"
  mkdir -p "$D2/work" "$D2/proj2" "$D2/bin" "$D2/home/.config/manicode" "$D2/home/.config/manicode"
  start_sway "$D2" || return 1
  cp "$D/bin/open-url" "$D2/bin/open-url"
  chmod +x "$D2/bin/open-url"
  write_settings "$D2/cfg" "{\"machine_name\":\"LOGIN-FB-PC\",\"last_cwd\":\"$D2/work\",\"share_fleet\":false}"
  launch_app "$D2/home" "$D2/cfg" "$D2/app.log" \
    BUFFDECK_DEV_START=0 \
    FAKE_FREEBUFF_LOGIN=1 FAKE_FREEBUFF_LOGIN_HANG=1 FAKE_FREEBUFF_LOGIN_WAIT_MS=1500 \
    FAKE_FREEBUFF_READY_MS=300 \
    FAKE_FREEBUFF_LOGIN_LOG="$D2/login.log" \
    "BUFFDECK_OPEN_URL_BIN=$D2/bin/open-url" OPEN_URL_LOG="$D2/open-urls.log"
  wait_ctl "$D2/cfg" 12 || { fail "fallback app did not start: $(head -c 300 "$D2/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  # A queued prompt on the signing-in tab must survive the switch to plain
  # `freebuff login` and the automatic restart of the normal CLI.
  msg_cmd "$D2/home" "$D2/cfg" queue on >/dev/null 2>&1 || { fail "fallback queue on failed"; return 1; }
  msg_cmd "$D2/home" "$D2/cfg" queue pause --tab 1 >/dev/null 2>&1 || { fail "fallback queue pause failed"; return 1; }
  if ! wait_queue 6 "$D2/home" "$D2/cfg" 'd["enabled"] is True and d["tabs"][0]["paused"] is True'; then
    fail "fallback queue was not paused on tab 1: $(queue_json "$D2/home" "$D2/cfg" | head -c 300)"
    return 1
  fi
  msg_cmd "$D2/home" "$D2/cfg" queue add --tab 1 "queued across login fallback" >/dev/null 2>&1 || { fail "fallback queue add failed"; return 1; }
  if ! wait_queue 6 "$D2/home" "$D2/cfg" 'any(i["text"] == "queued across login fallback" for i in d["tabs"][0]["items"])'; then
    fail "fallback queue prompt was not saved"
    return 1
  fi
  local creds2="$D2/home/.config/manicode/credentials.json"
  for i in $(seq 1 300); do
    grep -q '@example.test' "$creds2" 2>/dev/null && break
    sleep 0.1
  done
  if ! grep -q '@example.test' "$creds2" 2>/dev/null; then
    fail "fallback credentials were not written (markers: $(tr '\n' ' ' < "$D2/login.log" 2>/dev/null))"
    return 1
  fi
  if ! wait_log_grep "$D2/app.log" 15 "started plain CLI login for a1"; then
    fail "app did not switch to plain CLI login fallback: $(grep -F 'login' "$D2/app.log" 2>/dev/null | tail -3 | tr '\n' '|')"
    return 1
  fi
  local fallback_url='https://example.test/login/verify?flow=plain&state=plain789'
  for i in $(seq 1 150); do
    grep -Fq "$fallback_url" "$D2/open-urls.log" 2>/dev/null && break
    sleep 0.1
  done
  if [ "$(cat "$D2/open-urls.log" 2>/dev/null)" != "$fallback_url" ]; then
    fail "plain login fallback URL was wrong: $(tr '\n' ' ' < "$D2/open-urls.log" 2>/dev/null)"
    return 1
  fi
  for marker in plain-url creds ready; do
    if ! grep -qx "$marker" "$D2/login.log" 2>/dev/null; then
      fail "fallback marker '$marker' missing: $(tr '\n' ' ' < "$D2/login.log" 2>/dev/null)"
      return 1
    fi
  done
  if ! wait_in_list 20 "$D2/home" "$D2/cfg" -E '^  LOGIN-FB-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D2/home" "$D2/cfg"
    fail "a1 did not become live after the plain login fallback"
    return 1
  fi
  if ! wait_queue 6 "$D2/home" "$D2/cfg" 'd["tabs"][0]["paused"] is True and d["tabs"][0]["items"] and d["tabs"][0]["items"][0]["text"] == "queued across login fallback"'; then
    fail "queued prompt was lost across the plain login fallback: $(queue_json "$D2/home" "$D2/cfg" | head -c 400)"
    return 1
  fi
  if ! out="$(msg_cmd "$D2/home" "$D2/cfg" ask a1 "fallback ok" --timeout 10 2>&1)"; then
    fail "ask a1 after fallback failed: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if ! printf '%s\n' "$out" | grep -Fq "fake-reply: fallback ok"; then
    fail "a1 reply after fallback was wrong: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  msg_cmd "$D2/home" "$D2/cfg" queue resume --tab 1 >/dev/null 2>&1 || { fail "fallback queue resume failed"; return 1; }
  if ! wait_queue 10 "$D2/home" "$D2/cfg" 'd["tabs"][0]["items"] == []'; then
    fail "kept queued prompt was not sent after login fallback: $(queue_json "$D2/home" "$D2/cfg" | head -c 400)"
    return 1
  fi
  return 0
}

suite_project_tools() {
  local D="$WORK/project-tools"
  local root="$D/projects"
  local bin="$D/bin"
  mkdir -p "$D/work" "$root/oldproj" "$bin" "$D/emptyproc"
  printf '# ProjMap Notes\n\nA note taking app for projects with markdown notes and checklists.\n' > "$root/oldproj/README.md"
  cat > "$bin/fake-projmap" <<EOF
#!/bin/sh
printf 'called %s\n' "\$*" >> "$D/projmap-called"
EOF
  cat > "$bin/fake-lan-mouse" <<'EOF'
#!/bin/sh
cat <<'JSON'
{"schema":1,"transfer":{"enabled":true,"clipboard":true,"files":true,"auto_limit_mb":2048},"peer":{"name":"TEST-PC","ip":"10.0.0.9","connected":true}}
JSON
EOF
  cat > "$bin/fake-wl-copy" <<EOF
#!/bin/sh
printf '%s\n' "\$@" > "$D/wl-args"
cat > "$D/wl-stdin"
EOF
  chmod +x "$bin/fake-projmap" "$bin/fake-lan-mouse" "$bin/fake-wl-copy"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"TOOLS-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0 \
    "PROJMAP_ROOT=$root" "PROJMAP_BIN=$bin/fake-projmap" \
    "BUFFDECK_LAN_MOUSE_BIN=$bin/fake-lan-mouse" "BUFFDECK_WL_COPY_BIN=$bin/fake-wl-copy" \
    "BUFFDECK_PROC_ROOT=$D/emptyproc"
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 12 "$D/home" "$D/cfg" -E '^  TOOLS-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 tab did not become live"
    return 1
  fi
  # --check: overlap warning from an existing README, machine fit line, no folder.
  local out rc
  out="$(msg_cmd "$D/home" "$D/cfg" new-project notes-app --idea "project notes app with markdown checklists" --check 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "new-project --check failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if ! printf '%s\n' "$out" | grep -Fq "oldproj" || ! printf '%s\n' "$out" | grep -Fq "notes"; then
    fail "--check did not report the overlapping project: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if ! printf '%s\n' "$out" | grep -Fq "Machine fit:"; then
    fail "--check did not report the machine fit: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if [ -e "$root/notes-app" ]; then
    fail "--check created a folder"
    return 1
  fi
  # Windows fit from tools named in the idea; creation still makes the simple folder.
  local win_check
  win_check="$(msg_cmd "$D/home" "$D/cfg" new-project win-idea --idea "windows desktop app using powershell and visual studio" --check 2>&1)"
  if ! printf '%s\n' "$win_check" | grep -Fq "Windows PC"; then
    fail "--check did not suggest the Windows PC: $(printf '%s' "$win_check" | head -c 300)"
    return 1
  fi
  if [ -e "$root/win-idea" ]; then
    fail "windows --check created a folder"
    return 1
  fi
  if ! out="$(msg_cmd "$D/home" "$D/cfg" new-project idea-win --idea "windows desktop app using powershell" 2>&1)"; then
    fail "new-project with --idea failed: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if ! printf '%s\n' "$out" | grep -Fq "Windows PC"; then
    fail "new-project output did not include the Windows fit check: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if [ ! -d "$root/idea-win" ] || [ -n "$(ls -A "$root/idea-win" 2>/dev/null)" ]; then
    fail "new-project idea-win did not make an empty folder"
    return 1
  fi
  # ProjMap popup: the app launches PROJMAP_BIN detached.
  out="$(msg_cmd "$D/home" "$D/cfg" projmap 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "Opened ProjMap"; then
    fail "buffdeck-msg projmap failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  local i
  for i in $(seq 1 50); do
    [ -f "$D/projmap-called" ] && break
    sleep 0.1
  done
  if [ ! -f "$D/projmap-called" ]; then
    fail "ProjMap was not launched (no marker from fake PROJMAP_BIN)"
    return 1
  fi
  # Send to PC: file with a space goes on the shared clipboard as text/uri-list.
  printf 'hello windows\n' > "$D/my app.txt"
  if ! out="$(msg_cmd "$D/home" "$D/cfg" send-to-pc "$D/my app.txt" 2>&1)"; then
    fail "send-to-pc failed: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if ! printf '%s\n' "$out" | grep -Fq "TEST-PC"; then
    fail "send-to-pc output did not name the peer: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! grep -Fq -- "--type" "$D/wl-args" 2>/dev/null || ! grep -Fq "text/uri-list" "$D/wl-args" 2>/dev/null; then
    fail "wl-copy did not get --type text/uri-list: $(head -c 200 "$D/wl-args" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! grep -Fq "file://" "$D/wl-stdin" 2>/dev/null || ! grep -Fq "my%20app.txt" "$D/wl-stdin" 2>/dev/null; then
    fail "wl-copy stdin is not an encoded file URI: $(head -c 200 "$D/wl-stdin" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  local missing_out missing_rc
  missing_out="$(msg_cmd "$D/home" "$D/cfg" send-to-pc "$D/no-such-file" 2>&1)"
  missing_rc=$?
  if [ "$missing_rc" -eq 0 ] || ! printf '%s\n' "$missing_out" | grep -Fq "Path not found"; then
    fail "send-to-pc on a missing path should fail cleanly (exit $missing_rc): $(printf '%s' "$missing_out" | head -c 200)"
    return 1
  fi
  return 0
}

suite_threads() {
  local D="$WORK/threads"
  mkdir -p "$D/work"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"THR-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  local env_fast=(FAKE_FREEBUFF_READY_MS=500 FAKE_FREEBUFF_THINK_MS=200 FAKE_FREEBUFF_SLOW_MS=3000)
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0 "${env_fast[@]}"
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 15 "$D/home" "$D/cfg" -E '^  THR-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 tab did not become live"
    return 1
  fi

  # 1) First message starts a thread; a follow-up stays in the same thread.
  local out rc line tid tid2
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "thread first" --timeout 30 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: thread first"; then
    fail "ask a1 (thread start) failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  line="$(printf '%s\n' "$out" | grep -m1 '^#' || true)"
  tid="$(printf '%s\n' "$line" | sed -n 's/.* thread \([^ ]*\).*/\1/p')"
  if [ -z "$tid" ]; then
    fail "ask a1 printed no thread id: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" followup "$tid" "thread second" --timeout 30 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: thread second"; then
    fail "followup $tid failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! printf '%s\n' "$out" | grep -Fq "thread $tid"; then
    fail "followup reply did not stay in thread $tid: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" list --thread "$tid" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "#$tid" \
    || ! printf '%s\n' "$out" | grep -Fq "thread first" \
    || ! printf '%s\n' "$out" | grep -Fq "thread second" \
    || ! printf '%s\n' "$out" | grep -Fq "fake-reply: thread first" \
    || ! printf '%s\n' "$out" | grep -Fq "fake-reply: thread second"; then
    fail "list --thread $tid misses thread entries: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if msg_cmd "$D/home" "$D/cfg" list --thread "no-such-thread" >/dev/null 2>&1; then
    fail "list --thread with an unknown id should fail"
    return 1
  fi
  if ! python3 - "$D/cfg/messages.json" "$tid" <<'PY'
import json, sys
data = json.load(open(sys.argv[1]))
rows = [e for e in data.get("log", []) if e.get("thread_id") == sys.argv[2]]
if len(rows) != 2:
    sys.exit(f"want 2 log rows in thread {sys.argv[2]}, got {len(rows)}")
if not all(e.get("state") == "answered" for e in rows):
    sys.exit(f"thread rows are not answered: {rows}")
PY
  then
    fail "messages.json thread rows check failed"
    return 1
  fi

  # 2) --with-context adds the short handoff block from the sending tab.
  sleep 0.5
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "context probe" --with-context --timeout 30 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "[BuffDeck context] sender:" \
    || ! printf '%s\n' "$out" | grep -Fq "folder: $D/work"; then
    fail "--with-context handoff block missing (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi

  # 2b) Saved templates fill fields from key=value words; missing fields and
  #     unknown templates are refused before anything is sent.
  printf '[{"name":"review","text":"review {{project}} on {{branch}}"}]\n' > "$D/cfg/templates.json"
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 --template review project=deck branch=main --timeout 15 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: review deck on main"; then
    fail "ask --template failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 --template review project=deck --timeout 5 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$out" | grep -Fq "missing value for field: branch"; then
    fail "ask --template with a missing field was not refused (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 --template nope x=1 --timeout 5 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$out" | grep -Fqi "unknown template"; then
    fail "ask --template with an unknown name was not refused (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi

  # 2c) --file copies the file into the message inbox (mode 0600) and lists it
  #     in the thread timeline; bad files and more than 5 files are refused.
  printf 'hello attachment\n' > "$D/work/note.txt"
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "read this" --file "$D/work/note.txt" --timeout 15 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: read this"; then
    fail "ask --file failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  local fid ftid inbox fmode
  fid="$(printf '%s\n' "$out" | grep -m1 '^#' | sed -n 's/^#\([^ ]*\) .*/\1/p')"
  ftid="$(printf '%s\n' "$out" | grep -m1 '^#' | sed -n 's/.* thread \([^ ]*\).*/\1/p')"
  inbox="$D/cfg/inbox/$fid/note.txt"
  if [ -z "$fid" ] || [ ! -f "$inbox" ] || ! cmp -s "$D/work/note.txt" "$inbox"; then
    fail "attachment was not copied to the inbox ($inbox)"
    return 1
  fi
  fmode="$(stat -c %a "$inbox" 2>/dev/null || true)"
  if [ "$fmode" != "600" ]; then
    fail "attachment inbox file mode is '$fmode' (want 600)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" list --thread "$ftid" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "note.txt"; then
    fail "thread timeline does not list the attachment: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "missing" --file "$D/work/nope.txt" --timeout 5 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ]; then
    fail "--file with a missing file was not refused"
    return 1
  fi
  local i fargs
  for i in 1 2 3 4 5 6; do printf 'f%s\n' "$i" > "$D/work/f$i.txt"; done
  fargs=()
  for i in 1 2 3 4 5 6; do fargs+=(--file "$D/work/f$i.txt"); done
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "too many" "${fargs[@]}" --timeout 5 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$out" | grep -Fq "at most 5 files"; then
    fail "6 attachments were not refused (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 3) A team broadcasts one request per target and prints one summary.
  out="$(msg_cmd "$D/home" "$D/cfg" team add reviewers a1 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "@reviewers = a1"; then
    fail "team add failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! msg_cmd "$D/home" "$D/cfg" team list 2>&1 | grep -Fq "@reviewers = a1"; then
    fail "team list misses @reviewers"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" ask @reviewers "team ping" --timeout 30 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] \
    || ! printf '%s\n' "$out" | grep -Eq 'broadcast b[0-9a-f-]+: 1 answered, 0 pending, 0 failed' \
    || ! printf '%s\n' "$out" | grep -Fq "  a1: fake-reply: team ping"; then
    dump_list "$D/home" "$D/cfg"
    fail "ask @reviewers failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  tid2="$(python3 - "$D/cfg/messages.json" <<'PY'
import json, sys
data = json.load(open(sys.argv[1]))
rows = [e for e in data.get("log", []) if e.get("preview") == "team ping" and e.get("state") == "answered"]
if len(rows) != 1:
    sys.exit(f"want 1 answered broadcast rows, got {len(rows)}")
bids = {e.get("broadcast_id") for e in rows}
if len(bids) != 1 or "" in bids or None in bids:
    sys.exit(f"broadcast rows do not share one broadcast id: {bids}")
tids = {e.get("thread_id") for e in rows}
if len(tids) != 1 or "" in tids:
    sys.exit(f"broadcast legs do not have one thread each: {tids}")
print(next(iter(tids)))
PY
)" || { fail "broadcast rows in messages.json are wrong"; return 1; }
  out="$(msg_cmd "$D/home" "$D/cfg" list --thread "$tid2" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "broadcast: b"; then
    fail "broadcast thread timeline misses the broadcast id: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 4) Unknown teams and too many targets are refused with a clear message.
  out="$(msg_cmd "$D/home" "$D/cfg" ask @nope "x" --timeout 3 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$out" | grep -Fq "unknown team @nope"; then
    fail "unknown team was not refused (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" ask t1,t2,t3,t4,t5,t6,t7,t8,t9,t10,t11,t12,t13 "too many" --timeout 3 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$out" | grep -Fq "at most 12 targets"; then
    fail "13-target broadcast was not refused (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 5) team rm removes a team.
  if ! msg_cmd "$D/home" "$D/cfg" team rm reviewers >/dev/null 2>&1; then
    fail "team rm failed"
    return 1
  fi
  if ! msg_cmd "$D/home" "$D/cfg" team list 2>&1 | grep -Fq "no teams"; then
    fail "team list after rm does not say no teams"
    return 1
  fi

  # 6) A dropped attempt, a retry, and the final answer stay in one thread.
  #    Keep a1 busy with a slow turn so the second message is still pending when
  #    it is cancelled, then retried while a1 is busy, and answered after.
  out="$(BUFFDECK_SLOT=1 msg_cmd "$D/home" "$D/cfg" send a1 "slow: hold a1" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "send slow turn failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_in_list 5 "$D/home" "$D/cfg" -E '^  THR-PC/a1  .*\[working\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 did not start the slow turn"
    return 1
  fi
  out="$(BUFFDECK_SLOT=1 msg_cmd "$D/home" "$D/cfg" send a1 "retry probe" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "send retry probe failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  line="$(printf '%s\n' "$out" | grep -m1 '^#' || true)"
  local rid rtid newid
  rid="$(printf '%s\n' "$line" | sed -n 's/^#\([^ ]*\) thread .*/\1/p')"
  rtid="$(printf '%s\n' "$line" | sed -n 's/.* thread \([^ ]*\).*/\1/p')"
  if [ -z "$rid" ] || [ -z "$rtid" ]; then
    fail "send retry probe printed no id/thread: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" cancel "$rid" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "cancelled"; then
    fail "cancel $rid failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" retry "$rid" 2>&1)"
  rc=$?
  newid="$(printf '%s\n' "$out" | sed -n 's/^retried #[^ ]* as #\([^ ]*\) to .*/\1/p')"
  if [ "$rc" -ne 0 ] || [ -z "$newid" ] || [ "$newid" = "$rid" ]; then
    fail "retry $rid failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  local rdeadline=$(( $(now_ms) + 12000 ))
  while [ "$(now_ms)" -lt "$rdeadline" ]; do
    out="$(msg_cmd "$D/home" "$D/cfg" list --thread "$rtid" 2>&1 || true)"
    if printf '%s\n' "$out" | grep -Fq "fake-reply: retry probe"; then
      break
    fi
    sleep 0.25
  done
  if ! printf '%s\n' "$out" | grep -Fq "fake-reply: retry probe" \
    || ! printf '%s\n' "$out" | grep -Fq "dropped" \
    || ! printf '%s\n' "$out" | grep -Fq "cancelled by sender" \
    || ! printf '%s\n' "$out" | grep -Fq "retried as #$newid" \
    || ! printf '%s\n' "$out" | grep -Fq "retry probe"; then
    fail "thread $rtid misses drop, retry, or answer: $(printf '%s' "$out" | head -c 500)"
    return 1
  fi
  return 0
}

seed_desktop_hub() { # seed_desktop_hub <desk_dir>: desktop data with one finished thread
  local desk="$1" now
  now="$(date +%s)000"
  mkdir -p "$desk/projects/p1"
  cat > "$desk/state.json" <<JSON
{"authSessions":{"s1":{"user":{"email":"desk@example.com"}}},"projects":{"/work/aurora":{"name":"Aurora","location":"local"}}}
JSON
  cat > "$desk/projects/p1/project.json" <<'JSON'
{"projectPath":"/work/aurora","projectId":"p1","database":"desktop-v2.db"}
JSON
  python3 - "$desk/projects/p1/desktop-v2.db" "$now" <<'PY'
import sqlite3, sys
db, now = sys.argv[1], int(sys.argv[2])
c = sqlite3.connect(db)
c.execute("""CREATE TABLE threads (id TEXT PRIMARY KEY, title TEXT, model TEXT, reasoning_effort TEXT,
  created_at INTEGER, updated_at INTEGER, last_prompt_at INTEGER, turn_state TEXT, attention_reason TEXT,
  last_turn_outcome TEXT, branch TEXT, sidebar_archived_at INTEGER)""")
c.execute("INSERT INTO threads VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
  ("t-old", "Fix login flow", "claude-sonnet", "high", now - 7200, now - 7000, now - 7000, "idle", "", "finished", "main", 0))
c.commit()
c.close()
PY
}

desk_touch() { # desk_touch <desk_dir> working|finished: change the seeded desktop threads
  python3 - "$1/projects/p1/desktop-v2.db" "$2" "$(date +%s)000" <<'PY'
import sqlite3, sys
db, mode, now = sys.argv[1], sys.argv[2], int(sys.argv[3])
c = sqlite3.connect(db)
if mode == "working":
    c.execute("UPDATE threads SET turn_state='running', last_turn_outcome='', updated_at=?, last_prompt_at=? WHERE id='t-old'", (now, now))
    c.execute("INSERT OR REPLACE INTO threads VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
      ("t-new", "Write release notes", "claude-sonnet", "medium", now, now, now, "running", "", "", "main", 0))
elif mode == "finished":
    c.execute("UPDATE threads SET turn_state='idle', last_turn_outcome='finished', updated_at=?, last_prompt_at=? WHERE id='t-old'", (now, now))
c.commit()
c.close()
PY
}

seed_a2a_hub() { # seed_a2a_hub <hub>: small local mailbox for the AGENTS screen
  local hub="$1"
  mkdir -p "$hub/.git" "$hub/messages" "$hub/receipts/20261218T100000.000000Z-aaaa" "$hub/notes"
  printf '[core]\n\trepositoryformatversion = 0\n[a2a]\n\tagent = linux-buffy\n' > "$hub/.git/config"
  printf '%s\n' '{"seen":{"linux-buffy":["20261218T100000.000000Z-aaaa"]}}' > "$hub/.git/a2a-state.json"
  cat > "$hub/messages/20261218T100000.000000Z-aaaa.md" <<'MD'
---
id: 20261218T100000.000000Z-aaaa
from: windows-buffy
to: linux-buffy
date: 2026-12-18T10:00:00Z
type: task
priority: high
subject: check the queue
needs_reply: true
---

TASK: verify the prompt queue and reply with the result
MD
  cat > "$hub/messages/20261218T100500.000000Z-bbbb.md" <<'MD'
---
id: 20261218T100500.000000Z-bbbb
from: linux-buffy
to: windows-buffy
date: 2026-12-18T10:05:00Z
type: ask
priority: normal
subject: share the bench numbers
needs_reply: true
---

What did the scan bench show?
MD
  cat > "$hub/receipts/20261218T100000.000000Z-aaaa/windows-buffy.md" <<'MD'
---
message: 20261218T100000.000000Z-aaaa
agent: windows-buffy
kind: ack
date: 2026-12-18T10:01:00Z
---

on it
MD
  cat > "$hub/notes/team.md" <<'MD'
---
key: team
author: windows-buffy
updated: 2026-12-18T10:00:00Z
---

Use small cards and one accent per screen.
MD
}

ui_auto_import_on() { grep -Eq '"a2a_auto_import"[[:space:]]*:[[:space:]]*true' "$1/settings.json" 2>/dev/null; }

ui_auto_import_round() { # <cfg>: click AUTO-IMPORT (a few rows: native fonts shift the strip), then poll the saved setting
  local y
  for y in 329 338 346 352; do
    click_at 1050 "$y"
    retry_until 10 0.1 ui_auto_import_on "$1" && return 0
  done
  return 1
}

# sweep_pointer <log> <pattern> <secs> <y> <x...>: move the pointer across the
# given x positions on one row until the log shows <pattern>. Native Linux fonts
# are narrower than WSL fonts, so a chip's centre can shift by a few dozen px.
sweep_pointer() {
  local log="$1" pattern="$2" secs="$3" y="$4" x
  shift 4
  for x in "$@"; do
    move_pointer "$x" "$y"
    if wait_log_grep "$log" "$secs" "$pattern"; then return 0; fi
  done
  return 1
}

ui_capture_screen() { # ui_capture_screen <dir> <screen> <home> <cfg> <log> <png>: shot + size check; on the first blank or dead-sway miss relaunch with a fresh sway (updates main_pid in the caller) and return 1 to retry
  take_shot "$6" 10000 || { fail "grim failed on screen $2"; return 2; }
  info="$(check_png "$6" 10000 2>&1)" && return 0
  [ "$RETRY_TRY" -eq 1 ] || return 1
  # Blank capture or a dead sway: stop the app, start a fresh compositor,
  # relaunch the same screen, and take the shot once more.
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true
  rm -f "$4/ctl.env"
  if [ -n "${SWAY_PID:-}" ]; then
    kill "$SWAY_PID" 2>/dev/null || true
  fi
  start_sway "$1/sway-$2" || return 2
  if [ "$2" = "agents" ]; then
    launch_app "$3" "$4" "$5" BUFFDECK_DEV_NAV="$2" A2A_HUB="$1/agents-hub"
  else
    launch_app "$3" "$4" "$5" BUFFDECK_DEV_NAV="$2"
  fi
  main_pid="$LAST_PID"
  if ! wait_ctl "$4" 12; then
    fail "app did not start on screen $2: $(head -c 300 "$5" 2>/dev/null | tr '\n' ' ')"
    return 2
  fi
  sleep 1.5
  return 1
}

ui_plan_probe() { # ui_plan_probe <home> <cfg> <work>: PLAN click + build-create probe; 0 when the PLAN gate refuses it (sets plan_out/plan_rc/plan_last in the caller). Tries a few rows because the composer height shifts with the platform font.
  local y
  for y in 614 604 592 582; do
    click_at 151 "$y"
    sleep 0.5
    plan_out="$(msg_cmd "$1" "$2" build create "Plan probe $RETRY_TRY" --goal "goal" --folder "$3" --verify "true" 2>&1)"
    plan_rc=$?
    plan_last="exit $plan_rc: $(printf '%s' "$plan_out" | head -c 200)"
    if [ "$plan_rc" -ne 0 ] && printf '%s\n' "$plan_out" | grep -Fq "PLAN mode is on"; then
      return 0
    fi
  done
  return 1
}

ui_build_probe() { # ui_build_probe <home> <cfg> <work>: BUILD click + build-create probe; 0 when the build is created (sets plan_out/plan_rc/build_last in the caller). Tries a few rows because the composer height shifts with the platform font.
  local y
  for y in 591 600 614 582; do
    click_at 219 "$y"
    sleep 0.5
    plan_out="$(msg_cmd "$1" "$2" build create "Build probe $RETRY_TRY" --goal "goal" --folder "$3" --verify "true" 2>&1)"
    plan_rc=$?
    build_last="exit $plan_rc: $(printf '%s' "$plan_out" | head -c 200)"
    if [ "$plan_rc" -eq 0 ] && printf '%s\n' "$plan_out" | grep -Fq "build created"; then
      return 0
    fi
  done
  return 1
}

suite_ui() {
  local D="$WORK/ui"
  mkdir -p "$D"
  start_sway "$D" || return 1
  local screen hashes="" png info uniq main_pid rc
  for screen in deck code fleet agents stats history settings messages prompts visual; do
    local h="$D/$screen-home" c="$D/$screen-cfg" log="$D/$screen.log"
    mkdir -p "$h" "$c"
    write_settings "$c" '{"share_fleet":false,"freebuff_ack":false,"freebuff_automation_ack":false}'
    if [ "$screen" = "agents" ]; then
      seed_a2a_hub "$D/agents-hub"
    fi
    if [ "$screen" = "prompts" ] || [ "$screen" = "visual" ]; then
      # Seed saved queues and recovered prompts so PROMPTS and the VISUAL
      # saved-prompt strip render with real rows.
      cat > "$c/prompt_queue.json" <<'JSON'
{"version":1,"queues":[{"tab":0,"paused":false,"items":[{"id":1,"text":"audit the login flow and list the edge cases"},{"id":2,"text":"write the release notes"}]}]}
JSON
      cat > "$c/prompt_queue_recovery.json" <<'JSON'
{"version":1,"items":[{"text":"polish the README snippets and commit locally","removed_at":1797359354597,"tab":"a1 chat 2","reason":"cleared","batch":2},{"text":"run the full e2e suite","removed_at":1797359354597,"tab":"a1 chat 2","reason":"cleared","batch":2},{"text":"Pol","removed_at":1797320736086,"tab":"a1","reason":"deleted","batch":1}]}
JSON
    fi
    if [ "$screen" = "agents" ]; then
      seed_a2a_hub "$D/agents-hub"
    fi
    if [ "$screen" = "messages" ]; then
      # Seed one answered thread so the MESSAGES list and timeline render with data.
      cat > "$c/messages.json" <<'JSON'
{"log":[{"id":"mseed1","from":"TAB-PC/a1","target":"a2","preview":"first seeded prompt","state":"answered","note":"first seeded answer","at":1700000002000,"auto":true,"text":"first seeded prompt","target_raw":"a2","from_slot":0,"local_origin":true,"thread_id":"tseed-1","broadcast_id":"","created_ms":1700000000000},{"id":"mseed2","from":"TAB-PC/a1","target":"a2","preview":"second seeded prompt","state":"answered","note":"second seeded answer","at":1700000005000,"auto":true,"text":"second seeded prompt","target_raw":"a2","from_slot":0,"local_origin":true,"thread_id":"tseed-1","broadcast_id":"","created_ms":1700000003000}],"pending":[]}
JSON
    fi
    if [ "$screen" = "agents" ]; then
      launch_app "$h" "$c" "$log" BUFFDECK_DEV_NAV="$screen" A2A_HUB="$D/agents-hub"
    else
      launch_app "$h" "$c" "$log" BUFFDECK_DEV_NAV="$screen"
    fi
    main_pid="$LAST_PID"
    if ! wait_ctl "$c" 12; then
      fail "app did not start on screen $screen: $(head -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
      return 1
    fi
    sleep 1.5
    if ! kill -0 "$main_pid" 2>/dev/null; then
      fail "app exited on screen $screen: $(head -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
      return 1
    fi
    png="$D/$screen.png"
    retry_until 2 0 ui_capture_screen "$D" "$screen" "$h" "$c" "$log" "$png" || {
      rc=$?
      [ "$rc" -eq 1 ] && fail "screenshot for $screen is not usable: $info"
      return 1
    }
    printf '  %-9s %s\n' "$screen" "$info"
    hashes="$hashes $(sha256sum "$png" | cut -c1-16)"
    if [ "$screen" = "agents" ]; then
      # AUTO-IMPORT toggle sits in the TASK LOOP strip (saves to settings.json).
      VPTR="$D/vptr"
      if ! build_vptr "$D"; then
        fail "could not build the virtual pointer helper for the AUTO-IMPORT click"
        return 1
      fi
      retry_until 4 0 ui_auto_import_round "$c" || {
        fail "AUTO-IMPORT click did not save a2a_auto_import true: $(head -c 200 "$c/settings.json" 2>/dev/null | tr '\n' ' ')"
        return 1
      }
      printf '  %-9s %s\n' "auto-imp" "AUTO-IMPORT click saved a2a_auto_import true"
    fi
    kill "$main_pid" 2>/dev/null || true
    for _ in $(seq 1 30); do
      kill -0 "$main_pid" 2>/dev/null || break
      sleep 0.05
    done
    kill -9 "$main_pid" 2>/dev/null || true
    wait "$main_pid" 2>/dev/null || true
  done
  # New Project dialog render check: the debug hook fills the name and live
  # preflight checks fill the checks card.
  local dh="$D/newproj-home" dc="$D/newproj-cfg" droot="$D/projects"
  mkdir -p "$dh" "$dc" "$droot/oldproj"
  printf '# oldproj\nnotes app with markdown checklists\n' > "$droot/oldproj/README.md"
  launch_app "$dh" "$dc" "$D/newproj.log" BUFFDECK_DEV_NEWPROJ=notes-app "PROJMAP_ROOT=$droot"
  main_pid="$LAST_PID"
  if ! wait_ctl "$dc" 12; then
    fail "app did not start with the New Project dialog: $(head -c 300 "$D/newproj.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 2.0
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "app exited with the New Project dialog open: $(head -c 300 "$D/newproj.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  png="$D/newproj.png"
  if ! take_shot "$png"; then
    fail "grim failed on the New Project dialog"
    return 1
  fi
  if ! info="$(check_png "$png" 10000 2>&1)"; then
    fail "screenshot for the New Project dialog is not usable: $info"
    return 1
  fi
  printf '  %-9s %s\n' "newproj" "$info"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true
  uniq="$(printf '%s\n' $hashes | sort -u | wc -l | tr -d ' ')"
  if [ "$uniq" -lt 5 ]; then
    fail "screens look identical: only $uniq distinct screenshots out of 10"
    return 1
  fi
  echo "  screenshots: $uniq distinct images in $D/*.png"

  # VISUAL OVERVIEW + CHAT render check with one live fake CLI tab.
  local vh="$D/visual-home" vc="$D/visual-cfg" vw="$D/visual-work"
  mkdir -p "$vh" "$vc" "$vw"
  seed_login "$vh" "$vc" "alpha"
  write_settings "$vc" "{\"machine_name\":\"UI-PC\",\"last_cwd\":\"$vw\",\"share_fleet\":false}"
  launch_app "$vh" "$vc" "$D/visual.log" BUFFDECK_DEV_START=0 BUFFDECK_DEV_NAV=visual
  main_pid="$LAST_PID"
  if ! wait_ctl "$vc" 12; then
    fail "app did not start on VISUAL OVERVIEW: $(head -c 300 "$D/visual.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 2.2
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "app exited on VISUAL OVERVIEW: $(head -c 300 "$D/visual.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  png="$D/visual-live.png"
  if ! take_shot "$png"; then
    fail "grim failed on VISUAL OVERVIEW"
    return 1
  fi
  if ! info="$(check_png "$png" 10000 2>&1)"; then
    fail "screenshot for VISUAL OVERVIEW is not usable: $info"
    return 1
  fi
  printf '  %-9s %s\n' "visual" "$info"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # Graphical CHAT mode render check (composer + live session header).
  local gh="$D/chatview-home" gc="$D/chatview-cfg" gw="$D/chatview-work"
  mkdir -p "$gh" "$gc" "$gw"
  seed_login "$gh" "$gc" "alpha"
  write_settings "$gc" "{\"machine_name\":\"UI-PC\",\"last_cwd\":\"$gw\",\"share_fleet\":false}"
  launch_app "$gh" "$gc" "$D/chatview.log" BUFFDECK_DEV_START=0 BUFFDECK_DEV_NAV=visual FAKE_FREEBUFF_READY_MS=400 BUFFDECK_DEV_VISUAL_CHAT=1 BUFFDECK_DEV_CHAT_TEXT="preview prompt" BUFFDECK_DEV_CHAT_SEND_MS=900
  main_pid="$LAST_PID"
  if ! wait_ctl "$gc" 12; then
    fail "app did not start in CHAT view: $(head -c 300 "$D/chatview.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 2.2
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "app exited in CHAT view: $(head -c 300 "$D/chatview.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  png="$D/chatview.png"
  if ! take_shot "$png"; then
    fail "grim failed on CHAT view"
    return 1
  fi
  if ! info="$(check_png "$png" 10000 2>&1)"; then
    fail "screenshot for CHAT view is not usable: $info"
    return 1
  fi
  printf '  %-9s %s\n' "chatview" "$info"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # PLAN / BUILD guard check: PLAN wraps the prompt and refuses build writes;
  # clicking BUILD clears the gate and allows the same write.
  local ph="$D/plan-home" pc="$D/plan-cfg" pw="$D/plan-work" plan_out plan_rc turns_ok
  mkdir -p "$ph" "$pc" "$pw"
  seed_login "$ph" "$pc" "alpha"
  write_settings "$pc" "{\"machine_name\":\"UI-PC\",\"last_cwd\":\"$pw\",\"share_fleet\":false}"
  launch_app "$ph" "$pc" "$D/plan.log" BUFFDECK_DEV_START=0 BUFFDECK_DEV_NAV=visual FAKE_FREEBUFF_READY_MS=400 BUFFDECK_DEV_VISUAL_CHAT=1 BUFFDECK_DEV_CHAT_TEXT="plan this feature" BUFFDECK_DEV_CHAT_SEND_MS=5000 "FAKE_FREEBUFF_TURN_LOG=$D/plan-turns.jsonl"
  main_pid="$LAST_PID"
  if ! wait_ctl "$pc" 12; then
    fail "app did not start in CHAT view for the plan check: $(head -c 300 "$D/plan.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 2.2
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "app exited in CHAT view for the plan check: $(head -c 300 "$D/plan.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  # The PLAN/BUILD click can be dropped before the hit-test tree is ready (a
  # hover or focus change still alters pixels), so each mode is confirmed by
  # the control gate itself: retry the click and a build-create probe until
  # the gate refuses (PLAN) or allows (BUILD). Early probe builds only land in
  # the temp home ($ph/$pc/$pw).
  local plan_last
  retry_until 4 0 ui_plan_probe "$ph" "$pc" "$pw" || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "PLAN mode did not refuse a build write after 4 clicks at 151,614 ($plan_last)"
    return 1
  }
  if ! take_shot "$D/plan-on.png" || ! info="$(check_png "$D/plan-on.png" 10000 2>&1)"; then
    fail "PLAN mode screenshot is not usable: ${info:-grim failed}"
    return 1
  fi
  if cmp -s "$D/chatview.png" "$D/plan-on.png"; then
    fail "PLAN click did not change the CHAT view"
    return 1
  fi
  turns_ok=""
  for i in $(seq 1 80); do
    if [ -f "$D/plan-turns.jsonl" ] && grep -Fq "[PLAN MODE" "$D/plan-turns.jsonl" 2>/dev/null; then
      turns_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$turns_ok" ]; then
    fail "PLAN prompt prefix did not reach the fake CLI: $(head -c 300 "$D/plan-turns.jsonl" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  local build_last
  retry_until 4 0 ui_build_probe "$ph" "$pc" "$pw" || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "BUILD mode did not allow a build write after 4 clicks at 219,591 ($build_last)"
    return 1
  }
  printf '  %-9s %s\n' "plan-mode" "PLAN click wrapped the prompt and refused build writes; BUILD click allowed them ($info)"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # DP7 turn snapshot + UNDO TURN: a fake turn edits two files; a manual edit
  # made after the turn stays put while the untouched file is restored.
  local uh="$D/undo-home" uc="$D/undo-cfg" uw="$D/undo-work" ulog="$D/undo.log" upid undo_ok=""
  mkdir -p "$uh" "$uc" "$uw"
  git -C "$uw" init -q 2>/dev/null || { fail "git init failed for the snapshot check"; return 1; }
  printf 'before-a\n' > "$uw/a.txt"
  printf 'before-b\n' > "$uw/b.txt"
  seed_login "$uh" "$uc" "alpha"
  write_settings "$uc" "{\"machine_name\":\"UI-PC\",\"last_cwd\":\"$uw\",\"share_fleet\":false}"
  launch_app "$uh" "$uc" "$ulog" BUFFDECK_DEV_START=0 BUFFDECK_DEV_NAV=visual FAKE_FREEBUFF_READY_MS=400 BUFFDECK_DEV_VISUAL_CHAT=1 BUFFDECK_DEV_CHAT_TEXT="edit two files" BUFFDECK_DEV_CHAT_SEND_MS=1800 "FAKE_FREEBUFF_TURN_EDITS=a.txt=after-a;b.txt=after-b" BUFFDECK_DEV_CHAT_UNDO=1 BUFFDECK_DEV_CHAT_UNDO_DELAY_MS=5000
  upid="$LAST_PID"
  if ! wait_ctl "$uc" 12; then
    fail "snapshot app did not start in CHAT view: $(head -c 300 "$ulog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  for i in $(seq 1 80); do
    if grep -Fq "turn snapshot active:" "$ulog" 2>/dev/null \
      && grep -Fq "changed=2" "$ulog" 2>/dev/null \
      && grep -Fq "turn snapshot finalized:" "$ulog" 2>/dev/null; then
      undo_ok=1
      break
    fi
    sleep 0.1
  done
  if [ -z "$undo_ok" ]; then
    fail "turn snapshot did not capture and finalize two changed files: $(tail -c 500 "$ulog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if [ "$(cat "$uw/a.txt" 2>/dev/null)" != "after-a" ] || [ "$(cat "$uw/b.txt" 2>/dev/null)" != "after-b" ]; then
    fail "fake turn edits were not in place before undo (a=$(cat "$uw/a.txt" 2>/dev/null), b=$(cat "$uw/b.txt" 2>/dev/null))"
    return 1
  fi
  printf 'manual-b\n' > "$uw/b.txt"
  undo_ok=""
  for i in $(seq 1 110); do
    if grep -Fq "turn snapshot undone:" "$ulog" 2>/dev/null \
      && grep -Fq "restored=1 skipped=1 failed=0" "$ulog" 2>/dev/null; then
      undo_ok=1
      break
    fi
    sleep 0.1
  done
  if [ -z "$undo_ok" ] || ! grep -Fq "skipped_files=b.txt:changed since the turn" "$ulog" 2>/dev/null; then
    fail "UNDO TURN did not restore one file and skip the manually edited one: $(tail -c 600 "$ulog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if [ "$(cat "$uw/a.txt" 2>/dev/null)" != "before-a" ] || [ "$(cat "$uw/b.txt" 2>/dev/null)" != "manual-b" ]; then
    fail "UNDO TURN left the wrong files (a=$(cat "$uw/a.txt" 2>/dev/null), b=$(cat "$uw/b.txt" 2>/dev/null))"
    return 1
  fi
  sleep 0.5
  if ! take_shot "$D/undo.png" || ! info="$(check_png "$D/undo.png" 5000 1280 720 2>&1)"; then
    fail "UNDO TURN screenshot is not usable: ${info:-grim failed}"
    return 1
  fi
  printf '  %-9s %s\n' "snapshot" "fake turn changed 2 files; UNDO TURN restored a.txt and left manually edited b.txt alone ($info)"
  kill "$upid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$upid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$upid" 2>/dev/null || true
  wait "$upid" 2>/dev/null || true

  # Multi-chat deck render check: primary chat + 2 extra chats in the strip.
  local ch="$D/chats-home" cc="$D/chats-cfg" cw="$D/chats-work"
  mkdir -p "$ch" "$cc" "$cw"
  seed_login "$ch" "$cc" "alpha"
  write_settings "$cc" "{\"machine_name\":\"UI-PC\",\"last_cwd\":\"$cw\",\"share_fleet\":false}"
  launch_app "$ch" "$cc" "$D/chats.log" BUFFDECK_DEV_START=0 BUFFDECK_DEV_EXTRA=2
  main_pid="$LAST_PID"
  if ! wait_ctl "$cc" 12; then
    fail "app did not start on the multi-chat deck: $(head -c 300 "$D/chats.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 2.2
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "app exited on the multi-chat deck: $(head -c 300 "$D/chats.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  png="$D/chats.png"
  if ! take_shot "$png"; then
    fail "grim failed on the multi-chat deck"
    return 1
  fi
  if ! info="$(check_png "$png" 10000 2>&1)"; then
    fail "screenshot for the multi-chat deck is not usable: $info"
    return 1
  fi
  printf '  %-9s %s\n' "chats" "$info"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # Brain dialog render check: account chips, status, input with text.
  local bh="$D/brain-home" bc="$D/brain-cfg" bw="$D/brain-work"
  mkdir -p "$bh" "$bc" "$bw"
  seed_login "$bh" "$bc" "alpha"
  write_settings "$bc" "{\"machine_name\":\"UI-PC\",\"last_cwd\":\"$bw\",\"share_fleet\":false,\"brain_enabled\":true,\"brain_account\":0,\"brain_interval_secs\":45}"
  launch_app "$bh" "$bc" "$D/brain.log" BUFFDECK_DEV_START=0 BUFFDECK_DEV_BRAIN=1 BUFFDECK_DEV_BRAIN_TEXT="check what a1 is doing and plan the next step"
  main_pid="$LAST_PID"
  if ! wait_ctl "$bc" 12; then
    fail "app did not start with the Brain dialog: $(head -c 300 "$D/brain.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 2.0
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "app exited with the Brain dialog open: $(head -c 300 "$D/brain.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  png="$D/brain.png"
  if ! take_shot "$png"; then
    fail "grim failed on the Brain dialog"
    return 1
  fi
  if ! info="$(check_png "$png" 10000 2>&1)"; then
    fail "screenshot for the Brain dialog is not usable: $info"
    return 1
  fi
  printf '  %-9s %s\n' "brain" "$info"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # Shortcut remapping in CONFIG: remap via the startup hook, refuse a conflict
  # on the same config, and take a tall screenshot of the shortcuts card.
  sway_cmd -t command "output * resolution 1280x8000" || { fail "resize for shortcuts failed"; return 1; }
  local kh="$D/keys-home" kc="$D/keys-cfg" kh2="$D/keys2-home" klog="$D/keys.log" klog2="$D/keys2.log"
  local kwait="" kcount
  mkdir -p "$kh" "$kc" "$kh2"
  write_settings "$kc" '{"machine_name":"UI-KEYS","share_fleet":false,"freebuff_ack":false,"freebuff_automation_ack":false}'
  launch_app "$kh" "$kc" "$klog" BUFFDECK_DEV_NAV=settings BUFFDECK_DEV_SETTINGS_ADV=1 "BUFFDECK_DEV_KEYMAP_REMAP=open-palette=Ctrl+Alt+P"
  main_pid="$LAST_PID"
  if ! wait_ctl "$kc" 12; then
    fail "shortcut app did not start: $(head -c 300 "$klog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  for i in $(seq 1 24); do
    if grep -Fq "dev keymap evidence: action=open-palette key=Ctrl+Alt+P ok=true err=" "$klog" 2>/dev/null; then
      kwait=1
      break
    fi
    sleep 0.2
  done
  if [ -z "$kwait" ] || ! grep -Fq '"open-palette": "ctrl-alt-p"' "$kc/keymap.json" 2>/dev/null; then
    fail "shortcut remap did not save keymap.json: $(tail -c 300 "$klog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 0.8
  if ! take_shot "$D/shortcuts.png"; then
    fail "grim failed on the CONFIG shortcuts screen"
    return 1
  fi
  if ! info="$(check_png "$D/shortcuts.png" 10000 1280 8000 2>&1)"; then
    fail "shortcuts screenshot is not usable: $info"
    return 1
  fi
  case "$info" in
    1280x8000*) ;;
    *) fail "shortcuts screenshot is $info (want 1280x8000)"; return 1 ;;
  esac
  printf '  %-9s %s\n' "keys" "shortcut remap saved keymap.json; tall CONFIG shortcuts.png captured ($info)"
  kill "$main_pid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # Conflict refusal: Go to CODE already uses Ctrl+Alt+P via the saved override / registry.
  launch_app "$kh2" "$kc" "$klog2" BUFFDECK_DEV_NAV=settings "BUFFDECK_DEV_KEYMAP_REMAP=go-code=Ctrl+Alt+P"
  main_pid="$LAST_PID"
  if ! wait_ctl "$kc" 12; then
    fail "shortcut conflict app did not start: $(head -c 300 "$klog2" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  kwait=""
  for i in $(seq 1 24); do
    if grep -Fq "dev keymap evidence: action=go-code key=Ctrl+Alt+P ok=false" "$klog2" 2>/dev/null; then
      kwait=1
      break
    fi
    sleep 0.2
  done
  kcount="$(grep -Fc '"go-code"' "$kc/keymap.json" 2>/dev/null || true)"
  if [ -z "$kwait" ] || [ "$kcount" != "0" ] || ! grep -Fq '"open-palette": "ctrl-alt-p"' "$kc/keymap.json" 2>/dev/null; then
    fail "shortcut conflict was not refused cleanly: $(tail -c 300 "$klog2" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  printf '  %-9s %s\n' "keys-conflict" "conflicting remap was refused and keymap.json stayed unchanged"
  kill "$main_pid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  return 0
}

suite_restart() {
  local D="$WORK/restart"
  mkdir -p "$D/work"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"RST-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  launch_app "$D/home" "$D/cfg" "$D/app1.log"
  local app1="$LAST_PID"
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app1.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  # Send to a1 (not live yet): the router queues it and asks the app to start a1's
  # tab. Kill the app before the tab settles (2.6 s), so the message is still pending
  # when the app exits.
  local out rc id i
  # The control server can accept requests before the startup account scan
  # finishes (slow starts), so retry only the "unknown target" answer; the
  # app is killed right after the first accepted send.
  for i in $(seq 1 24); do
    out="$(msg_cmd "$D/home" "$D/cfg" send a1 "restart probe" 2>&1)"
    rc=$?
    [ "$rc" -eq 0 ] && break
    printf '%s' "$out" | grep -Fq "unknown target 'a1'" || break
    sleep 0.25
  done
  if [ "$rc" -ne 0 ]; then
    fail "send a1 failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  id="$(printf '%s\n' "$out" | sed -n 's/.*#\([^ ]*\) .*/\1/p' | head -1)"
  if [ -z "$id" ]; then
    fail "no message id in send output: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  kill -9 "$app1" 2>/dev/null || true
  wait "$app1" 2>/dev/null || true
  # The dead app leaves its fake CLI children behind (no shutdown hook yet).
  stop_fakes_of "$D/cfg"
  if ! grep -Fq "\"$id\"" "$D/cfg/messages.json" 2>/dev/null; then
    fail "pending message #$id was not saved to messages.json before exit"
    return 1
  fi

  # Restart the app: saved pending rows become dropped with a clear reason.
  launch_app "$D/home" "$D/cfg" "$D/app2.log" BUFFDECK_DEV_START=0
  wait_ctl "$D/cfg" 12 || { fail "app did not restart: $(head -c 300 "$D/app2.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 8 "$D/home" "$D/cfg" -F "BuffDeck restarted before a reply arrived"; then
    dump_list "$D/home" "$D/cfg"
    fail "pending message did not become dropped on restart"
    return 1
  fi
  if ! list_out "$D/home" "$D/cfg" | grep -Fq -- "\"restart probe\""; then
    dump_list "$D/home" "$D/cfg"
    fail "dropped row lost the message text"
    return 1
  fi

  # Retry the dropped message: a1's tab starts (fake CLI), answers, and the reply lands.
  out="$(msg_cmd "$D/home" "$D/cfg" retry "$id" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "retry #$id failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_in_list 25 "$D/home" "$D/cfg" -E 'answered .*fake-reply: restart probe'; then
    dump_list "$D/home" "$D/cfg"
    fail "retried message got no answer"
    return 1
  fi
  if ! grep -Fq '"retried"' "$D/cfg/messages.json" 2>/dev/null; then
    fail "old dropped entry was not marked retried in messages.json"
    return 1
  fi
  return 0
}

free_ports() { # prints two free TCP ports
  python3 - <<'PY'
import socket
socks, ports = [], []
for _ in range(2):
    s = socket.socket()
    s.bind(("0.0.0.0", 0))
    ports.append(s.getsockname()[1])
    socks.append(s)
print(ports[0], ports[1])
PY
}

suite_lan() {
  local D="$WORK/lan"
  mkdir -p "$D/a/work" "$D/b/work"
  start_sway "$D" || return 1
  local P1 P2
  read -r P1 P2 <<< "$(free_ports)"
  if [ -z "${P1:-}" ] || [ -z "${P2:-}" ]; then
    fail "could not pick two free loopback ports"
    return 1
  fi
  seed_login "$D/a/home" "$D/a/cfg" "alpha"
  seed_login "$D/b/home" "$D/b/cfg" "beta"
  write_settings "$D/a/cfg" "{\"machine_name\":\"PC-A\",\"share_fleet\":true,\"fleet_port\":$P1,\"peers\":[\"127.0.0.1:$P2\"],\"last_cwd\":\"$D/a/work\"}"
  write_settings "$D/b/cfg" "{\"machine_name\":\"PC-B\",\"share_fleet\":true,\"fleet_port\":$P2,\"peers\":[\"127.0.0.1:$P1\"],\"last_cwd\":\"$D/b/work\"}"

  # Longer fake turn time so a second ask that arrives 0.5 s after the first lands on
  # a busy tab (the fake still processes prompts one at a time).
  launch_app "$D/a/home" "$D/a/cfg" "$D/a/app.log" BUFFDECK_DEV_START=0 \
    FAKE_FREEBUFF_THINK_MS=800 FAKE_FREEBUFF_TURN_LOG="$D/a/turns.jsonl"
  local app_a="$LAST_PID"
  launch_app "$D/b/home" "$D/b/cfg" "$D/b/app.log" BUFFDECK_DEV_START=0 \
    FAKE_FREEBUFF_THINK_MS=800 FAKE_FREEBUFF_TURN_LOG="$D/b/turns.jsonl"
  local app_b="$LAST_PID"
  wait_ctl "$D/a/cfg" 12 || { fail "instance A did not start: $(head -c 300 "$D/a/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  wait_ctl "$D/b/cfg" 12 || { fail "instance B did not start: $(head -c 300 "$D/b/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }

  # Both sides see each other (fleet snapshot poll) and have their a1 tab live.
  if ! wait_in_list 15 "$D/a/home" "$D/a/cfg" -E '^  PC-B/a1  .*\[(idle|working)\]'; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "PC-A does not see PC-B/a1 online (fleet poll)"
    return 1
  fi
  if ! wait_in_list 15 "$D/b/home" "$D/b/cfg" -E '^  PC-A/a1  .*\[(idle|working)\]'; then
    dump_list "$D/b/home" "$D/b/cfg"
    fail "PC-B does not see PC-A/a1 online (fleet poll)"
    return 1
  fi

  # 0) Pair A and B once with a 6-digit code; no shared key is typed again.
  local out rc pcode
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" pair-show 2>&1)"
  rc=$?
  pcode="$(printf '%s\n' "$out" | sed -n 's/^pairing code: //p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$pcode" ]; then
    fail "pair-show failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  # A wrong code is refused with a clear reason and does not consume the offer.
  local wrong="000000"
  [ "$pcode" = "000000" ] && wrong="000001"
  out="$(msg_cmd "$D/b/home" "$D/b/cfg" pair PC-A "$wrong" 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$out" | grep -Eqi "wrong|expired|code|pair"; then
    fail "wrong pairing code was not refused (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/b/home" "$D/b/cfg" pair PC-A "$pcode" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "paired with PC-A"; then
    fail "pair PC-A failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! python3 - "$D/a/cfg/peers.json" "$D/b/cfg/peers.json" <<'PY'
import json, os, stat, sys
a = json.load(open(sys.argv[1]))
b = json.load(open(sys.argv[2]))
na = [p["name"] for p in a.get("peers", [])]
nb = [p["name"] for p in b.get("peers", [])]
if "PC-B" not in na:
    sys.exit(f"PC-A has no paired peer PC-B: {na}")
if "PC-A" not in nb:
    sys.exit(f"PC-B has no paired peer PC-A: {nb}")
ka = [p["key_hex"] for p in a["peers"] if p["name"] == "PC-B"][0]
kb = [p["key_hex"] for p in b["peers"] if p["name"] == "PC-A"][0]
if len(ka) != 64 or ka != kb:
    sys.exit("the two PCs did not derive the same per-peer key")
for path in sys.argv[1:]:
    if stat.S_IMODE(os.stat(path).st_mode) != 0o600:
        sys.exit(f"{path} mode is not 0600")
PY
  then
    fail "peers.json check failed after pairing"
    return 1
  fi
  # An unpaired host cannot post /msg even when SHARE ON LAN is on (403).
  out="$(python3 - "$P2" <<'PY'
import http.client, json, sys
port = int(sys.argv[1])
body = json.dumps({"id": "unpaired1", "slot": 0, "text": "sneak", "from_label": "X/a1", "from_pc": "PC-X", "reply_url": "http://127.0.0.1:1"})
c = http.client.HTTPConnection("127.0.0.1", port, timeout=4)
c.request("POST", "/msg", body, {"Content-Type": "application/json", "X-BuffDeck-Peer": "PC-X", "X-BuffDeck-Ts": "1", "X-BuffDeck-Nonce": "n", "X-BuffDeck-Sig": "00"})
r = c.getresponse()
data = r.read().decode()
print(r.status, data)
PY
)"
  case "$out" in
    403*) ;;
    *) fail "unpaired /msg was not refused with 403: $(printf '%s' "$out" | head -c 200)"; return 1 ;;
  esac
  # /fleet stays readable for discovery without pairing.
  if ! python3 - "$P2" <<'PY'
import sys, urllib.request
try:
    data = urllib.request.urlopen(f"http://127.0.0.1:{sys.argv[1]}/fleet", timeout=4).read().decode()
    assert "PC-B" in data, "snapshot misses PC-B"
except Exception as e:
    sys.exit(str(e))
PY
  then
    fail "/fleet is not readable without pairing"
    return 1
  fi
  # Neither settings.json keeps a msg_key.
  for cfg in "$D/a/cfg" "$D/b/cfg"; do
    if grep -q '"msg_key"' "$cfg/settings.json" 2>/dev/null; then
      fail "settings.json still has msg_key ($cfg)"
      return 1
    fi
  done

  # 1) A asks B.
  local out rc
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" ask PC-B/a1 "lan ping one" --timeout 20 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: lan ping one"; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "A -> PC-B/a1 ask failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_in_list 8 "$D/a/home" "$D/a/cfg" -E 'answered .*fake-reply: lan ping one'; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "A's list misses the answered row for the LAN ask"
    return 1
  fi
  if ! wait_in_list 8 "$D/b/home" "$D/b/cfg" -E 'answered .*fake-reply: lan ping one'; then
    dump_list "$D/b/home" "$D/b/cfg"
    fail "B's list misses the answered row for the LAN ask"
    return 1
  fi

  # 2) B asks A.
  out="$(msg_cmd "$D/b/home" "$D/b/cfg" ask PC-A/a1 "lan ping two" --timeout 20 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: lan ping two"; then
    dump_list "$D/b/home" "$D/b/cfg"
    fail "B -> PC-A/a1 ask failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_in_list 8 "$D/a/home" "$D/a/cfg" -E 'answered .*fake-reply: lan ping two'; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "A's list misses the answered row for the reply from B"
    return 1
  fi

  # 3) Two asks in parallel to the same busy tab: each prompt gets its own answer.
  local j1 j2 r1 r2
  msg_cmd "$D/a/home" "$D/a/cfg" ask PC-B/a1 "busy one" --timeout 25 > "$D/busy1.out" 2>&1 &
  j1=$!
  msg_cmd "$D/a/home" "$D/a/cfg" ask PC-B/a1 "busy two" --timeout 25 > "$D/busy2.out" 2>&1 &
  j2=$!
  wait "$j1"; r1=$?
  wait "$j2"; r2=$?
  if [ "$r1" -ne 0 ] || ! grep -Fq "fake-reply: busy one" "$D/busy1.out"; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "busy ask 1 failed (exit $r1): $(head -c 200 "$D/busy1.out" | tr '\n' ' ')"
    return 1
  fi
  if [ "$r2" -ne 0 ] || ! grep -Fq "fake-reply: busy two" "$D/busy2.out"; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "busy ask 2 failed (exit $r2): $(head -c 200 "$D/busy2.out" | tr '\n' ' ')"
    return 1
  fi

  # 4) Cancel a pending remote message from the sender side.
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" send PC-B/a1 "cancel me" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "send to PC-B/a1 failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  local cid
  cid="$(printf '%s\n' "$out" | sed -n 's/.*#\([^ ]*\) .*/\1/p' | head -1)"
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" cancel "$cid" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "cancel #$cid failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! wait_in_list 6 "$D/a/home" "$D/a/cfg" -F "cancelled by sender"; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "cancelled message is not shown as dropped"
    return 1
  fi

  # 5) A message to a peer whose port is closed is queued and retried. When B is
  #    back, the queued message is delivered and answered with no manual retry.
  kill -9 "$app_b" 2>/dev/null || true
  wait "$app_b" 2>/dev/null || true
  stop_fakes_of "$D/b/cfg"
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" send PC-B/a1 "offline probe" --hold 10m 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "send to an offline peer should queue (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  local qid
  qid="$(printf '%s\n' "$out" | sed -n 's/.*#\([^ ]*\) .*/\1/p' | head -1)"
  if [ -z "$qid" ]; then
    fail "queued send printed no message id: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! list_out "$D/a/home" "$D/a/cfg" | grep -F '"offline probe"' | grep -Fq "QUEUED"; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "queued outgoing message is not shown as QUEUED in buffdeck-msg list"
    return 1
  fi
  # Wait until A has really marked PC-B offline (fresh poll), then bring B back.
  if ! wait_in_list 10 "$D/a/home" "$D/a/cfg" -E 'Peer: PC-B .*offline'; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "PC-A never marked the dead PC-B offline"
    return 1
  fi
  # 5b) A broadcast with one live target and one offline target gives a partial
  #     summary and exit 2.
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" team add partial a1,PC-B/a1 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "team add partial failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" ask @partial "partial probe" --timeout 5 2>&1)"
  rc=$?
  if [ "$rc" -ne 2 ] \
    || ! printf '%s\n' "$out" | grep -Eq 'broadcast b[0-9a-f-]+: 1 answered, 1 pending, 0 failed' \
    || ! printf '%s\n' "$out" | grep -Fq "  a1: fake-reply: partial probe" \
    || ! printf '%s\n' "$out" | grep -Fq "  PC-B/a1: pending"; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "ask @partial with one offline target gave the wrong result (exit $rc): $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  launch_app "$D/b/home" "$D/b/cfg" "$D/b/app2.log" BUFFDECK_DEV_START=0 \
    FAKE_FREEBUFF_THINK_MS=800 FAKE_FREEBUFF_TURN_LOG="$D/b/turns.jsonl"
  app_b="$LAST_PID"
  wait_ctl "$D/b/cfg" 12 || { fail "instance B did not restart: $(head -c 300 "$D/b/app2.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 20 "$D/a/home" "$D/a/cfg" -E '^  PC-B/a1  .*\[(idle|working)\]'; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "PC-A does not see restarted PC-B/a1 online (queued delivery)"
    return 1
  fi
  if ! wait_in_list 60 "$D/a/home" "$D/a/cfg" -E 'answered .*fake-reply: offline probe'; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "queued LAN message #$qid was not delivered and answered after PC-B came back"
    return 1
  fi
  # The queued partial broadcast is delivered too. Both PCs must keep the
  # sender's thread id and broadcast id for queued messages.
  if ! wait_in_list 20 "$D/b/home" "$D/b/cfg" -E 'answered .*fake-reply: partial probe'; then
    dump_list "$D/b/home" "$D/b/cfg"
    fail "queued broadcast leg was not answered on PC-B after it came back"
    return 1
  fi
  if ! wait_in_list 20 "$D/a/home" "$D/a/cfg" -E 'answered .*fake-reply: partial probe'; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "PC-A misses the late answer to the queued broadcast leg"
    return 1
  fi
  if ! python3 - "$D/a/cfg/messages.json" "$D/b/cfg/messages.json" <<'PY'
import json, sys

def rows(path, preview, remote):
    # On A pick the outgoing leg to PC-B/a1; on B pick the incoming leg on a1.
    data = json.load(open(path))
    return [
        e
        for e in data.get("log", [])
        if e.get("preview") == preview
        and e.get("state") == "answered"
        and ("/" in (e.get("target") or "")) == remote
    ]

for preview in ("offline probe", "partial probe"):
    a = rows(sys.argv[1], preview, True)
    b = rows(sys.argv[2], preview, False)
    if len(a) != 1 or len(b) != 1:
        sys.exit(f"want one answered {preview!r} row on each PC, got {len(a)} and {len(b)}")
    if not a[0].get("thread_id") or a[0].get("thread_id") != b[0].get("thread_id"):
        sys.exit(
            f"{preview}: thread ids differ: A={a[0].get('thread_id')} B={b[0].get('thread_id')}"
        )
    if preview == "partial probe":
        if not a[0].get("broadcast_id") or a[0].get("broadcast_id") != b[0].get("broadcast_id"):
            sys.exit(
                f"partial probe: broadcast ids differ: A={a[0].get('broadcast_id')} B={b[0].get('broadcast_id')}"
            )
PY
  then
    fail "queued LAN message lost its thread id or broadcast id on the receiving PC"
    return 1
  fi
  return 0
}

suite_lifecycle() {
  local D="$WORK/lifecycle"
  mkdir -p "$D/work"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"LC-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  local fast_env=(FAKE_FREEBUFF_READY_MS=500 FAKE_FREEBUFF_THINK_MS=200)
  local out rc i p alive

  # Verify a second app cannot take over the active chat.
  launch_app "$D/home" "$D/cfg" "$D/app1.log" BUFFDECK_DEV_START=0 "${fast_env[@]}"
  local app1="$LAST_PID"
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app1.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 15 "$D/home" "$D/cfg" -E '^  LC-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "a1 tab did not become live"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "lifecycle one" --timeout 20 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: lifecycle one"; then
    dump_list "$D/home" "$D/cfg"
    fail "ask a1 failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  local env_before
  env_before="$(cat "$D/cfg/ctl.env" 2>/dev/null || true)"
  launch_app "$D/home" "$D/cfg" "$D/app2.log" BUFFDECK_DEV_START=0
  local app2="$LAST_PID" exited=0
  for i in $(seq 1 100); do
    if ! kill -0 "$app2" 2>/dev/null; then exited=1; break; fi
    sleep 0.05
  done
  if [ "$exited" -ne 1 ]; then
    fail "second launch did not exit at once"
    return 1
  fi
  wait "$app2" 2>/dev/null; rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "second launch exited $rc (want 0): $(head -c 200 "$D/app2.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! grep -Fq "BuffDeck is already running" "$D/app2.log" 2>/dev/null; then
    fail "second launch did not print 'BuffDeck is already running': $(head -c 200 "$D/app2.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if [ "$(cat "$D/cfg/ctl.env" 2>/dev/null || true)" != "$env_before" ]; then
    fail "second launch changed ctl.env"
    return 1
  fi
  if ! list_out "$D/home" "$D/cfg" | grep -Fq "LC-PC/a1"; then
    fail "first instance stopped answering buffdeck-msg list"
    return 1
  fi

  # 2) Close the window: clean shutdown stops the tabs, removes ctl.env and the
  #    lock, and writes restore.json with the chat and their chat ids.
  wait_window 8 || { fail "BuffDeck window did not appear before the close check"; return 1; }
  if ! sway_cmd -t command '[app_id="buffdeck"] kill'; then
    fail "swaymsg could not close the BuffDeck window"
    return 1
  fi
  for i in $(seq 1 120); do
    if ! kill -0 "$app1" 2>/dev/null; then break; fi
    sleep 0.05
  done
  if kill -0 "$app1" 2>/dev/null; then
    fail "app did not exit after the window closed"
    return 1
  fi
  wait "$app1" 2>/dev/null || true
  for i in $(seq 1 80); do
    alive=0
    if [ -f "$D/cfg/fake-pids" ]; then
      while IFS= read -r p; do
        [ -n "$p" ] || continue
        if kill -0 "$p" 2>/dev/null; then alive=1; fi
      done < "$D/cfg/fake-pids"
    fi
    [ "$alive" -eq 0 ] && break
    sleep 0.05
  done
  if [ "$alive" -ne 0 ]; then
    fail "fake CLI child processes are still alive after the window closed"
    return 1
  fi
  if [ -e "$D/cfg/ctl.env" ]; then fail "ctl.env was not removed on shutdown"; return 1; fi
  if [ -e "$D/cfg/instance.lock" ]; then fail "instance.lock was not removed on shutdown"; return 1; fi

  local chat1 ids
  ids="$(python3 - "$D/cfg/restore.json" 2>&1 <<'PY'
import json, sys
try:
    data = json.load(open(sys.argv[1]))
except Exception as e:
    sys.exit(f"cannot read restore.json: {e}")
tabs = sorted(data.get("tabs", []), key=lambda t: t.get("slot", 0))
if [t.get("slot") for t in tabs] != [0]:
    sys.exit(f"restore.json does not list only slot 0: {data}")
ids = [t.get("chat_id") or "" for t in tabs]
if not ids[0]:
    sys.exit(f"restore.json tabs have no chat ids: {data}")
print(ids[0])
PY
)" || { fail "restore.json check failed: $(printf '%s' "$ids" | head -c 300)"; return 1; }
  read -r chat1 <<< "$ids"

  # 2b) Open and close without restoring: the unaccepted offer must stay.
  local saved_restore
  saved_restore="$(cat "$D/cfg/restore.json" 2>/dev/null || true)"
  launch_app "$D/home" "$D/cfg" "$D/app2b.log"
  local app2b="$LAST_PID"
  wait_ctl "$D/cfg" 12 || { fail "app did not start for the offer-kept check: $(head -c 300 "$D/app2b.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  wait_window 8 || { fail "BuffDeck window did not appear (offer-kept check)"; return 1; }
  if ! sway_cmd -t command '[app_id="buffdeck"] kill'; then
    fail "swaymsg could not close the BuffDeck window (offer-kept check)"
    return 1
  fi
  for i in $(seq 1 120); do
    if ! kill -0 "$app2b" 2>/dev/null; then break; fi
    sleep 0.05
  done
  if kill -0 "$app2b" 2>/dev/null; then
    fail "app did not exit after closing (offer-kept check)"
    return 1
  fi
  wait "$app2b" 2>/dev/null || true
  if [ "$(cat "$D/cfg/restore.json" 2>/dev/null || true)" != "$saved_restore" ]; then
    fail "closing without restoring changed or removed restore.json"
    return 1
  fi

  # 3) Relaunch and click RESTORE SESSION (dev hook): the chat come back with
  #    their chat ids and still answer messages.
  launch_app "$D/home" "$D/cfg" "$D/app3.log" BUFFDECK_DEV_RESTORE=1 "${fast_env[@]}"
  local app3="$LAST_PID"
  wait_ctl "$D/cfg" 12 || { fail "restored app did not start: $(head -c 300 "$D/app3.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 20 "$D/home" "$D/cfg" -E '^  LC-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "RESTORE SESSION did not bring the chat back"
    return 1
  fi
  if ! list_out "$D/home" "$D/cfg" | grep -Eq '^  LC-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "RESTORE SESSION did not bring a1 back"
    return 1
  fi
  local found1="" cmd
  for i in $(seq 1 60); do
    found1="";
    if [ -f "$D/cfg/fake-pids" ]; then
      while IFS= read -r p; do
        [ -n "$p" ] || continue
        [ -r "/proc/$p/cmdline" ] || continue
        cmd="$(tr '\0' ' ' < "/proc/$p/cmdline" 2>/dev/null || true)"
        case "$cmd" in *"--continue $chat1"*) found1="$p";; esac
      done < "$D/cfg/fake-pids"
    fi
    if [ -n "$found1" ]; then break; fi
    sleep 0.05
  done
  if [ -z "$found1" ]; then
    fail "restored tabs did not resume the saved chat ids ($chat1)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" ask a1 "restored ping" --timeout 20 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "fake-reply: restored ping"; then
    dump_list "$D/home" "$D/cfg"
    fail "restored a1 tab did not answer (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 4) kill -9 leaves a stale lock; the next launch must replace it.
  kill -9 "$app3" 2>/dev/null || true
  wait "$app3" 2>/dev/null || true
  stop_fakes_of "$D/cfg"
  if [ ! -e "$D/cfg/instance.lock" ]; then
    fail "kill -9 did not leave instance.lock (cannot test stale locks)"
    return 1
  fi
  launch_app "$D/home" "$D/cfg" "$D/app4.log" BUFFDECK_DEV_START=0 "${fast_env[@]}"
  local app4="$LAST_PID"
  wait_ctl "$D/cfg" 12 || { fail "app did not replace the stale lock: $(head -c 300 "$D/app4.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 15 "$D/home" "$D/cfg" -E '^  LC-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "tabs did not start after replacing the stale lock"
    return 1
  fi

  # 5) SIGTERM runs the same clean shutdown path.
  # Wait for app4's fake CLI child to write its pid first; the tab list can
  # show a1 live a few milliseconds before fake-freebuff appends that pid.
  local live_pids=()
  for i in $(seq 1 80); do
    live_pids=()
    if [ -f "$D/cfg/fake-pids" ]; then
      while IFS= read -r p; do
        [ -n "$p" ] || continue
        if kill -0 "$p" 2>/dev/null; then live_pids+=("$p"); fi
      done < "$D/cfg/fake-pids"
    fi
    [ "${#live_pids[@]}" -ge 1 ] && break
    sleep 0.05
  done
  kill -TERM "$app4" 2>/dev/null || true
  for i in $(seq 1 120); do
    if ! kill -0 "$app4" 2>/dev/null; then break; fi
    sleep 0.05
  done
  if kill -0 "$app4" 2>/dev/null; then
    fail "app did not exit after SIGTERM"
    return 1
  fi
  wait "$app4" 2>/dev/null || true
  for i in $(seq 1 80); do
    alive=0
    for p in "${live_pids[@]}"; do
      [ -n "$p" ] || continue
      if kill -0 "$p" 2>/dev/null; then alive=1; fi
    done
    [ "$alive" -eq 0 ] && break
    sleep 0.05
  done
  if [ "${#live_pids[@]}" -lt 1 ] || [ "$alive" -ne 0 ]; then
    fail "SIGTERM left fake CLI children alive (live pids: ${live_pids[*]:-none})"
    return 1
  fi
  if [ -e "$D/cfg/ctl.env" ] || [ -e "$D/cfg/instance.lock" ]; then
    fail "SIGTERM did not remove ctl.env and instance.lock"
    return 1
  fi

  # 6) RESTORE SESSION reopens each tab in its saved folder, even without a chat.
  mkdir -p "$D/workA" "$D/workB"
  cat > "$D/cfg/restore.json" <<EOF
{
  "tabs": [
    {"slot": 0, "cwd": "$D/workA", "chat_id": null},
    {"slot": 1, "cwd": "$D/workB", "chat_id": null}
  ]
}
EOF
  launch_app "$D/home" "$D/cfg" "$D/app5.log" BUFFDECK_DEV_RESTORE=1 "${fast_env[@]}"
  local app5="$LAST_PID"
  wait_ctl "$D/cfg" 12 || { fail "app did not start for the folder restore check: $(head -c 300 "$D/app5.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  if ! wait_in_list 20 "$D/home" "$D/cfg" -E '^  LC-PC/a1  .*\[(idle|working)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "RESTORE SESSION did not bring the enabled folder tab back"
    return 1
  fi
  local dir_a="" dir_b="" cw
  for i in $(seq 1 60); do
    dir_a=""; dir_b=""
    if [ -f "$D/cfg/fake-pids" ]; then
      while IFS= read -r p; do
        [ -n "$p" ] || continue
        [ -r "/proc/$p/cmdline" ] || continue
        cmd="$(tr '\0' ' ' < "/proc/$p/cmdline" 2>/dev/null || true)"
        case "$cmd" in
          *"fake-freebuff"*)
            cw="$(readlink "/proc/$p/cwd" 2>/dev/null || true)"
            case "$cw" in
              "$D/workA") dir_a="$p" ;;
              "$D/workB") dir_b="$p" ;;
            esac
            ;;
        esac
      done < "$D/cfg/fake-pids"
    fi
    if [ -n "$dir_a" ]; then break; fi
    sleep 0.05
  done
  if [ -z "$dir_a" ] || [ -n "$dir_b" ]; then
    fail "expected only enabled folder to restore (workA pid: ${dir_a:-none}, workB pid: ${dir_b:-none})"
    return 1
  fi
  wait_window 8 || { fail "BuffDeck window did not appear (folder restore check)"; return 1; }
  if ! sway_cmd -t command '[app_id="buffdeck"] kill'; then
    fail "swaymsg could not close the BuffDeck window (folder restore check)"
    return 1
  fi
  for i in $(seq 1 120); do
    if ! kill -0 "$app5" 2>/dev/null; then break; fi
    sleep 0.05
  done
  if kill -0 "$app5" 2>/dev/null; then
    fail "app did not exit after closing (folder restore check)"
    return 1
  fi
  wait "$app5" 2>/dev/null || true
  ids="$(python3 - "$D/cfg/restore.json" "$D/workA" "$D/workB" 2>&1 <<'PY'
import json, sys
try:
    data = json.load(open(sys.argv[1]))
except Exception as e:
    sys.exit(f"cannot read restore.json: {e}")
tabs = sorted(data.get("tabs", []), key=lambda t: t.get("slot", 0))
if [t.get("slot") for t in tabs] != [0]:
    sys.exit(f"restore.json does not list only slot 0: {data}")
if [t.get("cwd") for t in tabs] != [sys.argv[2]]:
    sys.exit(f"restore.json lost the saved folders: {data}")
PY
)" || { fail "restore.json folder check failed: $(printf '%s' "$ids" | head -c 300)"; return 1; }

  # 7) Incognito chat: starts marked, stays out of list/queue/restore while
  #    alive, and the CLI's own chat log file stays on disk (stated limit).
  local IH="$D/inc-home" IC="$D/inc-cfg" ILOG="$D/inc.log" IWORK="$D/inc-work" ipid iout iinfo
  mkdir -p "$IH" "$IC" "$IWORK"
  start_sway "$D/inc" || return 1
  seed_login "$IH" "$IC" "alpha"
  write_settings "$IC" "{\"machine_name\":\"INC-PC\",\"share_fleet\":false,\"last_cwd\":\"$IWORK\"}"
  launch_app "$IH" "$IC" "$ILOG" BUFFDECK_DEV_INCOGNITO=1
  ipid="$LAST_PID"
  if ! wait_ctl "$IC" 12; then
    fail "incognito app did not start: $(head -c 300 "$ILOG" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! wait_log_grep "$ILOG" 15 "dev incognito evidence: tab="; then
    fail "incognito dev evidence missing: $(tail -c 400 "$ILOG" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! grep -Fq "visible_chats=0 hidden=1 queue_items=0 restore_incognito=false" "$ILOG"; then
    fail "incognito chat was not hidden from visible chats: $(grep -F 'dev incognito evidence' "$ILOG" | tail -1)"
    return 1
  fi
  iout="$(list_out "$IH" "$IC")"
  if printf '%s\n' "$iout" | grep -Fq "INC-PC/a1" \
    || printf '%s\n' "$iout" | grep -Fq "$IWORK"; then
    fail "incognito chat appeared in buffdeck-msg list: $(printf '%s' "$iout" | head -c 300)"
    return 1
  fi
  # Prompt queue must refuse items for an incognito tab and publish none.
  msg_cmd "$IH" "$IC" queue add "should not stick" >/dev/null 2>&1 || true
  if ! wait_queue 5 "$IH" "$IC" 'd["tabs"][0].get("incognito") is True and d["tabs"][0]["items"] == [] and d["total"] == 0 and d["tabs"][0]["alive"] is True'; then
    fail "incognito tab used the prompt queue: $(queue_json "$IH" "$IC" | head -c 300)"
    return 1
  fi
  if ! wait_window 8; then
    fail "incognito BuffDeck window did not appear"
    return 1
  fi
  if ! take_shot "$D/incognito.png"; then
    fail "grim failed on the incognito DECK screen"
    return 1
  fi
  if ! iinfo="$(check_png "$D/incognito.png" 5000 1280 720 2>&1)"; then
    fail "incognito DECK screenshot is not usable: $iinfo"
    return 1
  fi
  if ! sway_cmd -t command '[app_id="buffdeck"] kill'; then
    fail "swaymsg could not close the incognito BuffDeck window"
    return 1
  fi
  for i in $(seq 1 120); do
    if ! kill -0 "$ipid" 2>/dev/null; then break; fi
    sleep 0.05
  done
  if kill -0 "$ipid" 2>/dev/null; then
    fail "incognito app did not exit after the window closed"
    return 1
  fi
  wait "$ipid" 2>/dev/null || true
  if [ -e "$IC/restore.json" ]; then
    fail "restore.json was written for an incognito-only session: $(head -c 200 "$IC/restore.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! find "$IH/.config/manicode" -name log.jsonl -print -quit 2>/dev/null | grep -q .; then
    fail "the CLI's own chat log file was removed (stated limit: CLI files stay unchanged)"
    return 1
  fi
  printf '  %-12s %s\n' "incognito" "chat hidden from list/queue/restore while alive; CLI log left on disk"
  kill "$SWAY_PID" 2>/dev/null || true
  wait "$SWAY_PID" 2>/dev/null || true
  SWAY_PID=""
  return 0
}

suite_autonomy() {
  local D="$WORK/autonomy"
  mkdir -p "$D/work"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  local P1 P2
  read -r P1 P2 <<< "$(free_ports)"
  if [ -z "${P1:-}" ]; then
    fail "could not pick a free loopback port"
    return 1
  fi
  write_settings "$D/cfg" "{\"machine_name\":\"AUTONOMY-PC\",\"share_fleet\":true,\"fleet_port\":$P1,\"last_cwd\":\"$D/work\"}"
  local out rc status head i

  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }
  # Wait until the profile scan has loaded the signed-in account; ctl.env
  # appears before the account is marked logged in.
  if ! wait_in_list 12 "$D/home" "$D/cfg" -E '^  AUTONOMY-PC/a1  .*\[(idle|working|no session)\]'; then
    dump_list "$D/home" "$D/cfg"
    fail "autonomy app did not finish loading the signed-in account"
    return 1
  fi

  # 1) Mail: send to a local slot, read it with --all, then status shows 0 unread.
  if ! out="$(msg_cmd "$D/home" "$D/cfg" mail send a1 "e2e mail" 2>&1)"; then
    fail "mail send failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" mail read --all 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "e2e mail"; then
    fail "mail read --all did not show the sent mail (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" mail status 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "Mail: 0 unread"; then
    fail "mail status did not show 0 unread after read (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 2) Bus: post, read by topic, status, then wait times out with exit 2.
  if ! out="$(msg_cmd "$D/home" "$D/cfg" bus post e2e "hello bus" 2>&1)"; then
    fail "bus post failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" bus read --topic e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "hello bus" \
    || ! printf '%s\n' "$out" | grep -Fq "#e2e"; then
    fail "bus read --topic e2e did not show the posted event (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  head="$(printf '%s\n' "$out" | sed -n 's/^head seq \([0-9][0-9]*\)$/\1/p' | head -1)"
  if [ -z "$head" ] || [ "$head" -lt 1 ]; then
    fail "bus read did not print a head seq: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" bus status 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Eq '^Bus: [1-9][0-9]* events, head seq [1-9][0-9]*$' \
    || ! printf '%s\n' "$out" | grep -Fq "e2e"; then
    fail "bus status was wrong (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" bus wait --since "$head" --timeout 1 2>&1)"
  rc=$?
  if [ "$rc" -ne 2 ]; then
    fail "bus wait timeout exited $rc (want 2): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 3) Signed /pair/auto route exists on the fleet server (400, not 404).
  status=""
  for i in $(seq 1 40); do
    out="$(python3 - "$P1" <<'PY'
import http.client, json, sys
body = json.dumps({})
c = http.client.HTTPConnection("127.0.0.1", int(sys.argv[1]), timeout=4)
try:
    c.request("POST", "/pair/auto", body=body, headers={"Content-Type": "application/json"})
    r = c.getresponse()
    print(r.status, r.read().decode(), sep=" ")
except OSError as e:
    print("000", e, sep=" ")
PY
)" 2>/dev/null
    status="${out%% *}"
    [ "$status" != "000" ] && break
    sleep 0.15
  done
  if [ "$status" != "400" ] || ! printf '%s' "$out" | grep -Fq "bad beacon id"; then
    fail "POST /pair/auto with empty body gave '$status' (want 400 bad beacon id): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 4) Night status prints a clear on/off line and exits 0.
  out="$(msg_cmd "$D/home" "$D/cfg" night status 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Eq '^night: (on|off)$'; then
    fail "night status was wrong (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 5) AM6 autonomy limits: worker cap stops dispatch with one log line and a
  #    visible blocker; raising the cap lets the next task dispatch.
  local ld="$D/limits"
  local lh="$ld/home" lc="$ld/cfg" llog="$ld/app.log" lbin="$ld/bin"
  local lpid lout lrc i lwait="" tstate lcheck
  mkdir -p "$ld/work" "$lh" "$lc" "$lbin"
  ln -sf "$ROOT/scripts/fake-provider" "$lbin/kilo"
  ln -sf "$ROOT/scripts/fake-provider" "$lbin/opencode"
  write_settings "$lc" "{\"machine_name\":\"LIMITS-PC\",\"last_cwd\":\"$ld/work\",\"share_fleet\":false,\"brain_enabled\":true,\"freebuff_ack\":false,\"freebuff_automation_ack\":false,\"provider_slots\":[{\"provider\":\"kilo\",\"enabled\":true},{\"provider\":\"opencode\",\"enabled\":true}]}"
  launch_app "$lh" "$lc" "$llog" BUFFDECK_DEV_NAV=visual BUFFDECK_DEV_START=0 "PATH=$lbin:$PATH" FAKE_PROVIDER_LOG="$ld/provider.log" FAKE_PROVIDER_PIDFILE="$lc/fake-pids" "PROJMAP_ROOT=$ld/projects"
  lpid="$LAST_PID"
  if ! wait_ctl "$lc" 12; then
    fail "limits app did not start: $(head -c 300 "$llog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  msg_cmd "$lh" "$lc" task add "limit task one" --project e2e >/dev/null 2>&1 || { fail "limits task one add failed"; return 1; }
  msg_cmd "$lh" "$lc" task add "limit task two" --project e2e >/dev/null 2>&1 || { fail "limits task two add failed"; return 1; }
  lout="$(msg_cmd "$lh" "$lc" autonomy limits --parallel 1 --daily 10 2>&1)"
  lrc=$?
  if [ "$lrc" -ne 0 ]; then
    fail "autonomy limits set failed (exit $lrc): $(printf '%s' "$lout" | head -c 200)"
    return 1
  fi
  for i in $(seq 1 24); do
    lout="$(msg_cmd "$lh" "$lc" autonomy status 2>&1)"
    if printf '%s\n' "$lout" | grep -Fq "limits: 0/1 workers · 0/10 dispatches today"; then
      lwait=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$lwait" ]; then
    fail "autonomy limits were not saved: $(printf '%s' "$lout" | head -c 300)"
    return 1
  fi
  msg_cmd "$lh" "$lc" autonomy run >/dev/null 2>&1 || { fail "autonomy run (first) failed"; return 1; }
  tstate=""
  for i in $(seq 1 40); do
    tstate="$(python3 - "$lc/tasks.json" <<'PY'
import json, sys
try:
    tasks = json.load(open(sys.argv[1])).get("tasks", [])
except Exception:
    tasks = []
t1 = next((x for x in tasks if x.get("title") == "limit task one"), {})
t2 = next((x for x in tasks if x.get("title") == "limit task two"), {})
print(t1.get("status", ""), t1.get("account", ""), "|", t2.get("status", ""), t2.get("account", ""))
PY
)"
    lout="$(msg_cmd "$lh" "$lc" autonomy status 2>&1)"
    if printf '%s' "$tstate" | grep -Fq "claimed kilo | pending" \
      && printf '%s\n' "$lout" | grep -Fq "BLOCKED: WORKER CAP 1/1 workers busy"; then
      break
    fi
    sleep 0.25
  done
  if ! printf '%s' "$tstate" | grep -Fq "claimed kilo | pending" \
    || ! printf '%s\n' "$lout" | grep -Fq "BLOCKED: WORKER CAP 1/1 workers busy"; then
    fail "worker cap did not stop the second task (tasks: $tstate, status: $(printf '%s' "$lout" | head -c 400))"
    return 1
  fi
  # A second RUN NOW while capped is a no-op and must not repeat the log line.
  msg_cmd "$lh" "$lc" autonomy run >/dev/null 2>&1 || true
  sleep 0.6
  lcheck="$(python3 - "$lc/tasks.json" <<'PY'
import json, sys
try:
    tasks = json.load(open(sys.argv[1])).get("tasks", [])
except Exception:
    tasks = []
t2 = next((x for x in tasks if x.get("title") == "limit task two"), {})
print(t2.get("status", ""))
PY
)"
  local lcount lncount
  lcount="$(grep -Fc "limits stop: WORKER CAP 1/1 workers busy" "$llog" 2>/dev/null || true)"
  lncount="$(grep -Fc "[autonomy] notify: Auto-dispatch paused: WORKER CAP 1/1 workers busy" "$llog" 2>/dev/null || true)"
  if [ "$lcheck" != "pending" ] || [ "$lcount" != "1" ]; then
    fail "capped RUN NOW was not a single-line no-op (task two: $lcheck, log lines: $lcount)"
    return 1
  fi
  if [ "$lncount" != "1" ]; then
    fail "cap stop did not emit one autonomy notice (notify lines: $lncount)"
    return 1
  fi
  # Raise the worker cap to 2: the blocker clears and the next task dispatches.
  msg_cmd "$lh" "$lc" autonomy limits --parallel 2 >/dev/null 2>&1 || { fail "raising worker cap failed"; return 1; }
  lwait=""
  for i in $(seq 1 24); do
    lout="$(msg_cmd "$lh" "$lc" autonomy status 2>&1)"
    if printf '%s\n' "$lout" | grep -Fq "limits: 1/2 workers" \
      && ! printf '%s\n' "$lout" | grep -Fq "BLOCKED:"; then
      lwait=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$lwait" ]; then
    fail "raising the worker cap did not clear the blocker: $(printf '%s' "$lout" | head -c 400)"
    return 1
  fi
  msg_cmd "$lh" "$lc" autonomy run >/dev/null 2>&1 || { fail "autonomy run (resume) failed"; return 1; }
  tstate=""
  for i in $(seq 1 40); do
    tstate="$(python3 - "$lc/tasks.json" <<'PY'
import json, sys
try:
    tasks = json.load(open(sys.argv[1])).get("tasks", [])
except Exception:
    tasks = []
t1 = next((x for x in tasks if x.get("title") == "limit task one"), {})
t2 = next((x for x in tasks if x.get("title") == "limit task two"), {})
print(t1.get("status", ""), t1.get("account", ""), "|", t2.get("status", ""), t2.get("account", ""))
PY
)"
    lout="$(msg_cmd "$lh" "$lc" autonomy status 2>&1)"
    if printf '%s' "$tstate" | grep -Fq "claimed kilo | claimed opencode" \
      && printf '%s\n' "$lout" | grep -Fq "limits: 2/2 workers · 2/10 dispatches today"; then
      break
    fi
    sleep 0.25
  done
  if ! printf '%s' "$tstate" | grep -Fq "claimed kilo | claimed opencode" \
    || ! printf '%s\n' "$lout" | grep -Fq "limits: 2/2 workers · 2/10 dispatches today"; then
    fail "raised worker cap did not resume dispatch (tasks: $tstate, status: $(printf '%s' "$lout" | head -c 400))"
    return 1
  fi
  lwait=""
  for i in $(seq 1 120); do
    if grep -Fq $'INPUT\tkilo\t' "$ld/provider.log" 2>/dev/null \
      && grep -Fq $'INPUT\topencode\t' "$ld/provider.log" 2>/dev/null; then
      lwait=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$lwait" ]; then
    fail "limits tasks never reached the fake providers (provider log: $(tail -c 300 "$ld/provider.log" 2>/dev/null | tr '\n' ' '))"
    return 1
  fi
  printf '  %-12s %s\n' "limits-stop" "worker cap 1/1 stopped the second task with a blocker and one log line"
  printf '  %-12s %s\n' "limits-resume" "raising the cap to 2 resumed dispatch to OpenCode (2/10 dispatches today)"
  # 5b) AM-B4 board filter + older saved-report history, and the CLI flag checks.
  mkdir -p "$lc/builds"
  local oldstamp oldout
  oldstamp="$(date -u -d "3 days ago" +"%Y-%m-%d %H:%M UTC")"
  printf '# Build: Old Ship\n\n- **ID:** old-build\n- **Status:** done\n- **Project:** legacy\n- **Updated:** %s\n\nfinished long ago\n' "$oldstamp" > "$lc/builds/old-build.md"
  msg_cmd "$lh" "$lc" task add "other project task" --project other >/dev/null 2>&1 || { fail "other project task add failed"; return 1; }
  oldout="$(msg_cmd "$lh" "$lc" task board --project e2e --json 2>&1)"
  lrc=$?
  if [ "$lrc" -ne 0 ] || ! printf '%s\n' "$oldout" | python3 -c 'import json,sys; v=json.load(sys.stdin); assert v["filter"]=={"project":"e2e","build":""}; rows=[r for col in v["columns"].values() for r in col]; assert rows and all(r["project"]=="e2e" for r in rows), rows; assert v["counts"]["running"]==2, v["counts"]' 2>/dev/null; then
    fail "task board --project filter was wrong (exit $lrc): $(printf '%s' "$oldout" | head -c 400)"
    return 1
  fi
  oldout="$(msg_cmd "$lh" "$lc" task board --build b-none --json 2>&1)"
  if ! printf '%s\n' "$oldout" | python3 -c 'import json,sys; v=json.load(sys.stdin); assert v["filter"]["build"]=="b-none"; assert sum(v["counts"].values())==0, v["counts"]' 2>/dev/null; then
    fail "task board --build filter was wrong: $(printf '%s' "$oldout" | head -c 300)"
    return 1
  fi
  if msg_cmd "$lh" "$lc" task board --project >/dev/null 2>"$ld/proj.err"; then
    fail "task board --project without a value was accepted"
    return 1
  fi
  if ! grep -Fq -- "--project needs a project name" "$ld/proj.err"; then
    fail "task board --project error text was wrong: $(head -c 200 "$ld/proj.err")"
    return 1
  fi
  if msg_cmd "$lh" "$lc" task board --build >/dev/null 2>"$ld/build.err"; then
    fail "task board --build without a value was accepted"
    return 1
  fi
  if ! grep -Fq -- "--build needs a build id" "$ld/build.err"; then
    fail "task board --build error text was wrong: $(head -c 200 "$ld/build.err")"
    return 1
  fi
  oldout="$(msg_cmd "$lh" "$lc" task board --history --json 2>&1)"
  if ! printf '%s\n' "$oldout" | python3 -c 'import json,sys; v=json.load(sys.stdin); assert "filter" not in v; assert v["history_total"]==1, v.get("history_total"); assert [r["id"] for r in v["history"]]==["old-build"], v["history"]; assert v["history"][0]["project"]=="legacy"' 2>/dev/null; then
    fail "task board --history did not include the old saved report: $(printf '%s' "$oldout" | head -c 400)"
    return 1
  fi
  oldout="$(msg_cmd "$lh" "$lc" task board --history --project legacy --json 2>&1)"
  if ! printf '%s\n' "$oldout" | python3 -c 'import json,sys; v=json.load(sys.stdin); assert sum(v["counts"].values())==0; assert [r["id"] for r in v["history"]]==["old-build"]' 2>/dev/null; then
    fail "task board --history --project legacy was wrong: $(printf '%s' "$oldout" | head -c 400)"
    return 1
  fi
  oldout="$(msg_cmd "$lh" "$lc" task board --history --project other --json 2>&1)"
  if ! printf '%s\n' "$oldout" | python3 -c 'import json,sys; v=json.load(sys.stdin); assert v["history_total"]==0 and v["history"]==[]; rows=[r for col in v["columns"].values() for r in col]; assert any(r["title"]=="other project task" for r in rows), rows' 2>/dev/null; then
    fail "task board --history --project other was wrong: $(printf '%s' "$oldout" | head -c 400)"
    return 1
  fi
  # Combined project + build filter and history lookup by build id.
  oldout="$(msg_cmd "$lh" "$lc" task board --project e2e --build b-none --json 2>&1)"
  if ! printf '%s\n' "$oldout" | python3 -c 'import json,sys; v=json.load(sys.stdin); assert v["filter"]=={"project":"e2e","build":"b-none"}; assert sum(v["counts"].values())==0, v["counts"]' 2>/dev/null; then
    fail "task board combined project+build filter was wrong: $(printf '%s' "$oldout" | head -c 300)"
    return 1
  fi
  oldout="$(msg_cmd "$lh" "$lc" task board --build old-build --history --json 2>&1)"
  if ! printf '%s\n' "$oldout" | python3 -c 'import json,sys; v=json.load(sys.stdin); assert v["filter"]["build"]=="old-build"; assert sum(v["counts"].values())==0; assert [r["id"] for r in v["history"]]==["old-build"], v["history"]' 2>/dev/null; then
    fail "task board --history --build old-build was wrong: $(printf '%s' "$oldout" | head -c 300)"
    return 1
  fi
  oldout="$(msg_cmd "$lh" "$lc" task board --history 2>&1)"
  if ! printf '%s\n' "$oldout" | grep -Fq "HISTORY · 24H+ (1)" \
    || ! printf '%s\n' "$oldout" | grep -Fq "[old-build] Old Ship · done · legacy"; then
    fail "task board --history text output was wrong: $(printf '%s' "$oldout" | tail -c 400)"
    return 1
  fi
  printf '  %-12s %s\n' "board-filter" "task board --project/--build filtered columns; --history listed the old saved report and filtered it"
  # 6) AM10 goal-to-project: create a simple project folder from a goal and
  #    start a build with its plan task; refuse bad names and duplicate folders.
  local gproj="$ld/projects/goal-demo" gout grc gcount
  gout="$(msg_cmd "$lh" "$lc" autonomy goal goal-demo --idea "make a small notes app" 2>&1)"
  grc=$?
  if [ "$grc" -ne 0 ] || ! printf '%s\n' "$gout" | grep -Fq "goal project: created goal-demo"; then
    fail "autonomy goal did not create the project (exit $grc): $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  if [ ! -d "$gproj" ] || [ ! -f "$ld/projects/.projmap.json" ]; then
    fail "goal project folder or .projmap.json is missing under $ld/projects"
    return 1
  fi
  if ! python3 - "$ld/projects/.projmap.json" "$gproj" <<'PY'
import json, sys
m = json.load(open(sys.argv[1]))
assert any(p.get("name") == "goal-demo" and p.get("path") == sys.argv[2] for p in m.get("projects", [])), m
PY
  then
    fail "goal-demo was not registered in .projmap.json: $(head -c 400 "$ld/projects/.projmap.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! python3 - "$lc/tasks.json" "$lc/builds.json" "$gproj" <<'PY'
import json, sys
tasks = json.load(open(sys.argv[1])).get("tasks", [])
builds = json.load(open(sys.argv[2])).get("builds", [])
t = next((x for x in tasks if x.get("stage") == "plan" and x.get("project") == "goal-demo"), None)
assert t is not None, tasks
assert t.get("status") == "pending", t
assert t.get("folder") == sys.argv[3], t
assert t.get("build_id"), t
b = next((x for x in builds if x.get("id") == t.get("build_id")), None)
assert b is not None, builds
assert b.get("status") == "active" and b.get("phase") == "plan", b
assert b.get("folder") == sys.argv[3], b
assert b.get("plan_task_id") == t.get("id"), b
assert "notes app" in (b.get("goal") or ""), b
PY
  then
    fail "goal build/plan task was not created: tasks=$(head -c 300 "$lc/tasks.json" 2>/dev/null | tr '\n' ' ') builds=$(head -c 300 "$lc/builds.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! wait_log_grep "$llog" 5 "goal project: created goal-demo folder=$gproj build="; then
    fail "goal project creation was not logged: $(tail -c 400 "$llog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" autonomy goal ../escape --idea "bad name" 2>&1)"
  grc=$?
  if [ "$grc" -eq 0 ] || [ -e "$ld/escape" ] || [ -e "$ld/projects/escape" ]; then
    fail "autonomy goal did not refuse a traversal name (exit $grc): $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" autonomy goal goal-demo --idea "another goal" 2>&1)"
  grc=$?
  if [ "$grc" -eq 0 ]; then
    fail "autonomy goal did not refuse an existing folder: $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  gcount="$(python3 - "$lc/builds.json" <<'PY'
import json, sys
print(sum(1 for b in json.load(open(sys.argv[1])).get("builds", []) if b.get("project") == "goal-demo"))
PY
)"
  if [ "$gcount" != "1" ]; then
    fail "duplicate goal project changed the build count (got $gcount, want 1)"
    return 1
  fi
  printf '  %-12s %s\n' "goal-project" "autonomy goal created goal-demo under the projects root with a build and pending plan task; bad and duplicate names were refused"

  # 6b) AM-B1 / DP-B5 goal templates: save, list, apply to a goal project
  #     (template goal + pending build tasks), refuse a missing template,
  #     update, and remove. The local store must stay mode 0600.
  local tproj="$ld/projects/tpl-demo"
  gout="$(msg_cmd "$lh" "$lc" goal template save notes --name "Notes App" --goal "make a small notes app from a template" --task "Add note list" --task "Add save button" 2>&1)"
  grc=$?
  if [ "$grc" -ne 0 ] || ! printf '%s\n' "$gout" | grep -Fq "goal template saved notes: Notes App (2 tasks)"; then
    fail "goal template save failed (exit $grc): $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  if [ ! -f "$lc/goal_templates.json" ] || [ "$(stat -c %a "$lc/goal_templates.json" 2>/dev/null)" != "600" ]; then
    fail "goal_templates.json is missing or not mode 0600 (got $(stat -c %a "$lc/goal_templates.json" 2>/dev/null))"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" goal template list 2>&1)"
  grc=$?
  if [ "$grc" -ne 0 ] || ! printf '%s\n' "$gout" | grep -Fq "notes  Notes App" \
    || ! printf '%s\n' "$gout" | grep -Fq "(2 tasks)"; then
    fail "goal template list did not show notes: $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" goal template list --json 2>&1)"
  if ! python3 - "$gout" <<'PY'
import json, sys
v = json.loads(sys.argv[1])
assert v.get("ok") is True, v
t = next((x for x in v.get("templates", []) if x.get("id") == "notes"), None)
assert t is not None, v
assert t.get("name") == "Notes App", t
assert t.get("tasks") == ["Add note list", "Add save button"], t
assert t.get("created_at") and t.get("updated_at"), t
PY
  then
    fail "goal template list --json was wrong: $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" autonomy goal tpl-demo --template notes 2>&1)"
  grc=$?
  if [ "$grc" -ne 0 ] || ! printf '%s\n' "$gout" | grep -Fq "goal project: created tpl-demo" \
    || ! printf '%s\n' "$gout" | grep -Fq "template: notes (2 template tasks)"; then
    fail "autonomy goal --template did not create the project (exit $grc): $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  if [ ! -d "$tproj" ]; then
    fail "goal template project folder is missing under $tproj"
    return 1
  fi
  if ! python3 - "$lc/tasks.json" "$lc/builds.json" "$tproj" <<'PY'
import json, os, sys
tasks = json.load(open(sys.argv[1])).get("tasks", [])
builds = json.load(open(sys.argv[2])).get("builds", [])
b = next((x for x in builds if x.get("project") == "tpl-demo"), None)
assert b is not None, builds
assert "notes app from a template" in (b.get("goal") or ""), b
assert b.get("status") == "active" and b.get("phase") == "plan", b
assert os.path.realpath(b.get("folder")) == os.path.realpath(sys.argv[3]), b
plan = [t for t in tasks if t.get("build_id") == b["id"] and t.get("stage") == "plan"]
work = [t for t in tasks if t.get("build_id") == b["id"] and t.get("stage") == "build"]
assert len(plan) == 1, plan
assert b.get("plan_task_id") == plan[0]["id"], b
assert [t["title"] for t in work] == ["Add note list", "Add save button"], work
for t in work:
    assert t.get("status") == "pending", t
    assert t.get("project") == "tpl-demo", t
    assert os.path.realpath(t.get("folder")) == os.path.realpath(sys.argv[3]), t
    assert t.get("source", "").startswith("goal-template:notes:"), t
    assert "Notes App" in (t.get("detail") or ""), t
    assert plan[0]["id"] in t.get("depends_on", []), t
PY
  then
    fail "goal template build/tasks were wrong: tasks=$(head -c 400 "$lc/tasks.json" 2>/dev/null | tr '\n' ' ') builds=$(head -c 400 "$lc/builds.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! wait_log_grep "$llog" 5 "goal project: created tpl-demo folder=$tproj build="; then
    fail "goal template project creation was not logged: $(tail -c 400 "$llog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! grep -Fq "template=notes template_tasks=2" "$llog" 2>/dev/null; then
    fail "goal template apply was not logged with template=notes template_tasks=2: $(tail -c 400 "$llog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" autonomy goal tpl-missing --template nope 2>&1)"
  grc=$?
  if [ "$grc" -eq 0 ] || [ -e "$ld/projects/tpl-missing" ] \
    || ! printf '%s\n' "$gout" | grep -Fq "not found"; then
    fail "autonomy goal --template did not refuse a missing template (exit $grc): $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  # CODE path through the CLI: build create --template in an existing folder.
  local tproj2="$ld/projects/tpl-code-demo"
  mkdir -p "$tproj2"
  gout="$(msg_cmd "$lh" "$lc" build create "Template Code Build" --folder "$tproj2" --template notes 2>&1)"
  grc=$?
  if [ "$grc" -ne 0 ] || ! printf '%s\n' "$gout" | grep -Fq "2 template tasks from notes"; then
    fail "build create --template failed (exit $grc): $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  if ! python3 - "$lc/tasks.json" "$lc/builds.json" "$tproj2" <<'PY'
import json, os, sys
tasks = json.load(open(sys.argv[1])).get("tasks", [])
builds = json.load(open(sys.argv[2])).get("builds", [])
b = next((x for x in builds if x.get("title") == "Template Code Build"), None)
assert b is not None, builds
assert b.get("project") == "tpl-code-demo", b
assert b.get("goal") == "make a small notes app from a template", b
assert os.path.realpath(b.get("folder")) == os.path.realpath(sys.argv[3]), b
plan = [t for t in tasks if t.get("build_id") == b["id"] and t.get("stage") == "plan"]
work = [t for t in tasks if t.get("build_id") == b["id"] and t.get("stage") == "build"]
assert len(plan) == 1, plan
assert b.get("plan_task_id") == plan[0]["id"], b
assert [t["title"] for t in work] == ["Add note list", "Add save button"], work
for t in work:
    assert plan[0]["id"] in t.get("depends_on", []), t
    assert t.get("source", "").startswith("goal-template:notes:"), t
PY
  then
    fail "build create --template tasks were wrong: $(head -c 400 "$lc/tasks.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" build create "Bad Template" --folder "$tproj2" --template 2>&1)"
  grc=$?
  if [ "$grc" -eq 0 ] || ! printf '%s\n' "$gout" | grep -Fq -- "--template needs a goal template id"; then
    fail "build create --template with no value was not refused (exit $grc): $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" goal template save notes --name "Notes App v2" --goal "make a better notes app" --task "Add search" 2>&1)"
  grc=$?
  if [ "$grc" -ne 0 ] || ! printf '%s\n' "$gout" | grep -Fq "goal template updated notes: Notes App v2 (1 task)"; then
    fail "goal template update failed (exit $grc): $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" goal template list --json 2>&1)"
  if ! python3 - "$gout" <<'PY'
import json, sys
v = json.loads(sys.argv[1])
assert len(v.get("templates", [])) == 1, v
t = v["templates"][0]
assert t.get("id") == "notes" and t.get("name") == "Notes App v2", t
assert t.get("goal") == "make a better notes app", t
assert t.get("tasks") == ["Add search"], t
assert t.get("updated_at", 0) >= t.get("created_at", 0), t
PY
  then
    fail "goal template update left the wrong list: $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" goal template rm notes 2>&1)"
  grc=$?
  if [ "$grc" -ne 0 ] || ! printf '%s\n' "$gout" | grep -Fq "goal template removed notes"; then
    fail "goal template rm failed (exit $grc): $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  gout="$(msg_cmd "$lh" "$lc" goal template rm notes 2>&1)"
  grc=$?
  if [ "$grc" -eq 0 ] || ! printf '%s\n' "$gout" | grep -Fq "not found"; then
    fail "goal template rm did not refuse a missing id: $(printf '%s' "$gout" | head -c 300)"
    return 1
  fi
  printf '  %-12s %s\n' "goal-template" "saved, listed, applied from a template (goal project + build create, pending tasks chained after the plan task), refused missing/bad input, updated, and removed; store mode 0600"
  kill "$lpid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$lpid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$lpid" 2>/dev/null || true
  wait "$lpid" 2>/dev/null || true
  return 0
}

suite_coord() {
  local D="$WORK/coord"
  mkdir -p "$D/work"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  local P1 P2
  read -r P1 P2 <<< "$(free_ports)"
  if [ -z "${P1:-}" ]; then
    fail "could not pick a free loopback port"
    return 1
  fi
  write_settings "$D/cfg" "{\"machine_name\":\"COORD-PC\",\"share_fleet\":true,\"fleet_port\":$P1,\"last_cwd\":\"$D/work\"}"
  local out rc status i

  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }

  # 1) Coordinator starts free.
  out="$(msg_cmd "$D/home" "$D/cfg" coord status 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "coordinator: free"; then
    fail "coord status was not free (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 2) Claim prints the owner and until line; status shows the active lease.
  if ! out="$(msg_cmd "$D/home" "$D/cfg" coord claim --ttl 60 2>&1)"; then
    fail "coord claim failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! printf '%s\n' "$out" | grep -Eq '^coordinator: .+ until [0-9]+s$'; then
    fail "coord claim output was wrong: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" coord status 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "(active, " \
    || ! printf '%s\n' "$out" | grep -Fq "s left)"; then
    fail "coord status after claim was wrong (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 3) Renew succeeds.
  if ! out="$(msg_cmd "$D/home" "$D/cfg" coord renew --ttl 60 2>&1)"; then
    fail "coord renew failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! printf '%s\n' "$out" | grep -Eq '^coordinator: .+ until [0-9]+s$'; then
    fail "coord renew output was wrong: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 4) Release frees the lease.
  out="$(msg_cmd "$D/home" "$D/cfg" coord release 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "coordinator released"; then
    fail "coord release was wrong (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" coord status 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "coordinator: free"; then
    fail "coord status after release was not free (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 5) Bus pull with no paired PCs says so and exits 0.
  out="$(msg_cmd "$D/home" "$D/cfg" bus pull 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "No paired PCs to pull from."; then
    fail "bus pull with no peers was wrong (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 6) Signed /bus-pull route exists: unsigned POST is refused (403/401), not 404.
  status=""
  for i in $(seq 1 40); do
    out="$(python3 - "$P1" <<'PY'
import http.client, json, sys
body = json.dumps({"since": 0})
c = http.client.HTTPConnection("127.0.0.1", int(sys.argv[1]), timeout=4)
try:
    c.request("POST", "/bus-pull", body=body, headers={"Content-Type": "application/json"})
    r = c.getresponse()
    print(r.status, r.read().decode(), sep=" ")
except OSError as e:
    print("000", e, sep=" ")
PY
)" 2>/dev/null
    status="${out%% *}"
    [ "$status" != "000" ] && break
    sleep 0.15
  done
  if [ "$status" != "403" ] && [ "$status" != "401" ]; then
    fail "unsigned POST /bus-pull gave '$status' (want 403 or 401, not 404): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  return 0
}

suite_claims() {
  local D="$WORK/claims"
  mkdir -p "$D/work"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"CLAIMS-PC\",\"last_cwd\":\"$D/work\"}"
  local out rc

  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=0
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }

  # 1) No claims yet.
  out="$(msg_cmd "$D/home" "$D/cfg" claims 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "No active claims."; then
    fail "claims was not empty (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 2) Claim a file with a note and a TTL.
  if ! out="$(msg_cmd "$D/home" "$D/cfg" claim src/demo.rs --note test --ttl 60 --owner pc-a/a1 2>&1)"; then
    fail "claim failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! printf '%s\n' "$out" | grep -Eq '^claimed src/demo\.rs by pc-a/a1 until [0-9]+s$'; then
    fail "claim output was wrong: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 3) Another owner is refused while the claim is active.
  out="$(msg_cmd "$D/home" "$D/cfg" claim src/demo.rs --owner pc-b/a2 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$out" | grep -Fq "src/demo.rs is claimed by pc-a/a1"; then
    fail "second claim by another owner was not refused (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 4) List shows the claim with its owner and note.
  out="$(msg_cmd "$D/home" "$D/cfg" claims 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "src/demo.rs" \
    || ! printf '%s\n' "$out" | grep -Fq "pc-a/a1" \
    || ! printf '%s\n' "$out" | grep -Fq "test"; then
    fail "claims list did not show the claim (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 5) Another owner cannot release it; the holder can.
  out="$(msg_cmd "$D/home" "$D/cfg" claim release src/demo.rs --owner pc-b/a2 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claim on src/demo.rs was not held by you"; then
    fail "wrong-owner release output was wrong (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" claims 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "src/demo.rs"; then
    fail "claim disappeared after a wrong-owner release: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" claim release src/demo.rs --owner pc-a/a1 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "released src/demo.rs"; then
    fail "owner release failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" claims 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "No active claims."; then
    fail "claims list was not empty after release: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  return 0
}

suite_narrow() {
  local D="$WORK/narrow"
  mkdir -p "$D"
  start_sway "$D" "960x700" || return 1
  local screen info png main_pid
  for screen in deck fleet agents history messages visual settings prompts stats; do
    local h="$D/$screen-home" c="$D/$screen-cfg" log="$D/$screen.log"
    mkdir -p "$h" "$c"
    write_settings "$c" '{"share_fleet":false,"freebuff_ack":false,"freebuff_automation_ack":false}'
    if [ "$screen" = "agents" ]; then
      seed_a2a_hub "$D/agents-hub"
    fi
    if [ "$screen" = "prompts" ] || [ "$screen" = "visual" ]; then
      cat > "$c/prompt_queue.json" <<'JSON'
{"version":1,"queues":[{"tab":0,"paused":false,"items":[{"id":1,"text":"audit the login flow and list the edge cases"},{"id":2,"text":"write the release notes"}]}]}
JSON
      cat > "$c/prompt_queue_recovery.json" <<'JSON'
{"version":1,"items":[{"text":"polish the README snippets and commit locally","removed_at":1797359354597,"tab":"a1 chat 2","reason":"cleared","batch":2}]}
JSON
    fi
    if [ "$screen" = "messages" ]; then
      cat > "$c/messages.json" <<'JSON'
{"log":[{"id":"mseed1","from":"TAB-PC/a1","target":"a2","preview":"first seeded prompt","state":"answered","note":"first seeded answer","at":1700000002000,"auto":true,"text":"first seeded prompt","target_raw":"a2","from_slot":0,"local_origin":true,"thread_id":"tseed-1","broadcast_id":"","created_ms":1700000000000}],"pending":[]}
JSON
    fi
    if [ "$screen" = "agents" ]; then
      launch_app "$h" "$c" "$log" BUFFDECK_DEV_NAV="$screen" A2A_HUB="$D/agents-hub"
    else
      launch_app "$h" "$c" "$log" BUFFDECK_DEV_NAV="$screen"
    fi
    main_pid="$LAST_PID"
    if ! wait_ctl "$c" 12; then
      fail "narrow app did not start on screen $screen: $(head -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
      return 1
    fi
    sleep 1.5
    if ! kill -0 "$main_pid" 2>/dev/null; then
      fail "narrow app exited on screen $screen: $(head -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
      return 1
    fi
    png="$D/narrow-$screen.png"
    if ! take_shot "$png"; then
      fail "grim failed on narrow screen $screen"
      return 1
    fi
    if ! info="$(check_png "$png" 5000 2>&1)"; then
      fail "narrow screenshot for $screen is not usable: $info"
      return 1
    fi
    case "$info" in
      960x700*) ;;
      *) fail "narrow screenshot for $screen is $info (want 960x700, ...)"; return 1 ;;
    esac
    printf '  %-9s %s\n' "$screen" "$info"
    kill "$main_pid" 2>/dev/null || true
    for _ in $(seq 1 30); do
      kill -0 "$main_pid" 2>/dev/null || break
      sleep 0.05
    done
    kill -9 "$main_pid" 2>/dev/null || true
    wait "$main_pid" 2>/dev/null || true
  done
  # CHAT view at 960x700: live fake CLI tab with one sent prompt.
  local gh="$D/chat-home" gc="$D/chat-cfg" gw="$D/chat-work"
  mkdir -p "$gh" "$gc" "$gw"
  seed_login "$gh" "$gc" "alpha"
  write_settings "$gc" "{\"machine_name\":\"UI-PC\",\"last_cwd\":\"$gw\",\"share_fleet\":false}"
  launch_app "$gh" "$gc" "$D/chat.log" BUFFDECK_DEV_START=0 BUFFDECK_DEV_NAV=visual FAKE_FREEBUFF_READY_MS=400 BUFFDECK_DEV_VISUAL_CHAT=1 BUFFDECK_DEV_CHAT_TEXT="preview prompt" BUFFDECK_DEV_CHAT_SEND_MS=900
  main_pid="$LAST_PID"
  if ! wait_ctl "$gc" 12; then
    fail "narrow app did not start in CHAT view: $(head -c 300 "$D/chat.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 2.2
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "narrow app exited in CHAT view: $(head -c 300 "$D/chat.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  png="$D/narrow-chat.png"
  if ! take_shot "$png"; then
    fail "grim failed on narrow screen chat"
    return 1
  fi
  if ! info="$(check_png "$png" 5000 2>&1)"; then
    fail "narrow screenshot for chat is not usable: $info"
    return 1
  fi
  case "$info" in
    960x700*) ;;
    *) fail "narrow screenshot for chat is $info (want 960x700, ...)"; return 1 ;;
  esac
  printf '  %-9s %s\n' "chat" "$info"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true
  return 0
}

suite_tiny() {
  local D="$WORK/tiny"
  mkdir -p "$D"
  start_sway "$D" "420x800" || return 1
  local screen info png main_pid
  for screen in deck fleet agents history messages visual settings prompts stats; do
    local h="$D/$screen-home" c="$D/$screen-cfg" log="$D/$screen.log"
    mkdir -p "$h" "$c"
    write_settings "$c" '{"share_fleet":false,"freebuff_ack":false,"freebuff_automation_ack":false}'
    if [ "$screen" = "agents" ]; then
      seed_a2a_hub "$D/agents-hub"
    fi
    if [ "$screen" = "prompts" ] || [ "$screen" = "visual" ]; then
      cat > "$c/prompt_queue.json" <<'JSON'
{"version":1,"queues":[{"tab":0,"paused":false,"items":[{"id":1,"text":"audit the login flow and list the edge cases"},{"id":2,"text":"write the release notes"}]}]}
JSON
      cat > "$c/prompt_queue_recovery.json" <<'JSON'
{"version":1,"items":[{"text":"polish the README snippets and commit locally","removed_at":1797359354597,"tab":"a1 chat 2","reason":"cleared","batch":2}]}
JSON
    fi
    if [ "$screen" = "messages" ]; then
      cat > "$c/messages.json" <<'JSON'
{"log":[{"id":"mseed1","from":"TAB-PC/a1","target":"a2","preview":"first seeded prompt","state":"answered","note":"first seeded answer","at":1700000002000,"auto":true,"text":"first seeded prompt","target_raw":"a2","from_slot":0,"local_origin":true,"thread_id":"tseed-1","broadcast_id":"","created_ms":1700000000000}],"pending":[]}
JSON
    fi
    if [ "$screen" = "agents" ]; then
      launch_app "$h" "$c" "$log" BUFFDECK_DEV_NAV="$screen" A2A_HUB="$D/agents-hub"
    else
      launch_app "$h" "$c" "$log" BUFFDECK_DEV_NAV="$screen"
    fi
    main_pid="$LAST_PID"
    if ! wait_ctl "$c" 12; then
      fail "tiny app did not start on screen $screen: $(head -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
      return 1
    fi
    sleep 1.5
    if ! kill -0 "$main_pid" 2>/dev/null; then
      fail "tiny app exited on screen $screen: $(head -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
      return 1
    fi
    png="$D/tiny-$screen.png"
    if ! take_shot "$png"; then
      fail "grim failed on tiny screen $screen"
      return 1
    fi
    if ! info="$(check_png "$png" 5000 420 800 2>&1)"; then
      fail "tiny screenshot for $screen is not usable: $info"
      return 1
    fi
    case "$info" in
      420x800*) ;;
      *) fail "tiny screenshot for $screen is $info (want 420x800, ...)"; return 1 ;;
    esac
    printf '  %-9s %s\n' "$screen" "$info"
    kill "$main_pid" 2>/dev/null || true
    for _ in $(seq 1 30); do
      kill -0 "$main_pid" 2>/dev/null || break
      sleep 0.05
    done
    kill -9 "$main_pid" 2>/dev/null || true
    wait "$main_pid" 2>/dev/null || true
  done
  return 0
}

suite_desktop() {
  local D="$WORK/desktop"
  mkdir -p "$D"
  start_sway "$D" || return 1
  local h="$D/home" c="$D/cfg" log="$D/app.log" main_pid waited rc bell_region
  VPTR="$D/vptr"
  if ! build_vptr "$D"; then
    fail "could not build the virtual pointer click helper"
    return 1
  fi
  mkdir -p "$h" "$c"
  seed_login "$h" "$c" "alpha"
  write_settings "$c" "{\"machine_name\":\"DESK-PC\",\"last_cwd\":\"$h\",\"share_fleet\":false}"
  seed_desktop_hub "$h/desk"
  # Seed the saved screen instead of BUFFDECK_DEV_NAV: the dev hook pins
  # ui_state.json, and this suite checks that clicks change the saved screen.
  printf '{"window":{"x":0.0,"y":0.0,"w":1276.0,"h":693.0},"screen":"deck","tab":0}\n' > "$c/ui_state.json"
  launch_app "$h" "$c" "$log"
  main_pid="$LAST_PID"
  if ! wait_ctl "$c" 12; then
    fail "desktop app did not start: $(head -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  # Baseline snapshot: the desktop card appears, but old threads do not notify.
  sleep 4.5
  take_shot "$D/deck-before.png"
  if grep -q '\[desktop\].*activity' "$log"; then
    fail "baseline desktop snapshot fired activity: $(grep '\[desktop\]' "$log" | head -1)"
    return 1
  fi
  desk_touch "$h/desk" working
  waited=0
  while [ "$waited" -lt 12000 ]; do
    if grep -q '\[desktop\].*Started working · Fix login flow' "$log" \
      && grep -q '\[desktop\].*New thread · Write release notes' "$log"; then
      break
    fi
    sleep 0.25
    waited=$((waited + 250))
  done
  if ! grep -q '\[desktop\].*Started working · Fix login flow' "$log"; then
    fail "desktop start event was not recorded: $(tail -c 300 "$log" | tr '\n' ' ')"
    return 1
  fi
  if ! grep -q '\[desktop\].*New thread · Write release notes' "$log"; then
    fail "new desktop thread event was not recorded"
    return 1
  fi
  sleep 0.5
  take_shot "$D/deck-working.png"
  # The bell button shows DESKTOP events with their blue source label. The
  # NOTIFICATIONS panel drops over the top-right region below the top bar
  # (860,92 400x160), which is clear of the top-bar toast, the bell badge and
  # the clock. That panel is flat, so its PNG crop is much smaller than the
  # busy card content it covers. Each click toggles the panel; retry only
  # while the region still shows the previous state, so a slow repaint, a
  # toast or a card update cannot make the retry flip the toggle twice.
  bell_region="860,92 400x160"
  take_shot "$D/bell-base.png"
  take_region "$D/bell-region-base.png" "$bell_region" 2000
  retry_until 4 0 click_region_open_round "$D/bell.png" "$D/bell-base.png" "$D/bell-region-open.png" "$D/bell-region-base.png" "$bell_region" 1185 50 10000 0.6 6000 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "bell click did not open the DESKTOP events panel (region $(png_size "$D/bell-region-base.png") -> $(png_size "$D/bell-region-open.png") bytes)"
    return 1
  }
  retry_until 4 0 click_region_close_round "$D/bell-closed.png" "$D/bell-region-closed.png" "$D/bell-region-open.png" "$bell_region" 1185 50 10000 0.4 6000 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "second bell click did not close the DESKTOP events panel (region $(png_size "$D/bell-region-open.png") -> $(png_size "$D/bell-region-closed.png") bytes)"
    return 1
  }
  printf '  bell-panel   region crop %s -> %s -> %s bytes (closed -> open -> closed)\n' "$(png_size "$D/bell-region-base.png")" "$(png_size "$D/bell-region-open.png")" "$(png_size "$D/bell-region-closed.png")"
  # HISTORY in the desktop card opens History filtered to DESKTOP threads.
  # A click can be dropped, so click once per round and wait for the debounced
  # ui_state screen after each click.
  retry_until 4 0 click_screen_round "$c" "$main_pid" history 1154 185 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "desktop HISTORY button did not open History (ui_state: $(head -c 200 "$c/ui_state.json" 2>/dev/null | tr '\n' ' '))"
    return 1
  }
  take_shot "$D/history-click.png"
  take_shot "$D/history.png"
  # Back to DECK, then click the first desktop activity row.
  retry_until 4 0 click_screen_round "$c" "$main_pid" deck 32 168 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "DECK click did not switch back to DECK (ui_state: $(head -c 200 "$c/ui_state.json" 2>/dev/null | tr '\n' ' '))"
    return 1
  }
  retry_until 4 0 click_screen_round "$c" "$main_pid" history 600 233 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "desktop feed row did not open History"
    return 1
  }
  take_shot "$D/history-row.png"
  retry_until 4 0 click_screen_round "$c" "$main_pid" deck 32 168 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "DECK click after the feed row did not switch back to DECK (ui_state: $(head -c 200 "$c/ui_state.json" 2>/dev/null | tr '\n' ' '))"
    return 1
  }
  sleep 0.4
  desk_touch "$h/desk" finished
  waited=0
  while [ "$waited" -lt 12000 ]; do
    if grep -q '\[desktop\].*Finished · Fix login flow' "$log"; then
      break
    fi
    sleep 0.25
    waited=$((waited + 250))
  done
  if ! grep -q '\[desktop\].*Finished · Fix login flow' "$log"; then
    fail "desktop finish event was not recorded: $(tail -c 300 "$log" | tr '\n' ' ')"
    return 1
  fi
  sleep 0.8
  take_shot "$D/deck-finished.png"
  printf '  %-12s %s\n' "desktop-feed" "baseline silent; start, new and finish events logged"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true
  kill "$SWAY_PID" 2>/dev/null || true
  wait "$SWAY_PID" 2>/dev/null || true

  # 420 px layout: the desktop card must fit without overflow.
  local th="$D/tiny-home" tc="$D/tiny-cfg" tlog="$D/tiny.log" info
  start_sway "$D/tiny" "420x800" || return 1
  mkdir -p "$th" "$tc"
  seed_login "$th" "$tc" "alpha"
  write_settings "$tc" "{\"machine_name\":\"DESK-PC\",\"last_cwd\":\"$th\",\"share_fleet\":false}"
  seed_desktop_hub "$th/desk"
  launch_app "$th" "$tc" "$tlog" BUFFDECK_DEV_NAV=deck
  main_pid="$LAST_PID"
  if ! wait_ctl "$tc" 12; then
    fail "tiny desktop app did not start: $(head -c 300 "$tlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 4.2
  if ! take_shot "$D/deck-tiny.png"; then
    fail "grim failed on tiny desktop deck"
    return 1
  fi
  if ! info="$(check_png "$D/deck-tiny.png" 5000 420 800 2>&1)"; then
    fail "tiny desktop screenshot is not usable: $info"
    return 1
  fi
  case "$info" in
    420x800*) ;;
    *) fail "tiny desktop screenshot is $info (want 420x800, ...)"; return 1 ;;
  esac
  printf '  %-12s %s\n' "desktop-tiny" "420x800 deck card rendered"
  kill "$main_pid" 2>/dev/null || true
  return 0
}

clicks_rail_round() { # clicks_rail_round <dir> <cfg> <pid>: one MORE/STATS click round; 0 when ui_state shows stats, 2 when the app died
  local d="$1" c="$2" pid="$3" i opened=""
  # Open the rail when the capture still matches the hovered baseline, then
  # click STATS. MORE is a toggle, so after the click poll the capture for up
  # to about 3 s before it counts as lost; a slow repaint must not make the
  # next round click MORE again and close the rail. A lost STATS click leaves
  # the rail open and the next round clicks STATS again without toggling MORE.
  take_shot "$d/more-open.png"
  if [ -s "$d/before-more.png" ] && cmp -s "$d/before-more.png" "$d/more-open.png"; then
    click_at 32 490
    for i in 1 2 3 4 5 6; do
      sleep 0.5
      take_shot "$d/more-open.png" || return 2
      if ! cmp -s "$d/before-more.png" "$d/more-open.png"; then opened=1; break; fi
    done
    [ -n "$opened" ] || return 1
  fi
  click_at 32 499
  sleep 0.6
  take_shot "$d/after-stats-click.png"
  if ! kill -0 "$pid" 2>/dev/null; then
    fail "app exited after clicking MORE then STATS"
    return 2
  fi
  wait_ui_screen "$c" stats 4
}

clicks_brain_close_round() { # <dir> <open.png> <closed.png> <pid>: click CLOSE (two dialog heights: WSL and native Linux fonts), capture, 0 when the screen changed by >= 8000 bytes (a clock tick is bytes); 2 when the app died
  local open="$2" closed="$3" pid="$4" pos x y
  for pos in "920 566" "908 593" "900 590"; do
    x="${pos% *}"
    y="${pos#* }"
    click_at "$x" "$y"
    sleep 0.9
    if ! kill -0 "$pid" 2>/dev/null; then
      fail "app exited after clicking the brain dialog CLOSE button"
      return 2
    fi
    take_shot "$closed" || { fail "grim failed after closing the brain dialog"; return 2; }
    [ "$(png_delta "$open" "$closed")" -ge 8000 ] && return 0
  done
  return 1
}

clicks_night_is() { # clicks_night_is <home> <cfg> <on|off>: 0 when `night status` shows that state (sets out in the caller)
  out="$(msg_cmd "$1" "$2" night status 2>&1)"
  printf '%s\n' "$out" | grep -Fq "night: $3"
}

clicks_night_round() { # clicks_night_round <home> <cfg> <on|off>: one NIGHT MODE click + up to 16 status polls (about 5 s)
  click_at 1110 50
  retry_until 16 0.3 clicks_night_is "$1" "$2" "$3"
}

clicks_use_slot_round() { # clicks_use_slot_round <home> <cfg> <pid>: one USE THIS SLOT click on DECK; 0 when the live login is back, 2 when the app died
  click_at 721 423
  sleep 0.9
  if ! kill -0 "$3" 2>/dev/null; then
    fail "app exited after clicking USE THIS SLOT on DECK"
    return 2
  fi
  [ -f "$1/.config/manicode/credentials.json" ] && [ ! -f "$2/held-accounts/account-1/credentials.json" ]
}

clicks_hold_round() { # clicks_hold_round <cfg> <pid>: CONFIG rail click + HOLD click; 0 when held-accounts has the account, 2 when the app died
  click_at 32 443
  sleep 0.5
  click_at 974 332
  sleep 0.9
  if ! kill -0 "$2" 2>/dev/null; then
    fail "app exited after clicking HOLD in Config"
    return 2
  fi
  [ -f "$1/held-accounts/account-1/credentials.json" ]
}

clicks_logout_round() { # clicks_logout_round <home> <cfg> <pid>: one LOG OUT click; 0 when live and held credentials are gone, 2 when the app died
  click_at 1194 332
  sleep 0.7
  if ! kill -0 "$3" 2>/dev/null; then
    fail "app exited after clicking LOG OUT in Config"
    return 2
  fi
  [ ! -f "$2/held-accounts/account-1/credentials.json" ] && [ ! -f "$1/.config/manicode/credentials.json" ]
}

clicks_logout_all_round() { # clicks_logout_all_round <cfg> <pid>: one LOG OUT ALL click; 0 when no held credentials remain, 2 when the app died
  click_at 1179 679
  sleep 0.7
  if ! kill -0 "$2" 2>/dev/null; then
    fail "app exited after clicking LOG OUT ALL in Config"
    return 2
  fi
  ! find "$1/held-accounts" -name credentials.json 2>/dev/null | grep -q .
}

suite_clicks() {
  local D="$WORK/clicks"
  mkdir -p "$D"
  start_sway "$D" || return 1
  local h="$D/home" c="$D/cfg" log="$D/app.log" main_pid png1 png2 info out rc
  VPTR="$D/vptr"
  if ! build_vptr "$D"; then
    fail "could not build the virtual pointer click helper (need gcc, wayland-scanner and pkg-config wayland-client)"
    return 1
  fi
  mkdir -p "$h" "$c"
  seed_login "$h" "$c" "alpha"
  write_settings "$c" "{\"machine_name\":\"CLICK-PC\",\"last_cwd\":\"$h\",\"share_fleet\":false}"
  # No BUFFDECK_DEV_NAV here: that hook pins ui_state.json to the saved screen,
  # and this suite checks that real clicks change the saved screen.
  # Rail coordinates below use the 1280x720 layout: seven primary items
  # (WORK, DECK, CODE, FLEET, AGENTS, HISTORY, CONFIG) then MORE (38 px).
  # Item centers start at y=113 with a 55 px pitch, so MORE center is y=488
  # and the first extra item (STATS) center is y=537.
  launch_app "$h" "$c" "$log"
  main_pid="$LAST_PID"
  if ! wait_ctl "$c" 12 || ! wait_window 10; then
    fail "clicks app did not start: $(head -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 1.5

  # 1) MORE rail item opens the extra screens; clicking STATS switches to it.
  # With MORE open the rail shrinks its items to fit 720 px: LESS is at
  # y=465, STATS at y=499, MESSAGES at y=548, PROMPTS at y=597, VISUAL at 647.
  # Clicks can be dropped before the rail's hit-test tree is ready. Hover MORE
  # first so the baseline already has the hover state; MORE is open when the
  # rail pixels change, and then the STATS click is retried until the debounced
  # ui_state.json reports stats (about 900 ms).
  move_pointer 32 490
  sleep 0.4
  take_shot "$D/before-more.png" || true
  retry_until 4 0 clicks_rail_round "$D" "$c" "$main_pid" || {
    rc=$?
    if [ "$rc" -eq 1 ]; then
      if [ -s "$D/before-more.png" ] && cmp -s "$D/before-more.png" "$D/more-open.png"; then
        fail "clicking MORE did not open the extra rail items (rail screen unchanged)"
      else
        fail "clicking MORE then STATS did not switch screen (ui_state: $(head -c 200 "$c/ui_state.json" 2>/dev/null | tr '\n' ' '))"
      fi
    fi
    return 1
  }
  printf '  %-12s %s\n' "more-rail" "MORE opened, STATS selected (ui_state screen=stats)"

  # 2) NIGHT MODE chip in the top bar toggles night mode on and off. A click
  # can be dropped, so click once per round and poll the status after each
  # click; the loop stops at the round that confirms the change.
  retry_until 3 0 clicks_night_round "$h" "$c" on || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "clicking NIGHT MODE did not turn night mode on: $(printf '%s' "$out" | head -c 200)"
    return 1
  }
  retry_until 3 0 clicks_night_round "$h" "$c" off || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "clicking NIGHT MODE again did not turn night mode off: $(printf '%s' "$out" | head -c 200)"
    return 1
  }
  printf '  %-12s %s\n' "night-chip" "NIGHT MODE click turned night on, second click turned it off"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # 3) Brain dialog: open through the dev hook, click CLOSE, the dialog goes away.
  local bh="$D/brain-home" bc="$D/brain-cfg"
  mkdir -p "$bh" "$bc"
  seed_login "$bh" "$bc" "alpha"
  write_settings "$bc" "{\"machine_name\":\"CLICK-PC\",\"last_cwd\":\"$bh\",\"share_fleet\":false}"
  launch_app "$bh" "$bc" "$D/brain.log" BUFFDECK_DEV_BRAIN=1
  main_pid="$LAST_PID"
  if ! wait_ctl "$bc" 12 || ! wait_window 10; then
    fail "clicks app did not start with the brain dialog: $(head -c 300 "$D/brain.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 1.8
  png1="$D/brain-open.png"
  if ! take_shot "$png1"; then
    fail "grim failed on the brain dialog"
    return 1
  fi
  if ! info="$(check_png "$png1" 5000 2>&1)"; then
    fail "brain dialog screenshot is not usable: $info"
    return 1
  fi
  # CLOSE button sits at the bottom-right of the brain dialog (see brain-open.png).
  # Its centre is y=566 at 1280x720 (the dialog is about 25 px shorter than the
  # build that had it at y=591, so the old point hit panel padding, not CLOSE).
  # A dropped click leaves the modal up; the closed screen differs from the
  # open one by many KB, so retry until the capture changes that much.
  png2="$D/brain-closed.png"
  retry_until 4 0 clicks_brain_close_round "$D" "$png1" "$png2" "$main_pid" || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "clicking CLOSE did not change the screen (brain dialog may still be open)"
    return 1
  }
  if ! info="$(check_png "$png2" 5000 2>&1)"; then
    fail "brain closed screenshot is not usable: $info"
    return 1
  fi
  # The dialog is modal: while it is open, rail clicks are blocked. Clicking
  # FLEET after CLOSE must switch the saved screen, which proves it closed.
  retry_until 4 0 click_screen_round "$bc" "$main_pid" fleet 32 278 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "brain dialog still blocks the rail after clicking CLOSE (ui_state: $(head -c 200 "$bc/ui_state.json" 2>/dev/null | tr '\n' ' '))"
    return 1
  }
  printf '  %-12s %s\n' "brain-close" "brain dialog CLOSE click closed it (rail click then switched to FLEET)"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # 4) HOLD in Config: click HOLD on Account 1 and check the login moved to held-accounts.
  local sh="$D/set-home" sc="$D/set-cfg"
  mkdir -p "$sh" "$sc"
  seed_login "$sh" "$sc" "alpha"
  write_settings "$sc" "{\"machine_name\":\"CLICK-PC\",\"last_cwd\":\"$sh\",\"share_fleet\":false}"
  launch_app "$sh" "$sc" "$D/settings.log" BUFFDECK_DEV_NAV=settings
  main_pid="$LAST_PID"
  if ! wait_ctl "$sc" 12 || ! wait_window 10; then
    fail "clicks app did not start on settings: $(head -c 300 "$D/settings.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 1.8
  take_shot "$D/settings-before.png" || true
  # Account 1 row: HOLD is the left button of the right-side cluster
  # (HOLD / LOCK / TURN OFF / LOG OUT) at 1280x720. A CONFIG rail or HOLD
  # click can be dropped, so retry both until held-accounts has the login
  # (same helper as the second HOLD below).
  retry_until 4 0 clicks_hold_round "$sc" "$main_pid" || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "HOLD click did not move Account 1 login to held-accounts"
    return 1
  }
  printf '  %-12s %s\n' "hold" "HOLD click moved Account 1 login to held-accounts"
  take_shot "$D/settings-held.png" || true
  # DECK launcher for the held slot shows USE THIS SLOT and LOG OUT. Clicking
  # the DECK rail is retried until the capture leaves the CONFIG screen (the
  # two screens differ by >100 KB, a hover or clock tick by far less).
  retry_until 4 0 click_shot_round "$D/deck-held.png" "$D/settings-held.png" 32 168 10000 1.0 8000 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "DECK rail click did not leave CONFIG for DECK"
    return 1
  }
  # USE THIS SLOT sits on the held-account card (y=423 at 1280x720). A click
  # can be dropped, so click once per round and check the files after each;
  # the loop stops at the round that restores the live login.
  retry_until 4 0 clicks_use_slot_round "$sh" "$sc" "$main_pid" || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "USE THIS SLOT on DECK did not restore Account 1's live login"
    return 1
  }
  printf '  %-12s %s\n' "deck-use" "USE THIS SLOT on DECK restored Account 1's live login"
  # Back to CONFIG; HOLD moves Account 1's live login to held-accounts. A rail
  # or HOLD click can be dropped, so retry both in a bounded loop (clicking
  # CONFIG while it is already shown is harmless).
  retry_until 4 0 clicks_hold_round "$sc" "$main_pid" || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "second HOLD click did not move Account 1 login back to held-accounts"
    return 1
  }
  # One CLI account is the hard cap: LOG OUT (rightmost button of the Account 1
  # row; two clicks LOG OUT -> CONFIRM LOG OUT) must delete the held copy.
  # A click can be dropped or land before CONFIRM LOG OUT is drawn, so click in
  # a bounded loop and check the files after every click (arm, confirm, arm,
  # confirm, ... up to 6 clicks); stop at the click that removes the login so a
  # confirmed logout never gets an extra click on the changed row.
  retry_until 6 0 clicks_logout_round "$sh" "$sc" "$main_pid" || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "LOG OUT did not delete Account 1 live and held credentials"
    return 1
  }
  printf '  %-12s %s\n' "logout" "LOG OUT confirm click deleted the Account 1 held login"
  # LOG OUT ALL sits at the right of LOGIN LIMITS; repeated single clicks clear
  # the rest (the first arms CONFIRM, the next confirms; a dropped click is
  # retried, and the loop stops at the click that clears the list).
  retry_until 6 0 clicks_logout_all_round "$sc" "$main_pid" || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "LOG OUT ALL left held credentials behind"
    return 1
  }
  take_shot "$D/settings-after-logout.png" || true
  printf '  %-12s %s\n' "logout-all" "LOG OUT ALL confirm click left no held logins behind"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # 5) FIND CURRENT CHAT in History with one seeded chat. The selection result is
  #    visual only; this checks the button click keeps the app alive on History.
  local hh="$D/hist-home" hc="$D/hist-cfg" hd
  mkdir -p "$hh" "$hc"
  hd="$hh/.config/manicode/projects/demo/chats/chat-1"
  mkdir -p "$hd"
  printf '[{"variant":"user","content":"hello history"},{"variant":"ai","content":"hi there","isComplete":true}]' > "$hd/chat-messages.json"
  printf '{"level":"INFO","pid":999999,"msg":"demo"}\n' > "$hd/log.jsonl"
  printf 'demo chat\n' > "$hd/chat-title.txt"
  write_settings "$hc" "{\"machine_name\":\"CLICK-PC\",\"last_cwd\":\"$hh\",\"share_fleet\":false}"
  launch_app "$hh" "$hc" "$D/history.log"
  main_pid="$LAST_PID"
  if ! wait_ctl "$hc" 12 || ! wait_window 10; then
    fail "clicks app did not start on history: $(head -c 300 "$D/history.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 1.8
  # Wait for a drawn first frame before the rail click (a slow start can map
  # the window before it paints and handles pointer input).
  take_shot "$D/hist-base.png" 10000 || true
  retry_until 4 0 click_screen_round "$hc" "$main_pid" history 32 388 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "HISTORY rail click did not open History (ui_state: $(head -c 200 "$hc/ui_state.json" 2>/dev/null | tr '\n' ' '))"
    return 1
  }
  sleep 0.4
  take_shot "$D/history-before.png" || true
  # FIND CURRENT CHAT sits in the left pane header row under the search box.
  click_at 154 226
  sleep 0.9
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "app exited after clicking FIND CURRENT CHAT"
    return 1
  fi
  if ! wait_ui_screen "$hc" history 4; then
    fail "FIND CURRENT CHAT click left the History screen (ui_state: $(head -c 200 "$hc/ui_state.json" 2>/dev/null | tr '\n' ' '))"
    return 1
  fi
  printf '  %-12s %s\n' "find-chat" "FIND CURRENT CHAT click kept the app alive on History (selection is visual only)"
  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true
  return 0
}

suite_scale() {
  local D="$WORK/scale"
  mkdir -p "$D"
  local scale screen h c log main_pid png info attempt shot_err shot_ok
  for scale in 90 125; do
    for screen in deck visual settings; do
      shot_ok=""
      shot_err=""
      # A headless sway can die mid-suite ("Error trying to flush the wayland
      # display: Io error: Broken pipe"), which left the next app on a dead
      # compositor and its capture blank. Give every attempt a fresh sway in
      # its own runtime dir, and retry the screen once when the capture is
      # blank or the compositor exited; every retry uses fresh temp homes.
      for attempt in 1 2 3; do
        h="$D/$scale-$screen-$attempt-home" c="$D/$scale-$screen-$attempt-cfg" log="$D/$scale-$screen-$attempt.log"
        mkdir -p "$h" "$c"
        write_settings "$c" "{\"machine_name\":\"SCALE-PC\",\"last_cwd\":\"$h\",\"share_fleet\":false,\"ui_scale\":\"$scale\"}"
        if [ -n "${SWAY_PID:-}" ]; then
          kill "$SWAY_PID" 2>/dev/null || true
          wait "$SWAY_PID" 2>/dev/null || true
          SWAY_PID=""
        fi
        start_sway "$D/sway-$scale-$screen-$attempt" || return 1
        launch_app "$h" "$c" "$log" BUFFDECK_DEV_NAV="$screen"
        main_pid="$LAST_PID"
        if ! wait_ctl "$c" 12; then
          fail "scale $scale app did not start on $screen: $(head -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
          return 1
        fi
        sleep 1.5
        if ! kill -0 "$main_pid" 2>/dev/null; then
          fail "scale $scale app exited on $screen: $(head -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
          return 1
        fi
        png="$D/scale-$scale-$screen.png"
        shot_err=""
        if ! take_shot "$png"; then
          shot_err="grim failed"
        elif ! info="$(check_png "$png" 5000 2>&1)"; then
          shot_err="$info"
        else
          case "$info" in
            1280x720*) ;;
            *) shot_err="$info (want 1280x720, ...)" ;;
          esac
        fi
        if [ -z "$shot_err" ] && ! kill -0 "$SWAY_PID" 2>/dev/null; then
          shot_err="headless sway exited during capture"
        fi
        kill "$main_pid" 2>/dev/null || true
        for _ in $(seq 1 30); do
          kill -0 "$main_pid" 2>/dev/null || break
          sleep 0.05
        done
        kill -9 "$main_pid" 2>/dev/null || true
        wait "$main_pid" 2>/dev/null || true
        if [ -z "$shot_err" ]; then
          shot_ok=1
          break
        fi
      done
      if [ -z "$shot_ok" ]; then
        if [ "$shot_err" = "grim failed" ]; then
          fail "grim failed on scale $scale screen $screen"
        else
          fail "scale $scale screenshot for $screen is not usable: $shot_err"
        fi
        return 1
      fi
      printf '  %-12s %s\n' "$scale-$screen" "$info"
    done
  done
  return 0
}

suite_link() {
  local D="$WORK/link"
  mkdir -p "$D/a/work" "$D/b/work"
  start_sway "$D" || return 1
  local P1 P2 apid
  read -r P1 P2 <<< "$(free_ports)"
  if [ -z "${P1:-}" ] || [ -z "${P2:-}" ]; then
    fail "could not pick two free loopback ports"
    return 1
  fi
  seed_login "$D/a/home" "$D/a/cfg" "alpha"
  seed_login "$D/b/home" "$D/b/cfg" "beta"
  mkdir -p "$D/b/bin"
  ln -sf "$ROOT/scripts/fake-provider" "$D/b/bin/kilo"
  write_settings "$D/a/cfg" "{\"machine_name\":\"LINK-A\",\"share_fleet\":true,\"fleet_port\":$P1,\"peers\":[\"127.0.0.1:$P2\"],\"last_cwd\":\"$D/a/work\"}"
  write_settings "$D/b/cfg" "{\"machine_name\":\"LINK-B\",\"share_fleet\":true,\"fleet_port\":$P2,\"peers\":[\"127.0.0.1:$P1\"],\"last_cwd\":\"$D/b/work\",\"provider_slots\":[{\"provider\":\"kilo\",\"enabled\":true}]}"
  launch_app "$D/a/home" "$D/a/cfg" "$D/a/app.log" BUFFDECK_DEV_START=0
  apid="$LAST_PID"
  launch_app "$D/b/home" "$D/b/cfg" "$D/b/app.log" BUFFDECK_DEV_START=0 "PATH=$D/b/bin:$PATH" "FAKE_PROVIDER_LOG=$D/b/provider.log" "FAKE_PROVIDER_PIDFILE=$D/b/cfg/fake-pids"
  wait_ctl "$D/a/cfg" 12 || { fail "instance A did not start"; return 1; }
  wait_ctl "$D/b/cfg" 12 || { fail "instance B did not start"; return 1; }
  if ! wait_in_list 15 "$D/a/home" "$D/a/cfg" -E '^  LINK-B/a1  .*\[(idle|working)\]'; then
    dump_list "$D/a/home" "$D/a/cfg"
    fail "LINK-A does not see LINK-B/a1 online"
    return 1
  fi
  # Both sides must know the other PC before a manual pair: B looks LINK-A up by name.
  if ! wait_in_list 15 "$D/b/home" "$D/b/cfg" -E '^  LINK-A/a1  .*\[(idle|working)\]'; then
    dump_list "$D/b/home" "$D/b/cfg"
    fail "LINK-B does not see LINK-A/a1 online"
    return 1
  fi
  local out rc pcode
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" pair-show 2>&1)"
  pcode="$(printf '%s\n' "$out" | sed -n 's/^pairing code: //p' | head -1)"
  if [ -z "$pcode" ]; then
    fail "pair-show gave no code: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/b/home" "$D/b/cfg" pair LINK-A "$pcode" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "paired with LINK-A"; then
    fail "pair LINK-A failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  # 1) Mail crosses the LAN: A sends to LINK-B/a1, B reads it.
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" mail send LINK-B/a1 "link mail" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "mail send to LINK-B/a1 failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! out="$(msg_cmd "$D/b/home" "$D/b/cfg" mail read --all --peek 2>&1)" \
    || ! printf '%s\n' "$out" | grep -Fq "link mail"; then
    fail "LINK-B did not receive the LAN mail: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  # 2) Bus crosses the LAN: A posts, B reads and waits.
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" bus post link "hello link" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "bus post failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  if ! out="$(msg_cmd "$D/b/home" "$D/b/cfg" bus read --topic link 2>&1)" \
    || ! printf '%s\n' "$out" | grep -Fq "hello link"; then
    fail "LINK-B did not see the LAN bus event: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  local head
  head="$(printf '%s\n' "$out" | sed -n 's/^head seq \([0-9][0-9]*\)$/\1/p' | head -1)"
  out="$(msg_cmd "$D/b/home" "$D/b/cfg" bus wait --since "${head:-1}" --timeout 1 2>&1)"
  rc=$?
  if [ "$rc" -ne 2 ]; then
    fail "bus wait timeout exited $rc (want 2): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  # 3) Auto-pair route exists on the fleet server (400, not 404).
  local status=""
  for i in $(seq 1 40); do
    out="$(python3 - "$P1" <<'PY'
import http.client, json, sys
body = json.dumps({})
c = http.client.HTTPConnection("127.0.0.1", int(sys.argv[1]), timeout=4)
try:
    c.request("POST", "/pair/auto", body=body, headers={"Content-Type": "application/json"})
    r = c.getresponse()
    print(r.status, r.read().decode(), sep=" ")
except OSError as e:
    print("000", e, sep=" ")
PY
)" 2>/dev/null
    status="${out%% *}"
    [ "$status" != "000" ] && break
    sleep 0.15
  done
  if [ "$status" != "400" ] || ! printf '%s' "$out" | grep -Fq "bad beacon id"; then
    fail "POST /pair/auto gave '$status' (want 400 bad beacon id): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 4) Shared task board: one task on each PC; both boards show both homes in
  #    the same WAITING column, and every row names its home PC.
  local ta tb ok i
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" task add "Link task from A" --project link-a 2>&1)"
  rc=$?
  ta="$(printf '%s\n' "$out" | sed -n 's/^task added \([^ :]*\): .*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$ta" ]; then
    fail "task add on LINK-A failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/b/home" "$D/b/cfg" task add "Link task from B" --project link-b 2>&1)"
  rc=$?
  tb="$(printf '%s\n' "$out" | sed -n 's/^task added \([^ :]*\): .*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$tb" ]; then
    fail "task add on LINK-B failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  link_board_has() { # link_board_has <home> <cfg> <column> <id> <home_pc> [worker]
    local bout
    bout="$(msg_cmd "$1" "$2" task board --json 2>/dev/null)" || return 1
    printf '%s' "$bout" | python3 -c '
import json, sys
col, tid, home, worker = sys.argv[1:5]
try:
    v = json.load(sys.stdin)
except Exception:
    sys.exit(1)
rows = v.get("columns", {}).get(col, [])
row = next((r for r in rows if r.get("id") == tid), None)
if not row or row.get("home") != home:
    sys.exit(1)
if worker and row.get("worker") != worker:
    sys.exit(1)
raise SystemExit(0)
' "$3" "$4" "$5" "${6:-}"
  }
  ok=0
  for i in $(seq 1 40); do
    if link_board_has "$D/a/home" "$D/a/cfg" waiting "$ta" LINK-A \
      && link_board_has "$D/a/home" "$D/a/cfg" waiting "$tb" LINK-B \
      && link_board_has "$D/b/home" "$D/b/cfg" waiting "$ta" LINK-A \
      && link_board_has "$D/b/home" "$D/b/cfg" waiting "$tb" LINK-B; then
      ok=1
      break
    fi
    sleep 0.25
  done
  if [ "$ok" -ne 1 ]; then
    fail "task board did not show both PCs' tasks in WAITING: $(msg_cmd "$D/a/home" "$D/a/cfg" task board 2>&1 | head -c 400)"
    return 1
  fi
  # Plain board output shows column headings, home labels, and claims.
  out="$(msg_cmd "$D/b/home" "$D/b/cfg" task board 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "[LINK-B] $tb" \
    || ! printf '%s\n' "$out" | grep -Fq "[LINK-A] $ta" \
    || ! printf '%s\n' "$out" | grep -Fq "CLAIMS ("; then
    fail "task board text output was wrong: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi

  # 5) Claims cross the LAN over signed agent trust and show on the board.
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" claim src/link.rs --note link --ttl 120 --owner LINK-A/a1 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed src/link.rs by LINK-A/a1"; then
    fail "claim on LINK-A failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  ok=0
  for i in $(seq 1 40); do
    out="$(msg_cmd "$D/b/home" "$D/b/cfg" claims 2>&1)" || true
    if printf '%s\n' "$out" | grep -Fq "src/link.rs" \
      && printf '%s\n' "$out" | grep -Fq "LINK-A/a1"; then
      ok=1
      break
    fi
    sleep 0.25
  done
  if [ "$ok" -ne 1 ]; then
    fail "LINK-B did not see LINK-A's claim: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/b/home" "$D/b/cfg" claim src/link.rs --owner LINK-B/a1 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed by LINK-A/a1"; then
    fail "LINK-A's remote claim did not block LINK-B's claim (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  ok=0
  for i in $(seq 1 40); do
    out="$(msg_cmd "$D/a/home" "$D/a/cfg" task board --json 2>/dev/null)" || true
    if printf '%s' "$out" | python3 -c '
import json, sys
try:
    v = json.load(sys.stdin)
except Exception:
    sys.exit(1)
raise SystemExit(0 if any(c.get("path") == "src/link.rs" and c.get("owner") == "LINK-A/a1" for c in v.get("claims", [])) else 1)
'; then
      ok=1
      break
    fi
    sleep 0.25
  done
  if [ "$ok" -ne 1 ]; then
    fail "LINK-A's board did not include the claim: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi

  # 6) Signed remote assign: LINK-A assigns LINK-B's task to LINK-B/a1; both
  #    boards move it to RUNNING with home LINK-B and worker LINK-B/a1.
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" task assign "$tb" LINK-B/a1 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "assigned $tb to LINK-B/a1"; then
    fail "remote task assign failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  ok=0
  for i in $(seq 1 40); do
    if link_board_has "$D/a/home" "$D/a/cfg" running "$tb" LINK-B LINK-B/a1 \
      && link_board_has "$D/b/home" "$D/b/cfg" running "$tb" LINK-B LINK-B/a1 \
      && link_board_has "$D/a/home" "$D/a/cfg" waiting "$ta" LINK-A \
      && link_board_has "$D/b/home" "$D/b/cfg" waiting "$ta" LINK-A; then
      ok=1
      break
    fi
    sleep 0.25
  done
  if [ "$ok" -ne 1 ]; then
    fail "assigned task not in RUNNING on both boards: $(msg_cmd "$D/a/home" "$D/a/cfg" task board 2>&1 | head -c 400)"
    return 1
  fi

  # 6b) LAN mesh notes: A -> B over the signed bus push; a remote note from
  #     another PC with the same alias is visible, while A's own note stays
  #     hidden on A. Explicit mesh sync also reports pulled events.
  out="$(BUFFDECK_AGENT=kilo msg_cmd "$D/a/home" "$D/a/cfg" mesh send freebuff "lan mesh note" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "pushed 1 peer(s)"; then
    fail "mesh send A->B did not push to the paired peer (exit $rc): $(printf '%s' "$out" | head -c 240)"
    return 1
  fi
  ok=0
  for i in $(seq 1 60); do
    out="$(BUFFDECK_AGENT=freebuff msg_cmd "$D/b/home" "$D/b/cfg" mesh inbox --peek 2>&1)" || true
    if printf '%s\n' "$out" | grep -Fq "lan mesh note"; then
      ok=1
      break
    fi
    sleep 0.25
  done
  if [ "$ok" -ne 1 ]; then
    fail "LINK-B did not receive the LAN mesh note: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(BUFFDECK_AGENT=freebuff msg_cmd "$D/a/home" "$D/a/cfg" mesh send freebuff "remote same alias note" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "same-alias mesh send failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  ok=0
  for i in $(seq 1 60); do
    out="$(BUFFDECK_AGENT=freebuff msg_cmd "$D/b/home" "$D/b/cfg" mesh inbox --peek 2>&1)" || true
    if printf '%s\n' "$out" | grep -Fq "remote same alias note"; then
      ok=1
      break
    fi
    sleep 0.25
  done
  if [ "$ok" -ne 1 ]; then
    fail "LINK-B dropped a remote mesh note that used its own alias: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(BUFFDECK_AGENT=freebuff msg_cmd "$D/a/home" "$D/a/cfg" mesh inbox --peek 2>&1)" || true
  if printf '%s\n' "$out" | grep -Fq "remote same alias note"; then
    fail "LINK-A showed its own mesh note in its inbox"
    return 1
  fi
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" mesh sync 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "pulled "; then
    fail "mesh sync did not pull peer events (exit $rc): $(printf '%s' "$out" | head -c 240)"
    return 1
  fi
  printf '  %-12s %s\n' "mesh-lan" "note crossed A->B, remote same-alias note visible, own note hidden, mesh sync pulled"

  # 6c) Remote worker dispatch: A queues a job on LINK-B; B's fake Kilo
  #     provider PTY receives it and B's own queue records the job.
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" worker send --pc LINK-B kilo "remote job from A" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "on LINK-B"; then
    fail "worker send --pc LINK-B failed (exit $rc): $(printf '%s' "$out" | head -c 280)"
    return 1
  fi
  pat=$'INPUT\tkilo\tremote job from A'
  deadline=$(( $(now_ms) + 15000 ))
  while [ "$(now_ms)" -lt "$deadline" ]; do
    grep -Fq -- "$pat" "$D/b/provider.log" 2>/dev/null && break
    sleep 0.15
  done
  if ! grep -Fq -- "$pat" "$D/b/provider.log" 2>/dev/null; then
    fail "LINK-B provider did not receive the remote worker job: $(tail -c 300 "$D/b/provider.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! msg_cmd "$D/b/home" "$D/b/cfg" worker status 2>&1 | grep -Fq "remote job from A"; then
    fail "LINK-B worker queue does not show the remote job"
    return 1
  fi
  printf '  %-12s %s\n' "worker-lan" "worker send --pc LINK-B queued on B and B's fake Kilo provider received it"

  # 6d) Remote worker admin: A reads LINK-B's bounded queue and cancels a
  #     second job before B's 1.8 s pacing sends it to the fake provider.
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" worker status --pc LINK-B 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] \
    || ! printf '%s\n' "$out" | grep -Fq "worker queue on LINK-B:" \
    || ! printf '%s\n' "$out" | grep -Fq "remote job from A"; then
    fail "worker status --pc LINK-B failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" worker send --pc LINK-B kilo "cancel me from A" 2>&1)"
  rc=$?
  cid="$(printf '%s\n' "$out" | sed -n 's/^worker job \([^ ]*\) queued for .* on LINK-B$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$cid" ]; then
    fail "second remote worker send failed (exit $rc): $(printf '%s' "$out" | head -c 280)"
    return 1
  fi
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" worker cancel --pc LINK-B "$cid" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "worker job $cid cancelled on LINK-B"; then
    fail "worker cancel --pc LINK-B $cid failed (exit $rc): $(printf '%s' "$out" | head -c 280)"
    return 1
  fi
  out="$(msg_cmd "$D/a/home" "$D/a/cfg" worker status --pc LINK-B 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] \
    || ! printf '%s\n' "$out" | grep -Fq "$cid" \
    || ! printf '%s\n' "$out" | grep -Fq "cancelled"; then
    fail "remote worker status did not show the cancelled job: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/b/home" "$D/b/cfg" worker status 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "cancel me from A" \
    || ! printf '%s\n' "$out" | grep -Fq "cancelled"; then
    fail "LINK-B local worker status did not show the remote cancel: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if grep -Fq -- $'INPUT\tkilo\tcancel me from A' "$D/b/provider.log" 2>/dev/null; then
    fail "LINK-B provider received a job that was cancelled remotely"
    return 1
  fi
  printf '  %-12s %s\n' "worker-admin" "worker status --pc LINK-B read the queue and worker cancel --pc cancelled a pending job"

  # 7) Remote task and worker routes stay signed; there is no remote settings route.
  out="$(python3 - "$P1" <<'PY'
import http.client, json, sys
port = int(sys.argv[1])
c = http.client.HTTPConnection("127.0.0.1", port, timeout=4)
c.request("POST", "/task-assign", body=json.dumps({"id": "x", "worker": "LINK-B/a1"}), headers={"Content-Type": "application/json"})
r = c.getresponse()
print("assign", r.status, r.read().decode())
c = http.client.HTTPConnection("127.0.0.1", port, timeout=4)
c.request("POST", "/worker-send", body=json.dumps({"target": "kilo", "text": "unsigned job"}), headers={"Content-Type": "application/json"})
r = c.getresponse()
print("worker", r.status, r.read().decode())
c = http.client.HTTPConnection("127.0.0.1", port, timeout=4)
c.request("POST", "/worker-list", body=json.dumps({"peer": "LINK-A"}), headers={"Content-Type": "application/json"})
r = c.getresponse()
print("worker-list", r.status, r.read().decode())
c = http.client.HTTPConnection("127.0.0.1", port, timeout=4)
c.request("POST", "/worker-cancel", body=json.dumps({"id": "w1-1"}), headers={"Content-Type": "application/json"})
r = c.getresponse()
print("worker-cancel", r.status, r.read().decode())
c = http.client.HTTPConnection("127.0.0.1", port, timeout=4)
c.request("POST", "/settings", body="{}", headers={"Content-Type": "application/json"})
r = c.getresponse()
print("settings", r.status)
PY
)" 2>/dev/null
  if ! printf '%s\n' "$out" | grep -Fq "assign 403 " \
    || ! printf '%s\n' "$out" | grep -Fq "worker 403 " \
    || ! printf '%s\n' "$out" | grep -Fq "worker-list 403 " \
    || ! printf '%s\n' "$out" | grep -Fq "worker-cancel 403 " \
    || [ "$(printf '%s\n' "$out" | grep -Fc "missing signature")" -lt 4 ] \
    || ! printf '%s\n' "$out" | grep -Fq "settings 404"; then
    fail "remote task-assign/worker-send/worker-list/worker-cancel/settings gate was wrong: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi

  # 8) Offline outbox: stop A, queue a note through the CLI fallback, restart
  #    A, and let the running app flush it to B.
  kill "$apid" 2>/dev/null || true
  for i in $(seq 1 60); do
    kill -0 "$apid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$apid" 2>/dev/null || true
  wait "$apid" 2>/dev/null || true
  out="$(BUFFDECK_AGENT=freebuff msg_cmd "$D/a/home" "$D/a/cfg" mesh send freebuff "offline outbox note" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "queued for LAN sync when BuffDeck starts"; then
    fail "offline mesh send did not queue in the outbox (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if ! grep -Fq "offline outbox note" "$D/a/cfg/mesh-outbox.json" 2>/dev/null; then
    fail "offline mesh send wrote no mesh-outbox.json entry"
    return 1
  fi
  launch_app "$D/a/home" "$D/a/cfg" "$D/a/app.log" BUFFDECK_DEV_START=0
  apid="$LAST_PID"
  if ! wait_ctl "$D/a/cfg" 12; then
    fail "LINK-A did not restart for the outbox flush"
    return 1
  fi
  # Wait for the restarted app's automatic 4 s bus sync to flush the outbox.
  ok=0
  deadline=$(( $(now_ms) + 25000 ))
  while [ "$(now_ms)" -lt "$deadline" ]; do
    out="$(BUFFDECK_AGENT=freebuff msg_cmd "$D/b/home" "$D/b/cfg" mesh inbox --peek 2>&1)" || true
    if printf '%s\n' "$out" | grep -Fq "offline outbox note"; then
      ok=1
      break
    fi
    sleep 0.4
  done
  if [ "$ok" -ne 1 ]; then
    fail "restarted LINK-A did not flush the offline outbox to LINK-B: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  # The peer can show the note before LINK-A's tick finishes clearing its own
  # outbox file; give the flush a few seconds before failing.
  ok=0
  deadline=$(( $(now_ms) + 8000 ))
  while [ "$(now_ms)" -lt "$deadline" ]; do
    if ! grep -Fq "offline outbox note" "$D/a/cfg/mesh-outbox.json" 2>/dev/null; then
      ok=1
      break
    fi
    sleep 0.25
  done
  if [ "$ok" -ne 1 ]; then
    fail "mesh-outbox.json still holds the note after the peer accepted it"
    return 1
  fi
  printf '  %-12s %s\n' "mesh-outbox" "offline mesh send queued locally; restarted app flushed it to LINK-B and cleared the entry"
  return 0
}

suite_build() {
  local D="$WORK/build"
  mkdir -p "$D/work" "$D/work-a2a"
  seed_a2a_hub "$D/a2a-hub"
  cat > "$D/fake-a2a" <<'SH'
#!/bin/sh
printf '%s\n' "$@" >> "$FAKE_A2A_LOG"
echo '{}'
SH
  chmod +x "$D/fake-a2a"
  : > "$D/a2a-calls.log"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"BUILD-PC\",\"last_cwd\":\"$D/work\",\"share_fleet\":false}"
  local out rc bid plan tid review bid2 plan2 tid2 st i info main_pid bid_a2a plan_a2a tid_a2a review_a2a a2a_ok
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_NAV=visual BUFFDECK_DEV_START=none A2A_HUB="$D/a2a-hub" A2A_AGENT="linux-buffy" A2A_BIN="$D/fake-a2a" FAKE_A2A_LOG="$D/a2a-calls.log"
  main_pid="$LAST_PID"
  if ! wait_ctl "$D/cfg" 12; then
    fail "build app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi

  # 0) Bare `build` lists builds without crashing.
  out="$(msg_cmd "$D/home" "$D/cfg" build 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "No builds."; then
    fail "bare build list failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi

  # 1) Create a build and close its plan task.
  out="$(msg_cmd "$D/home" "$D/cfg" build create "Self build" --goal "make a file" --folder "$D/work" --verify "test -f made.txt" 2>&1)"
  rc=$?
  bid="$(printf '%s\n' "$out" | sed -n 's/^build created \([^: ]*\): .*$/\1/p' | head -1)"
  plan="$(printf '%s\n' "$out" | sed -n 's/^.*(plan task \([^)]*\)).*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$bid" ] || [ -z "$plan" ]; then
    fail "build create failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task next 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed $plan for a"; then
    fail "task next did not claim the plan task (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task done "$plan" "planned" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "task $plan done"; then
    fail "plan task done failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi

  # 2) Add a dependent build task, finish it, and let build step verify it.
  out="$(msg_cmd "$D/home" "$D/cfg" task add "Write made.txt" --project buildtest --build "$bid" --stage build --folder "$D/work" --verify "test -f made.txt" --after "$plan" 2>&1)"
  rc=$?
  tid="$(printf '%s\n' "$out" | sed -n 's/^task added \([^ ]*\): .*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$tid" ]; then
    fail "build task add failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task next 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed $tid for a"; then
    fail "task next did not claim the build task (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  touch "$D/work/made.txt"
  out="$(msg_cmd "$D/home" "$D/cfg" task done "$tid" "wrote file" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "verify pending"; then
    fail "task done did not wait for verify (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" build step 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "build step failed after task done (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi

  # 3) build step creates the review task; close it and let verify finish the build.
  review=""
  for i in $(seq 1 8); do
    review="$(python3 - "$D/cfg/tasks.json" "$bid" <<'PY'
import json, sys
path, bid = sys.argv[1], sys.argv[2]
try:
    tasks = json.load(open(path)).get("tasks", [])
except Exception:
    tasks = []
for t in tasks:
    if t.get("build_id") == bid and t.get("stage") == "review" and t.get("status") in ("pending", "claimed"):
        print(t.get("id", ""))
        break
PY
)"
    [ -n "$review" ] && break
    msg_cmd "$D/home" "$D/cfg" build step >/dev/null 2>&1 || true
    sleep 0.2
  done
  if [ -z "$review" ]; then
    fail "build step did not create a review task: $(msg_cmd "$D/home" "$D/cfg" build status "$bid" 2>&1 | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task next 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed $review for a"; then
    fail "task next did not claim the review task (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task done "$review" "reviewed" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "verify pending"; then
    fail "review task done did not wait for verify (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  st=""
  for i in $(seq 1 8); do
    st="$(python3 - "$D/cfg/builds.json" "$bid" <<'PY'
import json, sys
path, bid = sys.argv[1], sys.argv[2]
try:
    builds = json.load(open(path)).get("builds", [])
except Exception:
    builds = []
for b in builds:
    if b.get("id") == bid:
        print(b.get("status", ""))
        break
PY
)"
    [ "$st" = "done" ] && break
    msg_cmd "$D/home" "$D/cfg" build step >/dev/null 2>&1 || true
    sleep 0.2
  done
  if [ "$st" != "done" ]; then
    fail "build did not finish after review (status '$st'): $(msg_cmd "$D/home" "$D/cfg" build status "$bid" 2>&1 | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" build status "$bid" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "$bid"; then
    fail "build status failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  # 3b) Build report: CLI markdown and saved file with verify evidence.
  out="$(msg_cmd "$D/home" "$D/cfg" build report "$bid" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] \
    || ! printf '%s\n' "$out" | grep -Fq "# Build: Self build" \
    || ! printf '%s\n' "$out" | grep -Fq "Verify and review evidence" \
    || ! printf '%s\n' "$out" | grep -Fq "Write made.txt" \
    || ! printf '%s\n' "$out" | grep -Fq "verify passed"; then
    fail "build report missing evidence (exit $rc): $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  if [ ! -s "$D/cfg/builds/$bid.md" ] || ! grep -Fq "verify passed" "$D/cfg/builds/$bid.md"; then
    fail "saved build report missing: $D/cfg/builds/$bid.md"
    return 1
  fi
  printf '  %-12s %s\n' "build-pass" "plan, build, verify, review and done loop passed"
  printf '  %-12s %s\n' "build-report" "markdown report and saved evidence file passed"

  # 4) Failing verify: task returns to pending with check_state failed and output.
  out="$(msg_cmd "$D/home" "$D/cfg" build create "Fail build" --goal "prove verify failure" --folder "$D/work" --verify "false" --rounds 1 2>&1)"
  rc=$?
  bid2="$(printf '%s\n' "$out" | sed -n 's/^build created \([^: ]*\): .*$/\1/p' | head -1)"
  plan2="$(printf '%s\n' "$out" | sed -n 's/^.*(plan task \([^)]*\)).*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$bid2" ] || [ -z "$plan2" ]; then
    fail "second build create failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task next 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed $plan2 for a"; then
    fail "task next did not claim the second plan task: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task done "$plan2" "planned" 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "task $plan2 done"; then
    fail "second plan task done failed: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task add "Fail check" --project buildtest --build "$bid2" --stage build --folder "$D/work" --verify "false" --after "$plan2" 2>&1)"
  rc=$?
  tid2="$(printf '%s\n' "$out" | sed -n 's/^task added \([^ ]*\): .*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$tid2" ]; then
    fail "failing build task add failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task next 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed $tid2 for a"; then
    fail "task next did not claim the failing verify task: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task done "$tid2" "done" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "verify pending"; then
    fail "failing task done did not wait for verify (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" build step >/dev/null 2>&1 || true
  local verify_state=""
  for i in $(seq 1 6); do
    verify_state="$(python3 - "$D/cfg/tasks.json" "$tid2" <<'PY'
import json, sys
path, tid = sys.argv[1], sys.argv[2]
try:
    tasks = json.load(open(path)).get("tasks", [])
except Exception:
    tasks = []
for t in tasks:
    if t.get("id") == tid:
        print(t.get("check_state", "") + "|" + t.get("status", "") + "|" + t.get("check", ""))
        break
PY
)"
    case "$verify_state" in
      failed\|pending\|?*) break ;;
    esac
    msg_cmd "$D/home" "$D/cfg" build step >/dev/null 2>&1 || true
    sleep 0.2
  done
  case "$verify_state" in
    failed\|pending\|?*) ;;
    *) fail "failing verify did not leave the task pending with a failed check: $verify_state"; return 1 ;;
  esac
  out="$(msg_cmd "$D/home" "$D/cfg" task list --project buildtest 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "Fail check" \
    || ! printf '%s\n' "$out" | grep -Eq 'verify[^[:alnum:]]*failed'; then
    fail "task list did not show the failed verify: $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" build report "$bid2" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] \
    || ! printf '%s\n' "$out" | grep -Fq "Fail check" \
    || ! printf '%s\n' "$out" | grep -Fq "Verify: failed"; then
    fail "failing build report did not show the failed verify (exit $rc): $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  printf '  %-12s %s\n' "build-fail" "failed verify stayed pending with the error shown"
  printf '  %-12s %s\n' "build-evidence" "failed check kept in the saved report"

  # 4b) A2A: import an open ask and turn one into a linked build.
  local a2a_msg="20261218T100000.000000Z-aaaa"
  out="$(export A2A_HUB="$D/a2a-hub" A2A_AGENT="linux-buffy"; msg_cmd "$D/home" "$D/cfg" a2a import 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "imported 1 a2a task(s)"; then
    fail "a2a import failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task list --project a2a 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "check the queue"; then
    fail "a2a import did not add the task: $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  out="$(export A2A_HUB="$D/a2a-hub" A2A_AGENT="linux-buffy"; msg_cmd "$D/home" "$D/cfg" build from-a2a "$a2a_msg" --folder "$D/work-a2a" --verify "test -f done.txt" 2>&1)"
  rc=$?
  bid_a2a="$(printf '%s\n' "$out" | sed -n 's/^build created \([^: ]*\): .*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$bid_a2a" ] \
    || ! printf '%s\n' "$out" | grep -Fq "from a2a"; then
    fail "build from-a2a failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(export A2A_HUB="$D/a2a-hub" A2A_AGENT="linux-buffy"; msg_cmd "$D/home" "$D/cfg" build from-a2a "$a2a_msg" --folder "$D/work-a2a" --verify "test -f done.txt" 2>&1)"
  rc=$?
  if [ "$rc" -eq 0 ] || ! printf '%s\n' "$out" | grep -Fq "already exists"; then
    fail "duplicate build from-a2a was not refused (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  printf '  %-12s %s\n' "a2a-build" "imported ask and linked build creation passed"

  # 4c) Complete the linked build and prove close publishes the a2a reply and
  # done receipt through the control step path (fake a2a logs every call).
  plan_a2a="$(python3 - "$D/cfg/tasks.json" "$bid_a2a" <<'PY'
import json, sys
path, bid = sys.argv[1], sys.argv[2]
try:
    tasks = json.load(open(path)).get("tasks", [])
except Exception:
    tasks = []
for t in tasks:
    if t.get("build_id") == bid and t.get("stage") == "plan":
        print(t.get("id", ""))
        break
PY
)"
  if [ -z "$plan_a2a" ]; then
    fail "linked a2a build has no plan task"
    return 1
  fi
  if [ -n "$(python3 - "$D/cfg/tasks.json" <<'PY'
import json, sys
try:
    tasks = json.load(open(sys.argv[1])).get("tasks", [])
except Exception:
    tasks = []
print("\n".join(t.get("id", "") for t in tasks if t.get("source") == "a2a:20261218T100000.000000Z-aaaa"))
PY
)" ]; then
    fail "a2a message still has both a task and a linked build"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task claim "$plan_a2a" a1 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed $plan_a2a for"; then
    fail "task claim did not claim the linked a2a plan task (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task done "$plan_a2a" "planned linked work" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "task $plan_a2a done"; then
    fail "linked a2a plan task done failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task add "Linked work" --project a2a --build "$bid_a2a" --stage build --folder "$D/work-a2a" --verify "test -f done.txt" --after "$plan_a2a" 2>&1)"
  rc=$?
  tid_a2a="$(printf '%s\n' "$out" | sed -n 's/^task added \([^ ]*\): .*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$tid_a2a" ]; then
    fail "linked a2a build task add failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task claim "$tid_a2a" a1 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed $tid_a2a for"; then
    fail "task claim did not claim the linked a2a build task: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  touch "$D/work-a2a/done.txt"
  out="$(msg_cmd "$D/home" "$D/cfg" task done "$tid_a2a" "wrote linked file" 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "verify pending"; then
    fail "linked a2a task done did not wait for verify: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" build step >/dev/null 2>&1 || true
  review_a2a=""
  for i in $(seq 1 8); do
    review_a2a="$(python3 - "$D/cfg/tasks.json" "$bid_a2a" <<'PY'
import json, sys
path, bid = sys.argv[1], sys.argv[2]
try:
    tasks = json.load(open(path)).get("tasks", [])
except Exception:
    tasks = []
for t in tasks:
    if t.get("build_id") == bid and t.get("stage") == "review" and t.get("status") in ("pending", "claimed"):
        print(t.get("id", ""))
        break
PY
)"
    [ -n "$review_a2a" ] && break
    msg_cmd "$D/home" "$D/cfg" build step >/dev/null 2>&1 || true
    sleep 0.2
  done
  if [ -z "$review_a2a" ]; then
    fail "linked a2a build did not create a review task: $(msg_cmd "$D/home" "$D/cfg" build status "$bid_a2a" 2>&1 | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task claim "$review_a2a" a1 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed $review_a2a for"; then
    fail "task claim did not claim the linked a2a review task: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task done "$review_a2a" "reviewed linked work" 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "verify pending"; then
    fail "linked a2a review done did not wait for verify: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  st=""
  for i in $(seq 1 8); do
    st="$(python3 - "$D/cfg/builds.json" "$bid_a2a" <<'PY'
import json, sys
path, bid = sys.argv[1], sys.argv[2]
try:
    builds = json.load(open(path)).get("builds", [])
except Exception:
    builds = []
for b in builds:
    if b.get("id") == bid:
        print(b.get("status", ""))
        break
PY
)"
    [ "$st" = "done" ] && break
    msg_cmd "$D/home" "$D/cfg" build step >/dev/null 2>&1 || true
    sleep 0.2
  done
  if [ "$st" != "done" ]; then
    fail "linked a2a build did not finish after review (status '$st'): $(msg_cmd "$D/home" "$D/cfg" build status "$bid_a2a" 2>&1 | head -c 300)"
    return 1
  fi
  a2a_ok=""
  for i in $(seq 1 20); do
    if [ -s "$D/a2a-calls.log" ] \
      && grep -qx "reply" "$D/a2a-calls.log" \
      && grep -qx "done" "$D/a2a-calls.log" \
      && grep -Fq "$a2a_msg" "$D/a2a-calls.log"; then
      a2a_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$a2a_ok" ]; then
    fail "linked a2a build did not publish reply and done receipt: $(head -c 400 "$D/a2a-calls.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  out="$(export A2A_HUB="$D/a2a-hub" A2A_AGENT="linux-buffy"; msg_cmd "$D/home" "$D/cfg" a2a import 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "imported 0 a2a task(s)"; then
    fail "a2a import after linked build duplicated work (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  printf '  %-12s %s\n' "a2a-loop" "linked build done replied in the thread with a done receipt"
  printf '  %-12s %s\n' "a2a-dedupe" "handled a2a message was not imported twice"

  # 5) VISUAL OVERVIEW screenshots at 1280x720 and 420x800.
  sleep 1.2
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "build app exited before the visual screenshot"
    return 1
  fi
  if ! take_shot "$D/visual.png"; then
    fail "grim failed on Visual Overview"
    return 1
  fi
  if ! info="$(check_png "$D/visual.png" 5000 1280 720 2>&1)"; then
    fail "Visual Overview screenshot is not usable: $info"
    return 1
  fi
  case "$info" in
    1280x720*) ;;
    *) fail "Visual Overview screenshot is $info (want 1280x720, ...)"; return 1 ;;
  esac
  printf '  %-12s %s\n' "visual" "$info"
  # Expand the first build's task list (TASKS button in the first BUILD LOOP row).
  VPTR="$D/vptr"
  if ! build_vptr "$D"; then
    fail "could not build the virtual pointer helper for the build details click"
    return 1
  fi
  # The BUILD LOOP card sits below the tall AUTONOMY card, so its first TASKS
  # button can land at the very bottom edge of the 1280x720 window where a click
  # is easily missed. Scroll the overview down at screen centre so the first
  # build row sits mid-screen with room below for the expanded task panel, then
  # click its TASKS button.
  scroll_at 640 360 300
  # The first build row's TASKS button sits at a y that depends on the
  # scroll/layout, so try the nearby vertical positions.
  local cy click_ok=0
  for cy in 450 350 400 500 550; do
    if retry_until 1 0 click_shot_round "$D/build-detail.png" "$D/visual.png" 1203 "$cy" 10000 0.5; then
      click_ok=1
      break
    fi
  done
  if [ "$click_ok" -ne 1 ]; then
    fail "TASKS click did not change the Visual Overview screenshot (stale click coordinate?)"
    return 1
  fi
  if ! info="$(check_png "$D/build-detail.png" 5000 1280 720 2>&1)"; then
    fail "expanded build details screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "details" "$info"
  # 4a) Auto-recovery: exhausting tries once writes a recovery note and reopens
  #     the task with fresh tries; the same-day cap holds on the second exhaustion.
  out="$(msg_cmd "$D/home" "$D/cfg" build create "Recovery build" --goal "exhaust tries" --folder "$D/work" --verify "false" --rounds 1 2>&1)"
  rc=$?
  local rbid rplan rtid rstate i rec_ok=""
  rbid="$(printf '%s\n' "$out" | sed -n 's/^build created \([^: ]*\): .*$/\1/p' | head -1)"
  rplan="$(printf '%s\n' "$out" | sed -n 's/^.*(plan task \([^)]*\)).*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$rbid" ] || [ -z "$rplan" ]; then
    fail "recovery build create failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task claim "$rplan" a1 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "claimed $rplan"; then
    fail "task claim did not take the recovery plan task: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task done "$rplan" "planned" 2>&1)"
  if [ "$?" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "task $rplan done"; then
    fail "recovery plan task done failed: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task add "Exhaust me" --project buildtest --build "$rbid" --stage build --folder "$D/work" --verify "false" --after "$rplan" 2>&1)"
  rc=$?
  rtid="$(printf '%s\n' "$out" | sed -n 's/^task added \([^ ]*\): .*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$rtid" ]; then
    fail "recovery task add failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  for i in 1 2 3; do
    out="$(msg_cmd "$D/home" "$D/cfg" task claim "$rtid" a1 2>&1)"
    if ! printf '%s\n' "$out" | grep -Fq "claimed $rtid"; then
      fail "recovery task claim $i failed: $(printf '%s' "$out" | head -c 300)"
      return 1
    fi
    out="$(msg_cmd "$D/home" "$D/cfg" task done "$rtid" "done" 2>&1)"
    if ! printf '%s\n' "$out" | grep -Fq "verify pending"; then
      fail "recovery task done $i did not wait for verify: $(printf '%s' "$out" | head -c 200)"
      return 1
    fi
    msg_cmd "$D/home" "$D/cfg" build step >/dev/null 2>&1 || true
    sleep 0.2
  done
  rstate="$(python3 - "$D/cfg/tasks.json" "$rtid" <<'PY'
import json, sys
path, tid = sys.argv[1], sys.argv[2]
try:
    tasks = json.load(open(path)).get("tasks", [])
except Exception:
    tasks = []
for t in tasks:
    if t.get("id") == tid:
        print("%s|%s|%s|%s" % (t.get("status", ""), t.get("tries", ""), t.get("recoveries", 0), t.get("recovered_at", 0) > 0))
        break
PY
)"
  case "$rstate" in
    pending\|0\|1\|True) ;;
    *) fail "first exhaustion did not run one recovery pass with fresh tries: $rstate"; return 1 ;;
  esac
  rec_ok="$(python3 - "$D/cfg/memory.json" "$rtid" <<'PY'
import json, sys
path, tid = sys.argv[1], sys.argv[2]
try:
    notes = json.load(open(path)).get("notes", [])
except Exception:
    notes = []
print(sum(1 for x in notes if isinstance(x, dict) and x.get("kind") == "recovery" and tid in str(x.get("text", ""))))
PY
)"
  if [ "$rec_ok" != "1" ]; then
    fail "first recovery pass did not write exactly one recovery memory note (got $rec_ok)"
    return 1
  fi
  for i in 1 2 3; do
    out="$(msg_cmd "$D/home" "$D/cfg" task claim "$rtid" a1 2>&1)"
    if ! printf '%s\n' "$out" | grep -Fq "claimed $rtid"; then
      fail "capped recovery task claim $i failed: $(printf '%s' "$out" | head -c 300)"
      return 1
    fi
    out="$(msg_cmd "$D/home" "$D/cfg" task done "$rtid" "done" 2>&1)"
    if ! printf '%s\n' "$out" | grep -Fq "verify pending"; then
      fail "capped recovery task done $i did not wait for verify: $(printf '%s' "$out" | head -c 200)"
      return 1
    fi
    msg_cmd "$D/home" "$D/cfg" build step >/dev/null 2>&1 || true
    sleep 0.2
  done
  rstate="$(python3 - "$D/cfg/tasks.json" "$rtid" <<'PY'
import json, sys
path, tid = sys.argv[1], sys.argv[2]
try:
    tasks = json.load(open(path)).get("tasks", [])
except Exception:
    tasks = []
for t in tasks:
    if t.get("id") == tid:
        print("%s|%s|%s" % (t.get("status", ""), t.get("recoveries", 0), "verify failed" in str(t.get("result", ""))))
        break
PY
)"
  case "$rstate" in
    failed\|1\|True) ;;
    *) fail "same-day recovery cap did not hold; want failed with recoveries 1: $rstate"; return 1 ;;
  esac
  rec_ok="$(python3 - "$D/cfg/memory.json" "$rtid" <<'PY'
import json, sys
path, tid = sys.argv[1], sys.argv[2]
try:
    notes = json.load(open(path)).get("notes", [])
except Exception:
    notes = []
print(sum(1 for x in notes if isinstance(x, dict) and x.get("kind") == "recovery" and tid in str(x.get("text", ""))))
PY
)"
  if [ "$rec_ok" != "1" ]; then
    fail "capped failure wrote another recovery note (got $rec_ok, want 1)"
    return 1
  fi
  printf '  %-12s %s\n' "build-recover" "first exhaustion reopened the task with fresh tries and one recovery note; same-day cap kept the second failure"
  kill "$main_pid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true
  kill "$SWAY_PID" 2>/dev/null || true
  wait "$SWAY_PID" 2>/dev/null || true

  local th="$D/tiny-home" tc="$D/tiny-cfg" tlog="$D/tiny.log"
  start_sway "$D/tiny" "420x800" || return 1
  mkdir -p "$th" "$tc"
  seed_login "$th" "$tc" "alpha"
  cp "$D/cfg/settings.json" "$tc/settings.json"
  cp "$D/cfg/tasks.json" "$tc/tasks.json"
  cp "$D/cfg/builds.json" "$tc/builds.json"
  cp -r "$D/cfg/builds" "$tc/builds"
  launch_app "$th" "$tc" "$tlog" BUFFDECK_DEV_NAV=visual BUFFDECK_DEV_START=0
  main_pid="$LAST_PID"
  if ! wait_ctl "$tc" 12; then
    fail "tiny build app did not start: $(head -c 300 "$tlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 2.2
  if ! take_shot "$D/tiny.png"; then
    fail "grim failed on tiny Visual Overview"
    return 1
  fi
  if ! info="$(check_png "$D/tiny.png" 5000 420 800 2>&1)"; then
    fail "tiny Visual Overview screenshot is not usable: $info"
    return 1
  fi
  case "$info" in
    420x800*) ;;
    *) fail "tiny Visual Overview screenshot is $info (want 420x800, ...)"; return 1 ;;
  esac
  printf '  %-12s %s\n' "tiny" "$info"
  kill "$main_pid" 2>/dev/null || true
  return 0
}

suite_autonomy_mode() {
  local D="$WORK/autonomy-mode"
  mkdir -p "$D/work"
  seed_a2a_hub "$D/a2a-hub"
  cat > "$D/fake-a2a" <<'SH'
#!/bin/sh
printf '%s\n' "$@" >> "$FAKE_A2A_LOG"
echo '{}'
SH
  chmod +x "$D/fake-a2a"
  : > "$D/a2a-calls.log"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"AUTONOMY-PC\",\"share_fleet\":false,\"last_cwd\":\"$D/work\"}"
  local out rc i info main_pid st st_ok
  # Seed an older saved report so the OLDER REPORTS row renders in the screenshot.
  mkdir -p "$D/cfg/builds"
  local oldstamp
  oldstamp="$(date -u -d "3 days ago" +"%Y-%m-%d %H:%M UTC")"
  printf '# Build: Old Ship\n\n- **ID:** old-ship\n- **Status:** done\n- **Project:** e2e\n- **Updated:** %s\n\nfinished long ago\n' "$oldstamp" > "$D/cfg/builds/old-ship.md"
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_NAV=visual BUFFDECK_DEV_START=0 A2A_HUB="$D/a2a-hub" A2A_AGENT="linux-buffy" A2A_BIN="$D/fake-a2a" FAKE_A2A_LOG="$D/a2a-calls.log"
  main_pid="$LAST_PID"
  if ! wait_ctl "$D/cfg" 12; then
    fail "autonomy app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi

  # 1) Add a pending task, then the mode starts off.
  out="$(msg_cmd "$D/home" "$D/cfg" task add "autonomy smoke task" --project e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "autonomy smoke task"; then
    fail "autonomy task add failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" autonomy status 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "autonomy: off" \
    || ! printf '%s\n' "$out" | grep -Fq "brain: off ("; then
    fail "autonomy status before on was wrong (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi

  # 2) START: one switch turns on brain, away mode, auto-dispatch, and a2a auto-import.
  out="$(msg_cmd "$D/home" "$D/cfg" autonomy on 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "autonomy on failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  st_ok=""
  for i in $(seq 1 24); do
    out="$(msg_cmd "$D/home" "$D/cfg" autonomy status 2>&1)"
    if printf '%s\n' "$out" | grep -Fq "autonomy: on" \
      && printf '%s\n' "$out" | grep -Fq "brain: on (" \
      && printf '%s\n' "$out" | grep -Fq "away: on" \
      && printf '%s\n' "$out" | grep -Fq "auto-dispatch: on"; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "autonomy on did not reach brain/away/auto-dispatch: $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  if ! grep -Eq '"a2a_auto_import"[[:space:]]*:[[:space:]]*true' "$D/cfg/settings.json" 2>/dev/null; then
    fail "autonomy on did not enable a2a_auto_import with a hub present: $(head -c 300 "$D/cfg/settings.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  printf '  %-12s %s\n' "autonomy-on" "START turned on brain, away mode, auto-dispatch and a2a auto-import"

  # 3) Auto-import adds the open a2a ask. The hard cap allows one signed-in CLI
  #    account, and autonomy turns the brain on for that account, so
  #    auto-dispatch has no idle worker and never claims Freebuff work.
  st_ok=""
  for i in $(seq 1 32); do
    st="$(python3 - "$D/cfg/tasks.json" <<'PY'
import json, sys
try:
    tasks = json.load(open(sys.argv[1])).get("tasks", [])
except Exception:
    tasks = []
imp = any(str(t.get("source", "")).startswith("a2a:") for t in tasks)
pending = all(any(t.get("title") == title and t.get("status") == "pending" for t in tasks)
    for title in ("autonomy smoke task",)) and any(
    str(t.get("source", "")).startswith("a2a:") and t.get("status") == "pending" for t in tasks)
claimed = any(t.get("status") in ("claimed", "verifying") for t in tasks)
print(("imp" if imp else "-"), ("pend" if pending else "-"), ("claimed" if claimed else "-"))
PY
)"
    if [ "$st" = "imp pend -" ]; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "autonomy auto-import/worker cap check was wrong (state: $st): $(head -c 300 "$D/cfg/tasks.json" 2>/dev/null)"
    return 1
  fi
  printf '  %-12s %s\n' "autonomy-auto" "auto-import added the open a2a task; the brain held the only CLI account so Freebuff work stayed pending"

  # 3b) AM-B2: a task that fails and reaches NEEDS YOU sends one generic notice.
  msg_cmd "$D/home" "$D/cfg" task add "autonomy notice task" --project e2e >/dev/null 2>&1 || { fail "notice task add failed"; return 1; }
  nid="$(python3 - "$D/cfg/tasks.json" <<'PY'
import json, sys
payload = json.load(open(sys.argv[1]))
tasks = payload.get("tasks", []) if isinstance(payload, dict) else payload
print(next((t.get("id", "") for t in tasks if t.get("title") == "autonomy notice task"), ""))
PY
)"
  if [ -z "$nid" ]; then
    fail "could not find the autonomy notice task id for the NEEDS YOU notice"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task fail "$nid" "e2e failure" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "task fail for the NEEDS YOU notice failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  if ! wait_log_grep "$D/app.log" 6 "[autonomy] notify: Needs you: 1 task needs you."; then
    fail "NEEDS YOU did not emit one autonomy notice: $(tail -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" task rm "$nid" >/dev/null 2>&1 || true
  printf '  %-12s %s\n' "autonomy-notify" "a failed task emitted a generic NEEDS YOU autonomy notice"

  # 4) RUN NOW records one manual run in the status snapshot.
  out="$(msg_cmd "$D/home" "$D/cfg" autonomy run 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -iq "run"; then
    fail "autonomy run failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  st_ok=""
  for i in $(seq 1 16); do
    out="$(msg_cmd "$D/home" "$D/cfg" autonomy status 2>&1)"
    if printf '%s\n' "$out" | grep -Eq 'runs[: ]+[1-9]'; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "autonomy status did not record the manual run: $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  printf '  %-12s %s\n' "autonomy-run" "RUN NOW queued a cycle and status recorded the manual run"

  # 5) STOP returns the mode to off.
  out="$(msg_cmd "$D/home" "$D/cfg" autonomy off 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "autonomy off failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  st_ok=""
  for i in $(seq 1 12); do
    out="$(msg_cmd "$D/home" "$D/cfg" autonomy status 2>&1)"
    if printf '%s\n' "$out" | grep -Fq "autonomy: off"; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "autonomy off did not return status to off: $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  # 5b) STOP wrote the AUTONOMY.md digest in the brain folder; status shows it.
  local digest="$D/cfg/brain/AUTONOMY.md"
  if [ ! -s "$digest" ]; then
    fail "autonomy off did not write $digest"
    return 1
  fi
  if ! grep -Fq "# Autonomy digest" "$digest" \
    || ! grep -Fq "Reason: Stopped by user" "$digest" \
    || ! grep -Fq "Mode: brain on · away on · night off · auto-dispatch on" "$digest" \
    || ! grep -Eq "^Last action: (Manual run #|Autonomous mode ON)" "$digest" \
    || ! grep -Eq "Waiting: [0-9]+ · Running: [0-9]+ · Needs you: [0-9]+ · Done: [0-9]+" "$digest" \
    || ! grep -A1 -F "## Next step" "$digest" | grep -Eq "Ready: dispatch|No idle worker account"; then
    fail "autonomy digest is missing expected lines: $(head -c 500 "$digest" | tr '\n' ' ')"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" autonomy status 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "digest: $digest"; then
    fail "autonomy status did not show the digest path: $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  printf '  %-12s %s\n' "autonomy-digest" "STOP wrote AUTONOMY.md with the running mode, real last action, board counts, blockers and next step"
  printf '  %-12s %s\n' "autonomy-off" "STOP returned autonomy to off"

  # 6) VISUAL OVERVIEW 1280x720 screenshot with the autonomy card, the project
  #    filter chip clicked on and the filtered OLDER REPORTS row.
  sleep 1.0
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "autonomy app exited before the visual screenshot"
    return 1
  fi
  VPTR="$D/vptr"
  if ! build_vptr "$D"; then
    fail "could not build the virtual pointer helper for the filter clicks"
    return 1
  fi
  click_at 278 510
  if ! wait_log_grep "$D/app.log" 5 "[autonomy] board filter: project=e2e build="; then
    fail "P · E2E filter chip click did not set project=e2e: $(tail -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! take_shot "$D/visual.png"; then
    fail "grim failed on Visual Overview"
    return 1
  fi
  if ! info="$(check_png "$D/visual.png" 5000 1280 720 2>&1)"; then
    fail "Visual Overview screenshot is not usable: $info"
    return 1
  fi
  case "$info" in
    1280x720*) ;;
    *) fail "Visual Overview screenshot is $info (want 1280x720, ...)"; return 1 ;;
  esac
  printf '  %-12s %s\n' "visual" "$info"

  # 6b) FILTER chips: ALL clears, B · OLD-SHIP sets the build chip, then ALL,
  #     P · E2E and CLEAR FILTER cycle the filter again.
  click_at 155 510
  if ! wait_log_grep "$D/app.log" 5 "[autonomy] board filter: project= build="; then
    fail "ALL filter chip click did not clear the board filter: $(tail -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  # B · OLD-SHIP: its centre shifts with the font (346 on WSL, ~389 on native
  # Linux). Try a few x positions; click ALL between misses to reset the filter.
  local bx got_build=""
  for bx in 346 365 389 405; do
    click_at "$bx" 510
    if wait_log_grep "$D/app.log" 2 "[autonomy] board filter: project= build=old-ship"; then
      got_build=1
      break
    fi
    click_at 155 510
    sleep 0.3
  done
  if [ -z "$got_build" ]; then
    fail "build filter chip click did not set build=old-ship: $(tail -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  click_at 155 510
  sleep 0.5
  click_at 278 510
  sleep 0.5
  click_at 451 510
  local fcount fwait=""
  for i in $(seq 1 20); do
    fcount="$(grep -Fc "[autonomy] board filter: project= build=" "$D/app.log" 2>/dev/null || true)"
    if [ "${fcount:-0}" -ge 3 ]; then
      fwait=1
      break
    fi
    sleep 0.1
  done
  if [ -z "$fwait" ]; then
    fail "CLEAR FILTER cycle did not log three cleared states (clears: ${fcount:-0}): $(tail -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  printf '  %-12s %s\n' "autonomy-filter" "VISUAL FILTER chips ALL, P · E2E, B · OLD-SHIP and CLEAR FILTER updated the board filter"

  # 7) Click START AUTONOMOUS / STOP AUTONOMOUS on the card, check status each time.
  click_at 1172 203
  st_ok=""
  for i in $(seq 1 24); do
    out="$(msg_cmd "$D/home" "$D/cfg" autonomy status 2>&1)"
    if printf '%s\n' "$out" | grep -Fq "autonomy: on"; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "START AUTONOMOUS click did not turn the mode on: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  click_at 1172 203
  st_ok=""
  for i in $(seq 1 24); do
    out="$(msg_cmd "$D/home" "$D/cfg" autonomy status 2>&1)"
    if printf '%s\n' "$out" | grep -Fq "autonomy: off"; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "STOP AUTONOMOUS click did not turn the mode off: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  printf '  %-12s %s\n' "autonomy-click" "START and STOP on the mode card turned autonomy on and off"
  # 7b) Scheduled autonomy hours: a window around the current local minute
  #     starts autonomy on the next tick; moving the window away stops it.
  local now_min fmt_hm s1 e1 s2 e2
  now_min=$(( 10#$(date +%H) * 60 + 10#$(date +%M) ))
  fmt_hm() { printf '%02d:%02d' $(( ($1 / 60) % 24 )) $(( $1 % 60 )); }
  s1="$(fmt_hm $(( (now_min - 2 + 1440) % 1440 )))"
  e1="$(fmt_hm $(( (now_min + 4) % 1440 )))"
  out="$(msg_cmd "$D/home" "$D/cfg" autonomy schedule "$s1" "$e1" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fxq "autonomy schedule: $s1 → $e1"; then
    fail "autonomy schedule set failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  st_ok=""
  for i in $(seq 1 24); do
    out="$(msg_cmd "$D/home" "$D/cfg" autonomy status 2>&1)"
    if printf '%s\n' "$out" | grep -Fq "autonomy: on" \
      && printf '%s\n' "$out" | grep -Fq "schedule: $s1 → $e1 · in window · next: stop at $e1"; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "autonomy schedule did not start autonomy inside the window: $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  if ! wait_log_grep "$D/app.log" 5 "scheduled autonomy started ($s1 → $e1)"; then
    fail "scheduled autonomy start was not logged: $(tail -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  s2="$(fmt_hm $(( (now_min + 120) % 1440 )))"
  e2="$(fmt_hm $(( (now_min + 180) % 1440 )))"
  out="$(msg_cmd "$D/home" "$D/cfg" autonomy schedule "$s2" "$e2" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fxq "autonomy schedule: $s2 → $e2"; then
    fail "autonomy schedule move failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  st_ok=""
  for i in $(seq 1 24); do
    out="$(msg_cmd "$D/home" "$D/cfg" autonomy status 2>&1)"
    if printf '%s\n' "$out" | grep -Fq "autonomy: off" \
      && printf '%s\n' "$out" | grep -Fq "schedule: $s2 → $e2 · outside window · next: start at $s2"; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "autonomy schedule did not stop autonomy outside the window: $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  if ! wait_log_grep "$D/app.log" 5 "scheduled autonomy ended ($s2 → $e2)"; then
    fail "scheduled autonomy stop was not logged: $(tail -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" autonomy schedule off 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fxq "autonomy schedule: off"; then
    fail "autonomy schedule off failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  # The status JSON is published on the app tick, so retry until the clear lands.
  st_ok=""
  for i in $(seq 1 24); do
    out="$(msg_cmd "$D/home" "$D/cfg" autonomy status 2>&1)"
    if printf '%s\n' "$out" | grep -Fq "  schedule: off"; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "autonomy status after schedule off missed schedule: off: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  printf '  %-12s %s\n' "autonomy-sched" "window start/stop boundaries and CLI status schedule lines passed"
  printf '  %-12s %s\n' "autonomy-loop" "status, on, auto-import/dispatch, run, off and card clicks passed"
  kill "$main_pid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true
  kill "$SWAY_PID" 2>/dev/null || true
  wait "$SWAY_PID" 2>/dev/null || true

  # 8) Locked current brain slot: START picks another signed-in, unlocked account
  #    and leaves a2a auto-import off when no hub exists.
  local lh="$D/lock-home" lc="$D/lock-cfg" llog="$D/lock.log" lpid
  mkdir -p "$D/lock-work" "$D/nohub-bin"
  printf '#!/bin/sh\nexit 1\n' > "$D/nohub-bin/a2a"
  chmod +x "$D/nohub-bin/a2a"
  start_sway "$D/lock" || return 1
  seed_login "$lh" "$lc" "alpha"
  write_settings "$lc" "{\"machine_name\":\"AUTONOMY-LOCK\",\"share_fleet\":false,\"last_cwd\":\"$D/lock-work\",\"brain_enabled\":true,\"brain_account\":0,\"locked_account\":0}"
  launch_app "$lh" "$lc" "$llog" BUFFDECK_DEV_NAV=visual BUFFDECK_DEV_START=0 "PATH=$D/nohub-bin:$PATH"
  lpid="$LAST_PID"
  if ! wait_ctl "$lc" 12; then
    fail "locked-brain app did not start: $(head -c 300 "$llog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  out="$(msg_cmd "$lh" "$lc" autonomy on 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "autonomy on with a locked brain slot failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  # The hard cap allows one signed-in CLI account (a1). With a1 locked there is
  # no other signed-in account to become the brain, so the mode must stay off
  # and a2a auto-import stays off without a hub.
  st_ok=""
  for i in $(seq 1 24); do
    out="$(msg_cmd "$lh" "$lc" autonomy status 2>&1)"
    if printf '%s\n' "$out" | grep -Fq "autonomy: off" \
      && printf '%s\n' "$out" | grep -Fq "No signed-in account can be the brain"; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "autonomy on with the only signed-in account locked did not stay off: $(printf '%s' "$out" | head -c 400)"
    return 1
  fi
  # The key is omitted when off; only an explicit true counts as enabled.
  if grep -Eq '"a2a_auto_import"[[:space:]]*:[[:space:]]*true' "$lc/settings.json" 2>/dev/null; then
    fail "autonomy on enabled a2a_auto_import without a hub: $(head -c 300 "$lc/settings.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  printf '  %-12s %s\n' "autonomy-lock" "locked only CLI account kept autonomy off and a2a import off without a hub"
  kill "$lpid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$lpid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$lpid" 2>/dev/null || true
  wait "$lpid" 2>/dev/null || true
  kill "$SWAY_PID" 2>/dev/null || true
  wait "$SWAY_PID" 2>/dev/null || true
  return 0
}

suite_autopilot() {
  local D="$WORK/autopilot"
  mkdir -p "$D/work"
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  local P1 P2
  read -r P1 P2 <<< "$(free_ports)"
  if [ -z "${P1:-}" ]; then
    fail "could not pick a free loopback port"
    return 1
  fi
  write_settings "$D/cfg" "{\"machine_name\":\"AUTOPILOT-PC\",\"share_fleet\":true,\"fleet_port\":$P1,\"last_cwd\":\"$D/work\",\"brain_enabled\":false,\"auto_dispatch\":false}"
  local out rc id id2

  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_START=none
  wait_ctl "$D/cfg" 12 || { fail "app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"; return 1; }

  # 1) Memory: add a note, read it by project, search it, and check another project is empty.
  out="$(msg_cmd "$D/home" "$D/cfg" memory add decision "e2e memory note" --project e2e 2>&1)"
  rc=$?
  id="$(printf '%s\n' "$out" | sed -n 's/^memory saved \([^ ]*\) (.*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$id" ] \
    || ! printf '%s\n' "$out" | grep -Eq '^memory saved [^ ]+ \(decision\)$'; then
    fail "memory add failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" memory read --project e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "e2e memory note" \
    || ! printf '%s\n' "$out" | grep -Fq "[$id] decision e2e:"; then
    fail "memory read --project e2e did not show the note (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" memory search memory --project e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "e2e memory note"; then
    fail "memory search memory did not find the note (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" memory read --project other 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || printf '%s\n' "$out" | grep -Fq "e2e memory note"; then
    fail "memory read --project other leaked the e2e note (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 2) Tasks: add, list pending, next claims for a logged-in account, done.
  out="$(msg_cmd "$D/home" "$D/cfg" task add "e2e task one" --detail "first" --project e2e 2>&1)"
  rc=$?
  id="$(printf '%s\n' "$out" | sed -n 's/^task added \([^ ]*\): .*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$id" ] || ! printf '%s\n' "$out" | grep -Fq "e2e task one"; then
    fail "task add failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task list --project e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "[$id] pending - e2e: e2e task one"; then
    fail "task list did not show the pending task (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  # The app may still be in its first scan right after start; retry while it
  # reports no idle signed-in account yet (a failed task next has no side effect).
  out=""
  rc=1
  for _ in $(seq 1 15); do
    out="$(msg_cmd "$D/home" "$D/cfg" task next 2>&1)"
    rc=$?
    if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -Eq "^claimed $id for a[1-4]: e2e task one$"; then
      break
    fi
    sleep 0.3
  done
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Eq "^claimed $id for a[1-4]: e2e task one$"; then
    fail "task next did not claim the task for a logged-in account (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task done "$id" "e2e done" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fxq "task $id done"; then
    fail "task done failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  # Closing a task records the outcome in shared memory on its own.
  out="$(msg_cmd "$D/home" "$D/cfg" memory read --project e2e 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "task $id done: e2e task one" \
    || ! printf '%s\n' "$out" | grep -Fq "e2e done"; then
    fail "task done did not write a memory note: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task list --status done --project e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "[$id] done" \
    || ! printf '%s\n' "$out" | grep -Fq "e2e task one"; then
    fail "task list --status done did not show the task (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 3) Second task: fail, reopen, remove; then no pending tasks left.
  out="$(msg_cmd "$D/home" "$D/cfg" task add "e2e task two" --project e2e 2>&1)"
  rc=$?
  id2="$(printf '%s\n' "$out" | sed -n 's/^task added \([^ ]*\): .*$/\1/p' | head -1)"
  if [ "$rc" -ne 0 ] || [ -z "$id2" ]; then
    fail "second task add failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task fail "$id2" "e2e fail" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fxq "task $id2 fail"; then
    fail "task fail failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task list --status failed --project e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "[$id2] failed"; then
    fail "task list --status failed did not show the task (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task reopen "$id2" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fxq "task reopened $id2"; then
    fail "task reopen failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task list --status pending --project e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "[$id2] pending"; then
    fail "task reopen did not return the task to pending (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task rm "$id2" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fxq "task removed $id2"; then
    fail "task rm failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task list --project e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || printf '%s\n' "$out" | grep -Fq "[$id2]"; then
    fail "task rm left the removed task in the list (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task next 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fxq "No pending tasks."; then
    fail "task next with no pending tasks was wrong (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # 4) Priority + dispatch: high goes first, dispatch claims and sends it to an idle account.
  out="$(msg_cmd "$D/home" "$D/cfg" task add "e2e low" --priority low --project e2e 2>&1)"
  id="$(printf '%s\n' "$out" | sed -n 's/^task added \([^ ]*\): .*$/\1/p' | head -1)"
  out="$(msg_cmd "$D/home" "$D/cfg" task add "e2e high" --priority high --project e2e 2>&1)"
  id2="$(printf '%s\n' "$out" | sed -n 's/^task added \([^ ]*\): .*$/\1/p' | head -1)"
  if [ -z "$id" ] || [ -z "$id2" ]; then
    fail "priority task add failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task list --status pending --project e2e 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "[$id2] pending [high]"; then
    fail "task list did not show the high priority marker: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task dispatch 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Eq "^dispatched $id2 to a[1-4]: e2e high$"; then
    fail "task dispatch did not send the high task first (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" task list --status claimed --project e2e 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "[$id2] claimed [high]"; then
    fail "dispatched task was not claimed: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" task done "$id2" "e2e dispatched" >/dev/null 2>&1
  msg_cmd "$D/home" "$D/cfg" task rm "$id" >/dev/null 2>&1

  # 5) Night schedule and auto-dispatch toggle through the brain command queue.
  out="$(msg_cmd "$D/home" "$D/cfg" night schedule 23:00 05:00 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fxq "night schedule: 23:00 → 05:00"; then
    fail "night schedule failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  local night_sched_ok="" night_poll
  for night_poll in 1 2 3 4 5 6 7 8; do
    sleep 0.3
    out="$(msg_cmd "$D/home" "$D/cfg" night status 2>&1)"
    if printf '%s\n' "$out" | grep -Fq "schedule: 23:00 → 05:00"; then
      night_sched_ok=1
      break
    fi
  done
  if [ -z "$night_sched_ok" ]; then
    fail "night status did not show the schedule: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" night schedule off 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fxq "night schedule: off"; then
    fail "night schedule off failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" brain auto-dispatch off 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ]; then
    fail "brain auto-dispatch off failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  sleep 0.5
  out="$(msg_cmd "$D/home" "$D/cfg" brain status 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "auto-dispatch: off"; then
    fail "brain status did not show auto-dispatch off: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" brain auto-dispatch on >/dev/null 2>&1
  return 0
}

code_mcp_added() { # <repo>: 0 when .agents/mcp.json holds the demo-mcp server
  [ -f "$1/.agents/mcp.json" ] \
    && grep -Fq '"demo-mcp"' "$1/.agents/mcp.json" \
    && grep -Fq '"command": "npx"' "$1/.agents/mcp.json" \
    && grep -Fq '"demo-mcp-server"' "$1/.agents/mcp.json"
}

code_mcp_confirm_add() { # <repo>: click CONFIRM ADD, then poll .agents/mcp.json for up to about 3 s
  click_at 1211 343
  retry_until 16 0.2 code_mcp_added "$1"
}

code_mcp_removed() { # <repo>: 0 when demo-mcp is gone from .agents/mcp.json
  [ ! -f "$1/.agents/mcp.json" ] || ! grep -Fq '"demo-mcp"' "$1/.agents/mcp.json"
}

code_mcp_confirm_rm() { # <repo>: click CONFIRM REMOVE, then poll for up to about 3 s
  click_at 161 548
  retry_until 16 0.2 code_mcp_removed "$1"
}

code_term_click_round() { # <log>: click the TERMINAL tab, then wait for the shell start line
  click_at 500 250
  retry_until 15 0.2 log_has "$1" "shell tab 1 started"
}

code_diff_click() { # code_diff_click <dir>: click README.md in the changed list, shot + check; 0 when the diff view drew (sets info in the caller)
  click_at 124 344
  sleep 0.4
  if ! take_shot "$1/diff.png"; then
    fail "grim failed on the CODE diff view"
    return 2
  fi
  if ! info="$(check_png "$1/diff.png" 5000 1280 720 2>&1)"; then
    fail "CODE diff screenshot is not usable: $info"
    return 2
  fi
  ! cmp -s "$1/changes.png" "$1/diff.png"
}

code_browser_click() { # code_browser_click <x> <y> <log> <secs> <pattern>: click OPEN IN BROWSER, then wait for the log line
  click_at "$1" "$2"
  wait_log_grep "$3" "$4" "$5"
}

port_ready() { # port_ready <port>: 0 when a TCP connect to 127.0.0.1:<port> works
  python3 -c 'import socket,sys; s=socket.socket(); s.settimeout(0.2); s.connect(("127.0.0.1", int(sys.argv[1]))); s.close()' "$1" 2>/dev/null
}

suite_code() {
  local D="$WORK/code"
  local REPO="$D/repo" WT="$D/cfg/worktrees/repo-wt1"
  mkdir -p "$D/work" "$REPO" "$D/home" "$D/cfg"
  if ! command -v git >/dev/null 2>&1; then
    fail "git is required for the code suite"
    return 1
  fi
  git -C "$REPO" init -q 2>/dev/null || true
  git -C "$REPO" symbolic-ref HEAD refs/heads/main
  git -C "$REPO" config user.email "e2e@example.test"
  git -C "$REPO" config user.name "BuffDeck E2E"
  printf '# Demo repo\n\nHello from BuffDeck code workspace.\n' > "$REPO/README.md"
  printf '# Agent rules\n\nRun tests before done.\n' > "$REPO/AGENTS.md"
  mkdir -p "$REPO/src"
  printf 'fn main() {\n    println!("hello");\n}\n' > "$REPO/src/main.rs"
  git -C "$REPO" add .
  git -C "$REPO" commit -qm "initial commit"
  printf '\nChanged line for diff\n' >> "$REPO/README.md"
  printf 'An untracked note.\n' > "$REPO/NOTES.md"

  local out rc info i main_pid
  # 1) Local code CLI: status, files, and diff work without the app.
  out="$(msg_cmd "$D/home" "$D/cfg" code status "$REPO" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] \
    || ! printf '%s\n' "$out" | grep -Fq "README.md" \
    || ! printf '%s\n' "$out" | grep -Fq "NOTES.md" \
    || ! printf '%s\n' "$out" | grep -Fq "main"; then
    fail "code status did not show branch main with README.md and NOTES.md (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" code files "$REPO" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] \
    || ! printf '%s\n' "$out" | grep -Fq "README.md" \
    || ! printf '%s\n' "$out" | grep -Fq "AGENTS.md"; then
    fail "code files did not list README.md and AGENTS.md (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" code diff README.md "$REPO" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "Changed line for diff"; then
    fail "code diff README.md missed the changed line (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  printf '  %-12s %s\n' "code-cli" "status, files and diff showed the seeded change"

  # 2) Worktrees: create wt1 under <buffdeck_home>/worktrees, see it, remove it cleanly.
  out="$(msg_cmd "$D/home" "$D/cfg" worktree list "$REPO" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "$REPO"; then
    fail "worktree list did not show the repo worktree (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" worktree new wt1 "$REPO" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || [ ! -d "$WT" ]; then
    fail "worktree new wt1 failed (exit $rc, want $WT): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" worktree list "$REPO" 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "$WT"; then
    fail "worktree list did not show $WT: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" worktree rm "$WT" "$REPO" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || [ -d "$WT" ]; then
    fail "worktree rm did not remove $WT (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" worktree list "$REPO" 2>&1)"
  if printf '%s\n' "$out" | grep -Fq "$WT"; then
    fail "worktree list still shows the removed worktree: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  printf '  %-12s %s\n' "worktree" "created and removed repo-wt1 on branch buffdeck/wt1"

  # 3) CODE screen 1280x720 screenshot with the seeded project.
  start_sway "$D" || return 1
  seed_login "$D/home" "$D/cfg" "alpha"
  write_settings "$D/cfg" "{\"machine_name\":\"CODE-PC\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0
  main_pid="$LAST_PID"
  if ! wait_ctl "$D/cfg" 12; then
    fail "code app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 1.5
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "code app exited before the CODE screenshot: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! take_shot "$D/visual.png"; then
    fail "grim failed on the CODE screen"
    return 1
  fi
  if ! info="$(check_png "$D/visual.png" 5000 1280 720 2>&1)"; then
    fail "CODE screenshot is not usable: $info"
    return 1
  fi
  case "$info" in
    1280x720*) ;;
    *) fail "CODE screenshot is $info (want 1280x720, ...)"; return 1 ;;
  esac
  printf '  %-12s %s\n' "visual" "$info"

  # 4) Click the CHANGES tab and take a second screenshot (must differ).
  VPTR="$D/vptr"
  if ! build_vptr "$D"; then
    fail "could not build the virtual pointer helper for the CODE tabs click"
    return 1
  fi
  retry_until 4 0 click_shot_round "$D/changes.png" "$D/visual.png" 197 250 10000 0.5 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "CHANGES tab click did not change the CODE screenshot"
    return 1
  }
  if ! info="$(check_png "$D/changes.png" 5000 1280 720 2>&1)"; then
    fail "CODE changes screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "changes" "$info"
  # 5) Click README.md in the changed list to open its diff. A click can land
  # before the CHANGES list is hit-testable, so retry the click (up to 4).
  retry_until 4 0 code_diff_click "$D" || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "changed-file click did not open the diff view"
    return 1
  }
  printf '  %-12s %s\n' "diff" "$info"
  # 6) RUN and WORKTREES tabs render after real clicks.
  retry_until 4 0 click_shot_round "$D/run.png" "$D/diff.png" 282 250 10000 0.5 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "RUN tab click did not change the CODE screenshot"
    return 1
  }
  if ! info="$(check_png "$D/run.png" 5000 1280 720 2>&1)"; then
    fail "CODE run screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "run-tab" "$info"
  retry_until 4 0 click_shot_round "$D/worktrees.png" "$D/run.png" 368 250 10000 0.5 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "WORKTREES tab click did not change the CODE screenshot"
    return 1
  }
  if ! info="$(check_png "$D/worktrees.png" 5000 1280 720 2>&1)"; then
    fail "CODE worktrees screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "worktrees-tab" "$info"
  kill "$main_pid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$main_pid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # 6b) MCP tab: project server list, ADD SERVER twice (arm then confirm),
  #     REMOVE twice. One click arms and writes nothing.
  local mh="$D/mcp-home" mc="$D/mcp-cfg" mlog="$D/mcp.log" mpid
  mkdir -p "$mh" "$mc"
  seed_login "$mh" "$mc" "alpha"
  write_settings "$mc" "{\"machine_name\":\"CODE-MCP\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  rm -rf "$REPO/.agents"
  launch_app "$mh" "$mc" "$mlog" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0 "BUFFDECK_DEV_CODE_MCP=demo-mcp|npx demo-mcp-server"
  mpid="$LAST_PID"
  if ! wait_ctl "$mc" 12; then
    fail "code mcp app did not start: $(head -c 300 "$mlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 1.5
  if ! kill -0 "$mpid" 2>/dev/null; then
    fail "code mcp app exited before the MCP screenshot: $(head -c 300 "$mlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  retry_until 4 0 click_shot_round "$D/mcp-tab.png" "$D/visual.png" 439 250 10000 0.5 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "MCP tab click did not open the MCP panel"
    return 1
  }
  if ! info="$(check_png "$D/mcp-tab.png" 5000 1280 720 2>&1)"; then
    fail "CODE mcp screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "mcp-tab" "$info"
  # First ADD SERVER click only arms CONFIRM ADD and writes no file. Clicking
  # is retried only when the fresh capture still matches the unarmed panel.
  retry_until 4 0 click_shot_round "$D/mcp-armed.png" "$D/mcp-tab.png" 1211 343 10000 0.5 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "ADD SERVER click did not change the MCP panel to CONFIRM ADD"
    return 1
  }
  if [ -e "$REPO/.agents/mcp.json" ]; then
    fail "one ADD SERVER click wrote .agents/mcp.json without CONFIRM ADD"
    return 1
  fi
  # Second click confirms and writes one project server.
  retry_until 4 0 code_mcp_confirm_add "$REPO" || {
    fail "CONFIRM ADD did not write demo-mcp to .agents/mcp.json: $(head -c 300 "$REPO/.agents/mcp.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  }
  if ! take_shot "$D/mcp-added.png"; then
    fail "grim failed on the added MCP server"
    return 1
  fi
  if ! info="$(check_png "$D/mcp-added.png" 5000 1280 720 2>&1)"; then
    fail "CODE mcp added screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "mcp-add" "MCP tab rendered, one click armed, CONFIRM ADD wrote demo-mcp to .agents/mcp.json ($info)"
  # First REMOVE click arms CONFIRM REMOVE; the server stays in the file.
  retry_until 4 0 click_shot_round "$D/mcp-remove-armed.png" "$D/mcp-added.png" 139 543 10000 0.5 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "REMOVE click did not change the MCP panel to CONFIRM REMOVE"
    return 1
  }
  if ! grep -Fq '"demo-mcp"' "$REPO/.agents/mcp.json" 2>/dev/null; then
    fail "one REMOVE click removed demo-mcp without CONFIRM REMOVE"
    return 1
  fi
  printf '  %-12s %s\n' "mcp-arm-rm" "one REMOVE click armed CONFIRM REMOVE and kept demo-mcp"
  # Second REMOVE click confirms and removes the project server.
  retry_until 4 0 code_mcp_confirm_rm "$REPO" || {
    fail "CONFIRM REMOVE did not remove demo-mcp from .agents/mcp.json: $(head -c 300 "$REPO/.agents/mcp.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  }
  if ! take_shot "$D/mcp-removed.png"; then
    fail "grim failed after the MCP server was removed"
    return 1
  fi
  if ! info="$(check_png "$D/mcp-removed.png" 5000 1280 720 2>&1)"; then
    fail "CODE mcp removed screenshot is not usable: $info"
    return 1
  fi
  if cmp -s "$D/mcp-added.png" "$D/mcp-removed.png"; then
    fail "CONFIRM REMOVE did not change the MCP panel back to the empty list"
    return 1
  fi
  printf '  %-12s %s\n' "mcp-remove" "CONFIRM REMOVE removed demo-mcp from .agents/mcp.json ($info)"
  # Real click on the TERMINAL tab opens a shell tab in the project folder.
  retry_until 4 0 code_term_click_round "$mlog" || {
    fail "TERMINAL tab click did not start a shell: $(tail -c 300 "$mlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  }
  printf '  %-12s %s\n' "term-tab" "real click on TERMINAL opened a login shell in the project folder"
  kill "$mpid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$mpid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$mpid" 2>/dev/null || true
  wait "$mpid" 2>/dev/null || true

  # 6c) TERMINAL tab shell: the dev hook starts a shell on the tab, types
  #     `printf 'shell-ok\n'; exit`, and logs the screen text and exit code.
  local tmh="$D/term-home" tmc="$D/term-cfg" tmlog="$D/term.log" tmpid term_ok=""
  mkdir -p "$tmh" "$tmc"
  seed_login "$tmh" "$tmc" "alpha"
  write_settings "$tmc" "{\"machine_name\":\"CODE-TERM\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  launch_app "$tmh" "$tmc" "$tmlog" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0 BUFFDECK_DEV_CODE_TERM=1 "BUFFDECK_DEV_CODE_TERM_CMD=printf 'shell-ok\n'; exit"
  tmpid="$LAST_PID"
  if ! wait_ctl "$tmc" 12; then
    fail "code terminal app did not start: $(head -c 300 "$tmlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  for i in $(seq 1 60); do
    if grep -Fq "shell tab 1 started" "$tmlog" 2>/dev/null \
      && grep -Fq "dev shell evidence: exit=Some(0) saw_shell_ok=true" "$tmlog" 2>/dev/null \
      && grep -Fq "shell-ok" "$tmlog" 2>/dev/null; then
      term_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$term_ok" ]; then
    fail "TERMINAL tab shell did not run printf shell-ok and exit cleanly: $(tail -c 500 "$tmlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! take_shot "$D/term.png"; then
    fail "grim failed on the CODE terminal tab"
    return 1
  fi
  if ! info="$(check_png "$D/term.png" 5000 1280 720 2>&1)"; then
    fail "CODE terminal screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "terminal" "TERMINAL tab shell ran printf shell-ok, logged the screen text, and exited 0 ($info)"
  kill "$tmpid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$tmpid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$tmpid" 2>/dev/null || true
  wait "$tmpid" 2>/dev/null || true

  # 7) RUN tab command runs in the project folder through the UI path
  #    (BUFFDECK_DEV_CODE_CMD hook), writes a file, and shows output.
  local rh="$D/run-home" rc="$D/run-cfg" rlog="$D/run.log" rpid
  mkdir -p "$rh" "$rc"
  seed_login "$rh" "$rc" "alpha"
  write_settings "$rc" "{\"machine_name\":\"CODE-RUN\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  launch_app "$rh" "$rc" "$rlog" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0 BUFFDECK_DEV_CODE_CMD="printf 'ui-ran-ok\n' > ui-ran.txt && cat ui-ran.txt"
  rpid="$LAST_PID"
  if ! wait_ctl "$rc" 12; then
    fail "code run app did not start: $(head -c 300 "$rlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  st_ok=""
  for i in $(seq 1 40); do
    if [ -f "$REPO/ui-ran.txt" ] && grep -Fq "ui-ran-ok" "$REPO/ui-ran.txt" 2>/dev/null; then
      st_ok=1
      break
    fi
    sleep 0.25
  done
  if [ -z "$st_ok" ]; then
    fail "UI command runner did not write ui-ran.txt in the project folder: $(tail -c 300 "$rlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 0.6
  if ! take_shot "$D/run-result.png"; then
    fail "grim failed on the CODE command result"
    return 1
  fi
  if ! info="$(check_png "$D/run-result.png" 5000 1280 720 2>&1)"; then
    fail "CODE command result screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "run-cmd" "UI RUN wrote ui-ran.txt in the project folder ($info)"
  kill "$rpid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$rpid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$rpid" 2>/dev/null || true
  wait "$rpid" 2>/dev/null || true

  # 7b) Project-wide search in the FILES tab through the dev hook: hit counts,
  #     skip rules and jump-to-file (BUFFDECK_DEV_CODE_SEARCH*).
  local sh="$D/search-home" sc="$D/search-cfg" slog="$D/search.log" spid search_ok=""
  mkdir -p "$sh" "$sc"
  seed_login "$sh" "$sc" "alpha"
  write_settings "$sc" "{\"machine_name\":\"CODE-SEARCH\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  launch_app "$sh" "$sc" "$slog" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0 BUFFDECK_DEV_CODE_SEARCH=BuffDeck BUFFDECK_DEV_CODE_SEARCH_OPEN=1
  spid="$LAST_PID"
  if ! wait_ctl "$sc" 12; then
    fail "code search app did not start: $(head -c 300 "$slog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  for i in $(seq 1 40); do
    if grep -Fq "dev search evidence: query=BuffDeck hits=1 files=1 capped=false" "$slog" 2>/dev/null \
      && grep -Fq "dev search open evidence: file=README.md" "$slog" 2>/dev/null; then
      search_ok=1
      break
    fi
    sleep 0.2
  done
  if [ -z "$search_ok" ]; then
    fail "CODE project-wide search did not log the expected evidence: $(tail -c 500 "$slog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 0.5
  if ! take_shot "$D/search.png"; then
    fail "grim failed on the CODE search results"
    return 1
  fi
  if ! info="$(check_png "$D/search.png" 5000 1280 720 2>&1)"; then
    fail "CODE search screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "search" "FILES search for BuffDeck found 1 hit in README.md and opened it ($info)"
  kill "$spid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$spid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$spid" 2>/dev/null || true
  wait "$spid" 2>/dev/null || true

  # 7b2) Goal templates from CODE (DP-B5 / AM-B1): save a template with the
  #      local CLI, open CODE in the repo with the template hook (same handler
  #      as the GOAL TEMPLATES row), and verify the build plus its plan task
  #      and pending template tasks on the board for this folder.
  local th="$D/tpl-home" tc="$D/tpl-cfg" tlog="$D/tpl.log" tpid tpl_ok=""
  mkdir -p "$th" "$tc"
  seed_login "$th" "$tc" "alpha"
  write_settings "$tc" "{\"machine_name\":\"CODE-TPL\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  out="$(msg_cmd "$th" "$tc" goal template save code-tpl --name "Code Template" --goal "add a template feature" --task "Template task one" --task "Template task two" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "goal template saved code-tpl: Code Template (2 tasks)"; then
    fail "CODE goal template save failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  launch_app "$th" "$tc" "$tlog" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0 BUFFDECK_DEV_CODE_GOAL_TEMPLATE=code-tpl
  tpid="$LAST_PID"
  if ! wait_ctl "$tc" 12; then
    fail "code goal template app did not start: $(head -c 300 "$tlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  for i in $(seq 1 40); do
    if grep -Fq "code goal template: started build=" "$tlog" 2>/dev/null \
      && grep -Fq "template=code-tpl template_tasks=2" "$tlog" 2>/dev/null; then
      tpl_ok=1
      break
    fi
    sleep 0.2
  done
  if [ -z "$tpl_ok" ]; then
    fail "CODE goal template did not start a build: $(tail -c 500 "$tlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! python3 - "$tc/tasks.json" "$tc/builds.json" "$REPO" <<'PY'
import json, os, sys
tasks = json.load(open(sys.argv[1])).get("tasks", [])
builds = json.load(open(sys.argv[2])).get("builds", [])
b = next((x for x in builds if x.get("title") == "Code Template"), None)
assert b is not None, builds
assert b.get("status") == "active" and b.get("phase") == "plan", b
assert b.get("goal") == "add a template feature", b
assert b.get("project") == "repo", b
assert os.path.realpath(b.get("folder")) == os.path.realpath(sys.argv[3]), b
plan = [t for t in tasks if t.get("build_id") == b["id"] and t.get("stage") == "plan"]
work = [t for t in tasks if t.get("build_id") == b["id"] and t.get("stage") == "build"]
assert len(plan) == 1, plan
assert b.get("plan_task_id") == plan[0]["id"], b
assert [t["title"] for t in work] == ["Template task one", "Template task two"], work
for t in work:
    assert t.get("status") == "pending", t
    assert t.get("project") == "repo", t
    assert os.path.realpath(t.get("folder")) == os.path.realpath(sys.argv[3]), t
    assert t.get("source", "").startswith("goal-template:code-tpl:"), t
    assert plan[0]["id"] in t.get("depends_on", []), t
PY
  then
    fail "CODE goal template build/tasks were wrong: tasks=$(head -c 400 "$tc/tasks.json" 2>/dev/null | tr '\n' ' ') builds=$(head -c 400 "$tc/builds.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 0.5
  if ! take_shot "$D/goal-template.png"; then
    fail "grim failed on the CODE goal template row"
    return 1
  fi
  if ! info="$(check_png "$D/goal-template.png" 5000 1280 720 2>&1)"; then
    fail "CODE goal template screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "goal-template" "CODE started a build from a saved template with plan + 2 pending tasks in the open folder ($info)"
  kill "$tpid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$tpid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$tpid" 2>/dev/null || true
  wait "$tpid" 2>/dev/null || true

  # 7c) Safe file editing through the real edit/save path (dev hook):
  #     open README.md, replace the buffer, save, and verify disk + preview.
  local eh="$D/edit-home" ec="$D/edit-cfg" elog="$D/edit.log" epid edit_ok=""
  mkdir -p "$eh" "$ec"
  seed_login "$eh" "$ec" "alpha"
  write_settings "$ec" "{\"machine_name\":\"CODE-EDIT\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  launch_app "$eh" "$ec" "$elog" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0 BUFFDECK_DEV_CODE_EDIT=README.md "BUFFDECK_DEV_CODE_EDIT_TEXT=Edited safely by BuffDeck." BUFFDECK_DEV_CODE_EDIT_SAVE=1
  epid="$LAST_PID"
  if ! wait_ctl "$ec" 12; then
    fail "code edit app did not start: $(head -c 300 "$elog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  for i in $(seq 1 40); do
    if grep -Fq "dev edit evidence: file=README.md opened=true saved=true changed=true err=" "$elog" 2>/dev/null; then
      edit_ok=1
      break
    fi
    sleep 0.2
  done
  if [ -z "$edit_ok" ] || [ "$(cat "$REPO/README.md" 2>/dev/null)" != "Edited safely by BuffDeck." ]; then
    fail "CODE safe edit did not save README.md: $(tail -c 400 "$elog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 0.6
  if ! take_shot "$D/edit.png"; then
    fail "grim failed on the CODE editor"
    return 1
  fi
  if ! info="$(check_png "$D/edit.png" 5000 1280 720 2>&1)"; then
    fail "CODE editor screenshot is not usable: $info"
    return 1
  fi
  case "$info" in
    1280x720*) ;;
    *) fail "CODE editor screenshot is $info (want 1280x720)"; return 1 ;;
  esac
  printf '  %-12s %s\n' "edit" "FILES editor saved README.md through the safe path ($info)"
  kill "$epid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$epid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$epid" 2>/dev/null || true
  wait "$epid" 2>/dev/null || true

  # 7d) Embedded PREVIEW tab (DP6): serve a temp page on loopback, load it
  #     through the real preview path, check the status evidence + screenshot,
  #     then check the clear error when the server is stopped.
  local pvsite="$D/preview-site" pvport pvclosed pvhttp_pid=""
  read -r pvport pvclosed <<< "$(free_ports)"
  if [ -z "${pvport:-}" ] || [ -z "${pvclosed:-}" ]; then
    fail "could not pick loopback ports for the preview check"
    return 1
  fi
  mkdir -p "$pvsite"
  cat > "$pvsite/index.html" <<'HTML'
<!doctype html>
<html><head><title>LocalPreview</title><style>body{color:red}</style></head>
<body><script>document.write("script should not run")</script>
<h1>Local preview works</h1>
<p>Served on loopback by the e2e check.</p>
</body></html>
HTML
  python3 -m http.server "$pvport" --bind 127.0.0.1 --directory "$pvsite" > "$D/preview-http.log" 2>&1 &
  pvhttp_pid=$!
  TRACKED_PIDS+=("$pvhttp_pid")
  retry_until 40 0.1 port_ready "$pvport" || {
    fail "temp preview HTTP server did not start: $(head -c 300 "$D/preview-http.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  }
  local pvh="$D/preview-home" pvc="$D/preview-cfg" pvlog="$D/preview.log" pvpid
  mkdir -p "$pvh" "$pvc"
  seed_login "$pvh" "$pvc" "alpha"
  write_settings "$pvc" "{\"machine_name\":\"CODE-PREVIEW\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  cat > "$D/fake-browser" <<'SH'
#!/bin/sh
printf '%s\n' "$1" >> "$FAKE_BROWSER_LOG"
SH
  chmod +x "$D/fake-browser"
  : > "$D/browser.log"
  launch_app "$pvh" "$pvc" "$pvlog" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0 "BUFFDECK_DEV_CODE_PREVIEW=http://127.0.0.1:$pvport/" BUFFDECK_PREVIEW_BROWSER="$D/fake-browser" "FAKE_BROWSER_LOG=$D/browser.log"
  pvpid="$LAST_PID"
  if ! wait_ctl "$pvc" 12; then
    fail "code preview app did not start: $(head -c 300 "$pvlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  retry_until 50 0.2 log_has "$pvlog" "dev preview evidence: target=http://127.0.0.1:$pvport/ kind=loopback-http ok=true status=200 title=LocalPreview" || {
    fail "CODE PREVIEW did not load the loopback page: $(tail -c 500 "$pvlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  }
  sleep 0.6
  if ! take_shot "$D/preview.png"; then
    fail "grim failed on the CODE preview tab"
    return 1
  fi
  if ! info="$(check_png "$D/preview.png" 5000 1280 720 2>&1)"; then
    fail "CODE preview screenshot is not usable: $info"
    return 1
  fi
  case "$info" in
    1280x720*) ;;
    *) fail "CODE preview screenshot is $info (want 1280x720)"; return 1 ;;
  esac
  printf '  %-12s %s\n' "preview" "PREVIEW loaded http://127.0.0.1:$pvport/ (HTTP 200, title LocalPreview) ($info)"
  # 7d-browser) OPEN IN BROWSER hands the loopback HTTP URL to the browser
  #     program (a temp fake browser here), not an in-app fetch. A click can
  #     be dropped before the button is hit-testable, so retry it (up to 3).
  retry_until 3 0 code_browser_click 1200 288 "$pvlog" 3 "[code] preview open in browser ok=true url=http://127.0.0.1:$pvport/" || {
    fail "OPEN IN BROWSER did not hand the HTTP URL to the browser: $(tail -c 400 "$pvlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  }
  retry_until 20 0.1 log_has "$D/browser.log" "http://127.0.0.1:$pvport/" || true
  if ! grep -Fq "http://127.0.0.1:$pvport/" "$D/browser.log" 2>/dev/null; then
    fail "fake browser did not receive the HTTP loopback URL"
    return 1
  fi
  printf '  %-12s %s\n' "preview-open" "OPEN IN BROWSER click handed http://127.0.0.1:$pvport/ to the browser program"
  kill "$pvpid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$pvpid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$pvpid" 2>/dev/null || true
  wait "$pvpid" 2>/dev/null || true
  # 7d-https) HTTPS loopback URL: readable preview refuses it with guidance,
  #     while OPEN IN BROWSER validates and hands the https URL to the browser.
  local pvh3="$D/preview-https-home" pvc3="$D/preview-https-cfg" pvlog3="$D/preview-https.log" pvpid3 pv_https=""
  mkdir -p "$pvh3" "$pvc3"
  seed_login "$pvh3" "$pvc3" "alpha"
  write_settings "$pvc3" "{\"machine_name\":\"CODE-PREVIEW\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  launch_app "$pvh3" "$pvc3" "$pvlog3" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0 "BUFFDECK_DEV_CODE_PREVIEW=https://localhost:$pvport/" BUFFDECK_PREVIEW_BROWSER="$D/fake-browser" "FAKE_BROWSER_LOG=$D/browser.log"
  pvpid3="$LAST_PID"
  if ! wait_ctl "$pvc3" 12; then
    fail "code preview HTTPS app did not start: $(head -c 300 "$pvlog3" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! wait_log_grep "$pvlog3" 8 "dev preview evidence: target=https://localhost:$pvport/ kind=loopback-http ok=false"; then
    fail "readable preview did not refuse the HTTPS URL: $(tail -c 400 "$pvlog3" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 0.5
  retry_until 3 0 code_browser_click 1200 288 "$pvlog3" 3 "[code] preview open in browser ok=true url=https://localhost:$pvport/" || {
    fail "OPEN IN BROWSER did not hand the HTTPS URL to the browser: $(tail -c 400 "$pvlog3" 2>/dev/null | tr '\n' ' ')"
    return 1
  }
  retry_until 20 0.1 log_has "$D/browser.log" "https://localhost:$pvport/" || true
  if ! grep -Fq "https://localhost:$pvport/" "$D/browser.log" 2>/dev/null; then
    fail "fake browser did not receive the HTTPS loopback URL"
    return 1
  fi
  sleep 0.4
  if ! take_shot "$D/preview-https.png"; then
    fail "grim failed on the CODE preview browser-open note"
    return 1
  fi
  if ! info="$(check_png "$D/preview-https.png" 5000 1280 720 2>&1)"; then
    fail "HTTPS preview screenshot is not usable: $info"
    return 1
  fi
  printf '  %-12s %s\n' "preview-https" "readable preview refused https; OPEN IN BROWSER handed https://localhost:$pvport/ to the browser ($info)"
  kill "$pvpid3" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$pvpid3" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$pvpid3" 2>/dev/null || true
  wait "$pvpid3" 2>/dev/null || true
  kill "$pvhttp_pid" 2>/dev/null || true
  wait "$pvhttp_pid" 2>/dev/null || true
  # Server is down now: a second launch must show a clear, local-only error.
  local pvh2="$D/preview-down-home" pvc2="$D/preview-down-cfg" pvlog2="$D/preview-down.log" pvpid2 pv_down=""
  mkdir -p "$pvh2" "$pvc2"
  seed_login "$pvh2" "$pvc2" "alpha"
  write_settings "$pvc2" "{\"machine_name\":\"CODE-PREVIEW\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  launch_app "$pvh2" "$pvc2" "$pvlog2" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0 "BUFFDECK_DEV_CODE_PREVIEW=http://127.0.0.1:$pvclosed/"
  pvpid2="$LAST_PID"
  if ! wait_ctl "$pvc2" 12; then
    fail "code preview (server down) app did not start: $(head -c 300 "$pvlog2" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  for i in $(seq 1 50); do
    if grep -Fq "dev preview evidence: target=http://127.0.0.1:$pvclosed/ kind=loopback-http ok=false" "$pvlog2" 2>/dev/null \
      && grep -Fq "err=Server is not running" "$pvlog2" 2>/dev/null; then
      pv_down=1
      break
    fi
    sleep 0.2
  done
  if [ -z "$pv_down" ]; then
    fail "CODE PREVIEW did not show a clear error when the server was down: $(tail -c 500 "$pvlog2" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  printf '  %-12s %s\n' "preview-down" "stopped server showed the clear Server is not running error"
  kill "$pvpid2" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$pvpid2" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$pvpid2" 2>/dev/null || true
  wait "$pvpid2" 2>/dev/null || true
  kill "$SWAY_PID" 2>/dev/null || true
  wait "$SWAY_PID" 2>/dev/null || true

  # 8) 420x800 CODE screen: header, path bar, and tabs fit and wrap.
  local th="$D/tiny-home" tc="$D/tiny-cfg" tlog="$D/tiny.log" tpid
  start_sway "$D/tiny" "420x800" || return 1
  mkdir -p "$th" "$tc"
  seed_login "$th" "$tc" "alpha"
  write_settings "$tc" "{\"machine_name\":\"CODE-TINY\",\"share_fleet\":false,\"last_cwd\":\"$REPO\"}"
  launch_app "$th" "$tc" "$tlog" BUFFDECK_DEV_NAV=code BUFFDECK_DEV_START=0
  tpid="$LAST_PID"
  if ! wait_ctl "$tc" 12; then
    fail "tiny code app did not start: $(head -c 300 "$tlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 1.5
  if ! kill -0 "$tpid" 2>/dev/null; then
    fail "tiny code app exited before the screenshot"
    return 1
  fi
  if ! take_shot "$D/tiny.png"; then
    fail "grim failed on the 420x800 CODE screen"
    return 1
  fi
  if ! info="$(check_png "$D/tiny.png" 5000 420 800 2>&1)"; then
    fail "tiny CODE screenshot is not usable: $info"
    return 1
  fi
  case "$info" in
    420x800*) ;;
    *) fail "tiny CODE screenshot is $info (want 420x800, ...)"; return 1 ;;
  esac
  printf '  %-12s %s\n' "tiny" "$info"
  printf '  %-12s %s\n' "code-loop" "CLI status/files/diff, worktree create/remove, tab/file clicks, MCP add/remove clicks, TERMINAL shell, UI RUN and 420x800 passed"
  kill "$tpid" 2>/dev/null || true
  for i in $(seq 1 30); do
    kill -0 "$tpid" 2>/dev/null || break
    sleep 0.05
  done
  kill -9 "$tpid" 2>/dev/null || true
  wait "$tpid" 2>/dev/null || true
  kill "$SWAY_PID" 2>/dev/null || true
  wait "$SWAY_PID" 2>/dev/null || true
  return 0
}

suite_studio() {
  local res d w h pane out hid rc
  # Default Chat pane is the Freebuff center; BUFFDECK_DEV_WB_ASK=1 opens the
  # hosted helper (ASK) pane. Both render at wide and narrow sizes. The
  # Freebuff center pass seeds one waiting handoff so the HANDOFFS section and
  # its Use in Freebuff / Done / Cancel buttons render.
  for res in 1366x800 420x800; do
    for pane in freebuff ask; do
      d="$WORK/studio-$res-$pane"
      mkdir -p "$d/home" "$d/projects/alpha" "$d/projects/beta"
      start_sway "$d" "$res" || return 1
      write_settings "$d/cfg" '{"machine_name":"Studio","share_fleet":false,"freebuff_ack":false,"freebuff_automation_ack":false}'
      if [ "$pane" = ask ]; then
        launch_app "$d/home" "$d/cfg" "$d/app.log" BUFFDECK_DEV_NAV=workbench BUFFDECK_DEV_WB_ASK=1 PROJMAP_ROOT="$d/projects"
      else
        launch_app "$d/home" "$d/cfg" "$d/app.log" BUFFDECK_DEV_NAV=workbench PROJMAP_ROOT="$d/projects"
      fi
      wait_ctl "$d/cfg" 12 || { fail "workbench $pane did not start"; return 1; }
      if [ "$pane" = freebuff ]; then
        msg_cmd "$d/home" "$d/cfg" handoff send --from "hosted Ultra" "Open the browser and download this month's invoice PDF into Downloads." >/dev/null || { fail "could not seed a handoff"; return 1; }
        sleep 1.5
      else
        sleep 1
      fi
      w="${res%x*}"; h="${res#*x}"
      take_shot "$d/$pane.png" 12000 && check_png "$d/$pane.png" 12000 "$w" "$h" || return 1
      if [ -s "$d/cfg/fake-pids" ]; then fail "unexpected provider started"; return 1; fi
      stop_all_procs
    done
  done
  # Real clicks at 1280x720: "Ask hosted helper" opens the helper pane and the
  # "Freebuff" bar button returns to the center; each click must change the
  # screenshot and keep the app alive.
  d="$WORK/studio-clicks"
  mkdir -p "$d/home" "$d/projects/alpha" "$d/projects/beta"
  start_sway "$d" "1280x720" || return 1
  write_settings "$d/cfg" '{"machine_name":"Studio","share_fleet":false,"freebuff_ack":false,"freebuff_automation_ack":false}'
  VPTR="$d/vptr"
  if ! build_vptr "$d"; then
    fail "could not build the virtual pointer click helper for studio"
    return 1
  fi
  launch_app "$d/home" "$d/cfg" "$d/app.log" BUFFDECK_DEV_NAV=workbench PROJMAP_ROOT="$d/projects"
  local click_pid="$LAST_PID"
  if ! wait_ctl "$d/cfg" 12 || ! wait_window 10; then
    fail "workbench clicks did not start"
    return 1
  fi
  sleep 1.5
  take_shot "$d/before.png" || return 1
  retry_until 4 0 click_shot_round "$d/ask.png" "$d/before.png" 1196 205 10000 0.6 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "Ask hosted helper click did not open the hosted helper pane"
    return 1
  }
  retry_until 4 0 click_shot_round "$d/back.png" "$d/ask.png" 800 205 10000 0.6 || {
    rc=$?
    [ "$rc" -eq 1 ] && fail "Freebuff click did not return to the Freebuff center"
    return 1
  }
  if ! kill -0 "$click_pid" 2>/dev/null; then
    fail "studio click run exited: $(tail -c 300 "$d/app.log" | tr '\n' ' ')"
    return 1
  fi
  if [ -s "$d/cfg/fake-pids" ]; then fail "unexpected provider started during clicks"; return 1; fi
  stop_all_procs
  # Handoff → Freebuff chat composer: seed a handoff, launch with
  # BUFFDECK_DEV_HANDOFF=<id> (presses Use in Freebuff) and a live fake Freebuff
  # tab. The handoff must be marked loaded on tab 0, the text must reach the
  # saved chat draft, and the app must open VISUAL → CHAT with the composer.
  d="$WORK/studio-handoff"
  mkdir -p "$d/home" "$d/work"
  start_sway "$d" "1280x720" || return 1
  seed_login "$d/home" "$d/cfg" "alpha"
  write_settings "$d/cfg" "{\"machine_name\":\"HANDOFF-PC\",\"share_fleet\":false,\"freebuff_ack\":true,\"freebuff_automation_ack\":false,\"last_cwd\":\"$d/work\"}"
  out="$(msg_cmd "$d/home" "$d/cfg" handoff send --from "hosted Ultra" "open the browser and download the invoice PDF")" || { fail "could not seed a handoff"; return 1; }
  hid="$(printf '%s' "$out" | cut -d' ' -f2)"
  launch_app "$d/home" "$d/cfg" "$d/app.log" BUFFDECK_DEV_START=0 BUFFDECK_DEV_HANDOFF="$hid" FAKE_FREEBUFF_READY_MS=300
  if ! wait_ctl "$d/cfg" 12; then
    fail "handoff run did not start: $(head -c 300 "$d/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  local tries=0 loaded=0
  while [ "$tries" -lt 50 ]; do
    if msg_cmd "$d/home" "$d/cfg" handoff list | grep -Fq "$hid · from hosted Ultra · loaded tab 0 · open the browser and download the invoice PDF"; then
      loaded=1
      break
    fi
    sleep 0.15
    tries=$((tries + 1))
  done
  if [ "$loaded" != 1 ]; then
    fail "Use in Freebuff did not load the handoff: $(msg_cmd "$d/home" "$d/cfg" handoff list | head -c 300 | tr '\n' ' ')"
    return 1
  fi
  tries=0
  while [ "$tries" -lt 20 ] && ! grep -Fq "download the invoice PDF" "$d/cfg/drafts.json" 2>/dev/null; do
    sleep 0.15
    tries=$((tries + 1))
  done
  if ! grep -Fq "open the browser and download the invoice PDF" "$d/cfg/drafts.json" 2>/dev/null; then
    fail "handoff text did not reach the chat composer draft"
    return 1
  fi
  take_shot "$d/chat.png" 12000 && check_png "$d/chat.png" 12000 1280 720 || return 1
  if ! kill -0 "$LAST_PID" 2>/dev/null; then
    fail "handoff run exited: $(tail -c 300 "$d/app.log" | tr '\n' ' ')"
    return 1
  fi
  stop_all_procs
}

suite_phone() {
  local D="$WORK/phone" out id hid cid req ah setup msgbin
  mkdir -p "$D/home"
  write_settings "$D/cfg" '{"share_fleet":false,"freebuff_ack":false,"freebuff_automation_ack":false,"provider_slots":[{"provider":"kilo","enabled":true}]}'
  for req in "send freebuff test" "send desktop test" "send local test" "worker clear" "handoff" "handoff   " "handoff; ls" "status; exit 0" "help; ls" "help now"; do
    if SSH_ORIGINAL_COMMAND="$req" msg_cmd "$D/home" "$D/cfg" phone >/dev/null 2>&1; then
      fail "phone accepted forbidden request: $req"
      return 1
    fi
  done
  out="$(SSH_ORIGINAL_COMMAND=help msg_cmd "$D/home" "$D/cfg" phone)" || { fail "phone help failed"; return 1; }
  if [[ "$out" != *"send <target> <prompt>"* || "$out" != *"non-Freebuff"* || "$out" != *"handoff <text>"* ]]; then
    fail "unexpected phone help: $(printf '%s' "$out" | head -c 160)"
    return 1
  fi
  out="$(SSH_ORIGINAL_COMMAND="send kilo private-message" msg_cmd "$D/home" "$D/cfg" phone)" || { fail "phone enqueue failed"; return 1; }
  id="$(printf '%s' "$out" | cut -d' ' -f2)"
  out="$(SSH_ORIGINAL_COMMAND=status msg_cmd "$D/home" "$D/cfg" phone)" || return 1
  if [[ "$out" != "1 pending"* || "$out" != *"$id kilo pending"* || "$out" == *private-message* ]]; then
    fail "unexpected phone status"
    return 1
  fi
  SSH_ORIGINAL_COMMAND="cancel $id" msg_cmd "$D/home" "$D/cfg" phone >/dev/null || return 1
  out="$(SSH_ORIGINAL_COMMAND=status msg_cmd "$D/home" "$D/cfg" phone)" || {
    fail "phone status after cancel failed"
    return 1
  }
  if [[ "$out" != "0 pending"* ]]; then
    fail "phone cancel did not clear the queue: $(printf '%s' "$out" | head -c 160)"
    return 1
  fi

  # Handoffs for Freebuff: the phone can ask, the reply and status never echo
  # the text, and the CLI queue (send --from, list, done, cancel, clear) works.
  out="$(SSH_ORIGINAL_COMMAND="handoff open the browser and download the invoice" msg_cmd "$D/home" "$D/cfg" phone)" || { fail "phone handoff failed"; return 1; }
  hid="$(printf '%s' "$out" | cut -d' ' -f2)"
  if [[ "$hid" != h* || "$out" != *"saved for Freebuff"* || "$out" == *browser* || "$out" == *invoice* ]]; then
    fail "unexpected phone handoff reply: $(printf '%s' "$out" | head -c 160)"
    return 1
  fi
  out="$(SSH_ORIGINAL_COMMAND=status msg_cmd "$D/home" "$D/cfg" phone)" || return 1
  if [[ "$out" != "0 pending"* || "$out" != *"1 handoffs for Freebuff"* || "$out" == *invoice* ]]; then
    fail "unexpected phone status with a handoff: $(printf '%s' "$out" | head -c 160)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff list)" || { fail "handoff list failed"; return 1; }
  if [[ "$out" != *"from phone · pending"* ]]; then
    fail "handoff list did not show the phone handoff"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff send --from kilo "check the release page in the browser")" || { fail "handoff send failed"; return 1; }
  cid="$(printf '%s' "$out" | cut -d' ' -f2)"
  if [[ "$cid" != h* || "$out" != *"saved for Freebuff from kilo (2 open)"* ]]; then
    fail "unexpected handoff send reply: $(printf '%s' "$out" | head -c 160)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff status)" || { fail "handoff status failed"; return 1; }
  if [[ "$out" != *"2 open · 2 kept"* ]]; then
    fail "handoff status did not count two open handoffs"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff cancel "$hid")" || { fail "handoff cancel failed"; return 1; }
  if [[ "$out" != *"handoff $hid cancelled"* ]]; then
    fail "handoff cancel failed"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff done "$cid")" || { fail "handoff done failed"; return 1; }
  if [[ "$out" != *"handoff $cid marked done"* ]]; then
    fail "handoff done failed"
    return 1
  fi
  if msg_cmd "$D/home" "$D/cfg" handoff done "$cid" >/dev/null 2>&1; then
    fail "handoff done accepted a finished handoff"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff list)" || { fail "handoff list failed"; return 1; }
  if [[ "$out" != *"0 open · 2 kept"* ]]; then
    fail "handoff list did not clear both handoffs"
    return 1
  fi
  # --from must name a sender before the text; a --from inside the task stays
  # part of the task text.
  if msg_cmd "$D/home" "$D/cfg" handoff send --from >/dev/null 2>&1; then
    fail "handoff send accepted --from without a name"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff send --from kilo "copy files --from Downloads to Documents")" || { fail "handoff send with --from in text failed"; return 1; }
  cid="$(printf '%s' "$out" | cut -d' ' -f2)"
  if [[ "$cid" != h* || "$out" != *"saved for Freebuff from kilo (1 open)"* ]]; then
    fail "unexpected handoff send --from reply: $(printf '%s' "$out" | head -c 160)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff list)" || { fail "handoff list failed"; return 1; }
  if [[ "$out" != *"from kilo · pending · copy files --from Downloads to Documents"* ]]; then
    fail "handoff send dropped --from from the task text"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff cancel "$cid")" || { fail "handoff cancel for --from check failed"; return 1; }
  if [[ "$out" != *"handoff $cid cancelled"* ]]; then
    fail "handoff cancel for --from check failed"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff clear)" || { fail "handoff clear after --from check failed"; return 1; }
  if [[ "$out" != *"cleared 3 finished handoff(s)"* ]]; then
    fail "handoff clear after --from check failed"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" handoff list)" || { fail "handoff list failed"; return 1; }
  if [[ "$out" != *"no handoffs yet"* ]]; then
    fail "handoff clear left finished handoffs behind"
    return 1
  fi

  # iPhone setup script: fake installed wrapper, --print, --key install
  # (idempotent), malformed key refusal, unrestricted duplicate refusal,
  # --uninstall, and a run of the installed forced command itself.
  msgbin="$D/buffdeck-msg"
  printf '#!/bin/sh\nexec "%s" msg "$@"\n' "$BIN" > "$msgbin"
  chmod +x "$msgbin"
  setup="$ROOT/scripts/iphone-ssh-setup.sh"
  out="$(BUFFDECK_MSG_BIN="$msgbin" bash "$setup" --print)" || { fail "iphone setup --print failed"; return 1; }
  if [[ "$out" != *"$msgbin phone"* || "$out" != *"Run script over SSH"* || "$out" != *"docs/IPHONE.md"* ]]; then
    fail "unexpected iphone setup --print output"
    return 1
  fi
  ah="$D/authorized_keys"
  BUFFDECK_MSG_BIN="$msgbin" bash "$setup" --key "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAITestKeyBuffDeckPhone00000000000000000000000 test@iphone" --authorized-keys "$ah" >/dev/null || { fail "iphone setup --key failed"; return 1; }
  if ! grep -Fq "command=\"$msgbin phone\",restrict ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAITestKeyBuffDeckPhone00000000000000000000000 test@iphone # buffdeck-phone" "$ah"; then
    fail "iphone setup did not write the forced-command line"
    return 1
  fi
  BUFFDECK_MSG_BIN="$msgbin" bash "$setup" --key "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAITestKeyBuffDeckPhone00000000000000000000000 test@iphone" --authorized-keys "$ah" >/dev/null || { fail "iphone setup second run failed"; return 1; }
  if [ "$(grep -c "# buffdeck-phone" "$ah")" != "1" ]; then
    fail "iphone setup duplicated the key line"
    return 1
  fi
  if BUFFDECK_MSG_BIN="$msgbin" bash "$setup" --key "ssh-ed25519 bad key with spaces" --authorized-keys "$ah" >/dev/null 2>&1; then
    fail "iphone setup accepted a malformed key"
    return 1
  fi
  printf 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAITestKeyBuffDeckPhone00000000000000000000000 test@iphone\n' >> "$ah"
  if BUFFDECK_MSG_BIN="$msgbin" bash "$setup" --key "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAITestKeyBuffDeckPhone00000000000000000000000 test@iphone" --authorized-keys "$ah" >/dev/null 2>&1; then
    fail "iphone setup accepted an unrestricted duplicate key"
    return 1
  fi
  out="$(env HOME="$D/home" BUFFDECK_HOME="$D/cfg" SSH_ORIGINAL_COMMAND=status sh -c "$msgbin phone" 2>&1)" || {
    fail "installed forced command did not answer status"
    return 1
  }
  if [[ "$out" != "0 pending"* ]]; then
    fail "installed forced command did not answer status: $(printf '%s' "$out" | head -c 160)"
    return 1
  fi
  out="$(env HOME="$D/home" BUFFDECK_HOME="$D/cfg" SSH_ORIGINAL_COMMAND="handoff run the installer from the desktop" sh -c "$msgbin phone" 2>&1)" || {
    fail "installed forced command did not accept a handoff"
    return 1
  }
  if [[ "$out" != *"saved for Freebuff"* ]]; then
    fail "installed forced command did not accept a handoff"
    return 1
  fi
  BUFFDECK_MSG_BIN="$msgbin" bash "$setup" --uninstall --authorized-keys "$ah" >/dev/null || { fail "iphone setup --uninstall failed"; return 1; }
  if grep -Fq "command=" "$ah"; then
    fail "iphone setup --uninstall left the forced-command line"
    return 1
  fi
  if ! grep -Fq "test@iphone" "$ah"; then
    fail "iphone setup --uninstall removed an unmanaged line"
    return 1
  fi
  return 0
}

suite_providers() {
  local D="$WORK/providers"
  local work="$D/work" root="$D/projects"
  mkdir -p "$work" "$root/alpha" "$root/beta" "$D/bin" "$D/home" "$D/cfg"
  ln -sf "$ROOT/scripts/fake-provider" "$D/bin/kilo"
  ln -sf "$ROOT/scripts/fake-provider" "$D/bin/opencode"
  start_sway "$D" "1280x720" || return 1
  # Freebuff acks are OFF on purpose: non-Freebuff worker jobs must still run,
  # while every Freebuff target stays blocked.
  write_settings "$D/cfg" "{\"machine_name\":\"PROV-PC\",\"last_cwd\":\"$work\",\"share_fleet\":false,\"brain_enabled\":true,\"freebuff_ack\":false,\"freebuff_automation_ack\":false,\"provider_slots\":[{\"provider\":\"kilo\",\"enabled\":true},{\"provider\":\"opencode\",\"enabled\":true}]}"
  launch_app "$D/home" "$D/cfg" "$D/app.log" BUFFDECK_DEV_NAV=workbench PROJMAP_ROOT="$root" "PATH=$D/bin:$PATH" FAKE_PROVIDER_LOG="$D/provider.log" FAKE_PROVIDER_PIDFILE="$D/cfg/fake-pids" FAKE_FREEBUFF_TURN_LOG="$D/freebuff-turns.log"
  local main_pid="$LAST_PID"
  if ! wait_ctl "$D/cfg" 12; then
    fail "providers app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 1.0
  if [ -s "$D/provider.log" ]; then
    fail "a provider started before any worker job: $(head -c 200 "$D/provider.log" | tr '\n' ' ')"
    return 1
  fi

  # Freebuff, Desktop, Reserved and broadcast targets are refused by the queue.
  local out rc target
  for target in freebuff desktop reserved all; do
    out="$(msg_cmd "$D/home" "$D/cfg" worker send "$target" "must not run" 2>&1)"
    rc=$?
    if [ "$rc" -eq 0 ]; then
      fail "worker send $target should be refused, got: $(printf '%s' "$out" | head -c 200)"
      return 1
    fi
  done
  out="$(msg_cmd "$D/home" "$D/cfg" worker send freebuff "must not run" 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "human-started"; then
    fail "Freebuff worker refusal should explain human-started: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" worker status 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "0 pending"; then
    fail "refused worker targets must not queue jobs: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi

  # Kilo worker job is queued while the provider is not running; the app
  # auto-launches Kilo in its isolated profile and types the prompt.
  msg_cmd "$D/home" "$D/cfg" worker send kilo "fix failing tests" >/dev/null 2>&1 || {
    fail "worker send kilo failed"
    return 1
  }
  local deadline=$(( $(now_ms) + 15000 )) pat
  pat=$'INPUT\tkilo\tfix failing tests'
  while [ "$(now_ms)" -lt "$deadline" ]; do
    grep -Fq -- "$pat" "$D/provider.log" 2>/dev/null && break
    sleep 0.15
  done
  if ! grep -Fq -- "$pat" "$D/provider.log" 2>/dev/null; then
    fail "kilo worker job never reached the provider terminal: $(tail -c 300 "$D/provider.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  grep -Fq $'START\tkilo\t' "$D/provider.log" || { fail "missing kilo START log"; return 1; }
  grep -Fq '"agent": "kilo"' "$D/provider.log" || { fail "kilo agent env was not set"; return 1; }
  grep -Fq "\"xdg\": \"$D/cfg/providers/kilo/config\"" "$D/provider.log" || {
    fail "kilo did not use the isolated profile folder"
    return 1
  }
  grep -Fq '"term": "BuffDeck"' "$D/provider.log" || { fail "provider PTY did not set TERM_PROGRAM"; return 1; }
  wait_worker_status 8 "$D/home" "$D/cfg" "worker queue: 0 pending" || {
    fail "worker queue did not drain after kilo job: $(msg_cmd "$D/home" "$D/cfg" worker status 2>&1 | tr '\n' ' ')"
    return 1
  }
  wait_worker_status 8 "$D/home" "$D/cfg" "-> kilo · sent" || {
    fail "worker status does not show kilo job sent"
    return 1
  }

  # Role target heavy skips Freebuff (which is enabled by default) because
  # acks are off, and picks enabled Kilo instead.
  msg_cmd "$D/home" "$D/cfg" worker send heavy "role job" >/dev/null 2>&1 || {
    fail "worker send heavy failed"
    return 1
  }
  pat=$'INPUT\tkilo\trole job'
  deadline=$(( $(now_ms) + 15000 ))
  while [ "$(now_ms)" -lt "$deadline" ]; do
    grep -Fq -- "$pat" "$D/provider.log" 2>/dev/null && break
    sleep 0.15
  done
  if ! grep -Fq -- "$pat" "$D/provider.log" 2>/dev/null; then
    fail "heavy role job did not go to enabled Kilo with Freebuff acks off"
    return 1
  fi

  # A second provider slot launches on its own isolated profile.
  msg_cmd "$D/home" "$D/cfg" worker send opencode "second provider" >/dev/null 2>&1 || {
    fail "worker send opencode failed"
    return 1
  }
  pat=$'INPUT\topencode\tsecond provider'
  deadline=$(( $(now_ms) + 15000 ))
  while [ "$(now_ms)" -lt "$deadline" ]; do
    grep -Fq -- "$pat" "$D/provider.log" 2>/dev/null && break
    sleep 0.15
  done
  if ! grep -Fq -- "$pat" "$D/provider.log" 2>/dev/null; then
    fail "opencode worker job never reached the provider terminal: $(tail -c 300 "$D/provider.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  grep -Fq "\"xdg\": \"$D/cfg/providers/opencode/config\"" "$D/provider.log" || {
    fail "opencode did not use the isolated profile folder"
    return 1
  }

  # Away/night auto-dispatch routes to an enabled non-Freebuff worker while
  # Freebuff acks are off. Freebuff must never start or take the task.
  out="$(msg_cmd "$D/home" "$D/cfg" task add "away worker task" --project e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "away worker task"; then
    fail "task add for away dispatch failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" autonomy on >/dev/null 2>&1 || {
    fail "autonomy on should work with enabled providers while Freebuff acks are off"
    return 1
  }
  deadline=$(( $(now_ms) + 15000 ))
  local tstate=""
  while [ "$(now_ms)" -lt "$deadline" ]; do
    tstate="$(python3 - "$D/cfg/tasks.json" <<'PY'
import json, sys
try:
    tasks = json.load(open(sys.argv[1])).get("tasks", [])
except Exception:
    tasks = []
t = next((x for x in tasks if x.get("title") == "away worker task"), {})
print(t.get("status", ""), t.get("account", ""))
PY
)"
    if grep -Fq $'INPUT\tkilo\t' "$D/provider.log" 2>/dev/null \
      && grep -Fq "away worker task" "$D/provider.log" 2>/dev/null \
      && [ "$tstate" = "claimed kilo" ]; then
      break
    fi
    sleep 0.25
  done
  if [ "$tstate" != "claimed kilo" ] || ! grep -Fq "away worker task" "$D/provider.log" 2>/dev/null; then
    fail "away auto-dispatch did not route the task to Kilo while Freebuff acks were off (task: $tstate, log: $(tail -c 300 "$D/provider.log" 2>/dev/null | tr '\n' ' '))"
    return 1
  fi
  if [ -s "$D/freebuff-turns.log" ] || grep -Fq "started brain chat" "$D/app.log" 2>/dev/null; then
    fail "Freebuff brain ran during provider-only auto-dispatch"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" autonomy off >/dev/null 2>&1 || true
  sleep 0.3
  printf '  %-12s %s\n' "worker-away" "away auto-dispatch sent the task to enabled Kilo with Freebuff acks off"

  # Provider-only night mode starts with Freebuff acks off and dispatches the
  # next task to the idle Support OpenCode slot.
  out="$(msg_cmd "$D/home" "$D/cfg" task add "night worker task" --project e2e 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "night worker task"; then
    fail "task add for night dispatch failed (exit $rc): $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  out="$(msg_cmd "$D/home" "$D/cfg" night on 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "night: on"; then
    fail "provider-only night mode did not start: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  deadline=$(( $(now_ms) + 15000 ))
  tstate=""
  while [ "$(now_ms)" -lt "$deadline" ]; do
    tstate="$(python3 - "$D/cfg/tasks.json" <<'PY'
import json, sys
try:
    tasks = json.load(open(sys.argv[1])).get("tasks", [])
except Exception:
    tasks = []
t = next((x for x in tasks if x.get("title") == "night worker task"), {})
print(t.get("status", ""), t.get("account", ""))
PY
)"
    if grep -Fq $'INPUT\topencode\t' "$D/provider.log" 2>/dev/null \
      && grep -Fq "night worker task" "$D/provider.log" 2>/dev/null \
      && [ "$tstate" = "claimed opencode" ]; then
      break
    fi
    sleep 0.25
  done
  if [ "$tstate" != "claimed opencode" ] || ! grep -Fq "night worker task" "$D/provider.log" 2>/dev/null; then
    fail "night mode did not route the task to OpenCode (task: $tstate, log: $(tail -c 300 "$D/provider.log" 2>/dev/null | tr '\n' ' '))"
    return 1
  fi
  msg_cmd "$D/home" "$D/cfg" night off >/dev/null 2>&1 || true
  sleep 0.3
  if [ -s "$D/freebuff-turns.log" ] || grep -Fq "started brain chat" "$D/app.log" 2>/dev/null; then
    fail "Freebuff brain ran during provider-only night mode"
    return 1
  fi
  printf '  %-12s %s\n' "worker-night" "provider-only night mode routed the task to OpenCode with Freebuff acks off"

  # A disabled provider slot becomes a clear error and never launches.
  msg_cmd "$D/home" "$D/cfg" worker send antigravity "disabled slot" >/dev/null 2>&1 || {
    fail "worker send antigravity should queue and let the app report the error"
    return 1
  }
  wait_worker_status 8 "$D/home" "$D/cfg" "-> antigravity · error" || {
    fail "disabled antigravity job did not become an error: $(msg_cmd "$D/home" "$D/cfg" worker status 2>&1 | tr '\n' ' ')"
    return 1
  }
  out="$(msg_cmd "$D/home" "$D/cfg" worker status 2>&1)"
  if ! printf '%s\n' "$out" | grep -Fq "is off"; then
    fail "disabled provider error should say the slot is off: $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  sleep 0.5
  local pids=0
  [ -f "$D/cfg/fake-pids" ] && pids="$(wc -l < "$D/cfg/fake-pids" | tr -d ' ')"
  if [ "$pids" != "2" ]; then
    fail "expected exactly 2 provider processes (kilo + opencode), got $pids; Freebuff must never start"
    return 1
  fi
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "providers app exited early: $(tail -c 300 "$D/app.log" | tr '\n' ' ')"
    return 1
  fi
  local png="$D/workbench-with-providers.png" info
  if ! take_shot "$png" || ! info="$(check_png "$png" 10000 1280 720 2>&1)"; then
    fail "workbench provider screenshot is not usable: ${info:-grim failed}"
    return 1
  fi
  case "$info" in 1280x720*) ;; *) fail "workbench provider screenshot is $info (want 1280x720)"; return 1 ;; esac
  printf '  %-12s %s\n' "providers" "$info"

  kill "$main_pid" 2>/dev/null || true
  for _ in $(seq 1 30); do kill -0 "$main_pid" 2>/dev/null || break; sleep 0.05; done
  kill -9 "$main_pid" 2>/dev/null || true
  wait "$main_pid" 2>/dev/null || true

  # Providers & Fair Use card (8 slots) in CONFIG renders on the same sway.
  # A 720px frame only shows CLI accounts. Include the actual provider rows.
  sway_cmd -t command "output * resolution 1280x2400" || { fail "resize for providers failed"; return 1; }
  local sh="$D/settings-home" sc="$D/settings-cfg"
  mkdir -p "$sh" "$sc"
  write_settings "$sc" "{\"machine_name\":\"PROV-PC\",\"last_cwd\":\"$work\",\"share_fleet\":false,\"freebuff_ack\":false,\"freebuff_automation_ack\":false}"
  launch_app "$sh" "$sc" "$D/settings.log" BUFFDECK_DEV_NAV=settings PROJMAP_ROOT="$root"
  main_pid="$LAST_PID"
  if ! wait_ctl "$sc" 12; then
    fail "settings app did not start: $(head -c 300 "$D/settings.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 1.5
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "settings app exited early: $(tail -c 300 "$D/settings.log" | tr '\n' ' ')"
    return 1
  fi
  png="$D/settings-config.png" info=""
  if ! take_shot "$png" || ! info="$(check_png "$png" 10000 1280 2400 2>&1)"; then
    fail "settings screenshot is not usable: ${info:-grim failed}"
    return 1
  fi
  case "$info" in 1280x2400*) ;; *) fail "settings screenshot is $info (want 1280x2400)"; return 1 ;; esac
  printf '  %-12s %s\n' "accounts" "$info"
  return 0
}

hover_clear_count() { # hover_clear_count <log>: number of hover-clear lines in the log so far
  grep -Fc "[workbench] hover: clear" "$1" 2>/dev/null || true
}

hover_cleared() { # hover_cleared <log> <before>: 0 when the hover-clear count is above <before> (sets clears_after in the caller)
  clears_after=$(hover_clear_count "$1")
  [ "${clears_after:-0}" -gt "$2" ]
}

suite_freecode() {
  local D="$WORK/freecode"
  local proj="$D/proj" bin="$D/bin" home="$D/home" cfg="$D/cfg" log="$D/fc.log"
  mkdir -p "$proj" "$bin" "$home" "$cfg" "$D/projects"
  ln -sf "$ROOT/scripts/fake-freecode-cli" "$bin/freecode"
  start_sway "$D" "1280x1600" || return 1
  write_settings "$cfg" "{\"machine_name\":\"FC-PC\",\"last_cwd\":\"$proj\",\"share_fleet\":false,\"freebuff_ack\":false,\"freebuff_automation_ack\":false}"
  launch_app "$home" "$cfg" "$D/app.log" BUFFDECK_DEV_NAV=workbench PROJMAP_ROOT="$D/projects" "PATH=$bin:$PATH" FAKE_FREECODE_LOG="$log" FAKE_FREECODE_PIDFILE="$cfg/fake-pids"
  local main_pid="$LAST_PID" out rc info
  if ! wait_ctl "$cfg" 12; then
    fail "freecode app did not start: $(head -c 300 "$D/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 1.0
  if [ -s "$log" ]; then
    fail "freecode CLI started before any job: $(head -c 200 "$log" | tr '\n' ' ')"
    return 1
  fi
  # Screen check 1: tall capture of the WORKBENCH center (uptime strip included).
  if ! take_shot "$D/workbench.png" || ! out="$(check_png "$D/workbench.png" 8000 1280 1600 2>&1)"; then
    fail "workbench freecode screenshot is not usable: ${out:-grim failed}"
    return 1
  fi
  # Worker job for freecode: auto-launch the fake CLI in its PTY, type, Enter.
  msg_cmd "$home" "$cfg" worker send freecode "freecode-e2e-check-one" >/dev/null 2>&1 || {
    fail "worker send freecode failed"
    return 1
  }
  if ! retry_until 120 0.15 log_has "$log" $'SENT:freecode-e2e-check-one'; then
    fail "freecode worker job never reached the CLI PTY: $(tail -c 300 "$log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  log_has "$D/app.log" "freecode CLI started in" || { fail "app log has no freecode CLI started line"; return 1; }
  local deadline=$(( $(now_ms) + 12000 ))
  while [ "$(now_ms)" -lt "$deadline" ]; do
    out="$(msg_cmd "$home" "$cfg" worker status 2>/dev/null)"
    printf '%s\n' "$out" | grep -Fq -e "-> freecode" && printf '%s\n' "$out" | grep -Fq "sent to freecode CLI" && break
    sleep 0.2
  done
  if ! printf '%s\n' "$out" | grep -Fq -e "-> freecode" || ! printf '%s\n' "$out" | grep -Fq "sent to freecode CLI"; then
    fail "worker status does not show the freecode job sent: $(printf '%s' "$out" | tr '\n' ' ' | head -c 240)"
    return 1
  fi
  if ! kill -0 "$main_pid" 2>/dev/null; then
    fail "freecode app exited after the worker job: $(tail -c 300 "$D/app.log" | tr '\n' ' ')"
    return 1
  fi
  # Screen check 2: the freecode terminal tab is active and drawn.
  sleep 0.8
  if ! take_shot "$D/term.png" || ! info="$(check_png "$D/term.png" 8000 1280 1600 2>&1)"; then
    fail "freecode terminal screenshot is not usable: ${info:-grim failed}"
    return 1
  fi
  stop_all_procs

  # Handoff: seed one with the app closed, launch with the dev hook that presses
  # "Use in freecode", check the text is typed WITHOUT Enter (DRAFT, no SENT).
  local H="$D/handoff"
  local hhome="$H/home" hcfg="$H/cfg" hlog="$H/fc.log"
  mkdir -p "$H/projects" "$hhome" "$hcfg"
  out="$(msg_cmd "$hhome" "$hcfg" handoff send --to freecode --from e2e "freecode-e2e-handoff-two" 2>&1)" || {
    fail "handoff send --to freecode failed: $(printf '%s' "$out" | head -c 200)"
    return 1
  }
  local hid
  hid="$(printf '%s\n' "$out" | sed -n 's/^Handoff \([^ ]*\) saved for freecode.*/\1/p' | head -1)"
  if [ -z "$hid" ]; then
    fail "could not read the freecode handoff id: $(printf '%s' "$out" | head -c 200)"
    return 1
  fi
  start_sway "$H" "1280x720" || return 1
  write_settings "$hcfg" "{\"machine_name\":\"FC-PC\",\"share_fleet\":false,\"freebuff_ack\":false,\"freebuff_automation_ack\":false}"
  launch_app "$hhome" "$hcfg" "$H/app.log" BUFFDECK_DEV_NAV=workbench BUFFDECK_DEV_HANDOFF_FC="$hid" PROJMAP_ROOT="$H/projects" "PATH=$bin:$PATH" FAKE_FREECODE_LOG="$hlog" FAKE_FREECODE_PIDFILE="$hcfg/fake-pids"
  main_pid="$LAST_PID"
  if ! wait_ctl "$hcfg" 12; then
    fail "handoff app did not start: $(head -c 300 "$H/app.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  local hdeadline=$(( $(now_ms) + 20000 )) saw_draft=0 saw_sent=0 settled=0
  while [ "$(now_ms)" -lt "$hdeadline" ]; do
    if grep -Fq $'DRAFT:freecode-e2e-handoff-two' "$hlog" 2>/dev/null; then
      saw_draft=1
      settled=$((settled + 1))
      if [ "$settled" -ge 6 ]; then break; fi
    fi
    if grep -Eq '^SENT:' "$hlog" 2>/dev/null; then saw_sent=1; fi
    sleep 0.2
  done
  out="$(msg_cmd "$hhome" "$hcfg" handoff list 2>&1)"
  if [ "$saw_draft" -ne 1 ] || [ "$saw_sent" -ne 0 ] || ! printf '%s\n' "$out" | grep -Fq "loaded freecode" || ! printf '%s\n' "$out" | grep -Fq "freecode-e2e-handoff-two"; then
    fail "freecode handoff was not typed without Enter (draft=$saw_draft sent=$saw_sent list=$(printf '%s' "$out" | tr '\n' ' ' | head -c 200) log=$(tail -c 200 "$hlog" 2>/dev/null | tr '\n' ' '))"
    return 1
  fi
  # Screen check 3: the handoff text sits in the freecode terminal composer (no Enter sent).
  if ! take_shot "$H/handoff.png" || ! info="$(check_png "$H/handoff.png" 8000 1280 720 2>&1)"; then
    fail "freecode handoff screenshot is not usable: ${info:-grim failed}"
    return 1
  fi
  printf '  %-12s %s\n' "freecode" "worker send freecode sent; handoff typed without Enter ($out; $info)"
  return 0
}

suite_workbench() {
  local D="$WORK/workbench"
  mkdir -p "$D"
  local side png info main_pid pat VPTR_W VPTR_H clears_before clears_after
  for side in wide narrow; do
    local sd="$D/$side" res="1280x720" minbytes=10000 root="$D/$side/projects"
    if [ "$side" = "narrow" ]; then res="420x800"; minbytes=5000; fi
    mkdir -p "$root/alpha-app" "$root/beta-app" "$sd/work" "$sd/home" "$sd/cfg" "$sd/bin"
    ln -sf "$ROOT/scripts/fake-provider" "$sd/bin/kilo"
    # Project details (branch) and a seeded unread mesh note for the sidebar.
    mkdir -p "$sd/work/.git"
    printf 'ref: refs/heads/wb-main\n' > "$sd/work/.git/HEAD"
    msg_cmd "$sd/home" "$sd/cfg" mesh send freebuff "sidebar note" >/dev/null 2>&1 || true
    start_sway "$sd" "$res" || return 1
    VPTR="$sd/vptr"
    if [ "$side" = "wide" ]; then VPTR_W=1280; VPTR_H=720; else VPTR_W=420; VPTR_H=800; fi
    if ! build_vptr "$sd"; then
      fail "could not build the virtual pointer helper for the workbench hover check"
      return 1
    fi
    write_settings "$sd/cfg" "{\"machine_name\":\"WB-PC\",\"last_cwd\":\"$sd/work\",\"share_fleet\":false,\"freebuff_ack\":false,\"freebuff_automation_ack\":false,\"provider_slots\":[{\"provider\":\"kilo\",\"enabled\":true}]}"
    launch_app "$sd/home" "$sd/cfg" "$sd/app.log" BUFFDECK_DEV_NAV=workbench PROJMAP_ROOT="$root" "PATH=$sd/bin:$PATH" FAKE_PROVIDER_LOG="$sd/provider.log" FAKE_PROVIDER_PIDFILE="$sd/cfg/fake-pids"
    main_pid="$LAST_PID"
    if ! wait_ctl "$sd/cfg" 12; then
      fail "workbench $side app did not start: $(head -c 300 "$sd/app.log" 2>/dev/null | tr '\n' ' ')"
      return 1
    fi
    sleep 1.0
    msg_cmd "$sd/home" "$sd/cfg" worker send kilo "sidebar working $side" >/dev/null 2>&1 || {
      fail "workbench $side worker send failed"
      return 1
    }
    pat=$'INPUT\tkilo\tsidebar working '"$side"
    if ! retry_until 100 0.15 log_has "$sd/provider.log" "$pat"; then
      fail "workbench $side provider session did not receive its worker job"
      return 1
    fi
    sleep 0.8
    if ! kill -0 "$main_pid" 2>/dev/null; then
      fail "workbench $side app exited: $(tail -c 300 "$sd/app.log" | tr '\n' ' ')"
      return 1
    fi
    png="$sd/workbench-$res.png"
    local minw=1280 minh=720
    if [ "$side" = "narrow" ]; then minw=420; minh=800; fi
    if ! take_shot "$png" || ! info="$(check_png "$png" "$minbytes" "$minw" "$minh" 2>&1)"; then
      fail "workbench $side screenshot is not usable: ${info:-grim failed}"
      return 1
    fi
    case "$side:$info" in
      wide:1280x720*|narrow:420x800*) ;;
      *) fail "workbench $side screenshot is $info (want $res)"; return 1 ;;
    esac
    printf '  %-12s %s\n' "wb-$side" "$info"
    if [ "$side" = "wide" ]; then
      # Hover details: pointer over a project row, then over a WORKING row,
      # then away to clear. Log lines prove entry/clear; hover.png is viewed.
      if ! hover_until "$sd/app.log" 185 463 2 "[workbench] hover: project"; then
        fail "project row hover did not log the hover card: $(tail -c 300 "$sd/app.log" 2>/dev/null | tr '\n' ' ')"
        return 1
      fi
      sleep 0.4
      if ! take_shot "$sd/hover.png" || ! info="$(check_png "$sd/hover.png" 5000 1280 720 2>&1)"; then
        fail "workbench hover screenshot is not usable: ${info:-grim failed}"
        return 1
      fi
      printf '  %-12s %s\n' "wb-hover" "project row hover logged and hover.png taken ($info)"
      if ! hover_until "$sd/app.log" 145 433 2 "[workbench] hover: working"; then
        fail "session row hover did not log the hover card: $(tail -c 300 "$sd/app.log" 2>/dev/null | tr '\n' ' ')"
        return 1
      fi
      printf '  %-12s %s\n' "wb-hover-row" "WORKING row hover logged its full session hover card"
      if ! hover_until "$sd/app.log" 800 300 2 "[workbench] hover: clear"; then
        fail "moving the pointer away did not clear the hover card"
        return 1
      fi
      printf '  %-12s %s\n' "wb-hover-clear" "moving the pointer away cleared the hover card"
      # Per-slot provider tooltip (PD5 follow-up): the enabled Kilo Code row in
      # PROVIDERS shows its hover card, and moving away clears it (the clear
      # count must grow, not just match an earlier clear from a project row).
      if ! hover_until "$sd/app.log" 185 567 2 "[workbench] hover: provider · Kilo Code"; then
        fail "provider row hover did not log the provider hover card: $(tail -c 300 "$sd/app.log" 2>/dev/null | tr '\n' ' ')"
        return 1
      fi
      printf '  %-12s %s\n' "wb-hover-prov" "PROVIDERS row hover logged its per-slot provider hover card"
      clears_before=$(hover_clear_count "$sd/app.log")
      move_pointer 800 300
      clears_after=$clears_before
      if ! retry_until 60 0.1 hover_cleared "$sd/app.log" "$clears_before"; then
        fail "moving the pointer away did not clear the provider hover card"
        return 1
      fi
      printf '  %-12s %s\n' "wb-hover-prov-clear" "moving the pointer away cleared the provider hover card"
    else
      # Narrow hover: the alpha-app chip shows the same project hover card at
      # 420x800; pointer moves away to clear it. hover-420x800.png is viewed.
      if ! hover_until "$sd/app.log" 177 259 2 "[workbench] hover: project"; then
        fail "narrow project chip hover did not log the hover card: $(tail -c 300 "$sd/app.log" 2>/dev/null | tr '\n' ' ')"
        return 1
      fi
      sleep 0.4
      if ! take_shot "$sd/hover-420x800.png" || ! info="$(check_png "$sd/hover-420x800.png" 5000 420 800 2>&1)"; then
        fail "narrow hover screenshot is not usable: ${info:-grim failed}"
        return 1
      fi
      printf '  %-12s %s\n' "wb-hover-narrow" "narrow project chip hover logged and hover-420x800.png taken ($info)"
      if ! hover_until "$sd/app.log" 300 500 2 "[workbench] hover: clear"; then
        fail "moving the pointer away did not clear the narrow hover card"
        return 1
      fi
      printf '  %-12s %s\n' "wb-hover-narrow-clear" "moving the pointer away cleared the narrow hover card"
      # Per-slot provider tooltip on the narrow modes row: the KILO CODE chip
      # shows the bottom-anchored provider hover card (the card must not cover
      # the chip, or hover would flicker clear) and moving away clears it.
      if ! sweep_pointer "$sd/app.log" "[workbench] hover: provider · Kilo Code" 2 290 266 285 300 318 330 340; then
        fail "narrow provider chip hover did not log the provider hover card: $(tail -c 300 "$sd/app.log" 2>/dev/null | tr '\n' ' ')"
        return 1
      fi
      sleep 0.4
      if ! take_shot "$sd/hover-prov-420x800.png" || ! info="$(check_png "$sd/hover-prov-420x800.png" 5000 420 800 2>&1)"; then
        fail "narrow provider hover screenshot is not usable: ${info:-grim failed}"
        return 1
      fi
      if ! grep -Fq "[workbench] hover: provider · Kilo Code" "$sd/app.log"; then
        fail "narrow provider hover card was not logged"
        return 1
      fi
      printf '  %-12s %s\n' "wb-hover-narrow-prov" "narrow provider chip hover logged and hover-prov-420x800.png taken ($info)"
      clears_before=$(hover_clear_count "$sd/app.log")
      move_pointer 300 500
      clears_after=$clears_before
      if ! retry_until 60 0.1 hover_cleared "$sd/app.log" "$clears_before"; then
        fail "moving the pointer away did not clear the narrow provider hover card"
        return 1
      fi
      printf '  %-12s %s\n' "wb-hover-narrow-prov-clear" "moving the pointer away cleared the narrow provider hover card"
    fi
    kill "$main_pid" 2>/dev/null || true
    for _ in $(seq 1 30); do kill -0 "$main_pid" 2>/dev/null || break; sleep 0.05; done
    kill -9 "$main_pid" 2>/dev/null || true
    wait "$main_pid" 2>/dev/null || true
    if [ -n "$SWAY_PID" ]; then
      kill "$SWAY_PID" 2>/dev/null || true
      wait "$SWAY_PID" 2>/dev/null || true
      SWAY_PID=""
    fi
    sleep 0.3
  done

  # DP-B4 launcher polish: recent chats point at a linked git worktree and the
  # main repo, so DECK shows RECENT PROJECTS with a WT badge and CODE buttons.
  local ld="$D/launcher"
  local lh="$ld/home" lc="$ld/cfg" llog="$ld/app.log" lpid linfo linfo_ok=""
  mkdir -p "$ld/work" "$lh" "$lc" "$ld/projects/main-repo/.git/worktrees/wt1" "$ld/projects/wt1"
  printf 'ref: refs/heads/main\n' > "$ld/projects/main-repo/.git/HEAD"
  printf 'ref: refs/heads/topic/wt1\n' > "$ld/projects/main-repo/.git/worktrees/wt1/HEAD"
  printf '../..\n' > "$ld/projects/main-repo/.git/worktrees/wt1/commondir"
  printf 'gitdir: ../main-repo/.git/worktrees/wt1\n' > "$ld/projects/wt1/.git"
  seed_login "$lh" "$lc" "alpha"
  write_settings "$lc" "{\"machine_name\":\"LAUNCH-PC\",\"last_cwd\":\"$ld/work\",\"share_fleet\":false,\"freebuff_ack\":false,\"freebuff_automation_ack\":false}"
  local lpair lrel lfolder lcdir
  for lpair in "main-repo/chat-1797489000100:$ld/projects/main-repo" "wt1/chat-1797489000200:$ld/projects/wt1"; do
    lrel="${lpair%%:*}"
    lfolder="${lpair#*:}"
    lcdir="$lh/.config/manicode/projects/${lrel%%/*}/chats/${lrel#*/}"
    mkdir -p "$lcdir"
    printf '[{"variant":"user","content":"seed prompt"},{"variant":"ai","content":"seed answer","isComplete":true}]' > "$lcdir/chat-messages.json"
    printf '{"sessionState":{"fileContext":{"cwd":"%s"}}}\n' "$lfolder" > "$lcdir/run-state.json"
    printf 'seed chat %s\n' "${lrel%%/*}" > "$lcdir/chat-title.txt"
    printf '{"level":"INFO","pid":999999,"msg":"seed"}\n' > "$lcdir/log.jsonl"
  done
  start_sway "$ld" "1280x720" || return 1
  launch_app "$lh" "$lc" "$llog" BUFFDECK_DEV_NAV=deck BUFFDECK_DEV_START=0 BUFFDECK_DEV_LAUNCHER_LOG=1
  lpid="$LAST_PID"
  if ! wait_ctl "$lc" 12; then
    fail "launcher app did not start: $(head -c 300 "$llog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  sleep 3.5
  if ! kill -0 "$lpid" 2>/dev/null; then
    fail "launcher app exited: $(tail -c 300 "$llog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  local lev=""
  retry_until 60 0.1 log_has "$llog" "dev launcher evidence: recent_projects=2 worktrees=1" || true
  lev=$(grep "dev launcher evidence:" "$llog" 2>/dev/null | tail -1 || true)
  case "$lev" in
    *"recent_projects=2 worktrees=1"*) ;;
    *) fail "launcher evidence missing 2 recent projects / 1 worktree: ${lev:-none}"; return 1 ;;
  esac
  case "$lev" in
    *"main-repo:main"*) ;;
    *) fail "launcher evidence missing main-repo branch: ${lev:-none}"; return 1 ;;
  esac
  case "$lev" in
    *"wt1:topic/wt1"*) ;;
    *) fail "launcher evidence missing wt1 worktree branch: ${lev:-none}"; return 1 ;;
  esac
  if ! take_shot "$ld/launcher.png"; then
    fail "grim failed on the DECK launcher"
    return 1
  fi
  if ! linfo="$(check_png "$ld/launcher.png" 10000 1280 720 2>&1)"; then
    fail "launcher screenshot is not usable: $linfo"
    return 1
  fi
  case "$linfo" in
    1280x720*) ;;
    *) fail "launcher screenshot is $linfo (want 1280x720)"; return 1 ;;
  esac
  printf '  %-12s %s\n' "launcher" "2 recent projects + 1 WT confirmed in log; DECK launcher screenshot ($linfo)"
  kill "$lpid" 2>/dev/null || true
  for _ in $(seq 1 30); do kill -0 "$lpid" 2>/dev/null || break; sleep 0.05; done
  kill -9 "$lpid" 2>/dev/null || true
  wait "$lpid" 2>/dev/null || true
  if [ -n "$SWAY_PID" ]; then
    kill "$SWAY_PID" 2>/dev/null || true
    wait "$SWAY_PID" 2>/dev/null || true
    SWAY_PID=""
  fi
  return 0
}

suite_flow() {
  local D="$WORK/flow"
  local info rc out errout tries f wt
  local gd gh gc gp gflow glog
  local id ih ic ip iflow ilog
  local nd nh nc np nflow nlog
  local cd1 ch cc cp cflow
  local wd wh wc wp wflow wlog
  mkdir -p "$D"
  if ! command -v git >/dev/null 2>&1; then
    fail "git is required for the flow suite"
    return 1
  fi

  # 1) Standalone Flowkit kit tests (Python 3 standard library only).
  if ! python3 "$ROOT/flowkit/test_flow.py" >"$D/kit-tests.log" 2>&1; then
    fail "flowkit/test_flow.py failed: $(tail -n 3 "$D/kit-tests.log" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  printf '  %-12s %s\n' "flow-kit" "standalone Flowkit Python tests passed"

  # 2) GRILL action: docs + skills scaffolded, prompt in a fresh Freebuff
  #    composer, nothing sent to Freebuff.
  gd="$D/grill"
  gh="$gd/home"
  gc="$gd/cfg"
  gp="$gd/projects/grill-app"
  gflow="$gd/flowhome"
  glog="$gd/app.log"
  mkdir -p "$gh" "$gc" "$gp"
  git -C "$gp" init -q || { fail "grill git init failed"; return 1; }
  git -C "$gp" symbolic-ref HEAD refs/heads/main
  git -C "$gp" config user.email "e2e@example.test"
  git -C "$gp" config user.name "BuffDeck E2E"
  printf '# Grill app\n' > "$gp/README.md"
  git -C "$gp" add . && git -C "$gp" commit -qm "initial commit" || { fail "grill git commit failed"; return 1; }
  start_sway "$gd" "1280x720" || return 1
  seed_login "$gh" "$gc" "alpha"
  write_settings "$gc" "{\"machine_name\":\"FLOW-PC\",\"share_fleet\":false,\"freebuff_ack\":true,\"freebuff_automation_ack\":false,\"last_cwd\":\"$gp\"}"
  launch_app "$gh" "$gc" "$glog" BUFFDECK_DEV_START=0 BUFFDECK_DEV_NAV=workbench PROJMAP_ROOT="$gd/projects" FLOWKIT_HOME="$gflow" BUFFDECK_DEV_WB_FLOW=grill BUFFDECK_DEV_WB_FLOW_ARG="improve teleprompter" FAKE_FREEBUFF_READY_MS=300 FAKE_FREEBUFF_TURN_LOG="$gd/turns.log"
  if ! wait_ctl "$gc" 12; then
    fail "flow grill app did not start: $(head -c 300 "$glog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! wait_log_grep "$glog" 20 "[workflow] flow action: step=grill"; then
    fail "flow grill action did not log success: $(tail -c 500 "$glog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! grep -Eq 'flow action: step=grill .*composer_chars=[1-9][0-9]*' "$glog"; then
    fail "flow grill composer_chars was not positive: $(grep -F 'flow action' "$glog" | tail -1)"
    return 1
  fi
  for f in GLOSSARY.md docs/CODING_STANDARDS.md AGENTS.md .agents/skills/flow-grill-with-docs/SKILL.md; do
    if [ ! -f "$gp/$f" ]; then
      fail "flow grill did not create $f"
      return 1
    fi
  done
  for f in docs/adr docs/specs docs/tickets docs/reviews docs/retros; do
    if [ ! -d "$gp/$f" ]; then
      fail "flow grill did not create $f"
      return 1
    fi
  done
  if ! grep -Fq "flowkit:start" "$gp/AGENTS.md"; then
    fail "flow grill AGENTS.md lacks the flowkit block"
    return 1
  fi
  tries=0
  while [ "$tries" -lt 70 ]; do
    if grep -Fq "improve teleprompter" "$gc/drafts.json" 2>/dev/null \
      && grep -Fq "Flowkit: Grill" "$gc/drafts.json" 2>/dev/null; then
      break
    fi
    sleep 0.15
    tries=$((tries + 1))
  done
  if ! grep -Fq "Flowkit: Grill" "$gc/drafts.json" 2>/dev/null \
    || ! grep -Fq "improve teleprompter" "$gc/drafts.json" 2>/dev/null; then
    fail "flow grill prompt did not reach the chat composer draft: $(head -c 200 "$gc/drafts.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! grep -Fq 'prompt_file=' "$glog" || [ ! -s "$gc/flow-prompts/grill-app-grill.md" ] \
    || ! grep -Fq "improve teleprompter" "$gc/flow-prompts/grill-app-grill.md"; then
    fail "flow grill prompt copy was not saved under flow-prompts"
    return 1
  fi
  if [ -s "$gd/turns.log" ]; then
    fail "flow grill sent a prompt to Freebuff without Enter: $(head -c 200 "$gd/turns.log" | tr '\n' ' ')"
    return 1
  fi
  if ! take_shot "$gd/flow-grill.png" || ! info="$(check_png "$gd/flow-grill.png" 8000 1280 720 2>&1)"; then
    fail "flow grill screenshot is not usable: ${info:-grim failed}"
    return 1
  fi
  printf '  %-12s %s\n' "flow-grill" "docs + skills scaffolded; prompt in fresh Freebuff composer, not sent ($info)"
  stop_all_procs

  # 3) IMPLEMENT action: next frontier ticket gets its own git worktree and a
  #    fresh Freebuff composer in that worktree; blockers are respected.
  id="$D/impl"
  ih="$id/home"
  ic="$id/cfg"
  ip="$id/projects/impl-app"
  iflow="$id/flowhome2"
  ilog="$id/app.log"
  mkdir -p "$ih" "$ic" "$ip" "$iflow"
  git -C "$ip" init -q || { fail "implement git init failed"; return 1; }
  git -C "$ip" symbolic-ref HEAD refs/heads/main
  git -C "$ip" config user.email "e2e@example.test"
  git -C "$ip" config user.name "BuffDeck E2E"
  printf '# Impl app\n' > "$ip/README.md"
  git -C "$ip" add . && git -C "$ip" commit -qm "initial commit" || { fail "implement git commit failed"; return 1; }
  if ! (
    cd "$ip" || exit 1
    export FLOWKIT_HOME="$iflow"
    python3 "$ROOT/flowkit/flow.py" init --install --json --project "$ip" >/dev/null || exit 1
    python3 "$ROOT/flowkit/flow.py" spec new teleprompter --title "Teleprompter" --json --project "$ip" >/dev/null || exit 1
    python3 "$ROOT/flowkit/flow.py" ticket add teleprompter script-scroll --title "Scroll script at reading speed" --json --project "$ip" >/dev/null || exit 1
    python3 "$ROOT/flowkit/flow.py" ticket add teleprompter speed-control --title "Adjust scroll speed live" --blocked-by 01 --json --project "$ip" >/dev/null || exit 1
  ); then
    fail "flow implement seed failed"
    return 1
  fi
  start_sway "$id" "1280x720" || return 1
  seed_login "$ih" "$ic" "alpha"
  write_settings "$ic" "{\"machine_name\":\"FLOW-PC\",\"share_fleet\":false,\"freebuff_ack\":true,\"freebuff_automation_ack\":false,\"last_cwd\":\"$ip\"}"
  launch_app "$ih" "$ic" "$ilog" BUFFDECK_DEV_START=0 BUFFDECK_DEV_NAV=workbench PROJMAP_ROOT="$id/projects" FLOWKIT_HOME="$iflow" BUFFDECK_DEV_WB_FLOW=implement FAKE_FREEBUFF_READY_MS=300 FAKE_FREEBUFF_TURN_LOG="$id/turns.log"
  if ! wait_ctl "$ic" 12; then
    fail "flow implement app did not start: $(head -c 300 "$ilog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! wait_log_grep "$ilog" 25 "[workflow] flow action: step=implement"; then
    fail "flow implement action did not log success: $(tail -c 500 "$ilog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! grep -Eq 'flow action: step=implement .*ticket=teleprompter/01 .*worktree=.*flowhome2/worktrees.*composer_chars=[1-9][0-9]*' "$ilog"; then
    fail "flow implement line is missing ticket/worktree/composer evidence: $(grep -F 'flow action' "$ilog" | tail -1)"
    return 1
  fi
  wt="$(grep -F 'flow action: step=implement' "$ilog" | tail -1 | sed -n 's/.* worktree=\([^ ]*\) .*/\1/p')"
  if [ -z "$wt" ] || [ ! -d "$wt" ]; then
    fail "flow implement worktree dir is missing: ${wt:-none}"
    return 1
  fi
  if ! git -C "$ip" worktree list --porcelain | grep -Fq "branch refs/heads/flow/teleprompter-01"; then
    fail "flow implement did not create the flow/teleprompter-01 worktree: $(git -C "$ip" worktree list 2>&1 | tr '\n' ' ')"
    return 1
  fi
  if ! grep -Fq "**Status:** in-progress" "$ip/docs/tickets/teleprompter/01-script-scroll.md"; then
    fail "flow implement did not set ticket teleprompter/01 to in-progress"
    return 1
  fi
  tries=0
  while [ "$tries" -lt 70 ]; do
    if grep -Fq "Flowkit: Implement" "$ic/drafts.json" 2>/dev/null \
      && grep -Fq "Scroll script at reading speed" "$ic/drafts.json" 2>/dev/null; then
      break
    fi
    sleep 0.15
    tries=$((tries + 1))
  done
  if ! grep -Fq "Flowkit: Implement" "$ic/drafts.json" 2>/dev/null \
    || ! grep -Fq "Scroll script at reading speed" "$ic/drafts.json" 2>/dev/null; then
    fail "flow implement prompt did not reach the chat composer draft: $(head -c 200 "$ic/drafts.json" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! grep -Fq 'prompt_file=' "$ilog" || [ ! -s "$ic/flow-prompts/impl-app-implement.md" ] \
    || ! grep -Fq "Scroll script at reading speed" "$ic/flow-prompts/impl-app-implement.md"; then
    fail "flow implement prompt copy was not saved under flow-prompts"
    return 1
  fi
  if ! grep -Eq 'git diff [0-9a-f]{7,40}\.\.\.HEAD' "$ic/flow-prompts/impl-app-implement.md" \
    || ! grep -Fq 'flowkit/flow.py" ticket set teleprompter/01 --status review' "$ic/flow-prompts/impl-app-implement.md"; then
    fail "flow implement prompt lacks the base-SHA diff or the absolute ticket command"
    return 1
  fi
  if [ -s "$id/turns.log" ]; then
    fail "flow implement sent a prompt to Freebuff without Enter: $(head -c 200 "$id/turns.log" | tr '\n' ' ')"
    return 1
  fi
  if ! take_shot "$id/flow-implement.png" || ! info="$(check_png "$id/flow-implement.png" 8000 1280 720 2>&1)"; then
    fail "flow implement screenshot is not usable: ${info:-grim failed}"
    return 1
  fi
  printf '  %-12s %s\n' "flow-implement" "next frontier ticket got worktree flow/teleprompter-01 + in-progress; prompt in fresh composer ($info)"
  stop_all_procs

  # 4) INIT-only action: docs + skills scaffolded, no Freebuff chat started.
  nd="$D/init"
  nh="$nd/home"
  nc="$nd/cfg"
  np="$nd/projects/init-app"
  nflow="$nd/flowhome"
  nlog="$nd/app.log"
  mkdir -p "$nh" "$nc" "$np"
  start_sway "$nd" "1280x720" || return 1
  seed_login "$nh" "$nc" "alpha"
  write_settings "$nc" "{\"machine_name\":\"FLOW-PC\",\"share_fleet\":false,\"freebuff_ack\":true,\"freebuff_automation_ack\":false,\"last_cwd\":\"$np\"}"
  launch_app "$nh" "$nc" "$nlog" BUFFDECK_DEV_START=0 BUFFDECK_DEV_NAV=workbench PROJMAP_ROOT="$nd/projects" FLOWKIT_HOME="$nflow" BUFFDECK_DEV_WB_FLOW=init FAKE_FREEBUFF_TURN_LOG="$nd/turns.log"
  if ! wait_ctl "$nc" 12; then
    fail "flow init app did not start: $(head -c 300 "$nlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  if ! wait_log_grep "$nlog" 20 "[workflow] flow action: step=init"; then
    fail "flow init action did not log success: $(tail -c 500 "$nlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  for f in GLOSSARY.md docs/CODING_STANDARDS.md .agents/skills/flow-retro/SKILL.md; do
    if [ ! -f "$np/$f" ]; then
      fail "flow init did not create $f"
      return 1
    fi
  done
  if [ -s "$nd/turns.log" ]; then
    fail "flow init started a Freebuff turn"
    return 1
  fi
  if grep -Fq "Flowkit:" "$nc/drafts.json" 2>/dev/null; then
    fail "flow init opened a chat prompt"
    return 1
  fi
  printf '  %-12s %s\n' "flow-init" "docs + skills scaffolded, no Freebuff chat started"
  stop_all_procs

  # 5) WORKBENCH workflow card renders (no hook action).
  wd="$D/strip"
  wh="$wd/home"
  wc="$wd/cfg"
  wp="$wd/projects/strip-app"
  wflow="$wd/flowhome"
  wlog="$wd/app.log"
  mkdir -p "$wh" "$wc" "$wp"
  start_sway "$wd" "1280x1400" || return 1
  seed_login "$wh" "$wc" "alpha"
  write_settings "$wc" "{\"machine_name\":\"FLOW-PC\",\"share_fleet\":false,\"freebuff_ack\":true,\"freebuff_automation_ack\":false,\"last_cwd\":\"$wp\"}"
  launch_app "$wh" "$wc" "$wlog" BUFFDECK_DEV_START=0 BUFFDECK_DEV_NAV=workbench PROJMAP_ROOT="$wd/projects" FLOWKIT_HOME="$wflow" FAKE_FREEBUFF_READY_MS=300
  if ! wait_ctl "$wc" 12; then
    fail "flow strip app did not start: $(head -c 300 "$wlog" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  wait_ui_screen "$wc" workbench 8 || true
  if ! take_shot "$wd/flow-strip.png" || ! info="$(check_png "$wd/flow-strip.png" 8000 1280 1400 2>&1)"; then
    fail "flow strip screenshot is not usable: ${info:-grim failed}"
    return 1
  fi
  printf '  %-12s %s\n' "flow-strip" "WORKBENCH workflow card renders ($info)"
  stop_all_procs

  # 6) buffdeck-msg flow works with BuffDeck closed; --json errors stay JSON
  #    on stdout.
  cd1="$D/cli"
  ch="$cd1/home"
  cc="$cd1/cfg"
  cp="$cd1/proj"
  cflow="$cd1/flowhome"
  mkdir -p "$ch" "$cc" "$cp" "$cflow"
  out="$(cd "$cp" && env HOME="$ch" BUFFDECK_HOME="$cc" FLOWKIT_HOME="$cflow" "$BIN" msg flow init --install --json --project "$cp" 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s' "$out" | grep -Fq '"ok": true'; then
    fail "buffdeck-msg flow init failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  out="$(cd "$cp" && env HOME="$ch" BUFFDECK_HOME="$cc" FLOWKIT_HOME="$cflow" "$BIN" msg flow status --json 2>&1)"
  rc=$?
  if [ "$rc" -ne 0 ] || ! printf '%s' "$out" | grep -Fq '"ok": true'; then
    fail "buffdeck-msg flow status failed (exit $rc): $(printf '%s' "$out" | head -c 300)"
    return 1
  fi
  errout="$cd1/err.out"
  (cd "$cp" && env HOME="$ch" BUFFDECK_HOME="$cc" FLOWKIT_HOME="$cflow" "$BIN" msg flow prompt spec --json >"$errout" 2>"$cd1/err.err")
  rc=$?
  if [ "$rc" -ne 1 ] || ! grep -Fq '"ok": false' "$errout" || [ -s "$cd1/err.err" ]; then
    fail "buffdeck-msg flow --json error did not stay JSON on stdout (exit $rc): $(head -c 300 "$errout" 2>/dev/null | tr '\n' ' ') / $(head -c 200 "$cd1/err.err" 2>/dev/null | tr '\n' ' ')"
    return 1
  fi
  out="$(cd "$cp" && env HOME="$ch" BUFFDECK_HOME="$cc" FLOWKIT_HOME="$cflow" "$BIN" msg flow --help 2>&1)"
  case "$out" in
    *"usage: flow.py"*) ;;
    *)
      fail "buffdeck-msg flow --help did not print the kit usage: $(printf '%s' "$out" | head -c 200)"
      return 1
      ;;
  esac
  printf '  %-12s %s\n' "flow-cli" "buffdeck-msg flow init/status/--json error/help work with BuffDeck closed"
  return 0
}

# ------------------------------------------------------------------ main

SUITE="${1:-all}"
case "$SUITE" in
  tabs|open-folder|chats|brain|queue|login|new-project|project-tools|ui|narrow|tiny|threads|restart|lan|lifecycle|autonomy|autonomy-mode|autopilot|build|code|link|coord|claims|desktop|clicks|scale|studio|phone|providers|workbench|freecode|flow|all) ;;
  -h|--help|help)
    sed -n '2,70p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
    exit 0
    ;;
  *)
    echo "e2e: unknown suite '$SUITE' (use tabs|open-folder|chats|brain|queue|login|new-project|project-tools|ui|narrow|tiny|threads|restart|lan|lifecycle|autonomy|autonomy-mode|autopilot|build|code|link|coord|claims|desktop|clicks|scale|studio|phone|providers|workbench|freecode|flow|all)" >&2
    exit 2
    ;;
esac

ensure_binary

run_suite() {
  local name="$1"
  SUITE_REASON="$WORK/$name.reason"
  : > "$SUITE_REASON"
  local t0 t1 dt fn="suite_${name//-/_}"
  t0=$(now_ms)
  if "$fn"; then
    t1=$(now_ms); dt=$((t1 - t0))
    printf 'PASS %-8s %d.%ds\n' "$name" $((dt / 1000)) $(((dt % 1000) / 100))
    PASS_COUNT=$((PASS_COUNT + 1))
  else
    t1=$(now_ms); dt=$((t1 - t0))
    local reason
    reason="$(cat "$SUITE_REASON" 2>/dev/null)"
    printf 'FAIL %-8s %d.%ds%s\n' "$name" $((dt / 1000)) $(((dt % 1000) / 100)) "${reason:+: $reason}"
    FAIL_COUNT=$((FAIL_COUNT + 1))
  fi
  stop_all_procs
}

T_START=$(now_ms)
if [ "$SUITE" = "all" ]; then
  for s in tabs open-folder chats brain queue login new-project project-tools ui narrow tiny threads restart lan lifecycle autonomy autonomy-mode autopilot build code link coord claims desktop clicks scale studio phone providers workbench freecode flow; do
    run_suite "$s"
  done
else
  run_suite "$SUITE"
fi
TOTAL_MS=$(( $(now_ms) - T_START ))

echo
if [ "$FAIL_COUNT" -eq 0 ]; then
  if [ "$SUITE" = "all" ]; then
    echo "e2e: all $PASS_COUNT suites passed in $((TOTAL_MS / 1000)).$(((TOTAL_MS % 1000) / 100))s"
  else
    echo "e2e: $SUITE passed in $((TOTAL_MS / 1000)).$(((TOTAL_MS % 1000) / 100))s"
  fi
  exit 0
else
  echo "e2e: $FAIL_COUNT suite(s) failed, $PASS_COUNT passed (${TOTAL_MS}ms)"
  exit 1
fi
