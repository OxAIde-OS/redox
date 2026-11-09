#!/usr/bin/env bash
devnum_of() { for d in /sys/bus/usb/devices/*; do [ -f $d/idVendor ] && [ "$(cat $d/idVendor):$(cat $d/idProduct)" = "$1" ] && { cat $d/devnum; return; }; done; }
S=${SP3_WORK:-/tmp/sp3-work}
cd ~/redoxos/redox && rm -f build/x86_64/surface-pro3/redox-live.iso && make live > ../build-live.log 2>&1 || { echo "live build failed"; exit 1; }
for p in $(lsblk -nro NAME,MOUNTPOINTS /dev/sda 2>/dev/null | awk '$2!=""{print $1}'); do udisksctl unmount -b /dev/$p; done
STICK=$(devnum_of 0781:5583); sed -i "s/hostbus=2,hostaddr=[0-9]*/hostbus=2,hostaddr=$STICK/" $S/run-flash.sh
bash $S/run-flash.sh
echo "== boot test"
STICK=$(devnum_of 0781:5583); ASIX=$(devnum_of 0b95:1790); NET=""; [ -n "$ASIX" ] && NET="-device usb-host,bus=xhci.0,hostbus=2,hostaddr=$ASIX"
(sleep 12; printf '\r'; sleep 150) | timeout 165 qemu-system-x86_64 -enable-kvm -cpu host -m 4096 -smp 4 -machine q35 -bios /usr/share/edk2/ovmf/OVMF_CODE.fd -device qemu-xhci,id=xhci -device usb-host,bus=xhci.0,hostbus=2,hostaddr=$STICK,bootindex=0 $NET -device usb-kbd,bus=xhci.0 -audiodev none,id=snd0 -device ich9-intel-hda -device hda-output,audiodev=snd0 -net none -display none -serial stdio 2>&1 | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g' > $S/serial-final.log
grep -a -o -E "BdsDxe: starting Boot[0-9]+ \"[^\"]*\"|live: 1021/1021 MiB|INCORRECT HASH.*|panicked at [^:]*|audiohw registered|Polling mode: controller interrupts left disabled|BIOS handoff: [^\n]*|Connect with:  ssh user@[0-9.]*|link up after [^:]*" $S/serial-final.log | sort -u
echo "login: $(grep -a -c 'redox login' $S/serial-final.log)"
