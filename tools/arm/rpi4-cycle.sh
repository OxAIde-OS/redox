#!/bin/bash
# One Raspberry Pi 4 test cycle on the dual-boot SD card, driven through the
# FRDM-K64F appliance (docs/RPI4-DUALBOOT-HANDOFF.md):
#   1. build the rpi4 image (like u96-cycle.sh)
#   2. K64F: `boot linux` + `jtag reset`; wait for the Linux login and ssh
#   3. write the RedoxFS partition to /dev/mmcblk0p3 and the Redox bootloader
#      to /boot/firmware/EFI/BOOT/BOOTAA64.EFI on the Pi, verify with sha256
#   4. K64F: `boot redox` + `jtag reset`; watch the console until the Redox
#      login or a panic and print a filtered summary.
#
#   tools/arm/rpi4-cycle.sh [--no-build] [--linux-only]
#   --no-build     use the image and bootloader already built
#   --linux-only   stop after updating the card (leave the Pi in Linux)
#
# Environment (defaults in brackets):
#   K64F_HOST [k64f]   K64F_PORT [2322]
#   PI_HOST [192.0.2.242]     PI_USER [localadmin]  (needs passwordless sudo)
#   CONSOLE_LOG [/var/log/conserver.d/rpi4.log]
#   BOOT_TIMEOUT [240]  seconds to reach the Redox login after the reset
#   LINUX_TIMEOUT [180] seconds to reach the Linux login; SSH_TIMEOUT [120]
#
# Only /dev/mmcblk0p3 and the one EFI file are written on the Pi; p1/p2 are
# otherwise untouched. Refuses to build when a fork checkout has commits the
# server doesn't have (a fetching build resets the checkout and drops them).
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
K64F_HOST=${K64F_HOST:-k64f}
K64F_PORT=${K64F_PORT:-2322}
PI_HOST=${PI_HOST:-192.0.2.242}
PI_USER=${PI_USER:-localadmin}
CONSOLE_LOG=${CONSOLE_LOG:-/var/log/conserver.d/rpi4.log}
BOOT_TIMEOUT=${BOOT_TIMEOUT:-240}
LINUX_TIMEOUT=${LINUX_TIMEOUT:-180}
SSH_TIMEOUT=${SSH_TIMEOUT:-120}
OUT=$ROOT/build/aarch64/rpi4
IMG=$OUT/harddrive.img
EFI_SRC=$ROOT/recipes/core/bootloader/target/aarch64-unknown-redox/stage/usr/lib/boot/bootloader.efi
PI_EFI=/boot/firmware/EFI/BOOT/BOOTAA64.EFI
PI_PART=/dev/mmcblk0p3

BUILD=1
LINUX_ONLY=0
for arg in "$@"; do
	case "$arg" in
		--no-build) BUILD=0 ;;
		--linux-only) LINUX_ONLY=1 ;;
		-h|--help) sed -n '2,24p' "$0"; exit 0 ;;
		*) echo "unknown option $arg"; exit 2 ;;
	esac
done

SSH_OPTS=(-o BatchMode=yes -o ConnectTimeout=5 -o HostKeyAlias=raspberrypi
	-o StrictHostKeyChecking=accept-new)
pi() { ssh "${SSH_OPTS[@]}" "$PI_USER@$PI_HOST" "$@"; }

die() { echo "rpi4-cycle: $*" >&2; exit 1; }

# One connection to the K64F: send each argument as a line and print the
# reply lines; every command's reply must end with "OK".
k64f() {
	python3 - "$K64F_HOST" "$K64F_PORT" "$@" <<'PY'
import socket, sys
host, port, cmds = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
s = socket.create_connection((host, port), timeout=10)
s.settimeout(10)
buf = b""
def read_reply():
    global buf
    lines = []
    while True:
        while b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            line = line.decode(errors="replace").strip()
            if line == "OK":
                return lines
            if line.startswith("ERR") or line.startswith("ERROR"):
                sys.exit("K64F: " + line)
            if line:
                lines.append(line)
        chunk = s.recv(4096)
        if not chunk:
            sys.exit("K64F: connection closed before OK")
        buf += chunk
for cmd in cmds:
    s.sendall(cmd.encode() + b"\n")
    for line in read_reply():
        print(line)
PY
}

