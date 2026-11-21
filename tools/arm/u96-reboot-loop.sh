#!/usr/bin/env bash
# Reboot Redox on the Ultra96 N times (no redeploy: the image on the SD card
# stays) and check that USB Ethernet (lan75xxd) comes up each time. Reboots
# over the serial console (works without network), boots Redox from U-Boot.
# On a failure, saves the boot's console log to logs/u96-boot-fail-<n>.log.
#   tools/arm/u96-reboot-loop.sh [N]   (STOP_ON_FAIL=1: stop at the first failure and save `ps`)
set -u
N=${1:-10}
cd "$(dirname "$0")/../.."
LOG=~/serial-logs/u96.log
pass=0; fail=0
for i in $(seq 1 "$N"); do
    U96_TIMEOUT=20 timeout 60 python3 tools/arm/u96-redox-run.py 'shutdown -r' >/dev/null 2>&1
    sleep 3
    ok=0
    for try in 1 2 3; do
        timeout 600 python3 tools/arm/u96-boot-redox.py >/dev/null 2>&1 && { ok=1; break; }
    done
    L=$(grep -n "bootefi 0x8000000" "$LOG" | tail -1 | cut -d: -f1)
    end=$((SECONDS+240))
    until [ $SECONDS -ge $end ] || tail -n +"$L" "$LOG" | grep -a -q "login:"; do sleep 3; done
    # lan75xxd prints its first line within a second of being loaded
    end=$((SECONDS+60))
    until [ $SECONDS -ge $end ] || tail -n +"$L" "$LOG" | grep -a -q "lan75xxd.*link up"; do sleep 3; done
    if tail -n +"$L" "$LOG" | grep -a -q "lan75xxd.*link up"; then
        pass=$((pass+1)); echo "boot $i: ok"
    else
        fail=$((fail+1)); f=../logs/u96-boot-fail-$i.log
        tail -n +"$L" "$LOG" | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g' > "$f"
        echo "boot $i: NO ETHERNET (bootefi=$ok) -> $f"
        if [ -n "${STOP_ON_FAIL:-}" ]; then
            # Process list over serial (no network on a failed boot)
            U96_TIMEOUT=30 timeout 90 python3 tools/arm/u96-redox-run.py 'ps' > "${f%.log}-ps.txt" 2>&1
            echo "process list -> ${f%.log}-ps.txt"; break
        fi
        tail -n +"$L" "$LOG" | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g' | grep -a -E "LAN75xx|lan75xxd|usbhubd.*1\.1|panicked" | cut -c58-200 | tail -5
    fi
done
echo "summary: $pass ok, $fail without Ethernet, of $N boots"
