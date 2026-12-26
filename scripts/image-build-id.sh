#!/bin/sh
# Per-image build ID (OxAIde-OS/redox#14).
#   scripts/image-build-id.sh BUILD_DIR FILESYSTEM_CONFIG CONFIG_NAME ARCH
# Generates a new IMAGE_BUILD_ID (<git short hash>-<uuid>) and writes
#   BUILD_DIR/image-id      the ID alone (what board scripts expect)
#   BUILD_DIR/build-id.toml an installer config that includes FILESYSTEM_CONFIG and adds the rootfs files
#                           /etc/build-id and /etc/build-info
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

# ID embedded as a plain string in a staged file: <8 hex or nogit>-<uuid>, found after a marker text
IDRE='\(nogit\|[0-9a-f]\{8\}\)-[0-9a-f]\{8\}-[0-9a-f]\{4\}-[0-9a-f]\{4\}-[0-9a-f]\{4\}-[0-9a-f]\{12\}'
embedded() { # file marker-text
    [ -f "$1" ] || { echo "?"; return; }
    v=$(grep -a -o "$2$IDRE" "$1" | head -n 1 | sed "s/^$2//")
    echo "${v:-?}"
}
KID=$(embedded "$CORE/kernel/target/$TARGET/stage/usr/lib/boot/kernel" "KBUILDID=")
BID=$(embedded "$CORE/bootloader/target/$TARGET/stage/usr/lib/boot/bootloader.efi" "Bootloader build id ")
LBID=$(embedded "$CORE/bootloader/target/$TARGET/stage/usr/lib/boot/bootloader-live.efi" "Bootloader build id ")
# x86 also builds the BIOS bootloaders (bootloader.bios, bootloader-live.bios), again with their own ids
BLDIR=$CORE/bootloader/target/$TARGET/stage/usr/lib/boot
BIOSID=""; LBIOSID=""
[ -f "$BLDIR/bootloader.bios" ] && BIOSID=$(embedded "$BLDIR/bootloader.bios" "Bootloader build id ")
[ -f "$BLDIR/bootloader-live.bios" ] && LBIOSID=$(embedded "$BLDIR/bootloader-live.bios" "Bootloader build id ")
# the initfs build id: the file the initfs was archived from (same install-base run)
IID=$(cat "$CORE/base/target/$TARGET/build/initfs/etc/build-id" 2>/dev/null || echo "?")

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

repo() { # name
    d=$CORE/$1/source
    [ -e "$d/.git" ] || { echo "$1 ?"; return; }
    s=$(git -C "$d" rev-parse --short=8 HEAD 2>/dev/null || echo "?")
    if [ -n "$(git -C "$d" status --porcelain 2>/dev/null | head -n 1)" ]; then s="$s dirty"; fi
    echo "$1 $s"
}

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
} > "$BUILD/build-id.toml"
echo "image build id $ID (kernel $KID, bootloader $BID, live bootloader $LBID${BIOSID:+, bios $BIOSID}${LBIOSID:+, live bios $LBIOSID}, initfs $IID)"
