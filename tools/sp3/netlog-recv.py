#!/usr/bin/env python3
"""Receive the SP3's system log (netlogd, UDP) and append it to daily files.

    netlog-recv.py [--port 5514] [--dir ~/sp3-logs]

Each line is stored as "<arrival time> <sender ip> <line>"; arrival times
show when the machine went quiet. netlogd redacts the Wi-Fi SSID/key on
the SP3; lines are stored, never printed. Read with
    tail -f ~/sp3-logs/$(date +%F).log
Runs as a user service: tools/sp3/netlog-recv.service.
"""
import argparse
import datetime
import os
import re
import socket

ANSI = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")

ap = argparse.ArgumentParser()
ap.add_argument("--port", type=int, default=5514)
ap.add_argument("--dir", default=os.path.expanduser("~/sp3-logs"))
args = ap.parse_args()
os.makedirs(args.dir, exist_ok=True)

sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
sock.bind(("0.0.0.0", args.port))

current_day, out = None, None
while True:
    data, (ip, _) = sock.recvfrom(65535)
    now = datetime.datetime.now()
    day = now.strftime("%Y-%m-%d")
    if day != current_day:
        if out:
            out.close()
        out = open(os.path.join(args.dir, day + ".log"), "a", buffering=1)
        current_day = day
    text = ANSI.sub("", data.decode("utf-8", "replace")).rstrip("\n")
    for line in text.split("\n"):
        out.write(f"{now:%H:%M:%S.%f}"[:-3] + f" {ip} {line}\n")
