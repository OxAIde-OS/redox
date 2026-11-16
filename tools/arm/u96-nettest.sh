#!/usr/bin/env bash
# Network benchmark against Redox on the Ultra96: ping, 8 MiB scp up and down
# with SHA-256 checks, then the netstack and lan75xxd stats lines logged on
# the serial console during the run (diff the cumulative counters).
#   tools/arm/u96-nettest.sh [label]
set -u
HOST=${U96_HOST:-192.0.2.182}
S=/tmp/claude-1000/u96-nettest; mkdir -p "$S"
KH=$S/known_hosts; rm -f "$KH"
O=(-o BatchMode=yes -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile="$KH")
F=$S/net8.bin; [ -f "$F" ] || head -c 8388608 /dev/urandom > "$F"
WANT=$(sha256sum "$F" | cut -c1-16)
LOG=~/serial-logs/u96.log
mark() { grep -a -c "" "$LOG"; }
waitstats() { local n0; n0=$(grep -a -c "$1.*stats" "$LOG"); local end=$((SECONDS+40)); until [ "$(grep -a -c "$1.*stats" "$LOG")" -gt "$n0" ] || [ $SECONDS -ge $end ]; do sleep 2; done; }
echo "== ${1:-run} $(date +%T)"
timeout 20 ssh "${O[@]}" root@"$HOST" true 2>/dev/null
waitstats netstack; L0=$(mark)
ping -c 30 -i 0.2 -s 1400 -W 2 "$HOST" | tail -1
t0=$(date +%s.%N); timeout 600 scp -q "${O[@]}" "$F" root@"$HOST":/tmp/net8.bin; t1=$(date +%s.%N)
echo "upload   $(echo "scale=2; 8/($t1-$t0)" | bc) MiB/s"
GOT=$(timeout 60 ssh "${O[@]}" root@"$HOST" sha256sum /tmp/net8.bin | cut -c1-16)
t0=$(date +%s.%N); timeout 600 scp -q "${O[@]}" root@"$HOST":/tmp/net8.bin "$S/back"; t1=$(date +%s.%N)
echo "download $(echo "scale=2; 8/($t1-$t0)" | bc) MiB/s"
BACK=$(sha256sum "$S/back" | cut -c1-16); rm -f "$S/back"
[ "$GOT" = "$WANT" ] && [ "$BACK" = "$WANT" ] && echo "checksums ok" || echo "CHECKSUM MISMATCH: want $WANT up $GOT down $BACK"
waitstats netstack
tail -n +"$L0" "$LOG" | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g' | grep -a -E "stats: wakes|lan75xxd.*stats" | sed 's/^.*stats: /stats: /' | tail -4
