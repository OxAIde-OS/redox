#!/usr/bin/env python3
"""Boot Redox on the Ultra96 once, by hand from U-Boot (PetaLinux stays the
default boot). Reboots PetaLinux if it is running (logs in as root/root),
stops U-Boot's autoboot, then:
  load mmc 0:1 0x8000000 redox/bootaa64.efi    (bootloader-live.efi)
  load mmc 0:1 0x100000 system.dtb             (the board's Linux DTB)
  bootefi 0x8000000 0x100000
and detaches; the console log is ~/serial-logs/u96.log (uartlog spy).
U96_UBOOT_PRE="cmd; cmd" runs extra U-Boot commands first (e.g.
"gpio clear 7; sleep 0.1; gpio set 7" to power-cycle the Wi-Fi module)."""
import os, pty, select, sys, time

pid, fd = pty.fork()
if pid == 0:
    os.execvp("console", ["console", "-f", "u96"])

def rd(t, until=None):
    end = time.time() + t
    got = b""
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.05)
        if r:
            try:
                got += os.read(fd, 65536)
            except OSError:
                break
            if until and until in got:
                break
    return got

def w(s):
    for i in range(0, len(s), 16):
        os.write(fd, s[i:i + 16].encode())
        time.sleep(0.05)

rd(1)
w("\r")
o = rd(3)
if b"ZynqMP>" not in o:
    if b"login:" in o:
        w("root\r"); rd(4, b"assword:"); w("root\r"); rd(8, b"# ")
    w("reboot\r")
    o = rd(180, b"Hit any key")
    if b"Hit any key" not in o:
        sys.exit("no U-Boot autoboot prompt seen")
    for _ in range(20):
        os.write(fd, b" ")
        time.sleep(0.05)
    rd(3, b"ZynqMP>")
pre = [c.strip() for c in os.environ.get("U96_UBOOT_PRE", "").split(";") if c.strip()]
for c in pre + ["load mmc 0:1 0x8000000 redox/bootaa64.efi",
          "load mmc 0:1 0x100000 system.dtb"]:
    w(c + "\r")
    out = rd(15, b"ZynqMP> ")
    sys.stdout.write(out.decode(errors="replace").replace("\r", ""))
w("bootefi 0x8000000 0x100000\r")
rd(2)
os.write(fd, b"\x05c.")
rd(1)
print("\nbootefi started; follow ~/serial-logs/u96.log")
