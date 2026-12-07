#!/bin/bash
# Regression check for old-tracker#22 follow-up: N aborted connections (nc -z: connect, close without reading)
# to sshd, then ssh must still work (the listener must not be lost).
# usage: tools/arm/qemu-abort-connects.sh [IMAGE=build/aarch64/qemu-virt-rtbench/harddrive.img] [N=60]
# Needs the root login key image (config qemu-virt-rtbench). Exit 0 = pass.
cd "$(dirname "$0")/../.."
IMG=${1:-build/aarch64/qemu-virt-rtbench/harddrive.img}; N=${2:-60}
P=build/aarch64/qemu-virt/qemu.pid; [ -f $P ] && kill $(cat $P) 2>/dev/null; sleep 2
tools/arm/qemu-virt.sh -i "$IMG" -b -t 1500 -s 4 >/dev/null 2>&1
for i in $(seq 1 60); do grep -aq "login:" build/aarch64/qemu-virt/serial.log 2>/dev/null && break; sleep 3; done; sleep 15
S="ssh -p 8022 -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=20 root@127.0.0.1"
before=$(timeout 40 $S 'echo ok' 2>&1 | tail -1)
for i in $(seq 1 "$N"); do nc -z -w 2 127.0.0.1 8022; done
sleep 3
after=$(timeout 40 $S 'echo ok' 2>&1 | tail -1)
echo "before=$before after_${N}_aborted_connects=$after"
[ -f $P ] && kill $(cat $P) 2>/dev/null
[ "$before" = ok ] && [ "$after" = ok ]
