#!/usr/bin/env bash
# Unattended A/B deploy & promote tool for the NXP FRWY-LS1046A.
#
# Card MBR layout (see docs/ARM-LS1046A.md):
#   p1 (0p0, 0xef): 256 MiB FAT32 ESP (EFI/BOOT/BOOTAA64.EFI, EFI/redox/test.efi, dtb)
#   p2 (0p1, 0x83):   1 GiB GOOD RedoxFS slot
#   p3 (0p2, 0x83):   1 GiB TEST RedoxFS slot
#   p4 (0p3, 0x83): rest of the card, DATA RedoxFS (never written by this tool)
#   bootstate: the ESP file EFI/redox/bootstate ("RAB1<state><tries>\n"), see BS_SEEK below
#
# Usage:
#   tools/arm/ls1046a-ab-deploy.sh [--image PATH] [--host IP] [--no-reboot]
#   tools/arm/ls1046a-ab-deploy.sh --promote [--image PATH] [--host IP]
#   tools/arm/ls1046a-ab-deploy.sh --status [--host IP]
#
# Normal flow writes the new RedoxFS partition slice to TEST (0p2) over SSH in
# zstd-compressed, sha256-verified chunks (modelled on SP3 tools/sp3/ssh-flash.sh),
# arms bootstate RAB111 (TEST_TRY, tries=1), triggers PSCI reboot, waits for SSH,
# and reports whether TEST confirmed healthy (RAB120) or fell back to GOOD (RAB100).
# If SSH is unreachable before deploy starts, falls back to tools/arm/ls1046a-deploy.py.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
HOST="${LS1046A_HOST:?set LS1046A_HOST to the board address}"
IMAGE="${LS1046A_IMAGE:-$ROOT/build/aarch64/ls1046a/harddrive.img}"
CHUNK_MIB=32
MODE="deploy"
REBOOT=1
LAST_TEST_FILE="${LS1046A_WORKDIR:-$HOME/ls1046a}/.last-test-img"

DEV_GOOD="/scheme/disk.sdhci-1560000/0p1"
DEV_TEST="/scheme/disk.sdhci-1560000/0p2"
# Bootstate record = data sector of the ESP file EFI/redox/bootstate, reached through the raw ESP device at sector
# BS_SEEK (printed by tools/arm/ls1046a-relayout.py). The DATA partition (0p3) is never written by this tool.
DEV_STATE="/scheme/disk.sdhci-1560000/0p0"
BS_SEEK="${BS_SEEK:-8946}"

SSH_OPTS=(-o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=20)
SSH_CMD=(ssh "${SSH_OPTS[@]}" "root@$HOST")

while [ $# -gt 0 ]; do
  case "$1" in
    --image) IMAGE="$2"; shift 2 ;;
    --host) HOST="$2"; SSH_CMD=(ssh "${SSH_OPTS[@]}" "root@$HOST"); shift 2 ;;
    --no-reboot) REBOOT=0; shift ;;
    --promote) MODE="promote"; shift ;;
    --status) MODE="status"; shift ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) echo "Unknown arg: $1" >&2; exit 2 ;;
  esac
done

read_state() {
  "${SSH_CMD[@]}" "dd if=$DEV_STATE bs=512 skip=$BS_SEEK count=1 2>/dev/null | head -c 7" 2>/dev/null | tr -d '\0\r\n'
}

