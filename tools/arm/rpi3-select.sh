#!/bin/bash
# Select the OS for the NEXT Pi 3 reset: FT260 (rpi3) GPIO2 -> 1 kOhm -> Pi GPIO17 (header pin 11).
# redox = GPIO2 driven high (config.txt [gpio17=1] -> U-Boot -> Redox); linux = GPIO2 input (Pi pulls GPIO17 low by default).
# GPIO2 is set up as a plain GPIO with usbfs device-recipient control transfers like rpi3-reset.sh.
#   tools/arm/rpi3-select.sh redox|linux
set -euo pipefail
FT260_HOST=${FT260_HOST:?set FT260_HOST to user@host of the machine the FT260 is attached to}
case "${1:-}" in redox|linux) MODE=$1 ;; *) echo "usage: $0 redox|linux" >&2; exit 2 ;; esac
ssh -p "${FT260_PORT:-22}" -o BatchMode=yes -o ConnectTimeout=8 -o StrictHostKeyChecking=no \
    -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR "$FT260_HOST" "MODE=$MODE sudo -E python3 - <<'PY'
import os,struct,ctypes
libc=ctypes.CDLL(None,use_errno=True)
tty=os.path.basename(os.path.realpath('/dev/ft260-rpi3'))
p=os.path.realpath('/sys/class/tty/%s/device'%tty)
while not os.path.exists(p+'/idVendor'): p=os.path.dirname(p)
b=int(open(p+'/busnum').read()); d=int(open(p+'/devnum').read())
fd=os.open('/dev/bus/usb/%03d/%03d'%(b,d),os.O_RDWR)
def ctrl(rt,rq,val,idx,payload,ln):
    data=ctypes.create_string_buffer(payload.ljust(ln,b'\x00'),max(ln,1))
    s=ctypes.create_string_buffer(struct.pack('BBHHHIQ',rt,rq,val,idx,ln,1000,ctypes.addressof(data)))
    r=libc.ioctl(fd,0xC0185500,s); assert r>=0,ctypes.get_errno(); return data.raw[:ln]
get=lambda rid,ln: ctrl(0xA0,0x01,(3<<8)|rid,1,b'',ln)
put=lambda rid,pl: ctrl(0x20,0x09,(3<<8)|rid,1,pl,len(pl))
st=get(0xA1,25)
if st[8]!=0: put(0xA1,bytes([0xA1,0x06,0x00]))
g=get(0xB0,5); val,dr=g[1],g[2]
if os.environ['MODE']=='redox': put(0xB0,bytes([0xB0,val|0x04,dr|0x04,g[3],g[4]]))
else: put(0xB0,bytes([0xB0,val&~0x04&0xff,dr&~0x04&0xff,g[3],g[4]]))
print('GPIO2 ->',os.environ['MODE'])
PY"
