# 去掉 .ARM.exidx / .rel.ARM.exidx 两个段，给 .face 的 hex 槽位腾空间。
# 我们编的是 panic=abort、no_std 的模块，没人会走这张异常索引表；
# 留着它白白占 2064 字节，而槽位只剩几十字节余量。
import struct, sys

DROP = {".ARM.exidx", ".rel.ARM.exidx"}


def align(v, a):
    if a <= 1:
        return v
    return (v + a - 1) // a * a


def main(path, out=None):
    d = bytearray(open(path, "rb").read())
    e_shoff = struct.unpack_from("<I", d, 0x20)[0]
    e_shentsize = struct.unpack_from("<H", d, 0x2E)[0]
    e_shnum = struct.unpack_from("<H", d, 0x30)[0]
    e_shstrndx = struct.unpack_from("<H", d, 0x32)[0]

    secs = []
    for i in range(e_shnum):
        o = e_shoff + i * e_shentsize
        hdr = list(struct.unpack_from("<10I", d, o))
        secs.append(hdr)
    shstr_off = secs[e_shstrndx][4]
    shstr = bytes(d[shstr_off:shstr_off + secs[e_shstrndx][5]])

    def name_of(h):
        n = h[0]
        return shstr[n:shstr.index(b"\0", n)].decode()

    names = [name_of(h) for h in secs]
    keep = [i for i, n in enumerate(names) if n not in DROP]
    remap = {}
    for new, old in enumerate(keep):
        remap[old] = new

    # 先算每段新偏移：紧接 ELF 头往后排，按各自对齐
    off = 52
    out_secs = []
    body = bytearray()
    for old in keep:
        name, typ, flags, addr, s_off, size, link, info, al, ent = secs[old]
        data = bytes(d[s_off:s_off + size]) if typ != 8 and size else b""
        if data:
            pad = align(off, al) - off
            body += b"\0" * pad
            off += pad
            new_off = off
            body += data
            off += len(data)
        else:
            new_off = s_off if typ == 8 else 0
        out_secs.append([name, typ, flags, addr, new_off, size, link, info, al, ent])

    # 修正 sh_link / sh_info 里的段索引
    for h in out_secs:
        if h[1] in (2, 9, 0x70000003) and h[6] in remap:
            h[6] = remap[h[6]]
        if h[1] == 9 and h[7] in remap:
            h[7] = remap[h[7]]

    new_shoff = align(off, 4)
    hdr_bytes = bytearray()
    for h in out_secs:
        hdr_bytes += struct.pack("<10I", *h)
    if out is None:
        out = path
    out_d = bytearray(d[:52]) + body
    out_d += b"\0" * (new_shoff - len(out_d))
    out_d += hdr_bytes
    struct.pack_into("<I", out_d, 0x20, new_shoff)
    struct.pack_into("<H", out_d, 0x30, len(out_secs))
    struct.pack_into("<H", out_d, 0x32, remap[e_shstrndx])
    open(out, "wb").write(out_d)
    print("dropped %d sections, %d -> %d bytes" % (e_shnum - len(out_secs), len(d), len(out_d)))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else None)

