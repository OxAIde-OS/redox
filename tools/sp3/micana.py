import sys,struct,math
d=open(sys.argv[1],'rb').read(); i=d.index(b'data')+8
s=struct.unpack('<%dh'%((len(d)-i)//2),d[i:i+((len(d)-i)//2)*2]); fs=44100
def pw(x,f):
    n=len(x); a=sum(v*math.cos(2*math.pi*f*k/fs) for k,v in enumerate(x)); b=sum(v*math.sin(2*math.pi*f*k/fs) for k,v in enumerate(x)); return 2*math.hypot(a,b)/n
for t in range(0,int(len(s)/fs)):
    x=s[t*fs:t*fs+fs//2]
    if len(x)<1000: break
    rms=math.sqrt(sum(v*v for v in x)/len(x))
    print("t=%ds rms %6.0f  440Hz %6.1f  1kHz %6.1f  700Hz(ref) %6.1f"%(t,rms,pw(x,440),pw(x,1000),pw(x,700)))
