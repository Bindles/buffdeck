#!/usr/bin/env bash
# BuffDeck iPhone Shortcuts setup: install a restricted SSH key that can only
# run `buffdeck-msg phone` (status, send, cancel, help). No shell, no PTY,
# no port forwarding.
#
#   scripts/iphone-ssh-setup.sh --print
#   scripts/iphone-ssh-setup.sh --key "ssh-ed25519 AAAA... Shortcuts" [--authorized-keys PATH]
#   scripts/iphone-ssh-setup.sh --uninstall [--authorized-keys PATH]
#
# Run as the same Linux user that runs BuffDeck: the worker queue and settings
# live in that user's BuffDeck home folder. BUFFDECK_MSG_BIN overrides the
# buffdeck-msg path. See docs/IPHONE.md for the full guide.
set -euo pipefail

TAG="buffdeck-phone"
mode="print"
key=""
auth_keys="${HOME}/.ssh/authorized_keys"

usage() {
    sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
    case "$1" in
        --print) mode="print" ;;
        --key)
            [ $# -ge 2 ] || { echo "iphone-setup: --key needs a public key" >&2; exit 2; }
            mode="key"; key="$2"; shift ;;
        --authorized-keys)
            [ $# -ge 2 ] || { echo "iphone-setup: --authorized-keys needs a path" >&2; exit 2; }
            auth_keys="$2"; shift ;;
        --uninstall) mode="uninstall" ;;
        -h|--help) usage; exit 0 ;;
        *) echo "iphone-setup: unknown argument: $1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done

find_msg() {
    local cand="${BUFFDECK_MSG_BIN:-}"
    if [ -z "$cand" ]; then
        cand="$(command -v buffdeck-msg 2>/dev/null || true)"
    fi
    if [ -z "$cand" ]; then
        local c
        for c in "$HOME/.local/bin/buffdeck-msg" "$HOME/.cargo/bin/buffdeck-msg" "/usr/local/bin/buffdeck-msg"; do
            if [ -x "$c" ]; then cand="$c"; break; fi
        done
    fi
    if [ -z "$cand" ] || [ ! -x "$cand" ]; then
        echo "iphone-setup: buffdeck-msg not found. Run scripts/install.sh first, or set BUFFDECK_MSG_BIN." >&2
        exit 1
    fi
    local dir
    dir="$(CDPATH= cd -- "$(dirname -- "$cand")" && pwd)"
    printf '%s/%s\n' "$dir" "$(basename -- "$cand")"
}

valid_key() {
    # One OpenSSH public key line, no quotes or control characters. OpenSSH
    # key options use quotes, so a refused quote keeps authorized_keys intact.
    case "$1" in *"'"*|*'"'*|*'`'*|*'$'*) return 1 ;; esac
    printf '%s' "$1" | LC_ALL=C awk '
        BEGIN { ok = 0 }
        $1 == "ssh-ed25519" || $1 == "ssh-rsa" || $1 == "ecdsa-sha2-nistp256" || \
        $1 == "ecdsa-sha2-nistp384" || $1 == "ecdsa-sha2-nistp521" || \
        $1 == "sk-ssh-ed25519@openssh.com" || $1 == "sk-ecdsa-sha2-nistp256@openssh.com" {
            blob = $2
            if (blob ~ /^[A-Za-z0-9+\/]+=*$/ && length(blob) >= 40 && length(blob) % 4 == 0) ok = 1
            if ($0 ~ /[[:cntrl:]]/) ok = 0
        }
        END { exit ok ? 0 : 1 }
    '
}

if [ "$mode" = "uninstall" ]; then
    if [ ! -f "$auth_keys" ]; then
        echo "iphone-setup: $auth_keys does not exist; nothing to remove."
        exit 0
    fi
    tmp="$(mktemp "${auth_keys}.XXXXXX")"
    grep -v -F "# $TAG" "$auth_keys" > "$tmp" || true
    if cmp -s "$auth_keys" "$tmp"; then
        rm -f "$tmp"
        echo "No BuffDeck phone key found in $auth_keys."
        exit 0
    fi
    chmod 600 "$tmp"
    mv -f "$tmp" "$auth_keys"
    echo "Removed the BuffDeck phone key from $auth_keys."
    exit 0
fi

if [ "$mode" = "key" ]; then
    msg="$(find_msg)"
    key="$(printf '%s' "$key" | tr -d '\r\n')"
    if ! valid_key "$key"; then
        echo "iphone-setup: that is not one OpenSSH public key line (ssh-ed25519, ssh-rsa, ecdsa-sha2-*)." >&2
        exit 1
    fi
    line="command=\"$msg phone\",restrict $key # $TAG"
    blob="$(printf '%s' "$key" | awk '{print $2}')"
    mkdir -p "$(dirname "$auth_keys")"
    chmod 700 "$(dirname "$auth_keys")" 2>/dev/null || true
    touch "$auth_keys"
    chmod 600 "$auth_keys"
    existing="$(grep -F -- "$blob" "$auth_keys" || true)"
    if [ -n "$existing" ]; then
        if [ "$existing" = "$line" ]; then
            echo "Already installed in $auth_keys."
        else
            echo "iphone-setup: this key is already in $auth_keys without the BuffDeck phone restriction." >&2
            echo "Make a new key in Shortcuts (or remove that line by hand first). Nothing was changed." >&2
            exit 1
        fi
    else
        if [ -s "$auth_keys" ] && [ "$(tail -c 1 "$auth_keys" | wc -l)" -eq 0 ]; then
            printf '\n' >> "$auth_keys"
        fi
        printf '%s\n' "$line" >> "$auth_keys"
        echo "Installed restricted phone key in $auth_keys."
    fi
    echo "Next: set the Shortcuts SSH action Script to: status"
    echo "Test on this PC: SSH_ORIGINAL_COMMAND=status \"$msg\" phone"
    echo "Delivery needs BuffDeck running with the target provider slot enabled."
    exit 0
fi

msg="$(find_msg)"
ip="$(hostname -I 2>/dev/null | awk '{print $1}' || true)"
host="${ip:-YOUR_PC_LAN_IP}"
user="$(id -un)"
cat <<EOF
BuffDeck iPhone Shortcuts setup (run as $user on this PC)

1. Shortcuts: add "Run script over SSH".
   Host: $host    Port: 22    User: $user
   Authentication: SSH Key  ->  tap the key  ->  Copy Public Key
2. On this PC, install that public key as a phone-only command:

   bash scripts/iphone-ssh-setup.sh --key 'ssh-ed25519 AAAA... Shortcuts'

3. In the same SSH action, set Script to one of:
   status
   send kilo <your prompt>
   cancel <job-id>

The forced command is:
   $msg phone

It accepts only status, send <target> <prompt>, cancel <id>, and help.
Prompts are data, never shell. Targets are enabled non-Freebuff worker slots
(kilo, opencode, antigravity, luna, local, heavy, support). Freebuff stays
manual. Delivery needs BuffDeck running. Full guide: docs/IPHONE.md
EOF
