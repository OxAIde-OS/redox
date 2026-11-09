#!/usr/bin/env bash
# Boot harddrive.img under OVMF, run `shutdown --reboot` over SSH, and check
# the serial log for the reset path and a second boot.
S=${SP3_WORK:-/tmp/sp3-work}
cp ~/redoxos/redox/build/x86_64/surface-pro3/harddrive.img $S/r.img; rm -f $S/kh9
timeout 240 qemu-system-x86_64 -enable-kvm -cpu host -m 2048 -smp 2 -machine q35 -bios /usr/share/edk2/ovmf/OVMF_CODE.fd -drive file=$S/r.img,format=raw,if=none,id=d0 -device nvme,drive=d0,serial=redox -netdev user,id=n0,hostfwd=tcp:127.0.0.1:8029-:22 -device e1000,netdev=n0 -display none -serial file:$S/serial-reboot.log </dev/null &
SSHO="-o UserKnownHostsFile=$S/kh9 -o StrictHostKeyChecking=accept-new -o ConnectTimeout=5 -o BatchMode=yes -p 8029"
for n in $(seq 1 30); do sleep 4; timeout 8 ssh $SSHO root@127.0.0.1 true 2>/dev/null && break; done
echo "ssh up, rebooting"; timeout 10 ssh $SSHO root@127.0.0.1 'shutdown --reboot' 2>/dev/null
sleep 40; kill %1 2>/dev/null; wait
grep -a -E 'kreset|Reset with|BdsDxe: starting' $S/serial-reboot.log | cut -c1-120
rm -f $S/r.img
