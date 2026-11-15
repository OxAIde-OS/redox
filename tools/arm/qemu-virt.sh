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
#     -n          no network
#     -x ARGS     extra QEMU arguments (quoted)
#
# Network: QEMU user networking, guest SSH on host port 8022, virtio-net.
# Disk: the image copied to a scratch file first (the build output stays pristine).
# Firmware: edk2 AAVMF (Redox's bootloader.efi reads the DTB from the EFI tables).
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT=$ROOT/build/aarch64/qemu-virt
IMG=$OUT/harddrive.img; SMP=2; MEM=2048; GDB=""; BG=""; TMO=""; DBG=""; NET=1; EXTRA=""
while getopts "i:s:m:gGbt:d:nx:h" o; do case $o in
	i) IMG=$OPTARG;; s) SMP=$OPTARG;; m) MEM=$OPTARG;; g) GDB="-gdb tcp::1234";; G) GDB="-gdb tcp::1234 -S";;
	b) BG=1;; t) TMO=$OPTARG;; d) DBG="-d $OPTARG -D $OUT/qemu-debug.log";; n) NET="";; x) EXTRA=$OPTARG;;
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

ARGS=(-machine virt,gic-version=3 -cpu max -smp "$SMP" -m "$MEM"
	-drive if=pflash,format=raw,readonly=on,file="$FW"
	-drive if=pflash,format=raw,file="$VARS"
	-drive file="$RUN",format=raw,if=none,id=hd0 -device virtio-blk-pci,drive=hd0
	-device qemu-xhci -device usb-kbd
	-vga none -display none)
if [ -n "$NET" ]; then
	ARGS+=(-netdev user,id=net0,hostfwd=tcp::8022-:22 -device virtio-net-pci,netdev=net0
		-object filter-dump,id=f0,netdev=net0,file="$OUT/network.pcap")
fi
# shellcheck disable=SC2206
ARGS+=($GDB $DBG $EXTRA)

if [ -z "$BG" ]; then
	exec qemu-system-aarch64 "${ARGS[@]}" -serial mon:stdio
fi

rm -f "$OUT/serial.sock" "$OUT/monitor.sock" "$OUT/serial.log"
qemu-system-aarch64 "${ARGS[@]}" \
	-chardev socket,id=ser0,path="$OUT/serial.sock",server=on,wait=off,logfile="$OUT/serial.log" \
	-serial chardev:ser0 \
	-monitor unix:"$OUT/monitor.sock",server,nowait \
	-pidfile "$OUT/qemu.pid" -daemonize
echo "QEMU pid $(cat "$OUT/qemu.pid"); serial log $OUT/serial.log"
if [ -n "$TMO" ]; then
	( sleep "$TMO"; kill "$(cat "$OUT/qemu.pid")" 2>/dev/null ) >/dev/null 2>&1 &
fi
