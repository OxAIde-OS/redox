#!/usr/bin/env bash
# Reprogram the SP3's REDOX-RECOVERY partition (the stable image the live
# bootloader loads into RAM) from a chosen build. Run on a Linux machine
# with the SP3's card/disk attached; nothing else ever writes this partition.
#
#   tools/sp3/reprogram-recovery.sh IMAGE-OR-DEVICE /dev/sdXN [--yes]
#
# IMAGE-OR-DEVICE is one of:
#   * a Redox disk image with a GPT (harddrive.img): its REDOX partition is
#     extracted and cloned;
#   * a block device / file that is itself a RedoxFS (e.g. the SP3 root
#     partition /dev/sdX3 while it is NOT in use).
# /dev/sdXN must be a GPT partition named REDOX-RECOVERY (checked). The
# result is a fresh RedoxFS (new UUID) with the same contents (redoxfs-clone).
set -euo pipefail
SRC=${1:?usage: $0 IMAGE-OR-DEVICE /dev/sdXN [--yes]}
DST=${2:?usage: $0 IMAGE-OR-DEVICE /dev/sdXN [--yes]}
YES=${3:-}
HERE=$(cd "$(dirname "$0")/../.." && pwd)
CLONE=${REDOXFS_CLONE:-$HERE/build/fstools/bin/redoxfs-clone}
[ -x "$CLONE" ] || { echo "redoxfs-clone not found at $CLONE (make fstools, or set REDOXFS_CLONE)"; exit 1; }
[ -b "$DST" ] || { echo "$DST is not a block device"; exit 1; }

label=$(lsblk -no PARTLABEL "$DST" | head -1)
[ "$label" = "REDOX-RECOVERY" ] || { echo "$DST has partition label '$label', not REDOX-RECOVERY: refusing"; exit 1; }
if findmnt -rn -S "$DST" >/dev/null; then echo "$DST is mounted: refusing"; exit 1; fi

TMP=""
cleanup() { [ -n "$TMP" ] && rm -f "$TMP"; }
trap cleanup EXIT
if sfdisk -d "$SRC" >/dev/null 2>&1; then
    # Disk image with a partition table: take the partition named REDOX
    read -r start size < <(sfdisk -J "$SRC" | python3 -c '
import json,sys
t=json.load(sys.stdin)["partitiontable"]
for p in t["partitions"]:
    if p.get("name")=="REDOX": print(p["start"], p["size"]); break
else: sys.exit("no partition named REDOX in the image")')
    TMP=$(mktemp /var/tmp/redox-recovery.XXXXXX)
    echo "extracting REDOX partition ($((size*512/1048576)) MiB at sector $start)"
    dd if="$SRC" of="$TMP" bs=512 skip="$start" count="$size" status=none
    SRC_FS=$TMP
else
    SRC_FS=$SRC
fi

dst_mib=$(( $(blockdev --getsize64 "$DST") / 1048576 ))
echo "source:      $SRC"
echo "destination: $DST ($label, ${dst_mib} MiB) will be OVERWRITTEN"
if [ "$YES" != "--yes" ]; then
    read -r -p "type REPROGRAM to continue: " a; [ "$a" = REPROGRAM ] || { echo aborted; exit 1; }
fi
"$CLONE" "$SRC_FS" "$DST"
sync
echo "done. New recovery UUID:"
blkid -o export "$DST" 2>/dev/null | grep -i uuid || true
