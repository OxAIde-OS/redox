#!/bin/bash
# One Raspberry Pi 3B test cycle on the dual-boot SD card (Linux = default, Redox = config.txt [gpio17=1]).
#   1. build the rpi3 image (flock'd, REPO_OFFLINE=1), unless --no-build
#   2. reset the Pi into Linux (tools/arm/rpi3-reset.sh) when it is not already up in Linux, wait for ssh
#   3. write the RedoxFS partition to /dev/mmcblk0p3 and the Redox bootloader to /boot/firmware/EFI/BOOT/BOOTAA64.EFI,
#      verify with sha256 ("SD card updated and verified")
#   4. unless --linux-only: select Redox (FT260 GPIO2 -> Pi GPIO17 high), reset, watch the console for the login/panic,
#      then deselect (so the next reset returns to Linux).
#
#   tools/arm/rpi3-cycle.sh [--no-build] [--linux-only]
#
# Environment: PI_HOST (required, address of the Pi when it runs Linux)  PI_USER [pi] (passwordless sudo)
#   CONSOLE_HOST/CONSOLE_PORT (required: a TCP serial console of the Pi, read with nc)  BOOT_TIMEOUT [240]
#   SSH_TIMEOUT [150]  CONSOLE_LOG [build/aarch64/rpi3.console.log]
#   FT260_HOST/FT260_PORT/see rpi3-reset.sh
# Only p3 and the one EFI file are written; Linux's p1/p2 stay as they are.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PI_HOST=${PI_HOST:?set PI_HOST to the address of the Pi running Linux}
CONSOLE_HOST=${CONSOLE_HOST:?set CONSOLE_HOST (TCP serial console host)}
CONSOLE_PORT=${CONSOLE_PORT:?set CONSOLE_PORT}
PI_USER=${PI_USER:-pi}
BOOT_TIMEOUT=${BOOT_TIMEOUT:-240}
SSH_TIMEOUT=${SSH_TIMEOUT:-150}
OUT=$ROOT/build/aarch64/rpi3
CONSOLE_LOG=${CONSOLE_LOG:-$OUT.console.log}
IMG=$OUT/harddrive.img
EFI_SRC=$ROOT/recipes/core/bootloader/target/aarch64-unknown-redox/stage/usr/lib/boot/bootloader.efi
PI_EFI=/boot/firmware/EFI/BOOT/BOOTAA64.EFI
PI_PART=/dev/mmcblk0p3
BUILD=1; LINUX_ONLY=0
for a in "$@"; do case "$a" in
	--no-build) BUILD=0 ;; --linux-only) LINUX_ONLY=1 ;;
	-h|--help) sed -n '2,15p' "$0"; exit 0 ;; *) echo "unknown option $a"; exit 2 ;; esac; done
SSH_OPTS=(-o BatchMode=yes -o ConnectTimeout=5 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR)
pi() { ssh -n "${SSH_OPTS[@]}" "$PI_USER@$PI_HOST" "$@"; }
die() { echo "rpi3-cycle: $*" >&2; exit 1; }

if [ "$BUILD" = 1 ]; then
	echo "building rpi3 (log: $OUT.build.log)"
	start=$(date +%s)
	(cd "$ROOT" && make all CONFIG_NAME=rpi3 REPO_OFFLINE=1 > "$OUT.build.log" 2>&1) || die "build failed: $OUT.build.log"
	[ "$(stat -c %Y "$IMG")" -ge "$start" ] || die "$IMG was not rewritten by this build"
fi
[ -f "$IMG" ] || die "no image $IMG"
[ -f "$EFI_SRC" ] || die "no bootloader $EFI_SRC"

read -r START SIZE < <(sfdisk -d "$IMG" | awk -F'[=,]' '/name="REDOX"/ {
	for (i = 1; i <= NF; i++) { if ($i ~ /start/) { gsub(/ /, "", $(i+1)); s = $(i+1) }
	if ($i ~ /size/) { gsub(/ /, "", $(i+1)); z = $(i+1) } } print s, z }')
[ -n "${START:-}" ] && [ -n "${SIZE:-}" ] || die "no partition named REDOX in $IMG"
BYTES=$((SIZE * 512))
FS_IMG=$OUT/rpi3-redoxfs.img
dd if="$IMG" of="$FS_IMG" bs=1M iflag=skip_bytes,count_bytes skip=$((START * 512)) count=$BYTES status=none
FS_SUM=$(sha256sum "$FS_IMG" | cut -c1-64); EFI_SUM=$(sha256sum "$EFI_SRC" | cut -c1-64)
echo "redoxfs $((BYTES / 1048576)) MiB sha256 $FS_SUM; bootloader sha256 $EFI_SUM"

