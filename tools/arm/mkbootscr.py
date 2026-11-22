#!/usr/bin/env python3
"""Make a U-Boot script image (boot.scr) without u-boot-tools' mkimage.

Legacy image format: 64-byte big-endian header (magic 0x27051956, header
CRC32, time, data size, load/entry 0, data CRC32, OS Linux, arch ARM64,
type script, no compression, 32-byte name), then the script payload as
U-Boot's `source` expects it: a list of sizes ending in 0, then the text.

  tools/arm/mkbootscr.py script.txt boot.scr [name]
"""
import struct
import sys
import time
import zlib

IH_MAGIC = 0x27051956
IH_OS_LINUX = 5
IH_ARCH_ARM64 = 22
IH_TYPE_SCRIPT = 6
IH_COMP_NONE = 0


def make(text: bytes, name: str) -> bytes:
    payload = struct.pack(">II", len(text), 0) + text
    dcrc = zlib.crc32(payload) & 0xFFFFFFFF
    namefield = name.encode()[:31].ljust(32, b"\0")

    def header(hcrc: int) -> bytes:
        return struct.pack(
            ">IIIIIIIBBBB32s",
            IH_MAGIC, hcrc, int(time.time()), len(payload), 0, 0, dcrc,
            IH_OS_LINUX, IH_ARCH_ARM64, IH_TYPE_SCRIPT, IH_COMP_NONE, namefield,
        )

    hcrc = zlib.crc32(header(0)) & 0xFFFFFFFF
    return header(hcrc) + payload


def main() -> None:
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    text = open(sys.argv[1], "rb").read()
    name = sys.argv[3] if len(sys.argv) > 3 else "boot script"
    with open(sys.argv[2], "wb") as f:
        f.write(make(text, name))


if __name__ == "__main__":
    main()
