#!/usr/bin/env python3
"""Run shell commands on the Ultra96's PetaLinux as root over its conserver
console `u96` (logs in as root/root if needed, logs out at the end).

  tools/arm/u96-run.py 'cmd1' 'cmd2' ...     (each waits for the prompt)
  U96_TIMEOUT=SECS per command (default 20)

Commands are typed in 16-byte chunks: the UART has no flow control and long
lines arrive garbled. Keep each command short."""
import os, pty, select, sys, time

TMO = float(os.environ.get("U96_TIMEOUT", "20"))
PROMPT = b"# "

pid, fd = pty.fork()
if pid == 0:
    os.execvp("console", ["console", "-f", "u96"])

def rd(t, until=None):
    end = time.time() + t
    got = b""
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.1)
        if r:
            try:
                got += os.read(fd, 65536)
            except OSError:
                break
            if until and got.endswith(until):
                break
    return got

def w(s):
    for i in range(0, len(s), 16):
        os.write(fd, s[i:i + 16].encode())
        time.sleep(0.05)

rd(1)
w("\r")
o = rd(4)
if b"login:" in o:
    w("root\r"); rd(4, b"assword: "); w("root\r"); rd(8, PROMPT)
w("dmesg -n 1\r"); rd(4, PROMPT)
for c in sys.argv[1:]:
    w(c + "\r")
    out = rd(TMO, PROMPT).decode(errors="replace").replace("\r", "")
    sys.stdout.write(out + "\n")
    sys.stdout.flush()
w("exit\r"); rd(1)
os.write(fd, b"\x05c.")
rd(1)
