#!/usr/bin/env bash
# Add the Raspberry Pi 4 UEFI firmware (pftf/RPi4) and the Pi boot files to
# the EFI partition of build/aarch64/rpi4/harddrive.img, producing
# build/aarch64/rpi4/rpi4-sd.img for an SD card. The Pi 4 EEPROM boots the
# GPT EFI system partition: start4.elf -> RPI_EFI.fd (UEFI + TF-A) ->
# EFI/BOOT/BOOTAA64.EFI (Redox bootloader) -> RedoxFS partition.
#
#   tools/arm/rpi4-image.sh [firmware-dir]
#   (default ~/redoxos-arm/firmware/rpi4-uefi-v1.53/files)
#   UBOOT=1 tools/arm/rpi4-image.sh: boot through U-Boot (Debian u-boot-rpi
#   rpi_arm64 build) instead of the UEFI firmware, whose SD reads failed for
#   UEFI applications on our Pi 4 (crashes, hangs, all-zero sectors). U-Boot's
#   distro boot runs EFI/BOOT/BOOTAA64.EFI with the firmware's DT. No PSCI:
#   Redox runs on CPU 0 only. Output: build/aarch64/rpi4/rpi4-sd-uboot.img
set -euo pipefail
cd "$(dirname "$0")/../.."
FW=${1:-$HOME/redoxos-arm/firmware/rpi4-uefi-v1.53/files}
SRC=build/aarch64/rpi4/harddrive.img
OUT=build/aarch64/rpi4/rpi4-sd.img
[ -n "${UBOOT:-}" ] && OUT=build/aarch64/rpi4/rpi4-sd-uboot.img
UBOOT_BIN=${UBOOT_BIN:-$HOME/redoxos-arm/firmware/rpi4-uboot-2023.01/pkg/usr/lib/u-boot/rpi_arm64/u-boot.bin}
[ -f "$FW/RPI_EFI.fd" ] || { echo "no RPI_EFI.fd in $FW" >&2; exit 1; }
cp "$SRC" "$OUT"
# Start of the EFI System partition (GPT type C12A7328-...).
START=$(sfdisk -d "$OUT" | awk -F'[=, ]+' '/C12A7328-F81F-11D2-BA4B-00A0C93EC93B/ {for (i=1;i<=NF;i++) if ($i=="start") print $(i+1)}')
[ -n "$START" ] || { echo "no EFI system partition in $OUT" >&2; exit 1; }
IMG="$OUT@@$((START * 512))"
if [ -n "${UBOOT:-}" ]; then
    [ -f "$UBOOT_BIN" ] || { echo "no u-boot.bin at $UBOOT_BIN" >&2; exit 1; }
    for f in start4.elf fixup4.dat bcm2711-rpi-4-b.dtb bcm2711-rpi-400.dtb bcm2711-rpi-cm4.dtb; do
        mcopy -o -i "$IMG" "$FW/$f" "::/$f"
    done
    mcopy -o -i "$IMG" "$UBOOT_BIN" "::/u-boot.bin"
    CFG=$(mktemp)
    cat > "$CFG" <<'CFGEOF'
# Raspberry Pi 4: GPU firmware -> U-Boot (rpi_arm64) -> EFI/BOOT/BOOTAA64.EFI
arm_64bit=1
enable_uart=1
uart_2ndstage=1
enable_gic=1
kernel=u-boot.bin
dtoverlay=miniuart-bt
CFGEOF
    mcopy -o -i "$IMG" "$CFG" "::/config.txt"; rm -f "$CFG"
    # U-Boot's distro boot scans only "legacy BIOS bootable" partitions (or
    # partition 1, here the BIOS-boot stub): mark the EFI partition.
    ESPNUM=$(sfdisk -d "$OUT" | awk '/C12A7328-F81F-11D2-BA4B-00A0C93EC93B/ {sub(/.*[^0-9]/,"",$1); print $1}')
    sfdisk --part-attrs "$OUT" "$ESPNUM" LegacyBIOSBootable >/dev/null
    sfdisk -d "$OUT" | grep -i "attrs" || true
else
for f in RPI_EFI.fd start4.elf fixup4.dat config.txt bcm2711-rpi-4-b.dtb bcm2711-rpi-400.dtb bcm2711-rpi-cm4.dtb; do
    mcopy -o -i "$IMG" "$FW/$f" "::/$f"
done
fi
mcopy -o -s -i "$IMG" "$FW/overlays" "::/"
mdir -i "$IMG" ::/ | grep -v "^$"
sha256sum "$OUT"
