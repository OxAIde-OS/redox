#!/bin/sh
# Per-image build ID (OxAIde-OS/redox#14).
#   scripts/image-build-id.sh BUILD_DIR FILESYSTEM_CONFIG CONFIG_NAME ARCH
# Generates a new IMAGE_BUILD_ID (<git short hash>-<uuid>) and writes
#   BUILD_DIR/image-id      the ID alone (what board scripts expect)
#   BUILD_DIR/build-id.toml an installer config that includes FILESYSTEM_CONFIG and adds the rootfs files
#                           /etc/build-id and /etc/build-info, and the SSH public keys from the local, gitignored
#                           file config/local/authorized_keys (or $LOCAL_AUTHORIZED_KEYS) if it exists
# /etc/build-info lists the date, the config, the repo commits and the IDs of the kernel, bootloader and initfs the image
# is assembled from (read from the staged files), so init can tell at boot when a part does not belong to this image.
# Host-side script (sh, but may use sed/awk/grep).
set -eu
BUILD=$1; CONFIG=$2; NAME=$3; ARCH=$4
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TARGET=$ARCH-unknown-redox
CORE=$ROOT/recipes/core

short=$(git -C "$ROOT" rev-parse --short=8 HEAD 2>/dev/null || echo nogit)
uuid=$(cat /proc/sys/kernel/random/uuid 2>/dev/null || uuidgen)
ID="$short-$uuid"
DATE=$(date -u +%Y-%m-%dT%H:%M:%SZ)

# The IDs are read from what the installer will pack into the image: the cooked packages (repo/<target>/*.pkgar),
# not from the recipes' stage directories. `make harddrive.img` alone does not cook the recipes again, so the stage
# directories can hold a newer build than the packages (OxAIde-OS/redox#14).
IDRE='\(nogit\|[0-9a-f]\{8\}\)-[0-9a-f]\{8\}-[0-9a-f]\{4\}-[0-9a-f]\{4\}-[0-9a-f]\{4\}-[0-9a-f]\{12\}'
REPO=$ROOT/repo/$TARGET
TMP=$(mktemp -d); trap 'rm -rf "${TMP:?}"' EXIT
packed() { # package path marker-text: the first ID after the marker in a file of a package, "?" if none
    [ -f "$REPO/$1.pkgar" ] || { echo "?"; return; }
    "$ROOT/scripts/pkgar-cat.py" "$REPO/$1.pkgar" "$2" > "$TMP/f" 2>/dev/null || { echo "?"; return; }
    v=$(grep -a -o "$3$IDRE" "$TMP/f" | head -n 1 | sed "s/^$3//")
    echo "${v:-?}"
}
has_path() { "$ROOT/scripts/pkgar-cat.py" "$REPO/$1.pkgar" 2>/dev/null | grep -qx "$2"; }
KID=$(packed kernel usr/lib/boot/kernel "KBUILDID=")
BID=$(packed bootloader usr/lib/boot/bootloader.efi "Bootloader build id ")
LBID=$(packed bootloader usr/lib/boot/bootloader-live.efi "Bootloader build id ")
# x86 also builds the BIOS bootloaders (bootloader.bios, bootloader-live.bios), again with their own ids
BIOSID=""; LBIOSID=""
has_path bootloader usr/lib/boot/bootloader.bios && BIOSID=$(packed bootloader usr/lib/boot/bootloader.bios "Bootloader build id ")
has_path bootloader usr/lib/boot/bootloader-live.bios && LBIOSID=$(packed bootloader usr/lib/boot/bootloader-live.bios "Bootloader build id ")
# the initfs build id: /etc/build-id inside the packed initfs archive (the only ID in it)
IID=$(packed base usr/lib/boot/initfs "")

