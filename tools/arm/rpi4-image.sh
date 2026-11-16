#!/usr/bin/env bash
# Add the Raspberry Pi 4 UEFI firmware (pftf/RPi4) and the Pi boot files to
# the EFI partition of build/aarch64/rpi4/harddrive.img, producing
# build/aarch64/rpi4/rpi4-sd.img for an SD card. The Pi 4 EEPROM boots the
# GPT EFI system partition: start4.elf -> RPI_EFI.fd (UEFI + TF-A) ->
# EFI/BOOT/BOOTAA64.EFI (Redox bootloader) -> RedoxFS partition.
#
#   tools/arm/rpi4-image.sh [firmware-dir]
#   (default ~/redoxos-arm/firmware/rpi4-uefi-v1.53/files)
set -euo pipefail
cd "$(dirname "$0")/../.."
FW=${1:-$HOME/redoxos-arm/firmware/rpi4-uefi-v1.53/files}
SRC=build/aarch64/rpi4/harddrive.img
OUT=build/aarch64/rpi4/rpi4-sd.img
[ -f "$FW/RPI_EFI.fd" ] || { echo "no RPI_EFI.fd in $FW" >&2; exit 1; }
cp "$SRC" "$OUT"
# Start of the EFI System partition (GPT type C12A7328-...).
START=$(sfdisk -d "$OUT" | awk -F'[=, ]+' '/C12A7328-F81F-11D2-BA4B-00A0C93EC93B/ {for (i=1;i<=NF;i++) if ($i=="start") print $(i+1)}')
[ -n "$START" ] || { echo "no EFI system partition in $OUT" >&2; exit 1; }
IMG="$OUT@@$((START * 512))"
for f in RPI_EFI.fd start4.elf fixup4.dat config.txt bcm2711-rpi-4-b.dtb bcm2711-rpi-400.dtb bcm2711-rpi-cm4.dtb; do
    mcopy -o -i "$IMG" "$FW/$f" "::/$f"
done
mcopy -o -s -i "$IMG" "$FW/overlays" "::/"
mdir -i "$IMG" ::/ | grep -v "^$"
sha256sum "$OUT"
