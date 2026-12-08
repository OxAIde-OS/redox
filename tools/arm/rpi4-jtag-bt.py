#!/usr/bin/env python3
"""Halt every Raspberry Pi 4 core over JTAG (OpenOCD through the K64F
remote_bitbang adapter), print each core's PC/DAIF and a frame-pointer
backtrace symbolized against the Redox kernel, then resume.

  tools/arm/rpi4-jtag-bt.py [--samples N] [--kernel PATH]

Starts its own OpenOCD (~/k64f-hid/openocd-k64f-rpi4.cfg) and talks to its
Tcl port (6666). The kernel keeps frame pointers, so x29 chains work for
kernel code; user frames are not followed.
"""
import argparse, os, re, socket, subprocess, sys, time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "../.."))
ap = argparse.ArgumentParser()
ap.add_argument("--samples", type=int, default=1)
ap.add_argument("--kernel", default=os.path.join(
    ROOT, "recipes/core/kernel/target/aarch64-unknown-redox/build/kernel.sym"))
ap.add_argument("--cfg", default=os.path.expanduser("~/k64f-hid/openocd-k64f-rpi4.cfg"))
args = ap.parse_args()
A2L = os.path.join(ROOT, "prefix/aarch64-unknown-redox/clang-install/bin/llvm-addr2line")

ocd = subprocess.Popen(["openocd", "-f", args.cfg, "-c", "init"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(50):
        try:
            s = socket.create_connection(("127.0.0.1", 6666), timeout=20)
            break
        except OSError:
            time.sleep(0.2)
    else:
        sys.exit("openocd did not start")

    def cmd(c):
        s.sendall(c.encode() + b"\x1a")
        b = b""
        while not b.endswith(b"\x1a"):
            b += s.recv(4096)
        return b[:-1].decode()

    def reg(name):
        m = re.search(r"0x[0-9a-f]+", cmd(f"reg {name}"))
        return int(m.group(0), 16) if m else None

    def sym(addrs):
        out = subprocess.run([A2L, "-f", "-C", "-e", args.kernel] + [hex(a) for a in addrs],
                             capture_output=True, text=True).stdout.split("\n")
        res = []
        for i in range(len(addrs)):
            fn, loc = out[2 * i], out[2 * i + 1]
            loc = re.sub(r".*/(src|library)/", r"\1/", loc)
            res.append(f"{fn[:90]}  {loc}")
        return res

    for sample in range(args.samples):
        print(f"=== sample {sample}")
        for c in range(4):
            cmd(f"targets bcm2711.cpu{c}")
            cmd("halt")
            pc, fp, cpsr = reg("pc"), reg("x29"), reg("cpsr")
            addrs = [pc]
            for _ in range(32):
                if fp is None or fp < 0xffff000000000000 or fp % 8:
                    break
                v = cmd(f"read_memory 0x{fp:x} 32 4").split()  # 64-bit reads are garbled over remote_bitbang
                if len(v) < 4:
                    break
                try:
                    w = [int(x, 0) for x in v]
                except ValueError:
                    break
                nfp, lr = w[0] | w[1] << 32, w[2] | w[3] << 32
                if lr >> 40 != 0xffffff:  # not kernel text: end of the chain
                    break
                addrs.append(lr)
                if nfp <= fp:
                    break
                fp = nfp
            if pc is None or cpsr is None:
                print(f"-- cpu{c}: registers unavailable")
                continue
            print(f"-- cpu{c} cpsr {cpsr:#x} DAIF {(cpsr >> 6) & 0xf:#x}")
            for a, line in zip(addrs, sym(addrs)):
                print(f"   {a:#018x} {line}")
        for c in range(4):
            cmd(f"targets bcm2711.cpu{c}")
            cmd("resume")
        time.sleep(0.3)
    cmd("shutdown")
finally:
    try:
        ocd.wait(timeout=5)
    except subprocess.TimeoutExpired:
        ocd.kill()
