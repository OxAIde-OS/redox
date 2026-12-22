#!/usr/bin/env python3
"""Deploy and boot Redox OS on the NXP FRWY-LS1046A over UART + U-Boot TFTP.

Catches U-Boot autoboot on the serial console (optionally issuing PSCI
`shutdown -r` from a live Redox shell), serves `BOOTAA64.EFI`, DTB, and the
RedoxFS partition slice over a built-in UDP TFTP server, writes and CRC32-
verifies them on the microSD card (`mmc 0`), and boots via `distro_bootcmd`.
"""

import argparse
import glob
import os
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zlib

# Requires pyserial (pip install pyserial).

import serial  # noqa: E402


REDOX_ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
DEFAULT_IMAGE = os.path.join(REDOX_ROOT, "build", "aarch64", "ls1046a", "harddrive.img")
DEFAULT_DISK_EFI = os.path.join(
    REDOX_ROOT, "recipes", "core", "bootloader", "target", "aarch64-unknown-redox", "build", "bootloader.efi"
)
DEFAULT_LIVE_EFI = os.path.join(REDOX_ROOT, "build", "aarch64", "ls1046a", "bootloader-live.efi")
WORKDIR = os.environ.get("LS1046A_WORKDIR", os.path.expanduser("~/ls1046a"))
DEFAULT_DTB = os.path.join(WORKDIR, "images/fsl-ls1046a-frwy.dtb")

# Match MBR layout from the SD flashing script
SD_P2_START_LBA = 0x88000  # sector 557056


def find_gpt_redoxfs_slice(image_path: str) -> tuple[int, int]:
    """Return (start_lba, sector_count) of the RedoxFS partition in harddrive.img."""
    out = subprocess.check_output(["sfdisk", "-J", image_path], text=True)
    import json

    parts = json.loads(out)["partitiontable"]["partitions"]
    # Redox harddrive.img layout: p1=BIOS(optional), p2=ESP, p3=Linux/RedoxFS
    part = parts[-1]
    return int(part["start"]), int(part["size"])


def crc32_file(path: str) -> str:
    h = 0
    with open(path, "rb") as f:
        while chunk := f.read(1 << 20):
            h = zlib.crc32(chunk, h)
    return f"{h & 0xffffffff:08x}"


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

        oack_items = []
        if "blksize" in opts:
            oack_items += [b"blksize", str(blksize).encode()]
        if "tsize" in opts:
            oack_items += [b"tsize", str(fsize).encode()]
        if oack_items:
            pkt = b"\x00\x06" + b"\x00".join(oack_items) + b"\x00"
            for _ in range(5):
                sock.sendto(pkt, addr)
                try:
                    ack, _ = sock.recvfrom(512)
                    if len(ack) >= 4 and ack[:2] == b"\x00\x04" and struct.unpack("!H", ack[2:4])[0] == 0:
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
                        if (
                            len(ack) >= 4
                            and ack[:2] == b"\x00\x04"
                            and struct.unpack("!H", ack[2:4])[0] == (blk & 0xFFFF)
                        ):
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


def wait_uboot_prompt(ser: serial.Serial, timeout: int, send_reboot: bool) -> None:
    ser.reset_input_buffer()
    if send_reboot:
        ser.write(b"\r")
        time.sleep(0.2)
        ser.write(b"shutdown -r\r")
    else:
        print("Waiting for U-Boot autoboot prompt on", ser.port, flush=True)

    end = time.time() + timeout
    buf = b""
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
                return
            if len(buf) > 65536:
                buf = buf[-4096:]
    raise TimeoutError("Timed out waiting for U-Boot => prompt")


def run_uboot(ser: serial.Serial, cmd: str, timeout: float = 120.0) -> str:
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


def default_console() -> str:
    """Console port: $LS1046A_CONSOLE, else the board's MCU-Link VCOM (UART interface), else /dev/ttyUSB0."""
    env = os.environ.get("LS1046A_CONSOLE")
    if env:
        return env
    found = sorted(glob.glob("/dev/serial/by-id/usb-NXP_Semiconductors_MCU-LINK*-if02"))
    return found[0] if found else "/dev/ttyUSB0"


