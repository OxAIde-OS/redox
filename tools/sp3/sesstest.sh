#!/usr/bin/env bash
# usage: sesstest.sh <smp> <mem>
S=${SP3_WORK:-/tmp/sp3-work}
cp ~/redoxos/redox/build/x86_64/surface-pro3/harddrive.img $S/r.img; rm -f $S/kh9
(sleep 10; printf '\r'; sleep 140) | timeout 150 qemu-system-x86_64 -enable-kvm -cpu host -m $2 -smp $1 -machine q35 -bios /usr/share/edk2/ovmf/OVMF_CODE.fd -drive file=$S/r.img,format=raw,if=none,id=d0 -device nvme,drive=d0,serial=redox -netdev user,id=n0,hostfwd=tcp:127.0.0.1:8029-:22 -device e1000,netdev=n0 -display none -serial stdio > $S/serial-s$1.log 2>&1 &
sleep 55
SSHO="-o UserKnownHostsFile=$S/kh9 -o StrictHostKeyChecking=accept-new -o ConnectTimeout=8 -o BatchMode=yes -p 8029"
r=""; for n in 1 2 3 4; do t=$(date +%s); o=$(timeout 30 ssh $SSHO root@127.0.0.1 'echo ok' 2>/dev/null); r="$r [$o $(( $(date +%s) - t ))s]"; done
echo "smp $1 mem $2:$r"; wait; rm -f $S/r.img
