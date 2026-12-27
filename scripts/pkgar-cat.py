#!/usr/bin/env python3
"""Read files out of a pkgar package without the pkgar tool (OxAIde-OS/redox#14).

  pkgar-cat.py PKGAR           list the paths
  pkgar-cat.py PKGAR PATH      write the file's data to stdout

pkgar v1 layout: header = signature (64) + public key (32) + entries hash (32) + entry count (u64 LE), then
count entries of 308 bytes (blake3 hash 32, data offset u64, size u64, mode u32, path 256, NUL padded), then the
data; an entry's offset counts from the start of the data.
"""
import struct
import sys

HEADER = 136
ENTRY = 308

def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    with open(sys.argv[1], "rb") as f:
        head = f.read(HEADER)
        if len(head) < HEADER:
            sys.exit("pkgar-cat: short header")
        (count,) = struct.unpack("<Q", head[128:136])
        entries = f.read(count * ENTRY)
        base = HEADER + count * ENTRY
        for i in range(count):
            e = entries[i * ENTRY:(i + 1) * ENTRY]
            off, size = struct.unpack("<QQ", e[32:48])
            path = e[52:308].split(b"\0", 1)[0].decode("utf-8", "replace")
            if len(sys.argv) == 2:
                print(path)
            elif path == sys.argv[2]:
                f.seek(base + off)
                sys.stdout.buffer.write(f.read(size))
                return
    if len(sys.argv) == 3:
        sys.exit(1)

main()
