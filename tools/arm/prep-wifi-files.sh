#!/usr/bin/env bash
# Fill the git-ignored inputs of the Ultra96 WILC3000 Wi-Fi recipe.
#
#   prep-wifi-files.sh            firmware + licence from this machine's
#                                 linux-firmware (redistributable)
set -e
cd "$(dirname "$0")/../.."
fw=recipes/net/wilc3000-firmware/my_files
mkdir -p "$fw"

if [ -f /lib/firmware/atmel/wilc3000_wifi_firmware-1.bin.xz ]; then
    xz -dc /lib/firmware/atmel/wilc3000_wifi_firmware-1.bin.xz > "$fw/wilc3000_wifi_firmware.bin"
elif [ -f /lib/firmware/microchip/wilc3000_wifi_firmware-1.bin.xz ]; then
    xz -dc /lib/firmware/microchip/wilc3000_wifi_firmware-1.bin.xz > "$fw/wilc3000_wifi_firmware.bin"
elif [ -f /lib/firmware/atmel/wilc3000_wifi_firmware-1.bin ]; then
    cp /lib/firmware/atmel/wilc3000_wifi_firmware-1.bin "$fw/wilc3000_wifi_firmware.bin"
elif [ -f /lib/firmware/microchip/wilc3000_wifi_firmware-1.bin ]; then
    cp /lib/firmware/microchip/wilc3000_wifi_firmware-1.bin "$fw/wilc3000_wifi_firmware.bin"
else
    echo "ERROR: wilc3000_wifi_firmware-1.bin(.xz) not found in /lib/firmware/{atmel,microchip}/" >&2
    exit 1
fi

if [ -f /usr/share/licenses/linux-firmware/LICENCE.microchip ]; then
    cp /usr/share/licenses/linux-firmware/LICENCE.microchip "$fw/"
elif [ -f /usr/share/licenses/linux-firmware/LICENSE.atmel ]; then
    cp /usr/share/licenses/linux-firmware/LICENSE.atmel "$fw/LICENCE.microchip"
fi

echo "firmware ready in $fw"
