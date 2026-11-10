#!/usr/bin/env bash
# Fill the git-ignored inputs of the SP3 Wi-Fi recipes.
#
#   prep-wifi-files.sh            firmware + licence from this machine's
#                                 linux-firmware (redistributable)
#   prep-wifi-files.sh --secrets  also copy SSID and PMK from ~/.config/sp3-wifi
#                                 (run this yourself: the PMK then ends up in
#                                 the built image as /etc/wifi/pmk, mode 600)
#
# The PMK is PBKDF2-SHA1(passphrase, SSID, 4096, 32) as 64 hex digits; see
# docs/SP3-WIFI-GPU.md for how to make it without saving the passphrase.
set -e
cd "$(dirname "$0")/../.."
fw=recipes/sp3/mrvl8897-firmware/my_files
mkdir -p "$fw"
xz -dc /lib/firmware/mrvl/pcie8897_uapsta.bin.xz > "$fw/pcie8897_uapsta.bin"
cp /usr/share/licenses/linux-firmware/LICENCE.Marvell "$fw/"
echo "firmware ready in $fw"
# The Wi-Fi config recipe needs its (git-ignored) source folder to exist.
mkdir -p recipes/sp3/sp3-wifi-config/my_secrets
chmod 700 recipes/sp3/sp3-wifi-config/my_secrets

if [ "$1" = "--secrets" ]; then
    sec=recipes/sp3/sp3-wifi-config/my_secrets
    mkdir -p "$sec"
    chmod 700 "$sec"
    install -m 600 ~/.config/sp3-wifi/ssid "$sec/ssid"
    install -m 600 ~/.config/sp3-wifi/pmk "$sec/pmk"
    if ! git check-ignore -q "$sec/pmk"; then
        rm -f "$sec/pmk" "$sec/ssid"
        echo "ERROR: $sec is not git-ignored; removed the copies"
        exit 1
    fi
    echo "SSID/PMK ready in $sec (git-ignored)"
fi
