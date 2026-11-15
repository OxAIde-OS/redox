#!/usr/bin/env python3
# Read the ALC288's headphone-path widget state and Realtek coefficients
# through the HDA hwdep device (same verbs as ihdad's dump). Run as root.
import fcntl, glob, os, struct
VERB_WRITE = 0xC0084811  # _IOWR('H', 0x11, struct { u32 verb; u32 res; })
dev = None
for codec in glob.glob('/proc/asound/card*/codec#*'):
    if 'ALC288' in open(codec).read(200):
        card = codec.split('/')[3][4:]; idx = codec.split('#')[1]
        dev = f'/dev/snd/hwC{card}D{idx}'
fd = os.open(dev, os.O_RDWR)
def verb(nid, v, payload):
    # 12-bit verbs: (verb << 8) | 8-bit payload; 4-bit verbs: (verb << 16) | 16-bit payload
    word = (nid << 24) | v | payload  # hda-verb layout: nid at bit 24
    buf = bytearray(struct.pack('II', word, 0))
    fcntl.ioctl(fd, VERB_WRITE, buf)
    return struct.unpack('II', bytes(buf))[1]
out = []
for nid in [0x21, 0x0d, 0x03, 0x14, 0x0c, 0x02, 0x18, 0x01]:
    amp = [verb(nid, 0xB << 16, p) for p in (0xa000, 0x8000, 0x2000, 0x0000)]
    r = lambda v: verb(nid, v << 8, 0)
    out.append(f" {nid:02x}: pinctl {r(0xF07):02x} conn {r(0xF01):02x} pwr {r(0xF05):08x} stream {r(0xF06):02x} fmt {r(0xA00):04x} ampout {amp[0]:02x}/{amp[1]:02x} ampin0 {amp[2]:02x}/{amp[3]:02x} sense {r(0xF09):08x} eapd {r(0xF0C):02x};")
print("codec state:" + "".join(out))
coefs = []
for i in range(0xc0):
    verb(0x20, 0x5 << 16, i)
    coefs.append(f" {i:02x}={verb(0x20, 0xC << 16, 0) & 0xffff:04x}")
    if i % 32 == 31:
        print("coef" + "".join(coefs)); coefs = []
