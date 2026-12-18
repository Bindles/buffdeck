#!/usr/bin/env bash
# Freebuff Desktop pane beside BuffDeck (Unified Desk default layout).
# Usage: scripts/buffdeck-desktop.sh [status|show|stash|toggle] [--json]
# Uses $BUFFDECK_BIN when set, then the repo debug/release binary, then `buffdeck` on PATH.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if [ -n "${BUFFDECK_BIN:-}" ] && [ -x "$BUFFDECK_BIN" ]; then
  BIN="$BUFFDECK_BIN"
elif [ -x "$ROOT/target/debug/buffdeck" ]; then
  BIN="$ROOT/target/debug/buffdeck"
elif [ -x "$ROOT/target/release/buffdeck" ]; then
  BIN="$ROOT/target/release/buffdeck"
elif command -v buffdeck >/dev/null 2>&1; then
  BIN="$(command -v buffdeck)"
else
  echo "buffdeck-desktop: buffdeck binary not found (build it with: cargo build)" >&2
  exit 127
fi

exec "$BIN" --desktop-pane "$@"
