#!/usr/bin/env python3
"""One-time safe A/B MBR setup for the NXP FRWY-LS1046A SD card via U-Boot.

Preserves sectors 1..32767 (RCW/BL2/FIP/env/FMan ucode) completely untouched.
Backs up sector 0 to $LS1046A_WORKDIR/mbr-backup-before-ab.bin, verifies
the expected MBR geometry (p1 ESP @ 32768 type 0xef, p2 @ 557056 type 0x83),
writes the 4-partition MBR:
  p1 (0xef): LBA   32768, size  524288 (256 MiB FAT32 ESP, unchanged)
  p2 (0x83): LBA  557056, size 1048576 (512 MiB GOOD RedoxFS slot)
  p3 (0x83): LBA 1605632, size 1048576 (512 MiB TEST RedoxFS slot)
  p4 (0xda): LBA 2654208, size    2048 (  1 MiB raw bootstate sector)
Initializes p4 sector 0 to "RAB100\\n" (GOOD), flashes the A/B-aware
bootloader.efi to both EFI/BOOT/BOOTAA64.EFI and EFI/redox/test.efi, and
configures the U-Boot hush A/B boot variables (with WDOG1 128s on TEST_TRY).
"""

import argparse
import glob
import hashlib
import os
import socket
import struct
import sys
import tempfile
import threading
import time
import zlib


import serial  # noqa: E402

def default_console() -> str:
    """Console port: $LS1046A_CONSOLE, else the board's MCU-Link VCOM (UART interface), else /dev/ttyUSB0."""
    env = os.environ.get("LS1046A_CONSOLE")
    if env:
        return env
    found = sorted(glob.glob("/dev/serial/by-id/usb-NXP_Semiconductors_MCU-LINK*-if02"))
    return found[0] if found else "/dev/ttyUSB0"


DEFAULT_PORT = default_console()
WORKDIR = os.environ.get("LS1046A_WORKDIR", os.path.expanduser("~/ls1046a"))
BACKUP_MBR = os.path.join(WORKDIR, "mbr-backup-before-ab.bin")
DEFAULT_EFI = os.path.join(WORKDIR, "serve/bootloader-ab-ls1046a.efi")
DEFAULT_DTB = os.path.join(WORKDIR, "images/fsl-ls1046a-frwy.dtb")

P1_START = 32768
P1_SIZE = 524288
P2_START = 557056
P2_SIZE = 1048576
P3_START = 1605632
P3_SIZE = 1048576
P4_START = 2654208
P4_SIZE = 2048


def crc32_bytes(data: bytes) -> str:
    return f"{zlib.crc32(data) & 0xffffffff:08x}"


class TftpServer:
    def __init__(self, files: dict[str, str], bind_ip: str, port: int) -> None:
        self.files = files
        self.bind_ip = bind_ip
        self.port = port
        self._stop = False
        self._thread = threading.Thread(target=self._serve, daemon=True)

    def start(self) -> None:
        self._thread.start()

    def stop(self) -> None:
        self._stop = True

    def _handle_rrq(self, data: bytes, addr: tuple[str, int]) -> None:
        parts = data[2:].split(b"\x00")
        fname = os.path.basename(parts[0].decode("ascii", "ignore"))
        path = self.files.get(fname)
        if not path or not os.path.isfile(path):
            return
        opts: dict[str, str] = {}
        i = 2
        while i + 1 < len(parts):
            k = parts[i].decode("ascii", "ignore").lower()
            v = parts[i + 1].decode("ascii", "ignore")
            if k:
                opts[k] = v
            i += 2
        blksize = min(int(opts.get("blksize", 512)), 1468)
        fsize = os.path.getsize(path)
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sock.settimeout(2.0)
        sock.bind((self.bind_ip, 0))
        oack = []
        if "blksize" in opts:
            oack += [b"blksize", str(blksize).encode()]
        if "tsize" in opts:
            oack += [b"tsize", str(fsize).encode()]
        if oack:
            pkt = b"\x00\x06" + b"\x00".join(oack) + b"\x00"
            for _ in range(5):
                sock.sendto(pkt, addr)
                try:
                    ack, _ = sock.recvfrom(512)
                    if len(ack) >= 4 and ack[:2] == b"\x00\x04":
                        break
                except socket.timeout:
                    continue
        with open(path, "rb") as f:
            blk = 1
            while True:
                chunk = f.read(blksize)
                pkt = struct.pack("!HH", 3, blk & 0xFFFF) + chunk
                acked = False
                for _ in range(10):
                    sock.sendto(pkt, addr)
                    try:
                        ack, _ = sock.recvfrom(512)
                        if len(ack) >= 4 and ack[:2] == b"\x00\x04" and struct.unpack("!H", ack[2:4])[0] == (blk & 0xFFFF):
                            acked = True
                            break
                    except socket.timeout:
                        continue
                if not acked or len(chunk) < blksize:
                    break
                blk += 1
        sock.close()

    def _serve(self) -> None:
        srv = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        srv.bind(("0.0.0.0", self.port))
        srv.settimeout(0.5)
        while not self._stop:
            try:
                data, addr = srv.recvfrom(2048)
                if len(data) >= 4 and data[:2] == b"\x00\x01":
                    threading.Thread(target=self._handle_rrq, args=(data, addr), daemon=True).start()
            except socket.timeout:
                pass
        srv.close()


