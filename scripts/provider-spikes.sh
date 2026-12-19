#!/usr/bin/env bash
# WB8b provider-spike harness.
#
# Local, read-only check of provider CLI availability and `--version` output.
# The harness never installs tools, signs in, reads the real user home, sends
# prompts, or makes network calls itself. Installed CLIs run with a cleared
# environment and fresh temp homes, but `--version` is not sandboxed. Live
# login, quota, terms, pricing, and PTY host-rule checks must still be done by
# hand in temporary homes.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
DATE="$(date +%Y-%m-%d)"
OUT=""
FORCE=0

usage() {
  cat <<'EOF'
Usage: scripts/provider-spikes.sh [--out FILE] [--date YYYY-MM-DD] [--force]

Writes a dated markdown report of local provider CLI availability and
`--version` output using fresh temporary homes and a cleared environment.
The harness never installs, signs in, sends prompts, reads real credentials,
or makes network calls itself; the CLI's own `--version` is not sandboxed.

Options:
  --out FILE          Report path (default: docs/spikes/<date>-provider-spikes.md)
  --date YYYY-MM-DD   Report date (default: today)
  --force             Overwrite an existing report
  -h, --help          Show this help
EOF
}

die() {
  printf 'provider-spikes: %s\n' "$*" >&2
  exit 1
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --out)
      [ "$#" -ge 2 ] || die "--out needs a file path"
      OUT="$2"
      shift 2
      ;;
    --date)
      [ "$#" -ge 2 ] || die "--date needs YYYY-MM-DD"
      DATE="$2"
      shift 2
      ;;
    --force)
      FORCE=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      usage >&2
      die "unknown option: $1"
      ;;
  esac
done

case "$DATE" in
  [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]) ;;
  *) die "--date must be YYYY-MM-DD (got '$DATE')" ;;
esac
if parsed="$(date -d "$DATE" +%Y-%m-%d 2>/dev/null)"; then
  [ "$parsed" = "$DATE" ] || die "--date is not a real calendar day: $DATE"
else
  die "--date is not a valid date: $DATE"
fi

if [ -z "$OUT" ]; then
  OUT="$REPO_ROOT/docs/spikes/$DATE-provider-spikes.md"
fi
if [ -d "$OUT" ]; then
  die "--out is a directory: $OUT"
fi
if [ -e "$OUT" ] && [ "$FORCE" -ne 1 ]; then
  die "report already exists: $OUT (use --force to overwrite)"
fi
OUT_DIR="$(dirname "$OUT")"
mkdir -p "$OUT_DIR"
OUT_ABS="$(cd "$OUT_DIR" && pwd)/$(basename "$OUT")"

if command -v timeout >/dev/null 2>&1; then
  TIMEOUT_BIN="$(command -v timeout)"
else
  die "timeout command is required (GNU coreutils)"
fi

# Provider rows: display name | candidate binaries (space separated) | role/notes.
PROVIDERS=(
  "OpenCode|opencode|Official CLI; free models are promotional (verify third-party host rules or use BYOK/local)."
  "Kilo Code|kilo kilocode|Kilo Auto Free routes some free models; free routes may log data."
  "Antigravity CLI|antigravity antigravity-cli agy|Quota is unpublished; verify login and terms before relying on it."
  "Junie Lite (GPT-6 Luna)|junie|Junie Lite offer availability can change; interactive TUI only."
  "Hermes ACP|hermes|Trial disabled by default; must prove Hermes can drive 'opencode acp' or 'kilo acp'."
  "Freebuff CLI|freebuff|Human-started CLI only; 1 CLI + 1 Desktop hard cap and fair-use acknowledgement."
)

ROWS_FILE="$(mktemp)"
TMP_ROOTS=()
cleanup() {
  rm -f "$ROWS_FILE" "${REPORT_TMP:-}" 2>/dev/null || true
  local d
  for d in "${TMP_ROOTS[@]:-}"; do
    [ -n "$d" ] && rm -rf "$d"
  done
}
trap cleanup EXIT

# First executable path for a command name, without running it.
find_path() {
  local name="$1" found
  if found="$(command -v -- "$name" 2>/dev/null)" && [ -n "$found" ] && [ -x "$found" ]; then
    printf '%s\n' "$found"
    return 0
  fi
  return 1
}

# Remove common ANSI escape sequences and non-printing control bytes.
clean_output() {
  sed -E 's/\x1B\[[0-9;?]*[A-Za-z]//g' | tr -d '\000-\010\013\014\016-\037\177'
}

# Keep table cells one-line, bounded, and safe for markdown tables/code.
md_cell() {
  local s
  s="$(printf '%s' "$1" | clean_output | tr '\r\n\t' '   ' | sed 's/|/\\|/g; s/`/'"'"'/g')"
  if [ "${#s}" -gt 360 ]; then
    s="${s:0:357}..."
  fi
  printf '%s' "$s"
}

# Extract up to 8 non-empty lines from captured output, bounded.
excerpt() {
  local file="$1"
  clean_output < "$file" | sed '/^[[:space:]]*$/d' | head -n 8 | cut -c1-240
}

