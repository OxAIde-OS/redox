#!/usr/bin/env bash
# usage: nettest.sh <label> <extra qemu args...>
S=${SP3_WORK:-/tmp/sp3-work}
L=$1; shift
cp ~/redoxos/redox/build/x86_64/surface-pro3/harddrive.img $S/r.img; rm -f $S/kh9
(sleep 10; printf '\r'; sleep 300) | timeout 310 qemu-system-x86_64 -enable-kvm -cpu host -m 3072 -smp 4 -machine q35 -bios /usr/share/edk2/ovmf/OVMF_CODE.fd -drive file=$S/r.img,format=raw,if=none,id=d0 -device nvme,drive=d0,serial=redox,bootindex=0,addr=0x2 "$@" -netdev user,id=n0,hostfwd=tcp:127.0.0.1:8029-:22 -device e1000,netdev=n0,addr=0x4 -display none -serial stdio 2>&1 | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g' > $S/serial-$L.log &
SSHO="-o UserKnownHostsFile=$S/kh9 -o StrictHostKeyChecking=accept-new -o ConnectTimeout=8 -o BatchMode=yes -p 8029"
ok=0; for i in $(seq 1 24); do sleep 5; timeout 15 ssh $SSHO root@127.0.0.1 true 2>/dev/null && { ok=1; break; }; done
echo "$L: first login $([ $ok = 1 ] && echo "ok after $((i*5))s" || echo FAILED)"
good=0; for n in 1 2 3; do t=$(date +%s); r=$(timeout 60 ssh $SSHO root@127.0.0.1 "echo ok" 2>&1 | tail -1); echo "  try $n: [$r] $(( $(date +%s) - t ))s"; done
echo "$L: $good/5 follow-up logins ok"
wait; rm -f $S/r.img
