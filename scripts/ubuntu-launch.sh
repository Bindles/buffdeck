#!/usr/bin/env bash
# Build the current checkout without putting Linux artifacts in OneDrive.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -f "$HOME/.cargo/env" ]]; then source "$HOME/.cargo/env"; fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/buffdeck-target}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-8}"
export PROJMAP_ROOT="${PROJMAP_ROOT:-$(dirname "$PWD")}"
export BUFFDECK_DEV_NAV=workbench
cargo build --quiet --locked --bin buffdeck
exec "$CARGO_TARGET_DIR/debug/buffdeck" "$@"