# the Pi must be up in Linux (it is the default boot; GPIO17 low)
pi 'uname -r' >/dev/null 2>&1 || {
	echo "Pi not answering: reset into Linux"
	"$ROOT/tools/arm/rpi3-select.sh" linux || true
	"$ROOT/tools/arm/rpi3-reset.sh"
	end=$((SECONDS + SSH_TIMEOUT)); until pi true 2>/dev/null; do [ $SECONDS -ge $end ] && die "ssh did not come up"; sleep 3; done; }
pi 'sudo -n true' || die "passwordless sudo is needed on the Pi"
ssh "${SSH_OPTS[@]}" "$PI_USER@$PI_HOST" "PART=$PI_PART BYTES=$BYTES bash -s" <<'REMOTE' || die "the Pi's SD card does not look as expected"
set -e
[ "$PART" = /dev/mmcblk0p3 ] || exit 1
[ "$(cat /sys/class/block/mmcblk0p3/partition)" = 3 ] || exit 1
[ -e /sys/class/block/mmcblk0/mmcblk0p3 ] || exit 1
if findmnt -rn -S "$PART" >/dev/null || grep -q "^$PART " /proc/swaps; then echo "$PART mounted"; exit 1; fi
have=$(sudo blockdev --getsize64 "$PART")
[ "$BYTES" -le "$have" ] || { echo "image larger than $PART"; exit 1; }
[ "$(findmnt -no SOURCE /boot/firmware)" = /dev/mmcblk0p1 ] || exit 1
sudo mkdir -p /boot/firmware/EFI/BOOT
echo "ok: $PART $have bytes"
REMOTE

echo "writing the RedoxFS partition (streamed, gzip)"
gzip -1 -c "$FS_IMG" | ssh "${SSH_OPTS[@]}" "$PI_USER@$PI_HOST" "gunzip -c | sudo dd of=$PI_PART bs=1M conv=fsync status=none"
scp "${SSH_OPTS[@]}" -q "$EFI_SRC" "$PI_USER@$PI_HOST:/tmp/bootaa64.efi"
pi "sudo cp /tmp/bootaa64.efi $PI_EFI && rm -f /tmp/bootaa64.efi && sudo sync && echo 3 | sudo tee /proc/sys/vm/drop_caches >/dev/null"
got_fs=$(pi "sudo head -c $BYTES $PI_PART | sha256sum" | cut -c1-64)
got_efi=$(pi "sudo sha256sum $PI_EFI" | cut -c1-64)
if [ "$got_fs" != "$FS_SUM" ] || [ "$got_efi" != "$EFI_SUM" ]; then
	echo "redoxfs: want $FS_SUM got $got_fs"; echo "bootloader: want $EFI_SUM got $got_efi"
	die "checksum mismatch after writing the SD card"
fi
echo "SD card updated and verified"
[ "$LINUX_ONLY" = 1 ] && { echo "--linux-only: leaving the Pi in Linux"; exit 0; }

echo "selecting Redox (GPIO17 high) and resetting; console capture -> $CONSOLE_LOG"
"$ROOT/tools/arm/rpi3-select.sh" redox
: > "$CONSOLE_LOG"
(timeout "$((BOOT_TIMEOUT + 20))" nc "$CONSOLE_HOST" "$CONSOLE_PORT" >> "$CONSOLE_LOG" 2>/dev/null &) 
sleep 1
"$ROOT/tools/arm/rpi3-reset.sh"
result=1
end=$((SECONDS + BOOT_TIMEOUT))
while [ $SECONDS -lt $end ]; do
	if tr -d '\r' < "$CONSOLE_LOG" | grep -aqE "login:|panicked|PANIC|FATAL"; then result=0; break; fi
	sleep 3
done
"$ROOT/tools/arm/rpi3-select.sh" linux      # next reset returns to Linux
echo "---- console summary ----"
tr -d '\r' < "$CONSOLE_LOG" | sed -e 's/\x1b\[[0-9;?]*[A-Za-z]//g' | grep -aE "U-Boot|[Bb]ootloader|RedoxFS|Redox OS|kernel::.*(WARN|ERROR)|panicked|PANIC|login:" | tail -n 60
echo "-------------------------"
[ $result = 0 ] || die "no login or panic within ${BOOT_TIMEOUT}s"
echo "Redox console reached login/panic (see log)"
