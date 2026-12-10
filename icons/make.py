# Generate original index mark. Standard library only.
import struct,zlib,pathlib
def png(n):
    rows=b''.join(b'\0'+b''.join(bytes([241,241,241,255] if (n*.19<=x<n*.27 and n*.19<=y<n*.82) or (n*.73<=x<n*.81 and n*.19<=y<n*.82) or (n*.22<=x<=n*.78 and abs((x-n*.22)*.9+n*.26-y)<n*.062) else [12,12,12,255]) for x in range(n)) for y in range(n))
    def chunk(t,x): return struct.pack('>I',len(x))+t+x+struct.pack('>I',zlib.crc32(t+x)&0xffffffff)
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',n,n,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(rows))+chunk(b'IEND',b'')
sizes=(16,24,32,48,128,256);p=[png(i) for i in sizes];start=6+16*len(p)
out=struct.pack('<HHH',0,1,len(p))
for n,img in zip(sizes,p):
    out+=struct.pack('<BBBBHHII',n%256,n%256,0,0,1,32,len(img),start);start+=len(img)
pathlib.Path(__file__).with_name('icon.ico').write_bytes(out+b''.join(p))
