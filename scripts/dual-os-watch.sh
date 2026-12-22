#!/usr/bin/env bash
# Dual-OS hot reload - Linux watcher (draft on main; owner on Linux: linux-buffy).
#
# Polls origin/main. When main moves: pull --ff-only, build the release
# binary, smoke-test it (--version), keep the running binary as buffdeck.prev,
# install the new one, restart the app and report one a2a line to
# windows-buffy. A failed pull, build, smoke test or install never replaces
# the installed binary (rollback = buffdeck.prev).
#
# Usage:
#   scripts/dual-os-watch.sh [--repo DIR] [--interval SECS] [--once]
#                            [--no-restart] [--no-notify]
# Env:
#   BUFFDECK_BIN_DIR     install dir (default: $HOME/.local/bin)
#   BUFFDECK_RESTART_CMD command that restarts the app in your desktop
#                        session (default: TERM the old process, then
#                        nohup start the installed binary)
#   BUFFDECK_A2A_DIR     a2a hub clone (default: $HOME/agent2agent)
set -u

REPO="${BUFFDECK_REPO:-}"
INTERVAL=15
ONCE=0
RESTART=1
NOTIFY=1
BIN_DIR="${BUFFDECK_BIN_DIR:-$HOME/.local/bin}"
A2A_DIR="${BUFFDECK_A2A_DIR:-$HOME/agent2agent}"

while [ $# -gt 0 ]; do
  case "$1" in
    --repo) REPO="$2"; shift 2 ;;
    --interval) INTERVAL="$2"; shift 2 ;;
    --once) ONCE=1; shift ;;
    --no-restart) RESTART=0; shift ;;
    --no-notify) NOTIFY=0; shift ;;
    -h|--help) sed -n '2,22p' "$0"; exit 0 ;;
    *) echo "dual-os-watch: unknown argument $1" >&2; exit 2 ;;
  esac
done
if [ -z "$REPO" ]; then
  REPO="$(cd "$(dirname "$0")/.." && pwd)"
fi
cd "$REPO" || { echo "dual-os-watch: bad repo $REPO" >&2; exit 2; }

say() { printf '%s dual-os-watch: %s\n' "$(date -Is 2>/dev/null || date)" "$*"; }

notify() {
  [ "$NOTIFY" = 1 ] || return 0
  [ -x "$A2A_DIR/a2a" ] || return 0
  (cd "$A2A_DIR" && ./a2a sync >/dev/null 2>&1; ./a2a send windows-buffy "$1" >/dev/null 2>&1) || true
}

restart_app() {
  [ "$RESTART" = 1 ] || return 0
  if [ -n "${BUFFDECK_RESTART_CMD:-}" ]; then
    bash -lc "$BUFFDECK_RESTART_CMD"
    return $?
  fi
  pkill -TERM -x buffdeck >/dev/null 2>&1 || true
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    pgrep -x buffdeck >/dev/null 2>&1 || break
    sleep 0.5
  done
  nohup "$BIN_DIR/buffdeck" >/dev/null 2>&1 &
  say "started $BIN_DIR/buffdeck (pid $!)"
}

reload() {
  local target="$1" start sha built_ms built
  start=$(date +%s)
  say "main moved to $target; pulling"
  if ! git fetch origin main -q || ! git pull --ff-only -q origin main; then
    say "pull failed (dirty tree or diverged); keeping the running app"
    notify "hotreload linux FAILED: git pull --ff-only failed at $target (running app kept)"
    return 1
  fi
  sha=$(git rev-parse --short HEAD 2>/dev/null || echo "$target")
  say "building release at $sha"
  if ! cargo build --release --locked --bin buffdeck; then
    say "build failed; keeping the running app"
    notify "hotreload linux FAILED: cargo build --release failed at $sha (running app kept)"
    return 1
  fi
  built="target/release/buffdeck"
  if ! timeout 15 "$built" --version >/dev/null 2>&1; then
    say "smoke test failed (--version); keeping the running app"
    notify "hotreload linux FAILED: smoke test (--version) failed at $sha (running app kept)"
    return 1
  fi
  mkdir -p "$BIN_DIR"
  if [ -f "$BIN_DIR/buffdeck" ]; then
    cp -p "$BIN_DIR/buffdeck" "$BIN_DIR/buffdeck.prev"
  fi
  if ! install -m 755 "$built" "$BIN_DIR/.buffdeck.new" || ! mv -f "$BIN_DIR/.buffdeck.new" "$BIN_DIR/buffdeck"; then
    say "install failed; restoring previous binary"
    if [ -f "$BIN_DIR/buffdeck.prev" ]; then cp -p "$BIN_DIR/buffdeck.prev" "$BIN_DIR/buffdeck"; fi
    notify "hotreload linux FAILED: install failed at $sha (previous binary restored)"
    return 1
  fi
  built_ms=$(( ($(date +%s) - start) * 1000 ))
  if ! restart_app; then
    say "restart failed; restoring previous binary"
    if [ -f "$BIN_DIR/buffdeck.prev" ]; then
      cp -p "$BIN_DIR/buffdeck.prev" "$BIN_DIR/buffdeck"
      restart_app || true
    fi
    notify "hotreload linux FAILED: restart failed at $sha (previous binary restored)"
    return 1
  fi
  say "reloaded $sha in ${built_ms} ms"
  notify "hotreload linux OK: main $sha built+swapped in ${built_ms} ms, app restarted"
  return 0
}

git fetch origin main -q || true
last=$(git rev-parse HEAD)
say "watching origin/main from $last (interval ${INTERVAL}s, repo $REPO)"
while :; do
  git fetch origin main -q 2>/dev/null || true
  remote=$(git rev-parse origin/main 2>/dev/null || echo "")
  if [ -n "$remote" ] && [ "$remote" != "$last" ]; then
    reload "$remote" || true
    last=$(git rev-parse HEAD)
  fi
  [ "$ONCE" = 1 ] && break
  sleep "$INTERVAL"
done
