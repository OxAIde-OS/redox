#!/usr/bin/env bash
# Pull the logsaver snapshot (2 GiB into the boot stick) through a Redox VM's
# serial console; no root needed on the host.
S=${SP3_WORK:-/tmp/sp3-work}
D=$(cat /sys/bus/usb/devices/2-2.2/devnum); sed -i "s/hostbus=2,hostaddr=[0-9]*/hostbus=2,hostaddr=$D/" $S/run-flash.sh
FLASH_CMD='usb=/scheme/disk.usb-usb.pci-0000-00-03.0_xhci+1-scsi/0; echo "LOG""BEGIN"; dd if=$usb bs=65536 skip=32768 count=256 2>/dev/null | tr -d "\000"; echo; echo "STICK""HASH done"' bash $S/run-flash.sh > /dev/null
awk '/^LOGBEGIN/{p=1; next} /STICKHASH done/{p=0} p' $S/serial-flash.log | tr -d '\r' > $S/sp3-saved-log.txt
wc -l $S/sp3-saved-log.txt; head -2 $S/sp3-saved-log.txt
