#!/bin/bash
# Regression check for old-tracker#27: N ssh logins must not grow used memory (the kernel leaked a pinned
# grant plus map nodes per dup(fd, "") through copy_and_capture_tail: about 12 KB per login).
# usage: tools/arm/qemu-heap-leak.sh [IMAGE=build/aarch64/qemu-virt-rtbench/harddrive.img] [N=100] [MAX_KB=600]
# Needs the root login key image (config qemu-virt-rtbench). Exit 0 = pass.
cd "$(dirname "$0")/../.."
IMG=${1:-build/aarch64/qemu-virt-rtbench/harddrive.img}; N=${2:-100}; MAX=${3:-600}
P=build/aarch64/qemu-virt/qemu.pid; [ -f $P ] && kill $(cat $P) 2>/dev/null; sleep 2
tools/arm/qemu-virt.sh -i "$IMG" -b -t 1500 -s 4 >/dev/null 2>&1
for i in $(seq 1 60); do grep -aq "login:" build/aarch64/qemu-virt/serial.log 2>/dev/null && break; sleep 3; done; sleep 20
S="ssh -p 8022 -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=20 root@127.0.0.1"
used() { timeout 40 $S 'free | tail -1' 2>&1 | tail -1 | tr -s ' ' | cut -d' ' -f3; }
for i in $(seq 1 10); do timeout 40 $S true; done   # warm up caches
before=$(used)
for i in $(seq 1 "$N"); do timeout 40 $S true; done
sleep 3
after=$(used)
echo "used KB: before=$before after_${N}_ssh_logins=$after growth=$((after-before)) (limit $MAX)"
[ -f $P ] && kill $(cat $P) 2>/dev/null
[ -n "$before" ] && [ -n "$after" ] && [ $((after - before)) -le $MAX ]
