#!/usr/bin/env bash
# Read the snapshot sp3-diag wrote to the boot stick (2 GiB in).
#   read-diag.sh ssh [HOST]   from the running SP3 over SSH (default 192.0.2.121)
#   read-diag.sh DEVICE       from the stick plugged into this PC (e.g. /dev/sdc)
# The Wi-Fi SSID is filtered out of the output (~/.config/sp3-wifi/ssid).
set -eu
filter() { if [ -f ~/.config/sp3-wifi/ssid ]; then grep -avF -f ~/.config/sp3-wifi/ssid; else cat; fi; }
if [ "${1:-}" = ssh ]; then
    host=${2:-192.0.2.121}
    o="-o BatchMode=yes -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile=${SP3_KH:-/tmp/sp3-diag-kh}"
    # Extract into a file on the SP3 and copy it: large streams through a
    # Redox pipe arrive corrupted (docs/SP3-HANDOFF.md).
    ssh $o root@$host '
        for d in $(ls /scheme); do
            case "$d" in disk.usb*) ;; *) continue ;; esac
            if [ "$(stat -c %s "/scheme/$d/0p2" 2>/dev/null)" = "1070596096" ]; then
                dd if="/scheme/$d/0" of=/tmp/rd-hdr bs=512 skip=4194304 count=1 2>/dev/null
                read -r magic len < /tmp/rd-hdr
                [ "$magic" = SP3DIAG1 ] || { echo "no snapshot on the stick"; exit 1; }
                len=$((10#$len))
                dd if="/scheme/$d/0" of=/tmp/rd-body bs=512 skip=4194305 count=$(( (len + 511) / 512 )) 2>/dev/null
                head -c "$len" /tmp/rd-body > /tmp/rd-out
                exit 0
            fi
        done; echo "boot stick not found"; exit 1'
    tmp=$(mktemp)
    scp -q $o root@$host:/tmp/rd-out "$tmp"
    filter < "$tmp"
    rm -f "$tmp"
else
    dev=$1
    hdr=$(dd if="$dev" bs=512 skip=4194304 count=1 status=none | head -c 21)
    len=$(printf '%s' "$hdr" | sed -n 's/^SP3DIAG1 0*\([0-9]*\)$/\1/p')
    [ -n "$len" ] || { echo "no snapshot on $dev"; exit 1; }
    dd if="$dev" bs=512 skip=4194305 count=$(( (len + 511) / 512 )) status=none | head -c "$len" | filter
fi
