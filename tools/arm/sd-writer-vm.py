#!/usr/bin/env python3
"""Write a disk image to the USB SD card reader from inside a Redox VM.

The card reader (default Transcend 8564:4000) is passed through to QEMU
(usb-host on qemu-xhci) and the image is attached read-only as an NVMe disk.
Redox (the SP3 x86_64 build, under KVM, booted with snapshot=on so its image
file is never modified) copies the image onto the card with dd, then reads the
card back and compares SHA-256 sums.

Usage:
  sd-writer-vm.py IMAGE                write IMAGE to the card and verify
  sd-writer-vm.py --probe [IMAGE]      boot, list disk schemes, power off
Options:
  --vm PATH        Redox x86_64 disk image to boot
                   (default ~/redoxos/redox/build/x86_64/surface-pro3/harddrive.img)
  --usb VID:PID    card reader to pass through (default 8564:4000)
  --no-usb         don't pass the reader through (for --probe)
  --log PATH       serial log (default build/sd-writer-vm.log)

Needs: /dev/kvm, and read/write access to the reader's /dev/bus/usb node
(a udev rule with TAG+="uaccess"), and the card unmounted on the host.
"""
import argparse, hashlib, os, pty, re, select, signal, subprocess, sys, time

ap = argparse.ArgumentParser()
ap.add_argument("image", nargs="?")
ap.add_argument("--probe", action="store_true")
ap.add_argument("--vm", default=os.path.expanduser(
    "~/redoxos/redox/build/x86_64/surface-pro3/harddrive.img"))
ap.add_argument("--usb", default="8564:4000")
ap.add_argument("--no-usb", action="store_true")
ap.add_argument("--log", default=os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "../../build/sd-writer-vm.log"))
args = ap.parse_args()
if not args.probe and not args.image:
    ap.error("IMAGE is required unless --probe")

cmd = ["qemu-system-x86_64", "-enable-kvm", "-cpu", "host", "-smp", "4", "-m", "2048",
       "-nographic", "-vga", "none", "-monitor", "none", "-serial", "stdio",
       "-drive", f"file={args.vm},format=raw,if=none,id=boot,snapshot=on",
       "-device", "nvme,drive=boot,serial=REDOXBOOT,bootindex=0",
       "-device", "qemu-xhci,id=xhci"]
if args.image:
    cmd += ["-drive", f"file={os.path.abspath(args.image)},format=raw,if=none,id=src,readonly=on",
            "-device", "nvme,drive=src,serial=SDIMAGE"]
if not args.no_usb:
    vid, pid = args.usb.split(":")
    # bootindex keeps SeaBIOS from booting whatever is on the card.
    cmd += ["-device", f"usb-host,bus=xhci.0,vendorid=0x{vid},productid=0x{pid},bootindex=9"]

log = open(args.log, "wb")
pid, fd = pty.fork()
if pid == 0:
    os.execvp(cmd[0], cmd)

buf = b""


def rd(timeout, until=None):
    """Read console output until `until` (regex bytes) matches or timeout."""
    global buf
    end = time.time() + timeout
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.5)
        if r:
            try:
                data = os.read(fd, 65536)
            except OSError:
                break
            if not data:
                break
            log.write(data)
            log.flush()
            buf += data
            if until is not None:
                m = re.search(until, buf)
                if m:
                    out = buf[:m.end()]
                    buf = buf[m.end():]
                    return out
    out, buf = buf, b""
    if until is not None:
        raise TimeoutError(f"no {until!r} within {timeout}s; tail: {out[-400:]!r}")
    return out


def w(s):
    os.write(fd, s.encode())


MARK = 0


def run(command, timeout=600):
    """Run a shell command in the VM; return (status, output).

    Output goes through a file and is printed between BEGIN/END markers that
    the echoed command line can't match (the markers are split by quotes), and
    driver log lines interleaved on the serial console are dropped."""
    global MARK
    MARK += 1
    b, e = f"SDWB{MARK}", f"SDWE{MARK}"
    w(f"{{ {command} ; }} > /tmp/sdw.out 2>&1; st=$?; echo {b[:2]}''{b[2:]}; "
      f"cat /tmp/sdw.out; echo {e[:2]}''{e[2:]} $st\r")
    out = rd(timeout, re.escape(e.encode()) + rb" (\d+)").decode(errors="replace")
    status = int(re.search(re.escape(e) + r" (\d+)", out).group(1))
    body = out[out.rfind(b) + len(b):out.rfind(e)].replace("\r", "")
    lines = [l for l in body.split("\n")
             if l.strip() and "\x1b[" not in l and not l.startswith("---- bootwatch")]
    return status, "\n".join(lines)


def finish(code):
    try:
        w("shutdown\r")
        rd(30)
    except Exception:
        pass
    try:
        os.kill(pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    sys.exit(code)


try:
    print("booting the Redox VM ...", flush=True)
    # The prompts carry colour escapes ("\x1b[1mredox login:\x1b[0m ").
    rd(300, rb"login:")
    time.sleep(2)
    rd(1)
    w("root\r")
    rd(30, rb"[Pp]assword:")
    w("password\r")
    time.sleep(3)
    rd(2)
    # Quiet console: no kernel/driver chatter between our markers matters, the
    # markers are unique; a plain prompt keeps the log readable.
    w("PS1='sdw# '\r")
    rd(30, rb"sdw# ")
    time.sleep(3)  # let the USB disk enumerate
    _, schemes = run("ls /scheme")
    schemes = " ".join(x for x in schemes.split() if x.startswith("disk."))
    print("disk schemes:", schemes.split())
    usb = [s for s in schemes.split() if s.startswith("disk.usb")]
    nvme = [s for s in schemes.split() if s.endswith("-nvme")]
    for s in usb + nvme:
        _, ls = run(f"ls /scheme/{s}")
        print(f"  {s}: {ls.split()}")
    if args.probe:
        finish(0)

    # Source: the NVMe namespace whose size matches the image.
    size = os.path.getsize(args.image)
    want = hashlib.sha256(open(args.image, "rb").read()).hexdigest()
    src = None
    for s in nvme:
        for ns in run(f"ls /scheme/{s}")[1].split():
            if "p" in ns:
                continue
            st, out = run(f"wc -c < /scheme/{s}/{ns}", 120)
            if st == 0 and out.strip().isdigit() and int(out) == size:
                src = f"/scheme/{s}/{ns}"
    if not src or len(usb) != 1:
        print(f"source {src}, usb disks {usb}: can't tell which to use", file=sys.stderr)
        finish(1)
    dst_ns = [n for n in run(f"ls /scheme/{usb[0]}")[1].split() if "p" not in n]
    if len(dst_ns) != 1:
        print(f"usb disk namespaces {dst_ns}: expected one", file=sys.stderr)
        finish(1)
    dst = f"/scheme/{usb[0]}/{dst_ns[0]}"
    print(f"writing {args.image} ({size} bytes) {src} -> {dst}", flush=True)
    t0 = time.time()
    st, out = run(f"dd if={src} of={dst} bs=4M", 3600)
    print(out.splitlines()[-1] if out else "", f"({time.time() - t0:.0f} s, status {st})")
    if st != 0:
        finish(1)
    st, out = run(f"head -c {size} {dst} | sha256sum", 3600)
    got = out.split()[0] if out else ""
    print(f"card sha256 {got[:16]}, image {want[:16]}")
    finish(0 if got == want else 2)
except TimeoutError as e:
    print(f"timeout: {e}", file=sys.stderr)
    finish(1)