# An ID starts with the commit the part was built from. If it is not the commit now checked out, the binary was not
# rebuilt (or its build script did not run again) and the ID is stale: stop instead of recording it.
for pair in "kernel:$KID" "bootloader:$BID" "base:$IID"; do
    name=${pair%%:*}; id=${pair#*:}
    d=$CORE/$name/source
    [ "$id" = "?" ] || [ -e "$d/.git" ] || continue
    want=$(git -C "$d" rev-parse --short=8 HEAD 2>/dev/null) || continue
    if [ "$id" != "?" ] && [ "${id%%-*}" != "$want" ] && [ "${id%%-*}" != nogit ] && [ -z "${BUILD_ID_NO_STALE_CHECK:-}" ]; then
        echo "image-build-id: the $name build id $id is from commit ${id%%-*}, the source is at $want: stale (rebuild the recipe, e.g. make r.$name; BUILD_ID_NO_STALE_CHECK=1 skips this)" >&2
        exit 1
    fi
done

# A missing ID is a stop too when the source tree has the ID code: the package is older than that code, or was not cooked.
has_code() { # recipe file text
    f=$CORE/$1/source/$2
    [ -f "$f" ] && grep -q "$3" "$f"
}
if [ -z "${BUILD_ID_NO_STALE_CHECK:-}" ]; then
    for t in "kernel:$KID:build.rs:KERNEL_BUILD_ID" "bootloader:$BID:build.rs:BL_BUILD_ID" "base:$IID:Makefile:build-id"; do
        IFS=: read -r name id file text <<EOF2
$t
EOF2
        if [ "$id" = "?" ] && has_code "$name" "$file" "$text"; then
            echo "image-build-id: no build id in the packed $name ($REPO/$name.pkgar) although its source has the id code: the package is stale or was not cooked (rebuild the recipe, e.g. make r.$name; BUILD_ID_NO_STALE_CHECK=1 skips this)" >&2
            exit 1
        fi
    done
fi

repo() { # name
    d=$CORE/$1/source
    [ -e "$d/.git" ] || { echo "$1 ?"; return; }
    s=$(git -C "$d" rev-parse --short=8 HEAD 2>/dev/null || echo "?")
    if [ -n "$(git -C "$d" status --porcelain 2>/dev/null | head -n 1)" ]; then s="$s dirty"; fi
    echo "$1 $s"
}

# Local SSH keys (OxAIde-OS/redox#26): the configs do not carry any key. If the gitignored file exists, install it as
# the authorized_keys of the users the config lets log in over SSH: /home/user when sshd uses AuthorizedKeysFile,
# /home/root when the config allows root login by key. The config's include chain is searched for both.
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
if [ -f "$KEYS" ]; then
    grep -q "'''" "$KEYS" && { echo "image-build-id: $KEYS must not contain three single quotes"; exit 1; }
    CFGTXT=$(config_text "$CONFIG")
fi

mkdir -p "$BUILD"
printf '%s\n' "$ID" > "$BUILD/image-id"
{
    echo "include = [\"$(cd "$(dirname "$CONFIG")" && pwd)/$(basename "$CONFIG")\"]"
    echo
    echo "[[files]]"
    echo 'path = "/etc/build-id"'
    echo "data = '''"
    echo "$ID"
    echo "'''"
    echo
    echo "[[files]]"
    echo 'path = "/etc/build-info"'
    echo "data = '''"
    echo "image $ID"
    echo "date $DATE"
    echo "config $NAME"
    echo "target $TARGET"
    echo "kernel-id $KID"
    echo "bootloader-id $BID"
    echo "bootloader-live-id $LBID"
    [ -n "$BIOSID" ] && echo "bootloader-bios-id $BIOSID"
    [ -n "$LBIOSID" ] && echo "bootloader-live-bios-id $LBIOSID"
    echo "initfs-id $IID"
    echo "redox $short"
    for r in kernel base relibc redoxfs bootloader; do repo $r; done
    echo "'''"
    if [ -f "$KEYS" ]; then
        printf '%s\n' "$CFGTXT" | grep -q '^AuthorizedKeysFile' && keyfile_entry /home/user/.ssh/authorized_keys 1000 1000
        printf '%s\n' "$CFGTXT" | grep -Eq '^PermitRootLogin +(yes|prohibit-password|without-password)' && keyfile_entry /home/root/.ssh/authorized_keys 0 0
        true
    fi
} > "$BUILD/build-id.toml"
echo "image build id $ID (kernel $KID, bootloader $BID, live bootloader $LBID${BIOSID:+, bios $BIOSID}${LBIOSID:+, live bios $LBIOSID}, initfs $IID)"
