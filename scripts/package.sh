#!/usr/bin/env bash
# BuffDeck release packaging: builds local archives without signing, uploading,
# or publishing anything. Outputs go to --out (default: dist).
#
#   Linux:   buffdeck-<version>-x86_64-linux.tar.gz (+ .sha256)
#            optional buffdeck_<version>_amd64.deb with --deb (needs dpkg-deb)
#   Windows: buffdeck-<version>-x86_64-windows.zip (+ .sha256) when a Windows
#            binary is passed with --windows-binary or --windows-only
set -euo pipefail

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

usage() {
    cat <<'EOF'
Usage: scripts/package.sh [options]

Build local BuffDeck packages. Nothing is signed, uploaded, or published.

Options:
  --version X.Y.Z        Version string (default: read from Cargo.toml).
  --out DIR              Output directory (default: dist).
  --linux-binary PATH    Linux binary (default: target/release/buffdeck).
  --windows-binary PATH  Windows .exe to put in the Windows zip.
  --deb                  Also build a .deb (needs dpkg-deb; skipped if missing).
  --linux-only           Build only Linux outputs.
  --windows-only         Build only the Windows zip (needs --windows-binary).
  -h, --help             Show this help and exit.

Linux output:
  buffdeck-<version>-x86_64-linux.tar.gz and .sha256
  buffdeck_<version>_amd64.deb (with --deb)

Windows output:
  buffdeck-<version>-x86_64-windows.zip and .sha256

The Linux archive holds buffdeck, the buffdeck-msg wrapper, install.sh,
buffdeck.desktop, buffdeck.svg, README.md, LICENSE and docs/PACKAGING.md.
The Windows zip holds buffdeck.exe, buffdeck-msg.cmd, install-windows.ps1,
README.md, PACKAGING.md, INSTALL-WINDOWS.txt and LICENSE when present.
No binary is downloaded and no secret is read.

Examples:
  scripts/package.sh --linux-binary target/release/buffdeck --out dist
  scripts/package.sh --linux-binary target/release/buffdeck --deb --out dist
  scripts/package.sh --windows-only --windows-binary target/release/buffdeck.exe --out dist
EOF
}

die() {
    echo "package.sh: $*" >&2
    exit 1
}

info() {
    echo "package.sh: $*"
}

# First available Python (used only for zip fallback, listing, and sha256).
PY=""
for p in python3 python; do
    if command -v "$p" >/dev/null 2>&1; then
        PY=$p
        break
    fi
done

VERSION=""
OUT="dist"
LINUX_BIN="$ROOT/target/release/buffdeck"
WIN_BIN=""
WANT_LINUX=""
WANT_WINDOWS=""
WANT_DEB=0

while [ $# -gt 0 ]; do
    case "$1" in
        --version)
            [ $# -ge 2 ] && [ -n "$2" ] || die "--version needs a value"
            VERSION=$2
            shift 2
            ;;
        --version=*)
            VERSION=${1#*=}
            [ -n "$VERSION" ] || die "--version must not be empty"
            shift
            ;;
        --out)
            [ $# -ge 2 ] && [ -n "$2" ] || die "--out needs a directory"
            OUT=$2
            shift 2
            ;;
        --out=*)
            OUT=${1#*=}
            [ -n "$OUT" ] || die "--out must not be empty"
            shift
            ;;
        --linux-binary)
            [ $# -ge 2 ] && [ -n "$2" ] || die "--linux-binary needs a path"
            LINUX_BIN=$2
            shift 2
            ;;
        --linux-binary=*)
            LINUX_BIN=${1#*=}
            shift
            ;;
        --windows-binary)
            [ $# -ge 2 ] && [ -n "$2" ] || die "--windows-binary needs a path"
            WIN_BIN=$2
            WANT_WINDOWS=1
            shift 2
            ;;
        --windows-binary=*)
            WIN_BIN=${1#*=}
            WANT_WINDOWS=1
            shift
            ;;
        --deb)
            WANT_DEB=1
            shift
            ;;
        --linux-only)
            WANT_LINUX=1
            WANT_WINDOWS=0
            shift
            ;;
        --windows-only)
            WANT_LINUX=0
            WANT_WINDOWS=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "unknown option: $1 (try --help)"
            ;;
    esac
done

if [ -z "$VERSION" ]; then
    VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" 2>/dev/null | head -n 1)
