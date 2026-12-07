#!/bin/bash
# Regression check for old-tracker#27: N ssh logins and N in-guest `bash -c true` must not leave live kernel
# pipes behind (pipe_subcribers in /scheme/sys/stat counts the entries of the kernel's PIPES map).
# usage: tools/arm/qemu-pipe-leak.sh [IMAGE=build/aarch64/qemu-virt-rtbench/harddrive.img] [N=40]
# Needs the root login key image (config qemu-virt-rtbench). Exit 0 = pass (growth <= 5).
cd "$(dirname "$0")/../.."
IMG=${1:-build/aarch64/qemu-virt-rtbench/harddrive.img}; N=${2:-40}
P=build/aarch64/qemu-virt/qemu.pid; [ -f $P ] && kill $(cat $P) 2>/dev/null; sleep 2
tools/arm/qemu-virt.sh -i "$IMG" -b -t 1500 -s 4 >/dev/null 2>&1
for i in $(seq 1 60); do grep -aq "login:" build/aarch64/qemu-virt/serial.log 2>/dev/null && break; sleep 3; done; sleep 20
S="ssh -p 8022 -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=20 root@127.0.0.1"
pipes() { timeout 40 $S 'grep "^pipe_subcribers" /scheme/sys/stat' 2>&1 | tail -1 | tr -dc 0-9; }
before=$(pipes)
for i in $(seq 1 "$N"); do timeout 40 $S true; done
mid=$(pipes)
timeout 200 $S "i=0; while [ \$i -lt $N ]; do bash -c true; i=\$((i+1)); done"
after=$(pipes)
echo "live pipes: before=$before after_${N}_ssh_logins=$mid after_${N}_bash_runs=$after"
[ -f $P ] && kill $(cat $P) 2>/dev/null
[ -n "$before" ] && [ -n "$after" ] && [ $((after - before)) -le 5 ]