def run_uboot(ser: serial.Serial, cmd: str, timeout: float = 30.0) -> str:
    ser.reset_input_buffer()
    ser.write(cmd.encode() + b"\r")
    end = time.time() + timeout
    out = b""
    while time.time() < end:
        d = ser.read(8192)
        if d:
            out += d
            if out.endswith(b"=> ") or b"\n=> " in out:
                break
    txt = out.decode("utf-8", "replace")
    print(txt, end="", flush=True)
    return txt


def parse_md_b(txt: str, expected_len: int) -> bytes:
    raw = bytearray()
    for line in txt.splitlines():
        if ":" not in line:
            continue
        _, rest = line.split(":", 1)
        tokens = rest.strip().split()
        for tok in tokens:
            if len(tok) == 2 and all(c in "0123456789abcdefABCDEF" for c in tok):
                raw.append(int(tok, 16))
            else:
                break
            if len(raw) == expected_len:
                return bytes(raw)
    return bytes(raw)


def mbr_entry(status: int, ptype: int, start_lba: int, size_lba: int) -> bytes:
    # Use LBA-valid CHS placeholder 0xfeffff for large partitions.
    chs = b"\xfe\xff\xff"
    return struct.pack("<B3sB3sII", status, chs, ptype, chs, start_lba, size_lba)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", default=DEFAULT_PORT)
    ap.add_argument("--host-ip", default=os.environ.get("LS1046A_TFTP_HOST_IP", "192.0.2.10"))
    ap.add_argument("--tftp-port", type=int, default=6969)
    ap.add_argument("--efi", default=DEFAULT_EFI)
    ap.add_argument("--dtb", default=DEFAULT_DTB)
    ap.add_argument("--test-wdog", action="store_true", help="Test 1s WDOG1 reset before writing env")
    ap.add_argument("--wait-timeout", type=int, default=120)
    args = ap.parse_args()

    if not os.path.isfile(args.efi):
        sys.exit(f"Missing EFI binary: {args.efi}")

    ser = serial.Serial(args.port, 115200, timeout=0.2)
    try:
        # Check if already at U-Boot prompt or wait for autoboot
        ser.write(b"\r")
        time.sleep(0.3)
        peek = ser.read(4096)
        if b"=> " not in peek:
            print("Waiting for U-Boot autoboot prompt...", flush=True)
            end = time.time() + args.wait_timeout
            buf = peek
            seen = False
            while time.time() < end:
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

        # Device identity check
        info = run_uboot(ser, "mmc dev 0 && mmc info && mmc part")
        if "14.9 GiB" not in info and "15280" not in info and "Capacity:" not in info:
            sys.exit("Unexpected mmc info output; aborting")

        # Read and back up sector 0 (512 bytes)
        dump = run_uboot(ser, "mmc read 0x9f000000 0 1 && md.b 0x9f000000 0x200", 30)
        mbr = parse_md_b(dump, 512)
        if len(mbr) != 512 or mbr[510:512] != b"\x55\xaa":
            sys.exit(f"Failed to read valid MBR sector 0 (len={len(mbr)})")

        # Verify current p1/p2 geometry
        p1_type, _, p1_start, p1_size = struct.unpack("<B3sII", mbr[446 + 4 : 446 + 16])
        p2_type, _, p2_start, p2_size = struct.unpack("<B3sII", mbr[462 + 4 : 462 + 16])
        print(f"Current MBR: p1 type={p1_type:#x} start={p1_start} size={p1_size}; p2 type={p2_type:#x} start={p2_start} size={p2_size}")
        if (p1_type, p1_start, p1_size) != (0xEF, P1_START, P1_SIZE) or p2_type != 0x83 or p2_start != P2_START:
            sys.exit("Current MBR does not match expected FRWY-LS1046A layout; aborting")

        if not os.path.exists(BACKUP_MBR):
            os.makedirs(os.path.dirname(BACKUP_MBR), exist_ok=True)
            with open(BACKUP_MBR, "wb") as f:
                f.write(mbr)
            print(f"Backed up original sector 0 to {BACKUP_MBR} sha256={hashlib.sha256(mbr).hexdigest()}")
        else:
            print(f"Backup already exists at {BACKUP_MBR}; keeping it")

        # Build updated 4-partition MBR (preserving bytes 0..462 including p1!)
        new_mbr = bytearray(mbr)
        new_mbr[462:478] = mbr_entry(0x00, 0x83, P2_START, P2_SIZE)
        new_mbr[478:494] = mbr_entry(0x00, 0x83, P3_START, P3_SIZE)
        new_mbr[494:510] = mbr_entry(0x00, 0xDA, P4_START, P4_SIZE)
        new_mbr[510:512] = b"\x55\xaa"
        new_mbr_bytes = bytes(new_mbr)
        mbr_crc = crc32_bytes(new_mbr_bytes)

        state_sector = b"RAB100\n" + b"\x00" * (512 - 7)
        state_crc = crc32_bytes(state_sector)

        efi_size = os.path.getsize(args.efi)
        with open(args.efi, "rb") as f:
            efi_crc = crc32_bytes(f.read())

        with tempfile.TemporaryDirectory(prefix="ls1046a-ab-") as tmpdir:
            mbr_path = os.path.join(tmpdir, "mbr-ab.bin")
            state_path = os.path.join(tmpdir, "bootstate.bin")
            open(mbr_path, "wb").write(new_mbr_bytes)
            open(state_path, "wb").write(state_sector)

            srv = TftpServer(
                {
                    "mbr-ab.bin": mbr_path,
                    "bootstate.bin": state_path,
                    "BOOTAA64.EFI": args.efi,
                },
                args.host_ip,
                args.tftp_port,
            )
            srv.start()
            try:
                run_uboot(
                    ser,
                    f"setenv autoload no; setenv ethact fm1-mac5; dhcp; setenv serverip {args.host_ip}; setenv tftpdstp {args.tftp_port}",
                    25,
                )

                out = run_uboot(ser, "tftpboot 0x9f000000 mbr-ab.bin && crc32 0x9f000000 $filesize", 20)
                assert mbr_crc in out, f"MBR TFTP crc mismatch: expected {mbr_crc}"
                out = run_uboot(ser, "mmc dev 0 && mmc write 0x9f000000 0 1 && mmc read 0xc0000000 0 1 && crc32 0xc0000000 0x200", 20)
                assert mbr_crc in out, f"MBR readback crc mismatch: expected {mbr_crc}"

                out = run_uboot(ser, "tftpboot 0x9f000000 bootstate.bin && crc32 0x9f000000 $filesize", 20)
                assert state_crc in out, f"bootstate TFTP crc mismatch: expected {state_crc}"
                out = run_uboot(ser, f"mmc write 0x9f000000 0x{P4_START:x} 1 && mmc read 0xc0000000 0x{P4_START:x} 1 && crc32 0xc0000000 0x200", 20)
                assert state_crc in out, f"bootstate readback crc mismatch: expected {state_crc}"

                out = run_uboot(ser, "tftpboot 0x9f000000 BOOTAA64.EFI && crc32 0x9f000000 $filesize", 30)
                assert efi_crc in out, f"EFI TFTP crc mismatch: expected {efi_crc}"
                run_uboot(ser, "fatmkdir mmc 0:1 EFI/redox", 15)
                for dst in ("EFI/BOOT/BOOTAA64.EFI", "EFI/redox/test.efi"):
                    out = run_uboot(ser, f"fatwrite mmc 0:1 0x9f000000 {dst} 0x{efi_size:x}", 30)
                    assert f"{efi_size} bytes written" in out, f"fatwrite {dst} failed"
                    out = run_uboot(ser, f"fatload mmc 0:1 0xc0000000 {dst} && crc32 0xc0000000 $filesize", 30)
                    assert efi_crc in out, f"readback {dst} crc mismatch"
            finally:
                srv.stop()

        # Verify updated partition table
        run_uboot(ser, "mmc part", 15)

        # Configure U-Boot hush A/B boot scripts
        # Note: WDOG1 (0x2ad0000, big-endian 16-bit WCR): BE 0xFF34 = WT=0xFF (128s), WDA=1, SRS=1, WDE=1 -> LE mw.w 0x34ff
        env_cmds = [
            "setenv fdtfile fsl-ls1046a-frwy.dtb",
            "setenv fsl_bootcmd_mcinitcmd_set y",
            "setenv ab_good 'setenv fdtfile fsl-ls1046a-frwy.dtb; load mmc 0:1 $fdt_addr_r dtb/fsl-ls1046a-frwy.dtb && load mmc 0:1 $kernel_addr_r EFI/BOOT/BOOTAA64.EFI && bootefi $kernel_addr_r $fdt_addr_r'",
            "setenv ab_test 'setenv fdtfile fsl-ls1046a-frwy.dtb; load mmc 0:1 $fdt_addr_r dtb/fsl-ls1046a-frwy.dtb && load mmc 0:1 $kernel_addr_r EFI/redox/test.efi && bootefi $kernel_addr_r $fdt_addr_r'",
            "setenv ab_test_wdt 'setenv fdtfile fsl-ls1046a-frwy.dtb; load mmc 0:1 $fdt_addr_r dtb/fsl-ls1046a-frwy.dtb && load mmc 0:1 $kernel_addr_r EFI/redox/test.efi && mw.w 0x2ad0000 0x34ff && mw.w 0x2ad0002 0x5555 && mw.w 0x2ad0002 0xaaaa && bootefi $kernel_addr_r $fdt_addr_r'",
            "setenv ab_try 'if itest.b *0x9f800005 > 30; then setexpr.b t *0x9f800005 - 1; mw.b 0x9f800005 $t; mmc write 0x9f800000 0x288000 1; echo AB:TEST_TRY_WDOG128S; run ab_test_wdt; else echo AB:FALLBACK_GOOD; mw.b 0x9f800004 30; mw.b 0x9f800005 30; mmc write 0x9f800000 0x288000 1; fi; echo AB:GOOD; run ab_good'",
            "setenv ab_boot 'mmc dev 0; mmc read 0x9f800000 0x288000 1; if itest.l *0x9f800000 == 31424152; then if itest.b *0x9f800004 == 32; then echo AB:TEST_OK; run ab_test; fi; if itest.b *0x9f800004 == 31; then run ab_try; fi; fi; echo AB:GOOD; run ab_good'",
            "setenv bootcmd 'run ab_boot'",
            "saveenv",
        ]
        for c in env_cmds:
            run_uboot(ser, c, 20)

        print("\n=== A/B MBR + BOOTLOADER + U-BOOT ENV COMPLETE ===", flush=True)
        if args.test_wdog:
            print("Testing 1s WDOG1 hardware reset (mw.w 0x2ad0000 0x3401)...", flush=True)
            ser.write(b"mw.w 0x2ad0000 0x3401\r")
            end = time.time() + 15
            buf = b""
            while time.time() < end:
                d = ser.read(4096)
                if d:
                    buf += d
                    sys.stdout.write(d.decode("utf-8", "replace"))
                    sys.stdout.flush()
                    if b"U-Boot 2026.10" in buf:
                        print("\n=== WDOG1 HARDWARE RESET CONFIRMED! ===", flush=True)
                        return 0
            sys.exit("WDOG1 did not reset board within 15s")
        return 0
    finally:
        ser.close()


if __name__ == "__main__":
    raise SystemExit(main())
