#!/bin/sh
# Local SSH keys for the image (OxAIde-OS/redox#26): the configs do not carry any key.
#   scripts/image-local-keys.sh BUILD_DIR FILESYSTEM_CONFIG
# Writes BUILD_DIR/local-keys.toml, an installer config that includes FILESYSTEM_CONFIG. If the gitignored file
# config/local/authorized_keys (or $LOCAL_AUTHORIZED_KEYS) exists, it is installed as the authorized_keys of the
# users the config lets log in over SSH: /home/user when sshd uses AuthorizedKeysFile, /home/root when the config
# allows root login by key. The config's include chain is searched for both.
# Taken from the key part of scripts/image-build-id.sh on the arm64 branch.
# Host-side script (sh, but may use sed/grep).
set -eu
BUILD=$1; CONFIG=$2
ROOT=$(cd "$(dirname "$0")/.." && pwd)
KEYS=${LOCAL_AUTHORIZED_KEYS:-$ROOT/config/local/authorized_keys}

config_text() { # config file and everything it includes (include paths are relative to the including file)
    cat "$1"
    sed -n 's/^include *= *\[\(.*\)\].*/\1/p' "$1" | tr ',' '\n' | sed 's/^[ "]*//; s/[ "]*$//' | while read -r inc; do
        [ -n "$inc" ] && config_text "$(dirname "$1")/$inc"
    done
}
keyfile_entry() { # path uid gid
    echo
    echo "[[files]]"
    echo "path = \"$1\""
    echo "data = '''"
    cat "$KEYS"
    echo "'''"
    echo "mode = 0o600"
    echo "postinstall = true"
    echo "uid = $2"
    echo "gid = $3"
}
CFGTXT=$(config_text "$CONFIG")
USERKEY=; ROOTKEY=
printf '%s\n' "$CFGTXT" | grep -q '^AuthorizedKeysFile' && USERKEY=1
printf '%s\n' "$CFGTXT" | grep -Eq '^PermitRootLogin +(yes|prohibit-password|without-password)' && ROOTKEY=1
if [ -f "$KEYS" ]; then
    grep -q "'''" "$KEYS" && { echo "image-local-keys: $KEYS must not contain three single quotes" >&2; exit 1; }
elif [ -n "$USERKEY$ROOTKEY" ]; then
    echo "image-local-keys: WARNING: $KEYS not found, the image will have no SSH authorized_keys" >&2
fi

mkdir -p "$BUILD"
{
    echo "include = [\"$(cd "$(dirname "$CONFIG")" && pwd)/$(basename "$CONFIG")\"]"
    if [ -f "$KEYS" ]; then
        if [ -n "$USERKEY" ]; then keyfile_entry /home/user/.ssh/authorized_keys 1000 1000; fi
        if [ -n "$ROOTKEY" ]; then keyfile_entry /home/root/.ssh/authorized_keys 0 0; fi
    fi
} > "$BUILD/local-keys.toml"
