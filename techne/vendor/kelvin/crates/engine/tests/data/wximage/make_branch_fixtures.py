import struct, sys, os, zlib
out = sys.argv[1]

def bmp(w, h, bpp, data, comp=0, palette=(), masks=(), hdr=40, ppm=(3780, 7559), v1=False, gap=0, ncolors=None):
    pal = b''.join(bytes((b, g, r)) if v1 else bytes((b, g, r, 0)) for r, g, b in palette)
    if v1:
        head = struct.pack('<IhhHH', 12, w, h, 1, bpp)
        extra = b''
    else:
        n = len(palette) if ncolors is None else ncolors
        head = struct.pack('<IiiHHIIiiII', hdr, w, h, 1, bpp, comp, len(data), ppm[0], ppm[1], n, 0)
        extra = b''.join(struct.pack('<I', m) for m in masks)
        if hdr > 40:
            extra += bytes(hdr - 40 - len(extra))
    off = 14 + len(head) + len(extra) + len(pal) + gap
    return b'BM' + struct.pack('<IHHI', off + len(data), 0, 0, off) + head + extra + pal + bytes(gap) + data

def rows(w, h, bpp, value):
    result = b''
    for y in range(h):
        if bpp < 8:
            bits = 0
            for x in range(w):
                bits = (bits << bpp) | value(x, y)
            total = w * bpp
            pad = (8 - total % 8) % 8
            row = (bits << pad).to_bytes((total + pad) // 8, 'big')
        elif bpp == 8:
            row = bytes(value(x, y) for x in range(w))
        elif bpp == 16:
            row = b''.join(struct.pack('<H', value(x, y)) for x in range(w))
        elif bpp == 24:
            row = b''.join(bytes(value(x, y)) for x in range(w))
        else:
            row = b''.join(struct.pack('<I', value(x, y)) for x in range(w))
        result += row + bytes((4 - len(row) % 4) % 4)
    return result

sixteen = [(i * 17, 255 - i * 13, (i * 53) % 256) for i in range(16)]
many = [(i, (i * 7) % 256, 255 - i) for i in range(256)]
files = {}
files['b1.bmp'] = bmp(11, 5, 1, rows(11, 5, 1, lambda x, y: (x + y) & 1), palette=[(10, 20, 30), (200, 150, 100)])
files['b4.bmp'] = bmp(7, 4, 4, rows(7, 4, 4, lambda x, y: (x * 3 + y) % 16), palette=sixteen)
files['b8v1.bmp'] = bmp(6, 3, 8, rows(6, 3, 8, lambda x, y: x * 20 + y), palette=many, v1=True)
files['b8top.bmp'] = bmp(6, -3, 8, rows(6, 3, 8, lambda x, y: x + y * 6), palette=many[:18], gap=7)
files['b555.bmp'] = bmp(9, 4, 16, rows(9, 4, 16, lambda x, y: (x * 0x0841 + y * 0x1111) & 0xFFFF))
files['b565.bmp'] = bmp(9, 4, 16, rows(9, 4, 16, lambda x, y: (x * 0x1861 + y * 0x2481) & 0xFFFF), comp=3, masks=(0xF800, 0x07E0, 0x001F))
files['b444.bmp'] = bmp(5, 3, 16, rows(5, 3, 16, lambda x, y: (x * 0x0123 + y * 0x0456) & 0x0FFF), comp=3, masks=(0x0F00, 0x00F0, 0x000F))
argb = lambda x, y: ((x * 40) << 24) | (200 << 16) | ((y * 50) << 8) | (x * 9)
files['bargb.bmp'] = bmp(6, 4, 32, rows(6, 4, 32, argb), comp=3, masks=(0x00FF0000, 0x0000FF00, 0x000000FF, 0xFF000000), hdr=124)
files['bargb0.bmp'] = bmp(6, 4, 32, rows(6, 4, 32, lambda x, y: (200 << 16) | y), comp=3, masks=(0x00FF0000, 0x0000FF00, 0x000000FF, 0xFF000000), hdr=108)
files['bxbgr.bmp'] = bmp(6, 4, 32, rows(6, 4, 32, argb), comp=3, masks=(0x000000FF, 0x0000FF00, 0x00FF0000, 0xFF000000), hdr=56)
files['b32wide.bmp'] = bmp(4, 2, 32, rows(4, 2, 32, lambda x, y: (x * 0x00300C03 + y * 0x01004010) & 0x3FFFFFFF), comp=3, masks=(0x3FF00000, 0x000FFC00, 0x000003FF))
rle8 = bytes([3, 1, 2, 2, 0, 0, 0, 2, 1, 1, 0, 3, 5, 6, 7, 0, 2, 4, 0, 0, 0, 4, 8, 9, 10, 11, 0, 1])
files['brle8.bmp'] = bmp(6, 5, 8, rle8, comp=1, palette=many[:16], ppm=(0, 0))
rle4 = bytes([5, 0x12, 0, 0, 0, 3, 0x34, 0x50, 0, 2, 1, 1, 2, 0x67, 0, 0, 0, 6, 0x89, 0xAB, 0xCD, 0, 0, 1])
files['brle4.bmp'] = bmp(8, 5, 4, rle4, comp=2, palette=sixteen)

def lzw(indices, bits):
    clear = 1 << bits
    codes = []
    for index in indices:
        codes += [clear, index]
    codes.append(clear + 1)
    value = used = 0
    for code in codes:
        value |= code << used
        used += bits + 1
    data = value.to_bytes((used + 7) // 8, 'little')
    blocks = b''.join(bytes([len(data[i:i + 255])]) + data[i:i + 255] for i in range(0, len(data), 255))
    return bytes([bits]) + blocks + b'\0'

def frame(w, h, indices, left=0, top=0, local=(), interlace=False, transparent=None, bits=3):
    result = b''
    if transparent is not None:
        result += b'\x21\xf9\x04' + bytes([1, 0, 0, transparent, 0])
    flags = 0x40 if interlace else 0
    table = b''
    if local:
        flags |= 0x80 | (len(local).bit_length() - 2)
        table = b''.join(bytes(c) for c in local)
    return result + b',' + struct.pack('<HHHHB', left, top, w, h, flags) + table + lzw(indices, bits)

def gif(screen, frames, palette, version=b'GIF89a', trailer=b';'):
    flags = 0x80 | (len(palette).bit_length() - 2) if palette else 0
    return version + struct.pack('<HHBBB', screen[0], screen[1], flags, 0, 0) + b''.join(bytes(c) for c in palette) + b''.join(frames) + trailer

eight = [(0, 0, 0), (255, 0, 255), (255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0), (0, 255, 255), (255, 255, 255)]
pic = lambda w, h: [(x + y * 3) % 8 for y in range(h) for x in range(w)]
files['gsmall.gif'] = gif((20, 12), [frame(7, 5, pic(7, 5), left=3, top=2)], eight)
files['gpink.gif'] = gif((8, 6), [frame(8, 6, pic(8, 6), transparent=2)], eight)
files['gpinkopaque.gif'] = gif((8, 6), [frame(8, 6, pic(8, 6))], eight)
files['gunused.gif'] = gif((4, 4), [frame(4, 4, [0, 2, 3, 4] * 4, transparent=6)], eight)
files['glocal.gif'] = gif((6, 4), [frame(6, 4, [i % 4 for i in range(24)], local=[(9, 9, 9), (99, 99, 99), (1, 200, 3), (250, 1, 2)], bits=2)], eight)
files['ginter.gif'] = gif((5, 11), [frame(5, 11, pic(5, 11), interlace=True)], eight)
files['gold.gif'] = gif((0, 0), [frame(5, 3, pic(5, 3))], eight, version=b'GIF87a')
files['gtwo.gif'] = gif((6, 6), [frame(3, 3, pic(3, 3)), frame(6, 6, pic(6, 6), transparent=0)], eight)
files['gbadsecond.gif'] = gif((6, 6), [frame(3, 3, pic(3, 3)), frame(9, 3, pic(9, 3))], eight)
whole = gif((16, 16), [frame(16, 16, pic(16, 16))], eight)
files['gcut.gif'] = whole[:len(whole) // 2]
files['gnotrailer.gif'] = gif((8, 6), [frame(8, 6, pic(8, 6))], eight, trailer=b'')
def chunk(kind, body):
    return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))

files['p8_trns_tail.png'] = (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 4, 2, 8, 3, 0, 0, 0)) + chunk(b'PLTE', bytes([200, 0, 0, 0, 200, 0, 0, 0, 200]))
    + chunk(b'tRNS', bytes([0, 128])) + chunk(b'IDAT', zlib.compress(bytes([0, 0, 1, 2, 2, 0, 2, 1, 0, 2]))) + chunk(b'IEND', b''))