fi
[ -n "$VERSION" ] || die "could not read the version from Cargo.toml; pass --version X.Y.Z"
case "$VERSION" in
    *[!A-Za-z0-9.+~:-]*) die "version has unsupported characters: $VERSION" ;;
esac

# Defaults for the build switches.
if [ -z "$WANT_LINUX" ]; then
    WANT_LINUX=1
fi
if [ -z "$WANT_WINDOWS" ]; then
    if [ -n "$WIN_BIN" ]; then
        WANT_WINDOWS=1
    else
        WANT_WINDOWS=0
    fi
fi
if [ "$WANT_WINDOWS" = 1 ] && [ -z "$WIN_BIN" ]; then
    die "--windows-only needs --windows-binary PATH"
fi
if [ "$WANT_LINUX" = 0 ] && [ "$WANT_DEB" = 1 ]; then
    die "--deb needs a Linux archive (drop --windows-only)"
fi
if [ "$WANT_LINUX" = 0 ] && [ "$WANT_WINDOWS" = 0 ]; then
    die "nothing to build"
fi

# Resolve output dir to an absolute path so subshells write to the same place.
mkdir -p "$OUT" || die "cannot create output directory: $OUT"
OUT=$(CDPATH= cd -- "$OUT" && pwd)

TMP=$(mktemp -d 2>/dev/null || mktemp -d -t buffdeck-package)
cleanup() {
    rm -rf "$TMP"
}
trap cleanup EXIT

sha256_to_file() {
    # sha256_to_file FILE > FILE.sha256  (sha256sum-compatible two-space form)
    local file=$1 name
    name=$(basename -- "$file")
    if command -v sha256sum >/dev/null 2>&1; then
        (cd "$(dirname -- "$file")" && sha256sum "$name")
    elif command -v shasum >/dev/null 2>&1; then
        (cd "$(dirname -- "$file")" && shasum -a 256 "$name")
    elif [ -n "$PY" ]; then
        "$PY" - "$file" "$name" <<'PY'
import hashlib, sys
h = hashlib.sha256()
with open(sys.argv[1], "rb") as f:
    for chunk in iter(lambda: f.read(1 << 20), b""):
        h.update(chunk)
print(f"{h.hexdigest()}  {sys.argv[2]}")
PY
    else
        die "no sha256 tool found (need sha256sum, shasum, or python)"
    fi
}

write_msg_wrapper() {
    # Same wrapper that install.sh writes; it lives next to buffdeck.
    cat > "$1" <<'EOF'
#!/bin/sh
# BuffDeck agent message helper (packaged by BuffDeck).
# Finds buffdeck in this order: BUFFDECK_BIN, PATH, next to this script.
if [ -n "${BUFFDECK_BIN:-}" ] && [ -x "$BUFFDECK_BIN" ]; then
    exec "$BUFFDECK_BIN" msg "$@"
fi
if command -v buffdeck >/dev/null 2>&1; then
    exec buffdeck msg "$@"
fi
self=$(command -v "$0" 2>/dev/null || true)
[ -n "$self" ] || self=$0
self_dir=$(CDPATH= cd -- "$(dirname -- "$self")" 2>/dev/null && pwd) || self_dir=
if [ -n "$self_dir" ] && [ -x "$self_dir/buffdeck" ]; then
    exec "$self_dir/buffdeck" msg "$@"
fi
echo "buffdeck-msg: buffdeck not found; set BUFFDECK_BIN or put buffdeck on PATH" >&2
exit 127
EOF
    chmod 0755 "$1"
}

copy_if_present() {
    # copy_if_present SRC DEST MODE
    if [ -f "$1" ]; then
        mkdir -p "$(dirname -- "$2")"
        cp "$1" "$2"
        chmod "$3" "$2"
        return 0
    fi
    return 1
}

print_report_heading() {
    echo
    echo "Packaged BuffDeck $VERSION:"
}

