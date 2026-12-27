#!/usr/bin/env bash
# Write the live ISO to the SP3's boot stick over SSH, 64 MiB at a time.
S=${SP3_WORK:-/tmp/sp3-work}
ISO=$S/flash.iso
# Hub port varies with the slot used: check `ls /scheme | grep disk`.
DEV=${SP3_DISK:-/scheme/disk.usb-usb.pci-0000-00-14.0_xhci+10.2-scsi/0}
SSH="ssh -o UserKnownHostsFile=${SP3_KH:-$S/khsp3} -o ConnectTimeout=10 -o BatchMode=yes root@${SP3_HOST:-192.0.2.234}"
first=${1:-0}; last=${2:-$(( $(stat -c %s $ISO) / 67108864 - 1 ))}
for i in $(seq $first $last); do
    t=$(date +%s)
    want=$(dd if=$ISO bs=1M skip=$((i*64)) count=64 status=none | sha256sum | cut -c1-16)
    got=$(dd if=$ISO bs=1M skip=$((i*64)) count=64 status=none | zstd -3 -q -c | timeout 600 $SSH "zstd -d -q -c > /tmp/chunk && sha256sum /tmp/chunk | cut -c1-16" 2>/dev/null)
    if [ "$got" != "$want" ]; then echo "chunk $i: transfer hash mismatch ($got vs $want), stopping"; exit 1; fi
    w=$(timeout 600 $SSH "dd if=/tmp/chunk of=$DEV bs=65536 seek=$((i*1024)) conv=notrunc 2>&1 | tail -1; rm -f /tmp/chunk" 2>/dev/null)
    case "$w" in *copied*) ;; *) echo "chunk $i: write FAILED: $w"; exit 1 ;; esac
    sleep 10
    echo "chunk $i/$last ok in $(( $(date +%s) - t ))s: $w"
done
echo "ALL WRITTEN"
