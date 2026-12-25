import random,struct,zlib
random.seed(5)
def chunk(k,d): return struct.pack('>I',len(d))+k+d+struct.pack('>I',zlib.crc32(k+d)&0xffffffff)
w,h=100,60
rows=[b'\x00'+bytes(random.randrange(256) for _ in range(w*3)) for _ in range(h)]
out=b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(b''.join(rows)))+chunk(b'IEND',b'')
open('C:/kelvin-build/tmp-interchange/wxfix/big_noise.png','wb').write(out)