stream_redoxfs() {
  local img="$1" dst="$2"
  [ -f "$img" ] || { echo "Missing image: $img" >&2; exit 1; }

  local part_json start_lba secs
  part_json=$(sfdisk -J "$img")
  start_lba=$(python3 -c 'import json,sys; p=json.loads(sys.argv[1])["partitiontable"]["partitions"][-1]; print(p["start"])' "$part_json")
  secs=$(python3 -c 'import json,sys; p=json.loads(sys.argv[1])["partitiontable"]["partitions"][-1]; print(p["size"])' "$part_json")
  local total_bytes=$((secs * 512))
  if [ "$total_bytes" -gt $((1024 * 1024 * 1024)) ]; then
    echo "ERROR: RedoxFS slice ($total_bytes B) exceeds 1 GiB slot" >&2
    exit 1
  fi

  local tmpdir
  tmpdir=$(mktemp -d -t ls1046a-ab-XXXXXX)
  trap 'rm -rf "$tmpdir"' RETURN
  local slice="$tmpdir/redoxfs.img"
  echo "Extracting RedoxFS slice from $img (LBA $start_lba, $secs sectors = $((total_bytes / 1048576)) MiB)..."
  dd if="$img" of="$slice" bs=512 skip="$start_lba" count="$secs" status=none

  # Assign a fresh random UUID to every valid RedoxFS header in the header ring
  # (and recompute its unencrypted SeaHash) so GOOD (p2) and TEST (p3) never
  # share a UUID — otherwise initfs redoxfs --uuid can mount the wrong slot.
  python3 - "$slice" <<'PY'
import os, struct, sys

MASK = (1 << 64) - 1
def diffuse(x):
    x = (x * 0x6eed0e9da4d94a4f) & MASK
    x ^= (x >> 32) >> (x >> 60)
    return (x * 0x6eed0e9da4d94a4f) & MASK

def seahash(data: bytes) -> int:
    a, b, c, d = 0x16f11fe89b0d677c, 0xb480a793d8e6c86c, 0x6fe2e5aaf078ebc9, 0x14f994a4c5259381
    n = len(data)
    i = 0
    while i + 32 <= n:
        x0, x1, x2, x3 = struct.unpack_from("<4Q", data, i)
        a = diffuse(a ^ x0)
        b = diffuse(b ^ x1)
        c = diffuse(c ^ x2)
        d = diffuse(d ^ x3)
        i += 32
    while i + 8 <= n:
        x = struct.unpack_from("<Q", data, i)[0]
        a = diffuse(a ^ x)
        a, b, c, d = b, c, d, a
        i += 8
    rem = data[i:]
    if rem:
        a = diffuse(a ^ int.from_bytes(rem, "little"))
        a, b, c, d = b, c, d, a
    return diffuse(a ^ b ^ c ^ d ^ n)

new_uuid = bytearray(os.urandom(16))
new_uuid[6] = (new_uuid[6] & 0x0F) | 0x40
new_uuid[8] = (new_uuid[8] & 0x3F) | 0x80
new_uuid_bytes = bytes(new_uuid)

updated = 0
with open(sys.argv[1], "r+b") as f:
    for blk in range(256):
        f.seek(blk * 4096)
        h = bytearray(f.read(4096))
        if len(h) != 4096 or h[:8] != b"RedoxFS\x00":
            continue
        ver = struct.unpack_from("<Q", h, 8)[0]
        old_hash = struct.unpack_from("<Q", h, 4088)[0]
        if ver != 8 or old_hash != seahash(bytes(h[:4072])):
            continue
        h[16:32] = new_uuid_bytes
        new_hash = seahash(bytes(h[:4072]))
        struct.pack_into("<Q", h, 4072, new_hash)
        h[4080:4088] = b"\x00" * 8
        struct.pack_into("<Q", h, 4088, new_hash)
        f.seek(blk * 4096)
        f.write(h)
        updated += 1
if updated == 0:
    sys.exit("ERROR: no valid unencrypted RedoxFS headers found to re-UUID")
print(f"Stamped fresh RedoxFS UUID {new_uuid_bytes.hex()} ({updated} header ring entries)")
PY

  local chunk_bytes=$((CHUNK_MIB * 1048576))
  local chunks=$(( (total_bytes + chunk_bytes - 1) / chunk_bytes ))
  local i want got w t
  for i in $(seq 0 $((chunks - 1))); do
    t=$(date +%s)
    local skip_mib=$((i * CHUNK_MIB))
    local count_bytes=$chunk_bytes
    local rem=$((total_bytes - i * chunk_bytes))
    if [ "$rem" -lt "$count_bytes" ]; then count_bytes="$rem"; fi
    want=$(dd if="$slice" bs=1M skip="$skip_mib" count="$CHUNK_MIB" status=none | sha256sum | cut -d' ' -f1)
    got=$(dd if="$slice" bs=1M skip="$skip_mib" count="$CHUNK_MIB" status=none \
      | zstd -3 -q -c \
      | timeout 300 "${SSH_CMD[@]}" "zstd -d -q -c > /tmp/ab_chunk && sha256sum /tmp/ab_chunk | cut -d' ' -f1")
    if [ "$got" != "$want" ]; then
      echo "chunk $i/$((chunks - 1)): transfer sha256 mismatch ($got != $want)" >&2
      exit 1
    fi
    w=$(timeout 300 "${SSH_CMD[@]}" "dd if=/tmp/ab_chunk of=$dst bs=65536 seek=$((i * CHUNK_MIB * 16)) conv=notrunc 2>&1 | tail -1; rm -f /tmp/ab_chunk")
    case "$w" in *copied*) ;; *) echo "chunk $i: dd to $dst failed: $w" >&2; exit 1 ;; esac
    echo "chunk $i/$((chunks - 1)) -> $dst ok in $(( $(date +%s) - t ))s ($want): $w"
  done

  # Readback full slice sha256 from raw partition (avoid head -c: uutils head -c
  # on Redox corrupts large pipes non-deterministically; use aligned dd directly).
  local full_want full_got dd_args
  full_want=$(sha256sum "$slice" | cut -d' ' -f1)
  # bs=512 only: reads with larger block sizes from the raw eSDHC partition returned wrong data (bs=1M and 64 KiB
  # readbacks hashed differently from the same bytes read with bs=512).
  dd_args="bs=512 count=$secs"
  echo "Verifying readback sha256 of $dst ($total_bytes bytes)..."
  full_got=$(timeout 300 "${SSH_CMD[@]}" "dd if=$dst $dd_args 2>/dev/null | sha256sum | cut -d' ' -f1")
  if [ "$full_got" != "$full_want" ]; then
    echo "ERROR: readback sha256 mismatch on $dst ($full_got != $full_want)" >&2
    exit 1
  fi
  echo "Verified $dst sha256=$full_got"
}