# --- Linux archive -----------------------------------------------------------
LINUX_ARCHIVE=""
if [ "$WANT_LINUX" = 1 ]; then
    [ -f "$LINUX_BIN" ] || die "Linux binary not found: $LINUX_BIN (build it with 'cargo build --release' or pass --linux-binary PATH)"
    [ -s "$LINUX_BIN" ] || die "Linux binary is empty: $LINUX_BIN"
    for need in scripts/install.sh packaging/buffdeck.desktop packaging/buffdeck.svg README.md; do
        [ -f "$ROOT/$need" ] || die "missing required file: $need"
    done

    name="buffdeck-${VERSION}-x86_64-linux"
    stage="$TMP/$name"
    mkdir -p "$stage/docs"
    cp "$LINUX_BIN" "$stage/buffdeck"
    chmod 0755 "$stage/buffdeck"
    write_msg_wrapper "$stage/buffdeck-msg"
    cp "$ROOT/scripts/install.sh" "$stage/install.sh"
    chmod 0755 "$stage/install.sh"
    cp "$ROOT/packaging/buffdeck.desktop" "$stage/buffdeck.desktop"
    cp "$ROOT/packaging/buffdeck.svg" "$stage/buffdeck.svg"
    cp "$ROOT/README.md" "$stage/README.md"
    chmod 0644 "$stage/buffdeck.desktop" "$stage/buffdeck.svg" "$stage/README.md"
    copy_if_present "$ROOT/LICENSE" "$stage/LICENSE" 0644 || true
    copy_if_present "$ROOT/docs/PACKAGING.md" "$stage/docs/PACKAGING.md" 0644 || true

    LINUX_ARCHIVE="$OUT/$name.tar.gz"
    rm -f "$LINUX_ARCHIVE"
    tar -C "$TMP" -czf "$LINUX_ARCHIVE" "$name"
    sha256_to_file "$LINUX_ARCHIVE" > "$LINUX_ARCHIVE.sha256"
fi

# --- Optional .deb -----------------------------------------------------------
DEB_FILE=""
if [ "$WANT_DEB" = 1 ]; then
    if ! command -v dpkg-deb >/dev/null 2>&1; then
        info "dpkg-deb not found; skipping the .deb package (the Linux archive is still ready)"
    else
        debroot="$TMP/deb/buffdeck_${VERSION}_amd64"
        mkdir -p "$debroot/DEBIAN" \
            "$debroot/usr/bin" \
            "$debroot/usr/share/applications" \
            "$debroot/usr/share/icons/hicolor/scalable/apps" \
            "$debroot/usr/share/doc/buffdeck"
        cat > "$debroot/DEBIAN/control" <<EOF
Package: buffdeck
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: amd64
Maintainer: BuffDeck maintainers <noreply@example.invalid>
Description: Native control deck for Freebuff CLI sessions and LAN fleets
 BuffDeck is a dark-neon workbench for Freebuff CLI tabs, provider slots,
 and local multi-PC fleets. It installs the buffdeck binary and the
 buffdeck-msg helper wrapper. No services or logins are changed on install.
EOF
        cp "$LINUX_BIN" "$debroot/usr/bin/buffdeck"
        chmod 0755 "$debroot/usr/bin/buffdeck"
        write_msg_wrapper "$debroot/usr/bin/buffdeck-msg"
        cp "$ROOT/packaging/buffdeck.desktop" "$debroot/usr/share/applications/buffdeck.desktop"
        cp "$ROOT/packaging/buffdeck.svg" "$debroot/usr/share/icons/hicolor/scalable/apps/buffdeck.svg"
        cp "$ROOT/README.md" "$debroot/usr/share/doc/buffdeck/README.md"
        copy_if_present "$ROOT/docs/PACKAGING.md" "$debroot/usr/share/doc/buffdeck/PACKAGING.md" 0644 || true
        chmod 0644 "$debroot/usr/share/applications/buffdeck.desktop" \
            "$debroot/usr/share/icons/hicolor/scalable/apps/buffdeck.svg" \
            "$debroot/usr/share/doc/buffdeck/README.md"
        DEB_FILE="$OUT/buffdeck_${VERSION}_amd64.deb"
        rm -f "$DEB_FILE"
        if dpkg-deb --help 2>&1 | grep -q -- "--root-owner-group"; then
            dpkg-deb --root-owner-group --build "$debroot" "$DEB_FILE"
        else
            dpkg-deb --build "$debroot" "$DEB_FILE"
        fi
    fi
fi

