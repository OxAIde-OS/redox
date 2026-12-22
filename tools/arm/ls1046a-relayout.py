#!/usr/bin/env python3
"""FRWY-LS1046A SD relayout: DATA partition + 1 GiB slots + bootstate moved into an ESP file.

New MBR (sectors 1..32767 are never touched; sector 0 is backed up first):
  p1 0xef  LBA    32768  524288 sectors (256 MiB ESP, unchanged)
  p2 0x83  LBA   557056 2097152 sectors (1 GiB GOOD RedoxFS; same start, so its contents stay valid)
  p3 0x83  LBA  2654208 2097152 sectors (1 GiB TEST RedoxFS; contents are disposable)
  p4 0x83  LBA  4751360 .. end of card   (DATA RedoxFS, created later from Redox with redoxfs-mkfs)
Bootstate: the 512-byte record "RAB1<state><tries>\\n" lives in the FAT file EFI/redox/bootstate on the ESP.
U-Boot and Redox both read/write that file's data sector directly (mmc read/write, resp. dd on 0p0); the FAT
metadata never changes, so the file stays a valid 512-byte file. U-Boot: fatwrite creates it once, this script
finds its sector by parsing the FAT, and the ab_* env scripts use that LBA.

Order (power loss safe, GOOD stays bootable at every step): identity check -> backup sector 0 -> create the ESP
file + locate its sector -> write the U-Boot env (state read/written at the new LBA) -> write the new MBR.
Needs the board at the U-Boot prompt or booting (use --reboot-ssh to reboot a running Redox first).
"""

import argparse
import importlib.util
import os
import struct
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("abmbr", os.path.join(HERE, "ls1046a-setup-ab-mbr.py"))
ab = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ab)

serial = ab.serial
WORKDIR = os.environ.get("LS1046A_WORKDIR", os.path.expanduser("~/ls1046a"))
BACKUP = os.path.join(WORKDIR, "mbr-backup-before-datapart.bin")
ESP_START = 32768
P2_START = 557056
P2_SIZE = 2097152  # 1 GiB
P3_START = P2_START + P2_SIZE  # 2654208
P3_SIZE = 2097152
P4_START = P3_START + P3_SIZE  # 4751360
OLD_P3_START = 1605632
OLD_BOOTSTATE_LBA = 0x288000
STATE_FILE = "EFI/redox/bootstate"


def uboot_read(ser, lba, count=1):
    txt = ab.run_uboot(ser, f"mmc read 0x9f000000 0x{lba:x} 0x{count:x} && md.b 0x9f000000 0x{count * 512:x}", 60)
    data = ab.parse_md_b(txt, count * 512)
    if len(data) != count * 512:
        sys.exit(f"short read at LBA {lba}: {len(data)} bytes")
    return data


def card_sectors(ser):
    """Highest readable LBA + 1, by binary search (mmc read fails past the end of the card)."""
    def ok(lba):
        out = ab.run_uboot(ser, f"mmc read 0xa0000000 0x{lba:x} 1", 15)
        return "blocks read: OK" in out
    lo, hi = 32768, 1 << 26  # lo readable, hi assumed not readable (32 GiB)
    while hi - lo > 1:
        mid = (lo + hi) // 2
        if ok(mid):
            lo = mid
        else:
            hi = mid
    return lo + 1


