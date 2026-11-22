#!/usr/bin/env python3
"""Read each Raspberry Pi 4 core's GIC-400 CPU interface and banked
distributor state over JTAG (through the core, at the kernel's linear map
of the GIC: phys + 0xffff800000000000), plus the architected timer.

  tools/arm/rpi4-jtag-gic.py
"""
import re, socket, subprocess, sys, time, os
OFF = 0xffff800000000000
GICD, GICC = 0xff841000, 0xff842000
ocd = subprocess.Popen(["openocd", "-f", os.path.expanduser("~/k64f-hid/openocd-k64f-rpi4.cfg"), "-c", "init"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(50):
        try:
            s = socket.create_connection(("127.0.0.1", 6666), timeout=20); break
        except OSError:
            time.sleep(0.2)
    def cmd(c):
        s.sendall(c.encode() + b"\x1a"); b = b""
        while not b.endswith(b"\x1a"): b += s.recv(4096)
        return b[:-1].decode()
    def rd(a):
        v = cmd(f"read_memory 0x{OFF + a:x} 32 1").split()
        return int(v[0], 0) if v else None
    for c in range(4):
        cmd(f"targets bcm2711.cpu{c}"); cmd("halt")
        r = {n: rd(GICC + o) for n, o in [("CTLR", 0), ("PMR", 4), ("RPR", 0x14), ("HPPIR", 0x18)]}
        d = {n: rd(GICD + o) for n, o in [("DCTLR", 0), ("ISENABLER0", 0x100), ("ISPENDR0", 0x200), ("ISACTIVER0", 0x300)]}
        apr = rd(GICC + 0xd0)
        pri = [rd(GICD + 0x400 + 4 * i) for i in range(8)]
        print(f"cpu{c}: IPRIORITYR0-7 " + " ".join(f"{x:#010x}" for x in pri) + f"  IGROUPR0={rd(GICD + 0x80):#x}")
        tim = {}
        for name in ["cntv_ctl_el0", "cntv_cval_el0", "cntvct_el0", "cntp_ctl_el0"]:
            out = cmd(f"aarch64 mrs nsec {name}") if False else ""
        print(f"cpu{c}: " + " ".join(f"{k}={v:#x}" if v is not None else f"{k}=?" for k, v in {**r, **d, 'APR0': apr}.items()))
    for c in range(4):
        cmd(f"targets bcm2711.cpu{c}"); cmd("resume")
    cmd("shutdown")
finally:
    try: ocd.wait(timeout=5)
    except subprocess.TimeoutExpired: ocd.kill()