# --- Windows zip -------------------------------------------------------------
WIN_ZIP=""
if [ "$WANT_WINDOWS" = 1 ]; then
    [ -f "$WIN_BIN" ] || die "Windows binary not found: $WIN_BIN (build it on Windows or pass --windows-binary PATH)"
    [ -s "$WIN_BIN" ] || die "Windows binary is empty: $WIN_BIN"
    wname="buffdeck-${VERSION}-x86_64-windows"
    wstage="$TMP/$wname"
    mkdir -p "$wstage"
    cp "$WIN_BIN" "$wstage/buffdeck.exe"
    cp "$ROOT/scripts/install-windows.ps1" "$wstage/install-windows.ps1"
    copy_if_present "$ROOT/LICENSE" "$wstage/LICENSE" 0644 || true
    cp "$ROOT/README.md" "$wstage/README.md"
    copy_if_present "$ROOT/docs/PACKAGING.md" "$wstage/PACKAGING.md" 0644 || true
    printf '@echo off\r\nrem BuffDeck agent message helper for Windows.\r\n"%%~dp0buffdeck.exe" msg %%*\r\n' > "$wstage/buffdeck-msg.cmd"
    cat > "$wstage/INSTALL-WINDOWS.txt" <<EOF
BuffDeck ${VERSION} for Windows (x86_64)
=======================================

This zip is built from a Windows build of BuffDeck.

1. Unpack this zip to a folder you can write to (for example %LOCALAPPDATA%\\BuffDeck).
2. Run buffdeck.exe.
3. Use buffdeck-msg.cmd for helper commands (for example: buffdeck-msg.cmd status).

Notes:
- Portable use needs no installation. For a per-user installation, close BuffDeck
  and run ./install-windows.ps1 in PowerShell from the extracted directory.
- The installed app is at %LOCALAPPDATA%/Programs/BuffDeck/buffdeck.exe.
  Run ./install-windows.ps1 -Uninstall to remove it. Profile data stays in place.
- Re-run the script from a newer extracted package to upgrade. Keep unrelated
  files outside the install directory. If scripts are blocked, use portable mode.
- Add the folder to your PATH if you want to run buffdeck-msg from any terminal.
- Settings, chats, and provider logins stay on this PC under your user profile.
- No services are installed and no administrator rights are needed.
EOF
    WIN_ZIP="$OUT/$wname.zip"
    rm -f "$WIN_ZIP"
    if command -v zip >/dev/null 2>&1; then
        (cd "$wstage" && zip -q -r "$WIN_ZIP" .)
    elif [ -n "$PY" ]; then
        "$PY" - "$WIN_ZIP" "$wstage" <<'PY'
import os, sys, zipfile
out, root = sys.argv[1], sys.argv[2]
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    for base, _dirs, files in os.walk(root):
        for name in sorted(files):
            full = os.path.join(base, name)
            z.write(full, os.path.relpath(full, root))
PY
    else
        die "no zip tool found (need zip or python3)"
    fi
    sha256_to_file "$WIN_ZIP" > "$WIN_ZIP.sha256"
fi

# --- Summary and contents ----------------------------------------------------
print_report_heading
if [ -n "$LINUX_ARCHIVE" ]; then
    echo "  linux archive: $LINUX_ARCHIVE"
    echo "  sha256 file:   $LINUX_ARCHIVE.sha256"
    cat "$LINUX_ARCHIVE.sha256"
    echo "  contents:"
    tar -tzf "$LINUX_ARCHIVE" | sed 's/^/    /'
fi
if [ -n "$DEB_FILE" ]; then
    echo "  deb package:   $DEB_FILE"
    if command -v dpkg-deb >/dev/null 2>&1; then
        echo "  contents:"
        dpkg-deb --contents "$DEB_FILE" | sed 's/^/    /'
    fi
fi
if [ -n "$WIN_ZIP" ]; then
    echo "  windows zip:   $WIN_ZIP"
    echo "  sha256 file:   $WIN_ZIP.sha256"
    cat "$WIN_ZIP.sha256"
    echo "  contents:"
    if command -v unzip >/dev/null 2>&1; then
        unzip -l "$WIN_ZIP" | sed 's/^/    /'
    elif [ -n "$PY" ]; then
        "$PY" - "$WIN_ZIP" <<'PY' | sed 's/^/    /'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as z:
    for info in z.infolist():
        print(f"{info.file_size:>9}  {info.filename}")
PY
    fi
fi
echo
echo "No signing, upload, or publish step was run."
