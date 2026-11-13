#!/usr/bin/env bash
# Flash the live ISO onto the passed-through stick from inside a Redox VM,
# driven only over the serial console (no SSH).
set -u
S=${SP3_WORK:-/tmp/sp3-work}
R=~/redoxos/redox/build/x86_64/surface-pro3
ISOHASH=$(sha256sum $R/redox-live.iso | cut -c1-16)
# The stick (SanDisk Ultra Fit 0781:5583): its bus/address change on replug.
read -r BUS ADDR < <(lsusb -d 0781:5583 | sed -E 's/^Bus 0*([0-9]+) Device 0*([0-9]+).*/\1 \2/' | head -1)
[ -n "${BUS:-}" ] || { echo "stick 0781:5583 not found"; exit 1; }
echo "stick at bus $BUS addr $ADDR"
echo "ISO hash $ISOHASH (size $(stat -c %s $R/redox-live.iso))"
cp $R/harddrive.img $S/fl.img; cp $R/redox-live.iso $S/fl.iso
LOG=$S/serial-flash.log; FIFO=$S/flash.fifo
rm -f $FIFO; mkfifo $FIFO
exec 3<>$FIFO
timeout 1800 qemu-system-x86_64 -enable-kvm -cpu host -m 3072 -smp 4 -machine q35 -bios /usr/share/edk2/ovmf/OVMF_CODE.fd -drive file=$S/fl.img,format=raw,if=none,id=d0 -device nvme,drive=d0,serial=redox,bootindex=0,addr=0x2 -device qemu-xhci,id=xhci,addr=0x3 -device usb-host,bus=xhci.0,hostbus=$BUS,hostaddr=$ADDR -device usb-kbd,bus=xhci.0 -net none -drive file=$S/fl.iso,format=raw,if=none,id=iso,readonly=on -device nvme,drive=iso,serial=iso,addr=0x5 -display none -serial stdio <&3 2>&1 | sed -u 's/\x1b\[[0-9;?]*[a-zA-Z]//g' > $LOG &
QPID=$!
# $! is the sed at the end of the pipeline; kill QEMU itself by its image.
killvm() { kill $(ps -C qemu-system-x86_64 -o pid=,args= | awk -v img="$S/fl.img" 'index($0, img) {print $1}') 2>/dev/null; kill $QPID 2>/dev/null; }
send() { printf '%s\r' "$1" >&3; }
wait_for() { # pattern, seconds
    for i in $(seq 1 "$2"); do grep -a -q -- "$1" $LOG 2>/dev/null && return 0; sleep 1; done; return 1; }
# Press Enter at the bootloader's resolution menu until the kernel starts.
for i in $(seq 1 30); do
    sleep 3
    grep -a -q "Redox OS starting\|kernel::" $LOG 2>/dev/null && break
    grep -a -q "Arrow keys and enter" $LOG 2>/dev/null && printf '\r' >&3
done
wait_for "redox login:" 240 || { echo "no login prompt"; killvm; exit 1; }
wait_for "disk.usb-usb" 60 || true
sleep 20   # let boot services settle
send root; sleep 3; send password; sleep 5; send bash; sleep 3
# Markers are split with "" so the echoed command line doesn't match them.
CMD=${FLASH_CMD:-'iso=/scheme/disk.pci-0000-00-05.0-nvme/1; usb=/scheme/disk.usb-usb.pci-0000-00-03.0_xhci+1-scsi/0; ls $usb && time dd if=$iso of=$usb bs=65536 count=16384 conv=notrunc; echo FL""ASH-WROTE rc=$?; echo "STICK""HASH skipped"'}
send "$CMD"
if wait_for "STICKHASH [0-9a-z]" 1500; then
    grep -a -E "FLASH-WROTE rc|bytes .* copied" $LOG | grep -v "echo" | tail -2
    grep -a -E "^real" $LOG | tail -1
    grep -a -q "FLASH-WROTE rc=0" $LOG && echo "write ok (no read-back; boot test verifies)" || echo "WRITE FAILED"
    echo DONE
else
    echo "flash did not finish"; tail -5 $LOG
fi
send 'shutdown'; sleep 5; killvm; wait $QPID 2>/dev/null
exec 3>&-; rm -f $FIFO $S/fl.img $S/fl.iso