console_size() { stat -c %s "$CONSOLE_LOG" 2>/dev/null || echo 0; }

# Console text after byte offset $1, CRs and ANSI escapes removed.
console_since() {
	local off=$1 size
	size=$(console_size)
	[ "$size" -lt "$off" ] && off=0	# log rotated or truncated
	tail -c +$((off + 1)) "$CONSOLE_LOG" 2>/dev/null |
		tr -d '\r' | sed -e 's/\x1b\[[0-9;?]*[A-Za-z]//g'
}

# wait_console OFFSET TIMEOUT REGEX: wait for REGEX in the console text after
# OFFSET; prints the matching line.
wait_console() {
	local off=$1 timeout=$2 re=$3 end line
	end=$((SECONDS + timeout))
	while [ $SECONDS -lt $end ]; do
		line=$(console_since "$off" | grep -aE -m1 -- "$re" || true)
		if [ -n "$line" ]; then
			echo "$line"
			return 0
		fi
		sleep 2
	done
	return 1
}

# ---- build ----------------------------------------------------------------
if [ "$BUILD" = 1 ]; then
	for r in kernel relibc bootloader redoxfs; do
		src=$ROOT/recipes/core/$r/source
		head=$(git -C "$src" rev-parse HEAD)
		remote=$(git -C "$src" ls-remote fork "refs/heads/$(git -C "$src" rev-parse --abbrev-ref HEAD)" 2>/dev/null | cut -f1)
		if [ "$head" != "$remote" ]; then
			die "$r: HEAD $head is not what the server has ($remote): push first"
		fi
	done
	rm -f "$OUT/repo.tag"
	start=$(date +%s)
	echo "building rpi4 (log: $OUT.build.log)"
	(cd "$ROOT" && make all CONFIG_NAME=rpi4 > "$OUT.build.log" 2>&1) ||
		die "build failed: $OUT.build.log"
	[ "$(stat -c %Y "$IMG")" -ge "$start" ] ||
		echo "warning: $IMG was not rewritten by this build"
fi
[ -f "$IMG" ] || die "no image $IMG"
[ -f "$EFI_SRC" ] || die "no bootloader $EFI_SRC"

# RedoxFS partition of the image: the GPT entry named REDOX.
read -r START SIZE < <(sfdisk -d "$IMG" |
	awk -F'[=,]' '/name="REDOX"/ {
		for (i = 1; i <= NF; i++) {
			if ($i ~ /start/) { gsub(/ /, "", $(i+1)); s = $(i+1) }
			if ($i ~ /size/)  { gsub(/ /, "", $(i+1)); z = $(i+1) }
		}
		print s, z }')
[ -n "${START:-}" ] && [ -n "${SIZE:-}" ] || die "no partition named REDOX in $IMG"
BYTES=$((SIZE * 512))
echo "RedoxFS: sectors $START + $SIZE ($((BYTES / 1048576)) MiB)"
FS_IMG=$OUT/rpi4-redoxfs.img
dd if="$IMG" of="$FS_IMG" bs=1M iflag=skip_bytes,count_bytes \
	skip=$((START * 512)) count=$BYTES status=none
FS_SUM=$(sha256sum "$FS_IMG" | cut -c1-64)
EFI_SUM=$(sha256sum "$EFI_SRC" | cut -c1-64)
echo "redoxfs sha256 $FS_SUM"
echo "bootloader sha256 $EFI_SUM"

# ---- reset into Linux -----------------------------------------------------
echo "K64F: boot linux + reset"
k64f "boot linux" "boot status" | tail -1
off=$(console_size)
k64f "jtag reset" >/dev/null
echo "waiting for the Linux login on the console (${LINUX_TIMEOUT}s)"
wait_console "$off" "$LINUX_TIMEOUT" "raspberrypi login:" ||
	die "no Linux login on $CONSOLE_LOG within ${LINUX_TIMEOUT}s"
echo "waiting for ssh $PI_USER@$PI_HOST"
end=$((SECONDS + SSH_TIMEOUT))
until pi true 2>/dev/null; do
	[ $SECONDS -ge $end ] && die "ssh did not come up within ${SSH_TIMEOUT}s"
	sleep 3
done

