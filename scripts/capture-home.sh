#!/usr/bin/env bash
# Capture ONE with a synthetic ledger on a disposable headless compositor.
set -euo pipefail
bin=$(realpath "${1:?pass the Linux debug binary}")
out=$(realpath -m "${2:?pass an output directory}")
mkdir -p "$out"
d=$(mktemp -d)
app=
compositor=
cleanup() {
  if [[ -n "$app" ]]; then kill "$app" 2>/dev/null || true; wait "$app" 2>/dev/null || true; fi
  if [[ -n "$compositor" ]]; then kill "$compositor" 2>/dev/null || true; wait "$compositor" 2>/dev/null || true; fi
  rm -rf -- "$d"
}
trap cleanup EXIT
mkdir -p "$d"/{home,config,run,flock/home/jobs,desk}
chmod 700 "$d/run"
printf 'output * resolution 1440x900\ndefault_border none\n' > "$d/sway.conf"
export XDG_RUNTIME_DIR="$d/run"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman sway -c "$d/sway.conf" > "$d/sway.log" 2>&1 &
compositor=$!
for _ in {1..120}; do
  for file in "$d"/run/wayland-*; do
    if [[ -S "$file" ]]; then export WAYLAND_DISPLAY=${file##*/}; break 2; fi
  done
  sleep .05
done
export SWAYSOCK=$(find "$d/run" -name 'sway-ipc*' -type s -print -quit)
[[ -S "$SWAYSOCK" ]] || { cat "$d/sway.log"; exit 1; }
now=$(date -u +%FT%TZ)
printf 'garden-search | studio | done | sample | %s | attempt=1\ngarden-index | laptop | blocked | sample | %s | attempt=2\n' "$now" "$now" > "$d/flock/home/jobs/ledger.md"
env -i HOME="$d/home" PATH="$PATH" LANG=C.UTF-8 USER=sample XDG_RUNTIME_DIR="$d/run" WAYLAND_DISPLAY="$WAYLAND_DISPLAY" \
  BUFFDECK_MACHINE_NAME=studio BUFFDECK_MACHINE_ID=demo-studio BUFFDECK_HOME="$d/config" BUFFDECK_FLOCK_DIR="$d/flock" BUFFDECK_DESKTOP_HOME="$d/desk" \
  BUFFDECK_CLI_BIN=/bin/false BUFFDECK_NO_DISCOVERY=1 "$bin" > "$d/app.log" 2>&1 &
app=$!
for _ in {1..120}; do
  kill -0 "$app" || { tail -30 "$d/app.log"; exit 1; }
  [[ -s "$d/config/review-history.sqlite3" ]] && break
  sleep .25
done
python3 - "$d/config/review-history.sqlite3" <<'PY'
import sqlite3, sys
with sqlite3.connect(sys.argv[1]) as db:
    rows = db.execute("SELECT kind FROM events ORDER BY kind").fetchall()
    assert rows == [('blocked',), ('reported',)], rows
PY
[[ ! -e "$d/config/phone.env" ]]
sleep 3
for size in 1440x900 1280x720 1024x640 404x720; do
  swaymsg "output HEADLESS-1 resolution $size" >/dev/null
  sleep 1
  grim -o HEADLESS-1 "$out/home-$size.png"
  [[ $(stat -c %s "$out/home-$size.png") -gt 8000 ]]
done
