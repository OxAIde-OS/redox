#!/usr/bin/env bash
# usage: multitest.sh label -> hub (kbd + stick) plus kbd, mouse, tablet on root ports
S=${SP3_WORK:-/tmp/sp3-work}
cp ~/redoxos/redox/build/x86_64/surface-pro3/harddrive.img $S/k-$1.img; truncate -s 1G $S/stick-$1.img
(sleep 10; printf '\r'; sleep 35) | timeout 50 qemu-system-x86_64 -enable-kvm -cpu host -m 2048 -smp 2 -machine q35 -bios /usr/share/edk2/ovmf/OVMF_CODE.fd -drive file=$S/k-$1.img,format=raw,if=none,id=d0 -device nvme,drive=d0,serial=redox,bootindex=0 -device qemu-xhci,id=x,addr=0x14,p2=8,p3=8 -device usb-hub,bus=x.0,port=1 -device usb-kbd,bus=x.0,port=1.1 -drive file=$S/stick-$1.img,format=raw,if=none,id=u0 -device usb-storage,drive=u0,bus=x.0,port=1.2 -device usb-kbd,bus=x.0,port=2 -device usb-mouse,bus=x.0,port=3 -device usb-tablet,bus=x.0,port=4 -net none -display none -serial stdio 2>&1 | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g' > $S/serial-multi-$1.log
rm -f $S/k-$1.img $S/stick-$1.img
echo "$1: hid=$(grep -a -c 'reading reports' $S/serial-multi-$1.log) scsi=$(grep -a -c 'SCSI initialized' $S/serial-multi-$1.log) stuck=$(grep -a -c 'request stuck' $S/serial-multi-$1.log)"
