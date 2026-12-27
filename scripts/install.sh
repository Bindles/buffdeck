#!/bin/sh
# BuffDeck installer: copies the binary, desktop entry, icon and the
# buffdeck-msg helper wrapper into a prefix (default: $HOME/.local).
set -eu

usage() {
    cat <<'EOF'
Usage: install.sh [--prefix DIR] [--binary PATH]

Install BuffDeck for the current user.

Options:
  --prefix DIR   Install under DIR (default: $HOME/.local).
                 Files go to DIR/bin and DIR/share (docs in share/doc/buffdeck).
  --binary PATH  Use this BuffDeck binary. By default install.sh looks for
                 ./buffdeck next to this script (release tarball), then
                 ../target/release/buffdeck, then ../target/debug/buffdeck.
  -h, --help     Show this help and exit.

Environment:
  HOME           Used for the default prefix ($HOME/.local).
  CARGO_TARGET_DIR  Cargo output directory for local builds.
  BUFFDECK_BIN   Optional override read by the installed buffdeck-msg wrapper.

Examples:
  ./install.sh --binary target/release/buffdeck
  ./install.sh --prefix "$HOME/.local"
EOF
}

die() {
    echo "install.sh: $*" >&2
    exit 1
}

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

PREFIX=""
BINARY=""

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix)
            [ $# -ge 2 ] && [ -n "$2" ] || die "--prefix needs a directory"
            PREFIX=$2
            shift 2
            ;;
        --prefix=*)
            PREFIX=${1#*=}
            [ -n "$PREFIX" ] || die "--prefix must not be empty"
            shift
            ;;
        --binary)
            [ $# -ge 2 ] || die "--binary needs a path"
            BINARY=$2
            shift 2
            ;;
        --binary=*)
            BINARY=${1#*=}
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

if [ -z "$PREFIX" ]; then
    if [ -z "${HOME:-}" ]; then
        die "HOME is not set; pass --prefix DIR"
    fi
    PREFIX="$HOME/.local"
fi

case "$PREFIX" in
    /) die "--prefix must not be /" ;;
    /*) ;;
    *) PREFIX="$(pwd)/$PREFIX" ;;
esac
# Drop a trailing slash so prefix comparisons stay simple.
while [ "${PREFIX%/}" != "$PREFIX" ] && [ "$PREFIX" != "/" ]; do
    PREFIX=${PREFIX%/}
done

TARGET_DIR=${CARGO_TARGET_DIR:-"$SCRIPT_DIR/../target"}
# --- Find the binary ---------------------------------------------------------
if [ -n "$BINARY" ]; then
    [ -f "$BINARY" ] || die "binary not found: $BINARY"
    BIN_SRC=$BINARY
elif [ -f "$SCRIPT_DIR/buffdeck" ]; then
    BIN_SRC="$SCRIPT_DIR/buffdeck"
elif [ -f "$TARGET_DIR/release/buffdeck" ]; then
    BIN_SRC="$TARGET_DIR/release/buffdeck"
elif [ -f "$TARGET_DIR/debug/buffdeck" ]; then
    BIN_SRC="$TARGET_DIR/debug/buffdeck"
else
    die "no buffdeck binary found. Build it first with 'cargo build --release', or pass --binary PATH."
fi

# --- Find the desktop entry and icon (tarball layout first, then repo) ------
if [ -f "$SCRIPT_DIR/buffdeck.desktop" ]; then
    DESKTOP_SRC="$SCRIPT_DIR/buffdeck.desktop"
elif [ -f "$SCRIPT_DIR/../packaging/buffdeck.desktop" ]; then
    DESKTOP_SRC="$SCRIPT_DIR/../packaging/buffdeck.desktop"
else
    die "buffdeck.desktop not found next to install.sh or in ../packaging"
fi

if [ -f "$SCRIPT_DIR/buffdeck.svg" ]; then
    ICON_SRC="$SCRIPT_DIR/buffdeck.svg"
elif [ -f "$SCRIPT_DIR/../packaging/buffdeck.svg" ]; then
    ICON_SRC="$SCRIPT_DIR/../packaging/buffdeck.svg"
else
    die "buffdeck.svg not found next to install.sh or in ../packaging"
fi

# --- Install -----------------------------------------------------------------
BIN_DIR="$PREFIX/bin"
APPS_DIR="$PREFIX/share/applications"
ICON_ROOT="$PREFIX/share/icons/hicolor"
ICON_DIR="$ICON_ROOT/scalable/apps"

mkdir -p "$BIN_DIR" "$APPS_DIR" "$ICON_DIR"

put() {
    # put MODE SRC DEST
    if command -v install >/dev/null 2>&1; then
        install -m "$1" "$2" "$3"
    else
        cp "$2" "$3"
        chmod "$1" "$3"
    fi
}

put 0755 "$BIN_SRC" "$BIN_DIR/buffdeck"
put 0644 "$DESKTOP_SRC" "$APPS_DIR/buffdeck.desktop"
put 0644 "$ICON_SRC" "$ICON_DIR/buffdeck.svg"

# Docs (night mode, cross-PC, account guardrails) when present next to the
# script or in ../docs. The binary also embeds the night task list, so a
# missing docs folder is not fatal.
DOC_DIR="$PREFIX/share/doc/buffdeck"
if [ -d "$SCRIPT_DIR/docs" ]; then
    DOCS_SRC="$SCRIPT_DIR/docs"
elif [ -d "$SCRIPT_DIR/../docs" ]; then
    DOCS_SRC="$SCRIPT_DIR/../docs"
else
    DOCS_SRC=""
fi
if [ -n "$DOCS_SRC" ]; then
    mkdir -p "$DOC_DIR"
    for doc in NIGHT-MODE.md NIGHT-TASKS.md CROSS-PC.md ACCOUNT-GUARDRAILS.md; do
        if [ -f "$DOCS_SRC/$doc" ]; then
            put 0644 "$DOCS_SRC/$doc" "$DOC_DIR/$doc"
        fi
    done
fi

# buffdeck-msg wrapper: finds buffdeck through BUFFDECK_BIN or PATH.
WRAPPER="$BIN_DIR/buffdeck-msg"
TMP_WRAPPER="$BIN_DIR/.buffdeck-msg.tmp.$$"
cat > "$TMP_WRAPPER" <<'EOF'
#!/bin/sh
# BuffDeck agent message helper (installed by BuffDeck).
# Keep in sync with the wrapper in install_helper() in src/control.rs.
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
chmod 0755 "$TMP_WRAPPER"
mv -f "$TMP_WRAPPER" "$WRAPPER"

# buffy wrapper: `buffy ctl <command>` drives the running BuffDeck.
BUFFY="$BIN_DIR/buffy"
TMP_BUFFY="$BIN_DIR/.buffy.tmp.$$"
cat > "$TMP_BUFFY" <<'EOF'
#!/bin/sh
# Buffy control entry point (installed by BuffDeck): buffy ctl <command>
# Keep in sync with the wrapper in install_helper() in src/control/helper.rs.
# Same typed door as `buffdeck-msg ctl`; finds buffdeck like buffdeck-msg.
if [ "${1:-}" != "ctl" ]; then
    echo "usage: buffy ctl <command>   (try: buffy ctl help)" >&2
    exit 2
fi
shift
if [ -n "${BUFFDECK_BIN:-}" ] && [ -x "$BUFFDECK_BIN" ]; then
    exec "$BUFFDECK_BIN" ctl "$@"
fi
if command -v buffdeck >/dev/null 2>&1; then
    exec buffdeck ctl "$@"
fi
self=$(command -v "$0" 2>/dev/null || true)
[ -n "$self" ] || self=$0
self_dir=$(CDPATH= cd -- "$(dirname -- "$self")" 2>/dev/null && pwd) || self_dir=
if [ -n "$self_dir" ] && [ -x "$self_dir/buffdeck" ]; then
    exec "$self_dir/buffdeck" ctl "$@"
fi
echo "buffy: buffdeck not found; set BUFFDECK_BIN or put buffdeck on PATH" >&2
exit 127
EOF
chmod 0755 "$TMP_BUFFY"
mv -f "$TMP_BUFFY" "$BUFFY"

# Refresh desktop and icon caches for a normal per-user install only.
if [ -n "${HOME:-}" ] && [ "$PREFIX" = "$HOME/.local" ]; then
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database -q "$APPS_DIR" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -q -t "$ICON_ROOT" >/dev/null 2>&1 || true
    fi
fi

echo "Installed BuffDeck:"
echo "  binary   $BIN_DIR/buffdeck"
echo "  helper   $WRAPPER"
echo "  buffy    $BUFFY"
echo "  desktop  $APPS_DIR/buffdeck.desktop"
echo "  icon     $ICON_DIR/buffdeck.svg"
if [ -n "$DOCS_SRC" ]; then
    echo "  docs     $DOC_DIR"
fi
case ":${PATH:-}:" in
    *":$BIN_DIR:"*) echo "Run 'buffdeck' or open BuffDeck from your app menu." ;;
    *) echo "Next: add $BIN_DIR to your PATH, then run 'buffdeck' or open BuffDeck from your app menu." ;;
esac