# ---- checks on the Pi (nothing is written yet) ------------------------------
pi 'sudo -n true' || die "passwordless sudo is needed on the Pi"
pi "PART=$PI_PART BYTES=$BYTES bash -s" <<'REMOTE' || die "the Pi's SD card does not look as expected"
set -e
[ "$PART" = /dev/mmcblk0p3 ] || { echo "unexpected partition $PART"; exit 1; }
[ -b "$PART" ] || { echo "$PART is not a block device"; exit 1; }
[ "$(cat /sys/class/block/mmcblk0p3/partition)" = 3 ] ||
	{ echo "mmcblk0p3 is not partition 3"; exit 1; }
[ -e /sys/class/block/mmcblk0/mmcblk0p3 ] ||
	{ echo "mmcblk0p3 is not a partition of mmcblk0"; exit 1; }
if findmnt -rn -S "$PART" >/dev/null || grep -q "^$PART " /proc/swaps; then
	echo "$PART is mounted or used as swap"; exit 1
fi
have=$(sudo blockdev --getsize64 "$PART")
if [ "$BYTES" -gt "$have" ]; then
	echo "image ($BYTES bytes) is larger than $PART ($have bytes)"; exit 1
fi
[ "$(findmnt -no SOURCE /boot/firmware)" = /dev/mmcblk0p1 ] ||
	{ echo "/boot/firmware is not /dev/mmcblk0p1"; exit 1; }
[ -d /boot/firmware/EFI/BOOT ] || { echo "no /boot/firmware/EFI/BOOT"; exit 1; }
echo "ok: $PART $have bytes, unmounted; /boot/firmware is p1"
REMOTE

# ---- write the card -------------------------------------------------------
echo "writing the RedoxFS partition (streamed, gzip)"
gzip -1 -c "$FS_IMG" |
	pi "gunzip -c | sudo dd of=$PI_PART bs=1M conv=fsync status=none"
echo "copying the bootloader"
scp "${SSH_OPTS[@]}" -q "$EFI_SRC" "$PI_USER@$PI_HOST:/tmp/bootaa64.efi"
pi "sudo cp /tmp/bootaa64.efi $PI_EFI && rm -f /tmp/bootaa64.efi && sudo sync && echo 3 | sudo tee /proc/sys/vm/drop_caches >/dev/null"

got_fs=$(pi "sudo head -c $BYTES $PI_PART | sha256sum" | cut -c1-64)
got_efi=$(pi "sudo sha256sum $PI_EFI" | cut -c1-64)
if [ "$got_fs" != "$FS_SUM" ] || [ "$got_efi" != "$EFI_SUM" ]; then
	echo "redoxfs: want $FS_SUM got $got_fs"
	echo "bootloader: want $EFI_SUM got $got_efi"
	die "checksum mismatch after writing the SD card"
fi
echo "SD card updated and verified"

if [ "$LINUX_ONLY" = 1 ]; then
	echo "--linux-only: leaving the Pi in Linux"
	exit 0
fi

# ---- reset into Redox -----------------------------------------------------
echo "K64F: boot redox + reset"
k64f "boot redox" "boot status" | tail -1
off=$(console_size)
k64f "jtag reset" >/dev/null
echo "waiting up to ${BOOT_TIMEOUT}s for the Redox login or a panic"
result=0
line=$(wait_console "$off" "$BOOT_TIMEOUT" "login:|panicked|PANIC|FATAL") || result=1

echo "---- console summary ----"
console_since "$off" | awk '
	/FATAL/ { fatal = 40 }
	fatal > 0 { print; fatal--; next }
	/[Bb]ootloader|RedoxFS|Redox OS|parent disk|block device|Looking for|kernel::.*(INFO|WARN|ERROR)|panicked|PANIC/ { print }
' | grep -av "^$" | tail -150
echo "-------------------------"

if [ $result = 1 ]; then
	die "no login or panic within ${BOOT_TIMEOUT}s"
fi
case "$line" in
	*"raspberrypi login:"*)
		die "the Pi booted Linux, not Redox (check BOOT_SEL / config.txt)" ;;
	*panicked*|*PANIC*|*FATAL*)
		die "Redox panicked: $line" ;;
	*)
		echo "Redox reached the login prompt: $line" ;;
esac