report_rows() {
  local spec name candidates notes bin path rc out root run_dir out_file
  local installed_text path_text version_text status_text detail
  for spec in "${PROVIDERS[@]}"; do
    IFS='|' read -r name candidates notes <<< "$spec"
    path=""
    for bin in $candidates; do
      if path="$(find_path "$bin")"; then
        break
      fi
      path=""
    done
    if [ -z "$path" ]; then
      printf '| %s | `%s` | no | not installed - live verification blocked | NOT RUN (CLI missing) | %s |\n' \
        "$name" "$candidates" "$(md_cell "$notes")" >> "$ROWS_FILE"
      continue
    fi
    root="$(mktemp -d "${TMPDIR:-/tmp}/bd-provider-spike.XXXXXX")"
    TMP_ROOTS+=("$root")
    mkdir -p "$root/home" "$root/config" "$root/cache" "$root/data"
    out_file="$root/version.out"
    rc=0
    timeout 10s env -i \
      PATH="$PATH" \
      LANG="${LANG:-C.UTF-8}" \
      TERM=dumb \
      HOME="$root/home" \
      XDG_CONFIG_HOME="$root/config" \
      XDG_CACHE_HOME="$root/cache" \
      XDG_DATA_HOME="$root/data" \
      TMPDIR="$root" \
      "$path" --version </dev/null >"$out_file" 2>&1 || rc=$?
    out="$(excerpt "$out_file" | tr '\n' ' ' | sed 's/[[:space:]]\+/ /g; s/^ //; s/ $//')"
    if [ "$rc" -eq 124 ]; then
      version_text="--version timed out after 10s"
    elif [ "$rc" -ne 0 ]; then
      if [ -n "$out" ]; then
        version_text="exit $rc: $out"
      else
        version_text="exit $rc with no output"
      fi
    elif [ -n "$out" ]; then
      version_text="$out"
    else
      version_text="--version exited 0 with no output"
    fi
    printf '| %s | `%s` | yes | `%s` - %s | NOT RUN (harness ran --version only) | %s |\n' \
      "$name" "$candidates" "$(md_cell "$path")" "$(md_cell "$version_text")" "$(md_cell "$notes")" >> "$ROWS_FILE"
  done
}

report_rows

HOST_KERNEL="$(uname -srm 2>/dev/null || printf 'unknown')"
PATH_COUNT="$(printf '%s' "${PATH:-}" | tr ':' '\n' | grep -c . || true)"
REPORT_TMP="$(mktemp "$OUT_DIR/.provider-spikes.XXXXXX")"
{
  cat <<EOF
# Provider spikes — $DATE

Generated by \`scripts/provider-spikes.sh\` on $HOST_KERNEL.

## Scope and honesty

This harness checks **local binary availability and \`--version\` output only**.
It does **not** install tools, sign in, read real user-home files or
credentials, send prompts, make network calls itself, or verify live quotas,
limits, terms, pricing, logging, or third-party PTY host rules. Every "live
verification" status below is therefore **NOT RUN** unless a human does the
manual steps separately.

- PATH searched: Linux/WSL PATH (${PATH_COUNT} entries). Windows-host
  executables were not inspected; run the script inside the environment where
  the provider CLI will actually launch.
- Each installed CLI was run as \`timeout 10s env -i PATH=<current PATH>
  LANG=<current LANG> TERM=dumb HOME=<fresh-temp> XDG_CONFIG_HOME=<fresh-temp>
  XDG_CACHE_HOME=<fresh-temp> XDG_DATA_HOME=<fresh-temp> TMPDIR=<fresh-temp>
  <path> --version </dev/null\`, then the temporary directory was removed.
  \`--version\` is not sandboxed: the CLI can still read system files or make
  its own network calls.
- Absent CLIs are not failures: the report still exits 0.

## Results

| Provider | Candidate binary(s) | Installed | Path / observed output | Live login / quota / terms | Notes |
| --- | --- | --- | --- | --- | --- |
EOF
  cat "$ROWS_FILE"
  cat <<'EOF'

## Local / BYOK slot

The Local/BYOK slot uses a user-configured command (for example
`ollama run llama3.2`) and stores no keys. It has no fixed binary name, so it
is not probed here; verify it manually with its own command.

## Manual live verification steps (not run by this harness)

Run these only in temporary homes and never copy credentials into the repo.
Do not enable Hermes ACP or unattended provider work until the matching spike
passes.

- **OpenCode:** install the official CLI and put `opencode` on PATH; in a
  temporary home run `opencode --version`, sign in by hand, check the current
  free-model roster, and verify third-party PTY host rules (or use BYOK/local).
- **Kilo Code:** install `kilo` or `kilocode` on PATH; in a temporary home run
  `kilo --version`, sign in by hand, and confirm Kilo Auto Free routes, data
  logging, and current quotas/terms.
- **Antigravity CLI:** install `antigravity`, `antigravity-cli`, or `agy` on
  PATH; in a temporary home confirm login, unpublished quota behavior, and
  terms before relying on it.
- **Junie Lite (GPT-6 Luna):** install `junie` on PATH; in a temporary home
  confirm the current Junie Lite / GPT-6 Luna offer and interactive TUI rules.
- **Hermes ACP:** install `hermes` on PATH; prove it can drive `opencode acp`
  or `kilo acp` before enabling the trial; keep trial off by default.
- **Freebuff CLI:** install `freebuff` on PATH; keep human-started usage, the
  fair-use acknowledgement, and the 1 CLI + 1 Desktop cap.

### Hosted Studio pricing/logging check

The ignored live review test makes public hosted inference calls. Run it only
with a temporary `BUFFDECK_HOME` (the test asserts that home is under the temp
directory and has no `studio.sqlite3`):

```sh
tmp="$(mktemp -d)"
BUFFDECK_HOME="$tmp" cargo test studio::tests::live_review -- --ignored --nocapture
rm -rf "$tmp"
```

Re-verify current endpoint pricing, model identity, and data-logging terms
separately; the test checks a live reply, not provider pricing pages.
EOF
} > "$REPORT_TMP"
mv "$REPORT_TMP" "$OUT_ABS"
REPORT_TMP=""

printf 'wrote %s\n' "$OUT_ABS"
printf 'note: binary/version check only; live login, quotas, terms, pricing, and logging were NOT verified.\n'
