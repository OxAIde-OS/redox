#!/usr/bin/env python3
"""Run shell commands on Redox on the Ultra96 over its conserver console
`u96`: logs in as root/password if at the login prompt, waits for bash's
prompt after each command, prints the output with escape sequences and
driver-block's "removing handle" noise stripped.

  tools/arm/u96-redox-run.py 'cmd1' 'cmd2' ...
  U96_TIMEOUT=SECS per command (default 30)

Typed in 8-byte chunks: the UART has no flow control."""
import os, pty, re, select, sys, time

TMO = float(os.environ.get("U96_TIMEOUT", "30"))
PROMPT = b"bash-5.3# "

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
            if until and until in got:
                break
    return got

def w(s):
    for i in range(0, len(s), 8):
        os.write(fd, s[i:i + 8].encode())
        time.sleep(0.08)

def clean(b):
    t = b.decode(errors="replace").replace("\r", "")
    t = re.sub(r"\x1b\][^\x07]*\x07", "", t)
    t = re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]", "", t)
    return "\n".join(l for l in t.split("\n") if "removing handle" not in l)

rd(1)
w("\r")
o = rd(4)
if b"login:" in o:
    w("root\r"); rd(6, b"assword"); w("password\r"); rd(10, PROMPT)
# make sure bash is at a prompt before the first real command
w("true\r"); rd(10, PROMPT)
for c in sys.argv[1:]:
    w(c + "\r")
    sys.stdout.write(clean(rd(TMO, PROMPT)) + "\n")
    sys.stdout.flush()
os.write(fd, b"\x05c.")
rd(1)