class Fat32:
    def __init__(self, read_sector, base):
        self.rd, self.base = read_sector, base
        bpb = self.rd(base)
        if bpb[510:512] != b"\x55\xaa" or struct.unpack_from("<H", bpb, 11)[0] != 512:
            sys.exit("ESP: not a 512-byte-sector FAT volume")
        self.spc = bpb[13]
        reserved = struct.unpack_from("<H", bpb, 14)[0]
        nfats = bpb[16]
        fatsz = struct.unpack_from("<I", bpb, 36)[0]
        self.root = struct.unpack_from("<I", bpb, 44)[0]
        self.data = base + reserved + nfats * fatsz

    def clus_lba(self, c):
        return self.data + (c - 2) * self.spc

    def entries(self, cluster):
        """Yield (name, is_dir, first_cluster, size) of the first cluster of a directory (enough for small dirs)."""
        lfn = []
        for s in range(self.spc):
            sec = self.rd(self.clus_lba(cluster) + s)
            for off in range(0, 512, 32):
                e = sec[off:off + 32]
                if e[0] == 0:
                    return
                if e[0] == 0xE5:
                    lfn = []
                    continue
                if e[11] == 0x0F:
                    part = e[1:11] + e[14:26] + e[28:32]
                    lfn.insert(0, part.decode("utf-16-le").split("\x00")[0].split("￿")[0])
                    continue
                short = e[0:8].decode("ascii", "replace").rstrip() + ("." + e[8:11].decode("ascii", "replace").rstrip() if e[8:11].strip() else "")
                name = "".join(lfn) or short
                lfn = []
                fc = (struct.unpack_from("<H", e, 20)[0] << 16) | struct.unpack_from("<H", e, 26)[0]
                yield name, bool(e[11] & 0x10), fc, struct.unpack_from("<I", e, 28)[0]

    def find(self, path):
        cluster, last = self.root, None
        for comp in path.split("/"):
            for name, is_dir, fc, size in self.entries(cluster):
                if name.lower() == comp.lower():
                    cluster, last = fc, (is_dir, size)
                    break
            else:
                return None
        return self.clus_lba(cluster), last[1]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", default=ab.DEFAULT_PORT)
    ap.add_argument("--host-ip", default=os.environ.get("LS1046A_TFTP_HOST_IP", "192.0.2.10"))
    ap.add_argument("--tftp-port", type=int, default=6969)
    ap.add_argument("--wait-timeout", type=int, default=150)
    ap.add_argument("--reboot-ssh", metavar="HOST", help="ssh root@HOST 'shutdown -r' first")
    ap.add_argument("--arm-wdog", action="store_true", help="with --dry-run: arm WDOG1 (128 s) before booting")
    ap.add_argument("--dry-run", action="store_true", help="identity/geometry/FAT checks only, write nothing")
    ap.add_argument("--good-wdt-only", action="store_true", help="only make U-Boot arm WDOG1 before GOOD boots too (after the GOOD image has imxwdt)")
    args = ap.parse_args()

    ser = serial.Serial(args.port, 115200, timeout=0.2)
    try:
        if args.reboot_ssh:
            # Do not wait for ssh: the board resets within seconds and U-Boot's autoboot countdown is short.
            subprocess.Popen(["ssh", "-n", "-o", "ConnectTimeout=20", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=no",
                              "-o", "UserKnownHostsFile=/dev/null", f"root@{args.reboot_ssh}", "shutdown -r"],
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            print("reboot requested; waiting for U-Boot", flush=True)
        ser.write(b"\r")
        time.sleep(0.3)
        peek = ser.read(4096)
        if b"=> " not in peek:
            print("Waiting for U-Boot autoboot prompt...", flush=True)
            end, buf, seen = time.time() + args.wait_timeout, peek, False
            while time.time() < end:
                if args.reboot_ssh and not seen:
                    ser.write(b"\r")
                d = ser.read(4096)
                if d:
                    buf += d
                    sys.stdout.write(d.decode("utf-8", "replace"))
                    sys.stdout.flush()
                    if b"Hit any key to stop autoboot" in buf and not seen:
                        seen = True
                        for _ in range(5):
                            ser.write(b"\r")
                            time.sleep(0.1)
                    if seen and b"=> " in buf[-16:]:
                        break
            else:
                sys.exit("Timed out waiting for U-Boot prompt")

        info = ab.run_uboot(ser, "mmc dev 0 && mmc info", 20)
        if "14.9 GiB" not in info:
            sys.exit("Unexpected card identity (expected 14.9 GiB); aborting")
        dump = ab.run_uboot(ser, "mmc read 0x9f000000 0 1 && md.b 0x9f000000 0x200", 30)
        mbr = ab.parse_md_b(dump, 512)
        if len(mbr) != 512 or mbr[510:512] != b"\x55\xaa":
            sys.exit("could not read a valid MBR")
        ents = [struct.unpack("<B3sB3sII", mbr[446 + 16 * i:462 + 16 * i]) for i in range(4)]
        print("MBR entries (status,type,start,size):", [(e[0], hex(e[2]), e[4], e[5]) for e in ents])
        old = (ents[0][2], ents[0][4], ents[1][4], ents[2][4], ents[3][2], ents[3][4]) == (0xEF, ab.P1_START, ab.P2_START, OLD_P3_START, 0xDA, OLD_BOOTSTATE_LBA)
        new = (ents[1][4], ents[1][5], ents[2][4], ents[3][4], ents[3][2]) == (P2_START, P2_SIZE, P3_START, P4_START, 0x83)
        if not (old or new):
            sys.exit("MBR is neither the old A/B nor the new DATA layout; aborting")
        print("layout:", "OLD (A/B, raw bootstate p4)" if old else "already NEW")

        total = card_sectors(ser)
        print(f"card: {total} sectors = {total * 512 / 2**30:.2f} GiB; DATA = {(total - P4_START) * 512 / 2**30:.2f} GiB")

        fat = Fat32(lambda lba: uboot_read(ser, lba), ESP_START)
        loc = fat.find(STATE_FILE)
        if loc:
            print(f"{STATE_FILE}: data sector LBA {loc[0]} ({hex(loc[0])}), size {loc[1]}")
        else:
            print(f"{STATE_FILE}: not present yet")

        if args.good_wdt_only:
            # Arm WDOG1 (128 s) before GOOD boots too, so a hung boot/reboot recovers by itself. Only valid once the GOOD image
            # runs imxwdt + ls1046a-ab-confirm (otherwise GOOD would reset every 128 s).
            ab.run_uboot(ser, "setenv ab_good 'setenv fdtfile fsl-ls1046a-frwy.dtb; load mmc 0:1 $fdt_addr_r dtb/fsl-ls1046a-frwy.dtb && load mmc 0:1 $kernel_addr_r EFI/BOOT/BOOTAA64.EFI && mw.w 0x2ad0000 0x34ff && mw.w 0x2ad0002 0x5555 && mw.w 0x2ad0002 0xaaaa && bootefi $kernel_addr_r $fdt_addr_r'", 20)
            ab.run_uboot(ser, "saveenv", 20)
            print("=== GOOD WATCHDOG ARMED; booting ===", flush=True)
            ser.write(b"boot\r")
            return 0

        if args.dry_run:
            print("dry run: nothing written; booting")
            if args.arm_wdog:
                ab.run_uboot(ser, "mw.w 0x2ad0000 0x34ff && mw.w 0x2ad0002 0x5555 && mw.w 0x2ad0002 0xaaaa", 10)
                print("WDOG1 armed (128 s) for this boot; imxwdt pets it once /tmp/ab-healthy exists")
            ser.write(b"boot\r")
            return 0

        if not os.path.exists(BACKUP):
            open(BACKUP, "wb").write(mbr)
            print("backed up sector 0 to", BACKUP)

        state = b"RAB100\n" + b"\x00" * (512 - 7)
        if not loc:
            with tempfile.TemporaryDirectory(prefix="ls1046a-relayout-") as td:
                p = os.path.join(td, "bootstate.bin")
                open(p, "wb").write(state)
                srv = ab.TftpServer({"bootstate.bin": p}, args.host_ip, args.tftp_port)
                srv.start()
                try:
                    ab.run_uboot(ser, f"setenv autoload no; setenv ethact fm1-mac5; dhcp; setenv serverip {args.host_ip}; setenv tftpdstp {args.tftp_port}", 25)
                    out = ab.run_uboot(ser, "tftpboot 0x9f000000 bootstate.bin && crc32 0x9f000000 $filesize", 20)
                    assert ab.crc32_bytes(state) in out, "bootstate TFTP crc mismatch"
                    ab.run_uboot(ser, "fatmkdir mmc 0:1 EFI/redox", 15)
                    out = ab.run_uboot(ser, f"fatwrite mmc 0:1 0x9f000000 {STATE_FILE} 0x200", 30)
                    assert "512 bytes written" in out, "fatwrite bootstate failed"
                finally:
                    srv.stop()
            fat = Fat32(lambda lba: uboot_read(ser, lba), ESP_START)
            loc = fat.find(STATE_FILE)
            if not loc or loc[1] != 512:
                sys.exit("created the state file but could not locate it")
        lba = loc[0]
        cur = uboot_read(ser, lba)
        if cur[:4] != b"RAB1":
            sys.exit(f"sector {lba} does not hold a bootstate record")
        out = ab.run_uboot(ser, f"fatload mmc 0:1 0xc0000000 {STATE_FILE} && crc32 0xc0000000 0x200", 20)
        print(f"state file sector LBA = {lba} (0x{lba:x}); ESP-relative sector {lba - ESP_START}")

        L = f"0x{lba:x}"
        env = [
            "setenv ab_try 'if itest.b *0x9f800005 > 30; then setexpr.b t *0x9f800005 - 1; mw.b 0x9f800005 $t; mmc write 0x9f800000 " + L + " 1; echo AB:TEST_TRY_WDOG128S; run ab_test_wdt; else echo AB:FALLBACK_GOOD; mw.b 0x9f800004 30; mw.b 0x9f800005 30; mmc write 0x9f800000 " + L + " 1; fi; echo AB:GOOD; run ab_good'",
            "setenv ab_boot 'mmc dev 0; mmc read 0x9f800000 " + L + " 1; if itest.l *0x9f800000 == 31424152; then if itest.b *0x9f800004 == 32; then echo AB:TEST_OK; run ab_test; fi; if itest.b *0x9f800004 == 31; then run ab_try; fi; fi; echo AB:GOOD; run ab_good'",
            "saveenv",
        ]
        for c in env:
            ab.run_uboot(ser, c, 20)

        new_mbr = bytearray(mbr)
        new_mbr[462:478] = ab.mbr_entry(0x00, 0x83, P2_START, P2_SIZE)
        new_mbr[478:494] = ab.mbr_entry(0x00, 0x83, P3_START, P3_SIZE)
        new_mbr[494:510] = ab.mbr_entry(0x00, 0x83, P4_START, total - P4_START)
        new_mbr[510:512] = b"\x55\xaa"
        nb = bytes(new_mbr)
        crc = ab.crc32_bytes(nb)
        with tempfile.TemporaryDirectory(prefix="ls1046a-relayout-") as td:
            p = os.path.join(td, "mbr-data.bin")
            open(p, "wb").write(nb)
            srv = ab.TftpServer({"mbr-data.bin": p}, args.host_ip, args.tftp_port)
            srv.start()
            try:
                ab.run_uboot(ser, f"setenv autoload no; setenv ethact fm1-mac5; dhcp; setenv serverip {args.host_ip}; setenv tftpdstp {args.tftp_port}", 25)
                out = ab.run_uboot(ser, "tftpboot 0x9f000000 mbr-data.bin && crc32 0x9f000000 $filesize", 20)
                assert crc in out, "MBR TFTP crc mismatch"
                out = ab.run_uboot(ser, "mmc dev 0 && mmc write 0x9f000000 0 1 && mmc read 0xc0000000 0 1 && crc32 0xc0000000 0x200", 20)
                assert crc in out, "MBR readback crc mismatch"
            finally:
                srv.stop()
        ab.run_uboot(ser, "mmc part", 15)
        print(f"\n=== RELAYOUT DONE: bootstate LBA {lba} (0x{lba:x}), ESP sector offset {lba - ESP_START}; booting ===", flush=True)
        ab.run_uboot(ser, "mw.w 0x2ad0000 0x34ff && mw.w 0x2ad0002 0x5555 && mw.w 0x2ad0002 0xaaaa", 10)
        ser.write(b"boot\r")
        return 0
    finally:
        ser.close()


if __name__ == "__main__":
    raise SystemExit(main())
