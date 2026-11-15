#!/bin/bash
# Run the aarch64 Redox image in QEMU `virt` for first-level debugging.
#
#   tools/arm/qemu-virt.sh [options]
#     -i IMAGE    disk image (default build/aarch64/qemu-virt/harddrive.img)
#     -s N        CPUs (default 2)           -m MB   RAM (default 2048)
#     -g          gdb stub on tcp::1234       -G      same, and wait for gdb before running
#     -b          background: serial -> build/aarch64/qemu-virt/serial.log and a socket
#                 (serial.sock, attach with `socat - UNIX-CONNECT:<sock>`), monitor on
#                 monitor.sock, pid in qemu.pid. Default: serial + monitor on this terminal
#                 (Ctrl-A x quits, Ctrl-A c toggles the monitor).
#     -t SECS     with -b: stop QEMU after SECS
#     -d FLAGS    QEMU -d logging (e.g. int,guest_errors) to qemu-debug.log
#     -n          no network          -u      no USB (qemu-xhci + keyboard)
#     -x ARGS     extra QEMU arguments (quoted)
#
# GIC: v2 by default (Redox SMP works there); GIC=3 in the environment for v3.
# Device tree by default (acpi=off), like the U-Boot boards; ACPI=on for edk2 ACPI tables
# (pcid cannot route PCI INTx from ACPI on ARM yet).
# Disk: NVMe (virtio-blk needs MSI-X, which Redox does not implement on aarch64 yet).
# Network: QEMU user networking, guest SSH on host port 8022, e1000 (INTx; virtio-net needs MSI-X).
# Disk: the image copied to a scratch file first (the build output stays pristine).
# Firmware: edk2 AAVMF (Redox's bootloader.efi reads the DTB from the EFI tables).
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT=$ROOT/build/aarch64/qemu-virt
IMG=$OUT/harddrive.img; SMP=2; MEM=2048; GDB=""; BG=""; TMO=""; DBG=""; NET=1; EXTRA=""; USB=1
while getopts "i:s:m:gGbt:d:nux:h" o; do case $o in
	i) IMG=$OPTARG;; s) SMP=$OPTARG;; m) MEM=$OPTARG;; g) GDB="-gdb tcp::1234";; G) GDB="-gdb tcp::1234 -S";;
	b) BG=1;; t) TMO=$OPTARG;; d) DBG="-d $OPTARG -D $OUT/qemu-debug.log";; n) NET="";; u) USB="";; x) EXTRA=$OPTARG;;
	*) sed -n '2,20p' "$0"; exit 1;; esac; done

FW=""
for f in /usr/share/AAVMF/AAVMF_CODE.fd /usr/share/edk2/aarch64/QEMU_EFI.fd /usr/share/qemu/edk2-aarch64-code.fd; do
	[ -f "$f" ] && { FW=$f; break; }; done
[ -n "$FW" ] || { echo "no aarch64 UEFI firmware found"; exit 1; }
[ -f "$IMG" ] || { echo "no image $IMG (run make all)"; exit 1; }

RUN=$OUT/run.img
cp --reflink=auto "$IMG" "$RUN"
# AAVMF needs a writable 64 MiB variable store in pflash 1
VARS=$OUT/vars.fd
[ -f "$VARS" ] || { if [ -f /usr/share/AAVMF/AAVMF_VARS.fd ]; then cp /usr/share/AAVMF/AAVMF_VARS.fd "$VARS"; else truncate -s 64M "$VARS"; fi; }

ARGS=(-machine virt,gic-version=${GIC:-2},acpi=${ACPI:-off} -cpu ${CPU:-max,pauth-impdef=on} -smp "$SMP" -m "$MEM"
	-drive if=pflash,format=raw,readonly=on,file="$FW"
	-drive if=pflash,format=raw,file="$VARS"
	-drive file="$RUN",format=raw,if=none,id=hd0 -device nvme,drive=hd0,serial=REDOX0
	-vga none -display none)
[ -n "$USB" ] && ARGS+=(-device qemu-xhci -device usb-kbd)
if [ -n "$NET" ]; then
	ARGS+=(-netdev user,id=net0,hostfwd=tcp::8022-:22 -device e1000,netdev=net0
		-object filter-dump,id=f0,netdev=net0,file="$OUT/network.pcap")
fi
# shellcheck disable=SC2206
ARGS+=($GDB $DBG $EXTRA)

if [ -z "$BG" ]; then
	exec qemu-system-aarch64 "${ARGS[@]}" -serial mon:stdio
fi

if [ -f "$OUT/qemu.pid" ] && kill -0 "$(cat "$OUT/qemu.pid")" 2>/dev/null; then
	echo "QEMU already running (pid $(cat "$OUT/qemu.pid")); stop it first"; exit 1; fi
rm -f "$OUT/serial.sock" "$OUT/monitor.sock" "$OUT/serial.log"
qemu-system-aarch64 "${ARGS[@]}" \
	-chardev socket,id=ser0,path="$OUT/serial.sock",server=on,wait=off,logfile="$OUT/serial.log" \
	-serial chardev:ser0 \
	-monitor unix:"$OUT/monitor.sock",server,nowait \
	-pidfile "$OUT/qemu.pid" -daemonize
PID=$(cat "$OUT/qemu.pid")
echo "QEMU pid $PID; serial log $OUT/serial.log"
if [ -n "$TMO" ]; then
	# the pid is fixed now: a later run's QEMU must not be killed by this timer
	( sleep "$TMO"; [ "$(cat "$OUT/qemu.pid" 2>/dev/null)" = "$PID" ] && kill "$PID" 2>/dev/null ) >/dev/null 2>&1 &
fi