def main() -> int:
    ap = argparse.ArgumentParser(description="Deploy & boot Redox on NXP FRWY-LS1046A")
    ap.add_argument(
        "--port",
        default=default_console(),
    )
    ap.add_argument("--baud", type=int, default=115200)
    ap.add_argument("--host-ip", default=os.environ.get("LS1046A_TFTP_HOST_IP", "192.0.2.10"))
    ap.add_argument("--tftp-port", type=int, default=6969)
    ap.add_argument("--image", default=DEFAULT_IMAGE)
    ap.add_argument("--efi", default=None, help="Override EFI binary path")
    ap.add_argument("--live", action="store_true", help="Deploy bootloader-live.efi instead of disk bootloader.efi")
    ap.add_argument("--dtb", default=DEFAULT_DTB, help="DTB path to flash to dtb/fsl-ls1046a-frwy.dtb (empty to skip)")
    ap.add_argument("--no-fs", action="store_true", help="Skip flashing RedoxFS partition (EFI/DTB only)")
    ap.add_argument("--reboot", action="store_true", help="Send `shutdown -r` to an active Redox shell first")
    ap.add_argument("--uboot-ready", action="store_true", help="Board is already at U-Boot => prompt")
    ap.add_argument("--wait-timeout", type=int, default=300)
    ap.add_argument("--no-boot", action="store_true", help="Stop at U-Boot prompt after flashing")
    args = ap.parse_args()

    efi_path = args.efi or (DEFAULT_LIVE_EFI if args.live else DEFAULT_DISK_EFI)
    if not os.path.isfile(efi_path):
        sys.exit(f"Missing EFI binary: {efi_path}")
    if not args.no_fs and not os.path.isfile(args.image):
        sys.exit(f"Missing Redox image: {args.image}")

    with tempfile.TemporaryDirectory(prefix="ls1046a-deploy-") as tmpdir:
        serve_map: dict[str, str] = {"BOOTAA64.EFI": efi_path}
        efi_size = os.path.getsize(efi_path)
        efi_crc = crc32_file(efi_path)

        dtb_crc = dtb_size = None
        if args.dtb:
            if not os.path.isfile(args.dtb):
                sys.exit(f"Missing DTB: {args.dtb}")
            serve_map["fsl-ls1046a-frwy.dtb"] = args.dtb
            dtb_size = os.path.getsize(args.dtb)
            dtb_crc = crc32_file(args.dtb)

        fs_path = fs_size = fs_secs = fs_crc = None
        if not args.no_fs:
            start_lba, fs_secs = find_gpt_redoxfs_slice(args.image)
            fs_path = os.path.join(tmpdir, "ls1046a-redoxfs.img")
            subprocess.check_call(
                ["dd", f"if={args.image}", f"of={fs_path}", "bs=512", f"skip={start_lba}", f"count={fs_secs}", "status=none"]
            )
            fs_size = fs_secs * 512
            fs_crc = crc32_file(fs_path)
            serve_map["ls1046a-redoxfs.img"] = fs_path

        ser = serial.Serial(args.port, args.baud, timeout=0.2)
        srv = TftpServer(serve_map, args.host_ip, args.tftp_port)
        srv.start()

        try:
            if not args.uboot_ready:
                wait_uboot_prompt(ser, args.wait_timeout, args.reboot)

            run_uboot(ser, "echo LS1046A_DEPLOY_READY")
            run_uboot(
                ser,
                f"setenv autoload no; setenv ethact fm1-mac5; dhcp; setenv serverip {args.host_ip}; setenv tftpdstp {args.tftp_port}",
                25,
            )

            out = run_uboot(ser, "tftpboot 0x9f000000 BOOTAA64.EFI && crc32 0x9f000000 $filesize", 30)
            assert efi_crc in out, f"EFI TFTP crc mismatch: expected {efi_crc}"
            out = run_uboot(ser, f"fatwrite mmc 0:1 0x9f000000 EFI/BOOT/BOOTAA64.EFI 0x{efi_size:x}", 30)
            assert f"{efi_size} bytes written" in out, "fatwrite BOOTAA64.EFI failed"
            out = run_uboot(ser, "fatload mmc 0:1 0xc0000000 EFI/BOOT/BOOTAA64.EFI && crc32 0xc0000000 $filesize", 30)
            assert efi_crc in out, f"EFI SD readback crc mismatch: expected {efi_crc}"

            if dtb_crc and dtb_size:
                out = run_uboot(ser, "tftpboot 0x9f400000 fsl-ls1046a-frwy.dtb && crc32 0x9f400000 $filesize", 30)
                assert dtb_crc in out, f"DTB TFTP crc mismatch: expected {dtb_crc}"
                out = run_uboot(ser, f"fatwrite mmc 0:1 0x9f400000 dtb/fsl-ls1046a-frwy.dtb 0x{dtb_size:x}", 30)
                assert f"{dtb_size} bytes written" in out, "fatwrite DTB failed"
                out = run_uboot(ser, "fatload mmc 0:1 0xc0000000 dtb/fsl-ls1046a-frwy.dtb && crc32 0xc0000000 $filesize", 30)
                assert dtb_crc in out, f"DTB SD readback crc mismatch: expected {dtb_crc}"

            if fs_crc and fs_secs and fs_size:
                out = run_uboot(ser, "tftpboot 0xa0000000 ls1046a-redoxfs.img && crc32 0xa0000000 $filesize", 180)
                assert fs_crc in out, f"RedoxFS TFTP crc mismatch: expected {fs_crc}"
                out = run_uboot(ser, f"mmc dev 0 && mmc write 0xa0000000 0x{SD_P2_START_LBA:x} 0x{fs_secs:x}", 120)
                assert "blocks written: OK" in out, "mmc write RedoxFS failed"
                out = run_uboot(
                    ser,
                    f"mmc read 0xc0000000 0x{SD_P2_START_LBA:x} 0x{fs_secs:x} && crc32 0xc0000000 0x{fs_size:x}",
                    120,
                )
                assert fs_crc in out, f"RedoxFS SD readback crc mismatch: expected {fs_crc}"
        finally:
            srv.stop()

        if args.no_boot:
            return 0

        print("\n=== DEPLOY VERIFIED; BOOTING REDOX ===", flush=True)
        ser.write(b"run distro_bootcmd\r")
        end = time.time() + 90
        boot_buf = b""
        while time.time() < end:
            d = ser.read(8192)
            if d:
                boot_buf += d
                sys.stdout.write(d.decode("utf-8", "replace"))
                sys.stdout.flush()
                if b"redox login:" in boot_buf:
                    print("\nReached redox login:", flush=True)
                    return 0
        sys.exit("Did not reach redox login: before timeout")


if __name__ == "__main__":
    raise SystemExit(main())