if [ "$MODE" = "status" ]; then
  st=$(read_state)
  echo "host=$HOST bootstate='$st'"
  "${SSH_CMD[@]}" "uname -a; cat /tmp/ab-healthy 2>/dev/null || true; ls /scheme/disk.sdhci-1560000"
  exit 0
fi

if [ "$MODE" = "promote" ]; then
  st=$(read_state)
  echo "Current bootstate='$st'"
  if [ "$st" != "RAB120" ]; then
    echo "ERROR: refusing to promote unless bootstate is RAB120 (TEST_OK); got '$st'" >&2
    exit 1
  fi
  if [ ! -f "$IMAGE" ] && [ -f "$LAST_TEST_FILE" ]; then
    IMAGE=$(cat "$LAST_TEST_FILE")
  fi
  echo "Promoting $IMAGE -> GOOD ($DEV_GOOD)..."
  stream_redoxfs "$IMAGE" "$DEV_GOOD"
  "${SSH_CMD[@]}" "printf 'RAB100\n' | dd of=$DEV_STATE bs=512 seek=$BS_SEEK count=1 conv=sync,notrunc 2>/dev/null"
  echo "PROMOTED: bootstate set to RAB100 (GOOD). Next reboot boots GOOD (p2)."
  exit 0
fi

# Normal A/B deploy to TEST (p3 / 0p2)
if ! timeout 10 "${SSH_CMD[@]}" true 2>/dev/null; then
  echo "SSH to $HOST unreachable; falling back to U-Boot TFTP deploy..." >&2
  exec python3 "$HERE/ls1046a-deploy.py" --image "$IMAGE"
fi

echo "Current bootstate='$(read_state)'"
stream_redoxfs "$IMAGE" "$DEV_TEST"
mkdir -p "$(dirname "$LAST_TEST_FILE")"
echo "$IMAGE" > "$LAST_TEST_FILE"

echo "Arming bootstate RAB111 (TEST_TRY, tries=1)..."
"${SSH_CMD[@]}" "printf 'RAB111\n' | dd of=$DEV_STATE bs=512 seek=$BS_SEEK count=1 conv=sync,notrunc 2>/dev/null"
armed=$(read_state)
[ "$armed" = "RAB111" ] || { echo "ERROR: failed to arm bootstate (got '$armed')" >&2; exit 1; }

if [ "$REBOOT" = "0" ]; then
  echo "TEST armed (RAB111); skipping reboot (--no-reboot)."
  exit 0
fi

echo "Triggering PSCI reboot..."
timeout 10 "${SSH_CMD[@]}" "shutdown -r" >/dev/null 2>&1 || true

echo "Waiting for $HOST to come back over SSH (up to 300 s to allow watchdog fallback)..."
sleep 15
deadline=$(( $(date +%s) + 300 ))
while [ "$(date +%s)" -lt "$deadline" ]; do
  if timeout 10 "${SSH_CMD[@]}" true 2>/dev/null; then
    st=$(read_state)
    # Wait up to 65s for 90_ab-confirm.service to settle RAB11* -> RAB120.
    confirm_deadline=$(( $(date +%s) + 65 ))
    while [[ "$st" == RAB11* ]] && [ "$(date +%s)" -lt "$confirm_deadline" ]; do
      sleep 2
      st=$(read_state)
    done
    echo "=== BOARD BACK UP ==="
    "${SSH_CMD[@]}" "uname -a; cat /tmp/ab-healthy 2>/dev/null || true"
    case "$st" in
      RAB120) echo "RESULT: TEST (p3) BOOTED AND CONFIRMED HEALTHY (RAB120). Run --promote when satisfied." ; exit 0 ;;
      RAB100) echo "RESULT: FALLBACK TO GOOD (p2) (RAB100) — TEST failed health check or watchdog reset!" ; exit 1 ;;
      *) echo "RESULT: bootstate='$st' (check ab-confirm)" ; exit 1 ;;
    esac
  fi
  sleep 5
done
echo "ERROR: timed out waiting for SSH on $HOST" >&2
exit 1
