#!/bin/bash
# Reset the Raspberry Pi 3B: pulse the Pi RUN header low (~100 ms) via FT260 GPIO3 of the rpi3 FT260 (reached over ssh via FT260_HOST; FT260_PORT [22]; udev symlink /dev/ft260-rpi3 names its serial port),
# open-drain style: output LOW, then back to INPUT; never drives high.
# hid-ft260 refuses GPIO3 (the chip powers up with GPIO3 = wakeup/interrupt, GPIO2 = SUSPOUT), so this talks to the
# FT260 directly with usbfs control transfers addressed to the DEVICE (the HID interfaces are owned by hid-ft260, and
# the UART interface is not touched): system setting 0x05=0 (GPIO3 -> GPIO), 0x06=0 (GPIO2 -> GPIO, left as INPUT),
# then HID feature report 0xB0 (GPIO value/direction). These settings are volatile (lost on chip power cycle).
#   tools/arm/rpi3-reset.sh
set -euo pipefail
FT260_HOST=${FT260_HOST:?set FT260_HOST to user@host of the machine the FT260 is attached to}
ssh -p "${FT260_PORT:-22}" -o BatchMode=yes -o ConnectTimeout=8 -o StrictHostKeyChecking=no \
    -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR "$FT260_HOST" 'sudo python3 - <<PY
import os,struct,ctypes,glob,time
libc=ctypes.CDLL(None,use_errno=True)
tty=os.path.basename(os.path.realpath("/dev/ft260-rpi3"))
p=os.path.realpath("/sys/class/tty/%s/device"%tty)
while not os.path.exists(p+"/idVendor"): p=os.path.dirname(p)
usb=p
b=int(open(usb+"/busnum").read()); d=int(open(usb+"/devnum").read())
assert open(usb+"/idVendor").read().strip()=="0403" and open(usb+"/idProduct").read().strip()=="6030"
fd=os.open("/dev/bus/usb/%03d/%03d"%(b,d),os.O_RDWR)
def ctrl(rt,rq,val,idx,payload,ln):
    data=ctypes.create_string_buffer(payload.ljust(ln,b"\x00"),max(ln,1))
    s=ctypes.create_string_buffer(struct.pack("BBHHHIQ",rt,rq,val,idx,ln,1000,ctypes.addressof(data)))
    r=libc.ioctl(fd,0xC0185500,s)
    assert r>=0,"usbfs ctrl error %d"%ctypes.get_errno()
    return data.raw[:ln]
get=lambda rid,ln: ctrl(0xA0,0x01,(3<<8)|rid,1,b"",ln)
put=lambda rid,pl: ctrl(0x20,0x09,(3<<8)|rid,1,pl,len(pl))
st=get(0xA1,25)
if st[12]!=0: put(0xA1,bytes([0xA1,0x05,0x00]))        # GPIO3: wakeup/interrupt -> GPIO
if st[8]!=0:  put(0xA1,bytes([0xA1,0x06,0x00]))        # GPIO2: SUSPOUT -> GPIO
g=get(0xB0,5); val,dr=g[1],g[2]
put(0xB0,bytes([0xB0,val&~0x08&0xff,dr|0x08,g[3],g[4]]))   # GPIO3 output low (GPIO2 select line untouched)
time.sleep(0.1)
put(0xB0,bytes([0xB0,val&~0x08&0xff,dr&~0x08&0xff,g[3],g[4]]))        # release GPIO3 (input)
print("RUN pulsed (FT260 usb %d/%d)"%(b,d))
PY'