def raw_png(w, h, depth, colour, rows, extra=b''):
    raw = b''.join(b'\0' + row for row in rows)
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, depth, colour, 0, 0, 0)) + extra + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b'')

rgba = lambda a: [b''.join(bytes([x * 40, y * 60, 120, a(x, y)]) for x in range(6)) for y in range(4)]
files.update({
    'op_rgba.png': raw_png(6, 4, 8, 6, rgba(lambda x, y: 255)),
    'op_rgba_late.png': raw_png(6, 4, 8, 6, rgba(lambda x, y: 200 if (x, y) == (3, 2) else 255)),
    'op_ga.png': raw_png(6, 4, 8, 4, [b''.join(bytes([x * 30 + y, 255]) for x in range(6)) for y in range(4)]),
    'op_pal_trns.png': raw_png(4, 2, 8, 3, [bytes([1, 2, 2, 1]), bytes([2, 1, 1, 2])], chunk(b'PLTE', bytes([9, 9, 9, 200, 0, 0, 0, 200, 0])) + chunk(b'tRNS', bytes([0, 255]))),
    'op_rgb_trns_unused.png': raw_png(4, 2, 8, 2, [bytes([10, 20, 30] * 4)] * 2, chunk(b'tRNS', struct.pack('>HHH', 1, 2, 3))),
    'g8_trns_hit.png': raw_png(4, 2, 8, 0, [bytes([5, 77, 5, 200]), bytes([77, 5, 5, 5])], chunk(b'tRNS', struct.pack('>H', 77))),
    'g4_trns_hit.png': raw_png(4, 2, 4, 0, [bytes([0x3A, 0x3F]), bytes([0xA3, 0x00])], chunk(b'tRNS', struct.pack('>H', 3))),
})
for name, data in files.items():
    open(os.path.join(out, name), 'wb').write(data)
print(len(files))
