#!/bin/bash
# One Ultra96-V2 test cycle: build the ultra96v2 image, reset the board over
# JTAG (it boots PetaLinux from SD), write the RedoxFS partition and the live
# bootloader to the SD card from PetaLinux, then boot Redox once from U-Boot.
# The console is logged by conserver/uartlog to ~/serial-logs/u96.log.
#
#   tools/arm/u96-cycle.sh [--no-build]
#   BOOT=disk tools/arm/u96-cycle.sh   root filesystem on the SD card (sdhcid)
#                                      instead of the live image in RAM
#
# Needs: the SD card's p3 at sector 12584960 (6145 MiB), an HTTP server
# serving ~/redoxos-arm/serve on :8099, xsdb from the PetaLinux install.
# Refuses to run when a fork checkout has commits the server doesn't have:
# a fetching build resets the checkout to origin and drops them.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
SERVE=${SERVE:-$HOME/redoxos-arm/serve}
XSDB=${XSDB:-/var/storage/petalinux/2026.1/components/xsct/bin/xsdb}
PC_IP=${PC_IP:-192.0.2.120}
U96_IP=${U96_IP:-192.0.2.182}
OUT=$ROOT/build/aarch64/ultra96v2

for r in kernel relibc bootloader redoxfs; do
	src=$ROOT/recipes/core/$r/source
	head=$(git -C "$src" rev-parse HEAD)
	remote=$(git -C "$src" ls-remote fork "refs/heads/$(git -C "$src" rev-parse --abbrev-ref HEAD)" 2>/dev/null | cut -f1)
	if [ "$head" != "$remote" ]; then
		echo "$r: HEAD $head is not what the server has ($remote): push first"
		exit 1
	fi
done

if [ "${1:-}" != "--no-build" ]; then
	rm -f "$OUT/repo.tag" "$OUT/harddrive.img"
	(cd "$ROOT" && make all CONFIG_NAME=ultra96v2 > "$OUT.build.log" 2>&1) || {
		echo "build failed: $OUT.build.log"; exit 1; }
fi
mkdir -p "$SERVE"
# RedoxFS partition of the image (GPT entry 3: sectors 4096..522239)
dd if="$OUT/harddrive.img" of="$SERVE/u96-redoxfs.img" bs=512 skip=4096 count=518144 status=none
case "${BOOT:-live}" in
	live) efi=bootloader-live.efi ;;
	disk) efi=bootloader.efi ;;
	*) echo "BOOT must be live or disk"; exit 1 ;;
esac
cp "$ROOT/recipes/core/bootloader/target/aarch64-unknown-redox/stage/usr/lib/boot/$efi" \
	"$SERVE/bootaa64.efi"
(cd "$SERVE" && sha256sum u96-redoxfs.img bootaa64.efi > SHA256SUMS)
pgrep -f "http.server 8099" >/dev/null || \
	(cd "$SERVE" && nohup python3 -m http.server 8099 --bind 0.0.0.0 >/dev/null 2>&1 &)

tcl=$(mktemp --suffix .tcl)
trap 'rm -f "$tcl"' EXIT
# rst -system with the debugger attached can leave A53 #0 in "Reset Catch"
# (halted at the reset vector, so FSBL/U-Boot never run): resume every core.
cat > "$tcl" <<'TCL'
connect
after 3000
targets -set -nocase -filter {name =~ "*PSU*"}
rst -system
after 2000
foreach id [targets -filter {name =~ "*Cortex-A53*"} -target-properties] {
  catch {targets -set [dict get $id target_id]; con}
}
after 1000
puts [targets]
TCL
timeout 90 "$XSDB" "$tcl" 2>&1 | grep "Cortex-A53" || true
echo "board reset; waiting for PetaLinux"
sleep 15
end=$((SECONDS + 240))
until ping -c1 -W2 "$U96_IP" >/dev/null 2>&1; do
	[ $SECONDS -ge $end ] && { echo "PetaLinux did not come up within 4 min"; exit 1; }
	sleep 3
done
sleep 20

res=$(U96_TIMEOUT=400 "$ROOT/tools/arm/u96-run.py" \
	"H=http://$PC_IP:8099" 'B=/run/media/boot-mmcblk0p1' \
	'wget -q -O $B/redox/bootaa64.efi $H/bootaa64.efi && sha256sum $B/redox/bootaa64.efi' \
	'wget -q -O - $H/u96-redoxfs.img | dd of=/dev/mmcblk0 bs=1M seek=6145' \
	'sync; echo 3 > /proc/sys/vm/drop_caches' \
	'dd if=/dev/mmcblk0 bs=1M skip=6145 count=253 | sha256sum' 2>&1 | grep -E "^[0-9a-f]{64}" | cut -c1-64)
want=$(cut -c1-64 "$SERVE/SHA256SUMS" | sort)
got=$(echo "$res" | sort)
if [ "$want" != "$got" ]; then
	echo "checksum mismatch after writing the SD card"; echo "want: $want"; echo "got:  $got"; exit 1
fi
echo "SD card updated and verified"
"$ROOT/tools/arm/u96-boot-redox.py" | tail -1
